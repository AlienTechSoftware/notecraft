//! The Obsidian vault importer, run on real vaults built in temporary folders.
//!
//! Each test writes a small vault of `.md` files and pictures, imports it, and reads back the
//! notebook folders the importer wrote. Pages are checked in both page formats where the content
//! matters. Links between pages are followed with the store's own link resolver, the one the
//! window uses, so a link that passes here is one a reader can click.

use notecraft_formats::html;
use notecraft_formats::markdown::{self, Block, Span};
use notecraft_import::Existing;
use notecraft_import::obsidian::{ObsidianOptions, import_vault};
use notecraft_model::{NodeKind, PageFormat};
use notecraft_store::links::{self, Link};
use notecraft_store::page::load_page;
use notecraft_store::testing::TempDir;
use notecraft_store::tree::{child_dirs, read_node};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const PIXEL: &[u8] = include_bytes!("fixtures/synthetic-pixel.png");
const FORMATS: [PageFormat; 2] = [PageFormat::Html, PageFormat::Cmgfm];

fn write(root: &Path, rel: &str, bytes: &[u8]) {
    let path = root.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create folder");
    }
    fs::write(path, bytes).expect("write file");
}

/// A vault with every shape the importer maps: root notes, a folder of notes, a folder with
/// subfolders, Obsidian's own folders, a canvas, pictures in three places and links between notes.
fn sample_vault(root: &Path) {
    write(root, ".obsidian/app.json", b"{}");
    write(root, ".obsidian/workspace.md", b"# not a note");
    write(root, ".trash/Old.md", b"deleted note");
    write(root, ".hidden/Secret.md", b"hidden note");
    write(root, "Board.canvas", b"{\"nodes\":[]}");

    write(
        root,
        "Home.md",
        b"---\ntags: [start, home]\naliases: [Index]\n---\n# Home\n\nSee [[Kickoff]] and [[Kickoff|the kickoff]].\n\nAlso [[Kickoff#Agenda]] and [[Missing note]].\n\n![[root-pic.png]]\n",
    );
    write(root, "root-pic.png", PIXEL);

    write(
        root,
        "Work/Kickoff.md",
        b"## Agenda\n\n- [x] Confirm scope\n\n![[pic.png|300]]\n\nInline ![[far.png]] picture.\n\n[spec](files/spec%20one.pdf)\n",
    );
    write(root, "Work/pic.png", PIXEL);
    write(root, "Work/files/spec one.pdf", b"%PDF-1.4 synthetic");
    write(root, "Attachments/far.png", PIXEL);

    write(root, "Projects/Roadmap.md", b"Back to [[Home]].\n\n![relative](../Attachments/far.png)\n");
    write(root, "Projects/Alpha/Plan.md", b"Plan for alpha. Link to [[Projects/Roadmap|roadmap]].\n");
    write(root, "Projects/Beta/Plan.md", b"Plan for beta.\n");
}

fn find_child(parent: &Path, title: &str, kind: NodeKind) -> Option<PathBuf> {
    child_dirs(parent).into_iter().find(|d| read_node(d).is_some_and(|n| n.kind == kind && n.title == title))
}

fn child(parent: &Path, title: &str, kind: NodeKind) -> PathBuf {
    find_child(parent, title, kind).unwrap_or_else(|| panic!("no {kind:?} named {title} in {}", parent.display()))
}

/// The page's blocks, read the same way for both formats.
fn blocks_of(page_dir: &Path) -> Vec<Block> {
    let page = load_page(page_dir).expect("load page");
    match page.format {
        PageFormat::Html => markdown::parse(&html::to_markdown(&page.body)),
        PageFormat::Cmgfm => markdown::parse(&page.body),
    }
}

fn spans_of(blocks: &[Block]) -> Vec<Span> {
    let mut out = Vec::new();
    for b in blocks {
        match b {
            Block::Heading { spans, .. } | Block::Paragraph(spans, _) | Block::Item { spans, .. } | Block::Quote(spans, _) => {
                out.extend(spans.iter().cloned());
            }
            Block::Table { head, rows, .. } => {
                for cell in head.iter().chain(rows.iter().flatten()) {
                    out.extend(cell.iter().cloned());
                }
            }
            _ => {}
        }
    }
    out
}

