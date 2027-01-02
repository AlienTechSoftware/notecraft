//! The page, written on directly: a caret in the page itself, like OneNote and Word.
//!
//! The page is a list of blocks. The block under the caret is a text box drawn in that
//! block's own typography; every other block is drawn finished. Typing changes the block,
//! Enter starts the next one, Backspace at the start joins it to the one above, and Tab
//! indents a list item. Nothing shows the page's markup: the source is a separate pane
//! behind the Code button.
//!
//! The document is the blocks. After every change they are written back to the page's own
//! format (`notecraft_formats::render`), so the file on disk stays HTML or Markdown.

use crate::pagetext;
use crate::preview;
use crate::theme::Tokens;
use egui::text::{CCursor, CharIndex, LayoutJob};
use egui::{Key, Sense, Ui, vec2};
use notecraft_formats::markdown::{Block, Span, parse_inline};
use unicode_segmentation::GraphemeCursor;
pub(crate) mod calculator;
mod inline_edit;
pub use inline_edit::InlineEdit;

fn spans_to_editor(spans: &[Span]) -> String {
    notecraft_formats::render::editable_spans(spans).0
}

fn spans_of(block: &Block) -> Option<&[Span]> {
    match block {
        Block::Heading { spans, .. } | Block::Paragraph(spans, _) | Block::Quote(spans, _) | Block::Item { spans, .. } => Some(spans),
        _ => None,
    }
}

use notecraft_model::Tag;

/// Where the caret was drawn this frame: its rectangle, line rectangle, pass and block.
#[cfg(feature = "voice")]
pub fn caret_anchor_id() -> egui::Id {
    egui::Id::new("notecraft-caret-anchor")
}

/// The room under the page and pass: where appended dictation will appear.
#[cfg(feature = "voice")]
pub fn page_end_anchor_id() -> egui::Id {
    egui::Id::new("notecraft-page-end-anchor")
}

#[cfg(feature = "voice")]
fn remember_caret_anchor(ui: &Ui, out: &egui::text_edit::TextEditOutput, caret: &Caret) {
    let at = caret.selection.0.max(caret.selection.1).min(caret.text.chars().count());
    let spot = out.galley.pos_from_cursor(egui::text::CCursor::new(at)).translate(out.galley_pos.to_vec2());
    let pass = ui.ctx().cumulative_pass_nr();
    ui.ctx().data_mut(|d| d.insert_temp(caret_anchor_id(), (spot, out.response.rect, pass, caret.block)));
}

/// Where a selection that a right click collapsed is to be put back: `(block, primary, secondary)`.
/// Set by the container, taken by the block's text box on the next frame. A text box moves its
/// selection to the pointer the moment any button goes down, so a menu that acts on the words
/// (Cut, Copy, Bold) would find none selected unless they are put back.
pub fn restore_selection_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("restore-selection", ctx.viewport_id()))
}

/// Visible anchor of a drag begun before the paragraph had an editable widget.
pub(crate) fn carried_drag_anchor_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("carried-drag-anchor", ctx.viewport_id()))
}

/// Asks the page to bring the caret's line into view the next time it is drawn: a search hit
/// (issue #529) or a note container (issue #560) the keyboard has just gone to, below the fold.
pub fn reveal_caret(ctx: &egui::Context) {
    // The id first: it reads the context, which is locked while its data is written.
    let id = reveal_caret_id(ctx);
    ctx.data_mut(|d| d.insert_temp(id, true));
}

/// Tells the page that the caret's line has another number than when it was last drawn, though
/// nobody moved the caret: lines came or went above it. Its text box is another one to egui.
pub(crate) fn caret_line_moved(ctx: &egui::Context) {
    let id = caret_line_moved_id(ctx);
    ctx.data_mut(|d| d.insert_temp(id, true));
}

fn caret_line_moved_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("caret-line-moved", ctx.viewport_id()))
}

/// Hands the keyboard and the cursor from the text box the caret's line had to `id`, the one it has
/// now. Called before that box reads this frame's keys, so a letter typed in this frame is not lost.
/// A search box or another control that has the keyboard keeps it.
fn keep_typing_in(ctx: &egui::Context, id: egui::Id) {
    let moved = caret_line_moved_id(ctx);
    if !ctx.data_mut(|d| d.remove_temp::<bool>(moved)).unwrap_or(false) {
        return;
    }
    let Some(old) = caret_widget(ctx).filter(|old| *old != id) else { return };
    if let Some(state) = egui::TextEdit::load_state(ctx, old) {
        state.store(ctx, id);
    }
    if ctx.memory(|m| m.has_focus(old)) {
        ctx.memory_mut(|m| m.request_focus(id));
    }
}

fn reveal_caret_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("reveal-caret", ctx.viewport_id()))
}

/// What the caret is in, and the text it is editing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Caret {
    /// The block the caret is in.
    pub block: usize,
    /// That block's text while it is being edited (inline marks included, nothing else).
    pub text: String,
    /// Ask egui for the keyboard on the next frame.
    pub focus: bool,
    /// What is selected inside the block, as character positions. Equal when nothing is
    /// selected: that is where a mark or a snippet goes.
    pub selection: (usize, usize),
    /// Where the caret should land when the block takes the keyboard: the character the
    /// click was on. `None` puts it at the end.
    pub place: Option<usize>,
    /// Which cell of a table the caret is in, as (row, column), where row 0 is the
    /// heading. `None` for every other kind of block.
    pub cell: Option<(usize, usize)>,
    /// The far corner of a block of cells dragged across, with `cell` as the near one.
    /// `None` while one cell is being written in, which is the ordinary case.
    pub span: Option<(usize, usize)>,
    /// Literal/image identity for this visit to the editor, independent of storage quoting.
    pub inline: Option<InlineEdit>,
}

impl Caret {
    fn ensure_inline(&mut self, block: &Block) -> &mut InlineEdit {
        self.inline.get_or_insert_with(|| {
            self.cell.and_then(|cell| cell_spans(block, cell)).map(InlineEdit::from_spans).unwrap_or_else(|| InlineEdit::new(block, true))
        })
    }

    pub fn write(&mut self, block: &mut Block) {
        let text = self.text.clone();
        if let Some(cell) = self.cell {
            let spans = self.ensure_inline(block).parse(&text);
            if let Some(value) = cell_spans_mut(block, cell) {
                *value = spans;
            }
        } else {
            self.ensure_inline(block).write(block, &text);
        }
        // The parse may have consumed markup the caller put in (a wrap, a pasted link), so
        // the caret's text is always the canonical visible projection of the spans.
        if let Some(inline) = self.inline.as_ref() {
            self.text = inline.text().to_owned();
        }
        let len = self.text.chars().count();
        self.selection = (self.selection.0.min(len), self.selection.1.min(len));
    }

    /// Reads the caret's text again from its line, after a change from the ribbon rewrote it.
    /// The view's head goes with its old text: what it leaves off is the line's own head now,
    /// a tag typed by hand included (review of #1068).
    pub fn reload(&mut self, block: &Block) {
        self.text = caret_text(block);
        if let Some(inline) = self.inline.as_mut() {
            inline.forget_head();
        }
    }

    /// Brings the view up to what was typed by writing it on a copy of its line. The view's
    /// record of its real line is kept, since the copy is thrown away and the real line has
    /// not changed (review of #1068).
    fn write_on_copy(&mut self, block: &Block) {
        let record = self.ensure_inline(block).head_record();
        let mut scratch = block.clone();
        self.write(&mut scratch);
        if let Some(inline) = self.inline.as_mut() {
            inline.keep_head_record(record);
        }
    }

    pub fn parse(&self, block: &Block, text: &str) -> Vec<Span> {
        self.inline.clone().unwrap_or_else(|| InlineEdit::new(block, true)).parse(text)
    }

    /// A clipboard fragment from the semantic line, including literal/image identity. The lines of
    /// a table's cell are paragraphs of their own, because a line break inside a paragraph is only
    /// a space in the clipboard's HTML (issue #1206).
    pub fn copied_blocks(&self, block: &Block) -> Option<Vec<Block>> {
        let a = self.selection.0.min(self.selection.1);
        let b = self.selection.0.max(self.selection.1);
        if a == b {
            return None;
        }
        match block {
            Block::Code { lang, .. } => {
                Some(vec![Block::Code { lang: lang.clone(), text: self.text.chars().skip(a).take(b - a).collect(), emoji: Vec::new() }])
            }
            Block::MathBlock(_, _) => Some(vec![Block::MathBlock(self.text.chars().skip(a).take(b - a).collect(), Vec::new())]),
            _ => {
                let mut caret = self.clone();
                let spans = caret.ensure_inline(block).selected(&self.text, a..b)?;
                if self.cell.is_none() {
                    return Some(vec![Block::Paragraph(spans, Vec::new())]);
                }
                let (mut lines, mut line) = (Vec::new(), Vec::new());
                for span in spans {
                    if span.image.is_some() {
                        line.push(span);
                        continue;
                    }
                    for (i, words) in span.text.split('\n').enumerate() {
                        if i > 0 {
                            lines.push(Block::Paragraph(std::mem::take(&mut line), Vec::new()));
                        }
                        let words = words.strip_suffix('\r').unwrap_or(words);
                        if !words.is_empty() {
                            line.push(Span { text: words.into(), ..span.clone() });
                        }
                    }
                }
                lines.push(Block::Paragraph(line, Vec::new()));
                Some(lines)
            }
        }
    }

    /// Dialog edits (links, video): replace the visible characters `range` with
    /// `replacement`, which may carry markup. Done on the spans because the words before
    /// and after can look identical in the visible text while meaning something else.
    pub fn replace_range(&mut self, block: &Block, range: (usize, usize), replacement: &str) {
        let inline = self.ensure_inline(block);
        inline.replace(range.0..range.1, replacement);
        self.text = inline.text().to_owned();
        let end = (range.0.min(range.1) + markup_visible_len(replacement)).min(self.text.chars().count());
        self.selection = (end, end);
        self.place = Some(end);
        self.focus = true;
    }

    /// Links the visible characters `range` to `link`, or unlinks them with `None`, without
    /// touching their words or any other formatting (#802). The caret goes after them.
    pub fn link_words(&mut self, block: &Block, range: (usize, usize), link: Option<&str>) {
        let (a, b) = (range.0.min(range.1), range.0.max(range.1));
        let inline = self.ensure_inline(block);
        inline.set_link(a..b, link);
        self.text = inline.text().to_owned();
        let end = b.min(self.text.chars().count());
        self.selection = (end, end);
        self.place = Some(end);
        self.focus = true;
    }

    /// Puts the words `with` in place of the visible characters `range`, keeping the style and
    /// link of what they replace (issue #276). `with` is words, not markup. The caret goes after
    /// them.
    pub fn replace_words(&mut self, block: &Block, range: (usize, usize), with: &str) {
        let inline = self.ensure_inline(block);
        inline.replace_keeping(range.0..range.1, with);
        self.text = inline.text().to_owned();
        let end = (range.0.min(range.1) + with.chars().count()).min(self.text.chars().count());
        self.selection = (end, end);
        self.place = Some(end);
        self.focus = true;
    }

    /// Clear only the active text/cell and hydrate the same editing target afterwards.
    pub fn clear_marks(&mut self, block: &mut Block) {
        self.write(block);
        if let Some(cell) = self.cell {
            if let Some(spans) = cell_spans_mut(block, cell) {
                clear_span_marks(spans);
            }
            self.text = cell_text(block, cell).unwrap_or_default();
        } else {
            clear_marks(block);
            self.text = caret_text(block);
        }
        self.inline = None;
        self.selection = (0, self.text.chars().count());
    }

    pub fn format(&mut self, block: &Block, format: InlineFormat) -> Option<(String, (usize, usize))> {
        let (text, selection) = (self.text.clone(), self.selection);
        let inline = self.ensure_inline(block);
        let before = inline.spans().to_vec();
        let out = inline.format(&text, selection, format)?;
        // Formatting leaves the visible words where they were, so the text alone cannot
        // say whether anything changed; the spans can.
        (inline.spans() != before.as_slice()).then_some(out)
    }

    pub fn fonts(&self, block: &Block) -> Option<FontSelection> {
        self.inline.clone().unwrap_or_else(|| InlineEdit::new(block, true)).fonts(&self.text, self.selection)
    }

    /// The formatting at the caret or of its selection, for the Format Painter.
    pub fn style(&self, block: &Block) -> Option<Span> {
        self.inline.clone().unwrap_or_else(|| InlineEdit::new(block, true)).style(&self.text, self.selection)
    }

    /// Gives the selected words `style`, for the Format Painter.
    pub fn paint(&mut self, block: &Block, style: &Span) -> Option<(String, (usize, usize))> {
        let (text, selection) = (self.text.clone(), self.selection);
        let inline = self.ensure_inline(block);
        let before = inline.spans().to_vec();
        let out = inline.paint(&text, selection, style)?;
        (inline.spans() != before.as_slice()).then_some(out)
    }
}

/// The block of cells a caret covers, as (top-left, bottom-right), or `None` when it is
/// in one cell. Both corners are inclusive, and they come back sorted however the drag
/// went: up and to the left is the same block as down and to the right.
pub fn cell_range(caret: &Caret) -> Option<((usize, usize), (usize, usize))> {
    let (from, to) = (caret.cell?, caret.span?);
    Some(((from.0.min(to.0), from.1.min(to.1)), (from.0.max(to.0), from.1.max(to.1))))
}

/// Empties the picked cells of the table `block`. False, with nothing done, when none are picked.
pub fn clear_cells(block: &mut Block, caret: &mut Caret) -> bool {
    let Some(((r0, c0), (r1, c1))) = cell_range(caret) else { return false };
    for cell in (r0..=r1).flat_map(|r| (c0..=c1).map(move |c| (r, c))) {
        set_cell_text(block, cell, "");
    }
    // The caret is in the first of them and holds its words, which go back into the cell when the
    // caret leaves it.
    caret.text.clear();
    caret.inline = None;
    caret.selection = (0, 0);
    true
}

/// The picked cells of the table `block` as a table of their own, and as the text other programs
/// take: a tab between two cells and a line for a row, as a spreadsheet writes them.
pub fn copied_cells(block: &Block, caret: &Caret) -> Option<(Block, String)> {
    let ((r0, c0), (r1, c1)) = cell_range(caret)?;
    let rows: Vec<Vec<Vec<Span>>> =
        (r0..=r1).map(|r| (c0..=c1).map(|c| cell_spans(block, (r, c)).map(<[Span]>::to_vec).unwrap_or_default()).collect()).collect();
    let words = |cell: &Vec<Span>| {
        let text = notecraft_formats::render::blocks_to_text(&[Block::Paragraph(cell.clone(), Vec::new())]);
        // Words on several lines would be read as several rows without the quotes, and quotes round
        // the words as marks of the cell.
        if text.contains(['\n', '\r', '\t']) || text.starts_with('"') { format!("\"{}\"", text.replace('"', "\"\"")) } else { text }
    };
    let text = rows.iter().map(|row| row.iter().map(words).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n");
    Some((Block::Table { head: Vec::new(), rows, emoji: Vec::new() }, text))
}

/// The cells of a paste that is one table and nothing else, a row at a time.
pub fn pasted_cells(pasted: &[Block]) -> Option<Vec<Vec<Vec<Span>>>> {
    let mut with_words = pasted.iter().filter(|block| !is_empty_line(block));
    let (Some(Block::Table { head, rows, .. }), None) = (with_words.next(), with_words.next()) else { return None };
    // A table without a heading row has an empty one.
    Some(std::iter::once(head).chain(rows).filter(|row| !row.is_empty()).cloned().collect())
}

/// Puts `cells` into the table `block`, the first at the caret's cell or at the first one picked and
/// the others beside and below it, over what is there. The table gets the rows and columns it lacks.
/// The caret stays in that first cell. Returns the last cell written.
pub fn paste_cells(block: &mut Block, caret: &mut Caret, cells: Vec<Vec<Vec<Span>>>) -> Option<(usize, usize)> {
    let (row, column) = cell_range(caret).map(|(first, _)| first).or(caret.cell)?;
    let Block::Table { head, rows, .. } = block else { return None };
    let (height, width) = (cells.len(), cells.iter().map(Vec::len).max().unwrap_or(0));
    if height == 0 || width == 0 {
        return None;
    }
    let columns = rows.iter().map(Vec::len).fold(head.len(), usize::max).max(column + width);
    let missing = (row + height).saturating_sub(1 + rows.len());
    rows.extend(std::iter::repeat_with(Vec::new).take(missing));
    for line in std::iter::once(head).chain(rows.iter_mut()) {
        line.resize(columns, Vec::new());
    }
    for (r, line) in cells.into_iter().enumerate() {
        for (c, spans) in line.into_iter().enumerate() {
            if let Some(cell) = cell_spans_mut(block, (row + r, column + c)) {
                *cell = spans;
            }
        }
    }
    let text = cell_text(block, (row, column)).unwrap_or_default();
    let end = text.chars().count();
    let at = caret.block;
    *caret = Caret { block: at, text, focus: true, selection: (end, end), place: Some(end), cell: Some((row, column)), span: None, inline: None };
    Some((row + height - 1, column + width - 1))
}

/// Which way a selection reaches from the cell the caret is in, for the Table tab's
/// Select buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableSpan {
    /// The whole table, heading and all.
    Whole,
    /// The caret's row.
    Row,
    /// The caret's column.
    Column,
}

/// The two corners of what a Select button picks, given the table and where the caret is.
pub fn span_of(block: &Block, cell: (usize, usize), what: TableSpan) -> Option<((usize, usize), (usize, usize))> {
    let (rows, columns) = table_size(block)?;
    let (last_row, last_column) = (rows.max(1) - 1, columns.max(1) - 1);
    Some(match what {
        TableSpan::Whole => ((0, 0), (last_row, last_column)),
        TableSpan::Row => ((cell.0, 0), (cell.0, last_column)),
        TableSpan::Column => ((0, cell.1), (last_row, cell.1)),
    })
}

/// The character of `text` a click at `x` lands on, given how the block is drawn. Used so a
/// click puts the caret where the pointer is, the way it does in any editor.
pub fn char_at(
    ui: &Ui,
    text: &str,
    size: f32,
    strong: bool,
    t: &Tokens,
    width: f32,
    offset: egui::Vec2,
    page: Option<notecraft_model::Dir>,
) -> usize {
    let mut job = pagetext::inline_job_with_fonts(ui.ctx(), text, size, strong, t, width.max(1.0), page);
    // The lines of a paragraph that was given a least height (issue #275), so the click is
    // measured against the lines that were drawn.
    pagetext::floor_lines(ui.ctx(), &mut job, crate::bidi::current_floor());
    char_at_laid(ui, job, text, offset)
}

/// [`char_at`] against a job built from the block's spans, so the measurement sees the same
/// formatted words the editor shows — and an inline image as its one object character.
fn char_at_spans(
    ui: &Ui,
    spans: &[Span],
    size: f32,
    strong: bool,
    t: &Tokens,
    width: f32,
    offset: egui::Vec2,
    page: Option<notecraft_model::Dir>,
) -> usize {
    // The tag marker is drawn beside the line, not inside the measured words.
    let spans = preview::tagged(spans).map(|(_, stripped)| stripped).unwrap_or_else(|| spans.to_vec());
    let edit = InlineEdit::from_spans(&spans);
    let text = edit.text().to_owned();
    let colour = if strong { t.strong } else { ui.style().visuals.text_color() };
    let mut job = preview::edit_job(ui, edit.spans(), size, colour, t, page, width.max(1.0));
    pagetext::floor_lines(ui.ctx(), &mut job, crate::bidi::current_floor());
    char_at_laid(ui, job, &text, offset)
}

/// The character of `text` a click at `offset` lands on in `job`'s galley.
fn char_at_laid(ui: &Ui, job: LayoutJob, text: &str, offset: egui::Vec2) -> usize {
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let chars = text.chars().count();
    // Two things have to be undone for a right-to-left line, both measured in
    // `tests/arabic_layout.rs`:
    //
    // 1. egui lays such a row out to the LEFT of the origin, so its x runs from minus the
    //    row width up to zero, while the pointer offset given here starts at zero.
    // 2. The index egui answers with counts glyphs, not characters, and a shaped Arabic
    //    word has more glyphs than characters (a mark above a letter is its own glyph with
    //    no width). Counting only the glyphs that advance gives the character back.
    //
    // What is left is the visual position: in a line that reads right to left, the leftmost
    // character is the last one, so the count is taken from the other end.
    let rtl = galley.rect.max.x <= 0.0 && galley.rect.width() > 0.0;
    let probe = if rtl { egui::vec2(offset.x - galley.rect.width(), offset.y) } else { offset };
    let hit = galley.cursor_from_pos(probe).index.0;
    let visual = galley.rows.iter().flat_map(|r| r.glyphs.iter()).take(hit).filter(|g| g.advance_width > 0.0).count();
    if rtl { chars.saturating_sub(visual) } else { visual.min(chars) }
}

/// Puts `marks` around the selection, or takes them away again when they are already there.
/// Returns the new text and the new selection.
/// Puts the selection inside a directional isolate, so that run reads the way the writer
/// says whatever surrounds it ([UAX #9]: RLI or LRI, then PDI). With nothing selected the
/// pair goes in at the caret and the caret lands between them, so what is typed next is
/// inside it. Asking again for a run that already has one takes it off.
///
/// The characters are invisible and are part of the text, so the run keeps its direction in
/// any other editor too. What NoteCraft cannot do yet is draw a mixed line in the right
/// order; that needs the bidi algorithm (`docs/gaps.md`).
pub fn isolate(text: &str, selection: (usize, usize), dir: notecraft_model::Dir) -> (String, (usize, usize)) {
    const PDI: char = '\u{2069}';
    const RLI: char = '\u{2067}';
    const LRI: char = '\u{2066}';
    let open = if dir.is_rtl() { RLI } else { LRI };
    let chars: Vec<char> = text.chars().collect();
    let (a, b) = (selection.0.min(selection.1).min(chars.len()), selection.0.max(selection.1).min(chars.len()));
    let before: String = chars.get(..a).unwrap_or(&[]).iter().collect();
    let middle: String = chars.get(a..b).unwrap_or(&[]).iter().collect();
    let after: String = chars.get(b..).unwrap_or(&[]).iter().collect();
    // Already isolated, either way round: take it off, so the same button is the way back.
    if middle.starts_with([RLI, LRI]) && middle.ends_with(PDI) && middle.chars().count() >= 2 {
        let inner: String = middle.chars().skip(1).take(middle.chars().count() - 2).collect();
        let len = inner.chars().count();
        return (format!("{before}{inner}{after}"), (a, a + len));
    }
    let len = middle.chars().count();
    (format!("{before}{open}{middle}{PDI}{after}"), (a + 1, a + 1 + len))
}

/// An inline formatting change over visible character offsets. Images occupy one offset.
#[derive(Clone, Debug)]
pub enum InlineFormat {
    Bold,
    Italic,
    Strike,
    Underline,
    Subscript,
    Superscript,
    Code,
    Size(u8),
    Family(String),
    /// Text colour `#rrggbb`, or `None` for Automatic (issue #260).
    Colour(Option<String>),
    /// Highlight `#rrggbb` behind the text, or `None` for No Colour (issue #260).
    Highlight(Option<String>),
    /// Clear Formatting on a selection: every mark, size, font and colour comes off the
    /// selected words, which keep their link (#804).
    Clear,
}

/// Formats text in a visible-character range without splitting atomic images or maths.
/// Returns false when no formattable text was selected or nothing changed.
pub fn format_span_range(spans: &mut Vec<Span>, range: std::ops::Range<usize>, format: InlineFormat) -> bool {
    use notecraft_formats::markdown::Script;
    if range.start >= range.end {
        return false;
    }
    let selected = |span: &Span, start: usize| {
        let len = if span.image.is_some() { 1 } else { span.text.chars().count() };
        // Maths is atomic for marks, but a font size applies to the whole formula (#1070).
        let formattable = span.image.is_none() && !span.text.is_empty() && (!span.math || matches!(format, InlineFormat::Size(_)));
        (start < range.end && start.saturating_add(len) > range.start && formattable, len)
    };
    let active = |span: &Span| match &format {
        InlineFormat::Bold => span.bold,
        InlineFormat::Italic => span.italic,
        InlineFormat::Strike => span.strike,
        InlineFormat::Underline => span.underline,
        InlineFormat::Subscript => span.script == Some(Script::Subscript),
        InlineFormat::Superscript => span.script == Some(Script::Superscript),
        InlineFormat::Code => span.code,
        InlineFormat::Size(size) => span.font_size == Some(*size),
        InlineFormat::Family(family) => span.font_family.as_ref() == Some(family),
        InlineFormat::Colour(colour) => span.colour == *colour,
        InlineFormat::Highlight(colour) => span.highlight == *colour,
        InlineFormat::Clear => Span { text: String::new(), link: None, ..span.clone() } == Span::default(),
    };
    let mut at = 0usize;
    let mut any = false;
    let mut all = true;
    for span in spans.iter() {
        let (hit, len) = selected(span, at);
        if hit {
            any = true;
            all &= active(span);
        }
        at += len;
    }
    if !any
        || (all
            && matches!(
                format,
                InlineFormat::Size(_) | InlineFormat::Family(_) | InlineFormat::Colour(_) | InlineFormat::Highlight(_) | InlineFormat::Clear
            ))
    {
        return false;
    }
    let mut output = Vec::new();
    at = 0;
    for span in std::mem::take(spans) {
        let (hit, len) = selected(&span, at);
        if hit && span.math {
            // Never split a formula: the size goes on the whole span (#1070).
            let mut piece = span;
            if let InlineFormat::Size(size) = &format {
                piece.font_size = Some(*size);
            }
            output.push(piece);
        } else if hit {
            let a = range.start.saturating_sub(at).min(len);
            let b = range.end.saturating_sub(at).min(len);
            let first = span.text.char_indices().nth(a).map_or(span.text.len(), |(i, _)| i);
            let last = span.text.char_indices().nth(b).map_or(span.text.len(), |(i, _)| i);
            for (text, change) in [(&span.text[..first], false), (&span.text[first..last], true), (&span.text[last..], false)] {
                if text.is_empty() {
                    continue;
                }
                let mut piece = Span { text: text.to_owned(), ..span.clone() };
                if change {
                    match &format {
                        InlineFormat::Bold => piece.bold = !all,
                        InlineFormat::Italic => piece.italic = !all,
                        InlineFormat::Strike => piece.strike = !all,
                        InlineFormat::Underline => piece.underline = !all,
                        InlineFormat::Subscript => piece.script = (!all).then_some(Script::Subscript),
                        InlineFormat::Superscript => piece.script = (!all).then_some(Script::Superscript),
                        InlineFormat::Code => piece.code = !all,
                        InlineFormat::Size(size) => piece.font_size = Some(*size),
                        InlineFormat::Family(family) => piece.font_family = Some(family.clone()),
                        InlineFormat::Colour(colour) => piece.colour = colour.clone(),
                        InlineFormat::Highlight(colour) => piece.highlight = colour.clone(),
                        InlineFormat::Clear => piece = Span { text: piece.text, link: piece.link, ..Default::default() },
                    }
                }
                output.push(piece);
            }
        } else {
            output.push(span);
        }
        at += len;
    }
    *spans = output;
    true
}

/// Every character with the style of its span. Maths is refused unless the caller only
/// reads styles: a formula's characters map to its size (#1070), but formatting and
/// painting must never rewrite inside one, so those paths keep refusing it.
fn span_characters(spans: &[Span], include_math: bool) -> Option<Vec<(char, Span)>> {
    let mut result = Vec::new();
    for span in spans {
        if span.image.is_some() || (span.math && !include_math) {
            return None;
        }
        let style = Span { text: String::new(), ..span.clone() };
        result.extend(span.text.chars().map(|character| (character, style.clone())));
    }
    Some(result)
}

fn source_offset(text: &str, offset: usize, marker: char, original: &[(char, Span)], include_math: bool) -> Option<usize> {
    let (probe, _) = insert_at_caret(text, (offset, offset), &marker.to_string());
    let mut characters = span_characters(&parse_inline(&probe), include_math)?;
    let at = characters.iter().position(|(character, _)| *character == marker)?;
    characters.remove(at);
    (characters == original).then_some(at)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum FontValue<T> {
    #[default]
    Unavailable,
    Mixed,
    Value(Option<T>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FontSelection {
    pub family: FontValue<String>,
    pub size: FontValue<u8>,
    /// The text colour and highlight of the words, for Home's palettes (issue #260).
    pub colour: FontValue<String>,
    pub highlight: FontValue<String>,
    /// The marks Home shows as pressed (issue #255).
    pub marks: Marks,
}

/// The marks the words at the caret carry, or every selected character carries, so Home's
/// buttons show whether a click will put a mark on or take it off (issue #255). A selection
/// that is partly bold is not bold, as in Word and OneNote: a click makes all of it bold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub underline: bool,
    pub subscript: bool,
    pub superscript: bool,
}

impl Marks {
    /// The marks of one run of words.
    pub fn of(span: &Span) -> Self {
        use notecraft_formats::markdown::Script;
        Self {
            bold: span.bold,
            italic: span.italic,
            strike: span.strike,
            underline: span.underline,
            subscript: span.script == Some(Script::Subscript),
            superscript: span.script == Some(Script::Superscript),
        }
    }

    /// What both carry.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        Self {
            bold: self.bold && other.bold,
            italic: self.italic && other.italic,
            strike: self.strike && other.strike,
            underline: self.underline && other.underline,
            subscript: self.subscript && other.subscript,
            superscript: self.superscript && other.superscript,
        }
    }
}

impl FontSelection {
    pub fn merge(&mut self, other: Self) {
        fn merge_value<T: PartialEq>(current: &mut FontValue<T>, other: FontValue<T>) {
            match (&*current, &other) {
                (FontValue::Value(a), FontValue::Value(b)) if a == b => {}
                (FontValue::Unavailable, _) | (_, FontValue::Unavailable) => *current = FontValue::Unavailable,
                _ => *current = FontValue::Mixed,
            }
        }
        merge_value(&mut self.family, other.family);
        merge_value(&mut self.size, other.size);
        merge_value(&mut self.colour, other.colour);
        merge_value(&mut self.highlight, other.highlight);
        self.marks = self.marks.and(other.marks);
    }

    pub fn from_spans<'a>(spans: impl IntoIterator<Item = &'a Span>) -> Self {
        let mut result = Self::default();
        let mut marks: Option<Marks> = None;
        for span in spans {
            if span.text.is_empty() || span.image.is_some() {
                continue;
            }
            if span.code {
                return Self::default();
            }
            fn add<T: PartialEq>(current: &mut FontValue<T>, value: Option<T>) {
                match current {
                    FontValue::Unavailable => *current = FontValue::Value(value),
                    FontValue::Value(first) if *first != value => *current = FontValue::Mixed,
                    _ => {}
                }
            }
            if span.math {
                // A formula carries a font size (#1070); its marks and family are not the words'.
                add(&mut result.size, span.font_size);
                continue;
            }
            marks = Some(marks.map_or_else(|| Marks::of(span), |m| m.and(Marks::of(span))));
            add(&mut result.family, span.font_family.clone());
            add(&mut result.size, span.font_size);
            add(&mut result.colour, span.colour.clone());
            add(&mut result.highlight, span.highlight.clone());
        }
        result.marks = marks.unwrap_or_default();
        result
    }
}

/// Finds font attributes at a caret or a safely mapped source selection.
pub fn selection_fonts(text: &str, selection: (usize, usize)) -> Option<FontSelection> {
    if text.contains(INLINE_IMAGE_CHAR) || selection.0.max(selection.1) > text.chars().count() {
        return None;
    }
    let marker = ('\u{e000}'..='\u{f8ff}').find(|c| !text.contains(*c))?;
    // Maths counts here: a cross-block selection passes each block's whole text, and a
    // formula in it must report its size instead of refusing the block (#1070).
    let original = span_characters(&parse_inline(text), true)?;
    let lo = selection.0.min(selection.1);
    let hi = selection.0.max(selection.1);
    let start = source_offset(text, lo, marker, &original, true)?;
    if lo == hi {
        let (probe, _) = insert_at_caret(text, (lo, lo), &marker.to_string());
        let spans = parse_inline(&probe);
        let span = spans.iter().find(|span| span.text.contains(marker))?;
        return Some(FontSelection::from_spans([span]));
    }
    let end = source_offset(text, hi, marker, &original, true)?;
    if start >= end {
        return None;
    }
    let selected: Vec<Span> = original[start..end].iter().map(|(character, span)| Span { text: character.to_string(), ..span.clone() }).collect();
    Some(FontSelection::from_spans(&selected))
}

fn insert_span_marker(spans: &mut [Span], offset: usize, marker: char, after_boundary: bool) -> Option<()> {
    let mut at = 0;
    for span in spans {
        let len = span.text.chars().count();
        if offset < at + len || (offset == at + len && !after_boundary) {
            let byte = span.text.char_indices().nth(offset - at).map_or(span.text.len(), |(byte, _)| byte);
            span.text.insert(byte, marker);
            return Some(());
        }
        at += len;
    }
    None
}

/// The inline formatting the Format Painter picks up (issue #165): of the first selected
/// character, or of the character before the caret (after it at the start of the line).
/// Only the formatting, not the words, link or picture.
pub fn style_at(text: &str, selection: (usize, usize)) -> Option<Span> {
    if text.contains(INLINE_IMAGE_CHAR) || selection.0.max(selection.1) > text.chars().count() {
        return None;
    }
    let marker = ('\u{e000}'..='\u{f8ff}').find(|c| !text.contains(*c))?;
    let original = span_characters(&parse_inline(text), false)?;
    let lo = selection.0.min(selection.1);
    // A caret in the middle of markup (between the stars of `***Big***`) is at no character of
    // its own: the nearest place that is one, after it first, is.
    let len = text.chars().count();
    let at = (0..=len).find_map(|d| {
        [lo.checked_add(d).filter(|p| *p <= len), lo.checked_sub(d)]
            .into_iter()
            .flatten()
            .find_map(|p| source_offset(text, p, marker, &original, false))
    })?;
    let from = if lo == selection.0.max(selection.1) && at > 0 { at - 1 } else { at };
    let (_, span) = original.get(from).or_else(|| original.last())?;
    Some(Span { text: String::new(), link: None, image: None, math: false, ..span.clone() })
}

/// Gives the words in `range` (visible characters) the formatting of `style`: every mark, the
/// script, the size and the font, each set to what `style` has, so what was not on it comes
/// off. Words, links and pictures stay as they are. Returns whether anything changed.
pub fn paint_span_range(spans: &mut Vec<Span>, range: std::ops::Range<usize>, style: &Span) -> bool {
    if range.start >= range.end {
        return false;
    }
    let before = spans.clone();
    let mut output = Vec::new();
    let mut at = 0usize;
    for span in std::mem::take(spans) {
        let len = if span.image.is_some() { 1 } else { span.text.chars().count() };
        let hit = at < range.end && at + len > range.start && span.image.is_none() && !span.math && !span.text.is_empty();
        if hit {
            let a = range.start.saturating_sub(at).min(len);
            let b = range.end.saturating_sub(at).min(len);
            let first = span.text.char_indices().nth(a).map_or(span.text.len(), |(i, _)| i);
            let last = span.text.char_indices().nth(b).map_or(span.text.len(), |(i, _)| i);
            for (text, change) in [(&span.text[..first], false), (&span.text[first..last], true), (&span.text[last..], false)] {
                if text.is_empty() {
                    continue;
                }
                let mut piece = Span { text: text.to_owned(), ..span.clone() };
                if change {
                    piece.bold = style.bold;
                    piece.italic = style.italic;
                    piece.strike = style.strike;
                    piece.underline = style.underline;
                    piece.script = style.script;
                    piece.code = style.code;
                    piece.font_size = style.font_size;
                    piece.font_family = style.font_family.clone();
                    piece.colour = style.colour.clone();
                    piece.highlight = style.highlight.clone();
                }
                output.push(piece);
            }
        } else {
            output.push(span);
        }
        at += len;
    }
    *spans = output;
    *spans != before
}

/// [`paint_span_range`] on a selection of a line's editable text, the way
/// [`format_source_selection`] marks one: `None` when the selection cannot be mapped to the
/// words unambiguously or the words would not survive.
pub fn paint_source_selection(text: &str, selection: (usize, usize), style: &Span) -> Option<(String, (usize, usize))> {
    if text.contains(INLINE_IMAGE_CHAR) || selection.0 == selection.1 || selection.0.max(selection.1) > text.chars().count() {
        return None;
    }
    let marker = ('\u{e000}'..='\u{f8ff}').find(|c| !text.contains(*c))?;
    let mut spans = parse_inline(text);
    let original = span_characters(&spans, false)?;
    let a = source_offset(text, selection.0.min(selection.1), marker, &original, false)?;
    let b = source_offset(text, selection.0.max(selection.1), marker, &original, false)?;
    if a >= b {
        return None;
    }
    if !paint_span_range(&mut spans, a..b, style) {
        return Some((text.to_string(), selection));
    }
    let wanted = span_characters(&spans, false)?;
    // The caret goes after the painted words, wherever the new markup puts them.
    insert_span_marker(&mut spans, b, marker, false)?;
    let marked = spans_to_editor(&spans);
    let end = marked[..marked.find(marker)?].chars().count();
    let result = marked.replace(marker, "");
    if span_characters(&parse_inline(&result), false)? != wanted {
        return None;
    }
    Some((result, (end, end)))
}

/// Formats a source selection only when its endpoints map unambiguously to text and the
/// resulting serialization preserves every character and its formatting.
pub fn format_source_selection(text: &str, selection: (usize, usize), format: InlineFormat) -> Option<(String, (usize, usize))> {
    if text.contains(INLINE_IMAGE_CHAR) || selection.0 == selection.1 || selection.0.max(selection.1) > text.chars().count() {
        return None;
    }
    let marker = ('\u{e000}'..='\u{f8ff}').find(|c| !text.contains(*c))?;
    let mut spans = parse_inline(text);
    let original = span_characters(&spans, false)?;
    let a = source_offset(text, selection.0.min(selection.1), marker, &original, false)?;
    let b = source_offset(text, selection.0.max(selection.1), marker, &original, false)?;
    if a >= b {
        return None;
    }
    if !format_span_range(&mut spans, a..b, format) {
        return Some((text.to_string(), selection));
    }
    let wanted = span_characters(&spans, false)?;
    let end_marker = ('\u{e000}'..='\u{f8ff}').find(|c| *c != marker && !text.contains(*c))?;
    insert_span_marker(&mut spans, b, end_marker, false)?;
    insert_span_marker(&mut spans, a, marker, true)?;
    let serialized = spans_to_editor(&spans);
    let start_byte = serialized.find(marker)?;
    let end_byte = serialized.find(end_marker)?;
    if end_byte < start_byte {
        return None;
    }
    let start = serialized[..start_byte].chars().count();
    let end = serialized[..end_byte].chars().count().saturating_sub(1);
    let result = serialized.replace([marker, end_marker], "");
    if span_characters(&parse_inline(&result), false)? != wanted {
        return None;
    }
    Some((result, if selection.0 <= selection.1 { (start, end) } else { (end, start) }))
}

/// Bold, italic, strikethrough or code on every line of words in `range`, as a toggle: when all of
/// those words already have the mark it comes off, otherwise it goes on all of them. Done on the
/// spans, not on the text, so words that are partly marked already come out right (`a **b** c`
/// becomes `**a b c**`, not `**a **b** c**`). Returns false when the range has no words to mark.
pub fn toggle_mark(blocks: &mut [Block], range: std::ops::Range<usize>, mark: &str) -> bool {
    use notecraft_formats::markdown::Script;
    if !matches!(mark, "bold" | "italic" | "strike" | "underline" | "subscript" | "superscript" | "code") {
        log::warn!("unknown inline mark requested: {mark}");
        return false;
    }
    let flag = |s: &mut Span| -> bool {
        match mark {
            "bold" => s.bold,
            "italic" => s.italic,
            "strike" => s.strike,
            "underline" => s.underline,
            "subscript" => s.script == Some(Script::Subscript),
            "superscript" => s.script == Some(Script::Superscript),
            "code" => s.code,
            _ => false,
        }
    };
    let set = |s: &mut Span, on: bool| match mark {
        "bold" => s.bold = on,
        "italic" => s.italic = on,
        "strike" => s.strike = on,
        "underline" => s.underline = on,
        "subscript" => s.script = on.then_some(Script::Subscript),
        "superscript" => s.script = on.then_some(Script::Superscript),
        "code" => s.code = on,
        _ => {}
    };
    let mut targets: Vec<&mut Vec<Span>> = Vec::new();
    for b in blocks.get_mut(range).unwrap_or_default() {
        if let Block::Heading { spans, .. } | Block::Paragraph(spans, _) | Block::Quote(spans, _) | Block::Item { spans, .. } = b {
            targets.push(spans);
        }
    }
    let mut all = true;
    let mut any = false;
    for spans in targets.iter_mut() {
        for s in spans.iter_mut().filter(|s| s.image.is_none() && !s.math && !s.text.is_empty()) {
            any = true;
            all &= flag(s);
        }
    }
    if !any {
        return false;
    }
    for spans in targets {
        for s in spans.iter_mut().filter(|s| s.image.is_none() && !s.math) {
            set(s, !all);
        }
        // Neighbours that now look alike are one run, or each would be written with its own marks.
        let mut merged: Vec<Span> = Vec::new();
        for s in std::mem::take(spans) {
            match merged.last_mut() {
                Some(last)
                    if last.image.is_none()
                        && s.image.is_none()
                        && !last.math
                        && !s.math
                        && Span { text: String::new(), ..last.clone() } == Span { text: String::new(), ..s.clone() } =>
                {
                    last.text.push_str(&s.text)
                }
                _ => merged.push(s),
            }
        }
        *spans = merged;
    }
    true
}

pub fn wrap_selection(text: &str, selection: (usize, usize), marks: &str) -> (String, (usize, usize)) {
    let chars: Vec<char> = text.chars().collect();
    let (a, b) = (selection.0.min(selection.1).min(chars.len()), selection.0.max(selection.1).min(chars.len()));
    let (before, middle, after): (String, String, String) = (
        chars.get(..a).unwrap_or(&[]).iter().collect(),
        chars.get(a..b).unwrap_or(&[]).iter().collect(),
        chars.get(b..).unwrap_or(&[]).iter().collect(),
    );
    let n = marks.chars().count();
    // Already marked: take the marks off, so the same button is the way back.
    if middle.starts_with(marks) && middle.ends_with(marks) && middle.chars().count() >= n * 2 {
        let inner: String = middle.chars().skip(n).take(middle.chars().count() - 2 * n).collect();
        let len = inner.chars().count();
        return (format!("{before}{inner}{after}"), (a, a + len));
    }
    if before.ends_with(marks) && after.starts_with(marks) {
        let before: String = before.chars().take(before.chars().count() - n).collect();
        let after: String = after.chars().skip(n).collect();
        let len = middle.chars().count();
        let start = a - n;
        return (format!("{before}{middle}{after}"), (start, start + len));
    }
    let len = middle.chars().count();
    (format!("{before}{marks}{middle}{marks}{after}"), (a + n, a + n + len))
}

/// Wraps the selected characters with a pair of different delimiters and keeps them selected.
pub fn wrap_selection_with(text: &str, selection: (usize, usize), open: &str, close: &str) -> (String, (usize, usize)) {
    let chars: Vec<char> = text.chars().collect();
    let (a, b) = (selection.0.min(selection.1).min(chars.len()), selection.0.max(selection.1).min(chars.len()));
    let (before, middle, after): (String, String, String) = (
        chars.get(..a).unwrap_or(&[]).iter().collect(),
        chars.get(a..b).unwrap_or(&[]).iter().collect(),
        chars.get(b..).unwrap_or(&[]).iter().collect(),
    );
    let start = a + open.chars().count();
    let end = start + middle.chars().count();
    (format!("{before}{open}{middle}{close}{after}"), (start, end))
}

/// A web address typed just before the caret, as the next space or line ends it (issue #540): the
/// characters it covers and where it leads. Only `http://`, `https://` and `www.` addresses, in
/// the words of a paragraph, heading, list item or quote; not in a code block, a table cell, a
/// piece of code or words already a link. Punctuation that ends a sentence after it is not
/// part of it, nor a closing bracket it did not open.
pub fn url_before_caret(blocks: &[Block], caret: &Caret) -> Option<(usize, usize, String)> {
    let block = blocks.get(caret.block)?;
    if caret.cell.is_some() || !matches!(block, Block::Paragraph(..) | Block::Heading { .. } | Block::Item { .. } | Block::Quote(..)) {
        return None;
    }
    if caret.selection.0 != caret.selection.1 {
        return None;
    }
    let chars: Vec<char> = caret.text.chars().collect();
    let at = caret.selection.0.min(chars.len());
    let mut start = chars[..at].iter().rposition(|c| c.is_whitespace()).map_or(0, |i| i + 1);
    // An address in brackets or quotes: what opens round it stays outside the link.
    while start < at && matches!(chars[start], '(' | '"' | '\'' | '[' | '<' | '{' | '\u{201c}' | '\u{2018}') {
        start += 1;
    }
    let mut end = at;
    loop {
        let &last = chars[start..end].last()?;
        let opened = chars[start..end].iter().filter(|c| **c == '(').count();
        let closed = chars[start..end].iter().filter(|c| **c == ')').count();
        if matches!(last, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' | '\u{201d}' | '\u{2019}' | ']' | '>' | '}')
            || (last == ')' && closed > opened)
        {
            end -= 1;
        } else {
            break;
        }
    }
    let token: String = chars[start..end].iter().collect();
    let lower = token.to_ascii_lowercase();
    let rest = ["https://", "http://", "www."].iter().find_map(|p| lower.strip_prefix(p))?;
    // Something after the scheme, with a dot in a www. address, and nothing that is markup.
    if rest.is_empty()
        || (lower.starts_with("www.") && !rest.contains('.'))
        || token.chars().any(|c| matches!(c, '[' | ']' | '<' | '>' | '`') || c.is_control())
    {
        return None;
    }
    let href = if lower.starts_with("www.") { format!("https://{token}") } else { token.clone() };
    if !linkable_address(&href) {
        return None;
    }
    // Not words that are already a link, or code.
    let inline = caret.inline.clone().unwrap_or_else(|| InlineEdit::new(block, true));
    let mut from = 0;
    for span in inline.spans() {
        // A picture is one character of the line, whatever its words for a screen reader.
        let to = from + if span.image.is_some() { 1 } else { span.text.chars().count() };
        if to > start && from < end && (span.link.is_some() || span.code) {
            return None;
        }
        from = to;
    }
    Some((start, end, href))
}

/// Makes the characters `start..end` of the caret's line a link to `href`, the words as they
/// are (issue #540). The caret stays where it was.
pub fn link_caret_range(blocks: &mut [Block], caret: &mut Caret, (start, end, href): (usize, usize, String)) {
    let Some(block) = blocks.get_mut(caret.block) else { return };
    let source = caret.ensure_inline(block).clone();
    let len = source.text().chars().count();
    let (start, end) = (start.min(len), end.min(len));
    let mut head = source.slice(0..start);
    let middle: Vec<Span> = source.slice(start..end).spans().iter().cloned().map(|s| Span { link: Some(href.clone()), ..s }).collect();
    head.join(InlineEdit::from_spans(&middle));
    head.join(source.slice(end..len));
    let text = head.text().to_owned();
    head.write(block, &text);
    caret.text = head.text().to_owned();
    caret.inline = Some(head);
}

/// Puts plain text in at the caret exactly as written: no Markdown is read in it, so stars,
/// brackets and backticks stay words (Ctrl+Shift+V, issue #535). The words on both sides of
/// the caret keep their own formatting. The first line replaces the selection; with more than
/// one line, each further line is a new paragraph after the caret's block and the last one
/// takes the words that followed the caret, where the caret is left. In a table's cell the
/// lines stay lines of that cell. Returns how many blocks went in after the caret's block.
pub fn insert_plain_lines(blocks: &mut Vec<Block>, caret: &mut Caret, lines: &[&str]) -> usize {
    let at = caret.block;
    let Some(block) = blocks.get_mut(at) else { return 0 };
    // Bring the spans up to date with what has been typed, so the halves are the caret's own.
    caret.write(block);
    let source = caret.ensure_inline(block).clone();
    let len = source.text().chars().count();
    let (lo, hi) = (caret.selection.0.min(caret.selection.1).min(len), caret.selection.0.max(caret.selection.1).min(len));
    let literal = |line: &str| {
        let span = Span { text: line.to_owned(), ..Default::default() };
        InlineEdit::from_spans(if line.is_empty() { &[][..] } else { std::slice::from_ref(&span) })
    };
    let joined;
    let lines = if caret.cell.is_some() && lines.len() > 1 {
        joined = lines.join("\n");
        vec![joined.as_str()]
    } else {
        lines.to_vec()
    };
    let Some((first, rest)) = lines.split_first() else { return 0 };
    let mut head = source.slice(0..lo);
    head.join(literal(first));
    let tail = source.slice(hi..len);
    if rest.is_empty() {
        let place = head.text().chars().count();
        head.join(tail);
        if let Some(cell) = caret.cell {
            if let Some(value) = cell_spans_mut(block, cell) {
                *value = head.spans().to_vec();
            }
        } else {
            let text = head.text().to_owned();
            head.write(block, &text);
        }
        caret.text = head.text().to_owned();
        caret.inline = Some(head);
        caret.selection = (place, place);
        caret.place = Some(place);
        caret.focus = true;
        return 0;
    }
    let text = head.text().to_owned();
    head.write(block, &text);
    let (last, middle) = rest.split_last().unwrap_or((&"", &[]));
    let mut new: Vec<Block> = middle.iter().map(|line| Block::Paragraph(literal(line).spans().to_vec(), Vec::new())).collect();
    let mut end = literal(last);
    let place = end.text().chars().count();
    end.join(tail);
    let mut end_block = Block::Paragraph(Vec::new(), Vec::new());
    let text = end.text().to_owned();
    end.write(&mut end_block, &text);
    new.push(end_block);
    let count = new.len();
    for (offset, block) in new.into_iter().enumerate() {
        blocks.insert(at + 1 + offset, block);
    }
    renumber(blocks);
    let end_text = blocks.get(at + count).map(caret_text).unwrap_or_default();
    *caret =
        Caret { block: at + count, text: end_text, focus: true, selection: (place, place), place: Some(place), cell: None, span: None, inline: None };
    count
}

/// Puts `insert` where the caret is, replacing whatever is selected. Returns the new text
/// and where the caret ends up.
pub fn insert_at_caret(text: &str, selection: (usize, usize), insert: &str) -> (String, usize) {
    let chars: Vec<char> = text.chars().collect();
    let (a, b) = (selection.0.min(selection.1).min(chars.len()), selection.0.max(selection.1).min(chars.len()));
    let before: String = chars.get(..a).unwrap_or(&[]).iter().collect();
    let after: String = chars.get(b..).unwrap_or(&[]).iter().collect();
    (format!("{before}{insert}{after}"), a + insert.chars().count())
}

/// Makes the block at `at` a heading, a list item, a quote or ordinary text, keeping its
/// words. Returns false when there is nothing to change.
/// Applies `kind` to one line of a code block: the lines before and after stay code.
pub fn split_code_line(blocks: &mut Vec<Block>, at: usize, line: usize, kind: &str) -> bool {
    let Some(Block::Code { lang, text, emoji }) = blocks.get(at).cloned() else { return false };
    let lines: Vec<&str> = text.split('\n').collect();
    if line >= lines.len() {
        return false;
    }
    // The caret's line becomes the new kind; the lines around it stay code with the same language.
    let mut current = vec![Block::Paragraph(parse_inline(lines[line]), Vec::new())];
    if !set_kind(&mut current, 0, kind) {
        return false;
    }
    let mut out = Vec::new();
    if line > 0 {
        out.push(Block::Code { lang: lang.clone(), text: lines[..line].join("\n"), emoji: Vec::new() });
    }
    out.extend(current);
    if line + 1 < lines.len() {
        out.push(Block::Code { lang, text: lines[line + 1..].join("\n"), emoji: Vec::new() });
    }
    // The badge belongs to the original block. Keep it once, at its original top.
    if let Some(first) = out.first_mut() {
        first.set_emoji(emoji);
    }
    blocks.splice(at..at + 1, out);
    true
}

/// Applies a block kind to each code line touched by a character selection.
/// A collapsed selection targets the caret line; a non-empty selection includes
/// the line containing its first and last selected characters.
/// The caret's selection in `block` counted in the block's own text. The caret's view leaves
/// off the front of the line a tag marker it draws as a mark (with any direction mark), so
/// its offsets are shorter by that head; code split by line needs them in the code's text
/// (review of #1068). When the view is not the end of the line's text, they are left as
/// they are.
pub fn caret_selection_in_source(block: &Block, caret: &Caret) -> (usize, usize) {
    let source = block_text(block);
    let head = if source.ends_with(caret.text.as_str()) { source.chars().count() - caret.text.chars().count() } else { 0 };
    (caret.selection.0 + head, caret.selection.1 + head)
}

pub fn split_code_selection(blocks: &mut Vec<Block>, at: usize, selection: (usize, usize), kind: &str) -> bool {
    let Some(Block::Code { lang, text, emoji }) = blocks.get(at).cloned() else { return false };
    // Keep trailing empty lines. In the live editor, every trailing newline can
    // represent a blank line the user just created, and the caret can sit there.
    let lines: Vec<&str> = text.split('\n').collect();
    if lines.is_empty() {
        return false;
    }
    let (low, high) = (selection.0.min(selection.1), selection.0.max(selection.1));
    let line_at = |offset: usize| text.chars().take(offset).filter(|ch| *ch == '\n').count().min(lines.len() - 1);
    let first = line_at(low);
    let last = if low == high {
        first
    } else if high >= text.chars().count() && text.ends_with('\n') {
        // A selection reaching the end of a newly extended code block includes
        // the blank line after its final newline.
        line_at(high)
    } else {
        line_at(high.saturating_sub(1))
    };

    let mut out = Vec::new();
    if first > 0 {
        out.push(Block::Code { lang: lang.clone(), text: lines[..first].join("\n"), emoji: Vec::new() });
    }
    for line in &lines[first..=last] {
        let mut converted = vec![Block::Paragraph(parse_inline(line), Vec::new())];
        if !set_kind(&mut converted, 0, kind) {
            return false;
        }
        out.extend(converted);
    }
    if last + 1 < lines.len() {
        out.push(Block::Code { lang, text: lines[last + 1..].join("\n"), emoji: Vec::new() });
    }
    // The badge belongs to the original block. Keep it once, at its original top.
    if let Some(first) = out.first_mut() {
        first.set_emoji(emoji);
    }
    blocks.splice(at..at + 1, out);
    true
}

/// Whether the caret, at character `at` of a code block's `text`, is on its first line.
pub(crate) fn caret_on_first_line(text: &str, at: usize) -> bool {
    !text.chars().take(at).any(|c| c == '\n')
}

/// Whether the caret, at character `at` of a code block's `text`, is on its last line.
pub(crate) fn caret_on_last_line(text: &str, at: usize) -> bool {
    !text.chars().skip(at).any(|c| c == '\n')
}

/// Whether the caret at char `at` is on the last row of `text` (`last`) or its first, as `drawn`
/// laid it out when the field drew it: a long line that wraps has rows of its own, and Up or Down
/// moves between them before it leaves the block (CodeRabbit on #926). Without a layout, by
/// the lines.
fn caret_on_edge_row(text: &str, caret: egui::text::CCursor, drawn: Option<&(std::sync::Arc<egui::Galley>, egui::Pos2)>, last: bool) -> bool {
    match drawn {
        // The whole caret, with the side of a soft wrap it is on (CodeRabbit on #926).
        Some((galley, _)) if !galley.rows.is_empty() => {
            let row = galley.layout_from_cursor(caret).row;
            if last { row + 1 >= galley.rows.len() } else { row == 0 }
        }
        _ if last => caret_on_last_line(text, caret.index.0),
        _ => caret_on_first_line(text, caret.index.0),
    }
}

/// The arrow key pressed on its own this frame. With Shift it picks words, and with the others it
/// is another command.
fn plain_arrow(input: &egui::InputState) -> Option<Key> {
    input.events.iter().find_map(|event| match event {
        egui::Event::Key { key: key @ (Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight), pressed: true, modifiers, .. }
            if modifiers.is_none() =>
        {
            Some(*key)
        }
        _ => None,
    })
}

/// Takes the arrow keys out of this frame once one has moved the caret to another block. The block it
/// went to may be drawn later in the same frame, in the next note container, and would answer the
/// same press and pass the caret on (issue #1337).
fn spend_arrow(ui: &Ui, action: &Action) {
    if matches!(action, Action::Move(_) | Action::MoveStart(_) | Action::ArriveInCell(..) | Action::LineAfter(_)) {
        take_arrows(ui);
    }
}

/// Leaves no arrow key pressed for whatever is drawn or asked after this in the frame.
pub(crate) fn take_arrows(ui: &Ui) {
    ui.input_mut(|input| {
        input.events.retain(|event| {
            !matches!(event, egui::Event::Key { key: Key::ArrowUp | Key::ArrowDown | Key::ArrowLeft | Key::ArrowRight, pressed: true, .. })
        });
    });
}

/// The caret in block `to`, reached with an arrow key from a picture above it (`down`) or below it.
pub(crate) fn caret_from_picture(blocks: &mut Vec<Block>, to: usize, down: bool, cols: &notecraft_model::tablecols::Widths) -> Option<Caret> {
    let mut caret = None;
    apply(go_into(blocks, to, down, cols), blocks, &mut caret, &mut Changed::default());
    caret
}

/// Whether `arrow` goes out of a cell drawn as `galley`, from where its caret was `before` the key
/// (issue #1337). Left and Right first let go of the words picked, as they do in any text.
fn arrow_leaves(arrow: Key, galley: &egui::Galley, before: egui::text::CCursorRange) -> bool {
    let row = galley.layout_from_cursor(before.primary).row;
    match arrow {
        Key::ArrowUp => row == 0,
        Key::ArrowDown => row + 1 >= galley.rows.len(),
        Key::ArrowLeft => before.is_empty() && before.primary.index.0 == 0,
        Key::ArrowRight => before.is_empty() && before.primary.index.0 >= galley.end().index.0,
        _ => false,
    }
}

/// The cell an arrow key goes to from `cell`: above or below in the same column, or for Right and
/// Left the next or the previous one in reading order, as Tab goes. The caret goes through a cell's
/// words in that order too, so one key held down goes through every cell, whichever way each of them
/// reads. A merged cell is one cell (issue #298). None at the table's edge.
fn cell_beside(block: &Block, i: usize, cell: (usize, usize), arrow: Key, cols: &notecraft_model::tablecols::Widths) -> Option<(usize, usize)> {
    let (rows, _) = table_size(block)?;
    let ((top, column), (tall, _)) = cols.span(i, cell).unwrap_or((cell, (1, 1)));
    match arrow {
        Key::ArrowUp => Some(cols.owner(i, (top.checked_sub(1)?, column))),
        Key::ArrowDown => Some(top + tall.max(1)).filter(|row| *row < rows).map(|row| cols.owner(i, (row, column))),
        _ => {
            let back = arrow == Key::ArrowLeft;
            let mut to = next_cell(block, cell, back)?;
            while cols.covered(i, to) {
                to = next_cell(block, to, back)?;
            }
            Some(to)
        }
    }
}

/// Puts the caret in block `to`, which it reaches going `down` the page or up it. A table has no
/// line of its own: the caret goes in the first cell of its first row, or of its last (issue #1337).
fn go_into(blocks: &[Block], to: usize, down: bool, cols: &notecraft_model::tablecols::Widths) -> Action {
    match blocks.get(to).and_then(table_size) {
        Some((rows, columns)) if rows > 0 && columns > 0 => {
            let row = if down { 0 } else { rows - 1 };
            Action::ArriveInCell(to, cols.owner(to, (row, 0)), !down)
        }
        _ if down => Action::MoveStart(to),
        _ => Action::Move(to),
    }
}

/// Where Up or Down goes from the edge of the table at `i` (issue #1337): to the picture or the line
/// beside it, or to a new line under a table that ends the page. Left and Right stay in the table.
fn leave_table(
    blocks: &[Block],
    i: usize,
    arrow: Key,
    shown_title: &str,
    cols: &notecraft_model::tablecols::Widths,
    changed: &mut Changed,
) -> Option<Action> {
    let down = match arrow {
        Key::ArrowDown => true,
        Key::ArrowUp => false,
        _ => return None,
    };
    let image = if down { next_whole_block_image(blocks, i, shown_title) } else { previous_whole_block_image(blocks, i, shown_title) };
    if let Some(image) = image {
        changed.select_object = Some((image, "image".to_string()));
        return None;
    }
    let beside = adjacent_writable(blocks, i, down, shown_title).map(|to| go_into(blocks, to, down, cols));
    beside.or_else(|| down.then_some(Action::LineAfter(i)))
}

/// The caret in the text box `id` before this frame's key presses, with the side of a soft
/// wrap it was on; at the start when it has none.
fn caret_cursor(ctx: &egui::Context, id: egui::Id) -> egui::text::CCursor {
    ctx.data(|d| d.get_temp::<(egui::Id, egui::text::CCursor)>(pre_key_cursor_id()))
        .and_then(|(field, at)| (field == id).then_some(at))
        .unwrap_or_else(|| egui::text::CCursor::new(caret_char(ctx, id)))
}

fn pre_key_cursor_id() -> egui::Id {
    egui::Id::new("pre-key-cursor")
}

/// The character the caret is at in the text box `id`, or 0 when it has no caret yet.
fn caret_char(ctx: &egui::Context, id: egui::Id) -> usize {
    ctx.data(|d| d.get_temp::<(egui::Id, usize)>(pre_key_caret_id())).and_then(|(field, at)| (field == id).then_some(at)).unwrap_or(0)
}

/// Where the caret was before this frame's key presses: the text field applies the keys, so the
/// key handling must read the position it had before that.
fn pre_key_caret_id() -> egui::Id {
    egui::Id::new("pageedit-pre-key-caret")
}

pub fn set_kind(blocks: &mut [Block], at: usize, kind: &str) -> bool {
    let Some(block) = blocks.get(at) else { return false };
    if !is_one_line_of_words(block) {
        return false;
    }
    // Code stays code with its words as they are; only whether its lines are numbered changes.
    if let (Block::Code { lang, text, emoji }, "codeblock" | "codenumbers") = (block, kind)
        && block_kind(block) != kind
    {
        let language = notecraft_formats::markdown::code_lang(lang).1.to_string();
        let lang = if kind == "codenumbers" { format!("{}{language}", notecraft_formats::markdown::NUMBERED) } else { language };
        let text = text.clone();
        let emoji = emoji.clone();
        if let Some(b) = blocks.get_mut(at) {
            *b = Block::Code { lang, text, emoji };
        }
        return true;
    }
    let spans = match block {
        Block::Heading { spans, .. } | Block::Paragraph(spans, _) | Block::Quote(spans, _) | Block::Item { spans, .. } => spans.clone(),
        _ => vec![Span { text: block_text(block), ..Default::default() }],
    };
    let new = match kind {
        "h1" => Block::Heading { level: 1, spans, emoji: Vec::new() },
        "h2" => Block::Heading { level: 2, spans, emoji: Vec::new() },
        "h3" => Block::Heading { level: 3, spans, emoji: Vec::new() },
        "h4" => Block::Heading { level: 4, spans, emoji: Vec::new() },
        "h5" => Block::Heading { level: 5, spans, emoji: Vec::new() },
        "h6" => Block::Heading { level: 6, spans, emoji: Vec::new() },
        "quote" => Block::Quote(spans, Vec::new()),
        // Code blocks number their lines by default (owner, 2026-11-11).
        "codeblock" => Block::Code {
            lang: notecraft_formats::markdown::NUMBERED.to_string(),
            text: spans.iter().map(|s| s.text.as_str()).collect(),
            emoji: Vec::new(),
        },
        "codenumbers" => Block::Code {
            lang: notecraft_formats::markdown::NUMBERED.to_string(),
            text: spans.iter().map(|s| s.text.as_str()).collect(),
            emoji: Vec::new(),
        },
        "bullet" => Block::Item { ordered: false, number: 0, task: None, depth: 0, spans, emoji: Vec::new(), style: None },
        "number" => Block::Item { ordered: true, number: 1, task: None, depth: 0, spans, emoji: Vec::new(), style: None },
        "todo" => Block::Item { ordered: false, number: 0, task: Some(false), depth: 0, spans, emoji: Vec::new(), style: None },
        _ => Block::Paragraph(spans, Vec::new()),
    };
    // Asking for what it already is turns it back into ordinary text, like a toggle.
    let same = std::mem::discriminant(&new) == std::mem::discriminant(block) && block_kind(block) == kind;
    let emoji = block.emoji().to_vec();
    if let Some(b) = blocks.get_mut(at) {
        *b = if same {
            Block::Paragraph(
                spans_of(&new).map(<[Span]>::to_vec).unwrap_or_else(|| vec![Span { text: block_text(&new), ..Default::default() }]),
                Vec::new(),
            )
        } else {
            new
        };
        b.set_emoji(emoji);
    }
    renumber(blocks);
    true
}

/// Gives every line of words in `lines` the style `kind`, for a selection across lines (issue
/// #1305). When every one of them has it already, the same style turns them all back into
/// ordinary text, as it does for one line; otherwise only the lines without it change, so a
/// mixed selection ends up all one style. Code and equations are left as they are. False when
/// no line changed.
/// Code picked for several lines makes them one code block, a line of code for each, not a
/// block for each line (owner, 2026-12-31). Lines of words, empty lines and code already there
/// are taken in; with anything else among them (a table, a picture, a diagram), or when they
/// are all code already, nothing is done here and `None` comes back. Otherwise the block they
/// became is at the first line's place, and the count of blocks taken out after it comes back.
pub fn merge_lines_into_code(blocks: &mut Vec<Block>, lines: std::ops::RangeInclusive<usize>, kind: &str) -> Option<(usize, usize)> {
    if !matches!(kind, "codeblock" | "codenumbers") {
        return None;
    }
    let (first, last) = (*lines.start(), (*lines.end()).min(blocks.len().checked_sub(1)?));
    if last <= first {
        return None;
    }
    let taken = &blocks[first..=last];
    let code = |b: &Block| matches!(b, Block::Code { lang, .. } if !crate::preview::is_diagram(lang));
    let words = |b: &Block| matches!(b, Block::Heading { .. } | Block::Paragraph(_, _) | Block::Quote(_, _) | Block::Item { .. });
    if !taken.iter().all(|b| code(b) || words(b)) || taken.iter().all(code) {
        return None;
    }
    let mut rows: Vec<String> = taken
        .iter()
        .map(|b| match b {
            Block::Code { text, .. } => text.trim_end_matches('\n').to_string(),
            other => block_text(other),
        })
        .collect();
    // Empty lines at either end are not part of the code.
    while rows.first().is_some_and(|r| r.trim().is_empty()) {
        rows.remove(0);
    }
    while rows.last().is_some_and(|r| r.trim().is_empty()) {
        rows.pop();
    }
    let merged = Block::Code { lang: notecraft_formats::markdown::NUMBERED.to_string(), text: rows.join("\n"), emoji: Vec::new() };
    blocks.splice(first..=last, [merged]);
    renumber(blocks);
    Some((first, last - first))
}

pub fn set_kind_lines(blocks: &mut [Block], lines: std::ops::RangeInclusive<usize>, kind: &str) -> bool {
    let words = |b: &Block| matches!(b, Block::Heading { .. } | Block::Paragraph(_, _) | Block::Quote(_, _) | Block::Item { .. });
    let targets: Vec<usize> = lines.filter(|i| blocks.get(*i).is_some_and(words)).collect();
    let all = targets.iter().all(|i| blocks.get(*i).is_some_and(|b| block_kind(b) == kind));
    let mut changed = false;
    for i in targets {
        if (all || blocks.get(i).is_some_and(|b| block_kind(b) != kind)) && set_kind(blocks, i, kind) {
            changed = true;
        }
    }
    changed
}

/// Puts a tag on the line the caret is in, or takes it off. To Do is a task list item;
/// every other tag is a marker word at the start of the line ([`notecraft_model::Tag`]).
/// Asking for the tag that is already there removes it, the way OneNote toggles a tag.
pub fn set_tag(blocks: &mut [Block], at: usize, tag: Tag) -> bool {
    let Some(block) = blocks.get(at) else { return false };
    if !is_writable(block) {
        return false;
    }
    if tag == Tag::ToDo {
        let already = matches!(block, Block::Item { task: Some(_), .. });
        let emoji = block.emoji().to_vec();
        let mut inline = InlineEdit::new(block, true);
        let text = inline.text().to_owned();
        let spans = inline.parse(&text);
        if let Some(b) = blocks.get_mut(at) {
            *b = if already {
                Block::Paragraph(spans, emoji)
            } else {
                Block::Item { ordered: false, number: 0, task: Some(false), depth: 0, spans, emoji, style: None }
            };
        }
        renumber(blocks);
        return true;
    }
    let text = block_text(block);
    let (current, _) = Tag::split(&text);
    let next = if current == Some(tag) { None } else { Some(tag) };
    let text = Tag::set(&text, next);
    if let Some(b) = blocks.get_mut(at) {
        set_block_text(b, &text);
    }
    true
}

/// Puts a tag on every line of words in `lines`, or takes it off, for a selection across lines
/// or a box (issue #1308): when every line that can take the tag has it already, the tag comes
/// off them all, as it does for one line; otherwise only the lines without it get it, so a mixed
/// selection ends up all tagged. A to-do line carries no other tag, so it is left out of every tag
/// but its own; code and equations are left out of all of them. False when no line changed.
pub fn set_tag_lines(blocks: &mut [Block], lines: std::ops::RangeInclusive<usize>, tag: Tag) -> bool {
    let words = |b: &Block| !matches!(b, Block::Code { .. } | Block::MathBlock(_, _)) && is_one_line_of_words(b);
    let can = |b: &Block| words(b) && (tag == Tag::ToDo || !matches!(b, Block::Item { task: Some(_), .. }));
    let has = |b: &Block| tag_of(b).0 == Some(tag);
    let targets: Vec<usize> = lines.filter(|i| blocks.get(*i).is_some_and(can)).collect();
    let all = targets.iter().all(|i| blocks.get(*i).is_some_and(has));
    let mut changed = false;
    for i in targets {
        if (all || blocks.get(i).is_some_and(|b| !has(b))) && set_tag(blocks, i, tag) {
            changed = true;
        }
    }
    changed
}

/// Which way the paragraph in block `at` reads: a mark at its start, or `None` to let the
/// words decide again. False if there is no such block or it holds no words.
pub fn set_direction(blocks: &mut [Block], at: usize, dir: Option<notecraft_model::Dir>) -> bool {
    set_direction_over(blocks, at..=at, dir)
}

/// The same over a run of blocks, which is what selecting several paragraphs and asking for
/// a direction means: there is no direction of its own on a block or an outline, it simply
/// goes on every paragraph inside the selection. One place to store it, one rule to read it.
pub fn set_direction_over(blocks: &mut [Block], range: std::ops::RangeInclusive<usize>, dir: Option<notecraft_model::Dir>) -> bool {
    let mut done = false;
    for at in range {
        let Some(block) = blocks.get(at) else { continue };
        if !is_writable(block) {
            continue;
        }
        let text = notecraft_model::text::set_direction(&block_text(block), dir);
        if let Some(b) = blocks.get_mut(at) {
            set_block_text(b, &text);
            done = true;
        }
    }
    done
}

/// The tag on a block, if it has one, and the words without its marker.
pub fn tag_of(block: &Block) -> (Option<Tag>, String) {
    if matches!(block, Block::Item { task: Some(_), .. }) {
        return (Some(Tag::ToDo), block_text(block));
    }
    let text = block_text(block);
    let (tag, rest) = Tag::split(&text);
    (tag, rest.to_string())
}

/// Ticks or clears the to-do box on a line. Returns false when the line has no box.
pub fn set_task(blocks: &mut [Block], at: usize, done: bool) -> bool {
    match blocks.get_mut(at) {
        Some(Block::Item { task: Some(state), .. }) => {
            *state = done;
            true
        }
        _ => false,
    }
}

/// More or less indent on a list item. Returns false when the block is not one.
pub fn indent(blocks: &mut [Block], at: usize, deeper: bool) -> bool {
    let Some(Block::Item { depth, .. }) = blocks.get_mut(at) else { return false };
    *depth = if deeper { (*depth + 1).min(8) } else { depth.saturating_sub(1) };
    renumber(blocks);
    true
}

/// Removes inline formatting without interpreting literal text as Markdown source.
pub fn clear_marks(block: &mut Block) {
    let spans = match block {
        Block::Heading { spans, .. } | Block::Paragraph(spans, _) | Block::Quote(spans, _) | Block::Item { spans, .. } => spans,
        _ => return,
    };
    clear_span_marks(spans);
}

fn clear_span_marks(spans: &mut Vec<Span>) {
    let mut cleared: Vec<Span> = Vec::new();
    for span in std::mem::take(spans) {
        if span.image.is_some() || span.math {
            cleared.push(span);
        } else if let Some(last) = cleared.last_mut().filter(|last| last.image.is_none() && !last.math && last.link == span.link) {
            last.text.push_str(&span.text);
        } else {
            cleared.push(Span { text: span.text, link: span.link, ..Default::default() });
        }
    }
    *spans = cleared;
}

/// The same words without their marks: no bold, italic, strikethrough or code.
pub fn without_marks(text: &str) -> String {
    let spans = parse_inline(text);
    spans
        .iter()
        .map(|s| match &s.image {
            Some(src) => notecraft_formats::render::markdown_image(&s.text, src),
            None if s.math => format!("${}$", s.text),
            None => s.text.clone(),
        })
        .collect()
}

/// Puts a new block of its own kind at `at`: a table or a diagram, for now.
pub fn insert_block(blocks: &mut Vec<Block>, at: usize, what: &str) -> bool {
    let cell = |text: &str| parse_inline(text);
    let block = match what {
        "table" => Block::Table {
            head: vec![cell("A"), cell("B"), cell("C")],
            rows: vec![vec![cell("1"), cell("2"), cell("3")], vec![cell(""), cell(""), cell("")]],
            emoji: Vec::new(),
        },
        "diagram" => Block::Code { lang: "mermaid".into(), text: "graph TD;\n  A-->B;".into(), emoji: Vec::new() },
        "rule" => Block::Rule(Vec::new()),
        _ => return false,
    };
    let at = at.min(blocks.len());
    blocks.insert(at, block);
    true
}

/// Every file in the page's own folder that the page names: a picture, an attachment, a
/// drawing. Used to tell a file in use from an orphan.
///
/// Only names that stay inside the folder count. A web address, or a path that climbs out
/// with `..`, is not one of the page's files.
pub fn links_in(blocks: &[Block]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut keep = |target: &str| {
        let target = target.trim();
        let ours = !target.is_empty() && !target.contains("://") && !target.starts_with('/') && !target.split(['/', '\\']).any(|p| p == "..");
        if ours && !found.iter().any(|f| f == target) {
            found.push(target.to_string());
        }
    };
    for block in blocks {
        match block {
            Block::Image { src, .. } => keep(src),
            Block::Heading { spans, .. } | Block::Paragraph(spans, _) | Block::Quote(spans, _) | Block::Item { spans, .. } => {
                for span in spans {
                    if let Some(link) = &span.link {
                        keep(link);
                    }
                    if let Some(src) = &span.image {
                        keep(src);
                    }
                }
            }
            Block::Table { head, rows, .. } => {
                for cell in head.iter().chain(rows.iter().flatten()) {
                    for span in cell {
                        if let Some(link) = &span.link {
                            keep(link);
                        }
                        if let Some(src) = &span.image {
                            keep(src);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    found
}

/// Whether a block is a heading that only repeats the page's own title.
///
/// A page carries its title in its head and the window draws it above the words. An older
/// page, or one written by hand, may also open with that title as a heading; drawing both
/// shows the page its own name twice. The file is left exactly as it is - the code view
/// shows it - and the live view draws the heading only when there is no title area to
/// carry it.
pub fn is_title_echo(blocks: &[Block], i: usize, title: &str) -> bool {
    if i != 0 || title.trim().is_empty() {
        return false;
    }
    match blocks.first() {
        Some(Block::Heading { level: 1, spans, .. }) => {
            let words: String = spans.iter().map(|s| s.text.as_str()).collect();
            words.trim() == title.trim()
        }
        _ => false,
    }
}

/// The page's date stamp: the line under the title that says when the page was started.
///
/// It is drawn as a stamp, quiet and grey, the way OneNote draws the date under a page
/// title, rather than as an ordinary paragraph. It is still a paragraph in the file, so
/// anything can read it; this only says which one it is.
/// Where the page's stamp, the date and time below its title, was drawn: its block and its
/// rectangle, with the pass it was drawn in, so the page's menu can offer to change it when it
/// is opened over it (issue #541).
/// Takes egui's context lock, so call it before `ctx.data`, never inside it (see `block_emoji::open_id`).
fn stamp_place_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("page-stamp-place", ctx.viewport_id()))
}

/// Notes where the block just drawn is, when it is the page's stamp and reads as a date and time
/// the dialog can show: a first line such as "Thursday, planning notes" is not offered (it
/// would be taken off the page, read as neither).
fn note_stamp(ui: &mut Ui, blocks: &[Block], i: usize, top: f32) {
    let readable = || match blocks.get(i) {
        Some(Block::Paragraph(spans, _)) => notecraft_model::time::parse_stamp(&spans.iter().map(|s| s.text.as_str()).collect::<String>()).is_some(),
        _ => false,
    };
    if is_page_stamp(blocks, i) && readable() {
        let rect = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=ui.cursor().min.y.max(top + 1.0));
        let pass = ui.ctx().cumulative_pass_nr();
        let id = stamp_place_id(ui.ctx());
        ui.data_mut(|d| d.insert_temp(id, (i, rect, pass)));
    }
}

/// The page's stamp block and where it was drawn, if it was drawn this pass or the one before.
pub fn stamp_place(ctx: &egui::Context) -> Option<(usize, egui::Rect)> {
    let pass = ctx.cumulative_pass_nr();
    let id = stamp_place_id(ctx);
    ctx.data(|d| d.get_temp::<(usize, egui::Rect, u64)>(id)).filter(|(_, _, drawn)| pass.saturating_sub(*drawn) <= 1).map(|(i, rect, _)| (i, rect))
}

pub use notecraft_formats::render::is_page_stamp;

/// The text the caret writes in a block, with the stamp's old italics taken off.
///
/// A page written before the stamp was plain has its date wrapped in italics, and the
/// marks would be shown as marks the moment the caret landed there. They come off, and
/// the line is saved plain from then on.
pub(crate) fn text_for_caret(blocks: &[Block], i: usize) -> String {
    let Some(block) = blocks.get(i) else { return String::new() };
    if is_page_stamp(blocks, i) {
        let Block::Paragraph(spans, _) = block else { return caret_text(block) };
        return spans.iter().map(|s| s.text.as_str()).collect();
    }
    caret_text(block)
}

/// Puts an empty table of `rows` by `columns` at `at`, as the size picker asks for.
///
/// The first row is the heading, because a table here always has one: picking four by
/// five gives a heading and four rows under it, which is five rows of cells in all.
/// The most rows a table is made with at once (Insert Table): a page is not a spreadsheet, and
/// a table this long is already slow to write in. More can be added a row at a time.
pub const TABLE_MAX_ROWS: usize = 200;
/// The most columns a table is made with at once: wider than this does not fit a page.
pub const TABLE_MAX_COLUMNS: usize = 30;

pub fn insert_table(blocks: &mut Vec<Block>, at: usize, rows: usize, columns: usize) -> bool {
    let (rows, columns) = (rows.clamp(1, TABLE_MAX_ROWS), columns.clamp(1, TABLE_MAX_COLUMNS));
    let row = || vec![Vec::new(); columns];
    let block = Block::Table { head: row(), rows: (1..rows).map(|_| row()).collect(), emoji: Vec::new() };
    blocks.insert(at.min(blocks.len()), block);
    true
}

/// The name [`set_kind`] uses for what a block is now.
pub fn block_kind(block: &Block) -> &'static str {
    match block {
        Block::Heading { level: 1, .. } => "h1",
        Block::Heading { level: 2, .. } => "h2",
        Block::Heading { level: 3, .. } => "h3",
        Block::Heading { level: 4, .. } => "h4",
        Block::Heading { level: 5, .. } => "h5",
        Block::Heading { .. } => "h6",
        Block::Quote(_, _) => "quote",
        Block::Code { lang, .. } if notecraft_formats::markdown::code_lang(lang).0 => "codenumbers",
        Block::Code { .. } => "codeblock",
        Block::Item { task: Some(_), .. } => "todo",
        Block::Item { ordered: true, .. } => "number",
        Block::Item { .. } => "bullet",
        _ => "p",
    }
}

/// What a frame of the editor did, for the caller to act on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changed {
    /// The blocks changed and the page needs writing back.
    pub blocks: bool,
    /// The caret moved to another block.
    pub caret: bool,
    /// A link was clicked: its target as written in the page, for the window to follow.
    pub link: Option<String>,
    /// A table column was dragged: the page's own widths need writing back.
    pub columns: bool,
    /// Block-indexed paragraph layout moved with its blocks.
    pub justified: bool,
    /// A keyboard navigation request to select a whole-block embedded object.
    pub select_object: Option<(usize, String)>,
    /// A formatting gesture owned by the focused page text widget, for the controller.
    pub mark: Option<&'static str>,
}

/// Consume before TextEdit handles Command+B/I/U as cursor movement or text deletion.
/// A retained page caret does not own input when search, title or another field has focus.
/// The id of the window's search box, which owns the keyboard while it has focus.
pub(crate) fn search_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("page-search", ctx.viewport_id()))
}

fn formatting_key(ui: &Ui, id: egui::Id) -> Option<&'static str> {
    if !ui.is_enabled() || !ui.memory(|memory| memory.has_focus(id)) {
        return None;
    }
    // OneNote's keys for scripts (issue #1025): Ctrl+Shift+= superscript, Ctrl+= subscript. Taken
    // here, while the page text has the keyboard, before egui reads them as zooming the window.
    // Ctrl+Alt with them stays the page's own zoom.
    let script = ui.input_mut(|input| {
        if input.modifiers.alt {
            return None;
        }
        let shifted = egui::Modifiers::COMMAND | egui::Modifiers::SHIFT;
        if input.consume_key(shifted, Key::Plus) || input.consume_key(shifted, Key::Equals) {
            Some("superscript")
        } else if input.consume_key(egui::Modifiers::COMMAND, Key::Equals) {
            Some("subscript")
        } else {
            None
        }
    });
    script.or_else(|| {
        [(Key::B, "bold"), (Key::I, "italic"), (Key::U, "underline")]
            .into_iter()
            .find_map(|(key, mark)| ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, key)).then_some(mark))
    })
}

/// The text of a block as it is edited: the inline marks only.
pub fn block_text(block: &Block) -> String {
    match block {
        // The empty run of a line whose words were deleted is a format, not text.
        Block::Heading { spans, .. } | Block::Paragraph(spans, _) | Block::Quote(spans, _) | Block::Item { spans, .. }
            if spans.iter().any(is_empty_run) =>
        {
            spans_to_editor(&spans.iter().filter(|span| !is_empty_run(span)).cloned().collect::<Vec<_>>())
        }
        Block::Heading { spans, .. } | Block::Paragraph(spans, _) | Block::Quote(spans, _) | Block::Item { spans, .. } => spans_to_editor(spans),
        Block::Code { text, .. } => text.clone(),
        Block::MathBlock(tex, _) => tex.clone(),
        Block::Image { alt, .. } | Block::Drawing { alt, .. } => alt.clone(),
        Block::Table { .. } | Block::Rule(_) => String::new(),
    }
}

/// The single editor character used for an inline image. It keeps an image atomic while
/// the TextEdit caret moves through the surrounding words.
const INLINE_IMAGE_CHAR: char = '\u{fffc}';

fn inline_image_arrow_target(text: &str, at: usize, right: bool) -> Option<usize> {
    let chars: Vec<char> = text.chars().collect();
    if right && chars.get(at) == Some(&INLINE_IMAGE_CHAR) {
        Some(at + 1)
    } else if !right && at > 0 && chars.get(at - 1) == Some(&INLINE_IMAGE_CHAR) {
        Some(at - 1)
    } else {
        None
    }
}

fn inline_image_navigation_edge(text: &str, range: egui::text::CCursorRange, right: bool) -> Option<usize> {
    let a = range.primary.index.0.min(range.secondary.index.0);
    let b = range.primary.index.0.max(range.secondary.index.0);
    if b == a + 1 && text.chars().nth(a) == Some(INLINE_IMAGE_CHAR) { Some(if right { b } else { a }) } else { None }
}

/// Clicking under the page writes at its end: in the last empty block if there is one,
/// else in a new one. The canvas of containers uses it for the room under the boxes.
pub fn click_below(blocks: &mut Vec<Block>, caret: &mut Option<Caret>) -> bool {
    let mut changed = Changed::default();
    apply(Action::ClickBelow, blocks, caret, &mut changed);
    changed.blocks
}

/// A table, with every cell clickable and the one the caret is in written in directly.
///
/// Until now a table was drawn and nothing more: the page showed it and refused to let
/// anyone in, which the owner reasonably read as the page being a viewer rather than an
/// editor. Each cell is its own little text box now, Tab walks along the row and on to
/// the next, and what is typed goes into the block as it is typed.
/// How wide a table column is drawn, whatever the page or the box it sits in is doing.
///
/// A column used to take a share of whatever room was going, so widening a container
/// stretched the table with it. OneNote does not: a table is its own size and stays that
/// size while the paper around it changes, so that is what this is.
pub(crate) const COLUMN_W: f32 = 160.0;

/// Room round the words inside a cell, inside its border lines.
const PAD_X: f32 = 7.0;
const PAD_Y: f32 = 4.0;

/// How near a border the pointer must be to take hold of it.
const GRAB: f32 = 4.0;

#[allow(clippy::too_many_arguments)]
/// The colour a shaded table cell is drawn in (issue #169): a wash of its named colour over the
/// page, strong enough to tell cells apart and pale enough that the words keep their contrast,
/// in a light theme and a dark one.
pub fn cell_shade(t: &Tokens, colour: notecraft_model::NodeColor) -> egui::Color32 {
    let dark = t.editor.r() < 128;
    let (r, g, b) = colour.rgb(dark);
    crate::theme::mix(t.editor, egui::Color32::from_rgb(r, g, b), if dark { 0.30 } else { 0.24 })
}

/// Draws a table the way the page shows it while a drawing tool is in hand: the same column
/// widths, borders, shading and cell alignment as when it is written in, but nothing in it
/// answers the pointer, which belongs to the ink (issue #263).
pub fn show_table_read(
    ui: &mut Ui,
    block: &Block,
    i: usize,
    t: &Tokens,
    page: Option<notecraft_model::Dir>,
    cols: &notecraft_model::tablecols::Widths,
    zoom: f32,
) {
    let mut cols = cols.clone();
    let _ = table(ui, block, i, &mut None, t, page, &mut cols, &mut Changed::default(), zoom, false);
}

/// Draws a table. With `live` it is written in: its cells take clicks, Tab and drags, and
/// its borders are handles that change a column's width. Without, it is only drawn.
#[allow(clippy::too_many_arguments)]
fn table(
    ui: &mut Ui,
    block: &Block,
    i: usize,
    caret: &mut Option<Caret>,
    t: &Tokens,
    page: Option<notecraft_model::Dir>,
    cols: &mut notecraft_model::tablecols::Widths,
    changed: &mut Changed,
    zoom: f32,
    live: bool,
) -> Option<Action> {
    let Block::Table { head, rows, .. } = block else { return None };
    // Borders belong to the table, not to the app: this one is told, the others are not (issue #161).
    let borders = !cols.borders_hidden(i);
    let mut action = None;
    // A click that followed a link in a cell is not also a click into that cell.
    let mut followed = false;
    let here = caret.as_ref().filter(|c| c.block == i).and_then(|c| c.cell);
    // Read before any cell is drawn: a text box takes Tab for itself as it is shown, so
    // asking afterwards never sees it, and Tab did nothing in a table at all.
    let search_id = search_id(ui.ctx());
    // Tab can move egui focus before the table draws. It still belongs to search
    // if that widget held the keyboard when the frame began.
    let search_owns_keys = ui.ctx().memory(|memory| memory.has_focus(search_id) || memory.had_focus_last_frame(search_id));
    // A dialog owns Tab, Escape and deletion while the cell waits for focus to return.
    let live_keys = live && !search_owns_keys && !crate::app::modal_open(ui.ctx());
    let (tab, shift, escape, rub) = if live_keys {
        ui.input(|i| {
            (i.key_pressed(Key::Tab), i.modifiers.shift, i.key_pressed(Key::Escape), i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))
        })
    } else {
        (false, false, false, false)
    };
    // A block of cells dragged across. While one is picked the cells are read, not
    // written in: a text box in the middle of a selection would take the keyboard and
    // the Delete that is meant for the whole block.
    let picked = caret.as_ref().filter(|c| c.block == i).and_then(cell_range);
    // Keyed off which cell the caret is in, not off whether the text box still has the
    // keyboard: egui moves focus on Tab before any widget is drawn, so by the time the
    // cell is shown it has already lost focus and would never see its own Tab.
    if picked.is_some() && rub {
        action = Some(Action::ClearCells(i));
    }
    if let Some(cell) = here {
        if tab {
            // Tab off the last cell adds a row and lands in it, the way OneNote grows a
            // table as it is filled in. Shift+Tab off the front leaves instead: going
            // back from the first cell has nowhere to go.
            // A cell covered by a merged cell is stepped over: its words live in the merged
            // cell's first cell (issue #298).
            let mut to = next_cell(block, cell, shift);
            while let Some(at) = to
                && cols.covered(i, at)
            {
                to = next_cell(block, at, shift);
            }
            action = Some(match (to, shift) {
                (Some(to), _) => Action::EnterCell(i, to),
                (None, false) => Action::AddRow(i),
                (None, true) => Action::Leave,
            });
        } else if escape {
            action = Some(Action::Leave);
        }
    }
    let columns = head.len().max(rows.iter().map(Vec::len).max().unwrap_or(0)).max(1);
    // What each column is wide: what this page remembers of this table, or the usual
    // width for a column nobody has dragged.
    let widths: Vec<f32> = (0..columns)
        .map(|c| {
            cols.of(i)
                .and_then(|w| w.get(c).copied())
                .unwrap_or(COLUMN_W)
                .clamp(notecraft_model::tablecols::MIN_WIDTH, notecraft_model::tablecols::MAX_WIDTH)
        })
        .collect();
    let screen_widths: Vec<f32> = widths.iter().map(|w| w * zoom).collect();
    // A table that reads right to left starts at its top right (owner, 2026-12-29): its first
    // column is the rightmost and the columns run leftwards, as the page's own lines do. The
    // file is not changed; only where the columns are drawn.
    let rtl = table_is_rtl(head, page);
    // The column in each place across the screen, left to right.
    let slot = |c: usize| if rtl { columns - 1 - c } else { c };
    let table_width: f32 = screen_widths.iter().sum();

    // Laid out by hand rather than with a grid, because a grid gives every column the
    // same width and these are each their own. Rows butt up against each other, and the
    // room round the words is inside the cell, so the lines can be drawn on the joins.
    let mut tops = Vec::with_capacity(rows.len() + 1);
    let left = ui.cursor().min.x;
    let bottom;
    // A place behind the words for the cells' shading, filled in once the cells' edges are
    // known: shading painted after the words would wash them out.
    let shading = ui.painter().add(egui::Shape::Noop);
    {
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(ui.available_rect_before_wrap()).layout(*ui.layout()));
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        for r in 0..=rows.len() {
            tops.push(ui.cursor().min.y);
            let mut row = |ui: &mut Ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                for (c, &w) in screen_widths.iter().enumerate() {
                    let cell = (r, c);
                    // A merged cell (issue #298) is drawn once, as wide as the columns it takes
                    // in, in its first row. In the rows under that it is an empty space as wide,
                    // and the cells it covers take no room of their own.
                    let (w, covered) = match cols.span(i, cell) {
                        Some(((ar, ac), (_, sw))) if ac == c => (screen_widths.iter().skip(c).take(sw).sum::<f32>(), ar != r),
                        Some(_) => continue,
                        None => (w, false),
                    };
                    if covered {
                        ui.allocate_space(vec2(w, 0.0));
                        continue;
                    }
                    // The cell's own alignment, if it was given one (issue #170). Only its words
                    // move: the column keeps its width and the table its place.
                    let halign = match cols.align(i, cell) {
                        Some(notecraft_model::tablecols::Align::Center) => egui::Align::Center,
                        Some(notecraft_model::tablecols::Align::Right) => egui::Align::RIGHT,
                        Some(notecraft_model::tablecols::Align::Left) => egui::Align::LEFT,
                        // Words start where the table's lines do: at the right on a right-to-left table.
                        None if rtl => egui::Align::RIGHT,
                        None => egui::Align::LEFT,
                    };
                    ui.allocate_ui_with_layout(vec2(w, 0.0), egui::Layout::top_down(egui::Align::LEFT), |ui| {
                        ui.set_min_width(w);
                        ui.set_max_width(w);
                        let pad_x = PAD_X * zoom;
                        let pad_y = PAD_Y * zoom;
                        let inner = (w - 2.0 * pad_x).max(8.0 * zoom);
                        egui::Frame::NONE.inner_margin(egui::Margin::symmetric(pad_x as i8, pad_y as i8)).show(ui, |ui| {
                            ui.set_min_width(inner);
                            ui.set_max_width(inner);
                            // An empty cell is a line high, as a cell with words in it is, so
                            // there is something to click (issue #147).
                            ui.set_min_height(ui.fonts_mut(|f| f.row_height(&egui::FontId::proportional(14.5 * zoom))));
                            if here == Some(cell) && picked.is_none() {
                                let Some(caret) = caret.as_mut() else { return };
                                caret.ensure_inline(block);
                                let id = ui.make_persistent_id(("table-cell", i, r, c));
                                keep_typing_in(ui.ctx(), id);
                                changed.mark = formatting_key(ui, id);
                                // The cell's words are drawn with their formatting, the way
                                // the finished cell beside them is; the buffer stays the
                                // visible text.
                                let mut live = caret.inline.clone().unwrap_or_default();
                                let strong = r == 0;
                                let colour = if strong { t.strong } else { ui.style().visuals.text_color() };
                                let selection = caret.selection;
                                let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, width: f32| {
                                    live.parse(text.as_str());
                                    let job = preview::edit_job(ui, live.spans(), 14.5 * zoom, colour, t, page, width.max(1.0));
                                    let mut galley = ui.fonts_mut(|f| f.layout_job(job));
                                    keep_picked_shown(ui, id, &mut galley, selection);
                                    galley
                                };
                                let at = (i, caret.text.clone(), caret.selection);
                                // Read before the box takes the arrow keys and moves its own caret.
                                let arrow = if live_keys && ui.memory(|m| m.has_focus(id)) { ui.input(plain_arrow) } else { None };
                                let before = arrow.and_then(|_| egui::TextEdit::load_state(ui.ctx(), id)).and_then(|state| state.cursor.char_range());
                                // The cell is part of where the caret is (issue #1026): moving from one
                                // empty cell to another changes neither the words nor the selection, and
                                // the blink went on from the old cell, sometimes dark for half a blink.
                                note_caret_widget(ui.ctx(), id);
                                let out = steady_blink(ui, (at.0, (r, c), &at.1, at.2), |ui| {
                                    // Enter and Alt+Enter start a new line in the cell, and the row
                                    // grows with it (issue #1206).
                                    egui::TextEdit::multiline(&mut GraphemeBuffer(&mut caret.text))
                                        .id(id)
                                        .frame(egui::Frame::NONE)
                                        .desired_rows(1)
                                        .horizontal_align(halign)
                                        .desired_width(inner)
                                        .font(egui::FontId::proportional(14.5 * zoom))
                                        .layouter(&mut layouter)
                                        .show(ui)
                                });
                                // Words put in by a command, a paste say, leave the caret after them.
                                let restore_range = caret.focus && (caret.place.take().is_some() || caret.selection.0 != caret.selection.1);
                                if let (Some(arrow), Some(before)) = (arrow, before)
                                    && arrow_leaves(arrow, &out.galley, before)
                                {
                                    action = Some(match cell_beside(block, i, cell, arrow, cols) {
                                        Some(to) => Action::ArriveInCell(i, to, matches!(arrow, Key::ArrowUp | Key::ArrowLeft)),
                                        None => Action::LeaveTable(i, arrow),
                                    });
                                }
                                if caret.focus {
                                    out.response.request_focus();
                                    if restore_range {
                                        out.response.scroll_to_me(None);
                                    }
                                    caret.focus = false;
                                }
                                if restore_range {
                                    let len = caret.text.chars().count();
                                    let mut state = out.state;
                                    let (at, anchor) = (caret.selection.0.min(len), caret.selection.1.min(len));
                                    state.cursor.set_char_range(Some(egui::text::CCursorRange {
                                        primary: egui::text::CCursor::new(at),
                                        secondary: egui::text::CCursor::new(anchor),
                                        h_pos: None,
                                    }));
                                    state.store(ui.ctx(), id);
                                    caret.selection = (at, anchor);
                                } else if let Some(range) = out.cursor_range {
                                    caret.selection = (range.primary.index.0, range.secondary.index.0);
                                }
                                // A cell the keyboard has just gone to, from a container above.
                                let reveal = reveal_caret_id(ui.ctx());
                                if ui.data_mut(|d| d.remove_temp::<bool>(reveal)).unwrap_or(false) {
                                    out.response.scroll_to_me(Some(egui::Align::Center));
                                }
                                if out.response.changed() {
                                    action = Some(Action::SetCell(i, cell, caret.text.clone()));
                                }
                            } else {
                                let strong = r == 0;
                                let colour = if strong { t.strong } else { ui.style().visuals.text_color() };
                                let spans = cell_spans(block, cell).unwrap_or_default();
                                let job = preview::job(ui, spans, 14.5 * zoom, colour, t, page);
                                // The whole cell's width, so the words can sit at either end of it
                                // or in its middle.
                                let sense = if live { Sense::click() } else { Sense::hover() };
                                // Laid out here, as the label would lay it out, so the letter
                                // under the pointer can be found: a link in a cell is followed
                                // with a click, as one in a line of text is (issue #1268).
                                let (resp, link) = ui
                                    .with_layout(egui::Layout::top_down(halign), |ui| {
                                        let mut job = job;
                                        job.wrap.max_width = ui.available_width();
                                        job.halign = halign;
                                        job.justify = ui.layout().horizontal_justify();
                                        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                                        let resp = ui.add(egui::Label::new(galley.clone()).sense(sense).selectable(false));
                                        let origin = match galley.job.halign {
                                            egui::Align::LEFT => resp.rect.left_top(),
                                            egui::Align::Center => resp.rect.center_top(),
                                            egui::Align::RIGHT => resp.rect.right_top(),
                                        };
                                        let link = resp
                                            .hover_pos()
                                            .or(resp.interact_pointer_pos())
                                            .and_then(|p| preview::link_at_letter(&galley, spans, p - origin));
                                        (resp, link)
                                    })
                                    .inner;
                                if live && resp.hovered() {
                                    ui.ctx().set_cursor_icon(if link.is_some() { egui::CursorIcon::PointingHand } else { egui::CursorIcon::Text });
                                }
                                if live && resp.clicked() {
                                    match link {
                                        Some(href) => {
                                            changed.link = Some(href);
                                            followed = true;
                                        }
                                        None => action = Some(Action::EnterCell(i, cell)),
                                    }
                                }
                            }
                        });
                    });
                }
            };
            if rtl {
                ui.allocate_ui_with_layout(vec2(table_width, 0.0), egui::Layout::right_to_left(egui::Align::Min), |ui| row(ui));
            } else {
                ui.horizontal_top(|ui| row(ui));
            }
        }
        bottom = ui.cursor().min.y;
        let used = egui::Rect::from_min_max(egui::pos2(left, tops[0]), egui::pos2(left + screen_widths.iter().sum::<f32>(), bottom));
        ui.advance_cursor_after_rect(used);
    }
    ui.advance_cursor_after_rect(egui::Rect::from_min_max(egui::pos2(left, tops[0]), egui::pos2(left + screen_widths.iter().sum::<f32>(), bottom)));

    // The lines of the table, which are also where a cell begins and ends.
    // In screen order, left to right: a right-to-left table's last column first.
    let across: Vec<f32> = (0..columns).map(|s| screen_widths[slot(s)]).collect();
    let edge_x: Vec<f32> = (0..=columns).map(|s| left + across.iter().take(s).sum::<f32>()).collect();
    let mut edge_y: Vec<f32> = tops.clone();
    edge_y.push(bottom);
    let cell_rect = |r: usize, c: usize| match (edge_x.get(slot(c)), edge_x.get(slot(c) + 1), edge_y.get(r), edge_y.get(r + 1)) {
        (Some(x0), Some(x1), Some(y0), Some(y1)) => Some(egui::Rect::from_min_max(egui::pos2(*x0, *y0), egui::pos2(*x1, *y1))),
        _ => None,
    };
    // A place found by Find on this page in one of the cells is brought into view: that cell,
    // not the whole table, which may be taller than the window (issue #526).
    let marks_id = find_marks_id(ui.ctx());
    if let Some(cell) = ui.data(|d| d.get_temp::<FindMarks>(marks_id)).filter(|m| m.reveal == Some(i)).and_then(|m| m.reveal_cell)
        && let Some(rect) = cell_rect(cell.0, cell.1)
    {
        ui.scroll_to_rect(rect, Some(egui::Align::Center));
        ui.data_mut(|d| {
            let marks = d.get_temp_mut_or_default::<FindMarks>(marks_id);
            marks.reveal = None;
            marks.reveal_cell = None;
        });
    }
    // Every cell, as a rectangle that touches its neighbours: a pointer anywhere in the
    // table is in exactly one cell, borders and gaps included.
    // A cell under a merged cell answers as the merged cell, whose words are in its first cell,
    // and is shaded the way that cell is (issue #298).
    let mut where_ = Vec::with_capacity((rows.len() + 1) * columns);
    let mut shaded = Vec::new();
    for r in 0..=rows.len() {
        for c in 0..columns {
            if let Some(rect) = cell_rect(r, c) {
                let owner = cols.owner(i, (r, c));
                where_.push((owner, rect));
                if let Some(colour) = cols.shade(i, owner) {
                    shaded.push(egui::Shape::rect_filled(rect, 0.0, cell_shade(t, colour)));
                }
            }
        }
    }
    ui.painter().set(shading, egui::Shape::Vec(shaded));

    if !live {
        if borders {
            table_borders(ui, &edge_x, &edge_y, t, zoom, &screen_spans(cols.spans(i), columns, rtl));
        }
        ui.add_space(6.0);
        return None;
    }

    // A drag from one cell to another picks the block between them. The cell the drag
    // started in is remembered across frames, because the pointer may be over any cell by
    // the time it is let go, and a press on its own is still only a click.
    let anchor_id = ui.make_persistent_id(("table-drag", i));
    let on_border = ui.ctx().pointer_latest_pos().is_some_and(|p| {
        // The handles are each column's trailing edge: all but the first line, or all but the
        // last on a right-to-left table.
        let handles = edge_x.iter().enumerate().filter(|(k, _)| if rtl { *k < columns } else { *k > 0 });
        handles.map(|(_, x)| x).any(|x| (p.x - x).abs() <= GRAB) && p.y >= edge_y[0] && p.y <= bottom
    });
    let (pressed, down, at) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_down(), i.pointer.interact_pos()));
    let over = at.and_then(|p| where_.iter().find(|(_, r)| r.contains(p)).map(|(c, _)| *c));
    if ui.input(|input| input.pointer.secondary_clicked())
        && let (Some(p), Some(cell)) = (at, over)
        && ui.clip_rect().contains(p)
        && ui.ctx().layer_id_at(p) == Some(ui.layer_id())
    {
        let selected = picked.filter(|(lo, hi)| (lo.0..=hi.0).contains(&cell.0) && (lo.1..=hi.1).contains(&cell.1));
        if selected.is_none() && !caret.as_ref().is_some_and(|c| c.block == i && c.cell == Some(cell)) {
            action = Some(Action::EnterCell(i, cell));
        }
        crate::pagemenu::offer_cells(ui, selected.unwrap_or((cell, cell)));
    } else if crate::floating::menu_keys_down(ui.ctx())
        && let Some(c) = caret.as_ref().filter(|c| c.block == i)
        && let Some(cell) = c.cell
    {
        crate::pagemenu::offer_cells(ui, picked.unwrap_or((cell, cell)));
    }
    if pressed {
        // A press in a menu over the table is the menu's: a slip of the pointer there must not
        // pick other cells than the ones the menu is about to act on. A press on a column's
        // border is for its width. Neither starts a drag or carries on the one before.
        let here = at.is_some_and(|p| ui.ctx().layer_id_at(p) == Some(ui.layer_id()));
        ui.memory_mut(|m| match over.filter(|_| here && !on_border) {
            Some(cell) => {
                m.data.insert_temp(anchor_id, cell);
            }
            None => {
                m.data.remove_temp::<(usize, usize)>(anchor_id);
            }
        });
    }
    if down
        && let Some(from) = ui.memory(|m| m.data.get_temp::<(usize, usize)>(anchor_id))
        && let Some(to) = over
        && to != from
    {
        action = Some(Action::Select(i, from, to));
    }

    // The picked block is washed over in the accent colour, the way a selection is shown
    // anywhere else, and the words stay readable underneath.
    if let Some((top_left, bottom_right)) = picked {
        // One rectangle over the lot, not one per cell: washes that overlap darken where
        // they meet, and the seams make a block of cells look like separate bands.
        let mut whole: Option<egui::Rect> = None;
        for (cell, rect) in &where_ {
            let inside = (top_left.0..=bottom_right.0).contains(&cell.0) && (top_left.1..=bottom_right.1).contains(&cell.1);
            if inside {
                whole = Some(match whole {
                    Some(w) => w.union(*rect),
                    None => *rect,
                });
            }
        }
        if let Some(whole) = whole {
            ui.painter().rect_filled(whole, 0.0, t.accent.gamma_multiply(0.22));
        }
    }

    if borders {
        table_borders(ui, &edge_x, &edge_y, t, zoom, &screen_spans(cols.spans(i), columns, rtl));
    }

    // The borders are handles as well as lines: a drag on one changes the width of the
    // column to its left, the way a column is resized in OneNote or Word. Added after
    // the cells so the few pixels round a line answer to the drag and not to the words.
    let mut on_handle = false;
    for c in 0..columns {
        // A column's handle is its trailing edge: its right edge, or its left on a right-to-left
        // table, where a drag to the left makes it wider.
        let Some(&x) = edge_x.get(if rtl { slot(c) } else { c + 1 }) else { continue };
        let handle = egui::Rect::from_min_max(egui::pos2(x - GRAB * zoom, edge_y[0]), egui::pos2(x + GRAB * zoom, bottom));
        let grip = ui.interact(handle, ui.make_persistent_id(("table-column", i, c)), Sense::drag());
        if grip.hovered() || grip.dragged() {
            on_handle = true;
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        if grip.dragged() {
            let moved = if rtl { -grip.drag_delta().x } else { grip.drag_delta().x };
            let want = widths[c] + moved / zoom;
            cols.set(i, c, want, &widths);
            changed.columns = true;
        }
        // While a column is being dragged its line is drawn in the accent colour, so it
        // is plain which one is moving.
        if grip.dragged() {
            ui.painter().vline(x, edge_y[0]..=bottom, egui::Stroke::new(1.5 * zoom, t.accent));
        }
    }
    if on_handle {
        // A press on a border is a resize, not the start of a block of cells.
        ui.memory_mut(|m| m.data.remove_temp::<(usize, usize)>(anchor_id));
    }

    // A click anywhere in a cell goes into it, not only a click on its words: an empty cell
    // has no words to click, and the space after a short word is most of the cell (issue
    // #147). Not on a border, which is a resize; not in the cell already being written in,
    // whose text box places the caret itself; and not when something is drawn over the table.
    let clicked = ui.input(|i| i.pointer.primary_clicked());
    if action.is_none()
        && clicked
        && !followed
        && !on_border
        && !on_handle
        && let (Some(p), Some(cell)) = (at, over)
        && ui.clip_rect().contains(p)
        && ui.ctx().layer_id_at(p) == Some(ui.layer_id())
        && (here != Some(cell) || picked.is_some())
    {
        action = Some(Action::EnterCell(i, cell));
    }

    ui.add_space(6.0);
    action
}

/// Whether the table with these headings reads from right to left. Words in a cell given no
/// alignment of its own are then at the right.
pub fn table_is_rtl(head: &[Vec<Span>], page: Option<notecraft_model::Dir>) -> bool {
    let header: String = head.iter().flatten().map(|s| s.text.as_str()).collect::<Vec<_>>().join(" ");
    notecraft_model::direction_in(&header, page).is_rtl()
}

/// A table's merged cells by where they are on the screen: mirrored on a right-to-left table,
/// whose first column is drawn rightmost.
fn screen_spans(spans: &[((usize, usize), (usize, usize))], columns: usize, rtl: bool) -> Vec<((usize, usize), (usize, usize))> {
    spans.iter().map(|&((r, c), (h, w))| if rtl { ((r, columns.saturating_sub(c + w)), (h, w)) } else { ((r, c), (h, w)) }).collect()
}

/// The borders of a table, which it has unless they are turned off: OneNote draws a plain grey
/// line round every cell, and a table with none reads as loose columns of words rather than as
/// a table. `edge_x` and `edge_y` are where the cells begin and end.
///
/// A merged cell (issue #298) has no lines inside it: each line is drawn a cell long, and a
/// piece that would cross a merged cell is left out.
fn table_borders(ui: &Ui, edge_x: &[f32], edge_y: &[f32], t: &Tokens, zoom: f32, spans: &[((usize, usize), (usize, usize))]) {
    let (Some(&x0), Some(&x1), Some(&y0), Some(&y1)) = (edge_x.first(), edge_x.last(), edge_y.first(), edge_y.last()) else { return };
    let line = egui::Stroke::new(1.0 * zoom, t.table_line);
    let paint = ui.painter();
    if spans.is_empty() {
        for x in edge_x {
            paint.vline(*x, y0..=y1, line);
        }
        for y in edge_y {
            paint.hline(x0..=x1, *y, line);
        }
        return;
    }
    // True when a merged cell takes in both (r, c) and (r2, c2).
    let joined = |(r, c): (usize, usize), (r2, c2): (usize, usize)| {
        spans.iter().any(|((sr, sc), (h, w))| {
            let inside = |r: usize, c: usize| r >= *sr && r < sr + h && c >= *sc && c < sc + w;
            inside(r, c) && inside(r2, c2)
        })
    };
    let (rows, columns) = (edge_y.len().saturating_sub(1), edge_x.len().saturating_sub(1));
    for (k, x) in edge_x.iter().enumerate() {
        for r in 0..rows {
            let inner = k > 0 && k < columns && joined((r, k - 1), (r, k));
            if !inner {
                paint.vline(*x, edge_y[r]..=edge_y[r + 1], line);
            }
        }
    }
    for (k, y) in edge_y.iter().enumerate() {
        for c in 0..columns {
            let inner = k > 0 && k < rows && joined((k - 1, c), (k, c));
            if !inner {
                paint.hline(edge_x[c]..=edge_x[c + 1], *y, line);
            }
        }
    }
}

/// Table > Merge Cells (issue #298): the words of every cell from `a` to `b` go into the
/// top-left one, in reading order, a space between each cell's words, so nothing is lost; the
/// other cells are left empty. Each cell's own formatting stays with its words. True when any
/// words moved.
pub fn merge_cell_words(block: &mut Block, a: (usize, usize), b: (usize, usize)) -> bool {
    let (top_left, bottom_right) = ((a.0.min(b.0), a.1.min(b.1)), (a.0.max(b.0), a.1.max(b.1)));
    let mut joined: Vec<Span> = cell_spans(block, top_left).map(<[Span]>::to_vec).unwrap_or_default();
    let mut moved = false;
    for r in top_left.0..=bottom_right.0 {
        for c in top_left.1..=bottom_right.1 {
            if (r, c) == top_left {
                continue;
            }
            let Some(words) = cell_spans_mut(block, (r, c)) else { continue };
            if words.iter().all(|s| s.text.trim().is_empty() && s.image.is_none()) {
                words.clear();
                continue;
            }
            if !joined.is_empty() {
                joined.push(Span { text: " ".into(), ..Span::default() });
            }
            joined.append(words);
            moved = true;
        }
    }
    if moved && let Some(first) = cell_spans_mut(block, top_left) {
        *first = joined;
    }
    moved
}

/// The text box the page's caret is drawn in this frame: a paragraph's or a table cell's. The
/// window asks it whether the keyboard is the page's (issue #1028); asked by where the box is,
/// a caret in a paragraph taller than the view, or scrolled out of it, was not the page's, and
/// Ctrl+A stopped at the paragraph.
fn note_caret_widget(ctx: &egui::Context, id: egui::Id) {
    let key = egui::Id::new(("page-caret-widget", ctx.viewport_id()));
    ctx.data_mut(|d| d.insert_temp(key, id));
}

/// The text box [`note_caret_widget`] last named, if any.
pub(crate) fn caret_widget(ctx: &egui::Context) -> Option<egui::Id> {
    let key = egui::Id::new(("page-caret-widget", ctx.viewport_id()));
    ctx.data(|d| d.get_temp::<egui::Id>(key))
}

/// egui paints what is picked only while its box has the keyboard. The page goes on showing it
/// while a control has the keyboard, the ribbon's size box say, because that control acts on those
/// words (issue #1051).
fn keep_picked_shown(ui: &Ui, id: egui::Id, galley: &mut std::sync::Arc<egui::Galley>, (at, anchor): (usize, usize)) {
    if at != anchor && !ui.memory(|m| m.has_focus(id)) {
        let range = egui::text::CCursorRange::two(egui::text::CCursor::new(anchor), egui::text::CCursor::new(at));
        egui::text_selection::visuals::paint_text_selection(galley, ui.visuals(), &range, None);
    }
}

/// egui blinks a text cursor from the last time the field itself was clicked or typed in. A field
/// NoteCraft puts the caret in (a click on open paper starting a box, an arrow from the line
/// above) has no such time, so its cursor could stay dark for up to half a blink after the click,
/// and the click seemed slow to take. The blink is kept here instead, from when the caret came to
/// where it is (`at`: its block, cell if any, words and selection) or last changed there.
fn steady_blink<R>(ui: &mut Ui, at: impl std::hash::Hash, show: impl FnOnce(&mut Ui) -> R) -> R {
    use std::hash::Hasher;
    let cursor = ui.visuals().text_cursor.clone();
    if !cursor.blink {
        return show(ui);
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    at.hash(&mut hasher);
    let key = hasher.finish();
    let id = egui::Id::new(("caret-blink", ui.ctx().viewport_id()));
    let now = ui.input(|i| i.time);
    let since = match ui.data(|d| d.get_temp::<(u64, f64)>(id)) {
        Some((k, from)) if k == key => now - from,
        _ => {
            ui.data_mut(|d| d.insert_temp(id, (key, now)));
            0.0
        }
    };
    let (lit, wake) = blink_phase(since, cursor.on_duration, cursor.off_duration);
    {
        let own = &mut ui.visuals_mut().text_cursor;
        own.blink = false;
        if !lit {
            own.stroke.color = egui::Color32::TRANSPARENT;
        }
    }
    ui.ctx().request_repaint_after_secs(wake);
    let out = show(ui);
    ui.visuals_mut().text_cursor = cursor;
    out
}

/// Whether a cursor placed `since` seconds ago is lit, blinking `on` seconds lit and `off` dark,
/// and how long until that changes.
fn blink_phase(since: f64, on: f32, off: f32) -> (bool, f32) {
    let total = (on + off).max(0.01);
    let t = (since.max(0.0) % f64::from(total)) as f32;
    if t < on { (true, on - t) } else { (false, total - t) }
}

/// The colour block `i`'s words are drawn in when it is finished (preview.rs): a heading's
/// strong colour, the muted one of a quote and of the page's date stamp, and egui's text colour
/// for the rest. The editor writes in the same colour, so a line keeps its colour when the caret
/// arrives (issue #846).
#[cfg(test)]
fn finished_colour(ui: &Ui, blocks: &[Block], i: usize, t: &Tokens) -> egui::Color32 {
    match blocks.get(i) {
        Some(Block::Heading { .. }) => t.strong,
        Some(Block::Quote(..)) => t.muted,
        _ if is_page_stamp(blocks, i) => t.muted,
        _ => ui.style().visuals.text_color(),
    }
}

/// The room a finished block leaves below its words (preview.rs), left below the block being
/// written in too, so the lines under it do not move when the caret arrives (issue #846).
/// How many spaces one step of indent is in a code block of this fence language (#898): two in
/// YAML, JSON and Markdown, where two is the custom, and four elsewhere.
pub fn code_indent_unit(lang: &str) -> usize {
    match notecraft_formats::markdown::code_lang(lang).1.trim().to_ascii_lowercase().as_str() {
        "yaml" | "yml" | "json" | "jsonc" | "json5" | "md" | "markdown" => 2,
        _ => 4,
    }
}

/// The keys a code block keeps for itself (#898), taken from this frame's events in the order
/// they came, with the words typed between them, so "b", Enter, Enter, "c" in one frame makes
/// two lines in that order (CodeRabbit on #926). Tab and Shift+Tab indent (`code_tab_by`), Enter
/// keeps the indent (`code_newline`), and Ctrl+Enter asks to leave the block.
///
/// A key the text field must apply itself (an arrow, Backspace, a shortcut, a paste) is left to
/// it, with what follows up to the next key kept here; from that key on, the keyboard's events
/// wait for the next frame (`code_keys_later`), when they are taken in order again. After
/// Ctrl+Enter they wait too, for the line the caret goes to. A letter's own key press, which a
/// desktop sends before its text, changes nothing. Returns the text, the selection as (other
/// end, caret), whether to leave, and the events that wait.
fn code_keys(input: &mut egui::InputState, text: &str, sel: (usize, usize), lang: &str) -> (String, (usize, usize), bool, Vec<egui::Event>) {
    use egui::{Event, Key};
    #[derive(PartialEq)]
    enum Now {
        Here,
        Field,
        Later,
    }
    let kept = |e: &Event| matches!(e, Event::Key { key: Key::Tab | Key::Enter, pressed: true, .. });
    if !input.events.iter().any(kept) {
        return (text.to_string(), sel, false, Vec::new());
    }
    let keyboard = |e: &Event| matches!(e, Event::Text(_) | Event::Key { .. } | Event::Paste(_) | Event::Cut | Event::Copy | Event::Ime(_));
    let for_the_field = |e: &Event| match e {
        Event::Key { key, pressed: true, modifiers, .. } => {
            modifiers.command
                || modifiers.ctrl
                || modifiers.alt
                || matches!(
                    key,
                    Key::ArrowLeft
                        | Key::ArrowRight
                        | Key::ArrowUp
                        | Key::ArrowDown
                        | Key::Backspace
                        | Key::Delete
                        | Key::Home
                        | Key::End
                        | Key::PageUp
                        | Key::PageDown
                )
        }
        Event::Paste(_) | Event::Cut | Event::Copy | Event::Ime(_) => true,
        _ => false,
    };
    let (mut text, mut sel, mut leave, mut now) = (text.to_string(), sel, false, Now::Here);
    let (mut rest, mut later) = (Vec::new(), Vec::new());
    for event in std::mem::take(&mut input.events) {
        if now == Now::Field && kept(&event) {
            now = Now::Later;
        }
        if now == Now::Later {
            if keyboard(&event) {
                later.push(event)
            } else {
                rest.push(event)
            }
            continue;
        }
        if now == Now::Field {
            rest.push(event);
            continue;
        }
        match &event {
            Event::Text(words) => {
                let chars: Vec<char> = text.chars().collect();
                let (lo, hi) = (sel.0.min(sel.1).min(chars.len()), sel.0.max(sel.1).min(chars.len()));
                text = chars[..lo].iter().chain(words.chars().collect::<Vec<_>>().iter()).chain(&chars[hi..]).collect();
                let at = lo + words.chars().count();
                sel = (at, at);
            }
            Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if modifiers.command && !modifiers.alt && !modifiers.shift => {
                // What comes after goes to the line below, once the caret is there.
                leave = true;
                now = Now::Later;
            }
            Event::Key { key: Key::Tab, pressed: true, modifiers, .. } if !modifiers.command && !modifiers.ctrl && !modifiers.alt => {
                let (t, (caret, other)) = code_tab_by(&text, sel.1, sel.0, modifiers.shift, code_indent_unit(lang));
                (text, sel) = (t, (other, caret));
            }
            Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if modifiers.is_none() => {
                let (t, at) = code_newline(&text, sel, lang);
                (text, sel) = (t, (at, at));
            }
            // The letting go of a key kept here.
            Event::Key { key: Key::Tab | Key::Enter, pressed: false, .. } => {}
            e if for_the_field(e) => {
                now = Now::Field;
                rest.push(event);
            }
            _ => rest.push(event),
        }
    }
    input.events = rest;
    (text, sel, leave, later)
}

/// The keyboard events `code_keys` held back, and, after Ctrl+Enter, the code field they must
/// not go back to: they wait until the keyboard has gone from it to the line below.
#[derive(Clone, Default)]
struct CodeKeysLater {
    events: Vec<egui::Event>,
    away_from: Option<egui::Id>,
    frames: u8,
    // The pass that held them back: another box drawn later in it must not let them go, after
    // the field they are for has drawn (CodeRabbit on #926).
    pass: u64,
}

fn code_keys_later_id() -> egui::Id {
    egui::Id::new("code-keys-later")
}

fn hold_code_keys(ctx: &egui::Context, events: Vec<egui::Event>, away_from: Option<egui::Id>) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(code_keys_later_id(), CodeKeysLater { events, away_from, frames: 0, pass }));
    ctx.request_repaint();
}

/// Puts the keyboard events held back (`code_keys`) in front of this frame's, once the keyboard
/// is where they go; after a few frames they go wherever it is.
fn code_keys_later(ctx: &egui::Context) {
    let Some(mut later) = ctx.data_mut(|d| d.remove_temp::<CodeKeysLater>(code_keys_later_id())) else {
        return;
    };
    let pass = ctx.cumulative_pass_nr();
    if later.pass == pass {
        ctx.data_mut(|d| d.insert_temp(code_keys_later_id(), later));
        return;
    }
    let focused = ctx.memory(|m| m.focused());
    let waiting = later.away_from.is_some_and(|field| focused.is_none() || focused == Some(field));
    if waiting && later.frames < 6 {
        later.frames += 1;
        later.pass = pass;
        ctx.data_mut(|d| d.insert_temp(code_keys_later_id(), later));
        ctx.request_repaint();
        return;
    }
    ctx.input_mut(|input| {
        let now = std::mem::take(&mut input.events);
        input.events = later.events.into_iter().chain(now).collect();
    });
}

/// Enter in a code block (#898): what is selected goes, and the new line starts with the indent
/// of the line the caret was on, one step deeper after an opening bracket (or a key that opens
/// a map in YAML). Returns the text and where the caret goes, in characters.
pub fn code_newline(text: &str, sel: (usize, usize), lang: &str) -> (String, usize) {
    let chars: Vec<char> = text.chars().collect();
    let (lo, hi) = (sel.0.min(sel.1).min(chars.len()), sel.0.max(sel.1).min(chars.len()));
    let start = chars[..lo].iter().rposition(|c| *c == '\n').map_or(0, |n| n + 1);
    let line: String = chars[start..lo].iter().collect();
    let mut indent: String = line.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
    let before = line.trim_end();
    let yaml = matches!(notecraft_formats::markdown::code_lang(lang).1.trim().to_ascii_lowercase().as_str(), "yaml" | "yml");
    if before.ends_with(['{', '[', '(']) || (yaml && before.ends_with(':')) {
        indent.extend(std::iter::repeat_n(' ', code_indent_unit(lang)));
    }
    let mut out: String = chars[..lo].iter().collect();
    out.push('\n');
    out.push_str(&indent);
    let at = out.chars().count();
    out.extend(&chars[hi..]);
    (out, at)
}

/// What a change from a code block's header row does. Wrapping is a setting of this device,
/// not of the page: it goes to the frame's data, where the window keeps it from (#898).
/// A diagram or an equation: shown as its drawing, its source opened from the switch in its
/// header or by a double-click, not by a single click, which picks it.
fn opens_source_on_double_click(block: &Block) -> bool {
    crate::objectview::Kind::of(block).is_some_and(|k| k.views().len() > 1)
}

fn code_edit_action(ui: &Ui, block: usize, edit: crate::preview::CodeEdit) -> Option<Action> {
    if edit == crate::preview::CodeEdit::Delete {
        // Taken out by the page's boxes, as a picked object is, so the box it is in and the
        // layout saved for the blocks after it stay in step (containers.rs).
        ui.data_mut(|d| d.insert_temp(crate::containers::delete_object_request_id(), block));
        ui.ctx().request_repaint();
        return None;
    }
    if let crate::preview::CodeEdit::Wrap(on) = edit {
        ui.data_mut(|d| d.insert_temp(crate::preview::code_wrap_id(), on));
        ui.ctx().request_repaint();
        return None;
    }
    Some(Action::CodeEdit(block, edit))
}

fn room_below(ui: &mut Ui, block: &Block, zoom: f32) {
    if matches!(block, Block::Code { .. } | Block::MathBlock(..)) {
        ui.add_space(4.0 * zoom);
    }
}

/// The text the caret writes in: the words of the block without the tag marker, because
/// the marker is drawn as a mark beside the line and showing it as words again the moment
/// the caret arrives makes the line jump.
pub fn caret_text(block: &Block) -> String {
    InlineEdit::new(block, true).text().to_owned()
}

/// Puts the caret's text back into a block, keeping the tag the block already carries.
pub fn set_caret_text(block: &mut Block, text: &str) {
    InlineEdit::new(block, true).write(block, text);
}

/// Puts edited text back into a block, keeping what the block is. `text` is the serialized
/// source (`block_text`), so tags, direction marks and kind changes keep their literal
/// identity.
pub fn set_block_text(block: &mut Block, text: &str) {
    let spans = InlineEdit::new(block, false).parse_source(text);
    match block {
        Block::Heading { spans: s, .. } | Block::Paragraph(s, _) | Block::Quote(s, _) | Block::Item { spans: s, .. } => *s = spans,
        Block::Code { text: t, .. } => *t = text.to_string(),
        Block::MathBlock(tex, _) => *tex = text.to_string(),
        Block::Image { alt, .. } | Block::Drawing { alt, .. } => *alt = text.to_string(),
        Block::Table { .. } | Block::Rule(_) => {}
    }
}

/// True for a block the caret can sit in. A table, a rule and a picture are moved and
/// deleted as a whole for now; writing in them comes with the next step (see gaps.md).
pub fn is_writable(block: &Block) -> bool {
    !matches!(block, Block::Rule(_) | Block::Image { .. })
}

fn contains_inline_image(block: &Block) -> bool {
    matches!(
        block,
        Block::Heading { spans, .. } | Block::Paragraph(spans, _) | Block::Quote(spans, _) | Block::Item { spans, .. }
            if spans.iter().any(|span| span.image.is_some())
    )
}

/// Finds the next block that can own the caret, skipping whole-block objects such as images.
/// A caret must never be left on a block that has no editor to render it.
fn adjacent_writable(blocks: &[Block], from: usize, down: bool, shown_title: &str) -> Option<usize> {
    let mut at = from;
    loop {
        at = if down { at.checked_add(1)? } else { at.checked_sub(1)? };
        let block = blocks.get(at)?;
        if !is_title_echo(blocks, at, shown_title) && is_writable(block) {
            return Some(at);
        }
    }
}

pub(crate) fn previous_writable_block(blocks: &[Block], from: usize, shown_title: &str) -> Option<usize> {
    adjacent_writable(blocks, from, false, shown_title)
}

pub(crate) fn next_writable_block(blocks: &[Block], from: usize, shown_title: &str) -> Option<usize> {
    adjacent_writable(blocks, from, true, shown_title)
}

fn image_boundary_id() -> egui::Id {
    egui::Id::new("caret-before-whole-block-image")
}

/// Where, on screen, each block that follows a picture started drawing this frame, as
/// `(block, y)`. Read by `containers` when a picture is dragged out of a box shared with other
/// blocks, so the blocks after it stay where they are.
pub(crate) fn after_picture_tops_id() -> egui::Id {
    egui::Id::new("blocks-after-a-picture-tops")
}

/// Where each block drawn this frame starts: its number, its top and the left and right of the
/// column it is in. The page's menu reads it to know which paragraph it was opened over (issue #530).
pub(crate) fn block_tops_id() -> egui::Id {
    egui::Id::new("blocks-drawn-tops")
}

/// The block drawn under `at` this frame: the one in the same column that starts last above it.
pub fn block_at(ctx: &egui::Context, at: egui::Pos2) -> Option<usize> {
    ctx.data(|d| d.get_temp::<Vec<(usize, f32, f32, f32)>>(block_tops_id()))?
        .into_iter()
        .filter(|&(_, top, left, right)| top <= at.y + 1.0 && (left..=right).contains(&at.x))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(block, ..)| block)
}

fn next_whole_block_image(blocks: &[Block], from: usize, shown_title: &str) -> Option<usize> {
    let image = from.checked_add(1)?;
    (blocks.get(image).is_some_and(|block| matches!(block, Block::Image { .. })) && !is_title_echo(blocks, image, shown_title)).then_some(image)
}

fn previous_whole_block_image(blocks: &[Block], from: usize, shown_title: &str) -> Option<usize> {
    let image = from.checked_sub(1)?;
    (blocks.get(image).is_some_and(|block| matches!(block, Block::Image { .. })) && !is_title_echo(blocks, image, shown_title)).then_some(image)
}

/// True for a block that is one run of words and can therefore be turned into another
/// kind of one: a heading into a quote, a paragraph into a list item.
///
/// Not the same question as whether the caret goes in it. A table takes the caret now,
/// cell by cell, but asking for "Heading 1" while one is selected must not turn the whole
/// table into a heading and lose it - which is what `set_kind` would have done for as
/// long as it asked `is_writable` instead.
pub fn is_one_line_of_words(block: &Block) -> bool {
    matches!(
        block,
        Block::Heading { .. } | Block::Paragraph(_, _) | Block::Quote(_, _) | Block::Item { .. } | Block::Code { .. } | Block::MathBlock(_, _)
    )
}

/// A line's words as the caret counts them, with the character ranges of them that are prose,
/// for the spelling check (issue #276): code, maths and pictures are not prose; a link's words
/// are. `None` for a block that is not a line of words (code, maths, a table, a picture).
pub fn prose_of(block: &Block) -> Option<(String, Vec<(usize, usize)>)> {
    if !matches!(block, Block::Heading { .. } | Block::Paragraph(_, _) | Block::Quote(_, _) | Block::Item { .. }) {
        return None;
    }
    let edit = InlineEdit::new(block, true);
    Some((edit.text().to_owned(), prose_ranges(edit.spans())))
}

/// [`prose_of`] for one table cell: (0, c) is a heading cell.
pub fn cell_prose(block: &Block, cell: (usize, usize)) -> Option<(String, Vec<(usize, usize)>)> {
    let edit = InlineEdit::from_spans(cell_spans(block, cell)?);
    Some((edit.text().to_owned(), prose_ranges(edit.spans())))
}

fn prose_ranges(spans: &[Span]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut at = 0;
    for span in spans {
        let len = if span.image.is_some() { 1 } else { span.text.chars().count() };
        if !span.code && !span.math && span.image.is_none() && len > 0 {
            // Next to the prose before it (bold after plain): one range, so a word split by
            // formatting in its middle is still one word.
            match out.last_mut() {
                Some(last) if last.1 == at => last.1 += len,
                _ => out.push((at, at + len)),
            }
        }
        at += len;
    }
    out
}

/// The words of one cell, as they are written: (0, c) is a heading cell.
fn cell_spans(block: &Block, (row, column): (usize, usize)) -> Option<&[Span]> {
    let Block::Table { head, rows, .. } = block else { return None };
    if row == 0 { head.get(column).map(Vec::as_slice) } else { rows.get(row - 1)?.get(column).map(Vec::as_slice) }
}

fn cell_spans_mut(block: &mut Block, (row, column): (usize, usize)) -> Option<&mut Vec<Span>> {
    let Block::Table { head, rows, .. } = block else { return None };
    if row == 0 { head.get_mut(column) } else { rows.get_mut(row - 1)?.get_mut(column) }
}

pub fn cell_text(block: &Block, cell: (usize, usize)) -> Option<String> {
    Some(InlineEdit::from_spans(cell_spans(block, cell)?).text().to_owned())
}

pub fn set_cell_text(block: &mut Block, cell: (usize, usize), text: &str) {
    if let Some(spans) = cell_spans_mut(block, cell) {
        *spans = InlineEdit::from_spans(spans).parse(text);
    }
}

/// How many visible characters serialized inline markup stands for once parsed: the words
/// a `[text](address)` link or a `**bold**` wrap shows, without its marks.
pub fn markup_visible_len(text: &str) -> usize {
    InlineEdit::from_spans(&parse_inline(text)).text().chars().count()
}

/// The link the caret or selection sits in, as the Link dialog needs it: where it starts
/// and ends in the caret's visible characters, its words and its address. `None` when the
/// caret is not on a link. For a table cell the cell's spans answer, not the block's.
pub fn link_at_caret(block: &Block, caret: &Caret) -> Option<(usize, usize, String, String)> {
    if matches!(block, Block::Code { .. } | Block::MathBlock(_, _)) {
        return None;
    }
    let edit = caret
        .inline
        .clone()
        .or_else(|| caret.cell.and_then(|cell| cell_spans(block, cell)).map(InlineEdit::from_spans))
        .unwrap_or_else(|| InlineEdit::new(block, true));
    let at = caret.selection.0.min(caret.selection.1);
    inline_edit::link_span(edit.spans(), at)
}

/// A link written `[text](address)` in a line's editable text that the caret or selection
/// (`lo..hi`, in characters) is in: where it starts and ends, in characters, its text and its
/// address. A picture (`![...](...)`) is not a link. For the Link dialog (issue #163).
pub fn link_at(text: &str, lo: usize, hi: usize) -> Option<(usize, usize, String, String)> {
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '[' && (i == 0 || chars[i - 1] != '!') {
            let close = (i + 1..chars.len()).find(|&j| chars[j] == ']' || chars[j] == '[');
            if let Some(close) = close.filter(|&j| chars[j] == ']')
                && chars.get(close + 1) == Some(&'(')
                && let Some(end) = (close + 2..chars.len()).find(|&j| chars[j] == ')')
            {
                let end = end + 1;
                if i <= lo && hi <= end {
                    let words: String = chars[i + 1..close].iter().collect();
                    let address: String = chars[close + 2..end - 1].iter().collect();
                    return Some((i, end, words, address));
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    None
}

/// `[text](address)` as the line's editable text writes a link. Brackets in the words would
/// end the link early, and a space or bracket in the address would end the address, so those
/// are left out of the words and escaped in the address. Words left empty show the address.
pub fn link_markup(text: &str, address: &str) -> String {
    let address = address.trim();
    let words: String = text.trim().chars().filter(|c| !matches!(c, '[' | ']')).collect();
    let words = if words.is_empty() { address.to_string() } else { words };
    let address = link_destination(address);
    format!("[{words}]({address})")
}

/// [`link_markup`] for a link named after a file (#1268). A file's name is words, not markup,
/// so its other marks (`$`, `*`, `` ` ``, `_`, `\`) are quoted and `$5$.mp3` stays `$5$.mp3`
/// rather than an equation; the brackets are still left out of the words.
pub fn file_link_markup(name: &str, address: &str) -> String {
    let mut words = String::with_capacity(name.len());
    for c in name.chars().filter(|c| !matches!(c, '[' | ']')) {
        if c.is_ascii_punctuation() {
            words.push('\\');
        }
        words.push(c);
    }
    link_markup(&words, address)
}

/// The destination stored for a link, independent of how its display label is written.
pub(crate) fn link_destination(address: &str) -> String {
    use std::fmt::Write as _;

    let address = address.trim();
    let mut destination = String::with_capacity(address.len());
    for ch in address.chars() {
        if ch.is_whitespace() || matches!(ch, '(' | ')') {
            for byte in ch.encode_utf8(&mut [0; 4]).bytes() {
                let _ = write!(destination, "%{byte:02X}");
            }
        } else {
            destination.push(ch);
        }
    }
    destination
}

/// Whether an address may be linked to: something to go to, not a script to run.
pub fn linkable_address(address: &str) -> bool {
    let address = address.trim();
    if address.is_empty() || address.chars().any(char::is_control) {
        return false;
    }
    let scheme = address.split_once(':').map(|(s, _)| s.to_ascii_lowercase());
    !matches!(scheme.as_deref(), Some("javascript" | "vbscript" | "data"))
}

/// Issue #540: the web address that ends just before a space typed at `at` (in characters), as
/// `(start, end, markup)`: where the address starts and ends (trailing punctuation left out) and
/// `[address](address)` to write in its place. `None` when no safe address is there.
pub fn autolink_typed_address(text: &str, at: usize) -> Option<(usize, usize, String)> {
    let chars: Vec<char> = text.chars().collect();
    let at = at.min(chars.len());
    if at == 0 || chars[at - 1] != ' ' {
        return None;
    }
    let space = at - 1;
    let start = chars[..space].iter().rposition(|c| c.is_whitespace()).map_or(0, |p| p + 1);
    let mut end = space;
    while end > start && matches!(chars[end - 1], '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' | ')') {
        end -= 1;
    }
    let word: String = chars[start..end].iter().collect();
    let web = word.starts_with("https://") || word.starts_with("http://");
    let plain = !word.contains(['[', ']', '(', ')', '<', '>', '*', '_', '`', '\\']);
    if !web || word.chars().count() <= "https://".len() || !plain || !linkable_address(&word) {
        return None;
    }
    Some((start, end, format!("[{word}]({word})")))
}

/// Issue #540: when a space is typed after a web address, the address becomes a link. The
/// caret's text takes the link markup, which the next write turns into a real link. `true`
/// when the text changed.
pub fn autolink_typed(caret: &mut Caret, block: &Block) -> bool {
    if caret.selection.0 != caret.selection.1 {
        return false;
    }
    // Bring the spans up to what was typed, on a copy, so the link is made on the spans (as
    // the Link dialog makes it) and not by writing markup into the text.
    caret.write_on_copy(block);
    let at = caret.selection.0;
    let Some((start, end, markup)) = autolink_typed_address(&caret.text, at) else {
        return false;
    };
    // An address already inside a link keeps that link's target: nothing is written over it.
    let inside_link = caret.inline.as_ref().is_some_and(|inline| (start..end).any(|i| inline_edit::link_span(inline.spans(), i).is_some()));
    if inside_link {
        return false;
    }
    // An address typed inside inline code stays code: it is not made into a link.
    let in_code =
        caret.inline.clone().and_then(|mut inline| inline.selected(&caret.text, start..end)).is_some_and(|spans| spans.iter().any(|s| s.code));
    if in_code {
        return false;
    }
    caret.replace_range(block, (start, end), &markup);
    caret.selection = (at, at);
    caret.place = Some(at);
    true
}

/// Sorts a table's rows by one column, as OneNote's Table > Sort does (issue #171). Whole rows
/// move, so every cell stays with its row and keeps its formatting. The heading row is never
/// sorted: it stays on top. `rows` limits the sort to the body rows from one table row to
/// another (table rows count the heading as 0), for a picked block of rows; `None` sorts them
/// all.
///
/// Cells are compared by their words. Two cells that both read as numbers (`1,200`, `-3.5`,
/// `$40`, `12%`) compare as numbers; a number sorts before words; words compare without
/// regard to case. Empty cells go last whichever way the sort runs, and rows that compare
/// equal keep their order. Returns whether any row moved.
pub fn sort_table(block: &mut Block, column: usize, rows: Option<(usize, usize)>, descending: bool) -> bool {
    sort_table_rows(block, column, rows, descending).is_some()
}

/// [`sort_table`], returning the rows' new order when any moved: `order[new] = old`, both
/// counting the heading as row 0, so what the page keeps for each row can follow it.
pub fn sort_table_rows(block: &mut Block, column: usize, rows: Option<(usize, usize)>, descending: bool) -> Option<Vec<usize>> {
    let Block::Table { rows: body, .. } = block else { return None };
    if body.is_empty() {
        return None;
    }
    // The body rows to sort, as indexes into `body`.
    let (first, last) = match rows {
        Some((a, b)) => (a.min(b).max(1) - 1, a.max(b).max(1) - 1),
        None => (0, body.len() - 1),
    };
    let last = last.min(body.len() - 1);
    if first >= last {
        return None;
    }
    let key = |row: &Vec<Vec<Span>>| -> SortKey {
        let words: String = row.get(column).map(|spans| spans.iter().map(|s| s.text.as_str()).collect()).unwrap_or_default();
        SortKey::of(words.trim())
    };
    let before: Vec<Vec<Vec<Span>>> = body[first..=last].to_vec();
    let mut keyed: Vec<(SortKey, usize, Vec<Vec<Span>>)> = before.iter().enumerate().map(|(n, row)| (key(row), n, row.clone())).collect();
    keyed.sort_by(|(a, _, _), (b, _, _)| a.compare(b, descending));
    let moved: Vec<usize> = keyed.iter().map(|(_, n, _)| *n).collect();
    let sorted: Vec<Vec<Vec<Span>>> = keyed.into_iter().map(|(_, _, row)| row).collect();
    if sorted == before {
        return None;
    }
    let total = body.len() + 1;
    body.splice(first..=last, sorted);
    // Table rows: the heading is 0 and body row `b` is `b + 1`.
    let mut order: Vec<usize> = (0..total).collect();
    for (n, old) in moved.into_iter().enumerate() {
        if let Some(slot) = order.get_mut(first + 1 + n) {
            *slot = first + 1 + old;
        }
    }
    Some(order)
}

/// What a cell is sorted by.
#[derive(Debug, Clone, PartialEq)]
enum SortKey {
    Number(f64),
    Words(String),
    Empty,
}

impl SortKey {
    fn of(words: &str) -> SortKey {
        if words.is_empty() {
            return SortKey::Empty;
        }
        // A number with what usually comes with one: a sign, a currency sign, thousands commas,
        // a percent sign after it.
        let (amount, scale) = words.strip_suffix('%').map_or((words, 1.0), |amount| (amount, 0.01));
        let bare: String = amount.trim_start_matches(['$', '€', '£', '¥']).chars().filter(|c| *c != ',').collect();
        match bare.parse::<f64>() {
            Ok(n) if n.is_finite() => SortKey::Number(n * scale),
            _ => SortKey::Words(words.to_lowercase()),
        }
    }

    /// The order of two keys. Empty cells are last both ways; the rest turn round for a
    /// descending sort.
    fn compare(&self, other: &SortKey, descending: bool) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        let rank = |k: &SortKey| match k {
            SortKey::Number(_) => 0,
            SortKey::Words(_) => 1,
            SortKey::Empty => 2,
        };
        let order = match (self, other) {
            (SortKey::Empty, SortKey::Empty) => return Ordering::Equal,
            (SortKey::Empty, _) => return Ordering::Greater,
            (_, SortKey::Empty) => return Ordering::Less,
            (SortKey::Number(a), SortKey::Number(b)) => a.partial_cmp(b).unwrap_or(Ordering::Equal),
            (SortKey::Words(a), SortKey::Words(b)) => a.cmp(b),
            (a, b) => rank(a).cmp(&rank(b)),
        };
        if descending { order.reverse() } else { order }
    }
}

/// How many cells a table has, as (rows including the heading, columns).
pub fn table_size(block: &Block) -> Option<(usize, usize)> {
    let Block::Table { head, rows, .. } = block else { return None };
    let columns = head.len().max(rows.iter().map(Vec::len).max().unwrap_or(0));
    Some((rows.len() + 1, columns))
}

/// The cell after this one, reading along each row and on to the next. `None` at the end
/// of the table, which is where Tab stops.
pub fn next_cell(block: &Block, cell: (usize, usize), back: bool) -> Option<(usize, usize)> {
    let (rows, columns) = table_size(block)?;
    if rows == 0 || columns == 0 {
        return None;
    }
    let at = cell.0 * columns + cell.1;
    let to = if back { at.checked_sub(1)? } else { at + 1 };
    if to >= rows * columns {
        return None;
    }
    Some((to / columns, to % columns))
}

/// What the Table tab asks for, against the cell the caret is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableEdit {
    /// A row above the caret's row, or below it.
    InsertRow(bool),
    /// A column to the left of the caret's column, or to the right.
    InsertColumn(bool),
    /// The caret's row. The heading cannot go: a table without one is not one.
    DeleteRow,
    /// The caret's column. The last column cannot go.
    DeleteColumn,
}

/// Changes a table's shape. Returns where the caret should be afterwards, or `None` when
/// nothing could be done - which is how the rules say no: the heading row stays, and a
/// table keeps at least one column.
pub fn edit_table(block: &mut Block, cell: (usize, usize), what: TableEdit) -> Option<(usize, usize)> {
    let Block::Table { head, rows, .. } = block else { return None };
    let columns = head.len().max(rows.iter().map(Vec::len).max().unwrap_or(0)).max(1);
    // Every row the same width, so an edit cannot leave a ragged table behind.
    head.resize(columns, Vec::new());
    for row in rows.iter_mut() {
        row.resize(columns, Vec::new());
    }
    let (r, c) = cell;
    match what {
        TableEdit::InsertRow(above) => {
            // Above the heading means directly under it: the heading is the table's top.
            let at = if above { r.max(1) - 1 } else { r };
            let at = at.min(rows.len());
            rows.insert(at, vec![Vec::new(); columns]);
            Some((at + 1, c))
        }
        TableEdit::InsertColumn(left) => {
            let at = (if left { c } else { c + 1 }).min(columns);
            head.insert(at, Vec::new());
            for row in rows.iter_mut() {
                row.insert(at, Vec::new());
            }
            Some((r, at))
        }
        TableEdit::DeleteRow => {
            if r == 0 || rows.is_empty() {
                return None;
            }
            rows.remove(r - 1);
            Some((r.min(rows.len()), c))
        }
        TableEdit::DeleteColumn => {
            if columns <= 1 {
                return None;
            }
            let at = c.min(columns - 1);
            head.remove(at);
            for row in rows.iter_mut() {
                row.remove(at);
            }
            Some((r, at.min(columns - 2)))
        }
    }
}

/// The type size of a block, so the text box matches the finished look.
fn size_of(block: &Block) -> (f32, bool) {
    match block {
        Block::Heading { level, .. } => (
            match level {
                1 => 28.0,
                2 => 22.0,
                3 => 18.0,
                _ => 16.0,
            },
            true,
        ),
        // As big as the finished block draws it (preview.rs), or the text jumps when the caret arrives.
        Block::Code { .. } | Block::MathBlock(_, _) => (14.5, false),
        _ => (14.5, false),
    }
}

/// A new, empty block to follow `after`: another list item in a list, a paragraph elsewhere.
pub fn next_block(after: &Block) -> Block {
    match after {
        Block::Item { ordered, number, task, depth, style, .. } => Block::Item {
            ordered: *ordered,
            number: *number + 1,
            task: task.map(|_| false),
            depth: *depth,
            spans: Vec::new(),
            emoji: Vec::new(),
            style: style.clone(),
        },
        _ => Block::Paragraph(Vec::new(), Vec::new()),
    }
}

/// Renumbers ordered list items so a new item in the middle does not repeat a number.
pub fn renumber(blocks: &mut [Block]) {
    let mut counters: Vec<usize> = Vec::new();
    for block in blocks.iter_mut() {
        match block {
            Block::Item { ordered, number, depth, .. } => {
                counters.resize(depth.saturating_add(1), 0);
                if let Some(c) = counters.get_mut(*depth) {
                    if *ordered {
                        *c += 1;
                        *number = *c;
                    } else {
                        *c = 0;
                    }
                }
                counters.truncate(*depth + 1);
            }
            _ => counters.clear(),
        }
    }
}

/// Draws the page and lets the caret work in it. Returns what changed.
pub fn show(
    ui: &mut Ui,
    blocks: &mut Vec<Block>,
    caret: &mut Option<Caret>,
    page_dir: &std::path::Path,
    t: &Tokens,
    page: Option<notecraft_model::Dir>,
    cols: &mut notecraft_model::tablecols::Widths,
    justified: &mut notecraft_model::justify::Justified,
    across: &mut Option<Across>,
    shown_title: &str,
) -> Changed {
    let all = 0..blocks.len();
    let mut changed = show_blocks(ui, blocks, caret, page_dir, t, page, all, cols, justified, across, shown_title, 1.0, true);
    // Room under the page: a click there writes at the end, the way an empty page does.
    let (_rect, below) = ui.allocate_exact_size(vec2(ui.available_width(), 140.0_f32.min(ui.available_height().max(40.0))), Sense::click());
    #[cfg(feature = "voice")]
    {
        let pass = ui.ctx().cumulative_pass_nr();
        ui.ctx().data_mut(|d| d.insert_temp(page_end_anchor_id(), (_rect, pass)));
    }
    if below.clicked() {
        apply(Action::ClickBelow, blocks, caret, &mut changed);
    }
    if below.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }
    changed
}

/// Whether a paragraph's emoji header is drawn under the paragraph instead of above it. Off until
/// the UI/UX of that placement is decided: the layout of paragraphs with emoji is not settled.
const PARAGRAPH_HEADER_BELOW: bool = false;

/// A paragraph's emoji header, drawn under the paragraph once its words are down (issue #441
/// follow-up). Headings and the other blocks keep theirs above, and a box's frame keeps its own.
fn paragraph_header_below(ui: &mut Ui, page_dir: &std::path::Path, blocks: &mut [Block], i: usize, changed: &mut Changed, zoom: f32) {
    if !PARAGRAPH_HEADER_BELOW || !matches!(blocks.get(i), Some(Block::Paragraph(..))) {
        return;
    }
    // The first block of a box has its header above the frame, drawn by the box: not twice.
    if ui.data(|d| d.get_temp::<Option<usize>>(crate::block_emoji::box_first_header_id()).flatten()) == Some(i) {
        return;
    }
    let emoji = blocks[i].emoji().to_vec();
    if let Some(next) = crate::block_emoji::header(ui, page_dir, i, &emoji, true, zoom) {
        blocks[i].set_emoji(next);
        changed.blocks = true;
    }
}

/// The blocks in `range`, drawn and written in. This is the body of a page, and of one
/// container on a page that has them.
#[allow(clippy::too_many_arguments)]
pub fn show_blocks(
    ui: &mut Ui,
    blocks: &mut Vec<Block>,
    caret: &mut Option<Caret>,
    page_dir: &std::path::Path,
    t: &Tokens,
    page: Option<notecraft_model::Dir>,
    range: std::ops::Range<usize>,
    cols: &mut notecraft_model::tablecols::Widths,
    // Which blocks are stretched to reach the column; see `notecraft_model::justify`.
    justified: &mut notecraft_model::justify::Justified,
    // A selection that runs across more than one block, grown here as the drag moves.
    across: &mut Option<Across>,
    // The title the window is already showing, so the body does not repeat it.
    shown_title: &str,
    zoom: f32,
    allow_text_drag: bool,
) -> Changed {
    // Keys a code block held back last frame come first, in the order they were typed.
    code_keys_later(ui.ctx());
    let mut changed = Changed::default();
    let mut action: Option<Action> = None;
    let count = blocks.len();
    // A table copied from OneNote, Word or Excel arrives as plain text with tabs between
    // cells. Caught here, before the text box puts it all on one line.
    // Not while the search box has the keyboard: the paste is the search box's (issue #498).
    // Resolving the viewport ID also locks the context. Do it before reading egui memory.
    let search = search_id(ui.ctx());
    let search_has_keys = ui.memory(|memory| memory.has_focus(search));
    // In code or an equation's source the text box takes a paste as typed text, at the caret.
    let in_source = |at: &usize| matches!(blocks.get(*at), Some(Block::Code { .. } | Block::MathBlock(..)));
    if let Some(at) = caret.as_ref().filter(|c| c.cell.is_none()).map(|c| c.block).filter(|at| !search_has_keys && !in_source(at)) {
        let pastes: Vec<String> = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Paste(text) => Some(text.clone()),
                    _ => None,
                })
                .collect()
        });
        if let Some(text) = pastes.first() {
            let blocks_in = blocks_to_paste(text);
            if !blocks_in.is_empty() {
                // Take it out of the queue, so the text box does not paste it as well.
                ui.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Paste(_))));
                action = Some(Action::Paste(at, blocks_in));
            }
        }
    }
    // A selection across blocks is nobody's text box, so the keys that act on a selection
    // are answered here. Delete and Backspace both take it out, as they do everywhere.
    if let Some(open) = across.filter(|a| !a.inside_one_block())
        && ui.input(|i| i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace))
    {
        let (block, at) = delete_span(blocks, open);
        let text = blocks.get(block).map(caret_text).unwrap_or_default();
        *caret = Some(Caret { block, text, focus: true, selection: (at, at), place: Some(at), cell: None, span: None, inline: None });
        *across = None;
        changed.blocks = true;
        changed.caret = true;
        return changed;
    }

    // Resolve the viewport-specific IDs before ui.data takes the egui context lock.
    let find_id = find_marks_id(ui.ctx());
    let spell_id = spell_marks_id(ui.ctx());
    // Find on this page (issue #526): every place the words are, lit, the current one more so.
    // The words spelt wrong (issue #276), underlined while the spelling pane is open.
    let (found, spelt) = ui.data(|d| (d.get_temp::<FindMarks>(find_id), d.get_temp::<SpellMarks>(spell_id)));
    for i in range.start..range.end.min(count) {
        let Some(block) = blocks.get(i).cloned() else { continue };
        // The title area above the page is already showing this; see `is_title_echo`.
        if is_title_echo(blocks, i, shown_title) {
            continue;
        }
        // While a selection runs across blocks the page is all finished words: a text box
        // would own a selection of its own and fight with this one.
        let spanning = across.is_some_and(|a| !a.inside_one_block());
        let editing = !spanning && caret.as_ref().is_some_and(|c| c.block == i);
        // The room the page gave this paragraph above it, and how tall its lines must be at
        // least (issue #275), before the place its frame starts from is taken.
        preview::make_room(ui, blocks, justified, i, range.start, zoom);
        // And the painter's own hit tests and caret measure against the same lines, for as
        // long as this block is the one being worked on.
        let _floor = preview::hold_floor(justified, i, zoom);
        // The block `+` and its emoji belong to the box's frame controls, not the page content: the
        // box's top block draws its header above the frame (see `containers`), and no block in the
        // body draws one here. Their emoji data stays in the page.
        // Where this block starts. The block the caret is in gets no frame around it: the
        // caret alone shows where the words go, and a frame read as a stray border (#1092).
        let top = ui.cursor().min.y;
        let column = ui.max_rect().x_range();
        ui.data_mut(|d| d.get_temp_mut_or_default::<Vec<(usize, f32, f32, f32)>>(block_tops_id()).push((i, top, column.min, column.max)));
        // The block right after a picture: where it starts is where the words that follow stay
        // when the picture is lifted out of the box (see `containers`). Only these are noted, so
        // a long page does not pay for it.
        if i > 0 && matches!(blocks.get(i - 1), Some(Block::Image { .. })) {
            ui.data_mut(|d| d.get_temp_mut_or_default::<Vec<(usize, f32)>>(after_picture_tops_id()).push((i, top)));
        }
        if matches!(block, Block::Table { .. }) {
            if let Some(what) = table(ui, &block, i, caret, t, page, cols, &mut changed, zoom, true) {
                action = match what {
                    Action::LeaveTable(i, arrow) => leave_table(blocks, i, arrow, shown_title, cols, &mut changed),
                    what => Some(what),
                };
            }
            // A place found in one of its cells is brought into view (issue #526): the table
            // shows the cell itself; this is for one whose cell it could not place.
            let id = find_marks_id(ui.ctx());
            if ui.data(|d| d.get_temp::<FindMarks>(id)).is_some_and(|f| f.reveal == Some(i)) {
                let rect = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=ui.cursor().min.y.max(top + 1.0));
                ui.scroll_to_rect(rect, Some(egui::Align::Center));
                ui.data_mut(|d| d.get_temp_mut_or_default::<FindMarks>(id).reveal = None);
            }
            continue;
        }
        if editing && is_writable(&block) {
            let styles = preview::active_styles(ui.ctx());
            let style_kind = match &block {
                Block::Heading { level, .. } => notecraft_model::StyleKind::heading(*level),
                Block::Quote(..) => notecraft_model::StyleKind::Quote,
                Block::Code { .. } => notecraft_model::StyleKind::Code,
                _ => notecraft_model::StyleKind::Normal,
            };
            let (base_size, style_colour, style_def) = preview::block_style(style_kind, &styles, t, ui.style().visuals.text_color());
            let (_, strong) = size_of(&block);
            let size = if matches!(block, Block::MathBlock(..)) { size_of(&block).0 } else { base_size } * zoom;
            let Some(c) = caret.as_mut() else { continue };
            c.ensure_inline(&block);
            let inline = c.inline.clone().unwrap_or_default();
            // The least line height this paragraph was given, so the words keep their lines
            // while they are written in as they have when they are read (issue #275).
            let floor = f32::from(justified.spacing_of(i).unwrap_or_default().line) * zoom;
            // The buffer is the visible text; the spans it stands for are laid out with the
            // same formatting the finished block uses, re-parsed each frame so the galley
            // always matches what is in the box. Code and equations keep their own plain
            // source look.
            let rich = spans_of(&block).is_some();
            let mut live = inline.clone();
            let colour = if is_page_stamp(blocks, i) { t.muted } else { style_colour };
            let id = ui.make_persistent_id(("page-block", i));
            keep_typing_in(ui.ctx(), id);
            let picked = c.selection;
            let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, width: f32| {
                let mut job = if rich {
                    live.parse(text.as_str());
                    let styled = preview::apply_style_defaults(live.spans(), &style_def);
                    preview::edit_job(ui, &styled, size, colour, t, page, width)
                } else {
                    pagetext::inline_job_with_fonts(ui.ctx(), text.as_str(), size, strong, t, width, page)
                };
                pagetext::floor_lines(ui.ctx(), &mut job, floor);
                let mut galley = ui.fonts_mut(|f| f.layout_job(job));
                keep_picked_shown(ui, id, &mut galley, picked);
                galley
            };
            let mut at_start = false;
            let mut at_end = false;
            let mut code_keyed = false;
            let mut code_edit = None;
            let mut selection = None;
            let mut ticked = None;
            let mut input_caret = None;
            // The laid-out words and where they were drawn, to find the caret's line again once
            // its place is settled for this frame.
            let mut drawn_words: Option<(std::sync::Arc<egui::Galley>, egui::Pos2)> = None;
            changed.mark = formatting_key(ui, id);
            // A line that reads right to left is written from the right: its bullet, box or
            // tag mark sits on the right, and the words hang from that edge.
            let natural = if notecraft_model::direction_in(&c.text, page).is_rtl() { egui::Align::RIGHT } else { egui::Align::LEFT };
            let row = if natural == egui::Align::RIGHT {
                egui::Layout::right_to_left(egui::Align::Min)
            } else {
                egui::Layout::left_to_right(egui::Align::Min)
            };
            // A paragraph or heading set against an edge or the middle keeps its place while it
            // is written in, so the line does not jump when the caret arrives (issue #258).
            let align = match (&block, justified.align_of(i)) {
                (Block::Paragraph(_, _) | Block::Heading { .. }, Some(a)) => preview::egui_align(a),
                _ => natural,
            };
            // The same room round the words as when the block is read, so that nothing moves when the
            // caret arrives (issue #1381). Code and equations have theirs in their object box.
            let (above, below) = preview::room_around(&block, zoom);
            // What its first letter will be, if the line is empty: the caret knows it once something was typed.
            let left = preview::take_continued_run(ui.ctx());
            let continued = c.inline.as_ref().and_then(InlineEdit::empty_line_style).cloned().or(left);
            let (room, lead_height) = words_room(ui, &block, i, continued.as_ref(), row, t, zoom);
            let source = layouter(ui, &c.text, room).size().y;
            let formula = if preview::has_formula(&block) {
                // A tag's mark or a to-do box can be taller than the words, and then it sets the line's height.
                let read = preview::formula_line_height(ui, &block, i, page_dir, t, page, zoom, floor);
                (read.max(lead_height) - source.max(lead_height)) / 2.0
            } else {
                0.0
            };
            let (above, below) = (above + formula, below + formula);
            ui.add_space(above);
            let quote = matches!(block, Block::Quote(..));
            // A line with right-to-left text in it is written in by NoteCraft's own caret;
            // everything else stays with egui's text box, which does it well.
            let ours = needs_our_caret(&c.text) && !matches!(block, Block::Code { .. } | Block::MathBlock(_, _));
            if ours {
                let mut wrote = None;
                let mut line = |ui: &mut Ui| {
                    ui.with_layout(row, |ui| {
                        if let Some(done) = lead(ui, &block, continued.as_ref(), t, zoom) {
                            ticked = Some(done);
                        }
                        let w = write_rtl(ui, c, (size, colour, &style_def), t, id, page);
                        let resp = w.response.clone();
                        wrote = Some(w);
                        resp
                    })
                    .inner
                };
                let resp = if quote { preview::beside_quote_bar(ui, t, line) } else { line(ui) };
                let (wrote_changed, at_start, delete_at_end) = wrote.map(|w| (w.changed, w.at_start, w.delete_at_end)).unwrap_or_default();
                if let Some(done) = ticked {
                    action = Some(Action::SetTask(i, done));
                }
                if wrote_changed {
                    if let Some(b) = blocks.get_mut(i) {
                        c.write(b);
                    }
                    changed.blocks = true;
                }
                let (enter, backspace, tab, shift, escape, up, down) = ui.input(|i| {
                    (
                        i.key_pressed(Key::Enter),
                        i.key_pressed(Key::Backspace),
                        i.key_pressed(Key::Tab),
                        i.modifiers.shift,
                        i.key_pressed(Key::Escape),
                        i.key_pressed(Key::ArrowUp),
                        i.key_pressed(Key::ArrowDown),
                    )
                });
                if up || down || enter || backspace || escape {
                    let caret_at = egui::TextEdit::load_state(ui.ctx(), id).and_then(|st| st.cursor.char_range().map(|r| r.primary.index.0));
                    log::debug!(
                        "caret keys (multiline path): block={i} kind={} focus={} caret_char={caret_at:?} lines={} up={up} down={down} enter={enter} backspace={backspace} escape={escape}",
                        block_kind(&block),
                        resp.has_focus(),
                        c.text.lines().count(),
                    );
                }
                if resp.has_focus() || resp.lost_focus() {
                    if enter {
                        action = Some(Action::Split(i));
                    } else if backspace && at_start && !wrote_changed {
                        action = Some(Action::JoinBack(i));
                    } else if delete_at_end && !wrote_changed && range.contains(&(i + 1)) {
                        action = Some(Action::JoinNext(i));
                    } else if tab {
                        action = Some(Action::Indent(i, !shift));
                    } else if escape {
                        action = Some(Action::Leave);
                    } else if up && caret_on_first_line(&c.text, caret_char(ui.ctx(), id)) {
                        if let Some(image) = previous_whole_block_image(blocks, i, shown_title) {
                            changed.select_object = Some((image, "image".to_string()));
                        } else {
                            action = adjacent_writable(blocks, i, false, shown_title).map(|to| go_into(blocks, to, false, cols));
                        }
                    } else if down && caret_on_last_line(&c.text, caret_char(ui.ctx(), id)) {
                        if let Some(image) = next_whole_block_image(blocks, i, shown_title) {
                            changed.select_object = Some((image, "image".to_string()));
                        } else {
                            action = adjacent_writable(blocks, i, true, shown_title).map(|to| go_into(blocks, to, true, cols));
                        }
                    }
                }
                // A finished block is drawn in a scope, which leaves the item spacing after its
                // words inside it as well as after it; the row here leaves it once, so it is left
                // again and the lines below do not move up when the caret arrives (issue #846).
                // A finished list item ends with its row, so nothing is left inside it and the gap
                // is not added again: the line under it stays put too.
                if !matches!(block, Block::Item { .. }) {
                    ui.add_space(ui.spacing().item_spacing.y);
                }
                note_stamp(ui, blocks, i, top);
                ui.add_space(below);
                paragraph_header_below(ui, page_dir, blocks, i, &mut changed, zoom);
                if let Some(a) = action.take() {
                    spend_arrow(ui, &a);
                    apply_keeping_widths(a, blocks, caret, &mut changed, cols, justified);
                }
                continue;
            }
            // Code, a diagram or an equation being written in shows its source, in the same object
            // box the finished block is drawn in (objectview.rs), header row and all (#898). The
            // switch in a diagram's or an equation's header goes back to the drawing, which leaves
            // the block.
            let mut back_to_drawing = false;
            let mut line = |ui: &mut Ui| {
                ui.with_layout(row, |ui| {
                    if let Some(done) = lead(ui, &block, continued.as_ref(), t, zoom) {
                        ticked = Some(done);
                    }
                    let multiline = matches!(block, Block::Code { .. } | Block::MathBlock(_, _));
                    // A caret moved into this block by a key lands where the move asked (the start from Down),
                    // not at the end the text field kept from before.
                    // The text field moves its cursor to the end when it gains focus, a frame after the
                    // placement, so the placement is kept until the field shows the caret where it was put.
                    if let Some(at) = c.place.filter(|_| multiline) {
                        let at = at.min(c.text.chars().count());
                        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                        let shown = state.cursor.char_range().map(|r| r.primary.index.0);
                        if shown != Some(at) {
                            state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at))));
                            state.store(ui.ctx(), id);
                        } else if ui.memory(|m| m.has_focus(id)) {
                            c.place = None;
                        }
                        c.selection = (at, at);
                    }
                    // Before the caret is read for the keys the text field applies, so Backspace
                    // after a Tab sees where the Tab left the caret (CodeRabbit on #926).
                    // Keys a code block keeps for itself (#898): Tab and Shift+Tab indent its lines,
                    // Enter starts a line at the same indent, and Ctrl+Enter leaves it for the line after.
                    if let Block::Code { lang, .. } = &block
                        && ui.memory(|m| m.has_focus(id))
                    {
                        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                        let sel = state.cursor.char_range().map_or(c.selection, |r| (r.secondary.index.0, r.primary.index.0));
                        let (text, moved, out_below, later) = ui.input_mut(|input| code_keys(input, &c.text, sel, lang));
                        if !later.is_empty() {
                            hold_code_keys(ui.ctx(), later, out_below.then_some(id));
                        }
                        if text != c.text || moved != sel {
                            let sel = moved;
                            let range = egui::text::CCursorRange::two(egui::text::CCursor::new(sel.0), egui::text::CCursor::new(sel.1));
                            code_keyed |= text != c.text;
                            c.text = text;
                            c.selection = sel;
                            state.cursor.set_char_range(Some(range));
                            state.store(ui.ctx(), id);
                        }
                        if out_below {
                            action = Some(Action::LineAfter(i));
                        }
                    }
                    let pre_key = egui::TextEdit::load_state(ui.ctx(), id).and_then(|st| st.cursor.char_range());
                    // A deletion that moves the caret to zero is not a block join.
                    at_start = pre_key.is_some_and(|r| r.primary.index.0 == 0 && r.secondary.index.0 == 0);
                    let length = c.text.chars().count();
                    at_end = pre_key.is_some_and(|r| r.primary.index.0 == length && r.secondary.index.0 == length);
                    ui.data_mut(|d| d.insert_temp(pre_key_caret_id(), (id, pre_key.map_or(0, |r| r.primary.index.0))));
                    if let Some(range) = pre_key {
                        ui.data_mut(|d| d.insert_temp(pre_key_cursor_id(), (id, range.primary)));
                    }
                    let out = if multiline {
                        // The same box the finished block is drawn in (preview.rs), so the block does not
                        // change its look when the caret arrives in it.
                        // The code's language: its card, header row and colours (issue #898).
                        let language = match &block {
                            Block::Code { lang, .. } => Some(notecraft_formats::markdown::code_lang(lang).1.to_string()),
                            _ => None,
                        };
                        // Copy copies what the box holds when it is drawn; the field below changes it.
                        let source = c.text.clone();
                        let kind = crate::objectview::Kind::of(&block).unwrap_or(crate::objectview::Kind::Math);
                        let numbered = matches!(kind, crate::objectview::Kind::Code { numbered: true, .. } | crate::objectview::Kind::Diagram { numbered: true });
                        let object = crate::objectview::ObjectBox {
                            block: i,
                            kind,
                            text: &source,
                            view: kind.view(true),
                            tokens: t,
                            zoom,
                            rtl: page.is_some_and(notecraft_model::Dir::is_rtl),
                            editable: true,
                        };
                        let shown = object.show(ui, |ui| {
                                let at = (i, c.text.clone(), c.selection);
                                // Long lines wrap or scroll as in the finished block (#898).
                                let wrap_lines = crate::preview::code_wrap(ui.ctx());
                                let code_width = crate::preview::code_wrap_width(ui, &c.text, numbered, wrap_lines, size, ui.available_width());
                                let code_style = crate::preview::CodeStyle::new(ui, t, size, &style_def);
                                let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
                                    let job = match &language {
                                        // The finished block's own layout: colours, line height, left to right.
                                        Some(language) => crate::preview::code_job(ui, language, text.as_str(), t, &code_style, if wrap_lines { wrap } else { code_width }),
                                        None => {
                                            let mut job = egui::text::LayoutJob::simple(
                                                text.as_str().to_string(),
                                                egui::FontId::monospace(size),
                                                ui.visuals().text_color(),
                                                wrap,
                                            );
                                            // As egui's own layouter does: the block's alignment, and spaces typed at a line's end kept.
                                            job.halign = align;
                                            job.keep_trailing_whitespace = true;
                                            job
                                        }
                                    };
                                    ui.fonts_mut(|f| f.layout_job(job))
                                };
                                let numbers = numbered.then(|| {
                                    let job = crate::preview::code_job(ui, language.as_deref().unwrap_or_default(), &c.text, t, &code_style, code_width);
                                    ui.fonts_mut(|f| f.layout_job(job))
                                });
                                note_caret_widget(ui.ctx(), id);
                                steady_blink(ui, (at.0, &at.1, at.2), |ui| {
                                    let mut buffer = GraphemeBuffer(&mut c.text);
                                    let edit = egui::TextEdit::multiline(&mut buffer)
                                        .id(id)
                                        // Tab stays in a code block, which indents with it (#898).
                                        .lock_focus(language.is_some())
                                        .frame(egui::Frame::NONE)
                                        .desired_width(ui.available_width())
                                        // Code reads left to right on any page (#898).
                                        .horizontal_align(if language.is_some() { egui::Align::LEFT } else { align })
                                        .font(egui::FontId::monospace(size))
                                        .layouter(&mut layouter);
                                    // One row at least, not egui's four, and no taller than its lines (a widget's
                                    // least height is more than one line of code), so a short block is as tall
                                    // as when it is read.
                                    if language.is_some() {
                                        // The finished block's number column and code strip, in their places (#898).
                                        ui.horizontal_top(|ui| {
                                            if let Some(numbers) = &numbers {
                                                crate::preview::code_numbers(ui, numbers, t, &code_style);
                                            }
                                            let visible = if wrap_lines { code_width } else { ui.available_width() };
                                            crate::preview::code_body(ui, i, wrap_lines, t, |ui| {
                                                ui.spacing_mut().interact_size.y = 0.0;
                                                edit.desired_width(visible).desired_rows(1).show(ui)
                                            })
                                        })
                                        .inner
                                    } else {
                                        edit.show(ui)
                                    }
                                })
                        });
                        if let Some(edit) = shown.edit {
                            code_edit = Some(edit);
                        }
                        // Escape in a diagram's or an equation's source goes back to the drawing too.
                        let escaped = kind.views().len() > 1 && ui.memory(|m| m.has_focus(id)) && ui.input(|i| i.key_pressed(Key::Escape));
                        back_to_drawing = escaped || shown.switch_to == Some(crate::objectview::View::Drawn);
                        shown.inner
                    } else {
                        if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id)
                            && let Some(range) = state.cursor.char_range()
                        {
                            let at = range.primary.index.0;
                            let arrow = ui.input(|input| {
                                input.events.iter().find_map(|event| match event {
                                    egui::Event::Key { key: Key::ArrowLeft, pressed: true, modifiers, .. }
                                        if !modifiers.shift && !modifiers.command && !modifiers.alt =>
                                    {
                                        Some(false)
                                    }
                                    egui::Event::Key { key: Key::ArrowRight, pressed: true, modifiers, .. }
                                        if !modifiers.shift && !modifiers.command && !modifiers.alt =>
                                    {
                                        Some(true)
                                    }
                                    _ => None,
                                })
                            });
                            if let Some(right) = arrow
                                && let Some(target) = inline_image_arrow_target(&c.text, at, right)
                            {
                                log::debug!(
                                    "inline-image caret navigation: block={} direction={} before={} target={} text_chars={} selection=({}, {}) focus={}",
                                    i,
                                    if right { "right" } else { "left" },
                                    at,
                                    target,
                                    c.text.chars().count(),
                                    range.primary.index.0,
                                    range.secondary.index.0,
                                    true,
                                );
                                state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(target))));
                                state.store(ui.ctx(), id);
                                ui.input_mut(|input| {
                                    input.events.retain(|event| {
                                        !matches!(
                                            event,
                                            egui::Event::Key {
                                                key: Key::ArrowLeft | Key::ArrowRight,
                                                pressed: true,
                                                modifiers,
                                                ..
                                            } if !modifiers.shift && !modifiers.command && !modifiers.alt
                                        )
                                    });
                                });
                            }
                        }
                        // A right click inside the words of a selection: the text box is about to
                        // collapse it, so ask for it back for this frame. The page's menu then acts
                        // on the words (Cut, Copy, Link) where they were.
                        let right_here = ui.input(|input| input.pointer.button_pressed(egui::PointerButton::Secondary))
                            && ui.input(|input| input.pointer.hover_pos()).is_some_and(|p| ui.max_rect().contains(p));
                        if right_here && c.selection.0 != c.selection.1 {
                            log::debug!("right click kept the selection: block={i} selection={:?}", c.selection);
                            let restore = restore_selection_id(ui.ctx());
                            ui.data_mut(|d| d.insert_temp(restore, (i, c.selection.0, c.selection.1)));
                        }
                        let at = (i, c.text.clone(), c.selection);
                        note_caret_widget(ui.ctx(), id);
                        // As tall as its words, as it is when it is read: not egui's least height for a
                        // widget, nor that of a line of its own font, which smaller words do not fill.
                        ui.spacing_mut().interact_size.y = 0.0;
                        let (font, least) = if c.text.is_empty() {
                            let letter = preview::first_letter(ui, continued.as_ref(), &style_def, size, t);
                            let font = letter.job.sections.first().map(|section| section.format.font_id.clone());
                            // A little smaller, for the letter to be what gives the line its height.
                            let font = font.map_or(egui::FontId::proportional(1.0), |font| egui::FontId::new(font.size * 0.9, font.family));
                            (font, letter.size().y.max(floor))
                        } else {
                            // The key that deletes its last letter is read as the box is drawn. The line keeps
                            // its height in that frame, or the lines below it jump up and back.
                            let (a, b) = (c.selection.0.min(c.selection.1), c.selection.0.max(c.selection.1));
                            let count = c.text.chars().count();
                            let last = count == 1 || (a == 0 && b == count);
                            (egui::FontId::proportional(1.0), if last { source } else { 0.0 })
                        };
                        steady_blink(ui, (at.0, &at.1, at.2), |ui| {
                            egui::TextEdit::singleline(&mut GraphemeBuffer(&mut c.text))
                                .id(id)
                                .frame(egui::Frame::NONE)
                                .font(font)
                                .min_size(vec2(0.0, least))
                                .desired_width(ui.available_width())
                                .horizontal_align(align)
                                .layouter(&mut layouter)
                                .show(ui)
                        })
                    };
                    // The text box is named for the block it writes in, so tests and screen
                    // readers can find it.
                    out.response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextInput, true, format!("Block {}", i + 1)));
                    #[cfg(feature = "voice")]
                    remember_caret_anchor(ui, &out, c);
                    let mut cursor_range = out.cursor_range;
                    // Issue #540: a web address that a space has just followed becomes a link.
                    // The caret is where the text box has it now, not where it was before the key.
                    if out.response.changed()
                        && let Some(r) = cursor_range
                    {
                        c.selection = (r.primary.index.0, r.secondary.index.0);
                    }
                    if out.response.changed() && autolink_typed(c, &block) {
                        ui.ctx().request_repaint();
                    }
                    let (left, right, shift) = ui.input(|input| {
                        let mut left = false;
                        let mut right = false;
                        let mut shift = false;
                        for event in &input.events {
                            if let egui::Event::Key { key, pressed: true, modifiers, .. } = event {
                                if *key == Key::ArrowLeft {
                                    left = true;
                                    shift |= modifiers.shift;
                                } else if *key == Key::ArrowRight {
                                    right = true;
                                    shift |= modifiers.shift;
                                }
                            }
                        }
                        (left, right, shift)
                    });
                    if !shift
                        && let Some(range) = cursor_range
                        && let Some(at) = if right {
                            inline_image_navigation_edge(&c.text, range, true)
                        } else if left {
                            inline_image_navigation_edge(&c.text, range, false)
                        } else {
                            None
                        }
                        && let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id)
                    {
                        let cursor = egui::text::CCursor::new(at);
                        log::debug!(
                            "inline-image caret selection correction: block={} direction={} before=({}, {}) after={} text_chars={} focus={}",
                            i,
                            if right { "right" } else { "left" },
                            range.primary.index.0,
                            range.secondary.index.0,
                            at,
                            c.text.chars().count(),
                            true,
                        );
                        cursor_range = Some(egui::text::CCursorRange::one(cursor));
                        state.cursor.set_char_range(cursor_range);
                        state.store(ui.ctx(), id);
                    }
                    if let Some(range) = cursor_range {
                        input_caret = Some(out.galley.pos_from_cursor(range.primary).translate(out.galley_pos.to_vec2()));
                    }
                    drawn_words = Some((out.galley.clone(), out.galley_pos));
                    if let Some(r) = cursor_range {
                        selection = Some((r.primary.index.0, r.secondary.index.0));
                    }
                    out.response
                })
                .inner
            };
            let resp = if quote { preview::beside_quote_bar(ui, t, line) } else { line(ui) };
            if resp.has_focus()
                && crate::input_language::is_rtl()
                && let Some(caret) = input_caret
            {
                paint_rtl_input_marker(ui, caret);
            }
            if let Some(sel) = selection {
                c.selection = sel;
            }
            // Ctrl+click (Cmd on a Mac) on a link while writing in the block follows it; a
            // plain click only moves the caret, which is how Word and OneNote do it.
            if resp.clicked()
                && ui.input(|i| i.modifiers.command)
                && !matches!(block, Block::Code { .. } | Block::MathBlock(_, _))
                && let Some((a, _)) = selection
                && let Some((_, _, _, href)) = c.inline.as_ref().and_then(|inline| inline_edit::link_span(inline.spans(), a))
            {
                changed.link = Some(href);
            }
            if let Some(done) = ticked {
                action = Some(Action::SetTask(i, done));
            }
            if c.focus {
                resp.request_focus();
                c.focus = false;
                // The caret goes where the click was, not to the start of the block.
                if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                    let at = c.place.take().unwrap_or_else(|| c.text.chars().count()).min(c.text.chars().count());
                    state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at))));
                    state.store(ui.ctx(), id);
                    c.selection = (at, at);
                }
            }
            // Restore after focus placement, which otherwise collapses the selected range.
            let restore_id = restore_selection_id(ui.ctx());
            let wanted = ui.data(|d| d.get_temp::<(usize, usize, usize)>(restore_id));
            if let Some((block_at, primary, secondary)) = wanted
                && block_at == i
            {
                if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id) {
                    let len = c.text.chars().count();
                    let (at, anchor) = (primary.min(len), secondary.min(len));
                    state.cursor.set_char_range(Some(egui::text::CCursorRange {
                        primary: egui::text::CCursor::new(at),
                        secondary: egui::text::CCursor::new(anchor),
                        h_pos: None,
                    }));
                    state.store(ui.ctx(), id);
                    c.selection = (at, anchor);
                }
                let restore_id = restore_selection_id(ui.ctx());
                ui.data_mut(|d| d.remove::<(usize, usize, usize)>(restore_id));
            }
            // A drag that began on a finished paragraph belongs to its old widget. Once
            // the caret makes it editable, carry the same gesture into the new text box.
            // Stop at the box edge; the page owns the selection across blocks.
            let carried_anchor = carried_drag_anchor_id(ui.ctx());
            let carried_anchor = ui.data(|d| d.get_temp::<(usize, usize)>(carried_anchor));
            if let Some((block_at, anchor)) = carried_anchor
                && block_at == i
                && let Some(open) = across.as_mut().filter(|open| open.from.0 == i && open.inside_one_block())
                && drag_began_in(ui, resp.rect).is_some()
                && let Some(p) = ui.ctx().pointer_latest_pos().filter(|p| resp.rect.contains(*p))
                && let Some((galley, pos)) = &drawn_words
                && let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id)
            {
                let at = galley.cursor_from_pos(p - *pos).index.0;
                let anchor = anchor.min(c.text.chars().count());
                state.cursor.set_char_range(Some(egui::text::CCursorRange {
                    primary: egui::text::CCursor::new(at),
                    secondary: egui::text::CCursor::new(anchor),
                    h_pos: None,
                }));
                state.store(ui.ctx(), id);
                if c.selection != (at, anchor) {
                    c.selection = (at, anchor);
                    ui.ctx().request_repaint();
                }
                open.to = (i, byte_of_caret(&block, at));
            }
            // Brought into view when the keyboard has just sent the caret here from afar: the
            // caret's own line, which in a long block is not the block's middle.
            // Measured from where the caret is now, after the arrival and any selection put back
            // above have moved it.
            let reveal = reveal_caret_id(ui.ctx());
            if ui.data_mut(|d| d.remove_temp::<bool>(reveal)).unwrap_or(false) {
                match &drawn_words {
                    Some((galley, at)) => {
                        let line = galley.pos_from_cursor(egui::text::CCursor::new(c.selection.0)).translate(at.to_vec2());
                        ui.scroll_to_rect(line.expand2(vec2(0.0, 24.0)), Some(egui::Align::Center));
                    }
                    None => resp.scroll_to_me(Some(egui::Align::Center)),
                }
            }
            if let Some(edit) = code_edit {
                action = code_edit_action(ui, i, edit);
            }
            if back_to_drawing {
                action = Some(Action::Leave);
            }
            if resp.changed() || code_keyed {
                // What was typed goes into the block at once, so the page and the file
                // follow the caret without waiting for it to leave the block.
                if let Some(b) = blocks.get_mut(i) {
                    c.write(b);
                }
                changed.blocks = true;
            }
            let (enter, backspace, tab, shift, escape, up, down, right, left, delete) = ui.input(|i| {
                (
                    i.key_pressed(Key::Enter),
                    i.key_pressed(Key::Backspace),
                    i.key_pressed(Key::Tab),
                    i.modifiers.shift,
                    i.key_pressed(Key::Escape),
                    i.key_pressed(Key::ArrowUp),
                    i.key_pressed(Key::ArrowDown),
                    i.key_pressed(Key::ArrowRight),
                    i.key_pressed(Key::ArrowLeft),
                    i.key_pressed(Key::Delete) && !i.modifiers.shift,
                )
            });
            let multiline = matches!(block, Block::Code { .. } | Block::MathBlock(_, _));
            if up || down || left || right || enter || backspace || escape {
                log::debug!(
                    "caret keys: block={i} kind={} multiline={multiline} focus={} up={up} down={down} left={left} right={right} enter={enter} backspace={backspace} escape={escape}",
                    block_kind(&block),
                    resp.has_focus(),
                );
            }
            if resp.has_focus() || resp.lost_focus() {
                // Issue #1000: a key that moved the focus to another widget (a ribbon button, say)
                // is not this block's Enter. The block only splits when it still holds the focus or
                // no other widget has taken it.
                let other_has_focus = ui.ctx().memory(|m| m.focused()).is_some_and(|f| f != resp.id);
                if enter && !multiline && !other_has_focus {
                    action = Some(Action::Split(i));
                } else if backspace && (at_start || (range.len() == 1 && c.text.is_empty())) {
                    // An emptied one-block box still goes away, as before. A nonempty block
                    // whose caret just moved to zero should not join its neighbor.
                    action = Some(Action::JoinBack(i));
                } else if delete && at_end && !resp.changed() && !multiline && range.contains(&(i + 1)) {
                    action = Some(Action::JoinNext(i));
                } else if tab && !multiline {
                    action = Some(Action::Indent(i, !shift));
                } else if escape {
                    action = Some(Action::Leave);
                } else if up && caret_on_edge_row(&c.text, caret_cursor(ui.ctx(), id), drawn_words.as_ref().filter(|_| multiline), false) {
                    if let Some(image) = previous_whole_block_image(blocks, i, shown_title) {
                        changed.select_object = Some((image, "image".to_string()));
                    } else {
                        action = adjacent_writable(blocks, i, false, shown_title).map(|to| go_into(blocks, to, false, cols));
                    }
                } else if down && (!multiline || caret_on_edge_row(&c.text, caret_cursor(ui.ctx(), id), drawn_words.as_ref(), true)) {
                    if let Some(image) = next_whole_block_image(blocks, i, shown_title) {
                        changed.select_object = Some((image, "image".to_string()));
                    } else {
                        action = adjacent_writable(blocks, i, true, shown_title).map(|to| go_into(blocks, to, true, cols));
                        // Code at the end of the page: Down goes on to a new line after it (#898).
                        if action.is_none() && matches!(block, Block::Code { .. }) {
                            action = Some(Action::LineAfter(i));
                        }
                    }
                } else if multiline && left && selection.is_some_and(|(a, b)| a == 0 && b == 0) {
                    action = adjacent_writable(blocks, i, false, shown_title).map(|to| go_into(blocks, to, false, cols));
                } else if right {
                    let at_end = selection.is_some_and(|(a, b)| a == b && a == c.text.chars().count());
                    let boundary = ui.data(|data| data.get_temp::<(usize, usize)>(image_boundary_id()));
                    if boundary.is_some_and(|(before, _)| before == i) {
                        if let Some((_, image)) = boundary {
                            changed.select_object = Some((image, "image".to_string()));
                            ui.data_mut(|data| data.remove::<(usize, usize)>(image_boundary_id()));
                        }
                    } else if at_end && let Some(image) = next_whole_block_image(blocks, i, shown_title) {
                        ui.data_mut(|data| data.insert_temp(image_boundary_id(), (i, image)));
                    }
                } else if left {
                    let boundary = ui.data(|data| data.get_temp::<(usize, usize)>(image_boundary_id()));
                    if boundary.is_some_and(|(before, _)| before == i) {
                        ui.data_mut(|data| data.remove::<(usize, usize)>(image_boundary_id()));
                    }
                }
            }
            // A finished block is drawn in a scope, which leaves the item spacing after its words (or
            // a code block's card) inside it as well as after it; the text field here leaves it once,
            // so it is left again and the lines below do not move up when the caret arrives (#846,
            // #898). A list item ends with its row, so it has none inside.
            if !matches!(block, Block::Item { .. } | Block::MathBlock(..)) {
                ui.add_space(ui.spacing().item_spacing.y);
            }
            note_stamp(ui, blocks, i, top);
            ui.add_space(below);
            room_below(ui, &block, zoom);
            paragraph_header_below(ui, page_dir, blocks, i, &mut changed, zoom);
        } else {
            // A finished block. Clicking it puts the caret in it, under the pointer, and a
            // to-do box on it can be ticked without putting the caret anywhere.
            // The date under the title is drawn as a stamp: grey and quiet, the way
            // OneNote shows it, rather than as another paragraph of the page.
            let stamp = is_page_stamp(blocks, i);
            let lit: Vec<(usize, usize, bool)> = found
                .as_ref()
                .map(|f| {
                    f.found
                        .iter()
                        .enumerate()
                        .filter(|(_, (b, _, _))| *b == i)
                        .filter_map(|(k, &(_, a, b))| {
                            drawn_covering(&block, byte_of_caret(&block, a), byte_of_caret(&block, b)).map(|(x, y)| (x, y, f.current == Some(k)))
                        })
                        .collect()
                })
                .unwrap_or_default();
            let _lit = preview::light_found(lit);
            let wrong: Vec<(usize, usize)> = spelt
                .as_ref()
                .map(|m| {
                    m.words
                        .iter()
                        .filter(|(b, _, _)| *b == i)
                        .filter_map(|&(_, a, b)| drawn_covering(&block, byte_of_caret(&block, a), byte_of_caret(&block, b)))
                        .collect()
                })
                .unwrap_or_default();
            let _wrong = preview::mark_misspelled(wrong);
            let display_stamp =
                (stamp && found.is_none() && across.is_none()).then(|| crate::date_formats::display_block(ui.ctx(), &block)).flatten();
            let out = ui
                .scope(|ui| {
                    if stamp {
                        ui.style_mut().visuals.override_text_color = Some(t.muted);
                    }
                    preview::show_block_zoomed(
                        ui,
                        display_stamp.as_ref().unwrap_or(&block),
                        i,
                        page_dir,
                        t,
                        true,
                        page,
                        justified.mark_of(i),
                        across
                            .filter(|a| !a.inside_one_block())
                            .and_then(|a| a.covering(i, block_text(&block).len()))
                            .and_then(|(a, b)| drawn_covering(&block, a, b)),
                        ui.make_persistent_id(("page-block", i)),
                        zoom,
                    )
                })
                .inner;
            let resp = out.response;
            // The current place found is brought into view once, when it becomes current.
            if found.as_ref().is_some_and(|f| f.reveal == Some(i)) {
                ui.scroll_to_rect(resp.rect, Some(egui::Align::Center));
                let id = find_marks_id(ui.ctx());
                ui.data_mut(|d| d.get_temp_mut_or_default::<FindMarks>(id).reveal = None);
            }
            log::trace!(
                "page block rendered: block={} stamp={} kind={} rect=({:.1},{:.1})-({:.1},{:.1}) size=({:.1}x{:.1})",
                i,
                stamp,
                block_kind(&block),
                resp.rect.min.x,
                resp.rect.min.y,
                resp.rect.max.x,
                resp.rect.max.y,
                resp.rect.width(),
                resp.rect.height()
            );
            // Custom stamps are a display-only summary of editable portable text. Some
            // fields can be omitted or reordered, so enter editing at the original end
            // rather than guessing a character from the unformatted layout.
            let [pointer, press] = ui.input(|i| [i.pointer.interact_pos(), i.pointer.press_origin()]);
            // Images occupy a separate editor slot. Keep their existing mapping;
            // ordinary words have the same indices in the painter and editor.
            let words_at = |p| {
                let words = out.words.as_ref().filter(|_| display_stamp.is_none() && !contains_inline_image(&block))?;
                if Some(p) == pointer {
                    words.character
                } else if Some(p) == press {
                    words.anchor
                } else {
                    None
                }
            };
            let edit_at = |ui: &mut Ui, p| {
                if display_stamp.is_some() {
                    text_for_caret(blocks, i).chars().count()
                } else {
                    words_at(p).unwrap_or_else(|| char_under(ui, &block, &resp, p, t, page, zoom))
                }
            };
            let link_at = |ui: &Ui, p| {
                if let Some(at) = words_at(p) {
                    let edit = InlineEdit::new(&block, true);
                    inline_edit::link_span(edit.spans(), at).map(|(_, _, _, href)| href)
                } else {
                    link_under(ui, &block, &resp, p, t, page, zoom)
                }
            };
            // Dragging across words is how a reader selects them, and until now a drag that
            // began on a paragraph the caret was not already in did nothing at all: the
            // block answered a click and nothing answered a press that moved. So the caret
            // never arrived, no selection was made, and the page looked inert under the
            // pointer. The drag is read from the pointer itself rather than by sensing it
            // on a widget: a second `interact` over the same rectangle takes the pointer
            // from the one underneath whatever it is asked to sense, and five tests about
            // following a link said so twice. So the caret lands where the press fell, and
            // `write_rtl` carries the same drag on from the same reading.
            if allow_text_drag
                && is_writable(&block)
                && out.task_set.is_none()
                && let Some(p) = drag_began_in(ui, resp.rect)
            {
                let at = edit_at(ui, p);
                if across.is_none() {
                    *across = Some(Across { from: (i, byte_of_caret(&block, at)), to: (i, byte_of_caret(&block, at)) });
                    if !needs_our_caret(&text_for_caret(blocks, i)) {
                        let anchor = carried_drag_anchor_id(ui.ctx());
                        ui.data_mut(|data| data.insert_temp(anchor, (i, at)));
                        if let Some(end) = ui.ctx().pointer_latest_pos().filter(|p| resp.rect.contains(*p)) {
                            let end = edit_at(ui, end);
                            let restore = restore_selection_id(ui.ctx());
                            ui.data_mut(|data| data.insert_temp(restore, (i, end, at)));
                        }
                    }
                }
                action = Some(Action::MoveTo(i, Some(at)));
            }
            // The drag has reached this block from another one.
            if allow_text_drag
                && is_writable(&block)
                && dragging(ui)
                && let Some(p) = ui.ctx().pointer_latest_pos()
                && resp.rect.contains(p)
            {
                let at = byte_of_caret(&block, edit_at(ui, p));
                match across.as_mut() {
                    // Already open: this is where it reaches now, the block it began in
                    // included, so dragging back the way it came shortens it again.
                    Some(open) => open.to = (i, at),
                    // Not open yet, so the drag began inside the block the caret is in -
                    // a text box, which handles its own selection and knows nothing of the
                    // page. It has now left that block, so the selection becomes the page's
                    // and keeps the anchor the text box was holding.
                    None => {
                        if let Some(c) = caret.as_ref().filter(|c| c.block != i)
                            && let Some(anchor_block) = blocks.get(c.block)
                        {
                            *across = Some(Across { from: (c.block, byte_of_caret(anchor_block, c.selection.1)), to: (i, at) });
                        }
                    }
                }
            }
            // Over a link the pointer is a hand, as in a browser: a click follows the link.
            if resp.hovered()
                && is_writable(&block)
                && !contains_inline_image(&block)
                && let Some(p) = resp.hover_pos()
                && link_at(ui, p).is_some()
            {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if let Some(done) = out.task_set {
                action = Some(Action::SetTask(i, done));
            } else if let Some(edit) = out.code_edit.clone() {
                action = code_edit_action(ui, i, edit);
            } else if out.open_source || (!out.header_hit && resp.double_clicked() && opens_source_on_double_click(&block)) {
                // The switch, or a double-click on the drawing: the caret goes in, which shows the
                // diagram's or the equation's source to change.
                action = Some(Action::MoveTo(i, None));
            } else if out.header_hit {
                // The chip or Copy took the press; the caret stays where it was.
            } else if (resp.clicked() || resp.double_clicked()) && is_writable(&block) && !opens_source_on_double_click(&block) {
                // A click on a link follows it; anywhere else it puts the caret there. A diagram or
                // an equation is shown as its drawing: a click picks it, as a picture is picked, and
                // its source opens from the switch or a double-click.
                let link = (!contains_inline_image(&block)).then(|| resp.interact_pointer_pos().and_then(|p| link_at(ui, p))).flatten();
                match link {
                    Some(href) => changed.link = Some(href),
                    None => {
                        let at = resp.interact_pointer_pos().map(|p| edit_at(ui, p));
                        action = Some(Action::MoveTo(i, at));
                    }
                }
            }
            if resp.hovered() && is_writable(&block) {
                let over_link = resp.hover_pos().and_then(|p| link_at(ui, p)).is_some();
                ui.ctx().set_cursor_icon(if over_link { egui::CursorIcon::PointingHand } else { egui::CursorIcon::Text });
            }
            note_stamp(ui, blocks, i, top);
            paragraph_header_below(ui, page_dir, blocks, i, &mut changed, zoom);
        }
    }
    // The last block may have been written in or been a table, which never ask for the least
    // line height left for them; nothing drawn after this is to find it.
    preview::clear_room(ui.ctx());
    if let Some(a) = action {
        spend_arrow(ui, &a);
        apply_keeping_widths(a, blocks, caret, &mut changed, cols, justified);
    }
    changed
}

/// Find on this page (issue #526): every place on the page the words are, as (block, start,
/// end) in the characters the caret counts, which of them is the current one, and the block
/// to bring into view once. The window sets it while the find bar is open.
#[derive(Clone, Debug, Default)]
pub struct FindMarks {
    pub found: Vec<(usize, usize, usize)>,
    pub current: Option<usize>,
    pub reveal: Option<usize>,
    /// The table cell to bring into view, when the place to reveal is in one.
    pub reveal_cell: Option<(usize, usize)>,
}

/// The words spelt wrong on the page (issue #276), as (block, start, end) in the characters the
/// caret counts, for the page to underline. The window sets it while the spelling pane is open.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SpellMarks {
    pub words: Vec<(usize, usize, usize)>,
}

/// Where a window keeps [`SpellMarks`] for its page: one place per window.
pub fn spell_marks_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("page-spell-marks", ctx.viewport_id()))
}

/// Where a window keeps [`FindMarks`] for its page to draw: one place per window, so a find in
/// one note window lights nothing in another.
pub fn find_marks_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("page-find-marks", ctx.viewport_id()))
}

/// A selection that runs across more than one block: where the drag began and where it has
/// reached, each a block and a byte in that block's own words.
///
/// A caret belongs to one block, which is why this is kept beside it rather than inside it.
/// While a selection like this is open no block is a text box: the whole page is drawn as
/// finished words with the bands painted behind them, and the keys that act on a selection
/// act on the whole of it. That is how OneNote and Word behave, and until 2026-10-19 a drag
/// here simply stopped at the end of the paragraph it began in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Across {
    pub from: (usize, usize),
    pub to: (usize, usize),
}

impl Across {
    /// The two ends in page order, first then last.
    pub fn ends(&self) -> ((usize, usize), (usize, usize)) {
        if self.from <= self.to { (self.from, self.to) } else { (self.to, self.from) }
    }

    /// The blocks it touches, in page order.
    pub fn blocks(&self) -> std::ops::RangeInclusive<usize> {
        let (a, b) = self.ends();
        a.0..=b.0
    }

    /// True while both ends are in the same block, which is the ordinary selection a text
    /// box handles by itself.
    pub fn inside_one_block(&self) -> bool {
        self.from.0 == self.to.0
    }

    /// What of block `at` is covered, in bytes of that block's words. `whole` is how long
    /// those words are, for the blocks the selection runs through completely.
    pub fn covering(&self, at: usize, whole: usize) -> Option<(usize, usize)> {
        let (a, b) = self.ends();
        if at < a.0 || at > b.0 {
            return None;
        }
        let start = if at == a.0 { a.1.min(whole) } else { 0 };
        let end = if at == b.0 { b.1.min(whole) } else { whole };
        (start < end).then_some((start, end))
    }
}

/// Accept one run of paragraphs or sibling list items. A selection ending at
/// byte zero of the following line does not include that line.
pub(crate) fn sortable_lines(blocks: &[Block], selection: Across) -> Option<std::ops::Range<usize>> {
    let ((start, _), (last, offset)) = selection.ends();
    // A caret before the first visible character can already be past a
    // tag or the opening formatting marks in the serialized text.
    let visible_start = byte_of_caret(blocks.get(last)?, 0);
    let end = last.checked_add(usize::from(offset > visible_start))?;
    let lines = blocks.get(start..end)?;
    if lines.len() < 2 {
        return None;
    }
    let kind = |b: &Block| match b {
        Block::Paragraph(..) => Some(None),
        Block::Item { ordered, depth, task, .. } => Some(Some((*ordered, task.is_some(), *depth))),
        _ => None,
    };
    let first = kind(lines.first()?)?;
    if lines.iter().any(|b| kind(b) != Some(first)) {
        return None;
    }
    // Never detach an unselected child from its parent.
    if let (Some((_, _, depth)), Some(Block::Item { depth: next, .. })) = (first, blocks.get(end))
        && *next > depth
    {
        return None;
    }
    Some(start..end)
}

/// Include the line break when the last item has no visible words. Across
/// clamps to the actual byte length for text operations, while a zero offset
/// would mean the selection stopped before the item.
pub(crate) fn selected_line_end(block: &Block) -> usize {
    block_text(block).len().max(byte_of_caret(block, 0) + 1)
}

/// Sort by visible words, keeping equal keys stable and list numbers in their
/// original slots. Return the destination of each old index for layout marks.
pub(crate) fn sort_lines(lines: &mut [Block], descending: bool) -> Vec<usize> {
    let mut keys: Vec<_> = lines.iter().enumerate().map(|(i, b)| (i, SortKey::Words(caret_text(b).trim().to_lowercase()))).collect();
    keys.sort_by(|a, b| a.1.compare(&b.1, descending));
    let mut moved = vec![0; lines.len()];
    for (new, (old, _)) in keys.into_iter().enumerate() {
        moved[old] = new;
    }
    let mut destinations = moved.clone();
    for i in 0..lines.len() {
        while destinations[i] != i {
            let j = destinations[i];
            lines.swap(i, j);
            if let Ok([Block::Item { number: a, .. }, Block::Item { number: b, .. }]) = lines.get_disjoint_mut([i, j]) {
                std::mem::swap(a, b);
            }
            destinations.swap(i, j);
        }
    }
    moved
}

/// The words a selection across blocks covers, a paragraph to a line.
///
/// A blank line between them, which is what the page itself puts between paragraphs, so
/// what is copied out pastes back as the same paragraphs.
pub fn span_text(blocks: &[Block], across: Across) -> String {
    across
        .blocks()
        .filter_map(|i| {
            let whole = blocks.get(i).map(block_text)?;
            let (a, b) = across.covering(i, whole.len())?;
            Some(whole.get(a..b)?.to_string())
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// A multi-block clipboard fragment without reparsing literal editor text as markup.
/// Across positions are UTF-8 byte boundaries, while InlineEdit uses character offsets.
pub fn copied_span(blocks: &[Block], across: Across) -> Option<Vec<Block>> {
    let mut result = Vec::new();
    for index in across.blocks() {
        let block = blocks.get(index)?;
        let text = block_text(block);
        let Some((a, b)) = across.covering(index, text.len()) else {
            // A line left empty between the others is picked with them (issue #1370).
            let ((first, _), (last, _)) = across.ends();
            if (first + 1..last).contains(&index) && matches!(block, Block::Paragraph(spans, _) if spans.iter().all(|s| s.text.is_empty())) {
                result.push(Block::Paragraph(Vec::new(), Vec::new()));
            }
            continue;
        };
        let picked = text.get(a..b)?;
        let fragment = match block {
            Block::Code { lang, .. } => Block::Code { lang: lang.clone(), text: picked.to_owned(), emoji: Vec::new() },
            Block::MathBlock(_, _) => Block::MathBlock(picked.to_owned(), Vec::new()),
            _ => {
                // The covering bytes are serialized-source offsets; the spans' selection is
                // in visible characters.
                let a = text.get(..a)?.chars().count();
                let b = text.get(..b)?.chars().count();
                let edit = InlineEdit::new(block, false);
                let prefix = text.chars().count() - Tag::split(&text).1.chars().count();
                let range = edit.visible_pos_of_source(a).saturating_sub(prefix)..edit.visible_pos_of_source(b).saturating_sub(prefix);
                let spans = edit.slice(range).spans().to_vec();
                match block {
                    // A list line keeps its mark: a to-do box, a number or a bullet (#1107).
                    Block::Item { ordered, number, task, depth, style, .. } => {
                        Block::Item { ordered: *ordered, number: *number, task: *task, depth: *depth, spans, emoji: Vec::new(), style: style.clone() }
                    }
                    _ => Block::Paragraph(spans, Vec::new()),
                }
            }
        };
        result.push(fragment);
    }
    // Sub-lines copied without their parent start at the margin, as a saved page reads them back.
    let mut above: Vec<usize> = Vec::new();
    for block in &mut result {
        let Block::Item { depth, .. } = block else {
            above.clear();
            continue;
        };
        while above.last().is_some_and(|&top| top >= *depth) {
            above.pop();
        }
        above.push(*depth);
        *depth = above.len() - 1;
    }
    // Words from a single line paste into the line at the caret, so they carry no mark.
    if let [Block::Item { spans, .. }] = result.as_slice() {
        let spans = spans.clone();
        result = vec![Block::Paragraph(spans, Vec::new())];
    }
    (!result.is_empty()).then_some(result)
}

/// Takes out everything a selection across blocks covers and joins what is left.
///
/// What is left of the first block and what is left of the last become one paragraph, the
/// blocks between them go, and the caret lands where the two halves meet - which is what
/// deleting a selection does in every editor. Returns the block the caret belongs in and
/// the character it belongs at.
pub fn delete_span(blocks: &mut Vec<Block>, across: Across) -> (usize, usize) {
    let ((first, from), (last, to)) = across.ends();
    let head = blocks.get(first).map(block_text).unwrap_or_default();
    let tail = blocks.get(last).map(block_text).unwrap_or_default();
    let kept_tail = tail.get(to.min(tail.len())..).unwrap_or("").to_string();
    // The cuts arrive as bytes of the serialized source; the caret's text is the visible
    // projection, so they are carried across the spans' own mapping, less the tag marker.
    let visible_cut = |block: Option<&Block>, text: &str, source_chars: usize| {
        let Some(block) = block else { return 0 };
        let prefix = text.chars().count() - Tag::split(text).1.chars().count();
        InlineEdit::new(block, false).visible_pos_of_source(source_chars).saturating_sub(prefix)
    };
    let at = visible_cut(blocks.get(first), &head, chars_of(&head, from.min(head.len())));
    let tail_start = visible_cut(blocks.get(last), &tail, tail.chars().count().saturating_sub(kept_tail.chars().count()));
    let mut kept = blocks.get(first).map(|b| InlineEdit::new(b, true)).unwrap_or_default().slice(0..at);
    let end = blocks.get(last).map(|b| InlineEdit::new(b, true)).unwrap_or_default();
    kept.join(end.slice(tail_start..end.text().chars().count()));
    if let Some(b) = blocks.get_mut(first) {
        let text = kept.text().to_owned();
        kept.write(b, &text);
    }
    if last > first {
        let end = last.min(blocks.len().saturating_sub(1));
        blocks.drain(first + 1..=end);
    }
    renumber(blocks);
    (first, at)
}

/// `covering`'s bytes of `block_text` as bytes of the block's drawn words, which is what
/// the preview's selection bands measure in: the drawn line is the visible text minus the
/// tag marker, and neither shows an image or an equation's dollars.
fn drawn_covering(block: &Block, a: usize, b: usize) -> Option<(usize, usize)> {
    let spans = spans_of(block)?;
    if spans.iter().any(|s| s.math || s.image.is_some()) {
        return None;
    }
    let whole = block_text(block);
    let range = chars_of(&whole, a)..chars_of(&whole, b);
    let edit = InlineEdit::new(block, false);
    let (v0, v1) = (edit.visible_pos_of_source(range.start), edit.visible_pos_of_source(range.end));
    // The drawn words are the spans' text without the tag marker, which the preview strips.
    let stripped = preview::tagged(spans).map(|(_, stripped)| stripped).unwrap_or_else(|| spans.to_vec());
    let drawn: String = stripped.iter().map(|s| s.text.as_str()).collect();
    let tag = whole.chars().count() - Tag::split(&whole).1.chars().count();
    let byte_at = |at: usize| {
        let at = at.saturating_sub(tag).min(drawn.chars().count());
        drawn.char_indices().nth(at).map(|(byte, _)| byte).unwrap_or(drawn.len())
    };
    Some((byte_at(v0), byte_at(v1)))
}

/// Byte offset in `block_text` of caret-text character `at`.
///
/// The caret's text is the visible projection: it drops the tag marker and writes an inline
/// image as one character, while `block_text` keeps the marker and the image's markup; the
/// spans know where each visible character sits in the serialized source.
fn byte_of_caret(block: &Block, at: usize) -> usize {
    let whole = block_text(block);
    let prefix = whole.chars().count() - Tag::split(&whole).1.chars().count();
    let edit = InlineEdit::new(block, true);
    let pos = prefix + edit.source_pos_of_visible(at);
    byte_of_char(&whole, pos.min(whole.chars().count()))
}

/// The byte offset of the `at`-th character of `text`, or its end.
fn byte_of_char(text: &str, at: usize) -> usize {
    text.char_indices().nth(at).map(|(byte, _)| byte).unwrap_or(text.len())
}

/// An inline format over a selection that runs across blocks: every covered block's
/// covered words take it, the way the marks do when a whole box is picked. A block that
/// holds no spans - a table, a picture, code, an equation - is left alone.
///
/// Returns the selection with its ends remapped, because formatting can change how long a
/// block's editable text is; `None` when nothing formattable was covered. The covered
/// words themselves never change, so the same words stay selected.
pub fn format_across(blocks: &mut [Block], across: Across, format: InlineFormat) -> Option<Across> {
    if across.inside_one_block() {
        return None;
    }
    let (first, last) = across.ends();
    let mut changed = false;
    // Where each edge of the selection lands in the text its block has afterwards, so the
    // stored byte offsets still point at the same words.
    let mut start_byte = None;
    let mut end_byte = None;
    for index in across.blocks() {
        let Some(block) = blocks.get(index) else { continue };
        if spans_of(block).is_none() {
            continue;
        }
        let whole = block_text(block);
        let Some((a, b)) = across.covering(index, whole.len()) else { continue };
        let (Some(a), Some(b)) = (whole.get(..a), whole.get(..b)) else { continue };
        // `covered` is counted in the serialized source; the caret's text is the visible
        // projection, so the range is carried across the spans' own mapping. The tag
        // marker's characters come off the front: it is not words and must not be formatted.
        let (a, b) = (a.chars().count(), b.chars().count());
        let full = InlineEdit::new(block, false);
        let prefix = whole.chars().count() - Tag::split(&whole).1.chars().count();
        let range = (full.visible_pos_of_source(a).saturating_sub(prefix), full.visible_pos_of_source(b).saturating_sub(prefix));
        let mut edit = InlineEdit::new(block, true);
        let text = edit.text().to_owned();
        let Some((formatted, selection)) = edit.format(&text, range, format.clone()) else { continue };
        let Some(block) = blocks.get_mut(index) else { continue };
        edit.write(block, &formatted);
        changed = true;
        if (index == first.0 || index == last.0)
            && let Some(block) = blocks.get(index)
        {
            // Formatting leaves the visible words where they were; the byte offsets are
            // found again through the same visible-to-source map the caret uses.
            if index == first.0 {
                start_byte = Some(byte_of_caret(block, selection.0.min(selection.1)));
            }
            if index == last.0 {
                end_byte = Some(byte_of_caret(block, selection.0.max(selection.1)));
            }
        }
    }
    if !changed {
        return None;
    }
    let mut next = across;
    // The drag may have run upwards, so `from` is not always the first block in the page.
    if let Some(byte) = start_byte {
        if next.from.0 == first.0 { next.from.1 = byte } else { next.to.1 = byte }
    }
    if let Some(byte) = end_byte {
        if next.from.0 == last.0 { next.from.1 = byte } else { next.to.1 = byte }
    }
    Some(next)
}

/// Where a drag began, when it began inside `rect` and is still going.
///
/// Read from the pointer rather than from a widget on purpose. A drag across words starts
/// on a block that is still finished text and ends in the text box that block turns into,
/// so no one widget sees the whole of it; and a widget laid over the words to watch for it
/// takes the pointer away from the words themselves, links included. The pointer knows
/// where it was pressed and whether it has moved since, which is all either end needs.
fn dragging(ui: &Ui) -> bool {
    ui.input(|i| i.pointer.is_decidedly_dragging())
}

fn drag_began_in(ui: &Ui, rect: egui::Rect) -> Option<egui::Pos2> {
    ui.input(|i| i.pointer.press_origin().filter(|p| rect.contains(*p) && i.pointer.is_decidedly_dragging()))
}

/// What a key or a click asked for.
enum Action {
    Move(usize),
    /// Down into a block: the caret goes to the start of its first line.
    MoveStart(usize),
    /// Put the caret in a block at a character, from a click.
    MoveTo(usize, Option<usize>),
    /// Tick or clear the to-do box on a line.
    SetTask(usize, bool),
    Split(usize),
    JoinBack(usize),
    /// Delete at the end of a line: the next line joins this one (issue #1051).
    JoinNext(usize),
    Indent(usize, bool),
    /// A clipboard paste that is more than a line: a table, or several paragraphs.
    Paste(usize, Vec<Block>),
    Leave,
    ClickBelow,
    /// Put the caret in a cell of a table.
    EnterCell(usize, (usize, usize)),
    /// Put the caret in a cell of a table from an arrow key: at the end of its words or, when
    /// false, at their start (issue #1337).
    ArriveInCell(usize, (usize, usize), bool),
    /// An arrow key past the table's edge (issue #1337): to the block above or below it.
    LeaveTable(usize, Key),
    /// What was typed in a cell goes into the table.
    SetCell(usize, (usize, usize), String),
    /// Add a row to the end of a table and put the caret in its first cell.
    AddRow(usize),
    /// Pick a block of cells, from one corner to the other, as a drag across them does.
    Select(usize, (usize, usize), (usize, usize)),
    /// Empty every cell of the picked block, which is what Delete does to a selection.
    ClearCells(usize),
    /// Ctrl+Enter in a code block (#898): out of it to the empty line after it, made if
    /// there is none.
    LineAfter(usize),
    /// A change from a code block's header row: its language, its numbers, or wrapping (#898).
    CodeEdit(usize, crate::preview::CodeEdit),
}

/// What a pasted clipboard string should become on the page.
///
/// OneNote, Word and Excel put a table on the clipboard as plain text with a tab between
/// cells and a newline between rows. Dropping that into one paragraph loses the table, so it
/// is turned back into one here. Several lines with no tabs become several paragraphs, which
/// is the other thing a one-line paste gets wrong. Several lines written in Markdown, as chat
/// assistants copy them, are read as Markdown.
#[derive(Debug, PartialEq)]
pub enum Pasted {
    /// Leave it to the text box: it belongs inside the line.
    Inline,
    /// Rows of cells, the first row being the heading.
    Table(Vec<Vec<String>>),
    /// One paragraph per line.
    Paragraphs(Vec<String>),
    /// Markup: the richest flavour, with the table structure and the marks inside the cells.
    Markup(String),
    /// Markdown, ready for the page reader: headings, lists, quotes, code and tables.
    Markdown(String),
    /// Blocks already made: plain lines with to-do boxes among them.
    Blocks(Vec<Block>),
}

/// True for text that is really HTML. The apps that copy a table put an HTML flavour on the
/// clipboard beside the plain one, headed the way Windows heads it (`Version:1.0`,
/// `StartFragment`), and it is the better one to take: it carries the cells, the marks
/// inside them, and even the direction. Reading that flavour off the clipboard needs a
/// crate egui does not have; this catches it when it reaches us as text.
fn looks_like_html(text: &str) -> bool {
    let head = text.trim_start();
    let body = match head.find('<') {
        Some(i) if head.starts_with("Version:") => head.split_at(i).1,
        _ => head,
    };
    if !body.starts_with('<') {
        return false;
    }
    let lower = body.to_ascii_lowercase();
    [
        "<table",
        "<tr",
        "<p ",
        "<p>",
        "<div",
        "<ul",
        "<ol",
        "<li",
        "<h1",
        "<h2",
        "<h3",
        "<h4",
        "<h5",
        "<h6",
        "<span",
        "<a ",
        "<b>",
        "<strong",
        "<i>",
        "<em",
        "<u>",
        "<s>",
        "<br",
        "<blockquote",
        "<pre",
        "<code",
        "<img",
        "<html",
        "<body",
    ]
    .iter()
    .any(|tag| lower.contains(tag))
}

/// The HTML inside a clipboard flavour: what is between the fragment markers if they are
/// there, else everything from the first tag on.
fn html_fragment(text: &str) -> String {
    const START: &str = "<!--StartFragment-->";
    const END: &str = "<!--EndFragment-->";
    let start = text.find(START).map(|i| i + START.len());
    let end = text.find(END);
    match (start, end) {
        (Some(a), Some(b)) if b > a => text.get(a..b).unwrap_or(text).trim().to_string(),
        _ => match text.find('<') {
            Some(i) => text.split_at(i).1.trim().to_string(),
            None => text.trim().to_string(),
        },
    }
}

pub fn pasted(text: &str) -> Pasted {
    if looks_like_html(text) {
        return Pasted::Markup(html_fragment(text));
    }
    let text = text.replace("\r\n", "\n");
    let lines: Vec<String> = text.trim_end_matches('\n').split('\n').map(|l| l.trim_end_matches('\r').to_string()).collect();
    if lines.len() < 2 {
        return Pasted::Inline;
    }
    // Before the tabs: a code block may hold them. Rows with a tab between cells are never
    // taken for Markdown, so a spreadsheet's rows still come in as a table below.
    if let Some(markdown) = notecraft_formats::pasted_text::markdown(&text) {
        return Pasted::Markdown(markdown);
    }
    if let Some(blocks) = notecraft_formats::pasted_text::to_do_lines(&text) {
        return Pasted::Blocks(blocks);
    }
    if lines.iter().any(|l| l.contains('\t')) {
        let rows: Vec<Vec<String>> = lines.iter().map(|l| l.split('\t').map(|c| c.trim().to_string()).collect()).collect();
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        // A table of one column is a list of lines, not a table. That counts the columns words are
        // in, not the tabs: plain text from OneNote can end every line in a tab (#846), and lines
        // indented alike start with one, and neither makes a second column.
        let filled = (0..width).filter(|&c| rows.iter().any(|r| r.get(c).is_some_and(|cell| !cell.is_empty()))).count();
        if filled > 1 {
            let rows: Vec<Vec<String>> = rows
                .into_iter()
                .map(|mut r| {
                    r.resize(width, String::new());
                    r
                })
                .collect();
            return Pasted::Table(rows);
        }
        return Pasted::Paragraphs(lines.iter().map(|l| l.trim_matches('\t').to_string()).collect());
    }
    Pasted::Paragraphs(lines)
}

thread_local! {
    /// The blocks last copied from a box in this window, with the Markdown that went on the clipboard
    /// for them. The clipboard holds only text, so a heading, a link and a diagram copied as Markdown
    /// would come back as lines of words with their marks showing; the blocks themselves come back
    /// whole.
    static COPIED: std::cell::RefCell<Option<(String, Vec<Block>)>> = const { std::cell::RefCell::new(None) };
}

fn same_clipboard_text(text: &str) -> String {
    text.replace("\r\n", "\n").trim_end().to_string()
}

/// Remembers the blocks that were put on the clipboard as `markdown`.
pub fn remember_copied(markdown: &str, blocks: &[Block]) {
    COPIED.with(|c| *c.borrow_mut() = Some((same_clipboard_text(markdown), blocks.to_vec())));
}

/// Forgets the copied blocks. Called when a section is sealed: the cache does not record which
/// section the blocks came from, so no copied blocks stay in memory past a lock. Pasting the same
/// clipboard text afterwards reads it as text, as a paste from another app would. The system
/// clipboard itself is left alone; clearing it on seal is a separate product decision.
pub fn forget_copied() {
    COPIED.with(|c| *c.borrow_mut() = None);
}

/// What pasting `text` puts in the page: the blocks that were copied, when `text` is still what they
/// put on the clipboard; otherwise the text read as paragraphs, a table, Markdown or a fragment
/// of HTML.
/// Nothing when it is one line of words, which goes into the line the caret is in.
pub fn blocks_to_paste(text: &str) -> Vec<Block> {
    copied_blocks_for(text).unwrap_or_else(|| pasted_blocks(pasted(text)))
}

/// What the plain `text` of the clipboard becomes with the caret in a table's cell: a table when it
/// has the cells of a spreadsheet, for the cells to go into, and what it is elsewhere if not. Lines
/// with a tab in front alone, code for instance, are words and not cells: nothing comes back.
pub fn blocks_for_a_cell(text: &str) -> Vec<Block> {
    if let Some(copied) = copied_blocks_for(text) {
        return copied;
    }
    if let Some(mut rows) = cells_in_text(text) {
        let cell = |words: String| {
            let mut lines = words.split('\n').map(parse_inline);
            let first = lines.next().unwrap_or_default();
            lines.fold(first, |mut spans, line| {
                spans.push(Span { text: "\n".into(), ..Default::default() });
                spans.extend(line);
                spans
            })
        };
        let row = |r: Vec<String>| r.into_iter().map(cell).collect::<Vec<_>>();
        let head = row(rows.remove(0));
        return vec![Block::Table { head, rows: rows.into_iter().map(row).collect(), emoji: Vec::new() }];
    }
    let new = pasted_blocks(pasted(text));
    if text.contains('\t') && pasted_cells(&new).is_some() { Vec::new() } else { new }
}

/// The cells in `text` as a spreadsheet writes them: a tab between two cells, a line for a row, and
/// quotes round a cell that has a tab or a line break in it, with its own quotes doubled. None when
/// the tabs only indent the lines.
fn cells_in_text(text: &str) -> Option<Vec<Vec<String>>> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    if text.trim_end_matches('\n').contains('\n')
        && (notecraft_formats::pasted_text::markdown(&text).is_some() || notecraft_formats::pasted_text::to_do_lines(&text).is_some())
    {
        return None;
    }
    let mut rest = text.strip_suffix('\n').unwrap_or(&text);
    let mut rows = vec![Vec::new()];
    loop {
        let (cell, after) = match quoted_cell(rest) {
            Some(quoted) => quoted,
            None => {
                let (cell, after) = rest.split_at(rest.find(['\t', '\n']).unwrap_or(rest.len()));
                (cell.trim().to_owned(), after)
            }
        };
        if let Some(row) = rows.last_mut() {
            row.push(cell);
        }
        let Some(mark) = after.chars().next() else { break };
        if mark == '\n' {
            rows.push(Vec::new());
        }
        rest = after.get(1..).unwrap_or_default();
    }
    let filled = |row: &Vec<String>| row.iter().filter(|cell| !cell.is_empty()).count();
    // A spreadsheet gives every row the same number of cells, so few of them may have words. Lines
    // indented with tabs are not all as long.
    let width = rows.first().map_or(0, Vec::len);
    let columns = (0..width).filter(|&c| rows.iter().any(|row| row.get(c).is_some_and(|cell| !cell.is_empty()))).count();
    let even = columns > 1 && rows.iter().all(|row| row.len() == width);
    (even || rows.iter().any(|row| filled(row) > 1)).then_some(rows)
}

/// The cell in quotes that `text` starts with, without them, and what comes after it. None when the
/// quotes are part of the words: they do not go round the whole cell.
fn quoted_cell(text: &str) -> Option<(String, &str)> {
    let mut cell = String::new();
    let mut rest = text.strip_prefix('"')?;
    loop {
        let (words, after) = rest.split_once('"')?;
        cell.push_str(words);
        match after.strip_prefix('"') {
            Some(more) => {
                cell.push('"');
                rest = more;
            }
            None => return (after.is_empty() || after.starts_with(['\t', '\n'])).then_some((cell, after)),
        }
    }
}

/// Whether `text` is what the blocks last copied in this window put on the clipboard.
pub fn is_copied(text: &str) -> bool {
    copied_blocks_for(text).is_some()
}

fn copied_blocks_for(text: &str) -> Option<Vec<Block>> {
    let want = same_clipboard_text(text);
    // A copied box is remembered by its Markdown, but its plain text is what the clipboard holds.
    let is_plain = |b: &[Block]| want.contains('\n') && same_clipboard_text(&notecraft_formats::render::blocks_to_text(b)) == want;
    COPIED.with(|c| c.borrow().as_ref().filter(|(t, b)| *t == want || is_plain(b)).map(|(_, b)| b.clone()))
}

/// Puts `new` into the page after block `at`, or in place of it if it is empty, with the caret after
/// the last of them. This is what Ctrl+V does with several blocks, for the ribbon's Paste to use too.
pub fn paste_at(blocks: &mut Vec<Block>, caret: &mut Option<Caret>, at: usize, new: Vec<Block>) -> Changed {
    let mut changed = Changed::default();
    apply(Action::Paste(at, new), blocks, caret, &mut changed);
    changed
}

/// The blocks a pasted table or paragraph list becomes.
/// Paste > Merge Formatting (issue #564): pasted blocks take the page's own typography. The
/// source's fonts, sizes, colours and highlights go; its structure (headings, lists, quotes,
/// tables, pictures) and inline emphasis (bold, italic, underline, strikethrough, sub- and
/// superscript, code, maths, links) stay.
pub fn merge_formatting(mut blocks: Vec<Block>) -> Vec<Block> {
    let plain = |spans: &mut Vec<notecraft_formats::markdown::Span>| {
        for span in spans.iter_mut() {
            span.font_size = None;
            span.font_family = None;
            span.colour = None;
            span.highlight = None;
        }
    };
    for block in &mut blocks {
        match block {
            Block::Heading { spans, .. } | Block::Item { spans, .. } | Block::Paragraph(spans, _) | Block::Quote(spans, _) => plain(spans),
            Block::Table { head, rows, .. } => head.iter_mut().chain(rows.iter_mut().flatten()).for_each(plain),
            _ => {}
        }
    }
    blocks
}

/// What stands for an empty line in the clipboard's HTML: a character that shows nothing. The page
/// reader drops a paragraph with no words in it.
const EMPTY_LINE: &str = "\u{2063}";

/// The clipboard's HTML for the words copied from one block or cell. Among several lines of a cell,
/// one that is empty or only spaces is kept for [`pasted_blocks`] to read back (issue #1206).
pub fn copied_html(copied: &[Block]) -> String {
    let mut blocks = copied.to_vec();
    if blocks.len() > 1 {
        for block in &mut blocks {
            if let Block::Paragraph(spans, _) = block
                && spans.iter().all(|span| span.image.is_none() && span.text.trim().is_empty())
            {
                *spans = vec![Span { text: EMPTY_LINE.into(), ..Default::default() }];
            }
        }
    }
    notecraft_formats::render::blocks_to_html(&blocks)
}

/// The clipboard's `text` for a table's cell, without the one line break many programs end a copy
/// with. A copy whose `html` marks an empty line is NoteCraft's own, and its line breaks all stay.
pub fn without_final_break<'a>(text: &'a str, html: Option<&str>) -> &'a str {
    if html.is_some_and(|html| html.contains(EMPTY_LINE)) {
        return text;
    }
    let line = text.strip_suffix('\n').unwrap_or(text);
    line.strip_suffix('\r').unwrap_or(line)
}

/// Words copied from within a line keep the space before or after them, which the page reader drops
/// at the ends of a paragraph. `text` is the clipboard's plain text for the same words.
pub fn keep_outer_spaces(pasted: &mut [Block], text: &str) {
    let [Block::Paragraph(spans, _)] = pasted else { return };
    let words = spans.iter().map(|span| span.text.as_str()).collect::<String>();
    let line = text.trim_matches(['\r', '\n']);
    if words.trim().is_empty() || !words.split_whitespace().eq(line.split_whitespace()) {
        return;
    }
    let spaces = |n: usize| Span { text: " ".repeat(n), ..Default::default() };
    let before = line.len() - line.trim_start_matches(' ').len();
    let after = line.len() - line.trim_end_matches(' ').len();
    if before > 0 && !words.starts_with(char::is_whitespace) {
        spans.insert(0, spaces(before));
    }
    if after > 0 && !words.ends_with(char::is_whitespace) {
        spans.push(spaces(after));
    }
}

pub fn pasted_blocks(p: Pasted) -> Vec<Block> {
    match p {
        Pasted::Inline => Vec::new(),
        // The same path an HTML page takes when it is opened, so a pasted table keeps its
        // cells and a pasted sentence keeps its bold and its links. Other programs' HTML is
        // cleaned first: browsers, Word and OneNote write emphasis, sizes, colours and lists
        // as inline styles that the page reader does not take as they are.
        Pasted::Markup(html) => {
            let mut blocks = notecraft_formats::markdown::parse(&notecraft_formats::html::to_markdown(&notecraft_formats::pasted_html::clean(&html)));
            for block in &mut blocks {
                if let Block::Paragraph(spans, _) = block
                    && matches!(spans.as_slice(), [only] if only.text == EMPTY_LINE)
                {
                    spans.clear();
                }
            }
            blocks
        }
        Pasted::Markdown(markdown) => notecraft_formats::markdown::parse(&markdown),
        Pasted::Blocks(blocks) => blocks,
        Pasted::Paragraphs(lines) => lines.into_iter().map(|l| Block::Paragraph(parse_inline(&l), Vec::new())).collect(),
        Pasted::Table(mut rows) => {
            if rows.is_empty() {
                return Vec::new();
            }
            let head = rows.remove(0).iter().map(|c| parse_inline(c)).collect();
            let rows = rows.into_iter().map(|r| r.iter().map(|c| parse_inline(c)).collect()).collect();
            vec![Block::Table { head, rows, emoji: Vec::new() }]
        }
    }
}

/// True for a line egui cannot put a caret in: anything with right-to-left letters, where
/// egui counts glyphs as characters and the caret lands in the wrong place.
pub fn needs_our_caret(text: &str) -> bool {
    text.chars().any(|c| notecraft_model::direction(c.encode_utf8(&mut [0u8; 4])) == notecraft_model::Dir::Rtl)
}

/// A character offset turned into a byte offset in `text`, and back.
pub(crate) fn byte_of(text: &str, chars: usize) -> usize {
    text.char_indices().nth(chars).map(|(b, _)| b).unwrap_or(text.len())
}

pub(crate) fn chars_of(text: &str, byte: usize) -> usize {
    text.get(..byte.min(text.len())).map(|s| s.chars().count()).unwrap_or(0)
}

// Find the grapheme immediately before the caret or surrounding it. Segment the full
// text, not a truncated prefix: arrows can place the caret inside a cluster.
fn backspace_grapheme(text: &str, at: usize) -> Option<std::ops::Range<usize>> {
    let mut cursor = GraphemeCursor::new(at, text.len(), true);
    let start = cursor.prev_boundary(text, 0).ok().flatten()?;
    let end = cursor.next_boundary(text, 0).ok().flatten()?;
    Some(start..end)
}

// Selective override: TextEdit still handles selections, word deletion, IME and undo.
/// How far one Tab indents a line of code (issue #898), unless the language says otherwise
/// (`code_indent_unit`).
#[cfg(test)]
const CODE_INDENT: usize = 4;

#[cfg(test)]
fn code_tab(text: &str, primary: usize, secondary: usize, outdent: bool) -> (String, (usize, usize)) {
    code_tab_by(text, primary, secondary, outdent, CODE_INDENT)
}

/// Tab or Shift+Tab in a code block (issue #898), indenting by `unit` spaces, on `text` with the caret at char `primary` and
/// the other end of the selection at `secondary`. Returns the new text and the new
/// `(primary, secondary)`.
///
/// Tab with nothing selected puts spaces at the caret up to the next indent stop. Tab over a
/// selection indents every line it touches; Shift+Tab takes up to one indent of spaces, or one
/// tab, off the front of every line the selection or caret is on.
fn code_tab_by(text: &str, primary: usize, secondary: usize, outdent: bool, unit: usize) -> (String, (usize, usize)) {
    let chars: Vec<char> = text.chars().collect();
    let (primary, secondary) = (primary.min(chars.len()), secondary.min(chars.len()));
    let line_start = |at: usize| chars[..at].iter().rposition(|c| *c == '\n').map_or(0, |n| n + 1);
    if !outdent && primary == secondary {
        let column = primary - line_start(primary);
        let pad = unit - column % unit;
        let mut out: String = chars[..primary].iter().collect();
        out.extend(std::iter::repeat_n(' ', pad));
        out.extend(&chars[primary..]);
        return (out, (primary + pad, primary + pad));
    }
    let (lo, hi) = (primary.min(secondary), primary.max(secondary));
    // A selection that ends at the very start of a line does not take that line with it.
    let last = if hi > lo && hi > 0 && chars[hi - 1] == '\n' { hi - 1 } else { hi };
    let mut starts = vec![line_start(lo)];
    starts.extend((starts[0]..last).filter(|n| chars[*n] == '\n').map(|n| n + 1));
    // Each line's change, by where it starts in the text as it was: the lines are changed from
    // the last back, so an earlier line's start still stands where it stood.
    let mut out = chars.clone();
    let mut changes: Vec<(usize, usize)> = Vec::new();
    for &start in starts.iter().rev() {
        if outdent {
            let take = if out.get(start) == Some(&'\t') { 1 } else { out[start..].iter().take(unit).take_while(|c| **c == ' ').count() };
            out.drain(start..start + take);
            changes.push((start, take));
        } else {
            out.splice(start..start, std::iter::repeat_n(' ', unit));
            changes.push((start, unit));
        }
    }
    // Indenting moves a position on by every indent put at or before it. Outdenting moves it
    // back by every indent taken from before it, and one inside an indent taken away lands at
    // its line's start.
    let moved = |at: usize| {
        changes.iter().fold(at, |new, &(start, by)| {
            if !outdent {
                if start <= at { new + by } else { new }
            } else if start + by <= at {
                new - by
            } else if start < at {
                new - (at - start)
            } else {
                new
            }
        })
    };
    (out.into_iter().collect(), (moved(primary), moved(secondary)))
}

struct GraphemeBuffer<'a>(&'a mut String);

impl egui::TextBuffer for GraphemeBuffer<'_> {
    fn is_mutable(&self) -> bool {
        true
    }

    fn as_str(&self) -> &str {
        self.0.as_str()
    }

    fn insert_text(&mut self, text: &str, at: CharIndex) -> usize {
        egui::TextBuffer::insert_text(self.0, text, at)
    }

    fn delete_char_range(&mut self, range: std::ops::Range<CharIndex>) {
        egui::TextBuffer::delete_char_range(self.0, range);
    }

    fn delete_previous_char(&mut self, cursor: CCursor) -> CCursor {
        let Some(range) = backspace_grapheme(self.0, byte_of(self.0, cursor.index.0)) else { return cursor };
        let at = chars_of(self.0, range.start);
        self.0.replace_range(range, "");
        CCursor { index: CharIndex(at), prefer_next_row: true }
    }

    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<GraphemeBuffer<'static>>()
    }
}

/// What one frame of writing in a right-to-left line did.
pub struct Wrote {
    pub response: egui::Response,
    pub changed: bool,
    pub at_start: bool,
    pub delete_at_end: bool,
}

/// Writing in a line that has right-to-left text in it.
///
/// egui's own text box cannot do it: it treats a glyph index as a character offset, so in a
/// shaped script the caret lands in the wrong place and the text appears to jump
/// (`crates/ui-egui/tests/arabic_layout.rs`). So the line is drawn by the bidi painter,
/// which puts the runs where the Unicode algorithm says, and the caret is NoteCraft's own:
/// a click asks parley which character is under the pointer, and the arrow keys step the
/// way the eye moves, not the way the bytes run. `page` is the page's direction, which the
/// line reads in when it has no mark of its own, the same as when it is not being written in.
/// `colour` is the colour the finished block's words are drawn in ([`finished_colour`]).
pub fn write_rtl(
    ui: &mut Ui,
    c: &mut Caret,
    style: (f32, egui::Color32, &notecraft_model::StyleDef),
    t: &Tokens,
    id: egui::Id,
    page: Option<notecraft_model::Dir>,
) -> Wrote {
    let (size, colour, defaults) = style;
    let width = ui.available_width().max(32.0);
    let inline = c.inline.clone().unwrap_or_default();
    let styled = preview::apply_style_defaults(inline.spans(), defaults);
    let job = preview::edit_job(ui, &styled, size, colour, t, page, width);
    let pieces = job.sections.into_iter().map(|section| (section.byte_range.start.0..section.byte_range.end.0, section.format)).collect::<Vec<_>>();
    let (drawn, used) = crate::bidi::runs(ui, &c.text, &pieces, size, width, page);
    // The block's own id, the same one the egui text box uses for a line without
    // right-to-left text in it, so the focus carries over when a line becomes one or stops
    // being one under the caret.
    let (rect, _) = ui.allocate_exact_size(vec2(width, used.y.max(size * 1.3)), Sense::hover());
    let resp = ui.interact(rect, id, Sense::click_and_drag());
    note_caret_widget(ui.ctx(), id);
    // A place kept behind the words for the selection, filled in below once the drag has
    // been read. The selection is opaque, so painting it after the words hid every word it
    // covered: a drag across an Arabic line left a row of empty boxes where the sentence
    // had been, which is what a reader took for a selection that did not work. The same
    // trick, for the same reason, as the shading behind a container in `containers.rs`.
    let behind = ui.painter().add(egui::Shape::Noop);
    crate::bidi::paint(ui, rect.min, &drawn);

    // The caret was just put here (a click, an arrow, a command): this line takes the keyboard.
    let arriving = c.focus || resp.clicked() || resp.drag_started();
    if c.focus {
        c.focus = false;
        // Where the caret lands when it arrives in this line: where the click was, and
        // otherwise the end of the words, which is what egui's text box does for a line
        // without right-to-left in it and what every editor does when you step into a
        // line. Leaving it at nought instead put the caret at the START of an Arabic
        // paragraph, so Enter split the line in front of its first letter: the whole
        // sentence moved down into the new paragraph, an empty one was left above it, and
        // the next thing typed ran on to the end of the sentence instead of starting a
        // new line. That is how a page of numbered Arabic lines ends up with three of
        // them crammed into one paragraph.
        let at = c.place.take().unwrap_or_else(|| c.text.chars().count()).min(c.text.chars().count());
        c.selection = (at, at);
    }
    // Brought into view when the keyboard has just sent the caret here: done where the caret is
    // drawn, below, so it is the caret's line that is shown.
    let reveal = reveal_caret_id(ui.ctx());
    let reveal_now = ui.data_mut(|d| d.remove_temp::<bool>(reveal)).unwrap_or(false);
    let restore_id = restore_selection_id(ui.ctx());
    let wanted = ui.data(|d| d.get_temp::<(usize, usize, usize)>(restore_id));
    if let Some((block, primary, secondary)) = wanted
        && block == c.block
    {
        let len = c.text.chars().count();
        c.selection = (primary.min(len), secondary.min(len));
        let restore_id = restore_selection_id(ui.ctx());
        ui.data_mut(|d| d.remove::<(usize, usize, usize)>(restore_id));
    }
    // The caret is in this block, so this is where the typing goes: when it has just arrived,
    // or when nothing else has the keyboard. Another control that has it (the search box, or one
    // Tab moved to from there) keeps it; taking it back every frame left nobody able to type
    // anywhere else.
    let search = search_id(ui.ctx());
    let elsewhere = ui.memory(|memory| memory.focused().is_some_and(|focused| focused != resp.id) || memory.had_focus_last_frame(search));
    if !resp.has_focus() && (arriving || !elsewhere) {
        resp.request_focus();
    }
    let mut changed = false;
    let chars = c.text.chars().count();
    // The selection is kept as two byte offsets: where it was started and where it is now.
    let mut anchor = byte_of(&c.text, c.selection.1.min(chars));
    let mut at = byte_of(&c.text, c.selection.0.min(chars));

    // A click puts the caret under the pointer, which only parley can work out here. A
    // double click takes the word, and a drag extends the selection from where it began.
    //
    // The drag may have begun before this text box existed, on the finished block the
    // caret has just landed in, and egui tracks a drag against the widget that was
    // pressed. So the pointer is read directly as well: `carried` is a drag that started
    // inside this line and is still going, whoever was under it at the time.
    let carried = drag_began_in(ui, rect).and(ui.ctx().pointer_latest_pos());
    if let Some(p) = resp.interact_pointer_pos().or(carried) {
        let point = p - rect.min;
        if resp.double_clicked() {
            let word = crate::bidi::word_at(&c.text, point, size, width, page);
            anchor = word.start;
            at = word.end;
            resp.request_focus();
        } else if resp.drag_started() {
            // egui calls a drag a drag only once the pointer has moved a little way, so by
            // now it is no longer where it was pressed. The selection has to begin where
            // the press fell, not here, or it collapses to a caret the moment the drag is
            // recognised and nothing is ever selected inside a block the caret already sat
            // in. That is what the owner saw.
            let began = ui.input(|i| i.pointer.press_origin()).unwrap_or(p);
            anchor = crate::bidi::hit(&c.text, began - rect.min, size, width, page);
            at = crate::bidi::hit(&c.text, point, size, width, page);
            resp.request_focus();
        } else if resp.clicked() && !resp.dragged() {
            at = crate::bidi::hit(&c.text, point, size, width, page);
            anchor = at;
            resp.request_focus();
        } else if resp.dragged() || carried.is_some() {
            at = crate::bidi::hit(&c.text, point, size, width, page);
            resp.request_focus();
        }
    }
    let mut delete_at_end = false;
    if resp.has_focus() {
        // The modifier is read off the key event itself, not off the global state: a
        // scripted key (the control channel, the tests) carries its modifiers there.
        let pressed = |want: Key| -> Option<bool> {
            ui.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Key { key, pressed: true, modifiers, .. } if *key == want => Some(modifiers.shift),
                    _ => None,
                })
            })
        };
        let (left, right, home, end) = (pressed(Key::ArrowLeft), pressed(Key::ArrowRight), pressed(Key::Home), pressed(Key::End));
        let shift = [left, right, home, end].iter().flatten().any(|s| *s);
        let (left, right, home, end) = (left.is_some(), right.is_some(), home.is_some(), end.is_some());
        let delete = pressed(Key::Delete);
        delete_at_end = delete == Some(false) && at == c.text.len() && anchor == at;
        let moved = left || right || home || end;
        if left {
            at = crate::bidi::step(&c.text, at, false, size, width, page);
        }
        if right {
            at = crate::bidi::step(&c.text, at, true, size, width, page);
        }
        if home {
            at = 0;
        }
        if end {
            at = c.text.len();
        }
        // Shift keeps where the selection began; moving without it drops the selection.
        if moved && !shift {
            anchor = at;
        }
        // What was typed goes in at the caret, in the text's own order. A composing keyboard
        // (Android's, an input method on the desktop) sends its words as a commit once they are
        // final; the words being composed are not shown here, so nothing is typed twice.
        let typed: String = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Text(s) | egui::Event::Ime(egui::ImeEvent::Commit(s)) => Some(s.clone()),
                    _ => None,
                })
                .collect()
        });
        if !typed.is_empty() {
            // What is selected is replaced by what is typed, as everywhere else.
            let (a, b) = (anchor.min(at), anchor.max(at));
            if a < b {
                c.text.replace_range(a..b, "");
                at = a;
            }
            c.text.insert_str(at.min(c.text.len()), &typed);
            at += typed.len();
            anchor = at;
            changed = true;
        }
        if delete.is_some() && anchor != at {
            let (a, b) = (anchor.min(at), anchor.max(at));
            c.text.replace_range(a..b, "");
            at = a;
            anchor = a;
            changed = true;
        } else if delete.is_some() && at < c.text.len() {
            let next = c.text.get(at..).and_then(|s| s.chars().next()).map(char::len_utf8).unwrap_or(0);
            c.text.replace_range(at..at + next, "");
            changed = true;
        }
        if pressed(Key::Backspace).is_some() {
            let (a, b) = (anchor.min(at), anchor.max(at));
            if a < b {
                c.text.replace_range(a..b, "");
                at = a;
                anchor = a;
                changed = true;
            } else if let Some(range) = backspace_grapheme(&c.text, at) {
                at = range.start;
                c.text.replace_range(range, "");
                anchor = at;
                changed = true;
            }
        }
    }
    let at = at.min(c.text.len());
    let anchor = anchor.min(c.text.len());
    c.selection = (chars_of(&c.text, at), chars_of(&c.text, anchor));

    // What is selected, painted behind the words, one rectangle per run it covers. It stays while
    // another control has the keyboard (issue #1051).
    if anchor != at {
        let shapes: Vec<egui::Shape> = crate::bidi::selection(ui, &c.text, &pieces, anchor, at, size, width, page)
            .into_iter()
            .map(|r| {
                let r = egui::Rect::from_min_max(rect.min + r.min.to_vec2(), rect.min + r.max.to_vec2());
                egui::Shape::rect_filled(r, 1.0, t.selection)
            })
            .collect();
        ui.painter().set(behind, egui::Shape::Vec(shapes));
    }
    if reveal_now {
        match crate::bidi::caret(ui, &c.text, &pieces, at, size, width, page) {
            Some(bar) => {
                let bar = egui::Rect::from_min_max(rect.min + bar.min.to_vec2(), rect.min + bar.max.to_vec2());
                ui.scroll_to_rect(bar.expand2(vec2(0.0, 24.0)), Some(egui::Align::Center));
            }
            None => resp.scroll_to_me(Some(egui::Align::Center)),
        }
    }
    // The caret itself, drawn where parley says it belongs on the line.
    if resp.has_focus()
        && let Some(bar) = crate::bidi::caret(ui, &c.text, &pieces, at, size, width, page)
    {
        let bar = egui::Rect::from_min_max(rect.min + bar.min.to_vec2(), rect.min + bar.max.to_vec2());
        let bar = egui::Rect::from_min_size(bar.min, vec2(1.5, bar.height().max(size)));
        ui.painter().rect_filled(bar, 0.0, t.accent);
        if crate::input_language::is_rtl() {
            paint_rtl_input_marker(ui, bar);
        }
    }
    Wrote { response: resp, changed, at_start: at == 0, delete_at_end }
}

/// A left-pointing triangle at the foot of the caret marks an active RTL keyboard layout.
pub(crate) fn paint_rtl_input_marker(ui: &Ui, caret: egui::Rect) {
    let x = caret.center().x;
    let y = caret.bottom();
    let points = vec![egui::pos2(x - 4.0, y), egui::pos2(x + 2.0, y - 3.0), egui::pos2(x + 2.0, y + 3.0)];
    ui.painter().add(egui::Shape::convex_polygon(points, ui.visuals().text_color(), egui::Stroke::NONE));
}

fn commit(blocks: &mut [Block], caret: &mut Option<Caret>) {
    if let Some(c) = caret
        && let Some(b) = blocks.get_mut(c.block)
    {
        c.write(b);
    }
}

/// Whether `block` is a line with no words, whose place a paste takes. A table, a picture, a drawing
/// and a rule have no words of their own either, but they are not empty lines and stay (issue #1206).
fn is_empty_line(block: &Block) -> bool {
    !matches!(block, Block::Table { .. } | Block::Image { .. } | Block::Drawing { .. } | Block::Rule(_)) && block_text(block).trim().is_empty()
}

/// Whether a table's cell holds all of `pasted`, line for line as in `text`, the plain text of the
/// same words, where `html` is what `pasted` was read from. A list or a picture goes under the
/// table, and the page reader drops empty lines and the breaks within a paragraph, so none fits.
pub fn fits_in_a_cell(pasted: &[Block], html: &str, text: &str) -> bool {
    let holds = |block: &Block| matches!(block, Block::Paragraph(line, emoji) if emoji.is_empty() && line.iter().all(|span| span.image.is_none()));
    // The empty lines before the first line with words, between each two, and after the last.
    let gaps = |lines: &mut dyn Iterator<Item = bool>| {
        lines.fold(vec![0usize], |mut gaps, filled| {
            if filled {
                gaps.push(0);
            } else if let Some(last) = gaps.last_mut() {
                *last += 1;
            }
            gaps
        })
    };
    let words = |b: &Block| !block_text(b).trim_matches(|c: char| c.is_whitespace() || EMPTY_LINE.contains(c)).is_empty();
    let (blocks, lines) = (gaps(&mut pasted.iter().map(words)), gaps(&mut text.lines().map(|line| !line.trim().is_empty())));
    // A browser puts an empty line of its own between two paragraphs.
    let same = |(at, (&block, &line)): (usize, (&usize, &usize))| line == block || (at > 0 && at + 1 < blocks.len() && line == 2 * block + 1);
    blocks.len() > 1
        && pasted.iter().all(holds)
        && blocks.len() == lines.len()
        && blocks.iter().zip(&lines).enumerate().all(same)
        && !breaks_a_line(&notecraft_formats::pasted_html::clean(html))
}

/// Whether `html` has an empty paragraph, or a line break that shows. One break at the end of a
/// paragraph does not show, nor does the one browsers put after all they copy.
fn breaks_a_line(html: &str) -> bool {
    let (mut opened, mut words, mut breaks) = (false, false, 0);
    let mut rest = html;
    while !rest.is_empty() {
        let (text, tail) = rest.split_once('<').unwrap_or((rest, ""));
        if !text.replace("&nbsp;", " ").trim().is_empty() {
            if breaks > 0 {
                return true;
            }
            words = true;
        }
        let (tag, tail) = tail.split_once('>').unwrap_or((tail, ""));
        rest = tail;
        let (close, name) = tag.strip_prefix('/').map_or((false, tag), |name| (true, name));
        match name.split([' ', '/']).next().unwrap_or_default().to_ascii_lowercase().as_str() {
            "br" => breaks += 1,
            "p" | "div" => {
                if (close && opened && !words) || (words && breaks > 1) {
                    return true;
                }
                (opened, words, breaks) = (!close, false, 0);
            }
            _ => {}
        }
    }
    false
}

/// The words a paste puts in at the caret, with how many of the pasted blocks they are, or `None`
/// when it all goes in as blocks of its own. A table's cell takes the paragraphs up to the first
/// block it cannot hold, such as a list or a picture, as lines of the cell (issue #1206). That block
/// and what follows it go under the table, so everything stays in the order it was copied in.
fn inline_paste_spans(blocks: &[Block], caret: Option<&Caret>, at: usize, pasted: &[Block]) -> Option<(Vec<Span>, usize)> {
    if caret.is_some_and(|c| c.block == at && c.cell.is_some() && c.span.is_none()) {
        let (mut spans, mut taken) = (Vec::new(), 0);
        for block in pasted {
            let Block::Paragraph(line, emoji) = block else { break };
            if !emoji.is_empty() || line.iter().any(|span| span.image.is_some()) {
                break;
            }
            if taken > 0 {
                spans.push(Span { text: "\n".into(), ..Default::default() });
            }
            spans.extend_from_slice(line);
            taken += 1;
        }
        return (!spans.is_empty()).then_some((spans, taken));
    }
    let [Block::Paragraph(spans, emoji)] = pasted else { return None };
    (emoji.is_empty()
        && !spans.is_empty()
        && !spans.iter().any(|span| span.text.contains(['\r', '\n']))
        && caret.is_some_and(|c| c.block == at && c.cell.is_none())
        && blocks.get(at).and_then(spans_of).is_some())
    .then(|| (spans.clone(), 1))
}

/// [`apply`], and the table widths the page keeps move with their tables when the action puts
/// a block in or takes one out: Enter splitting a line, Backspace joining one to the line
/// above, a paste. A width is kept against a table's place among the blocks, so without this
/// a table after the change lost its widths, or another table took them (issue #154).
fn apply_keeping_widths(
    action: Action,
    blocks: &mut Vec<Block>,
    caret: &mut Option<Caret>,
    changed: &mut Changed,
    cols: &mut notecraft_model::tablecols::Widths,
    justified: &mut notecraft_model::justify::Justified,
) {
    // Classify the reshape using the same committed block content as the edit itself.
    commit(blocks, caret);
    let before = blocks.len();
    // Which block the action takes out, if it does (`Some` for certain; the bool says it
    // happens only when the count drops), and where the blocks it puts in start.
    let reshape = match &action {
        Action::Split(at) if split_before_heading(blocks.get(*at), caret.as_ref()) => Some((None, *at)),
        Action::Split(at) | Action::LineAfter(at) => Some((None, *at + 1)),
        Action::JoinBack(at) => Some((Some((*at, true)), *at)),
        Action::JoinNext(at) => Some((Some((*at + 1, true)), *at + 1)),
        Action::Paste(at, pasted) => match inline_paste_spans(blocks, caret.as_ref(), *at, pasted) {
            Some((_, taken)) => (taken < pasted.len()).then_some((None, *at + 1)),
            None => {
                // An empty line is replaced by what is pasted; otherwise it goes in after the line.
                let empty = blocks.get(*at).is_some_and(is_empty_line);
                Some(if empty { (Some((*at, false)), *at) } else { (None, *at + 1) })
            }
        },
        _ => None,
    };
    apply_committed(action, blocks, caret, changed);
    let Some((removed, inserted_at)) = reshape else { return };
    let now = blocks.len();
    let removed = removed.filter(|(_, only_if_fewer)| !only_if_fewer || now < before).map(|(at, _)| at);
    let inserted = (now + usize::from(removed.is_some())).saturating_sub(before);
    let mut moved = false;
    if let Some(at) = removed {
        moved |= cols.remove_blocks(at..at + 1);
        changed.justified |= justified.remove_blocks(at..at + 1);
    }
    for offset in 0..inserted {
        moved |= cols.insert_block(inserted_at + offset);
        changed.justified |= justified.insert_block(inserted_at + offset);
    }
    changed.columns |= moved;
}

fn split_before_heading(block: Option<&Block>, caret: Option<&Caret>) -> bool {
    matches!(block, Some(Block::Heading { .. })) && caret.is_some_and(|c| !c.text.is_empty() && c.selection.0.min(c.selection.1) == 0)
}

/// An empty line has no styled span of its own. When the caret returns to one,
/// resume the preceding text run within the same run of paragraphs, quotes or list items. A
/// paragraph also resumes the quote or the list it comes after.
fn empty_line_typing(blocks: &[Block], at: usize) -> Option<InlineEdit> {
    let mut inline = InlineEdit::new(blocks.get(at)?, true);
    if !inline.text().is_empty() {
        return None;
    }
    if inline.empty_line_style().is_some() {
        return Some(inline);
    }
    inline.take_typing_style(&continued_run(blocks, at)?);
    Some(inline)
}

/// The run of text before the empty line `at` that its first letter continues, if there is one. The
/// line is as tall as that letter will make it, so the page asks for it too.
pub(crate) fn continued_run(blocks: &[Block], at: usize) -> Option<Span> {
    let block = blocks.get(at)?;
    if let Some(run) = emptied_run(block) {
        return Some(run.clone());
    }
    for before in blocks[..at].iter().rev() {
        if !continues(block, before) {
            break;
        }
        // Empty lines one after the other are passed over without a copy of each.
        if preview::is_blank(before) && !matches!(before, Block::Heading { .. }) {
            if let Some(run) = emptied_run(before) {
                return Some(run.clone());
            }
            continue;
        }
        let previous = InlineEdit::new(before, true);
        if let Some(span) = last_typing_run(previous.spans()) {
            return Some(span.clone());
        }
        if !previous.text().is_empty() || matches!(before, Block::Heading { .. }) {
            break;
        }
    }
    None
}

/// Whether the first letter of the empty line `block` goes on in the format of `before`, above it.
fn continues(block: &Block, before: &Block) -> bool {
    match (block, before) {
        (Block::Paragraph(..), Block::Paragraph(..) | Block::Heading { .. } | Block::Quote(..) | Block::Item { .. })
        | (Block::Quote(..), Block::Quote(..)) => true,
        (Block::Item { ordered, depth, task, .. }, Block::Item { ordered: prev, depth: prev_depth, task: prev_task, .. }) => {
            ordered == prev && depth == prev_depth && task.is_some() == prev_task.is_some()
        }
        _ => false,
    }
}

/// Whether the empty line `at` continues what the line above it does: that one is as empty, of the
/// same kind, and has no format of its own. The page then need not look further up again.
pub(crate) fn continues_as_above(blocks: &[Block], at: usize) -> bool {
    let (Some(block), Some(before)) = (blocks.get(at), at.checked_sub(1).and_then(|above| blocks.get(above))) else { return false };
    std::mem::discriminant(block) == std::mem::discriminant(before)
        && continues(block, before)
        && preview::is_blank(before)
        && emptied_run(before).is_none()
        && emptied_run(block).is_none()
}

/// The empty run a line keeps when all its words are deleted, for the format they had.
fn emptied_run(block: &Block) -> Option<&Span> {
    spans_of(block)?.last().filter(|span| is_empty_run(span))
}

fn is_empty_run(span: &Span) -> bool {
    span.text.is_empty() && span.image.is_none() && !span.math
}

fn last_typing_run(spans: &[Span]) -> Option<&Span> {
    spans.iter().rev().find(|span| !span.text.is_empty() && span.image.is_none())
}

fn apply(action: Action, blocks: &mut Vec<Block>, caret: &mut Option<Caret>, changed: &mut Changed) {
    commit(blocks, caret);
    apply_committed(action, blocks, caret, changed);
}

fn apply_committed(action: Action, blocks: &mut Vec<Block>, caret: &mut Option<Caret>, changed: &mut Changed) {
    match action {
        Action::Move(to) => {
            let text = text_for_caret(blocks, to);
            *caret = blocks.get(to).map(|_| Caret {
                block: to,
                text,
                focus: true,
                selection: (0, 0),
                place: None,
                cell: None,
                span: None,
                inline: empty_line_typing(blocks, to),
            });
            changed.caret = true;
        }
        Action::MoveStart(to) => {
            let text = text_for_caret(blocks, to);
            *caret = blocks.get(to).map(|_| Caret {
                block: to,
                text,
                focus: true,
                selection: (0, 0),
                place: Some(0),
                cell: None,
                span: None,
                inline: empty_line_typing(blocks, to),
            });
            changed.caret = true;
        }
        Action::SetTask(at, done) => {
            if set_task(blocks, at, done) {
                changed.blocks = true;
            }
        }
        Action::MoveTo(to, at) => {
            let text = text_for_caret(blocks, to);
            let end = text.chars().count();
            *caret = blocks.get(to).map(|_| Caret {
                block: to,
                text,
                focus: true,
                selection: (end, end),
                place: at.or(Some(end)),
                cell: None,
                span: None,
                inline: empty_line_typing(blocks, to),
            });
            changed.caret = true;
        }
        Action::Leave => {
            *caret = None;
            changed.caret = true;
        }
        Action::CodeEdit(at, edit) => {
            use notecraft_formats::markdown::{NUMBERED, code_lang};
            if let Some(Block::Code { lang, .. }) = blocks.get_mut(at) {
                let (numbered, language) = code_lang(lang);
                let new = match edit {
                    // A name the fence cannot hold is not stored, whoever asks (see the picker).
                    crate::preview::CodeEdit::Language(new) if crate::preview::fence_language_ok(&new) => Some((numbered, new)),
                    crate::preview::CodeEdit::Language(_) => None,
                    crate::preview::CodeEdit::Numbered(on) => Some((on, language.to_string())),
                    // Kept by the window, from the frame's data (see `code_edit_action`).
                    crate::preview::CodeEdit::Wrap(_) | crate::preview::CodeEdit::Delete => None,
                };
                if let Some((numbered, language)) = new {
                    *lang = if numbered { format!("{NUMBERED}{language}") } else { language };
                    changed.blocks = true;
                }
            }
        }
        Action::LineAfter(at) => {
            let empty_next = matches!(blocks.get(at + 1), Some(Block::Paragraph(spans, _)) if spans.iter().all(|span| span.text.is_empty() && span.image.is_none()));
            if !empty_next {
                blocks.insert((at + 1).min(blocks.len()), Block::Paragraph(Vec::new(), Vec::new()));
                changed.blocks = true;
            }
            *caret = Some(Caret {
                block: (at + 1).min(blocks.len() - 1),
                text: String::new(),
                focus: true,
                selection: (0, 0),
                place: None,
                cell: None,
                span: None,
                inline: None,
            });
            changed.caret = true;
        }
        // Enter splits the line at the caret, the way it does in Word and OneNote: what is
        // before the caret stays, what is after it moves down with the caret. At the very
        // start of a line that means an empty line above and the words drop.
        Action::Paste(at, mut pasted) => {
            // A copied inline selection arrives from the HTML clipboard as one
            // paragraph. Splice its semantic spans, not a new block or plain text.
            if let Some((spans, taken)) = inline_paste_spans(blocks, caret.as_ref(), at, &pasted)
                && let Some(c) = caret.as_mut()
                && let Some(block) = blocks.get_mut(at)
            {
                let mut current = c.ensure_inline(block).clone();
                let _ = current.parse(&c.text);
                let len = current.text().chars().count();
                let from = c.selection.0.min(c.selection.1).min(len);
                let to = c.selection.0.max(c.selection.1).min(len);
                let inserted = InlineEdit::from_spans(&spans);
                let end = from + inserted.text().chars().count();
                let mut result = current.slice(0..from);
                result.join(inserted);
                result.join(current.slice(to..len));
                let text = result.text().to_owned();
                if let Some(cell) = c.cell {
                    if let Some(value) = cell_spans_mut(block, cell) {
                        *value = result.spans().to_vec();
                    }
                } else {
                    result.write(block, &text);
                }
                c.text = text;
                c.selection = (end, end);
                c.place = Some(end);
                c.focus = true;
                c.inline = Some(result);
                changed.blocks = true;
                changed.caret = true;
                pasted.drain(..taken);
                if pasted.is_empty() {
                    return;
                }
            }
            // The words picked in the line go first, as they do for words pasted into it.
            if let Some(c) = caret.as_mut().filter(|c| c.block == at && c.cell.is_none() && c.selection.0 != c.selection.1)
                && let Some(block) = blocks.get_mut(at).filter(|b| spans_of(b).is_some())
            {
                let mut current = c.ensure_inline(block).clone();
                let _ = current.parse(&c.text);
                let len = current.text().chars().count();
                let (from, to) = (c.selection.0.min(c.selection.1).min(len), c.selection.0.max(c.selection.1).min(len));
                let mut result = current.slice(0..from);
                result.join(current.slice(to..len));
                let text = result.text().to_owned();
                result.write(block, &text);
            }
            // What was pasted goes in after the line the caret is in, unless that line is
            // empty, in which case it takes its place. The caret lands after the last of it.
            let empty = blocks.get(at).is_some_and(is_empty_line);
            let start = if empty { at } else { at + 1 };
            if empty {
                blocks.remove(at);
            }
            let n = pasted.len();
            for (i, b) in pasted.into_iter().enumerate() {
                let index = (start + i).min(blocks.len());
                blocks.insert(index, b);
            }
            renumber(blocks);
            let land = (start + n).saturating_sub(1).min(blocks.len().saturating_sub(1));
            let text = text_for_caret(blocks, land);
            let end = text.chars().count();
            *caret = Some(Caret { block: land, text, focus: true, selection: (end, end), place: Some(end), cell: None, span: None, inline: None });
            changed.blocks = true;
            changed.caret = true;
        }
        Action::Split(at) => {
            // Enter on an empty list item ends the list, as it does in every editor.
            if matches!(blocks.get(at), Some(Block::Item { spans, .. }) if spans.iter().all(|span| span.text.is_empty() && span.image.is_none())) {
                let style = caret.as_ref().and_then(|c| c.inline.as_ref()).and_then(InlineEdit::empty_line_style).cloned();
                if let Some(b) = blocks.get_mut(at) {
                    *b = Block::Paragraph(Vec::new(), b.emoji().to_vec());
                }
                // The line goes on in the format of the list, as it would have in it.
                let inline = match style {
                    Some(style) => blocks.get(at).map(|b| {
                        let mut inline = InlineEdit::new(b, true);
                        inline.take_typing_style(&style);
                        inline
                    }),
                    None => empty_line_typing(blocks, at),
                };
                *caret = Some(Caret { block: at, text: String::new(), focus: true, selection: (0, 0), place: None, cell: None, span: None, inline });
                renumber(blocks);
                changed.blocks = true;
                changed.caret = true;
                return;
            }
            let text = caret.as_ref().map(|c| c.text.clone()).unwrap_or_default();
            let cut = caret.as_ref().map(|c| c.selection.0.min(c.selection.1)).unwrap_or_else(|| text.chars().count());
            let cut = cut.min(text.chars().count());
            // Enter at the very start of a heading opens an empty line above it and leaves the
            // heading as it was, the caret still before its first letter, as Word and OneNote do
            // (issue #1051). It once left an empty heading above and the words as plain text.
            if split_before_heading(blocks.get(at), caret.as_ref()) {
                let inline = caret.as_ref().and_then(|c| c.inline.clone());
                blocks.insert(at, Block::Paragraph(Vec::new(), Vec::new()));
                renumber(blocks);
                *caret = Some(Caret { block: at + 1, text, focus: true, selection: (0, 0), place: Some(0), cell: None, span: None, inline });
                changed.blocks = true;
                changed.caret = true;
                return;
            }
            let before: String = text.chars().take(cut).collect();
            let after: String = text.chars().skip(cut).collect();
            let source = caret
                .as_ref()
                .and_then(|caret| caret.inline.clone())
                .or_else(|| blocks.get(at).map(|block| InlineEdit::new(block, true)))
                .unwrap_or_default();
            let mut left = source.slice(0..cut);
            let mut right = source.slice(cut..text.chars().count());
            let mut new = blocks.get(at).map(next_block).unwrap_or(Block::Paragraph(Vec::new(), Vec::new()));
            if let Some(b) = blocks.get_mut(at) {
                left.write(b, &before);
                // A heading splits into a heading and a paragraph, as it does in Word.
                if matches!(b, Block::Heading { .. }) {
                    new = Block::Paragraph(Vec::new(), Vec::new());
                }
            }
            right.write(&mut new, &after);
            // Enter at the end of a line carries its text formatting in the caret, not
            // as stored content. The otherwise empty list item can still end the list.
            if after.is_empty()
                && let Some(style) = last_typing_run(left.spans()).or_else(|| source.empty_line_style())
            {
                right.take_typing_style(style);
            }
            blocks.insert(at + 1, new);
            renumber(blocks);
            *caret = Some(Caret {
                block: at + 1,
                text: after,
                focus: true,
                selection: (0, 0),
                place: Some(0),
                cell: None,
                span: None,
                inline: Some(right),
            });
            changed.blocks = true;
            changed.caret = true;
        }
        Action::JoinNext(at) => {
            let (Some(this), Some(next)) = (blocks.get(at), blocks.get(at + 1)) else { return };
            // Reject objects such as tables and drawings before converting either block to text.
            let inline_text = |block: &Block| matches!(block, Block::Heading { .. } | Block::Paragraph(..) | Block::Quote(..) | Block::Item { .. });
            // The next block's tag or emoji header cannot be represented by the current block's
            // inline spans. Leave both blocks in place instead of silently dropping it.
            if !inline_text(this) || !inline_text(next) || tag_of(next).0.is_some() || !next.emoji().is_empty() {
                return;
            }
            let mut source = caret.as_ref().filter(|c| c.block == at).and_then(|c| c.inline.clone()).unwrap_or_else(|| InlineEdit::new(this, true));
            let end = source.text().chars().count();
            source.join(InlineEdit::new(next, true));
            let joined = source.text().to_owned();
            if let Some(b) = blocks.get_mut(at) {
                source.write(b, &joined);
            }
            blocks.remove(at + 1);
            renumber(blocks);
            *caret = Some(Caret {
                block: at,
                text: joined,
                focus: true,
                selection: (end, end),
                place: Some(end),
                cell: None,
                span: None,
                inline: Some(source),
            });
            changed.blocks = true;
            changed.caret = true;
        }
        Action::JoinBack(at) => {
            let text = caret.as_ref().map(|c| c.text.clone()).unwrap_or_default();
            if at == 0 {
                // The first block: a heading becomes a paragraph, nothing is lost.
                if let Some(Block::Heading { .. }) = blocks.first() {
                    if let Some(b) = blocks.get_mut(0) {
                        *b = Block::Paragraph(spans_of(b).unwrap_or_default().to_vec(), b.emoji().to_vec());
                    }
                    *caret = Some(Caret { block: 0, text, focus: true, selection: (0, 0), place: None, cell: None, span: None, inline: None });
                    changed.blocks = true;
                }
                return;
            }
            let previous = blocks.get(at - 1).cloned();
            match previous {
                Some(p) if is_writable(&p) => {
                    let mut source = InlineEdit::new(&p, true);
                    let at_end = source.text().chars().count();
                    let current = caret
                        .as_ref()
                        .and_then(|caret| caret.inline.clone())
                        .or_else(|| blocks.get(at).map(|block| InlineEdit::new(block, true)))
                        .unwrap_or_default();
                    source.join(current);
                    let joined = source.text().to_owned();
                    if let Some(b) = blocks.get_mut(at - 1) {
                        source.write(b, &joined);
                    }
                    blocks.remove(at);
                    renumber(blocks);
                    *caret = Some(Caret {
                        block: at - 1,
                        text: joined,
                        focus: true,
                        selection: (0, 0),
                        place: None,
                        cell: None,
                        span: None,
                        inline: Some(source),
                    });
                    let _ = at_end;
                    changed.blocks = true;
                    changed.caret = true;
                }
                _ => {}
            }
        }
        Action::Indent(at, deeper) => {
            if let Some(Block::Item { depth, .. }) = blocks.get_mut(at) {
                *depth = if deeper { (*depth + 1).min(8) } else { depth.saturating_sub(1) };
                renumber(blocks);
                changed.blocks = true;
            }
        }
        Action::EnterCell(i, cell) => {
            let text = blocks.get(i).and_then(|b| cell_text(b, cell)).unwrap_or_default();
            *caret = Some(Caret { block: i, text, focus: true, selection: (0, 0), place: None, cell: Some(cell), span: None, inline: None });
            changed.caret = true;
        }
        Action::ArriveInCell(i, cell, end) => {
            let text = blocks.get(i).and_then(|b| cell_text(b, cell)).unwrap_or_default();
            let at = if end { text.chars().count() } else { 0 };
            *caret = Some(Caret { block: i, text, focus: true, selection: (at, at), place: Some(at), cell: Some(cell), span: None, inline: None });
            changed.caret = true;
        }
        // The page's own lines answer it where it is made (`leave_table`), as only they know what
        // is above and below.
        Action::LeaveTable(..) => {}
        Action::Select(i, from, to) => {
            let text = blocks.get(i).and_then(|b| cell_text(b, from)).unwrap_or_default();
            // No focus asked for: a block of cells is picked, not written in.
            *caret = Some(Caret { block: i, text, focus: false, selection: (0, 0), place: None, cell: Some(from), span: Some(to), inline: None });
            changed.caret = true;
        }
        Action::ClearCells(i) => {
            let (Some(caret), Some(block)) = (caret.as_mut(), blocks.get_mut(i)) else { return };
            changed.blocks |= clear_cells(block, caret);
        }
        Action::AddRow(i) => {
            if let Some(Block::Table { head, rows, .. }) = blocks.get_mut(i) {
                let columns = head.len().max(rows.iter().map(Vec::len).max().unwrap_or(1)).max(1);
                rows.push(vec![Vec::new(); columns]);
                changed.blocks = true;
                let cell = (rows.len(), 0);
                *caret = Some(Caret {
                    block: i,
                    text: String::new(),
                    focus: true,
                    selection: (0, 0),
                    place: None,
                    cell: Some(cell),
                    span: None,
                    inline: None,
                });
                changed.caret = true;
            }
        }
        Action::SetCell(i, cell, text) => {
            if let Some(b) = blocks.get_mut(i) {
                if let Some(caret) = caret.as_mut().filter(|caret| caret.block == i && caret.cell == Some(cell)) {
                    caret.text = text;
                    caret.write(b);
                } else {
                    set_cell_text(b, cell, &text);
                }
                changed.blocks = true;
            }
        }
        Action::ClickBelow => {
            let last_writable = blocks.iter().rposition(is_writable);
            match last_writable {
                // An empty last block is where the caret goes; otherwise a new one is added.
                Some(i) if blocks.get(i).map(block_text).unwrap_or_default().is_empty() => {
                    *caret = Some(Caret {
                        block: i,
                        text: String::new(),
                        focus: true,
                        selection: (0, 0),
                        place: None,
                        cell: None,
                        span: None,
                        inline: None,
                    });
                }
                _ => {
                    blocks.push(Block::Paragraph(Vec::new(), Vec::new()));
                    *caret = Some(Caret {
                        block: blocks.len() - 1,
                        text: String::new(),
                        focus: true,
                        selection: (0, 0),
                        place: None,
                        cell: None,
                        span: None,
                        inline: None,
                    });
                    changed.blocks = true;
                }
            }
            changed.caret = true;
        }
    }
}

/// The character of a finished block under `pos`, given the area `resp` it was drawn in at
/// `zoom`. The words are drawn at their size times the zoom, so the pointer is measured in the
/// page's own points: measured on screen, a click zoomed in put the caret further along the
/// line than the pointer.
pub(crate) fn char_under(
    ui: &Ui,
    block: &Block,
    resp: &egui::Response,
    pos: egui::Pos2,
    t: &Tokens,
    page: Option<notecraft_model::Dir>,
    zoom: f32,
) -> usize {
    if let Some(at) = char_under_drawn(ui, block, resp, pos, t, page, zoom) {
        return at;
    }
    // Code is found in the code as it was drawn, past its header and numbers, and scrolled.
    if matches!(block, Block::Code { .. })
        && let Some(at) = crate::preview::drawn_code_char(ui.ctx(), resp.id, resp.rect, pos)
    {
        return at;
    }
    let z = zoom.max(0.01);
    let (size, strong) = size_of(block);
    let offset = (pos - resp.rect.min) / z - egui::vec2(lead_width(block), 0.0);
    if let Some(spans) = spans_of(block) {
        return char_at_spans(ui, spans, size, strong, t, resp.rect.width() / z, offset, page);
    }
    let text = caret_text(block);
    char_at(ui, &text, size, strong, t, resp.rect.width() / z, offset, page)
}

/// Returns the editable words of a mixed text/image block, excluding image-only blocks.
pub(crate) fn mixed_text_spans(block: &Block) -> Option<&[Span]> {
    let spans = spans_of(block)?;
    (spans.iter().any(|s| s.image.is_some()) && spans.iter().any(|s| s.image.is_none() && !s.text.trim().is_empty())).then_some(spans)
}

/// Convert a tap on the rendered words into an editor offset, where each image is one character.
#[allow(clippy::too_many_arguments)]
pub(crate) fn mixed_text_char_under(
    ui: &Ui,
    block: &Block,
    spans: &[Span],
    words: egui::Rect,
    at: egui::Pos2,
    t: &Tokens,
    page: Option<notecraft_model::Dir>,
    zoom: f32,
) -> usize {
    let spans = preview::tagged(spans).map(|(_, stripped)| stripped).unwrap_or_else(|| spans.to_vec());
    let visible: Vec<_> = spans.iter().filter(|s| s.image.is_none()).cloned().collect();
    let z = zoom.max(0.01);
    let (size, strong) = size_of(block);
    let offset = (at - words.min) / z;
    let width = (words.width() / z).max(1.0);
    let text: String = visible.iter().map(|s| s.text.as_str()).collect();
    let index = if crate::bidi::paints(&text, page) {
        let byte = crate::bidi::hit(&text, offset, size, width, page);
        text.get(..byte).unwrap_or(&text).chars().count()
    } else {
        let colour = if strong { t.strong } else { ui.style().visuals.text_color() };
        let mut job = preview::job(ui, &visible, size, colour, t, page);
        job.wrap.max_width = width;
        pagetext::floor_lines(ui.ctx(), &mut job, crate::bidi::current_floor());
        char_at_laid(ui, job, &text, offset)
    };
    mixed_text_edit_offset_in(&spans, index)
}

/// Map a cursor in the drawn words to the editor's words and object characters.
pub(crate) fn mixed_text_edit_offset(spans: &[Span], index: usize) -> usize {
    if let Some((_, stripped)) = preview::tagged(spans) {
        mixed_text_edit_offset_in(&stripped, index)
    } else {
        mixed_text_edit_offset_in(spans, index)
    }
}

fn mixed_text_edit_offset_in(spans: &[Span], index: usize) -> usize {
    let (mut drawn, mut edited) = (0, 0);
    for span in spans {
        if span.image.is_some() {
            edited += 1;
        } else {
            let count = span.text.chars().count();
            if index < drawn + count {
                return edited + index - drawn;
            }
            drawn += count;
            edited += count;
        }
    }
    edited
}

/// Where a click on a finished block lands in the text the caret writes in.
///
/// A finished block is drawn from its parsed words, with no Markdown marks in sight, while
/// the caret writes in the text that still carries them. Measuring the pointer against the
/// marked text puts the caret early, and further out after a link, whose target is long in
/// the text and invisible on the page. So the pointer is measured against what was drawn and
/// the answer is carried back over the marks. `None` when that carrying back cannot be
/// trusted, and the caller measures the old way.
fn char_under_drawn(
    ui: &Ui,
    block: &Block,
    resp: &egui::Response,
    pos: egui::Pos2,
    t: &Tokens,
    page: Option<notecraft_model::Dir>,
    zoom: f32,
) -> Option<usize> {
    let spans = match block {
        Block::Heading { spans, .. } | Block::Paragraph(spans, _) | Block::Quote(spans, _) | Block::Item { spans, .. } => spans,
        _ => return None,
    };
    if spans.iter().any(|s| s.math || s.image.is_some()) {
        return None;
    }
    let (spans, mark) = match preview::tagged(spans) {
        Some((_, stripped)) => (stripped, 21.0),
        None => (spans.clone(), 0.0),
    };
    // The drawn words and the caret's visible text are the same characters now that the
    // caret edits what it shows, so a character measured in one is the same in the other.
    let drawn: String = spans.iter().map(|s| s.text.as_str()).collect();
    let lead = mark + lead_width(block);
    // A row that reads right to left keeps its bullet and its tag mark on the right, so its
    // words start at the left edge; a row that reads the other way has them after the lead.
    let rtl = preview::dir_of(&spans, page).is_rtl();
    // In the page's own points, as the words were laid out before the zoom drew them larger.
    let z = zoom.max(0.01);
    let rel = (pos - resp.rect.min) / z;
    let x = if rtl { rel.x } else { rel.x - lead };
    let column = (resp.rect.width() / z - lead).max(32.0);
    let (size, strong) = size_of(block);
    let at = if crate::bidi::paints(&drawn, page) {
        let byte = crate::bidi::hit(&drawn, vec2(x, rel.y), size, column, page);
        drawn.get(..byte).unwrap_or(drawn.as_str()).chars().count()
    } else {
        char_at(ui, &drawn, size, strong, t, column, vec2(x, rel.y), page)
    };
    Some(at)
}

/// A character of the drawn words, as a character of the same line written with its marks.
#[cfg(test)]
fn over_marks(spans: &[Span], drawn: usize) -> usize {
    let source = spans_to_editor(spans);
    if drawn >= spans.iter().map(|span| span.text.chars().count()).sum() {
        return source.chars().count();
    }
    if let Some(marker) = ('\u{e000}'..='\u{f8ff}').find(|c| !source.contains(*c)) {
        let mut marked = spans.to_vec();
        if insert_span_marker(&mut marked, drawn, marker, true).is_some() {
            let probe = spans_to_editor(&marked);
            if probe.replace(marker, "") == source
                && let Some(at) = probe.find(marker)
            {
                return probe[..at].chars().count();
            }
        }
    }
    let mut seen = 0usize;
    let mut marked = 0usize;
    for s in spans {
        let n = s.text.chars().count();
        let wrap = if s.code { 1 } else { 2 * usize::from(s.bold) + usize::from(s.italic) + 2 * usize::from(s.strike) };
        let open = usize::from(s.link.is_some()) + wrap;
        if drawn < seen + n {
            return marked + open + (drawn - seen);
        }
        seen += n;
        // A link closes with `](target)`: the bracket, the two round ones and the target.
        marked += open + n + wrap + s.link.as_ref().map_or(0, |to| 3 + to.chars().count());
    }
    marked
}

/// The link the character `at` of `block` sits in, if any, for a block egui laid out. Code
/// and equations hold no links. A block the bidi painter drew is not mapped this way (see
/// `link_under`).
fn link_in(block: &Block, at: usize, page: Option<notecraft_model::Dir>) -> Option<String> {
    if matches!(block, Block::Code { .. } | Block::MathBlock(_, _)) {
        return None;
    }
    let edit = InlineEdit::new(block, true);
    if crate::bidi::paints(edit.text(), page) {
        return None;
    }
    inline_edit::link_span(edit.spans(), at).map(|(_, _, _, href)| href)
}

/// The link under the pointer at `pos` in a finished block, if the pointer is on one. A
/// right-to-left or mixed line is asked through the painter that drew it; any other line
/// through egui's layout of its text.
pub fn link_under(
    ui: &Ui,
    block: &Block,
    resp: &egui::Response,
    pos: egui::Pos2,
    t: &Tokens,
    page: Option<notecraft_model::Dir>,
    zoom: f32,
) -> Option<String> {
    if !is_writable(block) {
        return None;
    }
    let z = zoom.max(0.01);
    if let Some(href) = preview::link_at_point(block, (pos - resp.rect.min) / z, resp.rect.width() / z, page) {
        return Some(href);
    }
    link_in(block, char_under(ui, block, resp, pos, t, page, zoom), page)
}

/// How wide the bullet or quote bar in front of a block is, so a click lands on the right
/// character of the text beside it.
fn lead_width(block: &Block) -> f32 {
    match block {
        Block::Item { depth, .. } => 8.0 + *depth as f32 * 18.0 + 22.0,
        Block::Quote(_, _) => 18.0,
        _ => 0.0,
    }
}

/// The room across for a line's words, once what goes in front of them (`lead`) and a quote's margins
/// are taken off, and how tall what goes in front is. That is measured without being shown, when it
/// changes, and only for a line with a formula.
fn words_room(ui: &mut Ui, block: &Block, i: usize, continued: Option<&Span>, row: egui::Layout, t: &Tokens, zoom: f32) -> (f32, f32) {
    let across = ui.available_width();
    if matches!(block, Block::Quote(..)) {
        return (across - preview::QUOTE_MARGIN.sum().x, 0.0);
    }
    if !preview::has_formula(block) || (!matches!(block, Block::Item { .. }) && tag_of(block).0.is_none()) {
        return (across, 0.0);
    }
    let id = egui::Id::new(("words-room", i));
    let now = (block.clone(), across, zoom);
    if let Some((_, room)) = ui.data(|d| d.get_temp::<((Block, f32, f32), (f32, f32))>(id)).filter(|(then, _)| *then == now) {
        return room;
    }
    let space = egui::UiBuilder::new().id_salt(("words-room", i)).max_rect(ui.available_rect_before_wrap()).layout(row).invisible();
    let mut unseen = ui.new_child(space);
    lead(&mut unseen, block, continued, t, zoom);
    let room = (unseen.available_width(), unseen.min_rect().height());
    ui.data_mut(|d| d.insert_temp(id, (now, room)));
    room
}

/// What goes in front of a block's words while it is written in, as when it is read: a list item's
/// bullet, number or box, then a tag's mark. Returns the new state of the to-do box if the user
/// ticked it.
fn lead(ui: &mut Ui, block: &Block, continued: Option<&Span>, t: &Tokens, zoom: f32) -> Option<bool> {
    let ticked = preview::item_lead(ui, block, continued, true, t, zoom);
    if let (Some(tag), _) = tag_of(block)
        && tag != Tag::ToDo
    {
        preview::tag_mark(ui, tag, t);
    }
    ticked
}

/// The blocks written back in the page's own format.
pub fn to_body(format: notecraft_model::PageFormat, blocks: &[Block]) -> String {
    match format {
        notecraft_model::PageFormat::Html => notecraft_formats::render::blocks_to_html(blocks),
        notecraft_model::PageFormat::Cmgfm => notecraft_formats::render::blocks_to_markdown(blocks),
    }
}

/// Whether a page can be written on as blocks: its own text must survive the trip through
/// them. A page NoteCraft wrote always does; one with markup the block model does not know
/// would lose that markup, so it stays read-only and the source pane is offered instead.
pub fn round_trips(format: notecraft_model::PageFormat, body: &str) -> bool {
    // Markup the block model cannot hold would be dropped on the way back out.
    if format == notecraft_model::PageFormat::Html && notecraft_formats::html::unsupported_tag(body).is_some() {
        return false;
    }
    // The boxes are part of the text, so they have to come back as they went in.
    let (blocks, boxes) = notecraft_formats::boxes::read(format, body);
    let written = notecraft_formats::boxes::write(format, &blocks, boxes.as_deref());
    notecraft_formats::boxes::read(format, &written) == (blocks, boxes)
}

#[cfg(test)]
mod code_keys_tests {
    use super::{code_indent_unit, code_newline, code_tab_by};

    /// Issue #898: the indent step is two spaces for YAML, JSON and Markdown, four elsewhere.
    #[test]
    fn the_indent_step_follows_the_language() {
        for lang in ["yaml", "yml", "json", "md", "markdown", "123|yaml"] {
            assert_eq!(code_indent_unit(lang), 2, "{lang}");
        }
        for lang in ["", "rust", "python", "123|rust", "toml"] {
            assert_eq!(code_indent_unit(lang), 4, "{lang}");
        }
    }

    /// CodeRabbit on #926: at a soft wrap one character place is both the end of a row and the
    /// start of the next; which one the caret is on is kept, so Up from the second row's start
    /// does not count as being on the first row.
    #[test]
    fn the_row_at_a_soft_wrap_follows_the_caret_s_side() {
        let ctx = egui::Context::default();
        let mut galley = None;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let job = egui::text::LayoutJob::simple(
                "alpha beta gamma delta epsilon zeta eta theta".into(),
                egui::FontId::monospace(14.0),
                egui::Color32::WHITE,
                120.0,
            );
            galley = Some(ui.fonts_mut(|f| f.layout_job(job)));
        });
        out.textures_delta.clear();
        let galley = galley.expect("laid out");
        assert!(galley.rows.len() > 2, "it wraps");
        let start = galley.rows[0].char_count_including_newline().0;
        let drawn = (galley.clone(), egui::Pos2::ZERO);
        let next_row = egui::text::CCursor { index: egui::text::CharIndex(start), prefer_next_row: true };
        let this_row = egui::text::CCursor { index: egui::text::CharIndex(start), prefer_next_row: false };
        let text: String = galley.text().to_string();
        assert!(!super::caret_on_edge_row(&text, next_row, Some(&drawn), false), "the start of the second row is not the first row");
        assert!(super::caret_on_edge_row(&text, this_row, Some(&drawn), false), "the end of the first row is");
    }

    /// The step follows the language: two spaces at a time in YAML, over a caret or the lines
    /// selected, and Shift+Tab takes two back.
    #[test]
    fn tab_steps_by_the_language_s_indent() {
        let unit = code_indent_unit("yaml");
        assert_eq!(code_tab_by("a:", 0, 0, false, unit), ("  a:".to_string(), (2, 2)));
        assert_eq!(code_tab_by("a:\nb:", 0, 4, false, unit).0, "  a:\n  b:");
        assert_eq!(code_tab_by("    a:", 6, 6, true, unit), ("  a:".to_string(), (4, 4)));
    }

    /// Enter keeps the line's indent, and goes one step deeper after an opening bracket or a
    /// YAML key. What was selected is replaced.
    #[test]
    fn enter_keeps_the_indent_and_opens_a_bracket() {
        let text = "fn main() {\n    let x = 1;";
        let end = text.chars().count();
        assert_eq!(code_newline(text, (end, end), "rust"), ("fn main() {\n    let x = 1;\n    ".to_string(), end + 5));
        let open = "fn main() {".chars().count();
        let (out, at) = code_newline(text, (open, open), "rust");
        assert_eq!(out, "fn main() {\n    \n    let x = 1;");
        assert_eq!(at, open + 5);
        assert_eq!(code_newline("  [", (3, 3), "json"), ("  [\n    ".to_string(), 8));
        assert_eq!(code_newline("sync:", (5, 5), "yaml"), ("sync:\n  ".to_string(), 8));
        assert_eq!(code_newline("sync:", (5, 5), "rust"), ("sync:\n".to_string(), 6), "a colon opens nothing outside YAML");
        assert_eq!(code_newline("  abc", (3, 5), "rust"), ("  a\n  ".to_string(), 6), "the selection goes");
    }
}

#[cfg(test)]
mod tests {
    use super::code_tab;

    /// Issue #1324: a cell takes formatted paragraphs only when no line is lost on the way.
    #[test]
    fn a_cell_takes_a_formatted_paste_only_with_all_its_lines() {
        for (html, text, fits) in [
            ("<p>x <b>y</b></p>", "x y", true),
            ("<p>x</p><p><b>y</b></p>", "x\n\ny", true),
            ("<p>x</p>\n<p><b>y</b></p>\n", "x\r\ny\r\n", true),
            ("<div><div>x</div><div><b>y</b></div></div>", "x\ny", true),
            // A break that does not show: at the end of a paragraph, and after a browser's copy.
            ("<p>x<br></p><p><b>y</b></p><br class=\"Apple-interchange-newline\">", "x\n\ny", true),
            ("<p><br><b>x</b></p>", "\nx", false),
            ("<p>x<br><b>y</b></p>", "x\ny", false),
            ("<p>x<br><br></p><p><b>y</b></p>", "x\n\n\ny", false),
            ("<p>x</p><p><br><b>y</b></p>", "x\n\ny", false),
            ("<p>x</p><p><br></p><p><b>y</b></p>", "x\n\ny", false),
            ("<p>x</p><p>&nbsp;</p><p><b>y</b></p>", "x\n\ny", false),
            ("<p>x</p><p><b>y</b></p>", "x\n\n\ny", false),
            ("<p><b>x</b></p>", "x\n\n", false),
            ("<ul><li>x</li></ul>", "x", false),
            ("", "", false),
        ] {
            assert_eq!(fits_in_a_cell(&pasted_blocks(pasted(html)), html, text), fits, "{html} {text:?}");
        }
    }

    /// Issue #898: Tab and Shift+Tab in a code block, on the text alone.
    #[test]
    fn code_tab_indents_to_the_next_stop_and_outdents_the_lines_selected() {
        // Tab at a caret pads to the next stop of four, from wherever on the line it is.
        assert_eq!(code_tab("ab", 0, 0, false), ("    ab".to_string(), (4, 4)));
        assert_eq!(code_tab("ab", 2, 2, false), ("ab  ".to_string(), (4, 4)));
        assert_eq!(code_tab("x\nab", 4, 4, false), ("x\nab  ".to_string(), (6, 6)));
        // Over a selection every line it touches is indented, and the selection follows.
        let (text, sel) = code_tab("a\nb\nc", 0, 3, false);
        assert_eq!(text, "    a\n    b\nc");
        assert_eq!(sel, (4, 11));
        // A selection ending at the start of a line leaves that line alone.
        assert_eq!(code_tab("a\nb\n", 0, 2, false).0, "    a\nb\n");
        // Shift+Tab takes up to one indent, or one tab, off each line the selection is on.
        assert_eq!(code_tab("      a\n\tb\n  c", 0, 13, true).0, "  a\nb\nc");
        // With only a caret, Shift+Tab outdents its own line; the caret keeps its place in the
        // words and lands at the line's start if it was inside the indent taken away.
        assert_eq!(code_tab("x\n    abc", 8, 8, true), ("x\nabc".to_string(), (4, 4)));
        assert_eq!(code_tab("x\n    abc", 4, 4, true), ("x\nabc".to_string(), (2, 2)));
        // A line with no indent stays as it is.
        assert_eq!(code_tab("abc", 1, 1, true), ("abc".to_string(), (1, 1)));
    }

    /// Where the stamp was drawn is read once per frame while the file watcher may be asking for
    /// a repaint from its own thread; reading the context inside another read of it froze the
    /// window when the two met.
    #[test]
    fn the_stamp_place_never_waits_on_a_repaint_from_another_thread() {
        let ctx = egui::Context::default();
        crate::testing_context::under_repaint_storm(&ctx, std::time::Duration::from_secs(2), |ctx| {
            assert_eq!(super::stamp_place(ctx), None);
        });
    }

    /// A composing keyboard sends a word as a commit once it is final (Android's soft keyboard,
    /// a desktop input method). In a right-to-left paragraph the word goes in once, at the caret.
    /// Issue #846: the editor writes each kind of block in the colour it is finished in.
    #[test]
    fn a_block_is_written_in_the_colour_it_is_finished_in() {
        let tokens = crate::theme::Theme::DEFAULT.tokens();
        let paragraph = |text: &str| Block::Paragraph(super::parse_inline(text), Vec::new());
        let blocks = vec![
            paragraph("Thursday, 10 December 2026, 16:55"),
            Block::Heading { level: 2, spans: super::parse_inline("Goals"), emoji: Vec::new() },
            paragraph("Ship it"),
            Block::Quote(super::parse_inline("Quality is not negotiable."), Vec::new()),
        ];
        let ctx = egui::Context::default();
        let mut seen = Vec::new();
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            seen = (0..blocks.len()).map(|i| super::finished_colour(ui, &blocks, i, &tokens)).collect();
            seen.push(ui.style().visuals.text_color());
        });
        frame.textures_delta.clear();
        let text = seen.pop().expect("egui's text colour");
        assert_eq!(seen, vec![tokens.muted, tokens.strong, text, tokens.muted], "stamp, heading, paragraph, quote");
    }

    #[test]
    fn a_composing_keyboards_commit_types_into_a_right_to_left_paragraph() {
        let ctx = egui::Context::default();
        let tokens = crate::theme::Theme::DEFAULT.tokens();
        let id = egui::Id::new("rtl-commit");
        let start = "\u{645}\u{631}\u{62d}\u{628}\u{627} ";
        let end = start.chars().count();
        let mut caret = super::Caret {
            block: 0,
            text: start.to_string(),
            focus: true,
            selection: (end, end),
            place: Some(end),
            cell: None,
            span: None,
            inline: None,
        };
        let word = "\u{633}\u{644}\u{627}\u{645}";
        let composing = vec![
            egui::Event::Ime(egui::ImeEvent::Preedit { text: word.into(), active_range_chars: None }),
            egui::Event::Ime(egui::ImeEvent::Commit(word.into())),
        ];
        for events in [Vec::new(), composing, Vec::new()] {
            let input = egui::RawInput { events, ..Default::default() };
            let mut frame = ctx.run_ui(input, |ui| {
                crate::fonts::install_once(ui.ctx());
                super::write_rtl(ui, &mut caret, (16.0, tokens.text, &notecraft_model::StyleSet::default().normal), &tokens, id, None);
            });
            frame.textures_delta.clear();
        }
        assert_eq!(caret.text, format!("{start}{word}"), "the committed word is typed once, at the caret");
    }

    /// The cursor is lit from the moment the caret is put somewhere, for the first half of each
    /// blink, and the window is woken when that changes.
    #[test]
    fn a_placed_cursor_is_lit_at_once_and_blinks_from_then() {
        assert_eq!(super::blink_phase(0.0, 0.5, 0.5), (true, 0.5));
        assert_eq!(super::blink_phase(0.25, 0.5, 0.5), (true, 0.25));
        assert_eq!(super::blink_phase(0.75, 0.5, 0.5), (false, 0.25));
        assert_eq!(super::blink_phase(1.0, 0.5, 0.5), (true, 0.5));
    }

    use super::*;
    use notecraft_model::PageFormat;

    fn blocks(md: &str) -> Vec<Block> {
        notecraft_formats::markdown::parse(md)
    }

    /// Issue #540: an address typed in brackets or quotes is linked without them, and a picture
    /// earlier in the line counts as one character when looking for links and code.
    #[test]
    fn a_typed_address_leaves_its_brackets_and_counts_a_picture_once() {
        let at = |md: &str, text: &str| {
            let blocks = blocks(md);
            let n = text.chars().count();
            let caret =
                Caret { block: 0, text: text.to_string(), focus: true, selection: (n, n), place: Some(n), cell: None, span: None, inline: None };
            url_before_caret(&blocks, &caret).map(|(a, b, href)| (text.chars().skip(a).take(b - a).collect::<String>(), href))
        };
        for (typed, words) in [
            ("see (https://a.test/x)", "https://a.test/x"),
            ("see \"https://a.test/x\"", "https://a.test/x"),
            ("see <www.a.test>", "www.a.test"),
            ("see [https://a.test/x].", "https://a.test/x"),
            ("see \u{201c}https://a.test/x\u{201d}", "https://a.test/x"),
            ("see (https://a.test/x_(y))", "https://a.test/x_(y)"),
        ] {
            let found = at(typed, typed).unwrap_or_else(|| panic!("{typed}: an address"));
            assert_eq!(found.0, words, "{typed}");
        }
        assert!(at("(", "(").is_none(), "nothing but the bracket");
        // A picture before a typed address: its words for a screen reader are not counted, so
        // the link that follows it is still seen as a link, and plain words after it are not.
        let md = "![a long description](p.png) [https://b.test](https://b.test)";
        let blocks = blocks(md);
        let inline = InlineEdit::new(&blocks[0], true);
        let text = inline.text().to_string();
        let n = text.chars().count();
        let caret =
            Caret { block: 0, text: text.clone(), focus: true, selection: (n, n), place: Some(n), cell: None, span: None, inline: Some(inline) };
        assert!(url_before_caret(&blocks, &caret).is_none(), "already a link: {text:?}");
    }

    /// Issue #163: the Link dialog finds the link the caret is in, writes one that reads back as
    /// a link, and will not link to a script.
    #[test]
    fn links_are_found_written_and_checked() {
        let line = "see [the plan](https://example.test/a) and ![pic](assets/p.png) here";
        let (start, end, words, address) = link_at(line, 7, 7).expect("the caret is in the link");
        assert_eq!((words.as_str(), address.as_str()), ("the plan", "https://example.test/a"));
        assert_eq!(line.chars().skip(start).take(end - start).collect::<String>(), "[the plan](https://example.test/a)");
        assert!(link_at(line, 0, 2).is_none(), "not in a link");
        assert!(link_at(line, 46, 46).is_none(), "a picture is not a link");
        assert!(link_at(line, 2, 7).is_none(), "a selection running out of the link is not in it");

        assert_eq!(link_markup("the plan", " https://example.test/a b "), "[the plan](https://example.test/a%20b)");
        assert_eq!(link_markup("", "https://example.test"), "[https://example.test](https://example.test)", "no words: the address shows");
        assert_eq!(link_markup("a [b] c", "x(1)"), "[a b c](x%281%29)");
        let spans = notecraft_formats::markdown::parse(&link_markup("go [now]", "../other page/")).remove(0);
        let Block::Paragraph(spans, _) = spans else { panic!("a paragraph") };
        assert_eq!(spans.len(), 1, "one link: {spans:?}");
        assert_eq!(spans[0].link.as_deref(), Some("../other%20page/"));

        for ok in ["https://example.test", "mailto:a@example.test", "../page/", "notecraft:/book/s/p?id=1"] {
            assert!(linkable_address(ok), "{ok}");
        }
        for bad in ["", "  ", "javascript:alert(1)", "JavaScript:x", "data:text/html,x", "vbscript:x", "a\nb"] {
            assert!(!linkable_address(bad), "{bad:?}");
        }
    }

    /// Issue #1268: a file's name keeps every mark as words, including ones a file system may
    /// not allow (`*`, `\`), which the dialog tests cannot create on every platform.
    #[test]
    fn a_file_link_keeps_the_name_as_words() {
        let spans = parse_inline(&file_link_markup("$5$ *take* `two` _mix_ \\ a [b].mp3", "assets/x.mp3"));
        assert_eq!(spans.len(), 1, "one run of words: {spans:?}");
        assert_eq!(spans[0].text, "$5$ *take* `two` _mix_ \\ a b.mp3", "every mark kept, the brackets left out");
        assert!(!spans[0].math && !spans[0].italic && !spans[0].code, "plain words: {spans:?}");
        assert_eq!(spans[0].link.as_deref(), Some("assets/x.mp3"));
    }

    /// Issue #540: a web address typed then followed by a space becomes a link, its display
    /// text kept, with trailing punctuation left out of the link and literal in code.
    #[test]
    fn a_typed_web_address_becomes_a_link_when_a_space_follows() {
        let typed = "see https://example.test/a. ";
        let end = typed.chars().count();
        let mut caret =
            Caret { block: 0, text: typed.to_string(), focus: true, selection: (end, end), place: None, cell: None, span: None, inline: None };
        let mut block = blocks("see https://example.test/a.").remove(0);
        assert!(autolink_typed(&mut caret, &block), "the address before the space is linked");

        caret.write(&mut block);
        let Block::Paragraph(spans, _) = &block else { panic!("a paragraph") };
        let linked: Vec<_> = spans.iter().filter(|s| s.link.is_some()).collect();
        assert_eq!(linked.len(), 1, "one link: {spans:?}");
        assert_eq!(linked[0].text, "https://example.test/a", "the period stays out of the link");
        assert_eq!(linked[0].link.as_deref(), Some("https://example.test/a"));

        let mut plain = Caret { text: "no space yet https://example.test".into(), selection: (33, 33), ..caret.clone() };
        assert!(!autolink_typed(&mut plain, &block), "nothing happens until a space is typed");
    }

    /// Issue #540 review: an address already inside a link is left alone, so its target is kept.
    #[test]
    fn an_address_inside_a_link_is_not_linked_again() {
        let block = blocks("[https://example.test/x](https://example.test/x)").remove(0);
        let typed = "https://example.test/x ";
        let end = typed.chars().count();
        let mut caret =
            Caret { block: 0, text: typed.to_string(), focus: true, selection: (end, end), place: None, cell: None, span: None, inline: None };
        assert!(!autolink_typed(&mut caret, &block), "the link keeps its own target");
    }

    /// Review of #592: an address typed inside inline code stays literal code, not a link.
    #[test]
    fn an_address_inside_code_is_not_linked() {
        let block = blocks("use `https://example.test/x` here").remove(0);
        let typed = "use https://example.test/x ";
        let end = typed.chars().count();
        let mut caret =
            Caret { block: 0, text: typed.to_string(), focus: true, selection: (end, end), place: None, cell: None, span: None, inline: None };
        assert!(!autolink_typed(&mut caret, &block), "code stays code");
    }

    /// Issue #540: a web address inside a code span is not linked.
    #[test]
    fn an_address_inside_a_code_span_is_not_linked() {
        // The block has a code span containing the URL.
        let block = blocks("`https://example.test/code`").remove(0);
        let typed = "https://example.test/code ";
        let end = typed.chars().count();
        let mut caret =
            Caret { block: 0, text: typed.to_string(), focus: true, selection: (end, end), place: None, cell: None, span: None, inline: None };
        assert!(!autolink_typed(&mut caret, &block), "URL inside code span should not be linked");
    }

    /// Issue #165: the Format Painter picks up the formatting at the caret and puts exactly that
    /// on other words: what the source has goes on, what it has not comes off, the words stay.
    #[test]
    fn the_format_painter_copies_formatting_and_keeps_words() {
        let text = "**Big** plain *slanted*";
        let bold = style_at(text, (3, 3)).expect("a style in the bold word");
        assert!(bold.bold && !bold.italic && bold.text.is_empty(), "{bold:?}");
        let plain = style_at(text, (9, 9)).expect("a style in the plain word");
        assert!(!plain.bold && !plain.italic);

        // "plain" (characters 8..13 of the text) takes the bold word's formatting.
        let (painted, caret) = paint_source_selection(text, (8, 13), &bold).expect("painted");
        let spans = parse_inline(&painted);
        let words: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(words, "Big plain slanted", "the words are the same: {painted}");
        assert!(spans.iter().filter(|s| s.text.contains("plain")).all(|s| s.bold), "plain is bold now: {painted}");
        assert!(spans.iter().filter(|s| s.text.contains("slanted")).all(|s| s.italic && !s.bold), "slanted is untouched: {painted}");
        let before: String = painted.chars().take(caret.0).collect();
        assert!(before.trim_end_matches('*').ends_with("plain"), "the caret is after the painted words: {before:?}");

        // The plain formatting takes the italic off "slanted".
        let start = text.find("*slanted").expect("slanted");
        let (painted, _) = paint_source_selection(text, (start, text.chars().count()), &plain).expect("painted");
        assert!(parse_inline(&painted).iter().all(|s| !s.italic), "italic came off: {painted}");
        assert!(painted.contains("slanted"));
    }

    /// Issue #171: Table > Sort moves whole rows by one column, keeps the heading on top,
    /// compares numbers as numbers and puts empty cells last.
    #[test]
    fn a_table_sorts_whole_rows_by_one_column() {
        let mut b = blocks("| Name | Amount |\n|---|---|\n| pear | 1,200 |\n| Apple | 30 |\n|  | 5 |\n| banana | $40 |\n").remove(0);
        let column = |b: &Block, c: usize| -> Vec<String> {
            let Block::Table { rows, .. } = b else { panic!("a table") };
            rows.iter().map(|r| r[c].iter().map(|s| s.text.as_str()).collect::<String>()).collect()
        };
        assert!(sort_table(&mut b, 0, None, false));
        assert_eq!(column(&b, 0), ["Apple", "banana", "pear", ""], "words without regard to case, the empty cell last");
        assert_eq!(column(&b, 1), ["30", "$40", "1,200", "5"], "each row kept together");
        assert!(sort_table(&mut b, 0, None, true));
        assert_eq!(column(&b, 0), ["pear", "banana", "Apple", ""], "descending, the empty cell still last");

        assert!(sort_table(&mut b, 1, None, false));
        assert_eq!(column(&b, 1), ["5", "30", "$40", "1,200"], "numbers as numbers, not as words");
        let Block::Table { head, .. } = &b else { panic!("a table") };
        assert_eq!(head[0].iter().map(|s| s.text.as_str()).collect::<String>(), "Name", "the heading stays on top");
        assert!(!sort_table(&mut b, 1, None, false), "already in that order: nothing moves");

        // Only the picked rows (table rows 2 to 3, which count the heading as 0).
        assert!(sort_table(&mut b, 1, Some((2, 3)), true));
        assert_eq!(column(&b, 1), ["5", "$40", "30", "1,200"], "only the picked rows turned round");
    }

    /// Issue #170: a sort says where each row went, so what is kept for a row can follow it.
    #[test]
    fn a_sort_reports_where_each_row_went() {
        let mut b = blocks("| N |\n|---|\n| c |\n| a |\n| b |\n").remove(0);
        // Table rows count the heading as 0: c is row 1, a row 2, b row 3.
        assert_eq!(sort_table_rows(&mut b, 0, None, false), Some(vec![0, 2, 3, 1]), "a, b, c: rows 2, 3 and 1 before");
        assert_eq!(sort_table_rows(&mut b, 0, None, false), None, "already in order");
        assert_eq!(sort_table_rows(&mut b, 0, Some((2, 3)), true), Some(vec![0, 1, 3, 2]), "only the picked rows");
    }

    #[test]
    fn mixed_decimal_and_percentage_values_sort_by_magnitude() {
        let mut b = blocks("| Value | Label |\n|---|---|\n| 50% | percent |\n| 2 | two |\n| 1 | one |\n| -10% | negative |\n").remove(0);
        assert!(sort_table(&mut b, 0, None, false));
        let Block::Table { rows, .. } = b else { panic!("a table") };
        let labels: Vec<_> = rows.iter().map(|row| row[1][0].text.as_str()).collect();
        assert_eq!(labels, ["negative", "percent", "one", "two"]);
    }

    #[test]
    fn single_rich_paragraph_replaces_the_caret_selection_inline() {
        let mut doc = blocks("left **old** right");
        let mut caret = Some(Caret {
            block: 0,
            text: "left old right".into(),
            focus: false,
            selection: (8, 5),
            place: None,
            cell: None,
            span: None,
            inline: None,
        });
        paste_at(&mut doc, &mut caret, 0, blocks("*new*"));
        assert_eq!(doc.len(), 1);
        assert_eq!(notecraft_formats::render::blocks_to_html(&doc).trim(), "<p>left <i>new</i> right</p>");
        assert_eq!(caret.unwrap().selection, (8, 8));
    }

    #[test]
    fn numbers_sort_before_words() {
        let mut b = blocks("| A |\n|---|\n| zed |\n| 7 |\n| alpha |\n| -2.5 |\n").remove(0);
        assert!(sort_table(&mut b, 0, None, false));
        let Block::Table { rows, .. } = &b else { panic!("a table") };
        let got: Vec<String> = rows.iter().map(|r| r[0].iter().map(|s| s.text.as_str()).collect()).collect();
        assert_eq!(got, ["-2.5", "7", "alpha", "zed"]);
    }

    #[test]
    fn selection_fonts_follow_caret_and_mixed_unicode_text() {
        let text = "<span style=\"font-family: Example Sans; font-size: 18pt\">مرحبا</span> plain";
        let start = text.find("مرحبا").expect("text");
        let at = text[..start].chars().count();
        let selected = selection_fonts(text, (at, at + 3)).expect("selection");
        assert_eq!(selected.family, FontValue::Value(Some("Example Sans".to_string())));
        assert_eq!(selected.size, FontValue::Value(Some(18)));
        assert_eq!(selection_fonts(text, (at + 2, at + 2)), Some(selected));
        let mixed = selection_fonts(text, (0, text.chars().count())).expect("whole selection");
        assert_eq!(mixed.family, FontValue::Mixed);
        assert_eq!(mixed.size, FontValue::Mixed);
        assert!(selection_fonts("**abc**", (1, 4)).is_none());
    }

    #[test]
    fn selection_fonts_report_a_formula_size_for_a_whole_block() {
        // A cross-block selection reads each block's whole text (#1070): a sized formula
        // beside plain words is Mixed, and an unsized one still reports, not Unavailable.
        let mut spans = parse_inline("a $x^2$ z");
        assert!(format_span_range(&mut spans, 2..3, InlineFormat::Size(28)));
        let text = spans_to_editor(&spans);
        let whole = selection_fonts(&text, (0, text.chars().count())).expect("whole block");
        assert_eq!(whole.size, FontValue::Mixed);
        let plain = "a $x^2$ z";
        let whole = selection_fonts(plain, (0, plain.chars().count())).expect("whole block");
        assert_eq!(whole.size, FontValue::Value(None));
    }

    #[test]
    fn partial_source_selection_formats_nested_mixed_unicode_without_losing_marks() {
        let text = "a **مرحبا** z";
        let (formatted, selection) = format_source_selection(text, (5, 8), InlineFormat::Underline).expect("safe selection");
        let spans = parse_inline(&formatted);
        assert_eq!(spans.iter().map(|s| s.text.as_str()).collect::<String>(), "a مرحبا z");
        assert_eq!(spans.iter().filter(|s| s.underline).map(|s| s.text.as_str()).collect::<String>(), "رحب");
        assert!(spans.iter().filter(|s| s.underline).all(|s| s.bold));
        let (off, _) = format_source_selection(&formatted, selection, InlineFormat::Underline).expect("toggle");
        assert!(parse_inline(&off).iter().all(|s| !s.underline));
    }

    #[test]
    fn partial_source_selection_refuses_markup_boundaries_and_images() {
        assert!(format_source_selection("**abc**", (1, 4), InlineFormat::Underline).is_none());
        assert!(format_source_selection("a \u{fffc} b", (0, 3), InlineFormat::Underline).is_none());
    }

    #[test]
    fn partial_source_family_and_script_preserve_other_styles_and_selection_direction() {
        let text = "a **مرحبا** z";
        let (family, selection) = format_source_selection(text, (8, 5), InlineFormat::Family("Noto Sans".into())).expect("family");
        assert!(selection.0 > selection.1);
        let (script, _) = format_source_selection(&family, selection, InlineFormat::Superscript).expect("script");
        let spans = parse_inline(&script);
        assert_eq!(
            spans.iter().filter(|s| s.script == Some(notecraft_formats::markdown::Script::Superscript)).map(|s| s.text.as_str()).collect::<String>(),
            "رحب"
        );
        assert!(spans.iter().filter(|s| s.script.is_some()).all(|s| s.bold && s.font_family.as_deref() == Some("Noto Sans")), "{script}");
    }

    #[test]
    fn formatting_a_partial_unicode_selection_preserves_other_span_properties() {
        let mut spans = parse_inline("a **مرحبا** z");
        assert!(format_span_range(&mut spans, 3..6, InlineFormat::Underline));
        assert_eq!(spans.iter().map(|s| s.text.as_str()).collect::<String>(), "a مرحبا z");
        let underlined: String = spans.iter().filter(|s| s.underline).map(|s| s.text.as_str()).collect();
        assert_eq!(underlined, "رحب");
        assert!(spans.iter().filter(|s| s.underline).all(|s| s.bold));
        assert!(format_span_range(&mut spans, 3..6, InlineFormat::Underline));
        assert!(spans.iter().all(|s| !s.underline));
        assert_eq!(spans.iter().filter(|s| s.bold).map(|s| s.text.as_str()).collect::<String>(), "مرحبا");
    }

    #[test]
    fn formatting_mixed_runs_and_scripts_uses_one_consistent_toggle() {
        use notecraft_formats::markdown::Script;
        let mut spans = parse_inline("<u>a</u>b<sub>c</sub>");
        assert!(format_span_range(&mut spans, 0..3, InlineFormat::Underline));
        assert!(spans.iter().all(|s| s.underline));
        assert!(format_span_range(&mut spans, 1..3, InlineFormat::Superscript));
        assert_eq!(spans.iter().filter(|s| s.script == Some(Script::Superscript)).map(|s| s.text.as_str()).collect::<String>(), "bc");
        assert!(format_span_range(&mut spans, 1..3, InlineFormat::Superscript));
        assert!(spans.iter().all(|s| s.script.is_none()));
    }

    #[test]
    fn sizing_and_family_only_change_selected_text_and_ignore_atomic_content() {
        let mut spans = vec![
            Span { text: "ab".into(), link: Some("target".into()), ..Span::default() },
            Span { text: "picture".into(), image: Some("image.png".into()), ..Span::default() },
            Span { text: "cd".into(), ..Span::default() },
        ];
        assert!(format_span_range(&mut spans, 1..4, InlineFormat::Size(18)));
        assert!(format_span_range(&mut spans, 1..4, InlineFormat::Family("Noto Sans".into())));
        assert_eq!(spans.iter().filter(|s| s.font_size == Some(18)).map(|s| s.text.as_str()).collect::<String>(), "bc");
        assert!(spans.iter().filter(|s| s.font_size == Some(18)).all(|s| s.font_family.as_deref() == Some("Noto Sans")));
        assert_eq!(spans.iter().find(|s| s.image.is_some()).and_then(|s| s.font_size), None);
        assert!(spans.iter().filter(|s| s.text == "a" || s.text == "b").all(|s| s.link.as_deref() == Some("target")));
        assert!(!format_span_range(&mut spans, 2..3, InlineFormat::Underline));
    }

    #[test]
    fn sizing_a_formula_sizes_the_whole_span_and_round_trips() {
        let mut spans = parse_inline("a $x^2$ z");
        // A selection touching only part of the formula still sizes all of it (#1070).
        assert!(format_span_range(&mut spans, 2..3, InlineFormat::Size(28)));
        let maths: Vec<&Span> = spans.iter().filter(|s| s.math).collect();
        assert_eq!(maths.len(), 1);
        assert_eq!((maths[0].text.as_str(), maths[0].font_size), ("x^2", Some(28)));
        assert!(spans.iter().filter(|s| !s.math).all(|s| s.font_size.is_none()));
        assert_eq!(FontSelection::from_spans(maths.iter().copied()).size, FontValue::Value(Some(28)));
        let original = vec![Block::Paragraph(spans, Vec::new())];
        for format in [PageFormat::Html, PageFormat::Cmgfm] {
            let body = to_body(format, &original);
            assert_eq!(preview::blocks_for(format, &body), original, "{format:?}: {body}");
        }
    }

    #[test]
    fn sizing_adjacent_formulae_keeps_their_boundaries() {
        // Two formulae side by side, then two ordinary runs: sizing all of them must not
        // concatenate the formulae into one, while the words still merge into one run.
        let spans = vec![
            Span { text: "x".into(), math: true, ..Span::default() },
            Span { text: "y".into(), math: true, ..Span::default() },
            Span { text: "a".into(), ..Span::default() },
            Span { text: "a".into(), ..Span::default() },
        ];
        let mut edit = InlineEdit::from_spans(&spans);
        assert!(edit.format("", (0, 4), InlineFormat::Size(28)).is_some());
        let maths: Vec<&Span> = edit.spans().iter().filter(|s| s.math).collect();
        assert_eq!(maths.len(), 2);
        assert_eq!((maths[0].text.as_str(), maths[0].font_size), ("x", Some(28)));
        assert_eq!((maths[1].text.as_str(), maths[1].font_size), ("y", Some(28)));
        let words: Vec<&Span> = edit.spans().iter().filter(|s| !s.math).collect();
        assert_eq!(words.len(), 1);
        assert_eq!((words[0].text.as_str(), words[0].font_size), ("aa", Some(28)));
    }

    #[test]
    fn partial_styles_round_trip_through_both_page_formats() {
        let mut spans = parse_inline("a **مرحبا** z");
        assert!(format_span_range(&mut spans, 3..6, InlineFormat::Underline));
        assert!(format_span_range(&mut spans, 3..6, InlineFormat::Family("Noto Sans".into())));
        assert!(format_span_range(&mut spans, 3..6, InlineFormat::Size(18)));
        let original = vec![Block::Paragraph(spans, Vec::new())];
        for format in [PageFormat::Html, PageFormat::Cmgfm] {
            let body = to_body(format, &original);
            assert_eq!(preview::blocks_for(format, &body), original, "{format:?}: {body}");
        }
    }

    /// A format over a selection that runs across blocks takes each block's covered words,
    /// leaves the rest of the page alone, and keeps the selection's ends on the same words.
    #[test]
    fn a_format_runs_across_the_blocks_a_selection_covers() {
        let words = |b: &Block| spans_of(b).unwrap_or(&[]).iter().map(|s| s.text.as_str()).collect::<String>();
        let mut b = blocks("one two\n\n#idea three four\n\nfive six\n");
        let first = block_text(&b[0]);
        let second = block_text(&b[1]);
        let across = Across { from: (0, first.len() / 2), to: (1, second.len() / 2) };
        let next = format_across(&mut b, across, InlineFormat::Size(18)).expect("formatted");
        // Both edge blocks took the size on their covered words; the block below did not.
        for (index, sized) in [(0usize, true), (1, true), (2, false)] {
            let hit = spans_of(&b[index]).unwrap_or(&[]).iter().any(|s| s.font_size == Some(18));
            assert_eq!(hit, sized, "block {index}");
        }
        // No word was lost or gained, and the tag marker is not words: it stays put.
        assert_eq!(words(&b[0]), "one two");
        assert_eq!(words(&b[1]), "#idea three four");
        assert_eq!(words(&b[2]), "five six");
        assert_eq!(tag_of(&b[1]).0, Some(Tag::Idea));
        // The remapped ends still cover words in both blocks.
        assert!(next.covering(0, block_text(&b[0]).len()).is_some());
        assert!(next.covering(1, block_text(&b[1]).len()).is_some());
        // The same selection takes and loses a mark like it does inside one block.
        let bold = format_across(&mut b, next, InlineFormat::Bold).expect("bold");
        assert!(format_across(&mut b, bold, InlineFormat::Bold).is_some());
        assert!(matches!(&b[2], Block::Paragraph(spans, _) if spans.iter().all(|s| !s.bold)));
    }

    /// The bands a cross-paragraph selection paints are measured in the words on the
    /// page, not in the editable text's marks: `**`, `[x](y)` and the `#tag` marker are
    /// not drawn, so a byte of one is not a byte of the other.
    #[test]
    fn a_covering_range_maps_to_the_drawn_words() {
        // A link and bold marks lengthen the editable text; the drawn words do not have them.
        let block = blocks("see [the format page](../format-ideas/) and **this** too").remove(0);
        let whole = block_text(&block);
        let drawn = "see the format page and this too";
        // From the "and" to the end of the line.
        let start = whole.match_indices("and **this**").next().expect("the words").0;
        let (a, b) = drawn_covering(&block, start, whole.len()).expect("covered");
        assert_eq!(&drawn[a..b], "and this too");
        // The whole line covers every drawn word, marks and all.
        let (a, b) = drawn_covering(&block, 0, whole.len()).expect("covered");
        assert_eq!(&drawn[a..b], drawn);

        // A tag marker is not words either.
        let block = blocks("#idea hello world").remove(0);
        let whole = block_text(&block);
        let start = whole.match_indices("world").next().expect("the words").0;
        let (a, b) = drawn_covering(&block, start, whole.len()).expect("covered");
        assert_eq!(&"hello world"[a..b], "world");
    }

    /// `Across` endpoints count caret characters; `block_text` also holds the tag
    /// marker and an image's markup, which the caret's text does not.
    #[test]
    fn a_caret_position_maps_back_into_the_block_text() {
        let plain = blocks("plain words").remove(0);
        assert_eq!(byte_of_caret(&plain, 3), byte_of_char(&block_text(&plain), 3));

        let tagged = blocks("#idea hello").remove(0);
        let whole = block_text(&tagged);
        assert_eq!(byte_of_caret(&tagged, 0), byte_of_char(&whole, "#idea ".len()));
        assert_eq!(byte_of_caret(&tagged, 5), byte_of_char(&whole, "#idea ".len() + 5));

        let imaged = blocks("before ![a picture](assets/picture.png) after").remove(0);
        // Caret position 8 is just past the image's one caret character.
        let whole = block_text(&imaged);
        assert_eq!(byte_of_caret(&imaged, 8), whole.find(" after").expect("the words"));
    }

    #[test]
    fn inline_images_are_one_logical_caret_character() {
        let mut block = blocks("before ![a picture](assets/picture.png) after").remove(0);

        assert_eq!(caret_text(&block), "before \u{fffc} after");

        set_caret_text(&mut block, "before \u{fffc} and after");
        assert_eq!(block_text(&block), "before ![a picture](assets/picture.png) and after");

        set_caret_text(&mut block, "before  after");
        assert_eq!(block_text(&block), "before  after");
    }

    #[test]
    fn arrow_navigation_crosses_an_inline_image_without_selecting_it() {
        let text = "before \u{fffc} after";
        let image = text.chars().position(|c| c == INLINE_IMAGE_CHAR).unwrap();
        let range = egui::text::CCursorRange::two(egui::text::CCursor::new(image), egui::text::CCursor::new(image + 1));

        assert_eq!(inline_image_arrow_target(text, image, true), Some(image + 1));
        assert_eq!(inline_image_arrow_target(text, image + 1, false), Some(image));
        assert_eq!(inline_image_navigation_edge(text, range, true), Some(image + 1));
        assert_eq!(inline_image_navigation_edge(text, range, false), Some(image));
    }

    #[test]
    fn vertical_navigation_skips_a_whole_block_image() {
        let blocks = blocks("one\n\n![a picture](assets/picture.png)\n\nthree");
        assert_eq!(blocks.iter().filter(|b| matches!(b, Block::Image { .. })).count(), 1);
        assert_eq!(adjacent_writable(&blocks, 0, true, ""), Some(2));
        assert_eq!(adjacent_writable(&blocks, 2, false, ""), Some(0));
    }

    #[test]
    fn whole_block_image_has_a_caret_boundary_before_it() {
        let blocks = blocks("one\n\n![a picture](assets/picture.png)\n\nthree");
        assert_eq!(next_whole_block_image(&blocks, 0, ""), Some(1));
        assert_eq!(previous_whole_block_image(&blocks, 2, ""), Some(1));
        assert_eq!(previous_writable_block(&blocks, 1, ""), Some(0));
        assert_eq!(next_writable_block(&blocks, 1, ""), Some(2));
        assert_eq!(next_whole_block_image(&blocks, 2, ""), None);
    }

    /// Issue #1068: the caret keeps one edit for its visit to a line and writes the line after
    /// every key. A tagged line must keep exactly one marker however many times it is written,
    /// and the caret's text must never take the marker in as words.
    #[test]
    fn a_tagged_line_keeps_one_marker_while_the_caret_writes_it_again_and_again() {
        let caret_on = |block: &Block| Caret {
            block: 0,
            text: caret_text(block),
            focus: true,
            selection: (0, 0),
            place: None,
            cell: None,
            span: None,
            inline: None,
        };
        for tag in [Tag::Important, Tag::Question, Tag::Idea] {
            // A tag put on an empty line, then words typed one key at a time.
            let mut lines = vec![Block::Paragraph(Vec::new(), Vec::new())];
            assert!(set_tag(&mut lines, 0, tag));
            let mut caret = caret_on(&lines[0]);
            assert_eq!(caret.text, "", "{tag:?}: the marker is not words");
            for typed in ["q", "qw", "qwe"] {
                caret.text = typed.to_string();
                caret.write(&mut lines[0]);
                assert_eq!(block_text(&lines[0]), format!("{}{typed}", tag.marker()), "{tag:?}");
                assert_eq!(caret.text, typed, "{tag:?}: the caret's text stays the words");
            }

            // Words typed on a line that already carries the tag.
            let mut lines = blocks(&format!("{}Words", tag.marker()));
            let mut caret = caret_on(&lines[0]);
            assert_eq!(caret.text, "Words");
            for typed in ["Wordsq", "Wordsqw"] {
                caret.text = typed.to_string();
                caret.write(&mut lines[0]);
                assert_eq!(block_text(&lines[0]), format!("{}{typed}", tag.marker()), "{tag:?}");
                assert_eq!(caret.text, typed, "{tag:?}");
            }
        }
    }

    /// Code and an equation are source, not words with marks: Markdown typed into them through
    /// the caret is kept as typed, key after key (a guard on the #1068 fix, which changed how
    /// the caret writes a line).
    #[test]
    fn markdown_typed_into_code_or_an_equation_through_the_caret_stays_as_typed() {
        for start in [Block::Code { lang: "rust".into(), text: "x".into(), emoji: Vec::new() }, Block::MathBlock("x".into(), Vec::new())] {
            let mut block = start;
            let mut caret =
                Caret { block: 0, text: caret_text(&block), focus: true, selection: (0, 0), place: None, cell: None, span: None, inline: None };
            for typed in ["x**a**", "x**a**`b`", "x**a**`b`c"] {
                caret.text = typed.to_string();
                caret.write(&mut block);
                assert_eq!(block_text(&block), typed, "{block:?}");
                assert_eq!(caret.text, typed, "{block:?}: the caret keeps the source too");
            }
        }
        // A code line that starts like a tag keeps that start when the caret writes it.
        let mut block = Block::Code { lang: String::new(), text: "#idea hi".into(), emoji: Vec::new() };
        let mut caret =
            Caret { block: 0, text: caret_text(&block), focus: true, selection: (0, 0), place: None, cell: None, span: None, inline: None };
        caret.text = format!("{}!", caret.text);
        caret.write(&mut block);
        assert_eq!(block_text(&block), "#idea hi!");
    }

    /// A direction mark in front of a tag stays in front of it when the caret writes the line,
    /// in words and in code alike, and a write that changes nothing keeps the line's start
    /// (review of #1068).
    #[test]
    fn the_caret_puts_back_exactly_what_it_left_out_of_a_line() {
        let caret_on = |block: &Block| Caret {
            block: 0,
            text: caret_text(block),
            focus: true,
            selection: (0, 0),
            place: None,
            cell: None,
            span: None,
            inline: None,
        };
        // A right-to-left tagged line keeps its mark, key after key.
        let mut line = blocks("\u{200F}#important \u{645}\u{631}").remove(0);
        let mut caret = caret_on(&line);
        assert_eq!(caret.text, "\u{645}\u{631}");
        for typed in ["\u{645}\u{631}x", "\u{645}\u{631}xy"] {
            caret.text = typed.to_string();
            caret.write(&mut line);
            assert_eq!(block_text(&line), format!("\u{200F}#important {typed}"));
        }
        // So does a code line that starts with a mark and a tag-like word.
        let mut code = Block::Code { lang: String::new(), text: "\u{200F}#idea hi".into(), emoji: Vec::new() };
        let mut caret = caret_on(&code);
        caret.text = "hi!".into();
        caret.write(&mut code);
        assert_eq!(block_text(&code), "\u{200F}#idea hi!");
        // Writing the same words again, as leaving the line does, keeps the start too.
        caret.write(&mut code);
        assert_eq!(block_text(&code), "\u{200F}#idea hi!");
        let mut fresh = caret_on(&code);
        fresh.write(&mut code);
        assert_eq!(block_text(&code), "\u{200F}#idea hi!", "a caret that changed nothing changes nothing");
    }

    /// A line read back from a page can hold only its tag, with no space after it. Words
    /// typed there go after the marker and a space, and a write that changes nothing leaves
    /// the line exactly as it was (review of #1068).
    #[test]
    fn words_typed_after_a_bare_tag_marker_are_kept_apart_from_it() {
        let caret_on = |block: &Block| Caret {
            block: 0,
            text: caret_text(block),
            focus: true,
            selection: (0, 0),
            place: None,
            cell: None,
            span: None,
            inline: None,
        };
        let mut line = blocks("#important\n").remove(0);
        assert_eq!(block_text(&line), "#important");
        let mut caret = caret_on(&line);
        assert_eq!(caret.text, "");
        caret.write(&mut line);
        assert_eq!(block_text(&line), "#important", "nothing typed, nothing changed");
        for typed in ["q", "qw"] {
            caret.text = typed.to_string();
            caret.write(&mut line);
            assert_eq!(block_text(&line), format!("#important {typed}"));
        }
        let mut code = Block::Code { lang: String::new(), text: "#idea".into(), emoji: Vec::new() };
        let mut caret = caret_on(&code);
        caret.text = "x".into();
        caret.write(&mut code);
        assert_eq!(block_text(&code), "#idea x");
    }

    /// The ribbon can put a tag on the line the caret is in. The caret's next write keeps
    /// it, in code as in words, because the caret reads the line's start again.
    #[test]
    fn a_tag_put_on_from_the_ribbon_survives_the_next_key() {
        for start in [Block::Code { lang: String::new(), text: String::new(), emoji: Vec::new() }, Block::Paragraph(Vec::new(), Vec::new())] {
            let mut lines = vec![start];
            let mut caret =
                Caret { block: 0, text: String::new(), focus: true, selection: (0, 0), place: None, cell: None, span: None, inline: None };
            caret.text = "hi".into();
            caret.write(&mut lines[0]);
            // What the app does for the Important button.
            assert!(set_tag(&mut lines, 0, Tag::Important));
            caret.text = caret_text(&lines[0]);
            assert_eq!(caret.text, "hi", "{:?}", lines[0]);
            caret.text = "hi!".into();
            caret.write(&mut lines[0]);
            assert_eq!(block_text(&lines[0]), "#important hi!", "{:?}", lines[0]);
        }
    }

    /// Words that look like a tag, typed by the person during one visit of the caret, stay
    /// as they were typed, key after key: in words and in code alike. The caret only puts
    /// back a tag it left off the line itself (review of #1068).
    #[test]
    fn a_tag_typed_by_hand_is_written_once() {
        let caret_on = |block: &Block| Caret {
            block: 0,
            text: caret_text(block),
            focus: true,
            selection: (0, 0),
            place: None,
            cell: None,
            span: None,
            inline: None,
        };
        let mut line = blocks("x").remove(0);
        let mut caret = caret_on(&line);
        for typed in ["#important hello", "#important hellox", "#important helloxy"] {
            caret.text = typed.to_string();
            caret.write(&mut line);
            assert_eq!(block_text(&line), typed);
        }
        let mut code = Block::Code { lang: String::new(), text: String::new(), emoji: Vec::new() };
        let mut caret = caret_on(&code);
        for typed in ["#", "#idea", "#idea ", "#idea x"] {
            caret.text = typed.to_string();
            caret.write(&mut code);
            assert_eq!(block_text(&code), typed);
            assert_eq!(caret.text, typed);
        }
        // The same at the start of a code line that already has words, and a write that
        // changes nothing adds nothing.
        let mut words_first = Block::Code { lang: String::new(), text: "abc".into(), emoji: Vec::new() };
        let mut typing = caret_on(&words_first);
        for typed in ["#idea abc", "#idea abcd", "#idea abcd"] {
            typing.text = typed.to_string();
            typing.write(&mut words_first);
            assert_eq!(block_text(&words_first), typed);
        }
        // The next visit reads a real tag off the line and leaves it there.
        let mut caret = caret_on(&code);
        assert_eq!(caret.text, "x");
        caret.text = "xy".into();
        caret.write(&mut code);
        assert_eq!(block_text(&code), "#idea xy");
    }

    /// A tag typed by hand at the start of a line is written once as typing goes on through
    /// the app, whose link check writes each key on a copy of the line first (review of
    /// #1068): the copy says nothing about what the view left off the real line.
    #[test]
    fn a_tag_typed_by_hand_stays_single_past_the_link_check() {
        let mut line = blocks("hello").remove(0);
        let mut caret =
            Caret { block: 0, text: caret_text(&line), focus: true, selection: (0, 0), place: None, cell: None, span: None, inline: None };
        for typed in ["#idea hello", "#idea hello!", "#idea hello!!"] {
            caret.text = typed.to_string();
            let end = typed.chars().count();
            caret.selection = (end, end);
            assert!(!autolink_typed(&mut caret, &line), "{typed}: no address here");
            caret.write(&mut line);
            assert_eq!(block_text(&line), typed);
            assert_eq!(caret.text, typed);
        }
    }

    /// The ribbon reads the caret's text again from a line it changed. A tag typed there by
    /// hand is the line's own from then on, and stays on as typing goes on (review of #1068).
    #[test]
    fn a_typed_tag_stays_when_the_caret_reads_its_line_again() {
        for kind in ["code", "h1", "quote"] {
            let mut page = blocks("hello");
            let mut caret =
                Caret { block: 0, text: caret_text(&page[0]), focus: true, selection: (0, 0), place: None, cell: None, span: None, inline: None };
            caret.text = "#idea hello".into();
            caret.write(&mut page[0]);
            assert_eq!(block_text(&page[0]), "#idea hello", "{kind}");
            assert!(set_kind(&mut page, 0, kind), "{kind}");
            caret.reload(&page[0]);
            assert_eq!(caret.text, caret_text(&page[0]), "{kind}");
            assert_eq!(caret.text, "hello", "{kind}: the marker is the line's tag now");
            caret.text = "!hello".into();
            caret.write(&mut page[0]);
            assert_eq!(block_text(&page[0]), "#idea !hello", "{kind}");
            caret.text = "!hello!".into();
            caret.write(&mut page[0]);
            assert_eq!(block_text(&page[0]), "#idea !hello!", "{kind}");
        }
    }

    /// A line changed under the caret (a tag put on from the ribbon) gets its new start
    /// back on the next key, never the start the caret saw before (review of #1068).
    #[test]
    fn a_line_changed_under_the_caret_keeps_its_new_start() {
        for start in [Block::Code { lang: String::new(), text: "#idea hi".into(), emoji: Vec::new() }, blocks("#idea hi").remove(0)] {
            let mut lines = vec![start];
            let mut caret =
                Caret { block: 0, text: caret_text(&lines[0]), focus: true, selection: (0, 0), place: None, cell: None, span: None, inline: None };
            caret.text = "hi!".into();
            caret.write(&mut lines[0]);
            assert_eq!(block_text(&lines[0]), "#idea hi!");
            // Important replaces Idea from the ribbon, as the app does it.
            assert!(set_tag(&mut lines, 0, Tag::Important));
            caret.text = caret_text(&lines[0]);
            caret.text.push('?');
            caret.write(&mut lines[0]);
            assert_eq!(block_text(&lines[0]), "#important hi!?", "{:?}", lines[0]);
        }
    }

    /// Code lines picked by the caret are found in the code's own text, which starts with a
    /// tag marker the caret's view leaves out (review of #1068).
    #[test]
    fn a_code_line_after_a_tagged_first_line_is_the_one_converted() {
        let mut lines = vec![Block::Code { lang: String::new(), text: "#idea one\ntwo".into(), emoji: Vec::new() }];
        let mut caret =
            Caret { block: 0, text: caret_text(&lines[0]), focus: true, selection: (4, 4), place: None, cell: None, span: None, inline: None };
        assert_eq!(caret.text, "one\ntwo");
        caret.selection = (4, 4);
        let selection = caret_selection_in_source(&lines[0], &caret);
        assert_eq!(selection, (10, 10));
        assert!(split_code_selection(&mut lines, 0, selection, "p"));
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(block_text(&lines[0]), "#idea one");
        assert!(matches!(lines[1], Block::Paragraph(..)), "{lines:?}");
        assert_eq!(block_text(&lines[1]), "two");
    }

    #[test]
    fn inline_image_mapping_preserves_tags() {
        let mut block = blocks("#important before ![a picture](assets/picture.png) after").remove(0);

        assert_eq!(caret_text(&block), "before \u{fffc} after");
        set_caret_text(&mut block, "before \u{fffc} now");
        assert_eq!(block_text(&block), "#important before ![a picture](assets/picture.png) now");
    }

    /// A click is measured against the words on the page; the caret lives in the text with
    /// its marks. The walk between the two is checked here against the text the renderer
    /// actually writes, character for character, so a click after a link lands in the word
    /// under the pointer and not a dozen characters before it.
    #[test]
    fn a_character_of_the_drawn_words_maps_to_the_same_one_with_the_marks() {
        let line = "see [the format page](../format-ideas/) and **this** too";
        let spans = parse_inline(line);
        let drawn: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(drawn, "see the format page and this too", "what the page shows");
        assert_eq!(spans_to_editor(&spans), line, "and what the caret writes in");

        // Every drawn character comes back as the same character in the marked line.
        let marked: Vec<char> = line.chars().collect();
        for (i, c) in drawn.chars().enumerate() {
            let at = over_marks(&spans, i);
            assert_eq!(marked.get(at), Some(&c), "drawn character {i} ({c:?}) landed on {at} in {line:?}");
        }
        // Past the last word is the end of the line, marks and all.
        assert_eq!(over_marks(&spans, drawn.chars().count()), marked.len());
        // The old way, measuring against the marked text, would have been this far out.
        let after_link = "see the format page".chars().count();
        assert_eq!(over_marks(&spans, after_link) - after_link, 20, "just past the link, the two texts are twenty characters apart");

        // A line with no marks at all maps one to one.
        let plain = parse_inline("just words");
        assert_eq!(over_marks(&plain, 5), 5);
    }

    #[test]
    fn a_table_copied_from_another_app_comes_back_as_a_table() {
        // What OneNote puts on the clipboard: a tab between cells, a newline between rows.
        let clip = "test\t\t\t\n\t\t\t\n\ttest\t\t\n";
        match pasted(clip) {
            Pasted::Table(rows) => {
                assert_eq!(rows.len(), 3, "three rows");
                assert!(rows.iter().all(|r| r.len() == 4), "every row four cells wide: {rows:?}");
                assert_eq!(rows.first().and_then(|r| r.first()).map(String::as_str), Some("test"));
                assert_eq!(rows.get(2).and_then(|r| r.get(1)).map(String::as_str), Some("test"));
            }
            other => panic!("expected a table, got {other:?}"),
        }
        let blocks = pasted_blocks(pasted(clip));
        assert!(matches!(blocks.first(), Some(Block::Table { rows, .. }) if rows.len() == 2), "a heading row and two rows: {blocks:?}");

        // Several lines with no tabs are paragraphs, not a table of one column.
        assert_eq!(pasted("one\ntwo"), Pasted::Paragraphs(vec!["one".into(), "two".into()]));
        assert_eq!(pasted_blocks(pasted("one\ntwo")).len(), 2);
        // One line, tabs or not, belongs inside the line the caret is in.
        assert_eq!(pasted("just words"), Pasted::Inline);
        assert_eq!(pasted("a\tb"), Pasted::Inline);
        assert_eq!(pasted(""), Pasted::Inline);
        assert!(pasted_blocks(Pasted::Inline).is_empty());
        // The HTML flavour is the better one, and the one OneNote puts there with the
        // Windows header. Taken whole, it keeps the cells and what is inside them.
        let clip_html = "Version:1.0\r\nStartHTML:0000000105\r\nStartFragment:0000000527\r\n<html><body>\r\n<!--StartFragment-->\
<table border=1><tr><td><p>test</p></td><td><p>&nbsp;</p></td></tr><tr><td><p>two</p></td><td><p><b>bold</b></p></td></tr></table>\
<!--EndFragment--></body></html>";
        match pasted(clip_html) {
            Pasted::Markup(html) => {
                assert!(html.starts_with("<table"), "the fragment, not the header: {html:.40}");
                assert!(!html.contains("Version:1.0"));
            }
            other => panic!("expected markup, got {other:?}"),
        }
        let blocks = pasted_blocks(pasted(clip_html));
        assert!(matches!(blocks.first(), Some(Block::Table { .. })), "a table came back: {blocks:?}");
        let inline_html = "<strong>bold</strong> <a href=\"https://example.com\">linked</a>";
        let blocks = pasted_blocks(pasted(inline_html));
        let keeps_format = matches!(blocks.first(), Some(Block::Paragraph(spans, _)) if spans.iter().any(|s| s.bold && s.text == "bold") && spans.iter().any(|s| s.link.as_deref() == Some("https://example.com")));
        assert!(keeps_format, "rich inline clipboard keeps emphasis and links: {blocks:?}");
        // Plain words that merely start with a bracket are not markup.
        assert_eq!(pasted("<- look at that\nand this"), Pasted::Paragraphs(vec!["<- look at that".into(), "and this".into()]));

        // Windows line endings are the usual case and must not leave stray returns.
        assert_eq!(pasted("one\r\ntwo\r\n"), Pasted::Paragraphs(vec!["one".into(), "two".into()]));
    }

    /// Issue #846: lines copied from OneNote as plain text can each end in a tab. All their
    /// words are in one column, so they are lines, not a table with an empty second column.
    #[test]
    fn lines_with_only_trailing_or_leading_tabs_are_paragraphs_not_a_table() {
        let clip = "नमस्ते दुनिया\t\r\nHello world\t\r\nयह एक परीक्षण है and a test\t\r\n";
        assert_eq!(pasted(clip), Pasted::Paragraphs(vec!["नमस्ते दुनिया".into(), "Hello world".into(), "यह एक परीक्षण है and a test".into()]));
        let blocks = pasted_blocks(pasted(clip));
        assert_eq!(blocks.len(), 3, "three paragraphs: {blocks:?}");
        assert!(blocks.iter().all(|b| matches!(b, Block::Paragraph(..))), "no table: {blocks:?}");
        // Every line pushed in by the same tab: still one column of words.
        assert_eq!(pasted("\tone\n\ttwo\n"), Pasted::Paragraphs(vec!["one".into(), "two".into()]));
        // Words in two columns are a table, even with only one filled cell to a row.
        assert!(matches!(pasted("a\t\n\tb\n"), Pasted::Table(_)));
        assert!(matches!(pasted("a\tb\nc\td\n"), Pasted::Table(_)));
    }

    /// Chat assistants and many editors put Markdown on the clipboard as plain text, with no
    /// HTML beside it. Its headings, lists and code come in as blocks, not as lines with their
    /// marks showing.
    #[test]
    fn markdown_copied_as_plain_text_pastes_as_blocks() {
        let clip = "## Steps\r\n\r\n1. Build it\r\n   - on Linux\r\n2. Run it\r\n\r\n```sh\r\ncargo run\r\n```\r\n";
        let blocks = blocks_to_paste(clip);
        assert!(matches!(blocks.first(), Some(Block::Heading { level: 2, .. })), "a heading, not `## Steps`: {blocks:?}");
        let items: Vec<(bool, usize)> = blocks
            .iter()
            .filter_map(|b| match b {
                Block::Item { ordered, depth, .. } => Some((*ordered, *depth)),
                _ => None,
            })
            .collect();
        assert_eq!(items, vec![(true, 0), (false, 1), (true, 0)], "the list keeps its levels: {blocks:?}");
        assert!(blocks.iter().any(|b| matches!(b, Block::Code { lang, text, .. } if lang == "sh" && text == "cargo run")), "{blocks:?}");
        // Lines with no block marks are still a paragraph a line, and a spreadsheet's rows a table.
        assert_eq!(pasted("first\nsecond"), Pasted::Paragraphs(vec!["first".into(), "second".into()]));
        assert!(matches!(pasted("- a\t1\n- b\t2\n"), Pasted::Table(_)));
        assert!(matches!(pasted("- a\t\n\t- b\n"), Pasted::Table(_)), "trailing and leading tabs: two sparse columns");
        // A shell session is not a page of headings.
        let shell = blocks_to_paste("# apt update\n# apt install -y git\n");
        assert_eq!(shell.len(), 2);
        assert!(shell.iter().all(|b| matches!(b, Block::Paragraph(..))), "{shell:?}");
    }

    #[test]
    fn a_direction_over_several_paragraphs_goes_on_each_of_them() {
        use notecraft_model::Dir;
        let mut bs = blocks("one\n\ntwo\n\nthree\n");
        assert_eq!(bs.len(), 3);
        // Selecting a block of the page and asking for right to left marks every paragraph
        // in it, because a paragraph is the only thing that carries a direction.
        assert!(set_direction_over(&mut bs, 0..=1, Some(Dir::Rtl)));
        let marked: Vec<bool> = bs.iter().map(|b| notecraft_model::direction(&block_text(b)).is_rtl()).collect();
        assert_eq!(marked, vec![true, true, false], "the third was not in the selection");

        // Asking for auto over the same run takes them all off again.
        assert!(set_direction_over(&mut bs, 0..=2, None));
        assert!(bs.iter().all(|b| !block_text(b).starts_with('\u{200F}')), "every mark is gone");
        // A range past the end is not a panic, and changes nothing.
        assert!(!set_direction_over(&mut bs, 9..=12, Some(Dir::Rtl)));
    }

    #[test]
    fn a_block_gives_up_its_text_and_takes_it_back() {
        let mut b = blocks("# A **bold** title\n");
        let text = block_text(b.first().expect("one"));
        assert_eq!(text, "A **bold** title");
        set_block_text(b.first_mut().expect("one"), "Changed *here*");
        assert_eq!(block_text(b.first().expect("one")), "Changed *here*");
        // The block stays a heading.
        assert!(matches!(b.first(), Some(Block::Heading { level: 1, .. })));
        // A code block keeps its text as it is.
        let mut code = blocks("```rust\nlet x = 1;\n```\n");
        assert_eq!(block_text(code.first().expect("one")).trim(), "let x = 1;");
        set_block_text(code.first_mut().expect("one"), "let y = 2;");
        assert!(matches!(code.first(), Some(Block::Code { .. })));
        assert_eq!(block_text(code.first().expect("one")), "let y = 2;");
    }

    #[test]
    fn a_rule_and_a_picture_are_not_written_in_but_a_table_is() {
        for md in [
            "---
",
            "![alt](x.png)
",
        ] {
            let b = blocks(md);
            assert!(b.first().is_some_and(|b| !is_writable(b)), "{md}");
        }
        assert!(
            blocks(
                "text
"
            )
            .first()
            .is_some_and(is_writable)
        );
        assert!(
            blocks(
                "- item
"
            )
            .first()
            .is_some_and(is_writable)
        );
        // A table takes the caret now, cell by cell.
        assert!(
            blocks(
                "| a |
| --- |
| 1 |
"
            )
            .first()
            .is_some_and(is_writable),
            "a table is written in"
        );

        // It is not one line of words, though, so it cannot be turned into a heading:
        // that would throw the table away.
        for md in [
            "| a |
| --- |
| 1 |
",
            "---
",
            "![alt](x.png)
",
        ] {
            assert!(blocks(md).first().is_some_and(|b| !is_one_line_of_words(b)), "{md} keeps its kind");
        }
        for md in [
            "text
", "- item
", "# head
", "> quote
",
        ] {
            assert!(blocks(md).first().is_some_and(is_one_line_of_words), "{md} can become another kind");
        }
    }

    #[test]
    fn a_tables_shape_is_changed_round_the_caret() {
        let table = || blocks("| A | B |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n").remove(0);

        // A row below the caret's row, and the caret follows it.
        let mut b = table();
        assert_eq!(edit_table(&mut b, (1, 0), TableEdit::InsertRow(false)), Some((2, 0)));
        assert_eq!(table_size(&b), Some((4, 2)));
        assert_eq!(cell_text(&b, (2, 0)).as_deref(), Some(""), "the new row is empty");
        assert_eq!(cell_text(&b, (3, 0)).as_deref(), Some("3"), "and what was below it moved down");

        // A row above. Above the heading means under it: the heading is the top.
        let mut b = table();
        assert_eq!(edit_table(&mut b, (0, 0), TableEdit::InsertRow(true)), Some((1, 0)));
        assert_eq!(cell_text(&b, (0, 0)).as_deref(), Some("A"), "the heading is still the heading");
        assert_eq!(cell_text(&b, (1, 0)).as_deref(), Some(""));

        // Columns, either side.
        let mut b = table();
        assert_eq!(edit_table(&mut b, (0, 0), TableEdit::InsertColumn(true)), Some((0, 0)));
        assert_eq!(table_size(&b), Some((3, 3)));
        assert_eq!(cell_text(&b, (0, 1)).as_deref(), Some("A"), "what was first moved right");
        let mut b = table();
        assert_eq!(edit_table(&mut b, (0, 0), TableEdit::InsertColumn(false)), Some((0, 1)));
        assert_eq!(cell_text(&b, (0, 2)).as_deref(), Some("B"));

        // Deleting a row, and the heading refusing to go.
        let mut b = table();
        assert_eq!(edit_table(&mut b, (1, 0), TableEdit::DeleteRow), Some((1, 0)));
        assert_eq!(table_size(&b), Some((2, 2)));
        assert_eq!(cell_text(&b, (1, 0)).as_deref(), Some("3"));
        assert_eq!(edit_table(&mut b, (0, 0), TableEdit::DeleteRow), None, "a table without a heading is not a table");

        // Deleting a column, and the last one refusing to go.
        let mut b = table();
        assert_eq!(edit_table(&mut b, (0, 0), TableEdit::DeleteColumn), Some((0, 0)));
        assert_eq!(table_size(&b), Some((3, 1)));
        assert_eq!(cell_text(&b, (0, 0)).as_deref(), Some("B"));
        assert_eq!(edit_table(&mut b, (0, 0), TableEdit::DeleteColumn), None, "the last column stays");

        // Anything that is not a table says no rather than guessing.
        let mut p = blocks("just words\n").remove(0);
        assert_eq!(edit_table(&mut p, (0, 0), TableEdit::DeleteRow), None);
    }

    #[test]
    fn a_heading_that_only_repeats_the_title_is_left_to_the_title_area() {
        let b = blocks(
            "# Format ideas

words

# Format ideas
",
        );
        assert!(is_title_echo(&b, 0, "Format ideas"), "the page opens with its own name");
        assert!(is_title_echo(&b, 0, "  Format ideas  "), "spaces round the title do not matter");
        assert!(!is_title_echo(&b, 2, "Format ideas"), "only the first block; later headings are the writer's");
        assert!(!is_title_echo(&b, 1, "Format ideas"), "a paragraph is not a heading");
        assert!(!is_title_echo(&b, 0, "Something else"), "a heading that says something else stays");
        assert!(!is_title_echo(&b, 0, ""), "a page with no title hides nothing");

        // A heading two levels down is the writer's, whatever it says.
        let two = blocks(
            "## Format ideas
",
        );
        assert!(!is_title_echo(&two, 0, "Format ideas"));
    }

    #[test]
    fn the_date_under_the_title_is_a_stamp_and_never_shows_its_marks() {
        let b = blocks(
            "# Title

Monday, 19 October 2026, 05:00

ordinary words
",
        );
        assert!(is_page_stamp(&b, 1), "the line under the title is the stamp");
        assert!(!is_page_stamp(&b, 2), "and nothing else is");
        assert!(!is_page_stamp(&b, 0));

        // A page written before the stamp was plain has it in italics. The caret takes
        // the words without the marks, so clicking the line never shows a markdown page.
        let old = blocks(
            "# Title

*Monday, 19 October 2026, 05:00*
",
        );
        assert!(is_page_stamp(&old, 1));
        assert_eq!(text_for_caret(&old, 1), "Monday, 19 October 2026, 05:00");
        assert_eq!(caret_text(&old[1]), "Monday, 19 October 2026, 05:00", "while any other line keeps its marks");

        // A paragraph that is not a date is an ordinary paragraph wherever it sits.
        let not = blocks(
            "# Title

A note to self.
",
        );
        assert!(!is_page_stamp(&not, 1));
    }

    #[test]
    fn a_picked_size_is_the_size_of_the_table() {
        let mut blocks = blocks("words\n");
        assert!(insert_table(&mut blocks, 1, 5, 4), "four columns, five rows");
        let table = blocks.get(1).expect("the table");
        assert_eq!(table_size(table), Some((5, 4)), "the heading counts as one of the five");
        assert_eq!(cell_text(table, (0, 0)).as_deref(), Some(""), "and every cell starts empty");
        assert_eq!(cell_text(table, (4, 3)).as_deref(), Some(""));
    }

    #[test]
    fn a_block_of_cells_is_the_same_block_whichever_way_it_was_dragged() {
        let caret = |cell, span| Caret { block: 0, text: String::new(), focus: false, selection: (0, 0), place: None, cell, span, inline: None };
        assert_eq!(cell_range(&caret(Some((1, 0)), Some((2, 3)))), Some(((1, 0), (2, 3))));
        assert_eq!(cell_range(&caret(Some((2, 3)), Some((1, 0)))), Some(((1, 0), (2, 3))), "dragged back the other way");
        assert_eq!(cell_range(&caret(Some((2, 0)), Some((1, 3)))), Some(((1, 0), (2, 3))), "and across the diagonal");
        assert_eq!(cell_range(&caret(Some((1, 1)), None)), None, "one cell is not a block");
        assert_eq!(cell_range(&caret(None, None)), None);
    }

    #[test]
    fn the_select_buttons_reach_as_far_as_the_table_does() {
        let b = blocks("| A | B | C |\n|---|---|---|\n| 1 | 2 | 3 |\n| 4 | 5 | 6 |\n").remove(0);
        assert_eq!(span_of(&b, (1, 1), TableSpan::Whole), Some(((0, 0), (2, 2))), "the heading is part of the table");
        assert_eq!(span_of(&b, (1, 1), TableSpan::Row), Some(((1, 0), (1, 2))));
        assert_eq!(span_of(&b, (1, 1), TableSpan::Column), Some(((0, 1), (2, 1))));
        let p = blocks("just words\n").remove(0);
        assert_eq!(span_of(&p, (0, 0), TableSpan::Whole), None, "nothing to pick outside a table");
    }

    #[test]
    fn a_ragged_table_is_squared_up_before_it_is_changed() {
        // A table read from a file can have rows of different lengths; an edit must not
        // leave it raggeder still.
        let mut b = blocks("| A | B | C |\n|---|---|---|\n| 1 |\n").remove(0);
        edit_table(&mut b, (1, 0), TableEdit::InsertRow(false));
        let (rows, columns) = table_size(&b).expect("a table");
        assert_eq!(columns, 3);
        for r in 0..rows {
            for c in 0..columns {
                assert!(cell_text(&b, (r, c)).is_some(), "every cell of {rows} by {columns} is there: {r},{c}");
            }
        }
    }

    #[test]
    fn enter_adds_the_right_kind_of_block() {
        assert!(matches!(next_block(&Block::Paragraph(Vec::new(), Vec::new())), Block::Paragraph(_, _)));
        let item = Block::Item { ordered: true, number: 2, task: None, depth: 1, spans: Vec::new(), emoji: Vec::new(), style: None };
        match next_block(&item) {
            Block::Item { ordered, number, depth, .. } => assert_eq!((ordered, number, depth), (true, 3, 1)),
            other => panic!("{other:?}"),
        }
        let task = Block::Item { ordered: false, number: 1, task: Some(true), depth: 0, spans: Vec::new(), emoji: Vec::new(), style: None };
        match next_block(&task) {
            Block::Item { task, .. } => assert_eq!(task, Some(false), "a new to-do starts unticked"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_tag_picked_for_several_lines_reaches_every_line() {
        // Issue #1308: Ctrl+1 to Ctrl+9 and the ribbon tag every selected line.
        let mut b = blocks("one\n\ntwo\n\n```\ncode\n```\n\nthree\n");
        assert!(set_tag_lines(&mut b, 0..=3, Tag::Important));
        let tags: Vec<Option<Tag>> = b.iter().map(|x| tag_of(x).0).collect();
        assert_eq!(tags, [Some(Tag::Important), Some(Tag::Important), None, Some(Tag::Important)], "code is left alone: {b:?}");
        // All of them have it: the same tag comes off every one.
        assert!(set_tag_lines(&mut b, 0..=3, Tag::Important));
        assert!(b.iter().all(|x| tag_of(x).0.is_none()), "{b:?}");
        // To Do makes each line a to-do; another tag then leaves those lines alone.
        assert!(set_tag_lines(&mut b, 0..=1, Tag::ToDo));
        assert!(b.iter().take(2).all(|x| matches!(x, Block::Item { task: Some(false), .. })), "{b:?}");
        assert!(!set_tag_lines(&mut b, 0..=1, Tag::Question), "a to-do line carries no other tag");
        // A mixed selection ends up all tagged rather than swapping each line, words kept.
        let mut m = blocks("alpha\n\nbeta\n");
        set_tag(&mut m, 1, Tag::Idea);
        assert!(set_tag_lines(&mut m, 0..=1, Tag::Idea));
        assert_eq!(m.iter().map(|x| tag_of(x).0).collect::<Vec<_>>(), [Some(Tag::Idea), Some(Tag::Idea)]);
        assert_eq!(tag_of(&m[0]).1.trim(), "alpha");
    }

    #[test]
    fn code_picked_for_several_lines_makes_one_code_block() {
        let mut b = blocks("before\n\nfn main() {\n\nprintln!(\"Hello\");\n\n}\n\nafter\n");
        let lines = b.len();
        assert_eq!(merge_lines_into_code(&mut b, 1..=3, "codeblock"), Some((1, 2)));
        assert_eq!(b.len(), lines - 2);
        assert_eq!(block_kind(&b[1]), "codenumbers", "numbered, as code made from a line is");
        assert_eq!(block_text(&b[0]), "before");
        assert_eq!(block_text(&b[2]), "after");
        let Block::Code { text, .. } = &b[1] else { panic!("code: {b:?}") };
        assert_eq!(text, "fn main() {\nprintln!(\"Hello\");\n}", "a line of code for each line");
        // All code already: nothing here, so the style turns it back as for one line.
        assert_eq!(merge_lines_into_code(&mut b, 1..=1, "codeblock"), None);
        // A table among the lines: nothing here.
        let mut t = blocks("one\n\n| a |\n|---|\n| 1 |\n\ntwo\n");
        assert_eq!(merge_lines_into_code(&mut t, 0..=2, "codeblock"), None);
        // Another style: nothing here.
        assert_eq!(merge_lines_into_code(&mut b, 0..=2, "h1"), None);
    }

    #[test]
    fn a_style_picked_for_several_lines_reaches_every_line() {
        // Issue #1305: only the last selected line took the style.
        let mut b = blocks("one\n\ntwo\n\n```\ncode\n```\n\nthree\n");
        assert!(set_kind_lines(&mut b, 0..=3, "h1"));
        let kinds: Vec<&str> = b.iter().map(block_kind).collect();
        assert_eq!(kinds, ["h1", "h1", "codeblock", "h1"], "every line of words, and the code left alone: {b:?}");
        // All of them have it: the same style takes it off every one, as for one line.
        assert!(set_kind_lines(&mut b, 0..=3, "h1"));
        assert_eq!(b.iter().map(block_kind).collect::<Vec<_>>(), ["p", "p", "codeblock", "p"]);
        // A mixed selection ends up all one style rather than swapping each line.
        set_kind(&mut b, 1, "quote");
        assert!(set_kind_lines(&mut b, 0..=1, "quote"));
        assert_eq!(b.iter().take(2).map(block_kind).collect::<Vec<_>>(), ["quote", "quote"]);
        // The words themselves are kept.
        assert_eq!(block_text(&b[3]), "three");
        // Nothing to style: nothing changes.
        assert!(!set_kind_lines(&mut b, 2..=2, "h1"));
    }

    #[test]
    fn sort_selected_lines_uses_visible_boundaries_and_words() {
        for tail in ["**Apple**", "#idea Apple"] {
            let mut b = blocks(&format!("#idea Zulu\n\norange\n\n{tail}\n"));
            let start = byte_of_caret(&b[2], 0);
            assert!(start > 0);
            let range = sortable_lines(&b, Across { from: (2, start), to: (0, 0) }).expect("two visible paragraphs");
            assert_eq!(range, 0..2);
            assert_eq!(sortable_lines(&b, Across { from: (0, 0), to: (2, byte_of_caret(&b[2], 1)) }), Some(0..3));
            let mut expected = b.clone();
            expected.swap(0, 1);
            sort_lines(&mut b[range], false);
            assert_eq!(b, expected, "the tag moves with Zulu but does not affect its position");
        }
    }

    #[test]
    fn sort_selected_lines_keeps_outside_lines_and_equal_keys() {
        let mut b = blocks("1. Zulu\n2. pear\n3. **Apple**\n4. apple\n5. Aardvark\n");
        let selection = Across { from: (4, 0), to: (1, 2) };
        let range = sortable_lines(&b, selection).expect("three list items");
        assert_eq!(range, 1..4);
        let original = b.clone();
        let moved = sort_lines(&mut b[range.clone()], false);
        assert_eq!(moved, [2, 0, 1]);
        assert_eq!(b, blocks("1. Zulu\n2. **Apple**\n3. apple\n4. pear\n5. Aardvark\n"));
        sort_lines(&mut b[range], true);
        assert_eq!(b, original);
    }

    #[test]
    fn sort_selected_lines_only_sorts_items_seven_to_twenty() {
        let list = (1..=30).rev().map(|i| format!("- fruit {i:02}\n")).collect::<String>();
        let mut b = blocks(&list);
        let mut expected = b.clone();
        expected[6..20].reverse();
        let range = sortable_lines(&b, Across { from: (6, 0), to: (19, 2) }).expect("selected bullets");
        sort_lines(&mut b[range], false);
        assert_eq!(b, expected);
    }

    #[test]
    fn sort_selected_lines_distinguishes_tasks_from_bullets() {
        let selection = Across { from: (0, 0), to: (1, 2) };
        let mixed = blocks("- pear\n- [ ] apple\n");
        assert_eq!(sortable_lines(&mixed, selection), None);
        let tasks = blocks("- [x] pear\n- [ ] apple\n");
        assert_eq!(sortable_lines(&tasks, selection), Some(0..2));
    }

    #[test]
    fn sort_selected_lines_rejects_one_line_and_nested_children() {
        let mut b = blocks("- pear\n- apple\n- child\n");
        assert!(sortable_lines(&b, Across { from: (0, 0), to: (1, 0) }).is_none());
        let selected = Across { from: (0, 1), to: (1, 1) };
        assert_eq!(sortable_lines(&b, selected), Some(0..2));
        if let Block::Item { depth, .. } = &mut b[2] {
            *depth = 1;
        }
        assert!(sortable_lines(&b, selected).is_none());
        assert!(sortable_lines(&b, Across { from: (0, 0), to: (2, 1) }).is_none());
    }

    #[test]
    fn numbers_follow_the_list() {
        let mut b = blocks("1. one\n2. two\n3. three\n");
        b.insert(1, Block::Item { ordered: true, number: 99, task: None, depth: 0, spans: parse_inline("new"), emoji: Vec::new(), style: None });
        renumber(&mut b);
        let numbers: Vec<usize> = b
            .iter()
            .filter_map(|x| match x {
                Block::Item { number, .. } => Some(*number),
                _ => None,
            })
            .collect();
        assert_eq!(numbers, vec![1, 2, 3, 4]);
        // A paragraph between two lists starts the numbering again.
        let mut split = blocks("1. a\n\ntext\n\n1. b\n");
        renumber(&mut split);
        let numbers: Vec<usize> = split
            .iter()
            .filter_map(|x| match x {
                Block::Item { number, .. } => Some(*number),
                _ => None,
            })
            .collect();
        assert_eq!(numbers, vec![1, 1]);
    }

    #[test]
    fn typing_is_written_back_in_the_page_format() {
        let b = blocks("# Title\n\nWords\n");
        assert_eq!(to_body(PageFormat::Cmgfm, &b), "# Title\n\nWords\n");
        let html = to_body(PageFormat::Html, &b);
        assert!(html.contains("<h1>Title</h1>") && html.contains("<p>Words</p>"), "{html}");
    }

    /// Every page NoteCraft itself writes can be written on. If one of these fails, the
    /// user sees a page that is read-only for no good reason.
    #[test]
    fn the_pages_notecraft_writes_can_be_written_on() {
        for body in
            [notecraft_engine::sample::HTML_BODY, "<h1>Untitled page</h1>\n<p class=\"page-date\"><i>Saturday, 17 October 2026, 18:29</i></p>\n"]
        {
            let before = preview::blocks_for(PageFormat::Html, body);
            let after = preview::blocks_for(PageFormat::Html, &to_body(PageFormat::Html, &before));
            let first_difference = before.iter().zip(after.iter()).find(|(a, b)| a != b);
            assert!(
                round_trips(PageFormat::Html, body),
                "this page should be writable.\nfirst block that changed:\n{first_difference:#?}\nblocks before: {}, after: {}",
                before.len(),
                after.len()
            );
        }
        assert!(round_trips(PageFormat::Cmgfm, notecraft_engine::sample::MD_BODY));
    }

    #[test]
    fn a_page_the_editor_would_damage_is_left_alone() {
        // What NoteCraft writes round-trips.
        assert!(round_trips(PageFormat::Html, "<h1>T</h1>\n<p>Words with <b>bold</b>.</p>\n"));
        assert!(round_trips(PageFormat::Cmgfm, "# T\n\n- one\n- two\n"));
        // Markup the block model does not know does not round-trip, so it is read-only.
        assert!(!round_trips(PageFormat::Html, "<p>Words</p><aside data-x=\"1\"><p>side note</p></aside>"));
        assert!(!round_trips(PageFormat::Html, "<p><span style=\"font-family: Noto Sans; color: red\">words</span></p>"));
        assert!(round_trips(PageFormat::Html, "<p><span style=\"font-family: Noto Sans; font-size: 18pt\">words</span></p>"));
    }

    /// Issue #1051: Enter before a heading's first letter opens an empty line above it and the
    /// heading stays a heading, with the caret still at its start.
    #[test]
    fn enter_at_the_start_of_a_heading_opens_a_line_above_it() {
        let mut b = blocks("# Heading here\n\nFirst line\n");
        let mut caret =
            Some(Caret { block: 0, text: "Heading here".into(), focus: true, selection: (0, 0), place: None, cell: None, span: None, inline: None });
        apply(Action::Split(0), &mut b, &mut caret, &mut Changed::default());
        assert!(matches!(&b[0], Block::Paragraph(spans, _) if spans.iter().all(|s| s.text.is_empty())), "an empty line above: {:?}", b[0]);
        assert!(
            matches!(&b[1], Block::Heading { spans, .. } if spans.iter().map(|s| s.text.as_str()).collect::<String>() == "Heading here"),
            "{:?}",
            b[1]
        );
        let c = caret.expect("caret");
        assert_eq!((c.block, c.selection), (1, (0, 0)), "the caret stays before the heading's words");
    }

    /// Issue #1051: Delete at the end of a line brings the next line up onto it, the caret
    /// staying where the two meet.
    #[test]
    fn delete_at_the_end_of_a_line_joins_the_next_one() {
        let mut b = blocks("First line\n\nSecond line\n\nThird\n");
        let mut caret =
            Some(Caret { block: 0, text: "First line".into(), focus: true, selection: (10, 10), place: None, cell: None, span: None, inline: None });
        apply(Action::JoinNext(0), &mut b, &mut caret, &mut Changed::default());
        assert_eq!(b.len(), 2);
        assert!(
            matches!(&b[0], Block::Paragraph(spans, _) if spans.iter().map(|s| s.text.as_str()).collect::<String>() == "First lineSecond line"),
            "{:?}",
            b[0]
        );
        assert_eq!(caret.map(|c| (c.block, c.selection)), Some((0, (10, 10))));
    }

    /// Issue #1337: the arrow keys take a merged cell as one cell, and stop at the table's edges.
    #[test]
    fn the_arrow_keys_step_over_a_merged_cell() {
        use egui::Key;
        let b = blocks("| a | b | c |\n| --- | --- | --- |\n| d | e | f |\n| g | h | i |\n");
        let mut cols = notecraft_model::tablecols::Widths::default();
        // a, b, d and e are one cell.
        cols.merge(0, (0, 0), (1, 1)).expect("merge");
        let to = |cell, arrow| super::cell_beside(&b[0], 0, cell, arrow, &cols);
        assert_eq!(to((0, 0), Key::ArrowDown), Some((2, 0)));
        assert_eq!(to((2, 1), Key::ArrowUp), Some((0, 0)));
        assert_eq!(to((0, 0), Key::ArrowRight), Some((0, 2)));
        assert_eq!(to((0, 2), Key::ArrowRight), Some((1, 2)));
        assert_eq!(to((1, 2), Key::ArrowLeft), Some((0, 2)));
        assert_eq!((to((0, 2), Key::ArrowUp), to((2, 0), Key::ArrowDown)), (None, None));
        assert_eq!((to((0, 0), Key::ArrowLeft), to((2, 2), Key::ArrowRight)), (None, None));
    }

    #[test]
    fn forward_join_moves_table_layout_without_consuming_the_table() {
        let mut b = blocks("First line\n\nSecond line\n\n| A | B |\n| --- | --- |\n| C | D |\n");
        let mut caret = None;
        let mut widths = notecraft_model::tablecols::Widths::default();
        widths.set(2, 0, 210.0, &[200.0, 290.0]);
        let mut change = Changed::default();
        let mut justified = notecraft_model::justify::Justified::default();
        apply_keeping_widths(Action::JoinNext(1), &mut b, &mut caret, &mut change, &mut widths, &mut justified);
        assert!(matches!(b.get(2), Some(Block::Table { .. })));
        assert_eq!(widths.of(2), Some([210.0, 290.0].as_slice()));
        assert!(!change.columns);
        apply_keeping_widths(Action::JoinNext(0), &mut b, &mut caret, &mut change, &mut widths, &mut justified);
        assert!(matches!(b.get(1), Some(Block::Table { .. })));
        assert_eq!(widths.of(1), Some([210.0, 290.0].as_slice()));
        assert!(widths.of(2).is_none());
        assert!(change.columns);
    }

    #[test]
    fn text_block_insert_and_join_keep_paragraph_layout_with_its_text() {
        use notecraft_model::justify::{Align, Justified};
        let mut b = blocks("first\n\nsecond\n\n# heading\n");
        let mut caret = None;
        let mut widths = notecraft_model::tablecols::Widths::default();
        let mut marks = Justified::default();
        let mut change = Changed::default();
        marks.set_align(2, Some(Align::Center));
        apply_keeping_widths(Action::JoinNext(0), &mut b, &mut caret, &mut change, &mut widths, &mut marks);
        assert!(change.justified);
        assert_eq!(marks.align_of(1), Some(Align::Center));
        assert_eq!(marks.align_of(2), None);
        caret = Some(Caret { block: 1, text: "heading".into(), focus: true, selection: (0, 0), place: None, cell: None, span: None, inline: None });
        change = Changed::default();
        apply_keeping_widths(Action::Split(1), &mut b, &mut caret, &mut change, &mut widths, &mut marks);
        assert!(change.justified);
        assert!(matches!(b[2], Block::Heading { .. }));
        assert_eq!(marks.align_of(1), None);
        assert_eq!(marks.align_of(2), Some(Align::Center));
    }

    #[test]
    fn an_inline_paste_keeps_the_existing_layout_but_replacing_a_block_does_not() {
        use notecraft_model::justify::{Align, Justified};
        let mut b = vec![Block::Paragraph(Vec::new(), Vec::new())];
        let mut caret =
            Some(Caret { block: 0, text: String::new(), focus: true, selection: (0, 0), place: None, cell: None, span: None, inline: None });
        let mut widths = notecraft_model::tablecols::Widths::default();
        let mut marks = Justified::default();
        marks.set_align(0, Some(Align::Center));
        let mut change = Changed::default();
        apply_keeping_widths(Action::Paste(0, blocks("words\n")), &mut b, &mut caret, &mut change, &mut widths, &mut marks);
        assert_eq!(block_text(&b[0]), "words");
        assert_eq!(marks.align_of(0), Some(Align::Center));
        assert!(!change.justified);
        b[0] = Block::Paragraph(Vec::new(), Vec::new());
        caret = None;
        let pasted = vec![Block::Table {
            head: vec![vec![Span { text: "Header".into(), ..Span::default() }]],
            rows: vec![vec![vec![Span { text: "Value".into(), ..Span::default() }]]],
            emoji: Vec::new(),
        }];
        apply_keeping_widths(Action::Paste(0, pasted), &mut b, &mut caret, &mut change, &mut widths, &mut marks);
        assert!(matches!(b.as_slice(), [Block::Table { .. }]));
        assert_eq!(marks.align_of(0), None);
        assert!(change.justified);
    }

    #[test]
    fn forward_join_does_not_remove_a_tagged_block() {
        let mut b = blocks("first\n\nsecond\n");
        assert!(set_tag(&mut b, 1, Tag::Important));
        let mut caret = None;
        let mut change = Changed::default();
        apply(Action::JoinNext(0), &mut b, &mut caret, &mut change);
        assert!(!change.blocks);
        assert_eq!(b.len(), 2);
        assert_eq!(tag_of(&b[1]).0, Some(Tag::Important));
    }

    #[test]
    fn a_second_enter_exits_a_list_after_a_formatted_item() {
        let mut b = blocks("- **word**\n");
        let mut caret =
            Some(Caret { block: 0, text: "word".into(), focus: true, selection: (4, 4), place: None, cell: None, span: None, inline: None });
        let mut changed = Changed::default();
        apply(Action::Split(0), &mut b, &mut caret, &mut changed);
        assert!(matches!(b.get(1), Some(Block::Item { .. })));
        apply(Action::Split(1), &mut b, &mut caret, &mut changed);
        assert!(matches!(b.get(1), Some(Block::Paragraph(_, _))));
        assert_eq!(b.len(), 2, "the second Enter must not add another list item");
    }

    #[test]
    fn a_split_keeps_unfinished_markdown_editable_on_the_new_line() {
        let mut b = vec![Block::Paragraph(Vec::new(), Vec::new())];
        let mut c = Caret { block: 0, text: "**bo".into(), focus: true, selection: (0, 0), place: None, cell: None, span: None, inline: None };
        c.write(&mut b[0]);
        let mut caret = Some(c);
        apply(Action::Split(0), &mut b, &mut caret, &mut Changed::default());
        let c = caret.as_mut().expect("the new line");
        assert_eq!(c.text, "**bo");
        c.text.push_str("ld**");
        c.selection = (8, 8);
        c.write(&mut b[1]);
        let spans = spans_of(&b[1]).expect("paragraph");
        assert_eq!(spans, &[Span { text: "bold".into(), bold: true, ..Default::default() }]);
    }

    #[test]
    fn typing_after_two_enters_keeps_style_without_saving_an_empty_span() {
        let style = Span { text: "first".into(), bold: true, colour: Some("#802060".into()), font_size: Some(14), ..Default::default() };
        let mut b = vec![Block::Paragraph(vec![style.clone()], Vec::new())];
        let mut caret =
            Some(Caret { block: 0, text: "first".into(), focus: true, selection: (5, 5), place: None, cell: None, span: None, inline: None });
        apply(Action::Split(0), &mut b, &mut caret, &mut Changed::default());
        apply(Action::Split(1), &mut b, &mut caret, &mut Changed::default());
        assert!(spans_of(&b[1]).expect("blank paragraph").is_empty());
        let c = caret.as_mut().expect("third line");
        c.text = "third".into();
        c.selection = (5, 5);
        c.write(&mut b[2]);
        assert_eq!(spans_of(&b[2]).expect("new paragraph"), &[Span { text: "third".into(), ..style }]);
    }

    #[test]
    fn after_an_inline_image_and_caret_navigation_a_blank_line_still_inherits_text_style() {
        for action in [Action::Move(1), Action::MoveStart(1), Action::MoveTo(1, Some(0))] {
            let mut b = blocks("**word**![picture](assets/p.png)\n");
            let text = text_for_caret(&b, 0);
            let end = text.chars().count();
            let mut caret = Some(Caret { block: 0, text, focus: true, selection: (end, end), place: None, cell: None, span: None, inline: None });
            apply(Action::Split(0), &mut b, &mut caret, &mut Changed::default());
            assert!(caret.as_ref().and_then(|c| c.inline.as_ref()?.empty_line_style()).is_some_and(|span| span.bold));
            apply(Action::Move(0), &mut b, &mut caret, &mut Changed::default());
            apply(action, &mut b, &mut caret, &mut Changed::default());
            let c = caret.as_mut().expect("return to empty line");
            c.text = "next".into();
            c.write(&mut b[1]);
            assert_eq!(spans_of(&b[1]).expect("text"), &[Span { text: "next".into(), bold: true, ..Default::default() }]);
        }
    }

    /// A line whose words are all deleted goes on in their format: it went back to the default.
    #[test]
    fn a_line_emptied_keeps_the_format_of_its_words() {
        let words = Span { text: "two".into(), bold: true, font_family: Some("Noto Sans".into()), font_size: Some(14), ..Default::default() };
        let mut b = [Block::Paragraph(vec![words.clone()], Vec::new())];
        let mut c = Caret { block: 0, text: "two".into(), focus: true, selection: (3, 3), place: None, cell: None, span: None, inline: None };
        for (text, kept) in [("tw", true), ("t", true), ("", false), ("three", true)] {
            c.text = text.into();
            c.selection = (text.len(), text.len());
            c.write(&mut b[0]);
            let size = c.fonts(&b[0]).map(|f| f.size);
            assert_eq!(size, Some(FontValue::Value(Some(14))), "the Home tab shows its size at {text:?}");
            if kept {
                assert_eq!(spans_of(&b[0]).expect("words"), &[Span { text: text.into(), ..words.clone() }]);
            }
        }
    }

    /// Words in the default format, deleted below larger ones: the line stays in the default format.
    #[test]
    fn a_plain_line_emptied_does_not_take_the_format_above() {
        let large = Span { text: "large".into(), font_size: Some(20), ..Default::default() };
        let mut b = vec![Block::Paragraph(vec![large.clone()], Vec::new()), Block::Paragraph(parse_inline("x"), Vec::new())];
        let mut c = Caret { block: 1, text: String::new(), focus: true, selection: (0, 0), place: None, cell: None, span: None, inline: None };
        c.write(&mut b[1]);
        assert!(preview::is_blank(&b[1]));
        assert_eq!(continued_run(&b, 1), Some(Span::default()), "as tall as a line in the default format");
        // The caret leaves and comes back.
        let mut c = Caret { block: 1, text: String::new(), focus: true, selection: (1, 1), place: None, cell: None, span: None, inline: None };
        c.inline = empty_line_typing(&b, 1);
        c.text = "y".into();
        c.write(&mut b[1]);
        assert_eq!(spans_of(&b[1]).expect("words"), &[Span { text: "y".into(), ..Default::default() }]);
        // A line that never had words goes on in the format above.
        b[1] = Block::Paragraph(Vec::new(), Vec::new());
        assert_eq!(continued_run(&b, 1), Some(large));
    }

    #[test]
    fn newly_typed_text_inherits_the_line_end_format() {
        let first = Span {
            text: "word".into(),
            bold: true,
            italic: true,
            colour: Some("#802060".into()),
            font_family: Some("Noto Sans".into()),
            font_size: Some(14),
            ..Default::default()
        };
        let mut b = vec![Block::Paragraph(vec![first.clone()], Vec::new())];
        let mut caret =
            Some(Caret { block: 0, text: "word".into(), focus: true, selection: (4, 4), place: None, cell: None, span: None, inline: None });
        apply(Action::Split(0), &mut b, &mut caret, &mut Changed::default());
        let caret = caret.as_mut().expect("next line's caret");
        caret.text = "next".into();
        caret.selection = (4, 4);
        caret.write(&mut b[1]);
        assert_eq!(spans_of(&b[1]).expect("new paragraph"), &[Span { text: "next".into(), ..first }]);
    }

    /// The actions are pure state changes, so they are tested without a window.
    #[test]
    fn splitting_joining_and_indenting() {
        let mut b = blocks("- one\n- two\n");
        let mut caret =
            Some(Caret { block: 0, text: "one".into(), focus: false, selection: (0, 0), place: None, cell: None, span: None, inline: None });
        let mut changed = Changed::default();
        apply(Action::Split(0), &mut b, &mut caret, &mut changed);
        assert_eq!(b.len(), 3, "a new item after the first");
        assert_eq!(caret.as_ref().map(|c| c.block), Some(1));
        assert!(changed.blocks && changed.caret);

        // Enter in the middle of a line splits it; the caret goes with the second half.
        let mut split = blocks("one two\n");
        let mut caret =
            Some(Caret { block: 0, text: "one two".into(), focus: false, selection: (3, 3), place: None, cell: None, span: None, inline: None });
        apply(Action::Split(0), &mut split, &mut caret, &mut changed);
        assert_eq!(block_text(split.first().expect("first")), "one");
        assert_eq!(block_text(split.get(1).expect("second")), " two");
        assert_eq!(caret.as_ref().map(|c| (c.block, c.place)), Some((1, Some(0))), "the caret is at the start of the second half");

        // Enter at the very start pushes the words down and leaves an empty line above.
        let mut start = blocks("words\n");
        let mut caret =
            Some(Caret { block: 0, text: "words".into(), focus: false, selection: (0, 0), place: None, cell: None, span: None, inline: None });
        apply(Action::Split(0), &mut start, &mut caret, &mut changed);
        assert_eq!(start.len(), 2);
        assert_eq!(block_text(start.first().expect("first")), "", "an empty line above");
        assert_eq!(block_text(start.get(1).expect("second")), "words", "the words dropped");
        assert_eq!(caret.as_ref().map(|c| c.block), Some(1), "the caret stayed with the words");

        // Enter at the end of a heading starts a paragraph, not another heading.
        let mut head = blocks("# Title\n");
        let mut caret =
            Some(Caret { block: 0, text: "Title".into(), focus: false, selection: (5, 5), place: None, cell: None, span: None, inline: None });
        apply(Action::Split(0), &mut head, &mut caret, &mut changed);
        assert!(matches!(head.first(), Some(Block::Heading { .. })));
        assert!(matches!(head.get(1), Some(Block::Paragraph(_, _))), "{:?}", head.get(1));

        apply(Action::Indent(1, true), &mut b, &mut caret, &mut changed);
        assert!(matches!(b.get(1), Some(Block::Item { depth: 1, .. })));
        apply(Action::Indent(1, false), &mut b, &mut caret, &mut changed);
        assert!(matches!(b.get(1), Some(Block::Item { depth: 0, .. })));

        // Enter on the empty item ends the list.
        apply(Action::Split(1), &mut b, &mut caret, &mut changed);
        assert!(matches!(b.get(1), Some(Block::Paragraph(_, _))), "{:?}", b.get(1));

        // Backspace at the start joins the text onto the block above.
        let mut two = blocks("first\n\nsecond\n");
        let mut caret =
            Some(Caret { block: 1, text: "second".into(), focus: false, selection: (0, 0), place: None, cell: None, span: None, inline: None });
        apply(Action::JoinBack(1), &mut two, &mut caret, &mut changed);
        assert_eq!(two.len(), 1);
        assert_eq!(block_text(two.first().expect("one")), "firstsecond");
        assert_eq!(caret.as_ref().map(|c| c.block), Some(0));

        // Backspace at the start of the first block turns a heading into a paragraph.
        let mut head = blocks("# Title\n");
        let mut caret =
            Some(Caret { block: 0, text: "Title".into(), focus: false, selection: (0, 0), place: None, cell: None, span: None, inline: None });
        apply(Action::JoinBack(0), &mut head, &mut caret, &mut changed);
        assert!(matches!(head.first(), Some(Block::Paragraph(_, _))));
        assert_eq!(block_text(head.first().expect("one")), "Title");
    }

    /// What the ribbon's B, I and S buttons do to the words under the caret.
    #[test]
    fn marks_go_around_the_selection_and_come_off_again() {
        // Nothing selected: the marks go in and the caret sits between them.
        let (text, sel) = wrap_selection("hello", (5, 5), "**");
        assert_eq!(text, "hello****");
        assert_eq!(sel, (7, 7));
        // A selection is wrapped.
        let (text, sel) = wrap_selection("hello world", (0, 5), "**");
        assert_eq!(text, "**hello** world");
        assert_eq!((text.chars().skip(sel.0).take(sel.1 - sel.0).collect::<String>()).as_str(), "hello");
        // The same button again takes them off, whether they are inside or outside.
        assert_eq!(wrap_selection("**hello** world", (0, 9), "**").0, "hello world");
        assert_eq!(wrap_selection("**hello** world", (2, 7), "**").0, "hello world");
        // Italic and code use their own marks.
        assert_eq!(wrap_selection("x", (0, 1), "*").0, "*x*");
        assert_eq!(wrap_selection("x", (0, 1), "`").0, "`x`");
        // A selection that runs past the end does not panic.
        assert_eq!(wrap_selection("ab", (0, 99), "**").0, "**ab**");
        assert_eq!(wrap_selection("", (3, 1), "**").0, "****");
        // Characters outside the ASCII range are counted, not bytes.
        let (text, _) = wrap_selection("\u{4e2d}\u{6587}x", (0, 2), "**");
        assert_eq!(text, "**\u{4e2d}\u{6587}**x");
    }

    #[test]
    fn a_size_wrapper_keeps_its_unicode_selection() {
        let open = "<span style=\"font-size: 18pt\">";
        let (text, selection) = wrap_selection_with("aمرحبا z", (6, 1), open, "</span>");
        assert_eq!(text, format!("a{open}مرحبا</span> z"));
        assert_eq!(text.chars().skip(selection.0).take(selection.1 - selection.0).collect::<String>(), "مرحبا");
    }

    /// The two code styles are one block with its lines numbered or not; changing between them keeps the words and the language.
    #[test]
    fn a_new_code_block_numbers_its_lines_by_default() {
        let mut b = blocks("plain words\n");
        assert!(set_kind(&mut b, 0, "codeblock"));
        assert!(matches!(&b[0], Block::Code { lang, .. } if lang == notecraft_formats::markdown::NUMBERED), "{:?}", b[0]);
        assert_eq!(block_kind(&b[0]), "codenumbers");
    }

    #[test]
    fn up_and_down_leave_a_code_block_only_from_its_first_and_last_line() {
        let text = "first\nsecond\nthird";
        assert!(caret_on_first_line(text, 0));
        assert!(caret_on_first_line(text, 4));
        assert!(!caret_on_first_line(text, 6), "second line");
        assert!(!caret_on_first_line(text, 14), "third line");
        assert!(caret_on_last_line(text, 14));
        assert!(caret_on_last_line(text, 20));
        assert!(!caret_on_last_line(text, 0));
        assert!(!caret_on_last_line(text, 6), "second line");
    }

    #[test]
    fn block_kind_and_todo_conversions_keep_badges() {
        let badges = vec!["\u{1F4CC}".to_owned(), "\u{1F680}".to_owned()];
        let mut blocks = [Block::Paragraph(parse_inline("Keep **this**."), badges.clone())];
        for kind in ["h1", "h1", "h2", "quote", "bullet", "number", "todo", "codeblock", "codeblock", "p"] {
            assert!(set_kind(&mut blocks, 0, kind));
            assert_eq!(blocks[0].emoji(), badges, "{kind}");
            let visible = spans_of(&blocks[0])
                .map(|spans| spans.iter().map(|span| span.text.as_str()).collect::<String>())
                .unwrap_or_else(|| block_text(&blocks[0]));
            assert_eq!(visible, "Keep this.", "{kind}");
        }
        for _ in 0..2 {
            assert!(set_tag(&mut blocks, 0, Tag::ToDo));
            assert_eq!(blocks[0].emoji(), badges);
        }
    }

    #[test]
    fn code_line_conversions_keep_badges_on_the_first_result_once() {
        let badges = vec!["\u{1F4CC}".to_owned(), "\u{1F680}".to_owned()];
        let code = Block::Code { lang: "rust".into(), text: "first\nsecond\nthird".into(), emoji: badges.clone() };
        let mut blocks = vec![code.clone()];
        assert!(split_code_line(&mut blocks, 0, 0, "quote"));
        assert_eq!(blocks[0].emoji(), badges);
        assert!(blocks[1].emoji().is_empty());
        let mut blocks = vec![code];
        assert!(split_code_selection(&mut blocks, 0, (6, 13), "h1"));
        assert_eq!(blocks[0].emoji(), badges);
        assert!(blocks[1..].iter().all(|block| block.emoji().is_empty()));
    }

    #[test]
    fn backward_delete_removes_one_grapheme_even_at_an_interior_caret() {
        for cluster in ["e\u{301}", "\u{1F1E8}\u{1F1E6}", "\u{2764}\u{FE0F}", "\u{1F44D}\u{1F3FD}", "\u{1F469}\u{200D}\u{1F4BB}"] {
            for offset in 1..=cluster.chars().count() {
                let mut text = format!("a{cluster}b");
                let at = byte_of(&text, 1 + offset);
                let range = backspace_grapheme(&text, at).expect("cluster");
                text.replace_range(range, "");
                assert_eq!(text, "ab", "offset {offset}");
            }
        }
        assert_eq!(backspace_grapheme("abc", 0), None);
        assert_eq!(backspace_grapheme("abc", 2), Some(1..2));
    }

    #[test]
    fn applying_normal_to_one_code_line_splits_the_block_around_it() {
        let mut b = blocks("```rust\nfirst\nsecond\nthird\n```\n");
        assert!(split_code_line(&mut b, 0, 1, "p"));
        assert_eq!(b.len(), 3, "{b:?}");
        assert!(matches!(&b[0], Block::Code { lang, text, .. } if lang == "rust" && text == "first"), "{:?}", b[0]);
        assert_eq!(block_kind(&b[1]), "p");
        assert_eq!(block_text(&b[1]), "second");
        assert!(matches!(&b[2], Block::Code { lang, text, .. } if lang == "rust" && text == "third"), "{:?}", b[2]);
    }

    #[test]
    fn applying_normal_to_the_first_code_line_leaves_no_code_before_it() {
        let mut b = blocks("```rust\nfirst\nsecond\n```\n");
        assert!(split_code_line(&mut b, 0, 0, "p"));
        assert_eq!(b.len(), 2, "{b:?}");
        assert_eq!(block_text(&b[0]), "first");
        assert!(matches!(&b[1], Block::Code { text, .. } if text == "second"), "{:?}", b[1]);
    }

    #[test]
    fn normal_on_a_collapsed_caret_in_a_code_block_uses_the_caret_line() {
        let mut b = blocks("```123|rust\nfirst\nsecond\nthird\n```\n");
        assert!(split_code_selection(&mut b, 0, (8, 8), "p"));
        assert_eq!(b.len(), 3, "{b:?}");
        assert!(matches!(&b[0], Block::Code { text, .. } if text == "first"));
        assert_eq!(block_text(&b[1]), "second");
        assert!(matches!(&b[2], Block::Code { text, .. } if text == "third"));
    }

    #[test]
    fn normal_on_a_multiline_code_selection_converts_each_selected_line() {
        let mut b = blocks("```123|rust\nfirst\nsecond\nthird\nfourth\n```\n");
        assert!(split_code_selection(&mut b, 0, (6, 19), "p"));
        assert_eq!(b.len(), 4, "{b:?}");
        assert!(matches!(&b[0], Block::Code { text, .. } if text == "first"));
        assert_eq!(block_text(&b[1]), "second");
        assert_eq!(block_text(&b[2]), "third");
        assert!(matches!(&b[3], Block::Code { text, .. } if text == "fourth"));
    }

    #[test]
    fn normal_on_a_blank_code_line_splits_at_the_caret() {
        let mut b = blocks("```123|rust\nfirst\n\nthird\n```\n");
        assert!(split_code_selection(&mut b, 0, (6, 6), "p"));
        assert_eq!(b.len(), 3, "{b:?}");
        assert!(matches!(&b[0], Block::Code { text, .. } if text == "first"));
        assert!(matches!(&b[1], Block::Paragraph(spans, _) if spans.is_empty()));
        assert!(matches!(&b[2], Block::Code { text, .. } if text == "third"));
    }

    #[test]
    fn normal_on_a_selection_with_a_blank_code_line_converts_every_selected_line() {
        let mut b = blocks("```123|rust\nfirst\n\nthird\nfourth\n```\n");
        assert!(split_code_selection(&mut b, 0, (0, 12), "p"));
        assert_eq!(b.len(), 4, "{b:?}");
        assert_eq!(block_text(&b[0]), "first");
        assert!(matches!(&b[1], Block::Paragraph(spans, _) if spans.is_empty()));
        assert_eq!(block_text(&b[2]), "third");
        assert!(matches!(&b[3], Block::Code { text, .. } if text == "fourth"));
    }

    #[test]
    fn normal_at_the_caret_after_a_newline_converts_the_new_blank_line() {
        let mut b = vec![Block::Code { lang: "123|rust".into(), text: "first\nsecond\n".into(), emoji: Vec::new() }];
        assert!(split_code_selection(&mut b, 0, (13, 13), "p"));
        assert_eq!(b.len(), 2, "{b:?}");
        assert!(matches!(&b[0], Block::Code { text, .. } if text == "first\nsecond"));
        assert!(matches!(&b[1], Block::Paragraph(spans, _) if spans.is_empty()));
    }

    #[test]
    fn normal_on_a_selection_reaching_the_end_includes_the_trailing_blank_line() {
        let mut b = vec![Block::Code { lang: "123|rust".into(), text: "first\nsecond\n".into(), emoji: Vec::new() }];
        assert!(split_code_selection(&mut b, 0, (6, 13), "p"));
        assert_eq!(b.len(), 3, "{b:?}");
        assert!(matches!(&b[0], Block::Code { text, .. } if text == "first"));
        assert_eq!(block_text(&b[1]), "second");
        assert!(matches!(&b[2], Block::Paragraph(spans, _) if spans.is_empty()));
    }

    #[test]
    fn code_changes_between_plain_and_numbered_and_keeps_its_words() {
        let mut b = blocks(
            "```rust
*not italic*
```
",
        );
        assert_eq!(block_kind(&b[0]), "codeblock");
        assert!(set_kind(&mut b, 0, "codenumbers"));
        assert!(matches!(&b[0], Block::Code { lang, text, .. } if lang == "123|rust" && text == "*not italic*"), "{:?}", b[0]);
        assert_eq!(block_kind(&b[0]), "codenumbers");
        assert!(set_kind(&mut b, 0, "codeblock"));
        assert!(matches!(&b[0], Block::Code { lang, .. } if lang == "rust"));
        // The same style again is the way back to ordinary text.
        assert!(set_kind(&mut b, 0, "codeblock"));
        assert_eq!(block_kind(&b[0]), "p");
    }

    /// Bold, italic and the rest are toggles, and words that are partly marked already do not break them.
    #[test]
    fn a_mark_is_a_toggle_over_words_that_are_partly_marked() {
        let md = |b: &[Block]| notecraft_formats::render::blocks_to_markdown(b).trim().to_string();
        for (mark, open) in [("bold", "**"), ("italic", "*"), ("strike", "~~")] {
            // Partly marked: it goes on all of it, once, and the same button takes it off again.
            let mut b = blocks(
                "a **b** c
",
            );
            assert!(toggle_mark(&mut b, 0..1, mark));
            let on = md(&b);
            let spans = parse_inline(&on);
            let has = |s: &Span| match mark {
                "bold" => s.bold,
                "italic" => s.italic,
                _ => s.strike,
            };
            // (A space between two runs is written outside their marks, so it is not itself marked.)
            assert!(spans.iter().filter(|s| !s.text.trim().is_empty()).all(has), "{mark} is on all of it ({open}): {on}");
            assert_eq!(spans.iter().map(|s| s.text.as_str()).collect::<String>(), "a b c", "{mark} lost no words: {on}");
            assert!(toggle_mark(&mut b, 0..1, mark));
            // Only that mark comes off: the bold on b stays for the others.
            assert_eq!(md(&b), if mark == "bold" { "a b c" } else { "a **b** c" }, "{mark} came off everywhere");
            // Marked at both ends but not all the way through: that is not 'already marked'.
            let mut b = blocks(
                "**a** and **b**
",
            );
            assert!(toggle_mark(&mut b, 0..1, "bold"));
            assert_eq!(md(&b), "**a and b**", "everything is bold now, none lost");
        }
        // Several blocks together: all or nothing, and what is not words is left alone.
        let mut b = blocks(
            "one

**two**

```
code
```
",
        );
        assert!(toggle_mark(&mut b, 0..3, "bold"));
        assert_eq!(
            md(&b),
            "**one**

**two**

```
code
```"
        );
        assert!(toggle_mark(&mut b, 0..3, "bold"));
        assert_eq!(
            md(&b),
            "one

two

```
code
```"
        );
        let mut only_code = blocks(
            "```
code
```
",
        );
        assert!(!toggle_mark(&mut only_code, 0..1, "bold"), "nothing to mark");
    }

    #[test]
    fn underline_and_scripts_toggle_across_mixed_blocks_without_changing_other_marks() {
        use notecraft_formats::markdown::Script;
        for (mark, script) in [("underline", None), ("subscript", Some(Script::Subscript)), ("superscript", Some(Script::Superscript))] {
            let mut blocks = blocks("plain **bold**\n\n*italic*\n");
            let original = blocks.clone();
            assert!(toggle_mark(&mut blocks, 0..2, mark));
            for block in &blocks {
                let spans = match block {
                    Block::Paragraph(spans, _) => spans,
                    _ => panic!("paragraph"),
                };
                assert!(spans.iter().all(|span| if mark == "underline" { span.underline } else { span.script == script }), "{mark}: {spans:?}");
            }
            assert!(toggle_mark(&mut blocks, 0..2, mark));
            assert_eq!(blocks, original, "{mark} must preserve the other marks");
        }
        let mut blocks = blocks("<sub>before</sub> plain\n");
        assert!(toggle_mark(&mut blocks, 0..1, "superscript"));
        let Block::Paragraph(spans, _) = &blocks[0] else { panic!("paragraph") };
        assert!(spans.iter().all(|span| span.script == Some(Script::Superscript)));
    }

    /// What the ribbon's Styles and Lists buttons do to the block under the caret.
    #[test]
    fn a_block_changes_kind_and_keeps_its_words() {
        let mut b = blocks("Some words\n");
        assert!(set_kind(&mut b, 0, "h1"));
        assert!(matches!(b.first(), Some(Block::Heading { level: 1, .. })));
        assert_eq!(block_text(b.first().expect("one")), "Some words");
        assert_eq!(block_kind(b.first().expect("one")), "h1");
        // The same kind again turns it back into ordinary text.
        assert!(set_kind(&mut b, 0, "h1"));
        assert_eq!(block_kind(b.first().expect("one")), "p");
        for (kind, check) in [
            ("bullet", "bullet"),
            ("number", "number"),
            ("todo", "todo"),
            ("quote", "quote"),
            ("h2", "h2"),
            ("h3", "h3"),
            ("h4", "h4"),
            ("h5", "h5"),
            ("h6", "h6"),
            ("codeblock", "codenumbers"),
            ("p", "p"),
            ("codenumbers", "codenumbers"),
            ("p", "p"),
        ] {
            assert!(set_kind(&mut b, 0, kind), "{kind}");
            assert_eq!(block_kind(b.first().expect("one")), check, "{kind}");
            assert_eq!(block_text(b.first().expect("one")), "Some words", "{kind} lost the words");
            if kind == check && kind != "p" {
                set_kind(&mut b, 0, "p");
            }
        }
        // A table cannot become a heading.
        let mut table = blocks("| a |\n| --- |\n| 1 |\n");
        assert!(!set_kind(&mut table, 0, "h1"));
        assert!(!set_kind(&mut table, 9, "h1"), "a block that is not there");
    }

    /// A to-do box on the page is the user's to tick, and the page is written back with it.
    #[test]
    fn a_to_do_box_can_be_ticked_and_cleared() {
        let mut b = blocks("- [ ] buy milk\n- not a to-do\n\nwords\n");
        assert!(set_task(&mut b, 0, true));
        assert!(matches!(b.first(), Some(Block::Item { task: Some(true), .. })));
        assert_eq!(to_body(PageFormat::Cmgfm, &b).lines().next(), Some("- [x] buy milk"));
        assert!(to_body(PageFormat::Html, &b).contains("&#9745;"), "the HTML page carries a ticked box");
        assert!(set_task(&mut b, 0, false));
        assert_eq!(to_body(PageFormat::Cmgfm, &b).lines().next(), Some("- [ ] buy milk"));
        // A line with no box, a block that is not a list item, and a block that is not there.
        assert!(!set_task(&mut b, 1, true));
        assert!(!set_task(&mut b, 2, true));
        assert!(!set_task(&mut b, 99, true));
    }

    #[test]
    fn text_goes_in_where_the_caret_is() {
        assert_eq!(insert_at_caret("hello world", (5, 5), " there"), ("hello there world".to_string(), 11));
        // A selection is replaced.
        assert_eq!(insert_at_caret("hello world", (0, 5), "bye"), ("bye world".to_string(), 3));
        // Backwards selections, and positions past the end, are handled.
        assert_eq!(insert_at_caret("abc", (3, 1), "X"), ("aX".to_string(), 2));
        assert_eq!(insert_at_caret("abc", (99, 99), "X"), ("abcX".to_string(), 4));
        assert_eq!(insert_at_caret("", (0, 0), "X"), ("X".to_string(), 1));
        // Characters outside the ASCII range count as one.
        assert_eq!(insert_at_caret("\u{4e2d}\u{6587}", (1, 1), "X"), ("\u{4e2d}X\u{6587}".to_string(), 2));
    }

    #[test]
    fn whole_blocks_are_inserted_where_the_caret_is() {
        let mut b = blocks("one\n\ntwo\n");
        assert!(insert_block(&mut b, 1, "table"));
        assert!(matches!(b.get(1), Some(Block::Table { .. })));
        assert_eq!(b.len(), 3);
        assert!(insert_block(&mut b, 99, "diagram"), "past the end is the end");
        assert!(matches!(b.last(), Some(Block::Code { lang, .. }) if lang == "mermaid"));
        assert!(!insert_block(&mut b, 0, "nonsense"));
        // What goes in comes back out in both formats.
        let md = to_body(PageFormat::Cmgfm, &b);
        assert!(md.contains("| A | B | C |") && md.contains("```mermaid"), "{md}");
        let html = to_body(PageFormat::Html, &b);
        assert!(html.contains("<table>") && html.contains("class=\"diagram\""), "{html}");
    }

    #[test]
    fn clicking_below_the_page_writes_at_the_end() {
        let mut b = blocks("words\n");
        let mut caret = None;
        let mut changed = Changed::default();
        apply(Action::ClickBelow, &mut b, &mut caret, &mut changed);
        assert_eq!(b.len(), 2, "a new paragraph at the end");
        assert_eq!(caret.as_ref().map(|c| c.block), Some(1));
        // Clicking again lands in the empty block instead of adding another.
        apply(Action::ClickBelow, &mut b, &mut caret, &mut changed);
        assert_eq!(b.len(), 2);
        // On an empty page it starts the first block.
        let mut empty: Vec<Block> = Vec::new();
        let mut caret = None;
        apply(Action::ClickBelow, &mut empty, &mut caret, &mut changed);
        assert_eq!(empty.len(), 1);
        assert_eq!(caret.map(|c| c.block), Some(0));
    }

    #[test]
    fn the_caret_never_points_outside_the_page() {
        let mut b = blocks("one\n");
        let mut caret =
            Some(Caret { block: 9, text: "junk".into(), focus: false, selection: (0, 0), place: None, cell: None, span: None, inline: None });
        let mut changed = Changed::default();
        apply(Action::Move(5), &mut b, &mut caret, &mut changed);
        assert_eq!(caret, None, "a move to a block that is not there leaves no caret");
        let mut caret =
            Some(Caret { block: 0, text: "one".into(), focus: false, selection: (0, 0), place: None, cell: None, span: None, inline: None });
        apply(Action::JoinBack(0), &mut b, &mut caret, &mut changed);
        assert_eq!(b.len(), 1);
    }

    #[test]
    fn blocks_that_were_copied_come_back_whole_and_other_text_is_read_as_text() {
        let original =
            notecraft_formats::markdown::parse("# Copy me\n\n*the date*\n\n[a link](https://example.org)\n\n```mermaid\ngraph TD;\n  A-->B;\n```\n");
        let markdown = notecraft_formats::render::blocks_to_markdown(&original);
        remember_copied(&markdown, &original);
        // What comes back is the blocks, not lines of words with their marks showing.
        assert_eq!(blocks_to_paste(&markdown), original);
        assert_eq!(blocks_to_paste(&markdown.replace('\n', "\r\n")), original, "whatever the line ends of the clipboard");
        assert_eq!(blocks_to_paste(&notecraft_formats::render::blocks_to_text(&original)), original, "and from the plain text of a box copy");
        assert!(blocks_to_paste(&markdown).iter().any(|b| matches!(b, Block::Heading { .. })), "the heading is still a heading");
        assert!(blocks_to_paste(&markdown).iter().any(|b| matches!(b, Block::Code { lang, .. } if lang == "mermaid")), "and the diagram a diagram");
        // Other text, even one that starts alike, is read as the text it is.
        let other = format!("{markdown}and more");
        assert_ne!(blocks_to_paste(&other), original);
        assert!(blocks_to_paste("one line of words").is_empty(), "one line goes into the line the caret is in");
        let lines = blocks_to_paste("first\nsecond");
        assert_eq!(lines.len(), 2, "two lines are two blocks");
        let boxed = blocks_to_paste("note\n[ ] milk");
        assert!(matches!(boxed.as_slice(), [Block::Paragraph(..), Block::Item { task: Some(false), .. }]), "{boxed:?}");
    }

    /// Words joined onto a line that was emptied and keeps its format are copied with the lines
    /// around them, in whole or in part.
    #[test]
    fn words_after_an_empty_run_are_copied_across_lines() {
        let emptied = Block::Paragraph(vec![Span { font_size: Some(20), ..Default::default() }], Vec::new());
        let word = notecraft_formats::markdown::parse("word\n").remove(0);
        let mut blocks = vec![notecraft_formats::markdown::parse("before\n").remove(0), emptied, word];
        let mut caret =
            Some(Caret { block: 2, text: "word".into(), focus: false, selection: (0, 0), place: None, cell: None, span: None, inline: None });
        apply(Action::JoinBack(2), &mut blocks, &mut caret, &mut Changed::default());
        blocks.push(notecraft_formats::markdown::parse("after\n").remove(0));
        assert_eq!(blocks.len(), 3, "the word is on the emptied line: {blocks:?}");
        let copied = |from: (usize, usize), to: (usize, usize)| -> Vec<String> {
            copied_span(&blocks, Across { from, to }).expect("a copy").iter().map(block_text).collect()
        };
        assert_eq!(copied((0, 0), (2, 5)), ["before", "word", "after"]);
        assert_eq!(copied((0, 3), (1, 2)), ["ore", "wo"]);
        assert_eq!(copied((1, 2), (2, 2)), ["rd", "af"]);
        // And the other way, from what is seen to the text as written.
        let edit = InlineEdit::new(&blocks[1], false);
        assert_eq!((0..=4).map(|at| edit.source_pos_of_visible(at)).collect::<Vec<_>>(), [0, 1, 2, 3, 4]);
    }

    /// Words that share their marks with their neighbours are copied in whole too: bold words with an
    /// empty run between them, and bold words of which some have a colour.
    #[test]
    fn words_that_share_marks_are_copied_across_lines() {
        let bold = |text: &str| Span { text: text.into(), bold: true, ..Default::default() };
        let plain = |text: &str| Span { text: text.into(), ..Default::default() };
        let red = |span: Span| Span { colour: Some("#ff0000".into()), ..span };
        let picture = Span { text: "a pan".into(), image: Some("assets/pan.png".into()), ..Default::default() };
        let code = Span { text: "pan`s".into(), code: true, ..Default::default() };
        let link = Span { text: "pan".into(), link: Some("https://pan.example".into()), ..Default::default() };
        let lines = [
            vec![bold("a"), Span { font_size: Some(20), ..Default::default() }, bold("bc")],
            vec![bold("a"), red(bold("span")), bold("c")],
            vec![bold("a "), Span { italic: true, ..bold("b ") }, plain("c")],
            vec![red(plain("p")), plain(" 2*3 "), bold("*"), red(Span { strike: true, ..plain("s") })],
            vec![plain("x"), picture, bold("y"), code, link, plain("z")],
        ];
        for spans in lines {
            let line = Block::Paragraph(spans.clone(), Vec::new());
            let shown = InlineEdit::new(&line, false).text().to_owned();
            let count = shown.chars().count();
            let blocks = [Block::Paragraph(vec![plain("before")], Vec::new()), line.clone(), Block::Paragraph(vec![plain("after")], Vec::new())];
            let copied = |from, to| InlineEdit::new(&copied_span(&blocks, Across { from, to }).expect("a copy")[1], false).text().to_owned();
            assert_eq!(copied((0, 0), (2, 5)), shown, "{spans:?}");
            for at in 1..=count {
                let head: String = shown.chars().take(at).collect();
                assert_eq!(copied((0, 0), (1, byte_of_caret(&line, at))), head, "the first {at} of {spans:?}");
            }
        }
    }

    #[test]
    fn forgotten_copied_blocks_are_read_as_clipboard_text_again() {
        // A drawing copied from a page: its ink data is in the blocks, not in the Markdown that
        // went on the clipboard, so the two pastes can be told apart.
        let original = vec![
            Block::Paragraph(parse_inline("secret words"), Vec::new()),
            Block::Drawing {
                alt: "ink".to_string(),
                svg: "assets/ink.svg".to_string(),
                data: "assets/ink.json".to_string(),
                raw: "assets/ink.bin".to_string(),
                emoji: Vec::new(),
            },
        ];
        let markdown = notecraft_formats::render::blocks_to_markdown(&original);
        remember_copied(&markdown, &original);
        assert_eq!(blocks_to_paste(&markdown), original, "while remembered, the blocks come back whole");
        // Sealing a section forgets them, so the same clipboard text pastes as text alone.
        forget_copied();
        let pasted = blocks_to_paste(&markdown);
        assert_ne!(pasted, original);
        assert!(!pasted.iter().any(|b| matches!(b, Block::Drawing { .. })), "no drawing is restored: {pasted:?}");
    }

    #[test]
    fn pasting_blocks_takes_the_place_of_an_empty_line_and_goes_after_a_full_one() {
        let new = notecraft_formats::markdown::parse("# Title\n\nbody\n");
        let mut blocks = vec![Block::Paragraph(Vec::new(), Vec::new())];
        let mut caret = None;
        paste_at(&mut blocks, &mut caret, 0, new.clone());
        assert_eq!(blocks.len(), 2, "the empty line is replaced by the two blocks");
        assert!(matches!(blocks[0], Block::Heading { .. }));
        assert_eq!(caret.as_ref().map(|c| c.block), Some(1), "the caret is after the last of them");

        // Also when its words were deleted and it keeps their format (issue #1381).
        let emptied = Block::Paragraph(vec![Span { font_size: Some(20), ..Default::default() }], Vec::new());
        assert_eq!(block_text(&emptied), "");
        let mut blocks = vec![emptied.clone()];
        paste_at(&mut blocks, &mut None, 0, new.clone());
        assert_eq!(blocks.len(), 2, "the emptied line is replaced too");
        let mut blocks = vec![emptied];
        let mut caret = None;
        apply(Action::ClickBelow, &mut blocks, &mut caret, &mut Changed::default());
        assert_eq!((blocks.len(), caret.map(|c| c.block)), (1, Some(0)), "a click below goes into it");

        let mut blocks = notecraft_formats::markdown::parse("words\n");
        let mut caret = None;
        paste_at(&mut blocks, &mut caret, 0, new);
        assert_eq!(blocks.len(), 3, "after the line that has words");
        assert!(matches!(blocks[1], Block::Heading { .. }));
    }
}

#[cfg(test)]
mod regression_tests;
