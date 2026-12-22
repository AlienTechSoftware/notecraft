//! Sections that carry OneNote tags, read with `onenote_parser` (MPL-2.0, see ATTRIBUTION.md).
//!
//! The ordinary OneNote reader loses a tag: the To Do box and the star or question mark beside
//! a line come out as plain words. So a section with a tag in it is read here instead, and a
//! tag becomes what a person writes in NoteCraft: a To Do is a task
//! item, and the first other tag that NoteCraft knows is its marker word at the start of the
//! line (see `notecraft_model::tag`). A further known tag, and a tag NoteCraft does not know,
//! keeps its name as words in front of the line, so nothing is lost.
//!
//! Text and tables are read. Pictures and embedded files are not yet, so the caller keeps the
//! other reader for a section that has them.

use notecraft_formats::markdown::{Block, Span};
use notecraft_model::{Tag, text as direction};
use notecraft_onenote::Run;
use onenote_parser::Parser;
use onenote_parser::contents::{OutlineItem, ParagraphStyling, RichText, Table};
use onenote_parser::page::{Page, PageContent};
use onenote_parser::property::common::ColorRef;
use onenote_parser::section::Section;
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;

use crate::convert::{Loss, heading_level, is_code_style, spans_for_runs, styled_paragraph};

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
                        if let Some(line) = Line::read(rich, tags) {
                            out.extend(line.blocks(depth));
                        }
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
    let mut grid: Vec<Vec<Vec<Line>>> = Vec::new();
    for row in table.contents() {
        let mut cells = Vec::new();
        for cell in row.contents() {
            let mut lines = Vec::new();
            for element in cell.contents() {
                for content in element.contents() {
                    if let Some(line) = content.rich_text().and_then(|rich| Line::read(rich, tags)) {
                        lines.push(line);
                    }
                }
            }
            cells.push(lines);
        }
        grid.push(cells);
    }
    if grid.iter().flatten().any(|lines| lines.len() > 1) {
        out.extend(grid.into_iter().flatten().flatten().flat_map(|line| line.blocks(depth)));
        return;
    }
    let mut rows: Vec<Vec<Vec<Span>>> =
        grid.into_iter().map(|cells| cells.into_iter().map(|lines| lines.into_iter().next().map_or_else(Vec::new, Line::cell)).collect()).collect();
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

/// A line retains its formatted runs until we know whether it belongs to a table or the page.
struct Line {
    runs: Vec<Run>,
    style: Option<String>,
    todo: Option<bool>,
    marker: Option<Tag>,
    names: Vec<String>,
}

/// Keeps one tag of a line. A line holds one marker word, so the first known tag
/// becomes the marker and every further known tag is written as its label and a colon,
/// the way a tag NoteCraft does not know is written. No tag on the line disappears.
fn keep_tag(label: &str, completed: bool, todo: &mut Option<bool>, marker: &mut Option<Tag>, names: &mut Vec<String>) {
    if label == Tag::ToDo.label() {
        *todo = Some(completed);
    } else if let Some(tag) = Tag::ALL.iter().copied().find(|t| t.label() == label) {
        match marker {
            None => *marker = Some(tag),
            Some(kept) if *kept == tag => {}
            Some(_) => names.push(format!("{label}:")),
        }
    } else {
        names.push(format!("{label}:"));
    }
}

impl Line {
    fn read(rich: &RichText, tags: &mut usize) -> Option<Self> {
        let mut todo = None;
        let mut marker = None;
        let mut names = Vec::new();
        for note in rich.note_tags() {
            // A tag whose definition the file does not carry has no name to write.
            let Some(definition) = note.definition() else { continue };
            *tags += 1;
            keep_tag(definition.label(), note.item_status().completed(), &mut todo, &mut marker, &mut names);
        }
        let runs = rich_runs(rich);
        if !runs.iter().any(|r| !r.text.trim().is_empty()) && todo.is_none() && marker.is_none() && names.is_empty() {
            return None;
        }
        Some(Self { runs, style: rich.paragraph_style().style_id().map(str::to_owned), todo, marker, names })
    }

    fn spans(&self, in_heading: bool, code: bool) -> Vec<Span> {
        let mut spans = spans_for_runs(&self.runs, in_heading, code, &mut Loss::default());
        for span in &mut spans {
            // Preserve common links from imported documents, not browser-executable schemes.
            if span.link.as_deref().is_some_and(|target| !web_link(target)) {
                span.link = None;
            }
        }
        // Do not trim code indentation or breaks.
        if !code {
            trim_paragraph(&mut spans);
        }
        if !self.names.is_empty() {
            let gap = if spans.is_empty() { "" } else { " " };
            spans.insert(0, plain(format!("{}{gap}", self.names.join(" "))));
        }
        if let Some(marker) = self.marker {
            set_marker(&mut spans, marker);
        }
        spans
    }