fn text_of(blocks: &[Block]) -> String {
    let mut out = String::new();
    for b in blocks {
        match b {
            Block::Code { text, .. } => out.push_str(text),
            _ => {
                for s in spans_of(std::slice::from_ref(b)) {
                    out.push_str(&s.text);
                }
            }
        }
        out.push('\n');
    }
    out
}

/// Every link on the page, as (text, target).
fn links_of(page_dir: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut in_link = false;
    for s in spans_of(&blocks_of(page_dir)) {
        match s.link {
            Some(target) => {
                match out.last_mut() {
                    Some((text, last)) if in_link && *last == target => text.push_str(&s.text),
                    _ => out.push((s.text, target)),
                }
                in_link = true;
            }
            None => in_link = false,
        }
    }
    out
}

/// Every picture on the page: (source, width).
fn images_of(page_dir: &Path) -> Vec<(String, Option<f32>)> {
    let blocks = blocks_of(page_dir);
    let mut out: Vec<(String, Option<f32>)> = Vec::new();
    for b in &blocks {
        if let Block::Image { src, width, .. } = b {
            out.push((src.clone(), *width));
        }
    }
    for s in spans_of(&blocks) {
        if let Some(src) = s.image {
            out.push((src, None));
        }
    }
    out
}

fn resolve(dest: &Path, page_dir: &Path, href: &str) -> Link {
    links::resolve(dest, page_dir, href)
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).expect("read dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.insert(path.strip_prefix(root).expect("inside").to_path_buf(), fs::read(&path).expect("read"));
            }
        }
    }
    out
}

fn import(vault: &Path, dest: &Path, format: PageFormat) -> notecraft_import::obsidian::ObsidianReport {
    let mut options = ObsidianOptions::new(vault, dest);
    options.format = format;
    import_vault(&options, &mut |_| {}).expect("import")
}

#[test]
fn the_vault_becomes_a_notebook_of_sections_groups_and_pages() {
    for format in FORMATS {
        let tmp = TempDir::new("obsidian_tree");
        let vault = tmp.path().join("My Vault");
        let dest = tmp.path().join("notebooks");
        sample_vault(&vault);
        let report = import(&vault, &dest, format);

        let nb = child(&dest, "My Vault", NodeKind::Notebook);
        let notes = child(&nb, "Notes", NodeKind::Section);
        child(&notes, "Home", NodeKind::Page);
        let work = child(&nb, "Work", NodeKind::Section);
        child(&work, "Kickoff", NodeKind::Page);
        let projects = child(&nb, "Projects", NodeKind::SectionGroup);
        let alpha = child(&projects, "Alpha", NodeKind::Section);
        let beta = child(&projects, "Beta", NodeKind::Section);
        child(&alpha, "Plan", NodeKind::Page);
        child(&beta, "Plan", NodeKind::Page);
        let loose = child(&projects, "Notes", NodeKind::Section);
        child(&loose, "Roadmap", NodeKind::Page);
        assert!(find_child(&nb, "Attachments", NodeKind::Section).is_none(), "a folder with no notes makes nothing");

        assert_eq!(report.notebooks_made, 1, "{format:?}");
        assert_eq!(report.pages, 5, "{format:?}");
        assert_eq!(report.sections_imported, 5, "{format:?}");
        let tree = read_node(&nb).expect("notebook node");
        assert_eq!(tree.title, "My Vault");
    }
}

#[test]
fn obsidian_folders_dot_folders_and_canvases_are_skipped() {
    let tmp = TempDir::new("obsidian_skip");
    let vault = tmp.path().join("Vault");
    let dest = tmp.path().join("notebooks");
    sample_vault(&vault);
    let report = import(&vault, &dest, PageFormat::Cmgfm);

    let nb = child(&dest, "Vault", NodeKind::Notebook);
    for name in ["workspace", "Old", "Secret", ".obsidian", ".trash", ".hidden", "Board"] {
        let found = snapshot(&nb).keys().any(|p| p.components().any(|c| c.as_os_str().to_string_lossy().eq_ignore_ascii_case(name)));
        assert!(!found, "{name} must not be imported");
    }
    assert_eq!(report.canvases_skipped, 1);
}

