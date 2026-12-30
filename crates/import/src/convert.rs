//! One OneNote page into NoteCraft blocks.
//!
//! The reader gives a page as lines of runs, pictures, files and tables. This turns them into
//! the block model both page formats are written from, and hands every picture and file to
//! the caller to store beside the page. Nothing here touches the file system.

use notecraft_formats::markdown::{Block, Script, Span};
use notecraft_model::Container;
use notecraft_onenote::{Content, List, Page, Run, Store};

use crate::file_data::FileData;
use crate::ink::PER_HALF_INCH;

/// What the conversion could not carry over, counted for the report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Loss {
    /// Runs that were underlined and could not be carried over (reserved for report compatibility).
    pub underlined_runs: usize,
    /// Runs OneNote marked as math. The file keeps no structure for them, so they are text.
    pub math_runs: usize,
    /// Pictures or files whose bytes are unavailable in the export, or that the store
    /// refused to keep beside the page.
    pub missing_data: usize,
    /// Pictures in a format a browser cannot show (for example Windows metafiles).
    pub unviewable_images: usize,
    /// Pen strokes or drawings that were on a page and did not come over.
    pub missing_ink: usize,
}

impl Loss {
    pub fn add(&mut self, other: Loss) {
        self.underlined_runs += other.underlined_runs;
        self.math_runs += other.math_runs;
        self.missing_data += other.missing_data;
        self.unviewable_images += other.unviewable_images;
        self.missing_ink += other.missing_ink;
    }
}

/// A converted page.
#[derive(Debug, Default)]
pub struct Converted {
    pub blocks: Vec<Block>,
    pub images: usize,
    pub files: usize,
    pub tables: usize,
    pub loss: Loss,
    /// The page's boxes, kept only for a page with ink, whose strokes were drawn against
    /// where things lay.
    pub boxes: Option<Vec<Container>>,
}

/// Stores a picture or file and returns the relative link to it, or `None` if it could not.
pub type Attach<'a> = &'a mut dyn FnMut(&str, &[u8]) -> Option<String>;

struct Ctx<'a, 'b> {
    file_data: &'a FileData<'a>,
    attach: Attach<'b>,
    out: Converted,
    numbers: Vec<usize>,
    next_image: usize,
}

/// Converts a page. `first_row_header` makes the first row of a table its header row, which a
/// CommonMark + GFM table needs; HTML tables do not, and a OneNote table has no header row.
pub fn convert_page(store: &Store, data: &[u8], page: &Page, first_row_header: bool, attach: Attach) -> Converted {
    convert_with_assets(&FileData::new(store, data, None), page, first_row_header, attach)
}

pub(crate) fn convert_with_assets(file_data: &FileData<'_>, page: &Page, first_row_header: bool, attach: Attach) -> Converted {
    let mut cx = Ctx { file_data, attach, out: Converted::default(), numbers: Vec::new(), next_image: 1 };
    let can_place = !page.places.is_empty() && page.places.iter().map(|p| p.blocks).sum::<usize>() == page.blocks.len();
    if can_place && (!page.ink.strokes.is_empty() || has_columns(&page.places)) {
        cx.placed(page, first_row_header);
    } else {
        for content in &page.blocks {
            cx.block(content, first_row_header);
        }
    }
    cx.out
}

/// True when a page places containers at distinct horizontal columns (more than half an inch
/// apart), so flattening them into one vertical flow would lose the page's column layout.
fn has_columns(places: &[notecraft_onenote::Place]) -> bool {
    places.iter().enumerate().any(|(i, a)| {
        let Some(ax) = a.x else { return false };
        places[i + 1..].iter().any(|b| b.x.is_some_and(|bx| (ax - bx).abs() > 1.0))
    })
}

/// How wide a box is when OneNote gave none, and where it starts when it gave no place.
const BOX_WIDTH: f32 = 13.0 * PER_HALF_INCH;
const BOX_LEFT: f32 = PER_HALF_INCH;
const LINE_HEIGHT: f32 = 24.0;

/// How tall a block stands in a box of this width: a picture at its size, fitted to the box
/// when it is wider, and anything else as one line.
fn block_height(block: &Block, box_width: f32) -> f32 {
    match block {
        Block::Image { width, height: Some(h), .. } => {
            let fit = width.filter(|w| *w > box_width && *w > 0.0).map_or(1.0, |w| box_width / w);
            h * fit
        }
        _ => LINE_HEIGHT,
    }
}

impl Ctx<'_, '_> {
    /// Converts a page box by box, so each lands where it was and the ink stays on it.
    ///
    /// A box keeps OneNote's place unless a box above it, overlapping it across the page, has
    /// grown past that place: NoteCraft's boxes carry a header and padding OneNote's do not,
    /// so boxes OneNote stacked edge to edge would otherwise overlap. Such a box moves down
    /// just below the one above.
    fn placed(&mut self, page: &Page, first_row_header: bool) {
        let mut contents = page.blocks.iter();
        let mut boxes: Vec<Container> = Vec::new();
        // Each placed box's left, right and estimated bottom, to push later boxes down.
        let mut extents: Vec<(f32, f32, f32, f32)> = Vec::new();
        let mut below = PER_HALF_INCH;
        for place in &page.places {
            let before = self.out.blocks.len();
            for content in contents.by_ref().take(place.blocks) {
                self.block(content, first_row_header);
            }
            let made = self.out.blocks.len() - before;
            if made == 0 {
                continue;
            }
            let max_width = place.width.filter(|w| *w > 0.0).map(|w| w * PER_HALF_INCH);
            let size = place.picture.map(|(w, h)| {
                let (pw, ph) = (w * PER_HALF_INCH, h * PER_HALF_INCH);
                match max_width {
                    Some(mw) if pw > mw => (mw, ph * (mw / pw)),
                    _ => (pw, ph),
                }
            });
            if let (Some((w, h)), Some(Block::Image { width, height, .. })) = (size, self.out.blocks.get_mut(before)) {
                (*width, *height) = (Some(w), Some(h));
            }
            let x = place.x.map_or(BOX_LEFT, |x| x * PER_HALF_INCH);
            let width = size.map(|s| s.0).or(max_width).unwrap_or(BOX_WIDTH);
            let mut y = place.y.map_or(below, |y| y * PER_HALF_INCH);
            for &(left, right, top, bottom) in &extents {
                if top <= y && y < bottom && left < x + width && x < right {
                    y = bottom;
                }
            }
            let content: f32 = self.out.blocks.get(before..).unwrap_or(&[]).iter().map(|b| block_height(b, width)).sum();
            let bottom = y + content + LINE_HEIGHT;
            below = bottom;
            extents.push((x, x + width, y, bottom));
            boxes.push(Container::new(x, y, width, made));
        }
        self.out.boxes = Some(boxes);
    }

