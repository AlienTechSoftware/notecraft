//! Section shapes from the synthetic corpus, imported in both page formats: titles and text kept in
//! order (issue #416), page levels nested under the right parent, and section groups as folders.

use std::fs;
use std::path::{Path, PathBuf};

use notecraft_import::{Options, run};
use notecraft_model::PageFormat;
use notecraft_store::testing::TempDir;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/synthetic");
const FORMATS: [PageFormat; 2] = [PageFormat::Html, PageFormat::Cmgfm];

fn quiet(_: &notecraft_import::Event<'_>) {}

struct Page {
    dir: PathBuf,
    title: String,
    order: u64,
    body: String,
}

/// The text between `open` and the next `close`, or an empty string.
fn between<'a>(text: &'a str, open: &str, close: &str) -> &'a str {
    text.split_once(open).and_then(|(_, rest)| rest.split_once(close)).map_or("", |(inner, _)| inner)
}

fn parse(dir: &Path, text: &str) -> Page {
    if text.contains("<title>") {
        // HTML pages: the title in `<title>`, the order in a `notecraft:order` meta tag, the words in `<body>`.
        let title = between(text, "<title>", "</title>").trim().to_string();
        let order = between(text, "name=\"notecraft:order\" content=\"", "\"").trim().parse().expect("HTML page has a notecraft:order meta tag");
        let body = text.split_once("<body>").map_or("", |(_, rest)| rest).trim().to_string();
        return Page { dir: dir.to_path_buf(), title, order, body };
    }
    let mut parts = text.splitn(3, "---");
    parts.next();
    let front = parts.next().unwrap_or("");
    let body = parts.next().unwrap_or("").trim().to_string();
    let title = front.lines().find_map(|l| l.strip_prefix("title:")).map(|t| t.trim().trim_matches('"').to_string()).unwrap_or_default();
    let order = front.lines().find_map(|l| l.strip_prefix("order:")).and_then(|o| o.trim().parse().ok()).expect("Markdown page has an order field");
    Page { dir: dir.to_path_buf(), title, order, body }
}

/// Every page folder under `root`, skipping version copies.
fn pages(root: &Path) -> Vec<Page> {
    let mut out = Vec::new();
    collect(root, &mut out);
    out
}

fn collect(root: &Path, out: &mut Vec<Page>) {
    for entry in fs::read_dir(root).expect("read dir").flatten() {
        let path = entry.path();
        if !path.is_dir() || path.file_name().is_some_and(|n| n == ".notecraft") {
            continue;
        }
        if let Some(index) = ["index.md", "index.html"].iter().map(|f| path.join(f)).find(|p| p.exists()) {
            out.push(parse(&path, &fs::read_to_string(index).expect("page index")));
        }
        collect(&path, out);
    }
}

fn import(source: &Path, format: PageFormat) -> (TempDir, PathBuf) {
    let temp = TempDir::new("section-shapes");
    let dest = temp.path().join("notebooks");
    let options = Options { format, ..Options::new(source, &dest) };
    run(&options, &mut quiet).expect("import the synthetic section");
    (temp, dest)
}

fn fixture(name: &str) -> PathBuf {
    Path::new(FIXTURES).join(name)
}

#[test]
fn issue_416_shape_keeps_each_title_with_its_own_text_in_order() {
    for format in FORMATS {
        let (_temp, dest) = import(&fixture("issue-416-shape.one"), format);
        let mut found = pages(&dest);
        found.sort_by_key(|p| (p.dir.parent().map(Path::to_path_buf), p.order));
        let titles: Vec<&str> = found.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(titles, ["Overview", "Solar", "Mini System", "Overview", "Wind"], "{format:?}: titles in order");
        assert!(!found[0].body.contains("synthetic"), "{format:?}: the blank page stays blank, got {:?}", found[0].body);
        for (page, text) in
            found[1..].iter().zip(["synthetic solar text", "synthetic mini system text", "synthetic second overview text", "synthetic wind text"])
        {
            assert!(page.body.contains(text), "{format:?}: {:?} holds {text:?}, got {:?}", page.title, page.body);
        }
    }
}

#[test]
fn nested_levels_sit_under_the_nearest_page_above_with_a_lower_level() {
    // Expected parent of each page: the title of the page it sits under, or None for a top-level page.
    let expected = [
        ("Alpha", None),
        ("Alpha one", Some("Alpha")),
        ("Alpha one a", Some("Alpha one")),
        ("Alpha one b", Some("Alpha one")),
        ("Alpha two", Some("Alpha")),
        ("Beta", None),
        ("Beta deep", Some("Beta")),
        ("Beta one", Some("Beta")),
    ];
    for format in FORMATS {
        let (_temp, dest) = import(&fixture("nested-levels.one"), format);
        let found = pages(&dest);
        assert_eq!(found.len(), expected.len(), "{format:?}: page count");
        for (title, parent) in expected {
            let page = found.iter().find(|p| p.title == title).unwrap_or_else(|| panic!("{format:?}: page {title:?} exists"));
            let actual_parent = page.dir.parent().and_then(|dir| found.iter().find(|p| p.dir == dir)).map(|p| p.title.as_str());
            assert_eq!(actual_parent, parent, "{format:?}: parent of {title:?}");
            assert!(page.body.contains(&format!("synthetic {} text", title.to_lowercase())), "{format:?}: {title:?} body {:?}", page.body);
        }
    }
}

#[test]
fn section_groups_become_folders_with_their_sections_inside() {
    for format in FORMATS {
        let (_temp, dest) = import(&fixture("groups"), format);
        let found = pages(&dest);
        let title_of = |text: &str| found.iter().find(|p| p.body.contains(text)).unwrap_or_else(|| panic!("{format:?}: page with {text:?}"));
        // Folder names between the notebook root and the page, one per level.
        let levels = |text: &str| -> Vec<String> {
            let dir = &title_of(text).dir;
            dir.strip_prefix(&dest)
                .expect("page under the notebooks folder")
                .components()
                .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
                .collect()
        };

        let inner = levels("synthetic inner section text");
        let outer_at = inner.iter().position(|l| l == "outer").unwrap_or_else(|| panic!("{format:?}: outer group folder: {inner:?}"));
        let inner_at = inner.iter().position(|l| l == "inner").unwrap_or_else(|| panic!("{format:?}: inner group folder: {inner:?}"));
        assert!(outer_at < inner_at, "{format:?}: inner group nests under outer: {inner:?}");

        let outer = levels("synthetic outer section text");
        assert!(
            outer.contains(&"outer".to_string()) && !outer.contains(&"inner".to_string()),
            "{format:?}: outer section in the outer group only: {outer:?}"
        );

        let loose = levels("synthetic loose section text");
        assert!(!loose.iter().any(|l| l == "outer" || l == "inner"), "{format:?}: loose section sits at the top: {loose:?}");
    }
}