#[test]
fn embedded_pictures_are_copied_into_the_page_assets() {
    for format in FORMATS {
        let tmp = TempDir::new("obsidian_pictures");
        let vault = tmp.path().join("Vault");
        let dest = tmp.path().join("notebooks");
        sample_vault(&vault);
        let report = import(&vault, &dest, format);

        let nb = child(&dest, "Vault", NodeKind::Notebook);
        let home = child(&child(&nb, "Notes", NodeKind::Section), "Home", NodeKind::Page);
        assert_eq!(images_of(&home), vec![("assets/root-pic.png".to_string(), None)], "{format:?}");
        assert_eq!(fs::read(home.join("assets/root-pic.png")).expect("copied"), PIXEL);

        let kickoff = child(&child(&nb, "Work", NodeKind::Section), "Kickoff", NodeKind::Page);
        let pics = images_of(&kickoff);
        assert!(pics.contains(&("assets/pic.png".to_string(), Some(300.0))), "next to the note, with its width, {format:?}: {pics:?}");
        assert!(pics.iter().any(|(src, _)| src == "assets/far.png"), "found by name elsewhere, {format:?}: {pics:?}");
        assert_eq!(fs::read(kickoff.join("assets/pic.png")).expect("copied"), PIXEL);
        assert_eq!(fs::read(kickoff.join("assets/far.png")).expect("copied"), PIXEL);

        assert!(report.images >= 4, "{format:?}: {}", report.images);
    }
}

#[test]
fn a_standard_markdown_image_with_a_relative_path_is_copied() {
    for format in FORMATS {
        let tmp = TempDir::new("obsidian_relative_image");
        let vault = tmp.path().join("Vault");
        let dest = tmp.path().join("notebooks");
        sample_vault(&vault);
        import(&vault, &dest, format);

        let nb = child(&dest, "Vault", NodeKind::Notebook);
        let roadmap = child(&child(&child(&nb, "Projects", NodeKind::SectionGroup), "Notes", NodeKind::Section), "Roadmap", NodeKind::Page);
        assert_eq!(images_of(&roadmap), vec![("assets/far.png".to_string(), None)], "{format:?}");
        assert_eq!(fs::read(roadmap.join("assets/far.png")).expect("copied"), PIXEL);
    }
}

#[test]
fn a_linked_file_is_attached_and_the_link_points_at_it() {
    for format in FORMATS {
        let tmp = TempDir::new("obsidian_file_link");
        let vault = tmp.path().join("Vault");
        let dest = tmp.path().join("notebooks");
        sample_vault(&vault);
        let report = import(&vault, &dest, format);

        let nb = child(&dest, "Vault", NodeKind::Notebook);
        let kickoff = child(&child(&nb, "Work", NodeKind::Section), "Kickoff", NodeKind::Page);
        let links = links_of(&kickoff);
        let (_, target) = links.iter().find(|(text, _)| text == "spec").unwrap_or_else(|| panic!("{format:?}: {links:?}"));
        assert!(matches!(resolve(&dest, &kickoff, target), Link::File(_)), "{format:?}: {target}");
        assert_eq!(fs::read(kickoff.join(target)).expect("attached"), b"%PDF-1.4 synthetic");
        assert_eq!(report.files, 1, "{format:?}");
    }
}

