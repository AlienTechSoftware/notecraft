//! Issue #416: a OneNote package with empty titled pages imports every section and page.

use std::fs;
use std::path::{Path, PathBuf};

use notecraft_import::{Options, run};
use notecraft_model::PageFormat;
use notecraft_store::testing::TempDir;

const PACKAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/issue-416-empty-titled-pages/empty-titled-pages.onepkg");

fn quiet(_: &notecraft_import::Event<'_>) {}

/// Every page folder (one with an `index.md` or `index.html`) under `root`, not counting version copies.
fn page_folders(root: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(root).expect("read dir").flatten() {
        let path = entry.path();
        if !path.is_dir() || path.file_name().is_some_and(|n| n == ".notecraft") {
            continue;
        }
        if path.join("index.md").exists() || path.join("index.html").exists() {
            out.push(path.clone());
        }
        page_folders(&path, out);
    }
}

#[test]
fn issue_416_package_imports_all_sections_and_pages_in_both_formats() {
    for format in [PageFormat::Html, PageFormat::Cmgfm] {
        let temp = TempDir::new("issue-416-import");
        let dest = temp.path().join("notebooks");
        let options = Options { format, ..Options::new(PACKAGE, dest.clone()) };
        let report = run(&options, &mut quiet).expect("import the package");
        assert_eq!(report.sections_imported, 4, "sections imported in {format:?}");
        assert_eq!(report.pages, 32, "pages counted in {format:?}");
        let mut pages = Vec::new();
        page_folders(&dest, &mut pages);
        assert_eq!(pages.len(), 32, "pages imported in {format:?}: {pages:?}");
    }
}