    fn block(&mut self, content: &Content, first_row_header: bool) {
        match content {
            Content::Text { runs, list, depth, style } => {
                let heading = if list.is_none() { heading_level(style.as_deref()) } else { None };
                let code = list.is_none() && is_code_style(style.as_deref());
                let spans = spans_for_runs(runs, heading.is_some(), code, &mut self.out.loss);
                if spans.iter().all(|s| s.text.trim().is_empty()) {
                    return;
                }
                match list {
                    Some(kind) => {
                        let ordered = *kind == List::Number;
                        let depth = (*depth).min(8);
                        let number = self.number(ordered, depth);
                        self.out.blocks.push(Block::Item { ordered, number, task: None, depth, spans, emoji: Vec::new(), style: None });
                    }
                    None => {
                        self.numbers.clear();
                        self.out.blocks.extend(styled_paragraph(spans, style.as_deref(), runs, true));
                    }
                }
            }
            Content::Picture { .. } | Content::File { .. } => {
                self.numbers.clear();
                if let Some(span) = self.attachment(content) {
                    let block = match span.image.clone() {
                        Some(src) => {
                            let size = match content {
                                Content::Picture { size, .. } => size.map(|(w, h)| (w * PER_HALF_INCH, h * PER_HALF_INCH)),
                                _ => None,
                            };
                            Block::Image { alt: span.text, src, width: size.map(|s| s.0), height: size.map(|s| s.1), emoji: Vec::new() }
                        }
                        None => Block::Paragraph(vec![span], Vec::new()),
                    };
                    self.out.blocks.push(block);
                }
            }
            Content::Table { rows } => {
                self.numbers.clear();
                self.table(rows, first_row_header);
            }
        }
    }

    /// The number of the next item at this depth of a numbered list; bullets do not count.
    fn number(&mut self, ordered: bool, depth: usize) -> usize {
        self.numbers.truncate(depth + 1);
        if !ordered {
            self.numbers.truncate(depth);
            return 1;
        }
        self.numbers.resize(depth + 1, 0);
        self.numbers[depth] += 1;
        self.numbers[depth]
    }

    /// A picture as an image span, or a file as a link span. `None` when its bytes are gone.
    fn attachment(&mut self, content: &Content) -> Option<Span> {
        match content {
            Content::Picture { name, alt, file, ext, .. } => {
                let Some(bytes) = file.as_deref().and_then(|r| self.file_data.read(r)) else {
                    self.out.loss.missing_data += 1;
                    return None;
                };
                let kind = sniff(&bytes, ext);
                let file_name = if has_extension(name) { name.clone() } else { format!("image-{}.{}", self.next_image, kind.ext) };
                self.next_image += 1;
                // A picture the store refuses, for example one over its size limit, is
                // lost the same way as one whose bytes are missing: count it, so the
                // report says it was not carried over instead of claiming success.
                let Some(link) = (self.attach)(&file_name, &bytes) else {
                    self.out.loss.missing_data += 1;
                    return None;
                };
                if !kind.viewable {
                    self.out.loss.unviewable_images += 1;
                }
                self.out.images += 1;
                let alt = if alt.trim().is_empty() { String::new() } else { clean_text(alt) };
                Some(Span { text: alt, image: Some(link), ..Span::default() })
            }
            Content::File { name, file, ext } => {
                let Some(bytes) = file.as_deref().and_then(|r| self.file_data.read(r)) else {
                    self.out.loss.missing_data += 1;
                    return None;
                };
                let mut file_name = if name.trim().is_empty() { "attachment".to_string() } else { name.clone() };
                if !has_extension(&file_name) {
                    let ext = ext.trim_start_matches('.');
                    if !ext.is_empty() {
                        file_name = format!("{file_name}.{ext}");
                    }
                }
                let Some(link) = (self.attach)(&file_name, &bytes) else {
                    self.out.loss.missing_data += 1;
                    return None;
                };
                self.out.files += 1;
                Some(Span { text: clean_text(&file_name), link: Some(link), ..Span::default() })
            }
            _ => None,
        }
    }

    fn table(&mut self, rows: &[Vec<Vec<Content>>], first_row_header: bool) {
        if let Some(text) = code_table_text(rows) {
            self.out.blocks.push(Block::Code { lang: String::new(), text, emoji: Vec::new() });
            return;
        }
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        if width == 0 {
            return;
        }
        let mut cells: Vec<Vec<Vec<Span>>> = rows
            .iter()
            .map(|row| {
                let mut out: Vec<Vec<Span>> = row.iter().map(|cell| self.cell(cell)).collect();
                out.resize(width, Vec::new());
                out
            })
            .collect();
        if cells.iter().all(|r| r.iter().all(|c| c.is_empty())) {
            return;
        }
        let head = if first_row_header && !cells.is_empty() { cells.remove(0) } else { Vec::new() };
        self.out.tables += 1;
        self.out.blocks.push(Block::Table { head, rows: cells, emoji: Vec::new() });
    }

    /// A cell holds lines of its own. Separate entries are joined with `\n`, which both
    /// HTML and CMGFM table writers render as `<br>`, and a table nested in a cell is
    /// flattened to its text.
    fn cell(&mut self, cell: &[Content]) -> Vec<Span> {
        let mut spans: Vec<Span> = Vec::new();
        for content in cell {
            let part: Vec<Span> = match content {
                Content::Text { runs, .. } => spans_for_runs(runs, false, false, &mut self.out.loss),
                Content::Picture { .. } | Content::File { .. } => self.attachment(content).into_iter().collect(),
                Content::Table { rows } => rows.iter().flatten().flat_map(|c| self.cell(c)).collect(),
            };
            if part.is_empty() {
                continue;
            }
            if !spans.is_empty() {
                spans.push(Span { text: "\n".to_string(), ..Span::default() });
            }
            spans.extend(part);
        }
        spans
    }
}

