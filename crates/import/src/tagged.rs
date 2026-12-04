//! Sections that carry OneNote tags, read with `onenote_parser` (MPL-2.0, see ATTRIBUTION.md).
//!
//! NoteCraft's own reader and the OfficeIMO bridge both lose a tag: the To Do box and the
//! star or question mark beside a line come out as plain words. So a section with a tag in it
//! is read here instead, and a tag becomes what a person writes in NoteCraft: a To Do is a task
//! item, and every other tag that NoteCraft knows is its marker word at the start of the line
//! (see `notecraft_model::tag`). A tag NoteCraft does not know keeps its name as words in front
//! of the line, so nothing is lost.
//!
//! Text and tables are read. Pictures and embedded files are not yet, so the caller keeps the
//! other reader for a section that has them.

use notecraft_formats::markdown::{Block, Span};
use notecraft_model::Tag;
use onenote_parser::Parser;
use onenote_parser::contents::{OutlineItem, RichText, Table};
use onenote_parser::page::{Page, PageContent};
use onenote_parser::section::Section;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;

/// The box a To Do shows in a table cell, ticked or not.
const TICKED: char = '\u{2611}';
const UNTICKED: char = '\u{2610}';

/// One page of a tagged section, ready to be written.
#[derive(Clone, Debug, PartialEq)]
pub struct TaggedPage {
    pub title: String,
    /// The page's level in the section: 1 for a top-level page, 2 for a subpage, and so on.
    pub level: i32,
    pub blocks: Vec<Block>,
}

/// Reads the section at `path`. `Ok(None)` means it has no tags, so the other reader should
/// take it; `Err` means this reader could not read it. `first_row_header` is as for the other
/// reader: a CommonMark table needs its first row as the header.
pub fn read(path: &Path, first_row_header: bool) -> Result<Option<Vec<TaggedPage>>, String> {
    let text = path.to_string_lossy().into_owned();
    // The parser is third-party code fed a user's file: a panic in it costs this section, not the run.
    let parsed = panic::catch_unwind(AssertUnwindSafe(|| {
        let typed = typed_path::TypedPath::derive(&text);
        Parser::new().parse_section(typed)
    }))
    .map_err(|_| "the tag reader stopped on this section".to_string())?;
    let section: Section = parsed.map_err(|e| format!("the tag reader could not read it: {e}"))?;
    Ok(convert(&section, first_row_header))
}

/// The pages of `section`, or `None` when no line in it carries a tag.
fn convert(section: &Section, first_row_header: bool) -> Option<Vec<TaggedPage>> {
    let mut tags = 0usize;
    let pages: Vec<TaggedPage> =
        section.page_series().iter().flat_map(|series| series.pages()).map(|page| convert_page(page, first_row_header, &mut tags)).collect();
    (tags > 0).then_some(pages)
}

fn convert_page(page: &Page, first_row_header: bool, tags: &mut usize) -> TaggedPage {
    let mut blocks = Vec::new();
    for content in page.contents() {
        if let PageContent::Outline(outline) = content {
            outline_blocks(outline.items(), 0, &mut blocks, first_row_header, tags);
        }
    }
    TaggedPage { title: page.title_text().unwrap_or_default().trim().to_string(), level: page.level(), blocks }
}

fn outline_blocks(items: &[OutlineItem], depth: usize, out: &mut Vec<Block>, first_row_header: bool, tags: &mut usize) {
    for item in items {
        match item {
            OutlineItem::Group(group) => outline_blocks(group.outlines(), depth, out, first_row_header, tags),
            OutlineItem::Element(element) => {
                for content in element.contents() {
                    if let Some(rich) = content.rich_text() {
                        let (text, todo) = line_text(rich, tags);
                        push_line(&text, todo, depth, out);
                    } else if let Some(table) = content.table() {
                        table_blocks(table, depth, first_row_header, out, tags);
                    }
                }
                outline_blocks(element.children(), depth + 1, out, first_row_header, tags);
            }
        }
    }
}