    fn blocks(self, depth: usize) -> Vec<Block> {
        let style = self.style.as_deref();
        let spans = self.spans(self.todo.is_none() && heading_level(style).is_some(), self.todo.is_none() && is_code_style(style));
        if let Some(done) = self.todo {
            vec![Block::Item { ordered: false, number: 0, task: Some(done), depth, spans, emoji: Vec::new(), style: None }]
        } else {
            // A raw code block would drop the tag prefix.
            styled_paragraph(spans, style, &self.runs, self.marker.is_none() && self.names.is_empty())
        }
    }

    fn cell(self) -> Vec<Span> {
        let mut spans = self.spans(false, false);
        if let Some(done) = self.todo {
            let mark = if done { TICKED } else { UNTICKED };
            let gap = if spans.is_empty() { "" } else { " " };
            spans.insert(0, plain(format!("{mark}{gap}")));
        }
        spans
    }
}

/// Remove only whitespace at the outer ends, never between styled words.
fn trim_paragraph(spans: &mut Vec<Span>) {
    if let Some(start) = spans.iter().position(|s| !s.text.trim().is_empty()) {
        let end = spans.iter().rposition(|s| !s.text.trim().is_empty()).unwrap_or(start);
        spans.truncate(end + 1);
        spans.drain(..start);
        spans[0].text = spans[0].text.trim_start().into();
        if let Some(last) = spans.last_mut() {
            last.text.truncate(last.text.trim_end().len());
        }
    } else {
        spans.clear();
    }
}

fn web_link(target: &str) -> bool {
    target.split_once(':').is_some_and(|(scheme, _)| ["https", "http", "mailto"].iter().any(|allowed| scheme.eq_ignore_ascii_case(allowed)))
}

fn plain(text: String) -> Span {
    Span { text, ..Default::default() }
}

/// Replace an existing marker without changing the formatting of the text after it.
fn set_marker(spans: &mut Vec<Span>, marker: Tag) {
    let text: String = spans.iter().map(|s| s.text.as_str()).collect();
    let (_, rest) = Tag::split(&text);
    let rest = direction::without_mark(rest);
    let mut remove = text.len() - rest.len();
    let mut skip = 0;
    for span in spans.iter_mut() {
        if remove < span.text.len() {
            span.text.drain(..remove);
            break;
        }
        remove -= span.text.len();
        skip += 1;
    }
    spans.drain(..skip);
    let tagged = Tag::set(&text, Some(marker));
    let prefix = tagged[..tagged.len() - rest.len()].trim_end_matches(' ');
    let gap = if rest.is_empty() { "" } else { " " };
    spans.insert(0, plain(format!("{prefix}{gap}")));
}

fn rich_runs(rich: &RichText) -> Vec<Run> {
    // The parser walks prior text and run boundaries for each marker. Keep its
    // work bounded on unusually large paragraphs; visible text is still imported.
    const LINK_MARKER: &str = "\u{fddf}HYPERLINK \"";
    let links = if rich.text().len() <= 256 * 1024 && (1..=64).contains(&rich.text().matches(LINK_MARKER).take(65).count()) {
        rich.hyperlinks()
    } else {
        Vec::new()
    };
    let mut links = links.iter().peekable();
    split_runs(rich.text(), rich.text_run_indices(), rich.text_run_formatting(), rich.paragraph_style(), |start, end| {
        while links.peek().is_some_and(|link| link.end() <= start) {
            links.next();
        }
        links.peek().filter(|link| link.start() <= start && end <= link.end()).map(|link| link.target().into())
    })
}

/// Text run endpoints count UTF-16 code units. Walk the original string once, rounding a
/// malformed endpoint inside a surrogate pair forward so no visible character is lost.
fn split_runs(
    text: &str,
    endpoints: &[u32],
    styles: &[ParagraphStyling],
    base: &ParagraphStyling,
    mut link_at: impl FnMut(u32, u32) -> Option<String>,
) -> Vec<Run> {
    let mut chars = text.char_indices().peekable();
    let mut runs = Vec::new();
    let mut units = 0u32;
    for (index, style) in styles.iter().map(Some).chain(std::iter::once(None)).enumerate() {
        let Some(&(start, _)) = chars.peek() else { break };
        let start_units = units;
        let end = endpoints.get(index).copied().unwrap_or(u32::MAX);
        while units < end {
            let Some((_, ch)) = chars.next() else { break };
            units += ch.len_utf16() as u32;
        }
        let at = chars.peek().map_or(text.len(), |&(byte, _)| byte);
        if at > start && !style.is_some_and(ParagraphStyling::hidden) {
            runs.push(styled_run(&text[start..at], style, base, link_at(start_units, units)));
        }
    }
    // Mismatched arrays must not drop an unformatted tail.
    if let Some((at, _)) = chars.next() {
        runs.push(styled_run(&text[at..], None, base, None));
    }
    runs
}