#[test]
fn a_missing_embed_is_counted_and_the_import_goes_on() {
    let tmp = TempDir::new("obsidian_missing_embed");
    let vault = tmp.path().join("Vault");
    let dest = tmp.path().join("notebooks");
    write(&vault, "A.md", b"Before\n\n![[nowhere.png]]\n\nAfter\n");
    write(&vault, "B.md", b"Second note\n");
    let report = import(&vault, &dest, PageFormat::Cmgfm);

    assert_eq!(report.missing_files, 1);
    assert_eq!(report.pages, 2);
    let nb = child(&dest, "Vault", NodeKind::Notebook);
    let a = child(&child(&nb, "Notes", NodeKind::Section), "A", NodeKind::Page);
    let text = text_of(&blocks_of(&a));
    assert!(text.contains("Before") && text.contains("After") && text.contains("nowhere.png"), "{text}");
}

#[test]
fn wikilinks_become_links_to_the_other_page() {
    for format in FORMATS {
        let tmp = TempDir::new("obsidian_wikilinks");
        let vault = tmp.path().join("Vault");
        let dest = tmp.path().join("notebooks");
        sample_vault(&vault);
        let report = import(&vault, &dest, format);

        let nb = child(&dest, "Vault", NodeKind::Notebook);
        let home = child(&child(&nb, "Notes", NodeKind::Section), "Home", NodeKind::Page);
        let kickoff = child(&child(&nb, "Work", NodeKind::Section), "Kickoff", NodeKind::Page);
        let projects = child(&nb, "Projects", NodeKind::SectionGroup);
        let roadmap = child(&child(&projects, "Notes", NodeKind::Section), "Roadmap", NodeKind::Page);
        let alpha_plan = child(&child(&projects, "Alpha", NodeKind::Section), "Plan", NodeKind::Page);

        let links = links_of(&home);
        let texts: Vec<&str> = links.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(texts, vec!["Kickoff", "the kickoff", "Kickoff > Agenda"], "{format:?}: {links:?}");
        for (text, target) in &links {
            assert_eq!(resolve(&dest, &home, target), Link::Node(kickoff.clone()), "{format:?}: {text} -> {target}");
        }

        let back = links_of(&roadmap);
        assert_eq!(back.len(), 1, "{format:?}: {back:?}");
        assert_eq!(resolve(&dest, &roadmap, &back[0].1), Link::Node(home.clone()), "{format:?}");

        let by_path = links_of(&alpha_plan);
        assert_eq!(by_path.len(), 1, "{format:?}: {by_path:?}");
        assert_eq!(by_path[0].0, "roadmap");
        assert_eq!(resolve(&dest, &alpha_plan, &by_path[0].1), Link::Node(roadmap.clone()), "{format:?}");

        assert_eq!(report.links, 5, "{format:?}");
    }
}

#[test]
fn a_wikilink_to_a_missing_note_is_plain_text() {
    for format in FORMATS {
        let tmp = TempDir::new("obsidian_missing_link");
        let vault = tmp.path().join("Vault");
        let dest = tmp.path().join("notebooks");
        sample_vault(&vault);
        let report = import(&vault, &dest, format);

        let nb = child(&dest, "Vault", NodeKind::Notebook);
        let home = child(&child(&nb, "Notes", NodeKind::Section), "Home", NodeKind::Page);
        let text = text_of(&blocks_of(&home));
        assert!(text.contains("Missing note"), "{format:?}: {text}");
        assert!(!text.contains("[["), "{format:?}: {text}");
        assert!(links_of(&home).iter().all(|(t, _)| t != "Missing note"), "{format:?}");
        assert_eq!(report.unresolved_links, 1, "{format:?}");
    }
}

#[test]
fn front_matter_is_taken_off_the_page() {
    for format in FORMATS {
        let tmp = TempDir::new("obsidian_front_matter");
        let vault = tmp.path().join("Vault");
        let dest = tmp.path().join("notebooks");
        sample_vault(&vault);
        import(&vault, &dest, format);

        let nb = child(&dest, "Vault", NodeKind::Notebook);
        let home = child(&child(&nb, "Notes", NodeKind::Section), "Home", NodeKind::Page);
        let blocks = blocks_of(&home);
        let text = text_of(&blocks);
        assert!(!text.contains("aliases") && !text.contains("tags:") && !text.contains("---"), "{format:?}: {text}");
        assert!(matches!(blocks.first(), Some(Block::Heading { level: 1, .. })), "{format:?}: {blocks:?}");
    }
}

