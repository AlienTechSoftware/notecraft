//! One OneNote notebook into the notebooks folder: what the window's Import does (issue #19).
//!
//! NoteCraft's native reader brings over supported sections with their pages, sub-pages,
//! pictures and attached files. A section it cannot read is reported with a recovery step.
//! Nothing is made until a section arrives: a notebook or a section group that would hold
//! nothing never appears, and whatever could not be brought over is named in the result and in
//! `import-errors.txt` beside the notebook.

use crate::package::Scratch;
use crate::{Event, Options, Report, Skipped, child_by_title, clean_title, discover, run};
use notecraft_model::{NodeKind, PageFormat};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// Progress reported while a notebook import is being materialized.
#[derive(Clone, Debug)]
pub enum Progress {
    Found {
        total: usize,
    },
    /// The actual notebook folder chosen by the importer, including collision suffixes.
    Destination {
        path: PathBuf,
    },
    Section {
        index: usize,
        total: usize,
        label: String,
    },
}

/// Imports `source` (a notebook folder, a `.one` section, a notebook's `.onetoc2` or a
/// `.onepkg` package) as one new notebook under `notebooks`. Unsupported source types fail
/// before any destination is created. The notebook's folder is reported through
/// [`Progress::Destination`] once it exists.
pub fn import(
    source: &Path,
    notebooks: &Path,
    format: PageFormat,
    cancelled: &Arc<AtomicBool>,
    progress: &mut impl FnMut(Progress),
) -> Result<String, String> {
    import_inner(source, notebooks, format, cancelled, progress)
}