fn styled_run(text: &str, style: Option<&ParagraphStyling>, base: &ParagraphStyling, link: Option<String>) -> Run {
    fn colour(value: Option<ColorRef>) -> Option<(u8, u8, u8)> {
        match value? {
            ColorRef::Manual { r, g, b } => Some((r, g, b)),
            ColorRef::Auto => None,
        }
    }
    fn size(p: &ParagraphStyling) -> Option<u16> {
        p.font_size().filter(|v| (12..=288).contains(v))
    }
    let explicit_size = style.and_then(size);
    // The tag parser exposes boolean values, not whether the property was present.
    let marked = |get: fn(&ParagraphStyling) -> bool| style.is_some_and(get) || get(base);
    let script = style.filter(|s| s.superscript() || s.subscript()).unwrap_or(base);
    Run {
        text: text.into(),
        bold: marked(ParagraphStyling::bold),
        italic: marked(ParagraphStyling::italic),
        underline: marked(ParagraphStyling::underline),
        strike: marked(ParagraphStyling::strikethrough),
        superscript: script.superscript(),
        subscript: script.subscript(),
        font: style.and_then(ParagraphStyling::font).or_else(|| base.font()).map(str::to_owned),
        font_explicit: style.and_then(ParagraphStyling::font).is_some(),
        font_size: explicit_size.or_else(|| size(base)),
        font_size_explicit: explicit_size.is_some(),
        color: colour(style.and_then(ParagraphStyling::font_color).or_else(|| base.font_color())),
        highlight: colour(style.and_then(ParagraphStyling::highlight).or_else(|| base.highlight())),
        link,
        ..Run::default()
    }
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

    /// A line can carry more than one tag. The first known tag is the marker word and
    /// the next is kept as words, so neither disappears from the page.
    #[test]
    fn a_line_with_two_known_tags_keeps_both() {
        let (mut todo, mut marker, mut names) = (None, None, Vec::new());
        keep_tag("Important", false, &mut todo, &mut marker, &mut names);
        keep_tag("Remember for later", false, &mut todo, &mut marker, &mut names);
        keep_tag("Important", false, &mut todo, &mut marker, &mut names);
        assert_eq!(marker, Some(Tag::Important));
        assert_eq!(names, ["Remember for later:"], "the second tag is kept, the repeated first is not written twice");
        let line = Line { runs: vec![Run { text: "call them".into(), ..Run::default() }], style: None, todo, marker, names };
        let blocks = line.blocks(0);
        assert_eq!(text(&blocks[0]), "#important Remember for later: call them");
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
    #[test]
    fn utf16_run_boundaries_do_not_split_an_emoji_or_lose_the_tail() {
        let styles = [ParagraphStyling::default(), ParagraphStyling::default()];
        let runs =
            split_runs("A🦊B end", &[2, 4], &styles, &ParagraphStyling::default(), |start, _| (start == 3).then(|| "https://example.org".into()));
        assert_eq!(runs.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["A🦊", "B", " end"]);
        assert!(runs[0].link.is_none());
        assert_eq!(runs[1].link.as_deref(), Some("https://example.org"));
    }

    #[test]
    fn a_tag_replaces_the_old_marker_without_losing_direction_or_text_formatting() {
        let mut spans = vec![plain("\u{200f}#re".into()), Span { text: "member Bold".into(), bold: true, ..Span::default() }];
        set_marker(&mut spans, Tag::Important);
        assert_eq!(spans[0].text, "\u{200f}#important ");
        assert_eq!(spans[1].text, "Bold");
        assert!(spans[1].bold);
    }

    #[test]
    fn heading_and_ticked_text_keep_their_styles_in_both_output_formats() {
        use notecraft_formats::render::{blocks_to_html, blocks_to_markdown};
        let heading = Line {
            runs: vec![Run { text: "Heading".into(), font_size: Some(32), ..Run::default() }],
            style: Some("h2".into()),
            todo: None,
            marker: None,
            names: vec![],
        };
        let todo = Line {
            runs: vec![Run { text: "  Finish ".into(), ..Run::default() }, Run { text: "this  ".into(), bold: true, ..Run::default() }],
            style: None,
            todo: Some(true),
            marker: None,
            names: vec![],
        };
        let blocks = [heading.blocks(0), todo.blocks(0)].concat();
        let html = blocks_to_html(&blocks);
        let markdown = blocks_to_markdown(&blocks);
        assert!(html.contains("<h2>Heading</h2>") && html.contains("Finish <b>this</b>"), "{html}");
        assert!(markdown.contains("## Heading") && markdown.contains("- [x] Finish **this**"), "{markdown}");
    }
}