#[test]
fn comments_are_removed_and_highlights_are_kept() {
    for format in FORMATS {
        let tmp = TempDir::new("obsidian_comments");
        let vault = tmp.path().join("Vault");
        let dest = tmp.path().join("notebooks");
        write(
            &vault,
            "Note.md",
            b"Keep this %%but not this%% and ==this is marked== here.\n\n%%\nA block comment\nover lines\n%%\n\nLast line ^block-1\n",
        );
        import(&vault, &dest, format);

        let nb = child(&dest, "Vault", NodeKind::Notebook);
        let page = child(&child(&nb, "Notes", NodeKind::Section), "Note", NodeKind::Page);
        let blocks = blocks_of(&page);
        let text = text_of(&blocks);
        assert!(!text.contains("but not this") && !text.contains("block comment") && !text.contains("%%"), "{format:?}: {text}");
        assert!(text.contains("Keep this") && text.contains("here."), "{format:?}: {text}");
        assert!(text.contains("Last line") && !text.contains("^block-1"), "{format:?}: {text}");
        let marked = spans_of(&blocks).into_iter().find(|s| s.text == "this is marked").unwrap_or_else(|| panic!("{format:?}: {blocks:?}"));
        assert!(marked.highlight.is_some(), "{format:?}");
        assert!(!text.contains("=="), "{format:?}: {text}");
    }
}

#[test]
fn code_keeps_its_wikilinks_and_marks_as_written() {
    for format in FORMATS {
        let tmp = TempDir::new("obsidian_code");
        let vault = tmp.path().join("Vault");
        let dest = tmp.path().join("notebooks");
        write(&vault, "Other.md", b"other\n");
        write(&vault, "Note.md", b"Inline `[[Other]] ==x== %%y%%` code.\n\n```\n[[Other]] ![[pic.png]] ==z== %%w%%\n```\n");
        let report = import(&vault, &dest, format);

        let nb = child(&dest, "Vault", NodeKind::Notebook);
        let page = child(&child(&nb, "Notes", NodeKind::Section), "Note", NodeKind::Page);
        let blocks = blocks_of(&page);
        let code_text: String = spans_of(&blocks).iter().filter(|s| s.code).map(|s| s.text.clone()).collect();
        assert_eq!(code_text, "[[Other]] ==x== %%y%%", "{format:?}: {blocks:?}");
        let fenced = blocks.iter().find_map(|b| if let Block::Code { text, .. } = b { Some(text.clone()) } else { None });
        assert_eq!(fenced.as_deref().map(str::trim_end), Some("[[Other]] ![[pic.png]] ==z== %%w%%"), "{format:?}");
        assert!(links_of(&page).is_empty(), "{format:?}");
        assert_eq!(report.missing_files, 0, "{format:?}");
    }
}

#[test]
fn a_note_embed_becomes_a_link_to_that_page() {
    for format in FORMATS {
        let tmp = TempDir::new("obsidian_note_embed");
        let vault = tmp.path().join("Vault");
        let dest = tmp.path().join("notebooks");
        write(&vault, "Other.md", b"other\n");
        write(&vault, "Note.md", b"![[Other]]\n");
        import(&vault, &dest, format);

        let nb = child(&dest, "Vault", NodeKind::Notebook);
        let notes = child(&nb, "Notes", NodeKind::Section);
        let page = child(&notes, "Note", NodeKind::Page);
        let other = child(&notes, "Other", NodeKind::Page);
        let links = links_of(&page);
        assert_eq!(links.len(), 1, "{format:?}: {links:?}");
        assert_eq!(resolve(&dest, &page, &links[0].1), Link::Node(other), "{format:?}");
    }
}