pub(crate) fn spans_for_runs(runs: &[Run], in_heading: bool, preserve_breaks: bool, loss: &mut Loss) -> Vec<Span> {
    let mut spans = Vec::new();
    // A hyperlink can arrive as a field code in the text, `HYPERLINK "url"`, and the words
    // it applies to follow in the next run.
    let mut pending: Option<String> = None;
    let mut trailing_cr = false;
    for run in runs {
        let mut counted = false;
        let script = if run.superscript {
            Some(Script::Superscript)
        } else if run.subscript {
            Some(Script::Subscript)
        } else {
            None
        };
        let font_family = run.font.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        let font_size = if in_heading && !run.font_size_explicit { None } else { run.font_size.map(half_points_to_points) };
        let colour = run.color.map(|(r, g, b)| format!("#{r:02x}{g:02x}{b:02x}"));
        let highlight = run.highlight.map(|(r, g, b)| format!("#{r:02x}{g:02x}{b:02x}"));
        for piece in field_pieces(&run.text) {
            let body = match piece {
                Piece::Link(url) => {
                    pending = Some(url);
                    continue;
                }
                Piece::Text(t) => t,
            };
            let text = if preserve_breaks {
                // A formatting change may split CRLF between two runs.
                let visible = if trailing_cr { body.strip_prefix('\n').unwrap_or(body) } else { body };
                trailing_cr = body.ends_with('\r');
                clean_code_text(visible)
            } else {
                clean_text(body)
            };
            if text.trim().is_empty() {
                // Spaces between words stay; a bare field code leaves nothing.
                if !text.is_empty() && pending.is_none() {
                    spans.push(Span {
                        text,
                        bold: run.bold,
                        italic: run.italic,
                        strike: run.strike,
                        underline: run.underline,
                        script,
                        font_size,
                        font_family: font_family.clone(),
                        colour: colour.clone(),
                        highlight: highlight.clone(),
                        link: run.link.clone(),
                        ..Span::default()
                    });
                }
                continue;
            }
            if !counted {
                counted = true;
                if run.math {
                    loss.math_runs += 1;
                }
            }
            let link = run.link.clone().or_else(|| pending.take());
            spans.push(Span {
                text,
                bold: run.bold,
                italic: run.italic,
                strike: run.strike,
                underline: run.underline,
                script,
                font_size,
                font_family: font_family.clone(),
                colour: colour.clone(),
                highlight: highlight.clone(),
                link,
                ..Span::default()
            });
        }
    }
    spans
}

/// A paragraph shared by both readers. Code blocks cannot carry inline marks.
pub(crate) fn styled_paragraph(spans: Vec<Span>, style: Option<&str>, runs: &[Run], allow_plain_code: bool) -> Vec<Block> {
    if let Some(level) = heading_level(style) {
        return vec![Block::Heading { level, spans, emoji: Vec::new() }];
    }
    if is_quote_style(style) {
        return vec![Block::Quote(spans, Vec::new())];
    }
    if !is_code_style(style) {
        return vec![Block::Paragraph(spans, Vec::new())];
    }

    // A code block has its own font and size; paragraph defaults need not override it.
    // Run-specific fonts and sizes, links and other inline marks still need editable spans.
    let local_font = runs.iter().any(|r| r.font_explicit || r.font_size_explicit);
    let has_marks = spans.iter().any(|s| {
        s.bold || s.italic || s.strike || s.underline || s.script.is_some() || s.colour.is_some() || s.highlight.is_some() || s.link.is_some()
    });
    if allow_plain_code && !local_font && !has_marks {
        let raw: String = runs
            .iter()
            .flat_map(|run| field_pieces(&run.text))
            .filter_map(|piece| match piece {
                Piece::Text(text) => Some(text),
                Piece::Link(_) => None,
            })
            .collect();
        return vec![Block::Code { lang: String::new(), text: clean_code_text(&raw), emoji: Vec::new() }];
    }

    // A normal paragraph cannot round-trip an embedded newline in both formats.
    // Keep the formatted lines as individual paragraphs rather than folding them together.
    let mut blocks = Vec::new();
    let mut line = Vec::new();
    let mut indent = String::new();
    for mut span in spans {
        // Only clone the marks here, not the entire original text for every line.
        let body = std::mem::take(&mut span.text);
        for (i, mut text) in body.split('\n').enumerate() {
            if i != 0 {
                blocks.push(finish_code_line(&mut line, &mut indent));
            }
            if line.is_empty() {
                let trimmed = text.trim_start_matches([' ', '\t']);
                indent.push_str(&text[..text.len() - trimmed.len()]);
                text = trimmed;
            }
            if !text.is_empty() {
                line.push(Span { text: text.into(), ..span.clone() });
            }
        }
    }
    blocks.push(finish_code_line(&mut line, &mut indent));
    blocks
}

fn finish_code_line(line: &mut Vec<Span>, indent: &mut String) -> Block {
    let mut spans = std::mem::take(line);
    if !indent.is_empty() {
        // Raw indentation would turn the Markdown paragraph into an indented code block.
        spans.insert(0, Span { text: std::mem::take(indent), code: true, ..Span::default() });
    }
    Block::Paragraph(spans, Vec::new())
}

/// Maps a OneNote `ParagraphStyleId` to a NoteCraft heading level (1..=6).
pub(crate) fn heading_level(style: Option<&str>) -> Option<u8> {
    match style?.trim().to_ascii_lowercase().as_str() {
        "h1" | "pagetitle" => Some(1),
        "h2" => Some(2),
        "h3" => Some(3),
        "h4" => Some(4),
        "h5" => Some(5),
        "h6" => Some(6),
        _ => None,
    }
}

fn is_quote_style(style: Option<&str>) -> bool {
    matches!(style.map(|s| s.trim().to_ascii_lowercase()).as_deref(), Some("cite" | "quote" | "blockquote"))
}

pub(crate) fn is_code_style(style: Option<&str>) -> bool {
    matches!(style.map(|s| s.trim().to_ascii_lowercase()).as_deref(), Some("code"))
}

/// Converts OneNote half-point font sizes (12..=288) to whole points, rounding half up.
fn half_points_to_points(half_points: u16) -> u8 {
    ((half_points.saturating_add(1)) / 2).clamp(6, 144) as u8
}

/// A piece of a run: words, or the address of a hyperlink field code that applies to the
/// words after it.
enum Piece<'a> {
    Text(&'a str),
    Link(String),
}

/// A run's text split at hyperlink field codes: the marker U+FDDF, `HYPERLINK`, the address in
/// quotes. A marker that is not followed by that is dropped by `clean_text` later.
fn field_pieces(text: &str) -> Vec<Piece<'_>> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find('\u{FDDF}') {
        if at > 0 {
            out.push(Piece::Text(&rest[..at]));
        }
        let after = &rest[at + '\u{FDDF}'.len_utf8()..];
        let url = after
            .strip_prefix("HYPERLINK")
            .map(str::trim_start)
            .and_then(|t| t.strip_prefix('"'))
            .and_then(|t| t.find('"').map(|end| (&t[..end], &t[end + 1..])));
        match url {
            Some((url, tail)) => {
                out.push(Piece::Link(url.to_string()));
                rest = tail;
            }
            None => rest = after,
        }
    }
    if !rest.is_empty() {
        out.push(Piece::Text(rest));
    }
    out
}

