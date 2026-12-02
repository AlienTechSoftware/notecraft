//! Paragraph ids and the sources of Linked Notes, kept in a page's own file (issues #530 and
//! #522). The rules are in [`notecraft_model::anchors`] and [`notecraft_model::linked`]; this
//! module reads and writes their lines, in the head of an HTML page or the front matter of a
//! CMGFM one, and keeps the ids on their paragraphs whenever the page is saved.

use crate::error::{Result, StoreError};
use crate::page::write_atomic;
use crate::tree::page_file;
use notecraft_formats::{boxes, frontmatter, html, render};
use notecraft_model::anchors::{self, Anchors};
use notecraft_model::linked::{self, Linked, Source};
use notecraft_model::{PageFormat, id::new_id};
use std::fs;
use std::path::Path;

const ANCHORS: (&str, &str) = ("notecraft:anchors", "anchors");
const SOURCES: (&str, &str) = ("notecraft:sources", "sources");
const LINKED: (&str, &str) = ("notecraft:linked", "linked");

/// The fingerprint of each block of a page body, in the order the window numbers them.
pub fn block_prints(format: PageFormat, body: &str) -> Vec<u64> {
    boxes::read(format, body).0.iter().map(|b| anchors::print(&render::blocks_to_text(std::slice::from_ref(b)))).collect()
}

fn line(format: PageFormat, text: &str, (meta, key): (&str, &str)) -> String {
    match format {
        PageFormat::Html => html::meta(text, meta).map(|v| html::unescape(&v)),
        PageFormat::Cmgfm => frontmatter::value(&frontmatter::split_front(text).0, key),
    }
    .unwrap_or_default()
}

fn set_line(format: PageFormat, text: &str, (meta, key): (&str, &str), value: &str) -> String {
    match format {
        PageFormat::Html if value.is_empty() => html::remove_meta(text, meta),
        PageFormat::Html => html::set_meta(text, meta, &html::escape(value)),
        PageFormat::Cmgfm => {
            let (front, rest) = frontmatter::split_front(text);
            let front = if value.is_empty() { frontmatter::remove_value(&front, key) } else { frontmatter::set_value(&front, key, value) };
            format!("{front}{rest}")
        }
    }
}

fn body_of(format: PageFormat, text: &str) -> String {
    match format {
        PageFormat::Html => html::inner(text),
        PageFormat::Cmgfm => frontmatter::split_front(text).1.trim_start_matches('\n').to_string(),
    }
}

fn read(dir: &Path) -> Result<(PageFormat, std::path::PathBuf, String)> {
    let (format, file) = page_file(dir).ok_or_else(|| StoreError::NotFound(format!("{} is not a page", dir.display())))?;
    let text = fs::read_to_string(&file).map_err(|e| StoreError::io("read", &file, e))?;
    Ok((format, file, text))
}

fn linked_in(format: PageFormat, text: &str) -> Linked {
    linked::parse(&line(format, text, SOURCES), &line(format, text, LINKED))
}

fn with_linked(format: PageFormat, text: &str, l: &Linked) -> String {
    let (sources, links) = linked::write(l);
    let text = set_line(format, text, SOURCES, &sources);
    set_line(format, &text, LINKED, &links)
}

/// A short id for a new paragraph anchor.
fn fresh() -> String {
    // The last characters of a node id change fastest; mixed with a counter they make an id that
    // is not on this page yet, which `Anchors::add` checks.
    let id = new_id();
    let print = anchors::print(&id);
    format!("{:08x}", (print ^ (print >> 32)) as u32)
}

/// The paragraph ids of a page.
pub fn page_anchors(dir: &Path) -> Result<Anchors> {
    let (format, _, text) = read(dir)?;
    Ok(anchors::parse(&line(format, &text, ANCHORS)))
}

/// Gives the block at `block` an id, or returns the one it has (Copy Link to Paragraph).
pub fn anchor_paragraph(dir: &Path, block: usize) -> Result<String> {
    let writer = crate::coordination::page_writer(dir)?;
    let _guard = writer.lock().map_err(|_| StoreError::invalid("the page writer is unavailable"))?;
    let (format, file, text) = read(dir)?;
    let prints = block_prints(format, &body_of(format, &text));
    let print = *prints.get(block).ok_or_else(|| StoreError::invalid("there is no such paragraph on the page"))?;
    let mut list = anchors::parse(&line(format, &text, ANCHORS));
    // An id whose paragraph moved outside NoteCraft is put back on it first, so the block asked
    // for is not given a second id.
    let ids: Vec<String> = list.iter().map(|a| a.id.clone()).collect();
    let mut found = Anchors::default();
    for id in &ids {
        if let Some(at) = list.find(id, &prints) {
            found.add(at, prints[at], || id.clone());
        }
    }
    if found != list {
        list = found;
    }
    let before = anchors::write(&list);
    let id = list.add(block, print, fresh).ok_or_else(|| StoreError::invalid("this page keeps no more paragraph links"))?;
    let after = anchors::write(&list);
    if after != before {
        write_atomic(&file, &set_line(format, &text, ANCHORS, &after))?;
    }
    Ok(id)
}