#[test]
fn a_dry_run_writes_nothing_and_counts_the_same() {
    let tmp = TempDir::new("obsidian_dry_run");
    let vault = tmp.path().join("Vault");
    let dest = tmp.path().join("notebooks");
    sample_vault(&vault);
    let mut options = ObsidianOptions::new(&vault, &dest);
    options.dry_run = true;
    let report = import_vault(&options, &mut |_| {}).expect("dry run");
    assert!(report.dry_run);
    assert!(!dest.exists() || child_dirs(&dest).is_empty(), "a dry run writes nothing");
    assert_eq!((report.notebooks_made, report.sections_imported, report.pages), (1, 5, 5));
}

#[test]
fn existing_skip_leaves_the_notebook_and_replace_replaces_it() {
    let tmp = TempDir::new("obsidian_existing");
    let vault = tmp.path().join("Vault");
    let dest = tmp.path().join("notebooks");
    write(&vault, "First.md", b"first\n");
    import(&vault, &dest, PageFormat::Cmgfm);

    write(&vault, "Second.md", b"second\n");
    let report = import(&vault, &dest, PageFormat::Cmgfm);
    assert_eq!(report.notebooks_made, 0);
    assert_eq!(report.skipped.len(), 1);
    let nb = child(&dest, "Vault", NodeKind::Notebook);
    assert!(find_child(&child(&nb, "Notes", NodeKind::Section), "Second", NodeKind::Page).is_none(), "skip leaves it alone");

    let mut options = ObsidianOptions::new(&vault, &dest);
    options.format = PageFormat::Cmgfm;
    options.existing = Existing::Replace;
    let report = import_vault(&options, &mut |_| {}).expect("replace");
    assert_eq!(report.notebooks_made, 1);
    let notebooks: Vec<PathBuf> = child_dirs(&dest).into_iter().filter(|d| read_node(d).is_some_and(|n| n.kind == NodeKind::Notebook)).collect();
    assert_eq!(notebooks.len(), 1, "replace leaves one notebook");
    let notes = child(&notebooks[0], "Notes", NodeKind::Section);
    child(&notes, "First", NodeKind::Page);
    child(&notes, "Second", NodeKind::Page);
}

#[test]
fn the_vault_is_not_changed() {
    let tmp = TempDir::new("obsidian_read_only");
    let vault = tmp.path().join("Vault");
    let dest = tmp.path().join("notebooks");
    sample_vault(&vault);
    let before = snapshot(&vault);
    import(&vault, &dest, PageFormat::Html);
    import(&vault, &dest, PageFormat::Cmgfm);
    assert_eq!(snapshot(&vault), before);
}

#[test]
fn a_missing_folder_or_a_vault_with_no_notes_is_an_error() {
    let tmp = TempDir::new("obsidian_errors");
    let dest = tmp.path().join("notebooks");
    let missing = tmp.path().join("nowhere");
    let err = import_vault(&ObsidianOptions::new(&missing, &dest), &mut |_| {}).expect_err("missing folder");
    assert!(err.contains("nowhere"), "{err}");

    let empty = tmp.path().join("Empty");
    write(&empty, "pic.png", PIXEL);
    write(&empty, ".obsidian/app.json", b"{}");
    let err = import_vault(&ObsidianOptions::new(&empty, &dest), &mut |_| {}).expect_err("no notes");
    assert!(err.contains("no notes"), "{err}");
    assert!(!dest.exists() || child_dirs(&dest).is_empty());
}

#[test]
fn the_notebook_option_names_the_notebook_and_only_filters() {
    let tmp = TempDir::new("obsidian_options");
    let vault = tmp.path().join("Vault");
    let dest = tmp.path().join("notebooks");
    sample_vault(&vault);
    let mut options = ObsidianOptions::new(&vault, &dest);
    options.notebook = Some("Imported".to_string());
    options.only = vec!["alpha".to_string()];
    let report = import_vault(&options, &mut |_| {}).expect("import");
    assert_eq!(report.pages, 1);
    let nb = child(&dest, "Imported", NodeKind::Notebook);
    let projects = child(&nb, "Projects", NodeKind::SectionGroup);
    child(&child(&projects, "Alpha", NodeKind::Section), "Plan", NodeKind::Page);
    assert!(find_child(&projects, "Beta", NodeKind::Section).is_none());
    assert!(find_child(&nb, "Work", NodeKind::Section).is_none());
}