/// Text with the control characters OneNote puts in runs (a vertical tab for a soft line
/// break, carriage returns, the object replacement character) turned into spaces, and runs
/// of those squeezed. A tab stays.
pub fn clean_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_space = false;
    for c in text.chars() {
        // U+FDDF marks a field code and is not a character anyone sees.
        if c == '\u{FDDF}' {
            continue;
        }
        let odd = (c.is_control() && c != '\t') || c == '\u{2028}' || c == '\u{2029}' || c == '\u{FFFC}';
        if odd {
            pending_space = true;
            continue;
        }
        if pending_space && !out.is_empty() && !out.ends_with(' ') && c != ' ' {
            out.push(' ');
        }
        pending_space = false;
        out.push(c);
    }
    out
}

fn clean_code_text(text: &str) -> String {
    let normalized = text.replace("\r\n", "\n").replace(['\r', '\u{000b}', '\u{2028}', '\u{2029}'], "\n");
    normalized.split('\n').map(clean_text).collect::<Vec<_>>().join("\n")
}

/// Extracts code lines from a single-cell monospace table such as those created by NoteHighlight.
fn code_table_text(rows: &[Vec<Vec<Content>>]) -> Option<String> {
    let [row] = rows else { return None };
    let [cell] = row.as_slice() else { return None };
    let mut lines = Vec::with_capacity(cell.len());
    let mut total_chars: usize = 0;
    let mut mono_chars: usize = 0;
    for content in cell {
        let Content::Text { runs, list: None, style, .. } = content else { return None };
        if heading_level(style.as_deref()).is_some() {
            return None;
        }
        let mut raw = String::new();
        for run in runs {
            let mono = is_monospace_font(run.font.as_deref());
            for piece in field_pieces(&run.text) {
                if let Piece::Text(text) = piece {
                    let count = text.chars().filter(|c| !c.is_whitespace() && !c.is_control() && *c != '\u{FDDF}').count();
                    total_chars += count;
                    if mono {
                        mono_chars += count;
                    }
                    raw.push_str(text);
                }
            }
        }
        lines.push(clean_code_text(&raw));
    }
    if total_chars == 0 || mono_chars.saturating_mul(5) < total_chars.saturating_mul(4) {
        return None;
    }
    let text = lines.join("\n").trim_end_matches('\n').to_string();
    (!text.trim().is_empty()).then_some(text)
}

fn is_monospace_font(font: Option<&str>) -> bool {
    let Some(name) = font.map(|s| s.trim().to_ascii_lowercase()).filter(|s| !s.is_empty()) else {
        return false;
    };
    matches!(
        name.as_str(),
        "courier"
            | "courier new"
            | "consolas"
            | "menlo"
            | "monaco"
            | "lucida console"
            | "source code pro"
            | "fira code"
            | "cascadia code"
            | "inconsolata"
            | "hack"
            | "iosevka"
            | "anonymous pro"
    ) || name.contains("mono")
}

fn has_extension(name: &str) -> bool {
    match name.rsplit_once('.') {
        Some((stem, ext)) => !stem.is_empty() && !ext.is_empty() && ext.len() <= 5 && ext.chars().all(|c| c.is_ascii_alphanumeric()),
        None => false,
    }
}

/// What a picture's bytes say it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageKind {
    pub ext: &'static str,
    /// Whether a browser draws it.
    pub viewable: bool,
}