/// Where the paragraph `id` is now. `None` when it is not on the page any more.
pub fn find_paragraph(dir: &Path, id: &str) -> Result<Option<usize>> {
    let (format, _, text) = read(dir)?;
    let prints = block_prints(format, &body_of(format, &text));
    Ok(anchors::parse(&line(format, &text, ANCHORS)).find(id, &prints))
}

/// One paragraph written during Linked Notes, with its source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkedParagraph {
    pub block: usize,
    pub source: Source,
}

/// The paragraphs of the page that have a source, in page order.
pub fn linked_paragraphs(dir: &Path) -> Result<Vec<LinkedParagraph>> {
    let (format, _, text) = read(dir)?;
    let prints = block_prints(format, &body_of(format, &text));
    let list = anchors::parse(&line(format, &text, ANCHORS));
    let mut out: Vec<LinkedParagraph> = linked_in(format, &text)
        .iter()
        .filter_map(|(id, source)| Some(LinkedParagraph { block: list.find(id, &prints)?, source: source.clone() }))
        .collect();
    out.sort_by_key(|p| p.block);
    out.dedup_by_key(|p| p.block);
    Ok(out)
}

/// Ties the blocks written since `old_body` (the page's body before the last save) to `source`.
/// Blocks that kept their words are left as they were. Returns how many were tied.
pub fn link_written(dir: &Path, old_body: &str, source: &Source) -> Result<usize> {
    let writer = crate::coordination::page_writer(dir)?;
    let _guard = writer.lock().map_err(|_| StoreError::invalid("the page writer is unavailable"))?;
    let (format, file, text) = read(dir)?;
    let body = body_of(format, &text);
    let new = block_prints(format, &body);
    let blocks = boxes::read(format, &body).0;
    let written: Vec<usize> = anchors::written(&block_prints(format, old_body), &new)
        .into_iter()
        // A blank line is not a note.
        .filter(|&b| blocks.get(b).is_some_and(|block| !render::blocks_to_text(std::slice::from_ref(block)).trim().is_empty()))
        .collect();
    if written.is_empty() {
        return Ok(0);
    }
    let mut list = anchors::parse(&line(format, &text, ANCHORS));
    let mut l = linked_in(format, &text);
    let mut tied = 0;
    for b in written {
        if let Some(id) = list.add(b, new[b], fresh)
            && l.link(&id, source)
        {
            tied += 1;
        }
    }
    let out = set_line(format, &text, ANCHORS, &anchors::write(&list));
    write_atomic(&file, &with_linked(format, &out, &l))?;
    Ok(tied)
}

/// Takes the source off the paragraph at `block`. True when it had one.
pub fn unlink_paragraph(dir: &Path, block: usize) -> Result<bool> {
    let writer = crate::coordination::page_writer(dir)?;
    let _guard = writer.lock().map_err(|_| StoreError::invalid("the page writer is unavailable"))?;
    let (format, file, text) = read(dir)?;
    let prints = block_prints(format, &body_of(format, &text));
    let list = anchors::parse(&line(format, &text, ANCHORS));
    let Some(id) = list.iter().find(|a| list.find(&a.id, &prints) == Some(block)).map(|a| a.id.clone()) else { return Ok(false) };
    let mut l = linked_in(format, &text);
    if !l.unlink(&id) {
        return Ok(false);
    }
    write_atomic(&file, &with_linked(format, &text, &l))?;
    Ok(true)
}