#[test]
fn a_callout_keeps_its_title_and_body_without_the_marker() {
    for format in FORMATS {
        let tmp = TempDir::new("obsidian_callout");
        let vault = tmp.path().join("Vault");
        let dest = tmp.path().join("notebooks");
        write(&vault, "Note.md", b"> [!warning] Careful now\n> The body.\n\n> [!tip]-\n> Folded body.\n");
        import(&vault, &dest, format);

        let nb = child(&dest, "Vault", NodeKind::Notebook);
        let page = child(&child(&nb, "Notes", NodeKind::Section), "Note", NodeKind::Page);
        let quotes: Vec<String> = blocks_of(&page)
            .iter()
            .filter_map(|b| if let Block::Quote(spans, _) = b { Some(spans.iter().map(|s| s.text.as_str()).collect()) } else { None })
            .collect();
        assert_eq!(quotes, vec!["Careful now", "The body.", "Tip", "Folded body."], "{format:?}");
    }
}

#[test]
fn keep_imports_beside_a_notebook_of_the_same_name_and_reports_where() {
    let tmp = TempDir::new("obsidian_keep");
    let vault = tmp.path().join("Vault");
    let dest = tmp.path().join("notebooks");
    write(&vault, "First.md", b"first\n");
    let first = import(&vault, &dest, PageFormat::Cmgfm);
    let first_dir = first.notebook.clone().expect("the notebook made");
    assert_eq!(first_dir, child(&dest, "Vault", NodeKind::Notebook));

    let mut options = ObsidianOptions::new(&vault, &dest);
    options.existing = Existing::Keep;
    let second = import_vault(&options, &mut |_| {}).expect("keep");
    let second_dir = second.notebook.clone().expect("the notebook made");
    assert_eq!(second_dir, child(&dest, "Vault (2)", NodeKind::Notebook));
    assert_ne!(first_dir, second_dir);

    let mut dry = ObsidianOptions::new(&vault, &dest);
    dry.dry_run = true;
    assert_eq!(import_vault(&dry, &mut |_| {}).expect("dry run").notebook, None, "a dry run makes nothing");
}

#[test]
fn missing_files_are_listed_in_the_notebook_by_note() {
    let tmp = TempDir::new("obsidian_missing_list");
    let vault = tmp.path().join("Vault");
    let dest = tmp.path().join("notebooks");
    write(&vault, "Work/A.md", b"![[gone.png]]\n\n![old](pics/old.jpg)\n\n![[here.png]]\n");
    write(&vault, "B.md", b"Inline ![[lost.pdf]] file.\n");
    write(&vault, "C.md", b"Nothing missing.\n");
    write(&vault, "here.png", PIXEL);
    let report = import(&vault, &dest, PageFormat::Cmgfm);

    assert_eq!(report.missing_files, 3);
    assert!(report.to_string().contains("missing-files.txt"), "{report}");
    let nb = report.notebook.clone().expect("notebook");
    let list = fs::read_to_string(nb.join("missing-files.txt")).expect("the list");
    let b = list.find("B.md").expect("B listed");
    let a = list.find("Work/A.md").expect("A listed");
    assert!(b < a, "notes in path order:\n{list}");
    for name in ["gone.png", "pics/old.jpg", "lost.pdf"] {
        assert!(list.contains(name), "{name} in:\n{list}");
    }
    assert!(!list.contains("here.png") && !list.contains("C.md"), "{list}");

    let clean = tmp.path().join("Clean");
    write(&clean, "Only.md", b"text\n");
    let report = import(&clean, &dest, PageFormat::Cmgfm);
    assert!(!report.notebook.expect("notebook").join("missing-files.txt").exists(), "no list when nothing is missing");
}