/// A folder, or a OneNote file type this importer understands.
fn is_supported_source(source: &Path) -> bool {
    source.is_dir()
        || crate::package::is_package(source)
        || source.extension().is_some_and(|e| ["one", "onetoc2", "onepkg"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

fn import_inner(
    source: &Path,
    notebooks: &Path,
    format: PageFormat,
    cancelled: &Arc<AtomicBool>,
    progress: &mut impl FnMut(Progress),
) -> Result<String, String> {
    if !source.exists() {
        return Err(format!("{} does not exist", source.display()));
    }
    if !is_supported_source(source) {
        return Err(format!(
            "unsupported OneNote import source {}: choose a folder of .one sections, one .one section, a .onetoc2 table of contents, or a .onepkg package",
            source.display()
        ));
    }
    // What is read, and what the notebook is called.
    let mut _unpacked: Option<Scratch> = None;
    let (folder, name) = if crate::package::is_package(source) {
        let scratch = Scratch::new()?;
        let stem = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let folder = scratch.path.join("notebook");
        crate::package::unpack(source, &folder)?;
        _unpacked = Some(scratch);
        (folder, stem)
    } else if source.is_file() && source.extension().is_some_and(|e| e.eq_ignore_ascii_case("onetoc2")) {
        // A notebook's table of contents stands for the folder it is in.
        let folder = source.parent().unwrap_or(source).to_path_buf();
        let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        (folder, name)
    } else if source.is_file() {
        // One section: a notebook of that name holding it.
        let file_name = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        (source.to_path_buf(), discover::parse_file_name(&file_name).0)
    } else {
        (source.to_path_buf(), source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
    };
    let title = unique_title(notebooks, &clean_title(&name, "OneNote import"));

    let mut options = Options::new(&folder, notebooks);
    options.format = format;
    options.notebook = Some(title.clone());
    options.cancelled = Some(Arc::clone(cancelled));
    let report = {
        let mut relay = |event: &Event| match event {
            Event::Found { sections, .. } => progress(Progress::Found { total: *sections }),
            Event::Section { index, total, label } => progress(Progress::Section { index: *index, total: *total, label: (*label).to_string() }),
            Event::Done => {}
        };
        run(&options, &mut relay)?
    };

    let Some(notebook) = child_by_title(notebooks, &title, NodeKind::Notebook) else {
        // Nothing arrived, so nothing was made.
        if report.cancelled {
            return Err("the import was cancelled before any section was brought over".to_string());
        }
        if report.sections_planned == 0 {
            return Err(format!("no OneNote sections (.one files) were found in {}", source.display()));
        }
        return Err(format!(
            "no section could be imported from {}: {}. NoteCraft's native reader could not read the listed sections. \
             Open each unreadable section in OneNote and save it as a .one section, then retry. \
             Unlock password-protected sections first. No empty notebook was created.",
            source.display(),
            not_imported(&report.skipped)
        ));
    };
    progress(Progress::Destination { path: notebook.clone() });
    if !report.skipped.is_empty() {
        let lines: Vec<String> = report.skipped.iter().map(|s| format!("{}: {}", s.label, s.reason)).collect();
        let text = format!(
            "Not imported from {}\n{}\n\nResolve each listed reason and retry. Open unreadable sections in OneNote and save them as .one sections; unlock password-protected sections first.\n",
            source.display(),
            lines.join("\n")
        );
        fs::write(notebook.join("import-errors.txt"), text).map_err(|e| format!("cannot write the import error report: {e}"))?;
    }
    Ok(summary(&title, &report))
}

/// `title`, or `title (2)`, `title (3)` …: the first no notebook in `notebooks` is called.
fn unique_title(notebooks: &Path, title: &str) -> String {
    if child_by_title(notebooks, title, NodeKind::Notebook).is_none() {
        return title.to_string();
    }
    (2..10_000)
        .map(|n| format!("{title} ({n})"))
        .find(|t| child_by_title(notebooks, t, NodeKind::Notebook).is_none())
        .unwrap_or_else(|| title.to_string())
}

fn not_imported(skipped: &[Skipped]) -> String {
    let shown: Vec<String> = skipped.iter().take(5).map(|s| format!("{} ({})", s.label, s.reason)).collect();
    let more = skipped.len().saturating_sub(shown.len());
    if more > 0 { format!("{}; and {more} more", shown.join("; ")) } else { shown.join("; ") }
}

fn summary(title: &str, report: &Report) -> String {
    let sections = report.sections_imported;
    let mut text = format!(
        "Imported {sections} {} with {} {} into the notebook {title}.",
        if sections == 1 { "section" } else { "sections" },
        report.pages,
        if report.pages == 1 { "page" } else { "pages" },
    );
    if !report.skipped.is_empty() {
        text.push_str(&format!(
            " Not imported: {} (listed in import-errors.txt). Resolve each listed reason and retry.",
            not_imported(&report.skipped)
        ));
    }
    if report.cancelled {
        text.push_str(" The import was cancelled before every section was read.");
    }
    text
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]
    use super::*;
    use notecraft_onenote::testing::OneNote;
    use notecraft_store::testing::TempDir;
    use notecraft_store::tree::{child_dirs, read_node};
    use std::path::PathBuf;

    fn section(dir: &Path, file: &str, pages: &[(&str, &str)]) {
        fs::create_dir_all(dir).expect("dir");
        let mut one = OneNote::new();
        for (title, text) in pages {
            one.page(title, 1, &[OneNote::line(text)]);
        }
        fs::write(dir.join(file), one.finish()).expect("write");
    }

    /// Bytes that are not a OneNote section NoteCraft can read.
    fn unreadable(dir: &Path, file: &str) {
        fs::create_dir_all(dir).expect("dir");
        fs::write(dir.join(file), vec![7u8; 4096]).expect("write");
    }

    fn import_here(source: &Path, notebooks: &Path) -> Result<String, String> {
        let cancelled = Arc::new(AtomicBool::new(false));
        import_inner(source, notebooks, PageFormat::Html, &cancelled, &mut |_| {})
    }

    /// The titles of the nodes under `dir`, with their kinds, depth first.
    fn tree(dir: &Path) -> Vec<String> {
        let mut out = Vec::new();
        fn walk(dir: &Path, depth: usize, out: &mut Vec<String>) {
            for child in child_dirs(dir) {
                if let Some(node) = read_node(&child) {
                    out.push(format!("{}{:?} {}", "  ".repeat(depth), node.kind, node.title));
                    walk(&child, depth + 1, out);
                }
            }
        }
        walk(dir, 0, &mut out);
        out
    }

    fn notebook_dir(notebooks: &Path, title: &str) -> PathBuf {
        child_by_title(notebooks, title, NodeKind::Notebook).unwrap_or_else(|| panic!("a notebook called {title}: {:?}", tree(notebooks)))
    }

    #[test]
    fn a_notebook_folder_comes_in_as_one_notebook_with_its_groups_sections_and_pages() {
        let t = TempDir::new("nb-import");
        let src = t.path().join("Life");
        let notebooks = t.path().join("notebooks");
        section(&src, "Recipes.one", &[("Soup", "onion and leek"), ("Bread", "flour and water")]);
        section(&src.join("Work"), "Plans.one", &[("Monday", "the plan")]);
        section(&src.join("OneNote_RecycleBin"), "Deleted.one", &[("Gone", "deleted page")]);
        let message = import_here(&src, &notebooks).expect("import");
        assert!(message.contains("2 sections with 3 pages"), "{message}");
        let nb = notebook_dir(&notebooks, "Life");
        let shape = tree(&nb).join("\n");
        for want in ["Section Recipes", "Page Soup", "Page Bread", "SectionGroup Work", "Section Plans", "Page Monday"] {
            assert!(shape.contains(want), "{want} in\n{shape}");
        }
        assert!(!shape.contains("RecycleBin") && !shape.contains("Gone"), "deleted sections stay out:\n{shape}");
        let soup = fs::read_dir(&nb).unwrap().flatten().map(|e| e.path()).find(|p| read_node(p).is_some_and(|n| n.title == "Recipes")).unwrap();
        let page = child_dirs(&soup).into_iter().find(|p| read_node(p).is_some_and(|n| n.title == "Soup")).unwrap();
        assert!(fs::read_to_string(page.join("index.html")).unwrap().contains("onion and leek"), "the page has its words");
        assert!(!nb.join("import-errors.txt").exists());
    }

    #[test]
    fn a_section_that_cannot_be_read_leaves_no_empty_group_and_is_named() {
        let t = TempDir::new("nb-import-bad");
        let src = t.path().join("Life");
        let notebooks = t.path().join("notebooks");
        section(&src, "Recipes.one", &[("Soup", "onion")]);
        unreadable(&src.join("Archive"), "Old.one");
        let message = import_here(&src, &notebooks).expect("the readable part comes in");
        let nb = notebook_dir(&notebooks, "Life");
        let shape = tree(&nb).join("\n");
        assert!(shape.contains("Page Soup"), "{shape}");
        assert!(!shape.contains("Archive"), "no group is made for a section that never arrived:\n{shape}");
        assert!(message.contains("Not imported") && message.contains("Old"), "{message}");
        let errors = fs::read_to_string(nb.join("import-errors.txt")).expect("the report");
        assert!(errors.contains("Old") && errors.contains("save them as .one sections"), "{errors}");
    }

    #[test]
    fn a_native_supported_attachment_imports_without_a_converter() {
        let t = TempDir::new("nb-import-native-attachment");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/synthetic/attachment-formats.one");
        let notebooks = t.path().join("notebooks");
        let message = import_here(&source, &notebooks).expect("the native reader imports attachments");
        assert!(message.contains("Imported 1 section"), "{message}");

        let notebook = notebook_dir(&notebooks, "attachment-formats");
        let section = child_dirs(&notebook)
            .into_iter()
            .find(|path| read_node(path).is_some_and(|node| node.kind == NodeKind::Section))
            .expect("the imported section");
        let page =
            child_dirs(&section).into_iter().find(|path| read_node(path).is_some_and(|node| node.kind == NodeKind::Page)).expect("the imported page");
        let assets = fs::read_dir(page.join("assets"))
            .expect("page assets")
            .flatten()
            .map(|entry| fs::read(entry.path()).expect("asset bytes"))
            .collect::<Vec<_>>();
        assert!(assets.iter().any(|bytes| bytes == b"Synthetic attachment text.\n"), "{assets:?}");
    }

    /// A section in OneNote's OneDrive packaging is named as such, not as "not a section".
    #[test]
    fn a_section_in_the_onedrive_packaging_says_so() {
        let t = TempDir::new("nb-import-packaged");
        let src = t.path().join("Life");
        let notebooks = t.path().join("notebooks");
        section(&src, "Recipes.one", &[("Soup", "onion")]);
        let mut packaged = OneNote::new().with_page("Cloud", &[OneNote::line("x")]).finish();
        packaged.splice(48..64, notecraft_onenote::FILE_FORMAT_PACKAGED.0);
        fs::write(src.join("Cloud.one"), packaged).expect("write");
        let message = import_here(&src, &notebooks).expect("import");
        assert!(message.contains("Cloud") && message.contains("OneDrive format"), "{message}");
    }

    #[test]
    fn nothing_readable_makes_no_notebook_and_says_why() {
        let t = TempDir::new("nb-import-none");
        let src = t.path().join("Life");
        let notebooks = t.path().join("notebooks");
        unreadable(&src.join("Archive"), "Old.one");
        let error = import_here(&src, &notebooks).expect_err("nothing to import");
        assert!(error.contains("Old"), "{error}");
        assert!(error.contains("native reader") && error.contains("save it as a .one section"), "{error}");
        assert!(tree(&notebooks).is_empty(), "no notebook was left behind: {:?}", tree(&notebooks));
        let empty = t.path().join("Empty");
        fs::create_dir_all(&empty).unwrap();
        let error = import_here(&empty, &notebooks).expect_err("no sections");
        assert!(error.contains("no OneNote sections"), "{error}");
    }

    #[test]
    fn unsupported_source_type_is_rejected_with_supported_choices() {
        let t = TempDir::new("nb-import-unsupported");
        let source = t.path().join("notes.pdf");
        let notebooks = t.path().join("notebooks");
        fs::write(&source, b"not a OneNote file").unwrap();

        let error = import_here(&source, &notebooks).expect_err("unsupported source");
        assert!(error.contains("unsupported OneNote import source"), "{error}");
        assert!(error.contains(".onepkg"), "{error}");
        assert!(tree(&notebooks).is_empty(), "no notebook was created: {:?}", tree(&notebooks));
    }

    #[test]
    fn a_second_import_of_the_same_folder_is_a_new_notebook() {
        let t = TempDir::new("nb-import-twice");
        let src = t.path().join("Life");
        let notebooks = t.path().join("notebooks");
        section(&src, "Recipes.one", &[("Soup", "onion")]);
        import_here(&src, &notebooks).expect("first");
        import_here(&src, &notebooks).expect("second");
        notebook_dir(&notebooks, "Life");
        let again = notebook_dir(&notebooks, "Life (2)");
        assert!(tree(&again).join("\n").contains("Page Soup"));
    }

    #[test]
    fn a_section_file_or_the_notebook_table_of_contents_can_be_chosen() {
        let t = TempDir::new("nb-import-files");
        let src = t.path().join("Life");
        let notebooks = t.path().join("notebooks");
        section(&src, "Recipes (On 1-2-2024).one", &[("Soup", "onion")]);
        section(&src, "Garden.one", &[("Beans", "water")]);
        import_here(&src.join("Recipes (On 1-2-2024).one"), &notebooks).expect("a section");
        let one = notebook_dir(&notebooks, "Recipes");
        let shape = tree(&one).join("\n");
        assert!(shape.contains("Section Recipes") && shape.contains("Page Soup") && !shape.contains("Garden"), "{shape}");
        fs::write(src.join("Open Notebook.onetoc2"), b"toc").unwrap();
        import_here(&src.join("Open Notebook.onetoc2"), &notebooks).expect("the whole notebook");
        let whole = tree(&notebook_dir(&notebooks, "Life")).join("\n");
        assert!(whole.contains("Page Soup") && whole.contains("Page Beans"), "{whole}");
    }
}