/// The picture format by its first bytes. The extension OneNote records is the fallback.
pub fn sniff(bytes: &[u8], recorded: &str) -> ImageKind {
    let kind = |ext, viewable| ImageKind { ext, viewable };
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        kind("png", true)
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        kind("jpg", true)
    } else if bytes.starts_with(b"GIF8") {
        kind("gif", true)
    } else if bytes.starts_with(b"BM") {
        kind("bmp", true)
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        kind("webp", true)
    } else if bytes.starts_with(&[0x49, 0x49, 0x2A, 0x00]) || bytes.starts_with(&[0x4D, 0x4D, 0x00, 0x2A]) {
        kind("tif", false)
    } else if bytes.len() > 44 && bytes[0..4] == [1, 0, 0, 0] && &bytes[40..44] == b" EMF" {
        kind("emf", false)
    } else if bytes.starts_with(&[0xD7, 0xCD, 0xC6, 0x9A]) {
        kind("wmf", false)
    } else {
        match recorded.trim_start_matches('.').to_ascii_lowercase().as_str() {
            "png" => kind("png", true),
            "jpg" | "jpeg" => kind("jpg", true),
            "gif" => kind("gif", true),
            "emf" => kind("emf", false),
            "wmf" => kind("wmf", false),
            _ => kind("bin", false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styled_code_keeps_split_crlf_and_indentation_without_losing_marks() {
        use notecraft_formats::{blocks_to_html, blocks_to_markdown, html, markdown};
        let runs = vec![
            Run { text: "    first\r".into(), bold: true, ..Run::default() },
            Run { text: "\n    second".into(), italic: true, ..Run::default() },
        ];
        let spans = spans_for_runs(&runs, false, true, &mut Loss::default());
        let blocks = styled_paragraph(spans, Some("code"), &runs, true);
        assert_eq!(blocks.len(), 2);
        let md = blocks_to_markdown(&blocks);
        let html = blocks_to_html(&blocks);
        assert!(md.contains("`    `**first**") && md.contains("`    `*second*"), "{md}");
        assert_eq!(markdown::parse(&md), blocks);
        assert_eq!(markdown::parse(&html::to_markdown(&html)), blocks, "{html}");
    }

    #[test]
    fn soft_breaks_and_object_marks_become_single_spaces() {
        assert_eq!(clean_text("one\u{b}two"), "one two");
        assert_eq!(clean_text("a\r\n\r\nb"), "a b");
        assert_eq!(clean_text("\u{FFFC}text"), "text");
        assert_eq!(clean_text("tab\there"), "tab\there");
        assert_eq!(clean_text("مرحبا\u{b}عالم"), "مرحبا عالم");
    }

    #[test]
    fn a_hyperlink_field_code_becomes_a_link_on_the_words_after_it() {
        let run = |t: &str| Run { text: t.into(), ..Run::default() };
        let store = empty_store();
        let page = Page {
            title: "t".into(),
            level: 1,
            blocks: vec![Content::Text {
                runs: vec![run("see \u{FDDF}HYPERLINK \"http://x.example/a\""), run("the page"), run(" and more")],
                list: None,
                depth: 0,
                style: None,
            }],
            ..Page::default()
        };
        let mut attach = |_: &str, _: &[u8]| None;
        let out = convert_page(&store, &[], &page, false, &mut attach);
        let Some(Block::Paragraph(spans, _)) = out.blocks.first() else { panic!("a paragraph") };
        let shown: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(shown, "see the page and more");
        let linked: Vec<&str> = spans.iter().filter(|s| s.link.is_some()).map(|s| s.text.as_str()).collect();
        assert_eq!(linked, ["the page"]);
        assert_eq!(spans.iter().find_map(|s| s.link.as_deref()), Some("http://x.example/a"));
    }

    #[test]
    fn pictures_are_known_by_their_first_bytes() {
        assert_eq!(sniff(&[0x89, b'P', b'N', b'G', 0, 0], "").ext, "png");
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0], "bin").ext, "jpg");
        assert!(!sniff(&[0xD7, 0xCD, 0xC6, 0x9A, 0], "").viewable);
        assert_eq!(sniff(&[0, 1, 2], ".GIF").ext, "gif");
        assert_eq!(sniff(&[0, 1, 2], "").ext, "bin");
    }

    #[test]
    fn a_file_name_has_an_extension_only_when_it_looks_like_one() {
        assert!(has_extension("photo.png"));
        assert!(!has_extension("photo"));
        assert!(!has_extension(".png"));
        assert!(!has_extension("notes v2. final"));
    }

    #[test]
    fn numbered_items_count_per_depth_and_restart_after_other_blocks() {
        let store = empty_store();
        let item = |kind, depth| Content::Text { runs: vec![Run { text: "x".into(), ..Run::default() }], list: Some(kind), depth, style: None };
        let para = Content::Text { runs: vec![Run { text: "p".into(), ..Run::default() }], list: None, depth: 0, style: None };
        let page = Page {
            title: "t".into(),
            level: 1,
            blocks: vec![item(List::Number, 0), item(List::Number, 0), item(List::Number, 1), item(List::Number, 0), para, item(List::Number, 0)],
            ..Page::default()
        };
        let mut attach = |_: &str, _: &[u8]| None;
        let out = convert_page(&store, &[], &page, false, &mut attach);
        let numbers: Vec<usize> = out.blocks.iter().filter_map(|b| if let Block::Item { number, .. } = b { Some(*number) } else { None }).collect();
        assert_eq!(numbers, [1, 2, 1, 3, 1]);
    }

    #[test]
    fn a_table_is_padded_square_and_its_first_row_is_the_header_only_when_asked() {
        let store = empty_store();
        let cell = |t: &str| vec![Content::Text { runs: vec![Run { text: t.into(), ..Run::default() }], list: None, depth: 0, style: None }];
        let page = Page {
            title: "t".into(),
            level: 1,
            blocks: vec![Content::Table { rows: vec![vec![cell("a"), cell("b")], vec![cell("c")]] }],
            ..Page::default()
        };
        let mut attach = |_: &str, _: &[u8]| None;
        let md = convert_page(&store, &[], &page, true, &mut attach);
        let Some(Block::Table { head, rows, .. }) = md.blocks.first() else { panic!("a table") };
        assert_eq!((head.len(), rows.len(), rows[0].len()), (2, 1, 2));
        let html = convert_page(&store, &[], &page, false, &mut attach);
        let Some(Block::Table { head, rows, .. }) = html.blocks.first() else { panic!("a table") };
        assert_eq!((head.len(), rows.len()), (0, 2));
    }

    fn mono_line(parts: &[(&str, Option<(u8, u8, u8)>, bool)]) -> Content {
        Content::Text {
            runs: parts
                .iter()
                .map(|&(text, color, bold)| Run {
                    text: text.into(),
                    font: Some("Courier New".into()),
                    font_explicit: true,
                    color,
                    bold,
                    ..Run::default()
                })
                .collect(),
            list: None,
            depth: 0,
            style: None,
        }
    }

    #[test]
    fn a_single_cell_monospace_table_becomes_a_code_block_with_lines_and_indent() {
        let store = empty_store();
        let cell = vec![
            mono_line(&[("import", Some((0xbb, 0x79, 0x77)), true), (" pysam", None, false)]),
            mono_line(&[("def ", Some((0xbb, 0x79, 0x77)), true), ("check", Some((0x00, 0x44, 0x66)), false), ("():", None, false)]),
            mono_line(&[("    return 1", None, false)]),
        ];
        let page = Page { title: "t".into(), level: 1, blocks: vec![Content::Table { rows: vec![vec![cell]] }], ..Page::default() };
        let mut attach = |_: &str, _: &[u8]| None;
        let out = convert_page(&store, &[], &page, false, &mut attach);
        assert_eq!(out.tables, 0);
        assert_eq!(out.blocks.len(), 1);
        let Some(Block::Code { lang, text, .. }) = out.blocks.first() else {
            panic!("expected Block::Code, got {:?}", out.blocks);
        };
        assert!(lang.is_empty());
        assert_eq!(text, "import pysam\ndef check():\n    return 1");
    }

    #[test]
    fn a_single_cell_single_line_monospace_table_becomes_a_code_block() {
        let store = empty_store();
        let cell = vec![mono_line(&[("samtools view reads.bam | head", None, false)])];
        let page = Page { title: "t".into(), level: 1, blocks: vec![Content::Table { rows: vec![vec![cell]] }], ..Page::default() };
        let mut attach = |_: &str, _: &[u8]| None;
        let out = convert_page(&store, &[], &page, false, &mut attach);
        assert_eq!(out.tables, 0);
        assert!(matches!(out.blocks.first(), Some(Block::Code { text, .. }) if text == "samtools view reads.bam | head"), "{:?}", out.blocks);
    }

    #[test]
    fn a_mostly_monospace_single_cell_table_becomes_a_code_block() {
        let store = empty_store();
        let cell = vec![
            mono_line(&[("mkdir -p ~/demo && cd ~/demo", None, false)]),
            mono_line(&[("tar -xzvf demo.tar.gz", None, false)]),
            mono_line(&[("nextflow pull epi2me-labs/wf-aav-qc", None, false)]),
            mono_line(&[("nextflow run epi2me-labs/wf-aav-qc --help", None, false)]),
            Content::Text {
                runs: vec![Run { text: "NXF_VER=25.10.4 nextflow run".into(), font: Some("Aptos".into()), font_explicit: true, ..Run::default() }],
                list: None,
                depth: 0,
                style: None,
            },
        ];
        let page = Page { title: "t".into(), level: 1, blocks: vec![Content::Table { rows: vec![vec![cell]] }], ..Page::default() };
        let mut attach = |_: &str, _: &[u8]| None;
        let out = convert_page(&store, &[], &page, false, &mut attach);
        assert_eq!(out.tables, 0);
        let Some(Block::Code { text, .. }) = out.blocks.first() else {
            panic!("expected Block::Code, got {:?}", out.blocks);
        };
        assert_eq!(text.lines().count(), 5);
        assert!(text.ends_with("NXF_VER=25.10.4 nextflow run"));
    }

    #[test]
    fn a_single_cell_monospace_table_preserves_embedded_line_breaks() {
        let store = empty_store();
        let cell = vec![mono_line(&[("echo one\u{000b}  echo two\r\n  echo three", None, false)])];
        let page = Page { title: "t".into(), level: 1, blocks: vec![Content::Table { rows: vec![vec![cell]] }], ..Page::default() };
        let mut attach = |_: &str, _: &[u8]| None;
        let out = convert_page(&store, &[], &page, false, &mut attach);
        assert_eq!(out.tables, 0);
        assert!(matches!(out.blocks.first(), Some(Block::Code { text, .. }) if text == "echo one\n  echo two\n  echo three"), "{:?}", out.blocks);
    }

    #[test]
    fn non_code_single_cell_and_multi_cell_tables_stay_tables() {
        let store = empty_store();
        let mut attach = |_: &str, _: &[u8]| None;

        // Proportional prose with a short inline monospace command.
        let prose_cell = vec![Content::Text {
            runs: vec![
                Run { text: "Remember to double-check all reference contigs before running ".into(), font: Some("Aptos".into()), ..Run::default() },
                Run { text: "samtools".into(), font: Some("Courier New".into()), ..Run::default() },
            ],
            list: None,
            depth: 0,
            style: None,
        }];
        let prose_page = Page { title: "t".into(), level: 1, blocks: vec![Content::Table { rows: vec![vec![prose_cell]] }], ..Page::default() };
        let out = convert_page(&store, &[], &prose_page, false, &mut attach);
        assert_eq!(out.tables, 1);
        assert!(matches!(out.blocks.first(), Some(Block::Table { .. })));

        // Heading inside a monospace cell stays a table.
        let heading_cell = vec![Content::Text {
            runs: vec![Run { text: "Title".into(), font: Some("Courier New".into()), ..Run::default() }],
            list: None,
            depth: 0,
            style: Some("h1".into()),
        }];
        let heading_page = Page { title: "t".into(), level: 1, blocks: vec![Content::Table { rows: vec![vec![heading_cell]] }], ..Page::default() };
        let out = convert_page(&store, &[], &heading_page, false, &mut attach);
        assert_eq!(out.tables, 1);
        assert!(matches!(out.blocks.first(), Some(Block::Table { .. })));

        // List item inside a monospace cell stays a table.
        let list_cell = vec![Content::Text {
            runs: vec![Run { text: "item".into(), font: Some("Courier New".into()), ..Run::default() }],
            list: Some(List::Bullet),
            depth: 0,
            style: None,
        }];
        let list_page = Page { title: "t".into(), level: 1, blocks: vec![Content::Table { rows: vec![vec![list_cell]] }], ..Page::default() };
        let out = convert_page(&store, &[], &list_page, false, &mut attach);
        assert_eq!(out.tables, 1);
        assert!(matches!(out.blocks.first(), Some(Block::Table { .. })));

        // Picture inside a monospace cell stays a table.
        let pic_cell = vec![
            mono_line(&[("code", None, false)]),
            Content::Picture { name: "x.png".into(), alt: String::new(), file: None, ext: "png".into(), size: None },
        ];
        let pic_page = Page { title: "t".into(), level: 1, blocks: vec![Content::Table { rows: vec![vec![pic_cell]] }], ..Page::default() };
        let out = convert_page(&store, &[], &pic_page, false, &mut attach);
        assert_eq!(out.tables, 1);
        assert!(matches!(out.blocks.first(), Some(Block::Table { .. })));

        // Multi-column table of monospace text stays a table.
        let two_col = Page {
            title: "t".into(),
            level: 1,
            blocks: vec![Content::Table { rows: vec![vec![vec![mono_line(&[("a", None, false)])], vec![mono_line(&[("b", None, false)])]]] }],
            ..Page::default()
        };
        let out = convert_page(&store, &[], &two_col, false, &mut attach);
        assert_eq!(out.tables, 1);
        assert!(matches!(out.blocks.first(), Some(Block::Table { .. })));
    }

    #[test]
    fn a_picture_whose_bytes_are_missing_is_counted_not_invented() {
        let store = empty_store();
        let page = Page {
            title: "t".into(),
            level: 1,
            blocks: vec![Content::Picture {
                name: "a.png".into(),
                alt: String::new(),
                file: Some("<ifndf>{00000000-0000-0000-0000-000000000000}".into()),
                ext: String::new(),
                size: None,
            }],
            ..Page::default()
        };
        let mut attach = |_: &str, _: &[u8]| Some("assets/x".to_string());
        let out = convert_page(&store, &[], &page, false, &mut attach);
        assert!(out.blocks.is_empty());
        assert_eq!(out.loss.missing_data, 1);
    }

    /// A picture or file whose bytes are present but that the store refuses is counted
    /// as not carried over, not dropped in silence. An unviewable picture that is
    /// refused is not also counted as kept as a file.
    #[test]
    fn a_picture_or_file_the_store_refuses_is_counted_not_dropped() {
        use notecraft_onenote::testing::OneNote;
        let png = include_bytes!("../tests/fixtures/synthetic-pixel.png");
        let mut one = OneNote::new();
        one.page_with_attachments(
            "Assets",
            1,
            &[OneNote::line("words")],
            &[
                OneNote::picture("sample.png", "Synthetic raster", "png", png),
                OneNote::picture("drawing.wmf", "Metafile", "wmf", &[0xD7, 0xCD, 0xC6, 0x9A, 0]),
                OneNote::file("sample.txt", "txt", b"synthetic attachment bytes"),
            ],
        );
        let data = one.finish();
        let store = notecraft_onenote::read(&data).expect("a synthetic section");
        let page = notecraft_onenote::section(&store).pages.into_iter().next().expect("a page");
        let mut attach = |_: &str, _: &[u8]| None;
        let out = convert_page(&store, &data, &page, false, &mut attach);
        assert_eq!((out.images, out.files), (0, 0));
        assert_eq!(out.loss.missing_data, 3, "each refused attachment is counted");
        assert_eq!(out.loss.unviewable_images, 0, "a refused picture was not kept as a file");
    }

    fn empty_store() -> Store {
        let data = notecraft_onenote::testing::OneNote::new().finish();
        notecraft_onenote::read(&data).expect("an empty section reads")
    }

    #[test]
    fn a_page_with_ink_keeps_its_boxes_where_they_were_and_pictures_their_size() {
        use notecraft_onenote::{Ink, InkPoint, InkStroke, Place};
        let line = |t: &str| Content::Text { runs: vec![Run { text: t.into(), ..Run::default() }], list: None, depth: 0, style: None };
        let stroke = InkStroke { points: vec![InkPoint { x: 1.0, y: 1.0, pressure: None }], colour: None, width: 0.1, highlighter: false };
        let page = Page {
            title: "t".into(),
            level: 1,
            blocks: vec![line("a"), line(" "), line("b"), line("c")],
            places: vec![Place { x: Some(2.0), y: Some(5.0), width: Some(10.0), picture: None, blocks: 2 }, Place { blocks: 2, ..Place::default() }],
            ink: Ink { strokes: vec![stroke], unread: 0, ..Ink::default() },
        };
        let store = notecraft_onenote::read(&notecraft_onenote::testing::OneNote::new().finish()).expect("an empty section");
        let out = convert_page(&store, &[], &page, false, &mut |_, _| None);
        let boxes = out.boxes.expect("boxes");
        assert_eq!(boxes.iter().map(|b| b.blocks).sum::<usize>(), out.blocks.len());
        assert_eq!(boxes.first().map(|b| (b.x, b.y, b.width, b.blocks)), Some((96.0, 240.0, 480.0, 1)));
        assert_eq!(boxes.get(1).map(|b| (b.x, b.blocks)), Some((48.0, 2)));
    }

    #[test]
    fn a_scaled_picture_inside_an_outline_keeps_its_size_and_pushes_the_box_below_down() {
        use notecraft_onenote::testing::OneNote;
        use notecraft_onenote::{Ink, InkPoint, InkStroke, Place};
        let png = include_bytes!("../tests/fixtures/synthetic-pixel.png");
        let mut one = OneNote::new();
        let shots = [OneNote::picture("a.png", "", "png", png).sized(8.0, 4.5), OneNote::picture("b.png", "", "png", png).sized(8.0, 4.5)];
        one.page_with_attachments("Shots", 1, &[], &shots);
        let data = one.finish();
        let store = notecraft_onenote::read(&data).expect("a synthetic section");
        let mut page = notecraft_onenote::section(&store).pages.into_iter().next().expect("a page");
        assert_eq!(page.blocks.len(), 2, "{:?}", page.blocks);
        // Two boxes OneNote stacked edge to edge: the second starts one half-inch below the
        // first, but the first holds a picture four and a half half-inches tall.
        page.places = vec![
            Place { x: Some(1.0), y: Some(1.0), width: Some(10.0), picture: None, blocks: 1 },
            Place { x: Some(1.0), y: Some(2.0), width: Some(10.0), picture: None, blocks: 1 },
        ];
        page.ink = Ink {
            strokes: vec![InkStroke { points: vec![InkPoint { x: 1.0, y: 1.0, pressure: None }], colour: None, width: 0.1, highlighter: false }],
            ..Ink::default()
        };
        let out = convert_page(&store, &data, &page, false, &mut |name: &str, _: &[u8]| Some(format!("assets/{name}")));
        let sizes: Vec<_> =
            out.blocks.iter().filter_map(|b| if let Block::Image { width, height, .. } = b { Some((*width, *height)) } else { None }).collect();
        assert_eq!(sizes, [(Some(8.0 * PER_HALF_INCH), Some(4.5 * PER_HALF_INCH)); 2], "the picture keeps OneNote's displayed size");
        let boxes = out.boxes.expect("boxes");
        let (first, second) = (&boxes[0], &boxes[1]);
        assert!(second.y >= first.y + 4.5 * PER_HALF_INCH, "the box below moves down past the picture: {} then {}", first.y, second.y);
    }

    #[test]
    fn boxes_side_by_side_keep_their_own_places() {
        use notecraft_onenote::{Ink, InkPoint, InkStroke, Place};
        let line = |t: &str| Content::Text { runs: vec![Run { text: t.into(), ..Run::default() }], list: None, depth: 0, style: None };
        let lines: Vec<Content> = (0..6).map(|n| line(&format!("line {n}"))).collect();
        let page = Page {
            title: "t".into(),
            level: 1,
            blocks: lines,
            places: vec![
                Place { x: Some(1.0), y: Some(1.0), width: Some(5.0), picture: None, blocks: 5 },
                Place { x: Some(8.0), y: Some(1.0), width: Some(5.0), picture: None, blocks: 1 },
            ],
            ink: Ink {
                strokes: vec![InkStroke { points: vec![InkPoint { x: 1.0, y: 1.0, pressure: None }], colour: None, width: 0.1, highlighter: false }],
                ..Ink::default()
            },
        };
        let out = convert_page(&empty_store(), &[], &page, false, &mut |_, _| None);
        let boxes = out.boxes.expect("boxes");
        assert_eq!(boxes.iter().map(|b| b.y).collect::<Vec<_>>(), [PER_HALF_INCH, PER_HALF_INCH], "a box beside another is not pushed down");
    }

    #[test]
    fn side_by_side_boxes_without_ink_keep_their_own_places() {
        use notecraft_onenote::Place;
        let line = |t: &str| Content::Text { runs: vec![Run { text: t.into(), ..Run::default() }], list: None, depth: 0, style: None };
        let page = Page {
            title: "Columns".into(),
            level: 1,
            blocks: vec![line("left 1"), line("left 2"), line("right 1")],
            places: vec![
                Place { x: Some(1.0), y: Some(2.0), width: Some(5.0), picture: None, blocks: 2 },
                Place { x: Some(8.0), y: Some(2.0), width: Some(5.0), picture: None, blocks: 1 },
            ],
            ..Page::default()
        };
        let out = convert_page(&empty_store(), &[], &page, false, &mut |_, _| None);
        let boxes = out.boxes.expect("column layout should keep its boxes without ink");
        assert_eq!(boxes.len(), 2);
        assert_eq!((boxes[0].x, boxes[0].y, boxes[0].width, boxes[0].blocks), (PER_HALF_INCH, 2.0 * PER_HALF_INCH, 5.0 * PER_HALF_INCH, 2));
        assert_eq!((boxes[1].x, boxes[1].y, boxes[1].width, boxes[1].blocks), (8.0 * PER_HALF_INCH, 2.0 * PER_HALF_INCH, 5.0 * PER_HALF_INCH, 1));
    }

    #[test]
    fn single_column_page_without_ink_stays_unboxed() {
        use notecraft_onenote::Place;
        let line = |t: &str| Content::Text { runs: vec![Run { text: t.into(), ..Run::default() }], list: None, depth: 0, style: None };
        let page = Page {
            title: "Plain".into(),
            level: 1,
            blocks: vec![line("first"), line("second")],
            places: vec![
                Place { x: Some(1.0), y: Some(1.0), width: Some(10.0), picture: None, blocks: 1 },
                Place { x: Some(1.2), y: Some(2.5), width: Some(10.0), picture: None, blocks: 1 },
            ],
            ..Page::default()
        };
        let out = convert_page(&empty_store(), &[], &page, false, &mut |_, _| None);
        assert!(out.boxes.is_none(), "single-column pages without ink stay plain");
    }

    #[test]
    fn a_placed_picture_is_fitted_to_its_layout_max_width() {
        use notecraft_onenote::Place;
        let png = include_bytes!("../tests/fixtures/synthetic-pixel.png");
        let mut one = notecraft_onenote::testing::OneNote::new();
        one.page_with_attachments("Pic", 1, &[], &[notecraft_onenote::testing::OneNote::picture("p.png", "", "png", png)]);
        let data = one.finish();
        let store = notecraft_onenote::read(&data).expect("read");
        let mut page = notecraft_onenote::section(&store).pages.into_iter().next().expect("page");
        page.blocks.push(Content::Text { runs: vec![Run { text: "Below".into(), ..Run::default() }], list: None, depth: 0, style: None });
        page.places = vec![
            Place { x: Some(10.0), y: Some(2.0), width: Some(6.0), picture: Some((20.0, 10.0)), blocks: 1 },
            Place { x: Some(10.0), y: Some(3.0), width: Some(6.0), picture: None, blocks: 1 },
        ];
        // Add a second box at another column so placement runs without ink.
        page.blocks.push(Content::Text { runs: vec![Run { text: "Side".into(), ..Run::default() }], list: None, depth: 0, style: None });
        page.places.push(Place { x: Some(1.0), y: Some(2.0), width: Some(5.0), picture: None, blocks: 1 });
        let out = convert_page(&store, &data, &page, false, &mut |name: &str, _: &[u8]| Some(format!("assets/{name}")));
        let Some(Block::Image { width, height, .. }) = out.blocks.first() else { panic!("expected image") };
        assert_eq!((*width, *height), (Some(6.0 * PER_HALF_INCH), Some(3.0 * PER_HALF_INCH)));
        let boxes = out.boxes.expect("boxes");
        assert_eq!(boxes[0].width, 6.0 * PER_HALF_INCH);
        assert_eq!(boxes[1].y, 2.0 * PER_HALF_INCH + 3.0 * PER_HALF_INCH + LINE_HEIGHT);
    }

    #[test]
    fn multiline_table_cell_keeps_line_breaks_between_entries() {
        let store = empty_store();
        let line = |t: &str| Content::Text { runs: vec![Run { text: t.into(), ..Run::default() }], list: None, depth: 0, style: None };
        let cell = vec![line("H: 63%"), line("O: 23%"), line("C: 10%")];
        let page =
            Page { title: "t".into(), level: 1, blocks: vec![Content::Table { rows: vec![vec![cell, vec![line("Trace:")]]] }], ..Page::default() };
        let out = convert_page(&store, &[], &page, false, &mut |_, _| None);
        let Some(Block::Table { rows, .. }) = out.blocks.first() else { panic!("expected table") };
        let joined: String = rows[0][0].iter().map(|s| s.text.as_str()).collect();
        assert_eq!(joined, "H: 63%\nO: 23%\nC: 10%");
    }

    #[test]
    fn paragraph_styles_and_run_formatting_convert_to_notecraft_blocks_and_spans() {
        let store = empty_store();
        let styled_line = |text: &str, style: &str| Content::Text {
            runs: vec![Run { text: text.into(), font_size: Some(32), color: Some((0x1E, 0x4D, 0x7E)), ..Run::default() }],
            list: None,
            depth: 0,
            style: Some(style.into()),
        };
        let formatted = Content::Text {
            runs: vec![
                Run {
                    text: "styled".into(),
                    bold: true,
                    italic: true,
                    underline: true,
                    strike: true,
                    superscript: true,
                    font: Some("Georgia".into()),
                    font_size: Some(28),
                    color: Some((0xC0, 0x00, 0x00)),
                    highlight: Some((0xFF, 0xFF, 0x00)),
                    ..Run::default()
                },
                Run { text: "sub".into(), subscript: true, ..Run::default() },
            ],
            list: None,
            depth: 0,
            style: Some("p".into()),
        };
        let page = Page {
            title: "t".into(),
            level: 1,
            blocks: vec![
                styled_line("Premise", "h1"),
                styled_line("Analysis", "h2"),
                styled_line("A quote", "cite"),
                Content::Text {
                    runs: vec![Run { text: "let x = 1;\u{000b}let y = 2;".into(), ..Run::default() }],
                    list: None,
                    depth: 0,
                    style: Some("code".into()),
                },
                formatted,
            ],
            ..Page::default()
        };
        let out = convert_page(&store, &[], &page, false, &mut |_, _| None);
        assert_eq!(out.loss.underlined_runs, 0, "underline is carried over instead of lost");
        assert_eq!(out.blocks.len(), 5);
        match &out.blocks[0] {
            Block::Heading { level: 1, spans, .. } => {
                assert_eq!(spans[0].text, "Premise");
                assert_eq!(spans[0].font_size, None, "heading omits raw style font size so NoteCraft's H1 style applies");
                assert_eq!(spans[0].colour.as_deref(), Some("#1e4d7e"));
            }
            other => panic!("expected H1, got {other:?}"),
        }
        assert!(matches!(&out.blocks[1], Block::Heading { level: 2, spans, .. } if spans[0].text == "Analysis"));
        assert!(matches!(&out.blocks[2], Block::Quote(spans, _) if spans[0].text == "A quote"));
        assert!(matches!(&out.blocks[3], Block::Code { text, .. } if text == "let x = 1;\nlet y = 2;"));
        let Some(Block::Paragraph(spans, _)) = out.blocks.get(4) else { panic!("expected paragraph") };
        assert!(spans[0].bold && spans[0].italic && spans[0].underline && spans[0].strike);
        assert_eq!(spans[0].script, Some(Script::Superscript));
        assert_eq!(spans[0].font_family.as_deref(), Some("Georgia"));
        assert_eq!(spans[0].font_size, Some(14));
        assert_eq!(spans[0].colour.as_deref(), Some("#c00000"));
        assert_eq!(spans[0].highlight.as_deref(), Some("#ffff00"));
        assert_eq!(spans[1].script, Some(Script::Subscript));
    }
}