#[test]
fn a_link_with_an_old_folder_path_finds_the_note_by_name() {
    for format in FORMATS {
        let tmp = TempDir::new("obsidian_moved");
        let vault = tmp.path().join("Vault");
        let dest = tmp.path().join("notebooks");
        write(&vault, "Gear/Ammo/9mm.md", b"near\n");
        write(&vault, "Old/Deep/Firearms/Ammo/9mm.md", b"deeper\n");
        write(&vault, "Shop/List.md", b"Buy [[Gone/Folder/Ammo/9mm|9mm]] and [[Gone/Firearms/Ammo/9mm]] and [[Gone/Nothing]].\n");
        let report = import(&vault, &dest, format);

        let nb = child(&dest, "Vault", NodeKind::Notebook);
        let list = child(&child(&nb, "Shop", NodeKind::Section), "List", NodeKind::Page);
        let near = child(&child(&child(&nb, "Gear", NodeKind::SectionGroup), "Ammo", NodeKind::Section), "9mm", NodeKind::Page);
        let deeper = child(
            &child(
                &child(&child(&child(&nb, "Old", NodeKind::SectionGroup), "Deep", NodeKind::SectionGroup), "Firearms", NodeKind::SectionGroup),
                "Ammo",
                NodeKind::Section,
            ),
            "9mm",
            NodeKind::Page,
        );
        let links = links_of(&list);
        assert_eq!(links.len(), 2, "{format:?}: {links:?}");
        assert_eq!(resolve(&dest, &list, &links[0].1), Link::Node(near), "{format:?}: the nearest of equal matches");
        assert_eq!(resolve(&dest, &list, &links[1].1), Link::Node(deeper), "{format:?}: the one sharing the most folders");
        assert_eq!(report.unresolved_links, 1, "{format:?}");
    }
}

#[test]
fn a_long_single_child_chain_plans_in_linear_time() {
    // Thirty folders, each holding only the next, with a note at the bottom.
    // Planning used to ask every subfolder twice, so the work doubled at each
    // level and a chain like this looked hung before any page was written.
    let tmp = TempDir::new("obsidian_deep_chain");
    let vault = tmp.path().join("Vault");
    let dest = tmp.path().join("notebooks");
    let rel = format!("{}/Note.md", vec!["f"; 30].join("/"));
    write(&vault, &rel, b"deep\n");

    let report = import(&vault, &dest, PageFormat::Html);
    assert_eq!(report.pages, 1);
    assert_eq!(report.sections_imported, 1);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
}

#[test]
fn a_folder_holding_one_section_is_a_group_not_a_section() {
    // Outer has no notes of its own, only Inner, which plans as a section.
    // That makes Outer a group holding Inner, not a section named Outer.
    let tmp = TempDir::new("obsidian_group_of_one");
    let vault = tmp.path().join("Vault");
    let dest = tmp.path().join("notebooks");
    write(&vault, "Outer/Inner/Note.md", b"hello\n");

    let report = import(&vault, &dest, PageFormat::Html);
    assert_eq!(report.pages, 1);
    let nb = child(&dest, "Vault", NodeKind::Notebook);
    let outer = child(&nb, "Outer", NodeKind::SectionGroup);
    let inner = child(&outer, "Inner", NodeKind::Section);
    let _note = child(&inner, "Note", NodeKind::Page);
}

#[test]
fn notes_past_the_depth_cap_are_named_in_the_report() {
    // A note 66 folders deep is past the walk's depth cap. It still does not
    // import, but the report now names the folder that was left out.
    let tmp = TempDir::new("obsidian_too_deep");
    let vault = tmp.path().join("Vault");
    let dest = tmp.path().join("notebooks");
    write(&vault, "Home.md", b"home\n");
    let rel = format!("{}/Note.md", vec!["f"; 66].join("/"));
    write(&vault, &rel, b"too deep\n");

    let report = import(&vault, &dest, PageFormat::Html);
    assert_eq!(report.pages, 1);
    assert_eq!(report.skipped.len(), 1, "{:?}", report.skipped);
    assert_eq!(report.skipped[0].reason, "nested too deeply");
    assert_eq!(report.skipped[0].label.split('/').count(), 65, "{}", report.skipped[0].label);
}
