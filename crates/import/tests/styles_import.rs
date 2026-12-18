use std::fs;
use std::path::Path;

use notecraft_import::{Options, run};
use notecraft_model::PageFormat;
use notecraft_onenote::testing::OneNote;
use notecraft_store::testing::TempDir;

fn quiet(_: &notecraft_import::Event<'_>) {}

fn find_page(root: &Path, name: &str, needle: &str) -> Option<String> {
    for entry in fs::read_dir(root).ok()? {
        let path = entry.ok()?.path();
        if path.is_dir() {
            if let Some(found) = find_page(&path, name, needle) {
                return Some(found);
            }
        } else if path.file_name().is_some_and(|n| n == name) {
            let text = fs::read_to_string(path).ok()?;
            if text.contains(needle) {
                return Some(text);
            }
        }
    }
    None
}

#[test]
fn imported_onenote_styles_and_font_formatting_survive_in_html_and_cmgfm() {
    let temp = TempDir::new("styles-import");
    let source_dir = temp.path().join("source");
    fs::create_dir_all(&source_dir).expect("create source dir");

    let mut one = OneNote::new();
    one.page(
        "Research Notes",
        1,
        &[
            OneNote::line("Premise").with_paragraph_style("h1").with_paragraph_font_size(32),
            OneNote::line("Analysis").with_paragraph_style("h2").with_paragraph_font_size(28),
            OneNote::line("Quoted insight").with_paragraph_style("cite"),
            OneNote::line("let answer = 42;\u{000b}  answer")
                .with_paragraph_style("code")
                .with_paragraph_font("Consolas")
                .with_paragraph_font_size(24),
            OneNote::line("Styled heading").with_paragraph_style("h3").with_paragraph_font_size(42).with_font_size(30),
            OneNote::styled("Styled code first\u{000b}Styled code second", true, false)
                .with_paragraph_style("code")
                .with_underline()
                .with_font("Consolas"),
            OneNote::line("No style ID").with_paragraph_bold(true).with_paragraph_font_size(26),
            OneNote::styled("Important", true, true)
                .with_underline()
                .with_strike()
                .with_font("Georgia")
                .with_font_size(28)
                .with_color(0x0000_00CC)
                .with_highlight(0x0000_FFFF),
        ],
    );
    fs::write(source_dir.join("Notes.one"), one.finish()).expect("write section");

    let html_dest = temp.path().join("out-html");
    let mut html_opts = Options::new(&source_dir, &html_dest);
    html_opts.format = PageFormat::Html;
    let html_report = run(&html_opts, &mut quiet).expect("import html");
    assert_eq!(html_report.pages, 1, "{html_report}");
    let html = find_page(&html_dest, "index.html", "Premise").expect("imported html page");
    assert!(html.contains("<h1>Premise</h1>"), "H1 heading:\n{html}");
    assert!(html.contains("<h2>Analysis</h2>"), "H2 heading:\n{html}");
    assert!(html.contains("<blockquote>") && html.contains("Quoted insight"), "Quote block:\n{html}");
    assert!(html.contains("<pre>let answer = 42;\n  answer</pre>"), "Code block:\n{html}");
    assert!(html.contains("<h3>") && html.contains("font-size: 15pt") && html.contains("Styled heading"), "{html}");
    assert!(!html.contains("<pre>Styled code"), "{html}");
    for label in ["Styled code first", "Styled code second"] {
        let line = html.lines().find(|line| line.contains(label)).expect("styled line");
        assert!(line.starts_with("<p>") && line.contains("<b>") && line.contains("font-family: Consolas"), "{line}");
    }
    assert!(!html.lines().any(|line| line.contains("Styled code first") && line.contains("Styled code second")), "{html}");
    assert!(html.contains("font-size: 13pt") && html.contains("No style ID"), "{html}");
    assert!(html.contains("font-family: Georgia"), "font family:\n{html}");
    assert!(html.contains("font-size: 14pt"), "font size:\n{html}");
    assert!(html.contains("color: #cc0000"), "text color:\n{html}");
    assert!(html.contains("background-color: #ffff00"), "highlight:\n{html}");
    assert!(html.contains("<u>"), "underline:\n{html}");
    assert!(html.contains("<b>"), "bold:\n{html}");
    assert!(html.contains("<i>"), "italic:\n{html}");
    assert!(html.contains("<s>"), "strikethrough:\n{html}");

    let md_dest = temp.path().join("out-cmgfm");
    let mut md_opts = Options::new(&source_dir, &md_dest);
    md_opts.format = PageFormat::Cmgfm;
    let md_report = run(&md_opts, &mut quiet).expect("import cmgfm");
    assert_eq!(md_report.pages, 1, "{md_report}");
    let md = find_page(&md_dest, "index.md", "Premise").expect("imported cmgfm page");
    assert!(md.contains("# Premise"), "H1 heading:\n{md}");
    assert!(md.contains("## Analysis"), "H2 heading:\n{md}");
    assert!(md.contains("> Quoted insight"), "Quote block:\n{md}");
    assert!(md.contains("```\nlet answer = 42;\n  answer\n```"), "Code block:\n{md}");
    assert!(md.contains("### ") && md.contains("font-size: 15pt") && md.contains("Styled heading"), "{md}");
    assert!(!md.contains("```\nStyled code"), "{md}");
    let styled_lines: Vec<_> = md.lines().filter(|line| line.contains("Styled code")).collect();
    assert_eq!(styled_lines.len(), 2, "{md}");
    assert!(styled_lines.iter().all(|line| line.contains("font-family: Consolas") && line.contains("**")), "{md}");
    assert!(md.contains("font-size: 13pt") && md.contains("No style ID"), "{md}");
    assert!(md.contains("font-family: Georgia"), "font family:\n{md}");
    assert!(md.contains("font-size: 14pt"), "font size:\n{md}");
    assert!(md.contains("color: #cc0000"), "text color:\n{md}");
    assert!(md.contains("background-color: #ffff00"), "highlight:\n{md}");
    assert!(md.contains("<u>"), "underline:\n{md}");
    assert!(md.contains("***"), "bold+italic:\n{md}");
    assert!(md.contains("~~"), "strikethrough:\n{md}");
}