/// The page's file `old` is being replaced by `new` (a save, or a version brought back): the ids
/// move with their paragraphs, and a paragraph that went takes its id and its source with it.
pub(crate) fn follow(format: PageFormat, old: &str, new: String) -> String {
    let raw = line(format, old, ANCHORS);
    if raw.is_empty() {
        return new;
    }
    let mut list = anchors::parse(&raw);
    let gone = list.follow(&block_prints(format, &body_of(format, old)), &block_prints(format, &body_of(format, &new)));
    let out = set_line(format, &new, ANCHORS, &anchors::write(&list));
    if gone.is_empty() {
        return out;
    }
    let mut l = linked_in(format, &out);
    if l.keep_anchors(|id| !gone.iter().any(|g| g == id)) { with_linked(format, &out, &l) } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    fn page(t: &TempDir, format: PageFormat, md: &str) -> std::path::PathBuf {
        let settings = crate::settings::Settings::at(t.path().join("settings.toml"));
        let notebook = crate::ops::create_notebook(t.path(), &format!("Notebook {}", format.id()), None, &settings).expect("notebook");
        let dir = crate::ops::create_node(&notebook, "Page", notecraft_model::NodeKind::Page, Some(format), &settings).expect("page");
        let body = match format {
            PageFormat::Html => render::blocks_to_html(&notecraft_formats::markdown::parse(md)),
            PageFormat::Cmgfm => md.to_string(),
        };
        crate::page::save_body(&dir, &body).expect("body");
        dir
    }

    fn body(dir: &Path) -> String {
        crate::page::load_page(dir).expect("load").body
    }

    #[test]
    fn a_paragraph_id_survives_saves_that_move_and_edit_the_page_in_both_formats() {
        let t = TempDir::new("paragraph-ids");
        for format in [PageFormat::Html, PageFormat::Cmgfm] {
            let dir = page(&t, format, "First\n\nSecond\n\nThird\n");
            let id = anchor_paragraph(&dir, 1).expect("anchor");
            assert_eq!(anchor_paragraph(&dir, 1).expect("again"), id, "{format:?}: one id per paragraph");
            assert_eq!(find_paragraph(&dir, &id).expect("find"), Some(1));
            let add_above = |b: &str| match format {
                PageFormat::Html => b.replacen("<p>First</p>", "<p>New one</p>\n<p>New two</p>\n<p>First</p>", 1),
                PageFormat::Cmgfm => b.replacen("First", "New one\n\nNew two\n\nFirst", 1),
            };
            crate::page::save_body(&dir, &add_above(&body(&dir))).expect("save");
            assert_eq!(find_paragraph(&dir, &id).expect("find"), Some(3), "{format:?}: two lines written above it");
            crate::page::save_body(&dir, &body(&dir).replace("Second", "Second, said better")).expect("save");
            assert_eq!(find_paragraph(&dir, &id).expect("find"), Some(3), "{format:?}: edited in place");
        }
    }

    #[test]
    fn a_deleted_paragraph_takes_its_id_away() {
        let t = TempDir::new("paragraph-gone");
        for format in [PageFormat::Html, PageFormat::Cmgfm] {
            let dir = page(&t, format, "One\n\nTwo\n\nThree\n");
            let id = anchor_paragraph(&dir, 1).expect("anchor");
            let cut = match format {
                PageFormat::Html => body(&dir).replace("<p>Two</p>", ""),
                PageFormat::Cmgfm => body(&dir).replace("Two\n\n", ""),
            };
            crate::page::save_body(&dir, &cut).expect("save");
            assert_eq!(find_paragraph(&dir, &id).expect("find"), None, "{format:?}");
            assert!(page_anchors(&dir).expect("read").is_empty(), "{format:?}: the line is gone, not left empty");
        }
    }

    #[test]
    fn linked_notes_tie_what_was_written_to_the_source_and_let_it_go_with_its_paragraph() {
        let t = TempDir::new("linked-notes");
        let web = Source::from_text("https://example.org/paper").expect("web");
        for format in [PageFormat::Html, PageFormat::Cmgfm] {
            let dir = page(&t, format, "Before the session\n");
            let old = body(&dir);
            let more = match format {
                PageFormat::Html => format!("{old}\n<p>A note on the paper</p>\n<p></p>"),
                PageFormat::Cmgfm => format!("{old}\nA note on the paper\n"),
            };
            crate::page::save_body(&dir, &more).expect("save");
            assert_eq!(link_written(&dir, &old, &web).expect("link"), 1, "{format:?}: the new line, not the old or a blank one");
            let found = linked_paragraphs(&dir).expect("read");
            assert_eq!(found, vec![LinkedParagraph { block: 1, source: web.clone() }], "{format:?}");
            // A line written above moves it; the source goes with it.
            let above = match format {
                PageFormat::Html => body(&dir).replacen("<p>Before", "<p>Top line</p>\n<p>Before", 1),
                PageFormat::Cmgfm => format!("Top line\n\n{}", body(&dir)),
            };
            crate::page::save_body(&dir, &above).expect("save");
            assert_eq!(linked_paragraphs(&dir).expect("read")[0].block, 2, "{format:?}");
            assert!(unlink_paragraph(&dir, 2).expect("unlink"), "{format:?}");
            assert!(linked_paragraphs(&dir).expect("read").is_empty(), "{format:?}");
            let raw = fs::read_to_string(page_file(&dir).expect("file").1).expect("raw");
            assert!(!raw.contains("example.org"), "{format:?}: the source went with its last paragraph: {raw}");
        }
    }
}