/// A table. A NoteCraft table cell holds one run of words, so a table with a cell that holds
/// several lines is written as those lines instead, one after another, and every tag in them
/// keeps its line. Any other table keeps its grid.
fn table_blocks(table: &Table, depth: usize, first_row_header: bool, out: &mut Vec<Block>, tags: &mut usize) {
    // Each row's cells, and each cell's lines as (words, To Do state).
    let mut grid: Vec<Vec<Vec<(String, Option<bool>)>>> = Vec::new();
    for row in table.contents() {
        let mut cells = Vec::new();
        for cell in row.contents() {
            let mut lines = Vec::new();
            for element in cell.contents() {
                for content in element.contents() {
                    if let Some(rich) = content.rich_text() {
                        let (text, todo) = line_text(rich, tags);
                        if !text.is_empty() || todo.is_some() {
                            lines.push((text, todo));
                        }
                    }
                }
            }
            cells.push(lines);
        }
        grid.push(cells);
    }
    if grid.iter().flatten().any(|lines| lines.len() > 1) {
        for (text, todo) in grid.iter().flatten().flatten() {
            push_line(text, *todo, depth, out);
        }
        return;
    }
    let mut rows: Vec<Vec<Vec<Span>>> = grid
        .iter()
        .map(|cells| {
            cells
                .iter()
                .map(|lines| match lines.first() {
                    Some((text, Some(done))) => {
                        let mark = if *done { TICKED } else { UNTICKED };
                        vec![Span { text: format!("{mark} {text}"), ..Default::default() }]
                    }
                    Some((text, None)) => vec![Span { text: text.clone(), ..Default::default() }],
                    None => Vec::new(),
                })
                .collect()
        })
        .collect();
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    if width == 0 || rows.iter().all(|r| r.iter().all(Vec::is_empty)) {
        return;
    }
    for row in &mut rows {
        row.resize(width, Vec::new());
    }
    let head = if first_row_header && !rows.is_empty() { rows.remove(0) } else { Vec::new() };
    out.push(Block::Table { head, rows, emoji: Vec::new() });
}

/// One line of a page as a block: a task item for a To Do, a paragraph otherwise, and nothing
/// for an empty line with no To Do.
fn push_line(text: &str, todo: Option<bool>, depth: usize, out: &mut Vec<Block>) {
    let spans = vec![Span { text: text.to_string(), ..Default::default() }];
    match todo {
        Some(done) => out.push(Block::Item { ordered: false, number: 0, task: Some(done), depth, spans, emoji: Vec::new(), style: None }),
        None if !text.is_empty() => out.push(Block::Paragraph(spans, Vec::new())),
        None => {}
    }
}

/// The words of a line with its tags written in. The second value is `Some(done)` when the line
/// is a To Do. The first NoteCraft marker is written at the start; the names of tags NoteCraft
/// does not know are kept as words in front.
fn line_text(rich: &RichText, tags: &mut usize) -> (String, Option<bool>) {
    let mut todo: Option<bool> = None;
    let mut marks: Vec<Tag> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for note in rich.note_tags() {
        // A tag whose definition the file does not carry has no name to write; it is skipped.
        let Some(definition) = note.definition() else { continue };
        *tags += 1;
        let label = definition.label();
        if label == Tag::ToDo.label() {
            todo = Some(note.item_status().completed());
        } else if let Some(tag) = Tag::ALL.iter().copied().find(|t| t.label() == label) {
            if !marks.contains(&tag) {
                marks.push(tag);
            }
        } else {
            names.push(format!("{label}:"));
        }
    }
    let mut text = rich.text().trim().to_string();
    if !names.is_empty() {
        text = format!("{} {text}", names.join(" "));
    }
    if let Some(tag) = marks.first() {
        text = Tag::set(&text, Some(*tag));
    }
    (text.trim().to_string(), todo)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<TaggedPage> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tags/tags-and-todo.one");
        read(&path, false).expect("the fixture reads").expect("the fixture carries tags")
    }

    fn text(block: &Block) -> String {
        match block {
            Block::Item { spans, .. } | Block::Paragraph(spans, _) => spans.iter().map(|s| s.text.as_str()).collect(),
            _ => String::new(),
        }
    }

    #[test]
    fn to_do_lines_become_task_items_with_their_tick() {
        let tasks: Vec<(String, Option<bool>)> = fixture()[0]
            .blocks
            .iter()
            .filter_map(|b| match b {
                Block::Item { task, .. } => Some((text(b), *task)),
                _ => None,
            })
            .collect();
        // The fixture lists the To Do pair in the body, and its table, whose cell holds the lines,
        // has them again as lines of their own.
        let pair = [("Todo".to_string(), Some(false)), ("Done".to_string(), Some(true))];
        assert_eq!(tasks, [pair.clone(), pair].concat());
    }

    #[test]
    fn a_tag_known_to_notecraft_is_written_as_its_marker_word_at_the_start_of_the_line() {
        let lines: Vec<String> = fixture()[0].blocks.iter().map(text).collect();
        assert!(lines.contains(&"#important Important".to_string()), "{lines:?}");
        assert!(lines.contains(&"#remember Remember for later".to_string()), "{lines:?}");
        assert!(lines.contains(&"#critical Critical".to_string()), "{lines:?}");
    }

    #[test]
    fn a_table_line_keeps_its_tag_as_a_line_of_its_own() {
        let lines: Vec<String> = fixture()[0].blocks.iter().map(text).collect();
        assert!(lines.iter().filter(|l| *l == "#important Important").count() >= 2, "{lines:?}");
    }

    #[test]
    fn a_tag_notecraft_does_not_know_keeps_its_name_as_words() {
        let lines: Vec<String> = fixture()[0].blocks.iter().map(text).collect();
        assert!(lines.contains(&"Movie to see: Movie".to_string()), "{lines:?}");
    }

    #[test]
    fn the_page_keeps_its_title() {
        assert_eq!(fixture()[0].title, "Test Tags");
    }
}
