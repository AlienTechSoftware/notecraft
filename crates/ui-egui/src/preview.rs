//! The page preview: blocks from either format, drawn with egui.
//!
//! Bold is shown in a stronger colour because the default egui fonts have no bold
//! face (adding one means adding a font file and its licence). A click on a link is
//! reported by [`show`] for the window to follow. Equations and Mermaid diagrams are drawn;
//! a diagram that cannot be drawn shows its source and says why.

use crate::theme::Tokens;
use egui::text::{LayoutJob, TextFormat};
use egui::{FontId, RichText, Stroke, Ui, vec2};
use notecraft_formats::html;
use notecraft_formats::markdown::{self, Block, Span};
use notecraft_model::Dir;
use notecraft_model::PageFormat;
use notecraft_model::justify::{Align, Justified, Mark};
use std::borrow::Cow;
use std::path::{Path, PathBuf};

/// Blocks to draw for the editable part of a page in `format`.
pub fn blocks_for(format: PageFormat, body: &str) -> Vec<Block> {
    match format {
        PageFormat::Html => markdown::parse(&html::to_markdown(body)),
        PageFormat::Cmgfm => markdown::parse(body),
    }
}

/// A `file://` address egui's file loader can read, for an attachment link like
/// `assets/pic.png` relative to the page folder. Only links under `assets/` are
/// resolved; anything else (a web address, a path that climbs out) gives `None`.
pub fn image_uri(page_dir: &Path, src: &str) -> Option<String> {
    let full = notecraft_store::tree::display_path(&page_asset_path(page_dir, src)?);
    Some(file_uri(&full))
}

/// Resolve an owned image reference the same way for drawing and image actions.
pub(crate) fn page_asset_path(page_dir: &Path, src: &str) -> Option<PathBuf> {
    let rel = src.strip_prefix("assets/")?;
    let mut path = page_dir.join("assets");
    for part in rel.split('/') {
        let part = decode_asset_component(part);
        // Decode within each component, never as part of parsing the path.
        // Only normal components can be appended below the assets directory.
        if part.trim_matches([' ', '.']).is_empty() || part.contains(['/', '\\', ':', '\0']) {
            return None;
        }
        path.push(part.as_ref());
    }
    Some(path)
}

fn decode_asset_component(raw: &str) -> Cow<'_, str> {
    if !raw.as_bytes().contains(&b'%') {
        return Cow::Borrowed(raw);
    }
    let hex = |b| char::from(b).to_digit(16).map(|n| n as u8);
    let bytes = raw.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if let [b'%', hi, lo, ..] = &bytes[i..]
            && let (Some(hi), Some(lo)) = (hex(*hi), hex(*lo))
        {
            decoded.push(hi * 16 + lo);
            i += 3;
        } else {
            decoded.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(decoded).map_or(Cow::Borrowed(raw), Cow::Owned)
}

/// Load attachment bytes directly. This is deliberately used by the live page renderer:
/// notebooks in the Windows VM are exposed through a UNC path, and the generic file loader
/// cannot reliably open the resulting `file:////server/share/...` URI even when the file is
/// present and valid.
///
/// The bytes are kept in memory and the file is read again only when its size or time
/// changes: the page is drawn many times a second, and reading every picture each time made
/// a page of printouts crawl, worst on a network or cloud folder. The name egui keys its
/// picture by carries the file's full path and that size and time, so two pages' `a.png` stay
/// apart and a replaced picture is drawn anew.
/// A picture's last change, where the platform reports one. The browser build's file shim has no
/// modification time, so there the stamp is the size alone.
/// One line's number in the number column of a numbered code block, with a bar after it, the
/// separator the owner asked for (SUP-004).
pub(crate) fn line_number(n: usize) -> String {
    format!("{n} |")
}

/// The number column beside numbered code, one number for each line of `text`, at the code's
/// own line height so each number sits on its line. The finished block and the block being
/// written in (pageedit.rs) both draw it, so the code does not move sideways when the caret
/// arrives (#898).
pub(crate) fn code_numbers(ui: &mut Ui, code: &egui::Galley, t: &Tokens, style: &CodeStyle) -> egui::Response {
    let font = FontId::monospace(style.font.size);
    let line_height = style.line_height(ui);
    let mut job = LayoutJob::default();
    let format = egui::TextFormat { font_id: font, color: t.muted, line_height: Some(line_height), ..Default::default() };
    job.append(&numbers_for_rows(code), 0.0, format);
    job.halign = egui::Align::LEFT;
    ui.label(job)
}

/// The number column's text for code laid out as `code`: each line's number on its first row
/// (`line_number`), and \u{21aa} on the rows a long line wrapped onto (#898).
pub fn numbers_for_rows(code: &egui::Galley) -> String {
    let mut rows = Vec::with_capacity(code.rows.len());
    let mut line = 1;
    let mut starts_a_line = true;
    for row in &code.rows {
        rows.push(if starts_a_line {
            line += 1;
            line_number(line - 1)
        } else {
            "\u{21aa}".to_string()
        });
        starts_a_line = row.ends_with_newline;
    }
    rows.join("\n")
}

/// The width code is laid out to in a block `width` wide: all of it when long lines wrap, less
/// the number column if there is one, and no limit when they scroll (#898).
pub fn code_wrap_width(ui: &Ui, text: &str, numbered: bool, wrap: bool, size: f32, width: f32) -> f32 {
    if !wrap {
        return f32::INFINITY;
    }
    if !numbered {
        return width;
    }
    let widest = line_number(text.split('\n').count());
    let numbers = ui.fonts_mut(|f| f.layout_no_wrap(widest, FontId::monospace(size), egui::Color32::WHITE)).size().x;
    (width - numbers - ui.spacing().item_spacing.x).max(40.0)
}

/// The code's part of the block: as it is when long lines wrap, or in a strip that scrolls
/// sideways, its end edge fading while there is more, when they don't (#898). The finished block
/// and the block being written in both put their code in here, under the same id, so it is
/// scrolled the same in both.
pub fn code_body<R>(ui: &mut Ui, block: usize, wrap: bool, t: &Tokens, add: impl FnOnce(&mut Ui) -> R) -> R {
    if wrap {
        return add(ui);
    }
    let out = egui::ScrollArea::horizontal().id_salt(("code-scroll", block)).auto_shrink([false, true]).show(ui, add);
    let (offset, content, view) = (out.state.offset().x, out.content_size.x, out.inner_rect);
    if content - offset > view.width() + 0.5 {
        // The end edge fades into the card: there is more of the line to scroll to.
        let fade = 28.0_f32.min(view.width() / 4.0);
        let rect = egui::Rect::from_min_max(egui::pos2(view.right() - fade, view.top()), view.right_bottom());
        let clear = egui::Color32::from_rgba_unmultiplied(t.code_bg.r(), t.code_bg.g(), t.code_bg.b(), 0);
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(rect.left_top(), clear);
        mesh.colored_vertex(rect.right_top(), t.code_bg);
        mesh.colored_vertex(rect.right_bottom(), t.code_bg);
        mesh.colored_vertex(rect.left_bottom(), clear);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        ui.painter().add(egui::Shape::mesh(mesh));
    }
    out.inner
}

/// The marks the code block's header row draws as text: Copy's tick. They must be in the bundled
/// fonts (see `code_glyph_tests`); the chip's drop-down chevron is painted, since no bundled face
/// has one.
pub const CODE_HEADER_MARKS: &[&str] = &["\u{2713}"];
/// The mark the number column draws on the rows a long line wrapped onto.
pub const CODE_NUMBER_MARKS: &[&str] = &["\u{21aa}"];

/// A change asked for from a code block's header row (#898).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CodeEdit {
    /// The fence's language, without the numbers mark; empty for plain text.
    Language(String),
    /// Line numbers on or off.
    Numbered(bool),
    /// Long lines wrap (true) or scroll (false), on this device.
    Wrap(bool),
}

/// The languages the code block's picker lists (#898): the name written in the fence, and the
/// name shown, in the order shown. Any other name can be typed in its filter box, since a fence
/// can name anything.
pub const CODE_LANGUAGES: &[(&str, &str)] = &[
    ("c", "C"),
    ("csharp", "C#"),
    ("cpp", "C++"),
    ("css", "CSS"),
    ("go", "Go"),
    ("html", "HTML"),
    ("java", "Java"),
    ("javascript", "JavaScript"),
    ("json", "JSON"),
    ("kotlin", "Kotlin"),
    ("lua", "Lua"),
    ("markdown", "Markdown"),
    ("mermaid", "Mermaid"),
    ("php", "PHP"),
    ("python", "Python"),
    ("ruby", "Ruby"),
    ("rust", "Rust"),
    ("bash", "Shell"),
    ("sql", "SQL"),
    ("svg", "SVG"),
    ("swift", "Swift"),
    ("toml", "TOML"),
    ("typescript", "TypeScript"),
    ("xml", "XML"),
    ("yaml", "YAML"),
];

/// What the code block picker's filter `typed` leaves: Plain text (as "") when it matches, then
/// the listed languages containing it, and last the typed name itself when no listed language
/// is exactly it.
pub fn code_language_choices(typed: &str, plain_text: &str) -> Vec<(String, bool)> {
    let typed = typed.trim().to_lowercase();
    let mut out = Vec::new();
    if typed.is_empty() || plain_text.to_lowercase().contains(&typed) {
        out.push((String::new(), false));
    }
    let matches = |(fence, name): &&(&str, &str)| fence.contains(typed.as_str()) || name.to_lowercase().contains(typed.as_str());
    out.extend(CODE_LANGUAGES.iter().filter(matches).map(|(fence, _)| (fence.to_string(), false)));
    let listed = CODE_LANGUAGES.iter().any(|(fence, name)| *fence == typed || name.to_lowercase() == typed);
    if !typed.is_empty() && !listed && fence_language_ok(&typed) {
        out.push((typed, true));
    }
    out
}

/// Whether a code fence can hold `name` as its language and read it back the same: no spaces,
/// which end it, no backticks, which would change the fence itself, not the mark for numbered
/// lines at its start, which would number the block, and not `diagram`, which an HTML page
/// writes for Mermaid and so reads back as a diagram (CodeRabbit on #926).
pub fn fence_language_ok(name: &str) -> bool {
    !name.contains(|c: char| c == '`' || c.is_whitespace())
        && !name.starts_with(notecraft_formats::markdown::NUMBERED)
        && !name.eq_ignore_ascii_case("diagram")
}

/// Whether a code block's fence language, numbered or not, makes it a Mermaid diagram.
pub(crate) fn is_diagram(lang: &str) -> bool {
    notecraft_formats::markdown::code_lang(lang).1 == "mermaid"
}

/// The name the picker shows for a fence language it lists, as "C++" for `cpp`.
pub fn code_language_name(fence: &str) -> Option<&'static str> {
    CODE_LANGUAGES.iter().find(|(f, _)| f.eq_ignore_ascii_case(fence)).map(|(_, name)| *name)
}

/// Where the finished code blocks' code was drawn this pass: the part on screen (a long line
/// scrolled sideways shows only some of it), where the code's first character is, and its
/// layout. A click on a finished code block finds its character here (`drawn_code_char`).
#[derive(Clone, Default)]
struct DrawnCode {
    pass: u64,
    code: Vec<(egui::Id, egui::Rect, egui::Pos2, std::sync::Arc<egui::Galley>)>,
}

fn drawn_code_id() -> egui::Id {
    egui::Id::new("drawn-code")
}

fn note_drawn_code(ui: &Ui, block: egui::Id, rect: egui::Rect, galley: std::sync::Arc<egui::Galley>) {
    let pass = ui.ctx().cumulative_pass_nr();
    let visible = rect.intersect(ui.clip_rect());
    ui.data_mut(|d| {
        let drawn = d.get_temp_mut_or_default::<DrawnCode>(drawn_code_id());
        if drawn.pass != pass {
            *drawn = DrawnCode { pass, code: Vec::new() };
        }
        drawn.code.push((block, visible, rect.min, galley));
    });
}

/// The character that `pos` is on in the finished code block `block` (its response's id) drawn
/// this pass or the last, by the code as it was drawn: past its header and number column, and
/// scrolled. A press beside the code (on the numbers, say) goes to the nearest character on that
/// row. `block_rect` is only checked as a guard: blocks are told apart by id, since boxes can
/// overlap (CodeRabbit on #926).
pub(crate) fn drawn_code_char(ctx: &egui::Context, block: egui::Id, block_rect: egui::Rect, pos: egui::Pos2) -> Option<usize> {
    let drawn = ctx.data(|d| d.get_temp::<DrawnCode>(drawn_code_id()))?;
    if drawn.pass + 1 < ctx.cumulative_pass_nr() {
        return None;
    }
    let (_, visible, origin, galley) =
        drawn.code.iter().rev().find(|(id, visible, _, _)| *id == block && visible.is_positive() && block_rect.intersects(*visible))?;
    let at = pos.clamp(visible.min, visible.max);
    Some(galley.cursor_from_pos(at - *origin).index.0)
}

/// Whether long lines in code blocks wrap on this device (#898): kept by the app and handed
/// to the page each frame under this id.
pub fn code_wrap_id() -> egui::Id {
    egui::Id::new("code-blocks-wrap")
}

pub fn code_wrap(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(code_wrap_id())).unwrap_or(false)
}

/// A primary press landed in `rect` this frame, where it can be seen and nothing lies over it:
/// not a popup such as another block's language picker (CodeRabbit on #926).
fn pressed_on(ui: &Ui, rect: egui::Rect) -> bool {
    let Some(at) = ui.input(|i| i.pointer.primary_clicked().then(|| i.pointer.interact_pos()).flatten()) else {
        return false;
    };
    ui.is_enabled() && rect.contains(at) && ui.clip_rect().contains(at) && ui.ctx().layer_id_at(at) == Some(ui.layer_id())
}

/// Keep a single named checkbox in both the read and edit paths. The task text
/// is already painted independently so drawing a second copy would move the caret.
pub(crate) fn task_box(ui: &mut Ui, block: &Block, done: bool, live: bool, tokens: &Tokens) -> Option<bool> {
    let mut checked = done;
    let response = ui.add_enabled(live, egui::Checkbox::without_text(&mut checked));
    // The caret projection replaces an image with U+FFFC. The span keeps its alt text.
    let text: String = match block {
        Block::Item { spans, .. } => spans.iter().map(|span| span.text.as_str()).collect(),
        _ => String::new(),
    };
    let name = if text.trim().is_empty() { crate::tl_id!("ui.to_do_2") } else { text.trim() };
    ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(name));
    let ink = crate::theme::readable_on(tokens.muted, tokens.editor, 3.0, crate::theme::luminance(tokens.editor) < 0.18);
    let stroke = if response.has_focus() || response.hovered() { Stroke::new(2.0, tokens.text) } else { Stroke::new(1.0, ink) };
    let size = response.rect.size().min_elem();
    let rect = egui::Rect::from_center_size(response.rect.center(), vec2(size, size));
    ui.painter().rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Inside);
    response.changed().then_some(checked)
}

/// A small on/off switch, named and reporting its state to screen readers.
fn code_switch(ui: &mut Ui, on: bool, label: &str, t: &Tokens) -> bool {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width().max(180.0), 24.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::CheckBox, ui.is_enabled(), on, label));
    let painter = ui.painter();
    painter.text(rect.left_center(), egui::Align2::LEFT_CENTER, label, FontId::proportional(13.0), t.text);
    let track = egui::Rect::from_center_size(rect.right_center() - egui::vec2(18.0, 0.0), egui::vec2(32.0, 16.0));
    painter.rect_filled(track, 8.0, if on { t.accent } else { crate::theme::mix(t.code_bg, t.text, 0.25) });
    let knob = if on { track.right_center() - egui::vec2(8.0, 0.0) } else { track.left_center() + egui::vec2(8.0, 0.0) };
    painter.circle_filled(knob, 6.0, egui::Color32::WHITE);
    if resp.has_focus() {
        painter.rect_stroke(track.expand(2.0), 10.0, ui.visuals().selection.stroke, egui::StrokeKind::Outside);
    }
    resp.clicked()
}

/// The row above a code block's code (issue #898): a chip with its language, which opens a
/// picker, and a Copy button. The block being written in (pageedit.rs) draws the same row, so
/// the block keeps its look when the caret arrives in it. On a right-to-left page the row reads
/// from the right; the code itself always reads from the left.
///
/// `block` is the block's place on the page, which keeps the picker open when the caret moves
/// in or out of the block. Returns what the picker changed, and whether the press was on the row's
/// controls rather than the code.
#[allow(clippy::too_many_arguments)]
pub fn code_header(
    ui: &mut Ui,
    block: usize,
    language: &str,
    numbered: bool,
    text: &str,
    t: &Tokens,
    zoom: f32,
    rtl: bool,
    // Whether the page can be changed here; where it is only read, the picker offers only Wrap
    // long lines, which is the device's (CodeRabbit on #926).
    editable: bool,
) -> (Option<CodeEdit>, bool) {
    let copy_id = egui::Id::new(("code-copy", block));
    let picker_id = egui::Id::new(("code-language-picker", block));
    let mut edit = None;
    let mut hit = false;
    let row = if rtl { egui::Layout::right_to_left(egui::Align::Center) } else { egui::Layout::left_to_right(egui::Align::Center) };
    let plain_text = crate::tl_id!("ui.plain_text");
    // One row high: a horizontal layout given the rest of the block would centre its buttons
    // in all of it.
    let row_size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y.max(18.0 * zoom));
    ui.allocate_ui_with_layout(row_size, row, |ui| {
        ui.set_width(ui.available_width());
        // The chip: the language and a mark that says it opens a list.
        let name = if language.is_empty() { plain_text.to_string() } else { language.to_string() };
        // Drawn by hand, the name then a chevron like the ribbon's drop-down arrows: no bundled
        // face has a drop-down triangle, and a layout drops spaces left at a line's end.
        let galley = ui.painter().layout_no_wrap(name.clone(), egui::FontId::proportional(12.0 * zoom), t.muted);
        // The name starts where the code does; the chevron sits a little way after it.
        let (left, right, pad_y) = (1.0 * zoom, 3.0 * zoom, 2.0 * zoom);
        let arrow = 16.0 * zoom;
        let size = egui::vec2(left + galley.size().x + arrow + right, galley.size().y + 2.0 * pad_y);
        let (rect, chip) = ui.allocate_exact_size(size, egui::Sense::click());
        if chip.hovered() {
            ui.painter().rect_filled(rect, 4.0 * zoom, ui.visuals().widgets.hovered.weak_bg_fill);
        }
        ui.painter().galley(rect.min + egui::vec2(left, pad_y), galley, t.muted);
        let at = egui::pos2(rect.right() - right - 4.0 * zoom, rect.center().y);
        ui.painter().add(egui::Shape::line(
            vec![at + egui::vec2(-3.5, -1.5) * zoom, at + egui::vec2(0.0, 2.0) * zoom, at + egui::vec2(3.5, -1.5) * zoom],
            egui::Stroke::new(1.2 * zoom, t.muted),
        ));
        let chip = chip.on_hover_text(crate::tl_id!("ui.change_the_code_language"));
        let chip_name = crate::i18n::format_message_id("ui.change_language", &[("language", &name)]);
        chip.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &chip_name));
        // The block's own click area is laid over its contents once they are drawn, and takes
        // the click; the press on the row's buttons is read from the pointer as well.
        let chip_pressed = chip.clicked() || pressed_on(ui, chip.rect);
        if chip_pressed {
            hit = true;
            let open = ui.data(|d| d.get_temp::<bool>(picker_id)).unwrap_or(false);
            ui.data_mut(|d| {
                d.insert_temp(picker_id, !open);
                d.insert_temp(picker_id.with("filter"), String::new());
                d.insert_temp(picker_id.with("fresh"), true);
            });
        }
        // Copy, at the row's other end.
        let other_end = if rtl { egui::Layout::left_to_right(egui::Align::Center) } else { egui::Layout::right_to_left(egui::Align::Center) };
        ui.with_layout(other_end, |ui| {
            // "✓ Copied" for a moment after the click, then Copy again.
            let now = ui.input(|i| i.time);
            let copied = ui.data(|d| d.get_temp::<f64>(copy_id)).is_some_and(|at| now - at < 2.0);
            let (label, colour) =
                if copied { (format!("\u{2713} {}", crate::tl_id!("ui.copied")), t.ok) } else { (crate::tl_id!("ui.copy").to_string(), t.muted) };
            let button = egui::Button::new(RichText::new(&label).size(12.0 * zoom).color(colour)).frame(false).small();
            let resp = ui.add(button).on_hover_text(crate::tl_id!("ui.copy_the_code"));
            // Named for what it copies, apart from the other Copy buttons; once it has copied,
            // its name says so, which screen readers read out.
            let copy_name = if copied { label.clone() } else { crate::tl_id!("ui.copy_the_code").to_string() };
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &copy_name));
            if resp.clicked() || pressed_on(ui, resp.rect) {
                hit = true;
                ui.ctx().copy_text(text.trim_end_matches('\n').to_string());
                ui.data_mut(|d| d.insert_temp(copy_id, now));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(2100));
            }
        });
        if ui.data(|d| d.get_temp::<bool>(picker_id)).unwrap_or(false) {
            edit = language_picker(ui, picker_id, &chip, language, numbered, t, rtl, chip_pressed, editable);
        }
    });
    // The row's divider, a hairline as faint as the card's edge.
    let width = ui.available_width();
    let (line, _) = ui.allocate_exact_size(egui::vec2(width, 5.0 * zoom), egui::Sense::hover());
    ui.painter().hline(line.x_range(), line.center().y, egui::Stroke::new(1.0, crate::theme::mix(t.code_bg, t.text, 0.10)));
    // Where the page is only read, nothing but Wrap leaves here, whatever the picker did.
    if !editable && !matches!(edit, Some(CodeEdit::Wrap(_))) {
        edit = None;
    }
    (edit, hit)
}

/// The list the language chip opens: a filter box, the languages, and switches for line numbers
/// and wrapping. Closes on a choice, on Escape, or on a click outside it.
#[allow(clippy::too_many_arguments)]
fn language_picker(
    ui: &mut Ui,
    id: egui::Id,
    chip: &egui::Response,
    language: &str,
    numbered: bool,
    t: &Tokens,
    rtl: bool,
    just_toggled: bool,
    editable: bool,
) -> Option<CodeEdit> {
    let mut edit = None;
    let mut close = false;
    let width = 240.0;
    let at = if rtl { chip.rect.right_bottom() - egui::vec2(width, -4.0) } else { chip.rect.left_bottom() + egui::vec2(0.0, 4.0) };
    let mut filter = ui.data(|d| d.get_temp::<String>(id.with("filter"))).unwrap_or_default();
    let fresh = ui.data(|d| d.get_temp::<bool>(id.with("fresh"))).unwrap_or(false);
    let plain_text = crate::tl_id!("ui.plain_text");
    crate::floating::note_list_open(ui.ctx());
    let area = egui::Area::new(id.with("area")).order(egui::Order::Foreground).fixed_pos(at).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_width(width);
            // Under its rows, so a press on a greyed-out one stops here and does not fall through
            // to the page beneath.
            let _ = ui.interact(ui.max_rect().expand(8.0), id.with("under"), egui::Sense::click());
            ui.add_enabled_ui(editable, |ui| {
                let find = crate::tl_id!("ui.find_a_language");
                let box_resp = ui.add(egui::TextEdit::singleline(&mut filter).hint_text(find).desired_width(width));
                box_resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::TextInput, editable, find));
                if fresh && editable {
                    box_resp.request_focus();
                    ui.data_mut(|d| d.insert_temp(id.with("fresh"), false));
                }
                let choices = code_language_choices(&filter, plain_text);
                let entered = box_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if entered && let Some((first, _)) = choices.first() {
                    edit = Some(CodeEdit::Language(first.clone()));
                }
                ui.add_space(4.0);
                egui::ScrollArea::vertical().id_salt(id.with("list")).max_height(220.0).show(ui, |ui| {
                    ui.set_width(width);
                    for (choice, typed) in &choices {
                        let shown = if choice.is_empty() {
                            plain_text.to_string()
                        } else if *typed {
                            crate::i18n::format_message_id("ui.other_language", &[("name", choice)])
                        } else {
                            code_language_name(choice).map_or_else(|| choice.clone(), str::to_string)
                        };
                        let current = choice.eq_ignore_ascii_case(language);
                        let resp = ui.selectable_label(current, &shown);
                        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::ListBoxOption, editable, current, &shown));
                        if current && fresh {
                            resp.scroll_to_me(Some(egui::Align::Center));
                        }
                        if resp.clicked() {
                            edit = Some(CodeEdit::Language(choice.clone()));
                        }
                    }
                });
                ui.separator();
                if code_switch(ui, numbered, crate::tl_id!("ui.line_numbers"), t) {
                    edit = Some(CodeEdit::Numbered(!numbered));
                }
            });
            let wrap = code_wrap(ui.ctx());
            if code_switch(ui, wrap, crate::tl_id!("ui.wrap_long_lines"), t) {
                edit = Some(CodeEdit::Wrap(!wrap));
            }
        });
    });
    if matches!(edit, Some(CodeEdit::Language(_))) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        close = true;
    }
    let outside =
        ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p) && !chip.rect.contains(p)));
    if outside && !just_toggled {
        close = true;
    }
    ui.data_mut(|d| {
        d.insert_temp(id.with("filter"), filter);
        if close {
            d.insert_temp(id, false);
        }
    });
    edit
}

/// The shared typography of a finished or active code block.
pub(crate) struct CodeStyle {
    pub font: FontId,
    italics: bool,
    base_colour: egui::Color32,
}

impl CodeStyle {
    pub(crate) fn new(ui: &Ui, t: &Tokens, size: f32, def: &notecraft_model::StyleDef) -> Self {
        let mut font = FontId::monospace(size);
        if let Some(name) = def.font_family.as_deref() {
            let family = crate::fonts::named_family(name);
            if ui.ctx().fonts(|f| f.definitions().families.contains_key(&family)) {
                font.family = family;
            }
        }
        // Match the page's stronger-foreground treatment of bold. A user colour
        // replaces plain code text, not the language's syntax colours.
        let base_colour = def
            .color
            .as_deref()
            .and_then(crate::textcolour::parse)
            .map(|colour| crate::codeview::readable_on(colour, t.code_bg))
            .unwrap_or_else(|| if def.bold { crate::codeview::readable_on(t.strong, t.code_bg) } else { crate::codeview::code_text(t) });
        Self { font, italics: def.italic, base_colour }
    }

    fn line_height(&self, ui: &Ui) -> f32 {
        ui.fonts_mut(|f| f.row_height(&self.font)) + ui.spacing().extra_text_line_spacing
    }
}

/// A code block's code with the colours of its language (issue #898), in the page's monospace.
///
/// Its colours meet WCAG AA on the code background (`codeview::code_colour`), each line is as
/// tall as a text field makes it, and it reads left to right on any page, so the finished block
/// and the block being written in (pageedit.rs) are laid out the same.
pub(crate) fn code_job(ui: &Ui, language: &str, text: &str, t: &Tokens, style: &CodeStyle, wrap: f32) -> LayoutJob {
    let line_height = style.line_height(ui);
    let mut job = crate::codeview::code_block_job(text, language, t, style.font.clone(), wrap, style.base_colour);
    for section in &mut job.sections {
        section.format.line_height = Some(line_height);
        section.format.italics = style.italics;
    }
    job.halign = egui::Align::LEFT;
    job
}

/// A page's picture, as far as the window has it.
#[derive(Debug)]
enum Picture {
    /// Read: the name egui has it under, and its bytes.
    Ready(String, egui::load::Bytes),
    /// Being read. A picture in a synced folder that is not on this computer yet is downloaded
    /// as it is read, which can take seconds; the page goes on without it meanwhile.
    Loading,
    /// Not there, or not readable.
    Missing,
}

/// A file's size and time, which say whether what was read of it is still what it holds.
type Stamp = (u64, Option<std::time::SystemTime>);

/// The pictures of the pages shown so far, kept by file, and the ones on their way.
#[derive(Default)]
struct Pictures {
    /// What was read of each file: its stamp then, the name egui has it under, and its bytes.
    kept: std::collections::HashMap<std::path::PathBuf, (Stamp, String, std::sync::Arc<[u8]>)>,
    /// Asked for and not read yet.
    reading: std::collections::HashSet<std::path::PathBuf>,
    /// Could not be read, at the stamp the file had: not asked for again until it changes.
    failed: std::collections::HashMap<std::path::PathBuf, Stamp>,
    /// The frame the waiting below was counted for, and how much of [`WAIT_PER_FRAME`] it has
    /// left.
    waited: (Option<u64>, std::time::Duration),
    /// How many times a picture was read from disk, for tests.
    #[cfg(test)]
    reads: usize,
}

/// How long a frame waits, all its pictures together, for pictures being read. A picture on
/// this computer's own disk is read well within it and drawn in the same frame, as before; one
/// still being downloaded is not, and is drawn when it comes instead of holding up the window.
#[cfg(not(test))]
const WAIT_PER_FRAME: std::time::Duration = std::time::Duration::from_millis(12);
/// Tests draw many windows at once on a busy machine, and a picture read from their own disk
/// must still be there in the frame that asked for it.
#[cfg(test)]
const WAIT_PER_FRAME: std::time::Duration = std::time::Duration::from_secs(1);

/// How long a picture reader with nothing to read waits for more before it ends.
#[cfg(not(target_arch = "wasm32"))]
const READER_IDLE: std::time::Duration = std::time::Duration::from_secs(30);

type PageImages = std::sync::Arc<std::sync::Mutex<Pictures>>;

fn page_images(ctx: &egui::Context) -> PageImages {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<PageImages>(egui::Id::new("notecraft-page-images")).clone())
}

/// How many times this window has read a picture from disk.
#[cfg(test)]
fn picture_reads(ctx: &egui::Context) -> usize {
    page_images(ctx).lock().map_or(0, |p| p.reads)
}

/// The picture `src` of the page in `page_dir`, without waiting for it. Asked every frame for
/// every picture drawn; a picture not read yet is read on the pictures' own thread, one at a
/// time in the order they are asked for, so the top of a page comes first, and the window is
/// drawn again when it is in.
fn picture(ctx: &egui::Context, page_dir: &Path, src: &str) -> Picture {
    let Some(path) = page_asset_path(page_dir, src) else { return Picture::Missing };
    // Asked every frame for every picture drawn: kept a moment, so a page of printouts on a
    // synced folder does not ask its mount hundreds of times a frame.
    let seen = crate::fscache::seen(&path);
    if !seen.exists {
        return Picture::Missing;
    }
    let stamp = (seen.len, seen.modified);
    let store = page_images(ctx);
    let Ok(mut pictures) = store.lock() else { return Picture::Missing };
    if let Some((had, uri, bytes)) = pictures.kept.get(&path)
        && *had == stamp
    {
        return Picture::Ready(uri.clone(), egui::load::Bytes::Shared(bytes.clone()));
    }
    if pictures.failed.get(&path) == Some(&stamp) {
        return Picture::Missing;
    }
    if !pictures.reading.insert(path.clone()) {
        return Picture::Loading;
    }
    // Per frame, not per pass: a frame drawn twice (a zoom drawn again about the pointer) waits
    // once.
    let frame = ctx.cumulative_frame_nr();
    // Counted afresh in each frame, the window's first one too.
    if pictures.waited.0 != Some(frame) {
        pictures.waited = (Some(frame), WAIT_PER_FRAME);
    }
    let budget = pictures.waited.1;
    drop(pictures);
    let (done, read) = std::sync::mpsc::channel();
    let job = PictureRead { path, stamp, store: store.clone(), ctx: ctx.clone(), done };
    match send_to_reader(job) {
        Ok(()) => {
            // Waited for, a moment: on a local disk it is here before the frame goes on.
            let started = std::time::Instant::now();
            let came = !budget.is_zero() && read.recv_timeout(budget).is_ok();
            if let Ok(mut pictures) = store.lock() {
                pictures.waited.1 = budget.saturating_sub(started.elapsed());
            }
            if came { picture(ctx, page_dir, src) } else { Picture::Loading }
        }
        // No thread to read on (the web build has none): read here, as before. The picture is
        // then kept, or marked as not readable, so asking again answers at once.
        Err(job) => {
            job.run();
            picture(ctx, page_dir, src)
        }
    }
}

/// One picture to read, and where to put it.
struct PictureRead {
    path: std::path::PathBuf,
    stamp: Stamp,
    store: PageImages,
    ctx: egui::Context,
    /// Told when the read is done, for a frame still waiting for it.
    done: std::sync::mpsc::Sender<()>,
}

impl PictureRead {
    fn run(self) {
        // Read and copied into shared bytes before the store is locked: the window waits on that
        // lock, and copying a large picture took the time it is not to spend waiting.
        let read = std::fs::read(&self.path).map(std::sync::Arc::<[u8]>::from);
        let mut evicted = std::collections::HashMap::new();
        let Ok(mut pictures) = self.store.lock() else { return };
        pictures.reading.remove(&self.path);
        #[cfg(test)]
        {
            pictures.reads += 1;
        }
        match read {
            Ok(bytes) => {
                let nanos = self.stamp.1.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
                let uri = format!("bytes://page-image/{}#{}-{nanos}", self.path.display(), self.stamp.0);
                // Pictures of pages no longer shown would pile up; past a generous size the store
                // starts over.
                let held: usize = pictures.kept.values().map(|(_, _, b)| b.len()).sum();
                if held + bytes.len() > PAGE_IMAGES_MAX_BYTES {
                    // Let go of after the lock: freeing them is not the window's to wait for.
                    evicted = std::mem::take(&mut pictures.kept);
                }
                pictures.failed.remove(&self.path);
                pictures.kept.insert(self.path, (self.stamp, uri, bytes));
            }
            Err(e) => {
                log::warn!("picture not read: {:?}: {e}", self.path);
                pictures.failed.insert(self.path, self.stamp);
            }
        }
        drop(pictures);
        drop(evicted);
        // Told to a frame still waiting, and drawn again in any case: the frame may have stopped
        // waiting just as the read came in.
        let _ = self.done.send(());
        self.ctx.request_repaint();
    }
}

/// Hands a read to the pictures' thread, started the first time it is needed. Gives the read
/// back when there is no such thread.
fn send_to_reader(job: PictureRead) -> Result<(), PictureRead> {
    #[cfg(target_arch = "wasm32")]
    {
        Err(job)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        static READERS: std::sync::OnceLock<Readers> = std::sync::OnceLock::new();
        READERS.get_or_init(Readers::new).send(job)
    }
}

/// The threads pictures are read on, and the reads waiting for one.
#[cfg(not(target_arch = "wasm32"))]
struct Readers {
    queue: std::sync::mpsc::Sender<PictureRead>,
    waiting: std::sync::Arc<std::sync::Mutex<std::sync::mpsc::Receiver<PictureRead>>>,
    /// Readers with nothing to read.
    idle: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// Reads queued and not taken by a reader yet.
    queued: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    /// Readers running, busy or not.
    live: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Readers {
    fn new() -> Self {
        let (queue, waiting) = std::sync::mpsc::channel();
        Readers {
            queue,
            waiting: std::sync::Arc::new(std::sync::Mutex::new(waiting)),
            idle: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            queued: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            live: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        }
    }

    /// Queues a read for a reader, starting one first when more reads wait than readers are free
    /// to take them. There is no cap: a reader stuck on a hung mount keeps its thread, but every
    /// other picture gets one of its own, and a reader left with nothing to do ends after
    /// [`READER_IDLE`]. A picture is asked for once while it is being read, so there are never
    /// more readers than pictures waiting. When no reader can be started, the read is given back
    /// to be made in place, so it is not left queued with nobody to take it.
    ///
    /// Counting only free readers was not enough: reads queued one after another all saw the same
    /// free reader before it took the first, and waited behind it if it stuck.
    fn send(&self, job: PictureRead) -> Result<(), PictureRead> {
        use std::sync::atomic::Ordering;
        // Counted before it is queued: a free reader may take it, and count it off, at once.
        let waiting_reads = self.queued.fetch_add(1, Ordering::SeqCst) + 1;
        // No reader could be started: a reader running, busy or not, comes to the queue in time,
        // so the read waits for it; with none running at all it is read in place.
        if waiting_reads > self.idle.load(Ordering::SeqCst) && !self.start_reader() && self.live.load(Ordering::SeqCst) == 0 {
            self.queued.fetch_sub(1, Ordering::SeqCst);
            return Err(job);
        }
        if let Err(e) = self.queue.send(job) {
            self.queued.fetch_sub(1, Ordering::SeqCst);
            return Err(e.0);
        }
        Ok(())
    }

    /// Starts a reader. False when the system has no thread to give.
    fn start_reader(&self) -> bool {
        use std::sync::atomic::Ordering;
        let (waiting, idle, queued, live) = (self.waiting.clone(), self.idle.clone(), self.queued.clone(), self.live.clone());
        let started = std::thread::Builder::new().name("notecraft-pictures".into()).spawn(move || {
            // Counted as running once it runs, not when it was asked for: a reader still starting,
            // whose start may yet fail, is no reason to leave a read queued for it.
            live.fetch_add(1, Ordering::SeqCst);
            loop {
                idle.fetch_add(1, Ordering::SeqCst);
                // Idle from now, not from when the queue is free: readers waiting their turn for
                // the queue do not each wait the whole time again once they have it.
                let until = std::time::Instant::now() + READER_IDLE;
                // The queue is held only to take the next read, not while reading it.
                let next = waiting.lock().ok().map(|q| q.recv_timeout(until.saturating_duration_since(std::time::Instant::now())));
                idle.fetch_sub(1, Ordering::SeqCst);
                match next {
                    Some(Ok(job)) => {
                        queued.fetch_sub(1, Ordering::SeqCst);
                        job.run();
                    }
                    // Nothing to read for a while: the reader ends, unless a read was queued as it
                    // gave up waiting, counting on it; then it stays for that read.
                    Some(Err(std::sync::mpsc::RecvTimeoutError::Timeout)) => {
                        if queued.load(Ordering::SeqCst) > 0 {
                            continue;
                        }
                        live.fetch_sub(1, Ordering::SeqCst);
                        if queued.load(Ordering::SeqCst) > 0 {
                            live.fetch_add(1, Ordering::SeqCst);
                            continue;
                        }
                        break;
                    }
                    // The queue is gone: nothing more will come.
                    _ => {
                        live.fetch_sub(1, Ordering::SeqCst);
                        break;
                    }
                }
            }
        });
        started.is_ok()
    }
}

/// How much picture data [`picture`] keeps before it starts over.
const PAGE_IMAGES_MAX_BYTES: usize = 512 * 1024 * 1024;

/// `file:///C:/dir/a%20b.png` or `file:///home/me/a%20b.png`: the form egui's file
/// loader reads on every platform (three slashes, spaces and symbols percent-encoded).
fn file_uri(path: &str) -> String {
    let p = path.replace('\\', "/");
    let p = if p.starts_with('/') { p } else { format!("/{p}") };
    let mut out = String::from("file://");
    for b in p.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The same formats [`job`] uses, as ranges into the line's own text, for the bidi painter.
fn pieces(ctx: &egui::Context, spans: &[Span], size: f32, color: egui::Color32, tokens: &Tokens) -> Vec<crate::bidi::Piece> {
    let mut out = Vec::new();
    let mut at = 0usize;
    for s in spans {
        if s.image.is_some() {
            continue;
        }
        let text = if s.math { format!("${}$", s.text) } else { s.text.clone() };
        let end = at + text.len();
        out.push((at..end, format_with_family(ctx, s, size, color, tokens)));
        at = end;
    }
    out
}

fn format_with_family(ctx: &egui::Context, span: &Span, size: f32, color: egui::Color32, tokens: &Tokens) -> TextFormat {
    let mut format = format_of(span, size, color, tokens);
    if !span.code
        && !span.math
        && let Some(name) = span.font_family.as_deref()
    {
        let family = crate::fonts::named_family(name);
        if ctx.fonts(|fonts| fonts.definitions().families.contains_key(&family)) {
            format.font_id.family = family;
        }
    }
    format
}

/// How one span is drawn.
fn format_of(s: &Span, size: f32, color: egui::Color32, tokens: &Tokens) -> TextFormat {
    let mono = s.code || s.math;
    let size = s.font_size.map_or(size, |points| size * f32::from(points) / 11.0);
    let size = if s.script.is_some() { size * 0.7 } else { size };
    let c = if let Some(chosen) = s.colour.as_deref().and_then(|hex| crate::textcolour::shown_text(hex, tokens.editor, tokens.text)) {
        // A colour the writer chose, kept readable on this theme (#260).
        chosen
    } else if s.link.is_some() {
        tokens.link
    } else if s.bold {
        tokens.strong
    } else {
        color
    };
    let marked = s.highlight.as_deref().and_then(|hex| crate::textcolour::shown_highlight(hex, tokens));
    TextFormat {
        font_id: if mono { FontId::monospace(size * 0.92) } else { FontId::proportional(size) },
        color: c,
        italics: s.italic || s.math,
        underline: if s.link.is_some() || s.underline { Stroke::new(1.0, c) } else { Stroke::NONE },
        strikethrough: if s.strike { Stroke::new(1.0, c) } else { Stroke::NONE },
        valign: if s.script == Some(notecraft_formats::markdown::Script::Superscript) { egui::Align::TOP } else { egui::Align::BOTTOM },
        background: if s.code { tokens.code_bg } else { marked.unwrap_or(egui::Color32::TRANSPARENT) },
        ..TextFormat::default()
    }
}

pub fn job(ui: &Ui, spans: &[Span], size: f32, color: egui::Color32, tokens: &Tokens, page: Option<Dir>) -> LayoutJob {
    let mut job = LayoutJob { halign: crate::pagetext::halign(&text_of(spans), page), ..LayoutJob::default() };
    job.wrap.max_width = ui.available_width();
    for s in spans {
        if s.image.is_some() {
            continue;
        }
        let format = format_with_family(ui.ctx(), s, size, color, tokens);
        let text = if s.math { format!("${}$", s.text) } else { s.text.clone() };
        job.append(&text, 0.0, format);
    }
    job
}

/// The editor's own job: the same runs [`job`] draws, but emitting exactly the caret's
/// visible text — an inline image as one object character and maths without its dollars —
/// so the galley the caret measures is the text it edits.
pub fn edit_job(ui: &Ui, spans: &[Span], size: f32, color: egui::Color32, tokens: &Tokens, page: Option<Dir>, width: f32) -> LayoutJob {
    let mut job = LayoutJob { halign: crate::pagetext::halign(&edit_text_of(spans), page), ..LayoutJob::default() };
    job.wrap.max_width = width;
    for s in spans {
        let format = format_with_family(ui.ctx(), s, size, color, tokens);
        if s.image.is_some() {
            job.append("\u{fffc}", 0.0, TextFormat::default());
        } else {
            job.append(&s.text, 0.0, format);
        }
    }
    job
}

fn edit_text_of(spans: &[Span]) -> String {
    spans.iter().map(|s| if s.image.is_some() { "\u{fffc}".to_string() } else { s.text.clone() }).collect()
}

/// The rectangles to lay behind a selection inside a galley egui laid out: one to a row,
/// so a paragraph wrapped over three lines gets three bands and not one tall box.
///
/// `a` and `b` are bytes of the galley's own text. A row that the selection does not touch
/// gives nothing; a row it covers end to end gives the whole row.
fn selection_bands(galley: &egui::Galley, a: usize, b: usize) -> Vec<egui::Rect> {
    let text = galley.text();
    // epaint counts in characters, the page counts in bytes.
    let chars_to = |at: usize| text.get(..at.min(text.len())).map(|t| t.chars().count()).unwrap_or(0);
    let (a, b) = (chars_to(a.min(b)), chars_to(a.max(b)));
    if a == b {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut before = 0usize;
    for placed in &galley.rows {
        let mut covered: Option<(f32, f32)> = None;
        for (n, glyph) in placed.row.glyphs.iter().enumerate() {
            let at = before + n;
            if at < a || at >= b {
                continue;
            }
            let (x0, x1) = (glyph.pos.x, glyph.pos.x + glyph.advance_width);
            covered = Some(match covered {
                Some((l, r)) => (l.min(x0), r.max(x1)),
                None => (x0, x1),
            });
        }
        // A row that ends a paragraph swallowed its newline, which still counts as a
        // character of the text; otherwise the next row would start one short.
        before += placed.char_count_including_newline().0;
        if let Some((left, right)) = covered {
            let top = placed.pos.y;
            out.push(egui::Rect::from_min_max(
                egui::pos2(placed.pos.x + left, top),
                egui::pos2(placed.pos.x + right.max(left + 1.0), top + placed.row.size.y),
            ));
        }
    }
    out
}

/// The link of the letter under `at`, a point in the galley's own frame, when `galley` was laid
/// out from `spans` by [`job`]. Only a letter itself counts: the room beside the words and
/// between the rows is not a link (issue #1268).
pub fn link_at_letter(galley: &egui::Galley, spans: &[Span], at: egui::Vec2) -> Option<String> {
    // A letter is matched to its character by counting, which needs one letter for each
    // character. The text layout gives a right-to-left word of several letters more letters
    // than that, and a wrong link is worse than none: such a row answers with no link.
    let laid: usize = galley.rows.iter().map(|placed| placed.char_count_including_newline().0).sum();
    if laid != galley.job.text.chars().count() {
        return None;
    }
    let mut before = 0usize;
    let mut letter = None;
    for placed in &galley.rows {
        let (top, bottom) = (placed.pos.y, placed.pos.y + placed.row.size.y);
        if at.y >= top && at.y < bottom {
            // A letter reaches to where the next one to its right starts: the letters are placed
            // on whole pixels, so a letter's own width can stop short of its neighbour. The next
            // one is found by where it is drawn, not by its place in the row, because a right-to-
            // left run is moved along the row without its letters being put in order.
            let glyphs = &placed.row.glyphs;
            let mut starts: Vec<f32> = glyphs.iter().map(|g| g.pos.x).collect();
            starts.sort_by(f32::total_cmp);
            letter = glyphs.iter().position(|g| {
                let right = starts.iter().copied().find(|&start| start > g.pos.x).unwrap_or(g.pos.x + g.advance_width);
                at.x >= placed.pos.x + g.pos.x && at.x < placed.pos.x + right
            });
            if let Some(n) = letter {
                letter = Some(before + n);
                break;
            }
        }
        before += placed.char_count_including_newline().0;
    }
    let letter = letter?;
    // The characters [`job`] wrote for each span, in order: maths between its dollars, and
    // nothing for a picture.
    let mut start = 0usize;
    for s in spans {
        if s.image.is_some() {
            continue;
        }
        let count = s.text.chars().count() + if s.math { 2 } else { 0 };
        if letter < start + count {
            return s.link.clone();
        }
        start += count;
    }
    None
}

/// Which way a block's words read, given the direction of the page they are on.
pub fn dir_of(spans: &[Span], page: Option<Dir>) -> Dir {
    notecraft_model::direction_in(&text_of(spans), page)
}

thread_local! {
    /// The places found on the page (issue #526) in the block being drawn: drawn bytes, and
    /// whether each is the current one. Set round one block's drawing by [`light_found`].
    static FOUND: std::cell::RefCell<Vec<(usize, usize, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Lights the places found in the block about to be drawn, until the guard is dropped.
pub(crate) fn light_found(found: Vec<(usize, usize, bool)>) -> FoundGuard {
    FOUND.with(|f| *f.borrow_mut() = found);
    FoundGuard
}

/// Puts the lit places away when the block is drawn.
pub(crate) struct FoundGuard;

impl Drop for FoundGuard {
    fn drop(&mut self) {
        FOUND.with(|f| f.borrow_mut().clear());
    }
}

thread_local! {
    /// The words spelt wrong (issue #276) in the block being drawn, as drawn bytes. Set round
    /// one block's drawing by [`mark_misspelled`].
    static MISSPELLED: std::cell::RefCell<Vec<(usize, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Underlines the words spelt wrong in the block about to be drawn, until the guard is dropped.
pub(crate) fn mark_misspelled(words: Vec<(usize, usize)>) -> MisspelledGuard {
    MISSPELLED.with(|m| *m.borrow_mut() = words);
    MisspelledGuard
}

/// Puts the underlines away when the block is drawn.
pub(crate) struct MisspelledGuard;

impl Drop for MisspelledGuard {
    fn drop(&mut self) {
        MISSPELLED.with(|m| m.borrow_mut().clear());
    }
}

/// The line under a word spelt wrong: red, as every editor draws it, and thick enough to be
/// seen at a glance on a light or a dark page.
pub(crate) const MISSPELLED_LINE: egui::Stroke = egui::Stroke { width: 1.6, color: egui::Color32::from_rgb(220, 38, 38) };

/// Gives the places found a background behind their words, the current one stronger, and the
/// words spelt wrong a red line under them. Only when the job's words are the spans' words, so
/// nothing is ever marked in the wrong spot.
fn light_job(job: &mut egui::text::LayoutJob, spans: &[Span]) {
    let found = FOUND.with(|f| f.borrow().clone());
    let wrong = MISSPELLED.with(|m| m.borrow().clone());
    if (found.is_empty() && wrong.is_empty()) || job.text != text_of(spans) {
        return;
    }
    let mut sections = Vec::with_capacity(job.sections.len() + found.len() * 2);
    for section in job.sections.drain(..) {
        let range = section.byte_range.start.0..section.byte_range.end.0;
        let mut cuts = vec![range.start, range.end];
        cuts.extend(found.iter().flat_map(|(a, b, _)| [*a, *b]).filter(|c| *c > range.start && *c < range.end));
        cuts.extend(wrong.iter().flat_map(|(a, b)| [*a, *b]).filter(|c| *c > range.start && *c < range.end));
        cuts.sort_unstable();
        cuts.dedup();
        for pair in cuts.windows(2) {
            let mut piece = section.clone();
            piece.byte_range = egui::text::ByteIndex(pair[0])..egui::text::ByteIndex(pair[1]);
            if pair[0] != range.start {
                piece.leading_space = 0.0;
            }
            if let Some((_, _, current)) = found.iter().find(|(a, b, _)| *a <= pair[0] && pair[1] <= *b) {
                piece.format.background = if *current { FOUND_CURRENT } else { FOUND_OTHER };
            }
            if wrong.iter().any(|(a, b)| *a <= pair[0] && pair[1] <= *b) {
                piece.format.underline = MISSPELLED_LINE;
            }
            sections.push(piece);
        }
    }
    job.sections = sections;
}

/// The colours behind the places found: a pale yellow for each, an orange for the current one,
/// see-through enough that the words read on a light or a dark page.
pub(crate) const FOUND_OTHER: egui::Color32 = egui::Color32::from_rgba_premultiplied(110, 92, 0, 110);
pub(crate) const FOUND_CURRENT: egui::Color32 = egui::Color32::from_rgba_premultiplied(170, 85, 0, 170);

/// The text bounds and, when asked, the character hit in the layout actually drawn.
pub(crate) struct DrawnWords {
    pub(crate) bounds: egui::Rect,
    pub(crate) character: Option<usize>,
    pub(crate) anchor: Option<usize>,
}

impl DrawnWords {
    fn from_bounds(bounds: egui::Rect) -> Self {
        Self { bounds, character: None, anchor: None }
    }
}

// The live pointer and press origin, resolved against the same drawing. Ink
// taps ask only for the first point.
type WordPoints = [Option<egui::Pos2>; 2];

fn words_on_galley(bounds: egui::Rect, origin: egui::Pos2, galley: &egui::Galley, points: WordPoints) -> DrawnWords {
    let [character, anchor] = points.map(|p| p.filter(|&p| bounds.contains(p)).map(|p| galley.cursor_from_pos(p - origin).index.0));
    DrawnWords { bounds, character, anchor }
}

/// Retain the label's exact layout for pointer hits, without changing how it is drawn.
fn draw_words_label(ui: &mut Ui, label: egui::Label, points: WordPoints) -> DrawnWords {
    if points == [None, None] {
        return DrawnWords::from_bounds(ui.add(label).rect);
    }
    let (origin, galley, response) = label.layout_in_ui(ui);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, ui.is_enabled(), galley.text()));
    let words = words_on_galley(response.rect, origin, &galley, points);
    if ui.is_rect_visible(response.rect) {
        ui.painter().galley(origin, galley, ui.visuals().text_color());
    }
    words
}

/// Inline maths at the size its span asks for (#1070): a chosen font size scales it
/// the same way [`format_of`] scales words, from the 11pt the sizes are named in.
fn math_size(span: &Span, size: f32) -> f32 {
    let size = span.font_size.map_or(size, |points| size * f32::from(points) / 11.0);
    let size = if span.script.is_some() { size * 0.7 } else { size };
    size * 1.05
}

/// Draws spans as wrapped text. A paragraph with inline math flows text and formulas
/// together; one without math is a single label. Right-to-left text hangs from the right
/// edge, which is where a reader of Arabic or Hebrew starts.
///
/// With `justify`, every line of the paragraph but the last is made to reach the column.
/// Which way that is done follows the words. A paragraph that reads right to left is
/// stretched by kashida, the way a scribe lengthens the joins inside the words, so the
/// spaces stay as they were and the page keeps an even colour. A paragraph that reads left
/// to right has no such joins, so it is justified the Latin way, by widening the spaces,
/// which is what egui's own layout does.
#[allow(clippy::too_many_arguments)]
fn draw_spans(
    ui: &mut Ui,
    spans: &[Span],
    size: f32,
    color: egui::Color32,
    tokens: &Tokens,
    page: Option<Dir>,
    mark: Option<Mark>,
    // The bytes of this block's words that are selected, when a selection reaches into it
    // from a drag that crossed more than one paragraph.
    selected: Option<(usize, usize)>,
    // The least height of a line (issue #275), already scaled to the zoom; 0 asks for nothing.
    floor: f32,
    hit: WordPoints,
) -> DrawnWords {
    let justify = mark.and_then(Mark::strength);
    let align = mark.and_then(Mark::align);
    if !spans.iter().any(|s| s.math) {
        // A line that mixes the two directions is drawn by egui in the wrong order, and a
        // paragraph that reads right to left is not wrapped by it, so both go through the
        // bidi painter: parley says where each run belongs, egui still draws them, and the
        // marks inside the words are kept.
        let text = text_of(spans);
        if crate::bidi::paints(&text, page) {
            let pieces = pieces(ui.ctx(), spans, size, color, tokens);
            let width = ui.available_width();
            // Kashida is for the joins of Arabic and Persian letters. A line that mixes the
            // two directions and reads left to right has nothing to stretch, and the bidi
            // painter has no way to widen its spaces, so it is drawn ragged; see
            // `docs/gaps.md`.
            let stretch = justify.filter(|_| dir_of(spans, page).is_rtl());
            let sel = selected.map(|range| crate::bidi::Selected { range, color: tokens.selection });
            let _floor = crate::bidi::floor(floor);
            let (bounds, [character, anchor]) = crate::bidi::show_with_hit(ui, &text, &pieces, size, width, page, stretch, align, sel, hit);
            return DrawnWords { bounds, character, anchor };
        }
        let mut job = job(ui, spans, size, color, tokens, page);
        crate::pagetext::floor_lines(ui.ctx(), &mut job, floor);
        light_job(&mut job, spans);
        // Latin has no joins to stretch, so a left-to-right paragraph is justified the way
        // egui does it, by widening the spaces. The strength is about kashidas and has
        // nothing to say here.
        job.justify = justify.is_some();
        if let Some(align) = align {
            // Set against an edge or the middle (issue #258): every line of the paragraph is
            // placed in the whole width of the column, the way a centred paragraph reads.
            let h = egui_align(align);
            let Some((a, b)) = selected else {
                return ui.with_layout(egui::Layout::top_down(h), |ui| draw_words_label(ui, egui::Label::new(job).halign(h).wrap(), hit)).inner;
            };
            // Something is selected: laid out here so the selection goes behind the words.
            job.halign = h;
            job.wrap.max_width = ui.available_width();
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), galley.size().y), egui::Sense::hover());
            let at = match h {
                egui::Align::Center => row.center_top(),
                egui::Align::Max => row.right_top(),
                egui::Align::Min => row.left_top(),
            };
            let resp = ui.interact(galley.rect.translate(at.to_vec2()), ui.id().with(("aligned", row.min.y as i32)), egui::Sense::hover());
            let (enabled, said) = (ui.is_enabled(), galley.text().to_string());
            resp.widget_info(move || egui::WidgetInfo::labeled(egui::WidgetType::Label, enabled, &said));
            for band in selection_bands(&galley, a, b) {
                ui.painter().rect_filled(band.translate(at.to_vec2()), 1.0, tokens.selection);
            }
            let words = words_on_galley(resp.rect, at, &galley, hit);
            ui.painter().galley(at, galley, color);
            return words;
        }
        return match selected {
            // Nothing selected here: egui's own label, which is what this has always been.
            None if !dir_of(spans, page).is_rtl() => draw_words_label(ui, egui::Label::new(job), hit),
            None => ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| draw_words_label(ui, egui::Label::new(job), hit)).inner,
            // Something is. The galley is laid out here so the selection can go behind the
            // words rather than over them, which a label gives no way to do.
            Some((a, b)) => {
                let galley = ui.fonts_mut(|f| f.layout_job(job));
                let (rect, resp) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
                let (enabled, said) = (ui.is_enabled(), galley.text().to_string());
                resp.widget_info(move || egui::WidgetInfo::labeled(egui::WidgetType::Label, enabled, &said));
                for band in selection_bands(&galley, a, b) {
                    ui.painter().rect_filled(band.translate(rect.min.to_vec2()), 1.0, tokens.selection);
                }
                let words = words_on_galley(rect, rect.min, &galley, hit);
                ui.painter().galley(rect.min, galley, color);
                words
            }
        };
    }
    let bounds = ui
        .horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let mut run: Vec<Span> = Vec::new();
            for s in spans {
                if s.math {
                    if !run.is_empty() {
                        let mut text = job(ui, &run, size, color, tokens, page);
                        crate::pagetext::floor_lines(ui.ctx(), &mut text, floor);
                        ui.label(text);
                        run.clear();
                    }
                    crate::mathview::inline(ui, &s.text, math_size(s, size), color);
                    // A zero-wide strut the least line height tall, on the formula's own row (it
                    // follows the formula, so a formula that wrapped takes it along): a row that holds
                    // only a formula is opened up like the rows of words (issue #275).
                    if floor > 0.0 {
                        ui.allocate_exact_size(egui::vec2(0.0, floor), egui::Sense::hover());
                    }
                } else {
                    run.push(s.clone());
                }
            }
            if !run.is_empty() {
                let mut text = job(ui, &run, size, color, tokens, page);
                crate::pagetext::floor_lines(ui.ctx(), &mut text, floor);
                ui.label(text);
            }
        })
        .response
        .rect;
    DrawnWords::from_bounds(bounds)
}

/// The egui alignment of a paragraph's edge.
pub fn egui_align(align: Align) -> egui::Align {
    match align {
        Align::Left => egui::Align::LEFT,
        Align::Center => egui::Align::Center,
        Align::Right => egui::Align::RIGHT,
    }
}

/// A mark with its justification dropped: a heading is aligned, never stretched.
fn aligned_only(mark: Option<Mark>) -> Option<Mark> {
    mark.filter(|m| m.align().is_some())
}

fn text_of(spans: &[Span]) -> String {
    spans.iter().filter(|s| s.image.is_none()).map(|s| s.text.as_str()).collect()
}

/// The size of the ordinary words of a page, at 100%.
pub const BODY_SIZE: f32 = 14.5;

fn active_styles_id() -> egui::Id {
    egui::Id::new("notecraft-active-styles")
}

/// Stores the active [`notecraft_model::StyleSet`] for the current frame on `ctx` (issue #1027).
pub fn set_active_styles(ctx: &egui::Context, styles: &notecraft_model::StyleSet) {
    let families = notecraft_model::StyleKind::ALL.iter().filter_map(|&kind| styles.get(kind).font_family.clone()).collect();
    let _ = crate::fonts::ensure_page_fonts(ctx, &families);
    ctx.data_mut(|d| d.insert_temp(active_styles_id(), styles.clone()));
}

/// Returns the active [`notecraft_model::StyleSet`] on `ctx`, falling back to `StyleSet::default()`.
pub fn active_styles(ctx: &egui::Context) -> notecraft_model::StyleSet {
    ctx.data(|d| d.get_temp::<notecraft_model::StyleSet>(active_styles_id())).unwrap_or_default()
}

/// Resolves `(size, color, def)` for a block's [`notecraft_model::StyleKind`].
pub fn block_style(
    kind: notecraft_model::StyleKind,
    styles: &notecraft_model::StyleSet,
    tokens: &Tokens,
    body_color: egui::Color32,
) -> (f32, egui::Color32, notecraft_model::StyleDef) {
    let def = styles.get(kind).clone();
    let default_color = if def.bold {
        tokens.strong
    } else {
        match kind {
            notecraft_model::StyleKind::Heading1
            | notecraft_model::StyleKind::Heading2
            | notecraft_model::StyleKind::Heading3
            | notecraft_model::StyleKind::Heading4
            | notecraft_model::StyleKind::Heading5
            | notecraft_model::StyleKind::Heading6 => tokens.strong,
            notecraft_model::StyleKind::Citation | notecraft_model::StyleKind::Quote => tokens.muted,
            _ => body_color,
        }
    };
    let color = def.color.as_deref().and_then(|hex| crate::textcolour::shown_text(hex, tokens.editor, tokens.text)).unwrap_or(default_color);
    (def.size, color, def)
}

/// Applies block-level style defaults (`italic`, `font_family`) to spans that don't override them.
pub fn apply_style_defaults<'a>(spans: &'a [Span], def: &notecraft_model::StyleDef) -> Cow<'a, [Span]> {
    if !def.italic && def.font_family.is_none() {
        return Cow::Borrowed(spans);
    }
    let out: Vec<Span> = spans
        .iter()
        .map(|s| {
            let mut s = s.clone();
            if def.italic {
                s.italic = true;
            }
            if s.font_family.is_none() {
                s.font_family = def.font_family.clone();
            }
            s
        })
        .collect();
    Cow::Owned(out)
}

/// The size a heading of `level` is drawn at on the page, at 100%. The Styles gallery draws its
/// rows to the same scale (issue #373), so the list shows the levels as the page will.
pub fn heading_size(level: u8) -> f32 {
    match level {
        1 => 28.0,
        2 => 22.0,
        3 => 18.0,
        _ => 16.0,
    }
}

/// The type size a block's words are drawn at here.
fn size_of_block(block: &Block) -> f32 {
    match block {
        Block::Heading { level, .. } => heading_size(*level),
        _ => BODY_SIZE,
    }
}

/// The font size for a list item marker (bullet or number), matching the body text size.
pub(crate) fn item_marker_size(spans: &[Span], zoom: f32) -> f32 {
    let base = 14.5 * zoom;
    spans.iter().filter(|s| s.image.is_none()).find_map(|s| s.font_size).map_or(base, |points| base * f32::from(points) / 11.0)
}

/// The link under a point in a block the bidi painter drew, if the point is on one. `at` is
/// measured from the block's top left corner and `width` is the block's width. `None` for a
/// block egui drew (the caller maps those through egui's own layout) and for a point on no
/// link. The lookup goes through parley, the same way the drawing did, so a click on a
/// right-to-left or mixed line lands on the word under the pointer.
pub fn link_at_point(block: &Block, at: egui::Vec2, width: f32, page: Option<Dir>) -> Option<String> {
    let spans = match block {
        Block::Heading { spans, .. } | Block::Paragraph(spans, _) | Block::Quote(spans, _) | Block::Item { spans, .. } => spans,
        _ => return None,
    };
    if spans.iter().any(|s| s.math) {
        return None;
    }
    // Attachment cards are rendered as a compact linked image before the
    // label text. The text mapper deliberately skips image spans, so handle
    // the card's own 48x56 hit area before mapping the remaining words.
    if at.x >= 0.0
        && at.x <= 56.0
        && at.y >= 0.0
        && at.y <= 64.0
        && spans.iter().any(|s| s.image.is_some())
        && let Some(href) = spans.iter().find_map(|s| s.link.clone())
    {
        return Some(href);
    }
    // What is drawn: the words without a tag's marker, beside the mark or the bullet.
    let (spans, mark) = match tagged(spans) {
        Some((_, stripped)) => (stripped, 21.0),
        None => (spans.clone(), 0.0),
    };
    let text = text_of(&spans);
    if !crate::bidi::paints(&text, page) {
        return None;
    }
    let lead = mark
        + match block {
            Block::Item { depth, .. } => 8.0 + *depth as f32 * 18.0 + 22.0,
            Block::Quote(_, _) => 18.0,
            _ => 0.0,
        };
    // A right-to-left row puts its bullet or mark on the right, so the words start at the
    // left edge; a left-to-right row has them on the left.
    let rtl = dir_of(&spans, page).is_rtl();
    let x = if rtl { at.x } else { at.x - lead };
    let column = (width - lead).max(32.0);
    let byte = crate::bidi::hit(&text, egui::vec2(x, at.y), size_of_block(block), column, page);
    let mut start = 0usize;
    for s in &spans {
        if s.image.is_some() {
            continue;
        }
        let end = start + s.text.len();
        if byte >= start && byte < end {
            return s.link.clone();
        }
        start = end;
    }
    None
}

/// The box a picture is fitted into, keeping its shape.
///
/// The height must not come from `ui.available_height()`. A page scrolls, so once the
/// blocks above have filled the view there is no height left, and egui fits a picture into
/// a box of no height: it drew nothing at all, and a picture low on a long page was a gap
/// where a picture should be. Measured on 2026-10-19 on the Arabic showcase page, where the
/// same picture drew at the top of one page and vanished at the bottom of another.
fn picture_box(ui: &Ui, src: &str, zoom: f32) -> egui::Vec2 {
    // Parent columns already carry the page zoom; the picture's height is its own size.
    egui::vec2(ui.available_width(), picture_max_height(src, zoom))
}

/// How tall a picture without a size of its own may be drawn. A printout's page is a sheet of
/// paper, so it fills its box's width however tall that makes it, as a page put on the sheet
/// would; other pictures are kept to 480 points, so one photo does not fill the window.
fn picture_max_height(src: &str, zoom: f32) -> f32 {
    let name = src.rsplit(['/', '\\']).next().unwrap_or(src);
    let printout = name
        .rsplit_once(".printout-")
        .is_some_and(|(_, page)| page.strip_suffix(".png").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())));
    if printout { f32::INFINITY } else { 480.0 * zoom }
}

/// Where a picture still being read will go: a quiet box of about its size, so the page does
/// not jump far when it comes. A printout's height is not known before it is read, so its box
/// is a slide's, three quarters as tall as it is wide.
fn loading_picture(ui: &mut Ui, size: egui::Vec2) {
    let width = size.x.min(ui.available_width()).max(24.0);
    let height = if size.y.is_finite() { size.y } else { width * 0.75 };
    let (rect, _) = ui.allocate_exact_size(vec2(width, height.max(24.0)), egui::Sense::hover());
    let visuals = ui.visuals();
    ui.painter().rect_filled(rect, 4.0, visuals.faint_bg_color);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        crate::tl_id!("ui.loading_picture"),
        egui::FontId::proportional(12.0),
        visuals.weak_text_color(),
    );
}

fn draw_inline_images(ui: &mut Ui, spans: &[Span], page_dir: &Path, zoom: f32, block: usize, object_rect: &mut Option<egui::Rect>) {
    for s in spans {
        if let Some(src) = &s.image {
            // A linked image is the attachment-card form used by NoteCraft. Keep its generated
            // shell icon compact; standalone images still use the picture box.
            let size = if s.link.is_some() { egui::vec2(48.0 * zoom, 56.0 * zoom) } else { picture_box(ui, src, zoom) };
            match picture(ui.ctx(), page_dir, src) {
                Picture::Loading => loading_picture(ui, size),
                Picture::Ready(uri, bytes) => {
                    let response = ui.add(egui::Image::from_bytes(uri, bytes).fit_to_exact_size(size).sense(egui::Sense::hover()));
                    outline_highlight(ui, page_dir, src, response.rect);
                    *object_rect = Some(response.rect);
                    if s.link.is_none() {
                        record_rendered_image(ui.ctx(), block, response.rect, src);
                    }
                    if response.hovered() {
                        log::debug!("inline image render hover: src={src:?} rect={:?} pointer={:?}", response.rect, ui.ctx().pointer_latest_pos());
                    }
                }
                Picture::Missing => {
                    ui.weak(format!("[image: {} ({src})]", s.text));
                }
            }
        }
    }
}

/// True for a block that is more than styled text: a picture, a table, an equation, a
/// diagram. While the page is written on as text, these are drawn below it.
pub fn is_rich(block: &Block) -> bool {
    matches!(block, Block::Image { .. } | Block::Table { .. } | Block::MathBlock(_, _) | Block::Code { .. })
        || matches!(block, Block::Paragraph(spans, _) if spans.iter().any(|s| s.math || s.image.is_some()))
}

/// Draws only the blocks [`is_rich`] picks out. They are picked out of their page, so the
/// page's justification does not follow them here; none of them is a paragraph of words.
pub fn show_rich(ui: &mut Ui, blocks: &[Block], page_dir: &Path, tokens: &Tokens, page: Option<Dir>) {
    let rich: Vec<Block> = blocks.iter().filter(|b| is_rich(b)).cloned().collect();
    let _link = show(ui, &rich, page_dir, tokens, page, &Justified::default());
}

/// What happened in one block this frame.
pub struct BlockResponse {
    /// The area the block took, sensing clicks: this is how the caret lands in it.
    pub response: egui::Response,
    /// Bounds of the text, separate from any pictures in a mixed block.
    pub(crate) words: Option<DrawnWords>,
    /// A to-do box the user ticked or cleared, and its new state.
    pub task_set: Option<bool>,
    /// What a code block's header row changed (#898).
    pub code_edit: Option<CodeEdit>,
    /// The press was on a code block's header row (its chip or Copy), not on the code.
    pub header_hit: bool,
}

/// Draws blocks into `ui`. `page_dir` is the page's folder, used to find attachments.
/// Read only: to-do boxes are shown but not ticked (see [`show_block`]). A link is still
/// live: the target of one clicked this frame is returned, as written in the page.
pub fn show(ui: &mut Ui, blocks: &[Block], page_dir: &Path, tokens: &Tokens, page: Option<Dir>, justified: &Justified) -> Option<String> {
    show_zoomed(ui, blocks, page_dir, tokens, page, justified, 1.0)
}

/// Draws blocks at a page zoom while keeping the surrounding window unchanged.
fn line_floor_id() -> egui::Id {
    egui::Id::new("least-line-height-of-the-next-block")
}

/// Takes the least line height `make_room` left for the block about to be drawn, so it can
/// never reach a block drawn after it by some other path.
fn take_line_floor(ctx: &egui::Context) -> f32 {
    ctx.data_mut(|d| d.remove_temp::<f32>(line_floor_id())).unwrap_or(0.0)
}

/// Drops a least line height `make_room` left that no block asked for.
pub fn clear_room(ctx: &egui::Context) {
    take_line_floor(ctx);
}

/// Gets ready to draw the block at `index` of a column whose first block is `first`: leaves the
/// room the page gave it above (its own space before and the space after the block above,
/// when that one is in this column) and tells the block how tall its lines must be at least
/// (issue #275). Every loop that draws a page's blocks calls this, so editing, reading and the
/// pen view lay a paragraph out the same.
pub fn make_room(ui: &mut Ui, justified: &Justified, index: usize, first: usize, zoom: f32) {
    let own = justified.spacing_of(index).unwrap_or_default();
    let above = if index > first { justified.spacing_of(index - 1).map_or(0, |s| s.after) } else { 0 };
    let gap = f32::from(own.before) + f32::from(above);
    if gap > 0.0 {
        ui.add_space(gap * zoom);
    }
    let floor = f32::from(own.line) * zoom;
    ui.ctx().data_mut(|d| d.insert_temp(line_floor_id(), floor));
}

/// Holds the least line height of block `index` in force for the painter's hit tests and the
/// click on a link, for as long as the guard lives (issue #275), so a point is measured against
/// the lines that were drawn.
pub fn hold_floor(justified: &Justified, index: usize, zoom: f32) -> crate::bidi::Floor {
    crate::bidi::floor(f32::from(justified.spacing_of(index).unwrap_or_default().line) * zoom)
}

pub fn show_zoomed(
    ui: &mut Ui,
    blocks: &[Block],
    page_dir: &Path,
    tokens: &Tokens,
    page: Option<Dir>,
    justified: &Justified,
    zoom: f32,
) -> Option<String> {
    let mut link = None;
    for (i, block) in blocks.iter().enumerate() {
        make_room(ui, justified, i, 0, zoom);
        let _floor = hold_floor(justified, i, zoom);
        // Block headers belong to the box's frame controls, not the page content (see `pageedit`).
        let display_stamp = crate::pageedit::is_page_stamp(blocks, i).then(|| crate::date_formats::display_block(ui.ctx(), block)).flatten();
        let shown = display_stamp.as_ref().unwrap_or(block);
        let out = show_block_zoomed(ui, shown, i, page_dir, tokens, false, page, justified.mark_of(i), None, ui.id().with(("block", i)), zoom);
        // Wrap long lines is the device's, so it is kept even where the page is only read.
        if let Some(CodeEdit::Wrap(on)) = out.code_edit {
            ui.data_mut(|d| d.insert_temp(code_wrap_id(), on));
            ui.ctx().request_repaint();
        }
        let resp = out.response;
        if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
            && let Some(href) = crate::pageedit::link_under(ui, block, &resp, p, tokens, page, zoom)
        {
            link = Some(href);
        } else if resp.hovered() && resp.hover_pos().and_then(|p| crate::pageedit::link_under(ui, block, &resp, p, tokens, page, zoom)).is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
    link
}

/// Draws one block and reports what happened in it. With `live` the to-do box can be
/// ticked, which is what the page editor passes. With `justified` the block's lines are
/// made to reach the column; the page says which blocks those are, and only a paragraph
/// listens (see `notecraft_model::justify`).
#[allow(clippy::too_many_arguments)]
pub fn show_block(
    ui: &mut Ui,
    block: &Block,
    i: usize,
    page_dir: &Path,
    tokens: &Tokens,
    live: bool,
    page: Option<Dir>,
    // How the page lays this paragraph out: justified, or set against an edge (issue #258).
    justified: Option<Mark>,
    // What of this block's words a selection reaching across paragraphs covers, in bytes.
    selected: Option<(usize, usize)>,
    // The id the block senses under. The page editor passes the one its text box uses for
    // this block, so a drag that begins on the finished block carries straight on into the
    // text box when the caret lands in it on the next frame; egui tracks a drag against the
    // id that started it, and a different id here would drop the drag on the floor.
    id: egui::Id,
) -> BlockResponse {
    show_block_zoomed(ui, block, i, page_dir, tokens, live, page, justified, selected, id, 1.0)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn show_block_zoomed(
    ui: &mut Ui,
    block: &Block,
    i: usize,
    page_dir: &Path,
    tokens: &Tokens,
    live: bool,
    page: Option<Dir>,
    // How the page lays this paragraph out: justified, or set against an edge (issue #258).
    justified: Option<Mark>,
    selected: Option<(usize, usize)>,
    id: egui::Id,
    zoom: f32,
) -> BlockResponse {
    let points = if live {
        ui.input(|i| [i.pointer.interact_pos(), i.pointer.press_origin().filter(|_| i.pointer.is_decidedly_dragging())])
    } else {
        [None, None]
    };
    draw_block(ui, block, i, page_dir, tokens, live, page, justified, selected, id, zoom, true, points)
}

/// The ink view can ask where a finger tap fell in the rendered words without changing
/// the ordinary block hit area or making images editable.
#[allow(clippy::too_many_arguments)]
pub(crate) fn show_ink_block(
    ui: &mut Ui,
    block: &Block,
    i: usize,
    page_dir: &Path,
    tokens: &Tokens,
    page: Option<Dir>,
    justified: Option<Mark>,
    id: egui::Id,
    zoom: f32,
    word_hit: Option<egui::Pos2>,
) -> BlockResponse {
    draw_block(ui, block, i, page_dir, tokens, false, page, justified, None, id, zoom, true, [word_hit, None])
}

/// A background uses the same layout and image cache as a normal block. Its pictures are
/// still recorded for the secondary-click menu, while primary input goes to the foreground.
pub(crate) fn paint_background_block(ui: &mut Ui, block: &Block, i: usize, page_dir: &Path, tokens: &Tokens, page: Option<Dir>, zoom: f32) {
    let _ = draw_block(ui, block, i, page_dir, tokens, false, page, None, None, ui.id().with(i), zoom, false, [None, None]);
}

#[allow(clippy::too_many_arguments)]
fn draw_block(
    ui: &mut Ui,
    block: &Block,
    i: usize,
    page_dir: &Path,
    tokens: &Tokens,
    live: bool,
    page: Option<Dir>,
    justified: Option<Mark>,
    selected: Option<(usize, usize)>,
    id: egui::Id,
    zoom: f32,
    interactive: bool,
    word_hit: WordPoints,
) -> BlockResponse {
    // A drawing is shown as its picture until it has an editor of its own (RFC 0003, stage 1).
    if let Block::Drawing { alt, svg, emoji, .. } = block {
        let picture = Block::Image { alt: alt.clone(), src: svg.clone(), width: None, height: None, emoji: emoji.clone() };
        return draw_block(ui, &picture, i, page_dir, tokens, live, page, justified, selected, id, zoom, interactive, word_hit);
    }
    let start = ui.cursor().min;
    // The least height of a line this block was given, left for it by `make_room`.
    let floor = take_line_floor(ui.ctx());
    let body = ui.style().visuals.text_color();
    let mut task_set = None;
    let mut code_edit = None;
    let mut header_hit = false;
    let mut words = None;
    // Keep the actual painted bounds for rich-object hit testing.  The block's
    // layout row may be as wide as the page even when an image is narrower.
    let mut rendered_object_rect = None;
    let styles = active_styles(ui.ctx());
    {
        match block {
            Block::Heading { level, spans, .. } => {
                let (base_size, color, def) = block_style(notecraft_model::StyleKind::heading(*level), &styles, tokens, body);
                let size = base_size * zoom;
                ui.add_space(6.0 * zoom);
                match tagged(spans) {
                    // A heading is aligned as a paragraph is, but never justified.
                    Some((tag, spans)) => with_tag(ui, tag, tokens, |ui| {
                        let styled = apply_style_defaults(&spans, &def);
                        words = Some(draw_spans(ui, &styled, size, color, tokens, page, aligned_only(justified), selected, floor, word_hit));
                    }),
                    None => {
                        let styled = apply_style_defaults(spans, &def);
                        words = Some(draw_spans(ui, &styled, size, color, tokens, page, aligned_only(justified), selected, floor, word_hit))
                    }
                }
                ui.add_space(2.0 * zoom);
            }
            Block::Paragraph(spans, _) => {
                let (base_size, color, def) = block_style(notecraft_model::StyleKind::Normal, &styles, tokens, body);
                let size = base_size * zoom;
                // A line that starts with a tag marker shows the tag's mark, not the word.
                match tagged(spans) {
                    Some((tag, spans)) => {
                        with_tag(ui, tag, tokens, |ui| {
                            draw_inline_images(ui, &spans, page_dir, zoom, i, &mut rendered_object_rect);
                            let styled = apply_style_defaults(&spans, &def);
                            words = Some(draw_spans(ui, &styled, size, color, tokens, page, justified, selected, floor, word_hit));
                        });
                        ui.add_space(4.0 * zoom);
                    }
                    None => {
                        draw_inline_images(ui, spans, page_dir, zoom, i, &mut rendered_object_rect);
                        if !text_of(spans).is_empty() || spans.iter().any(|s| s.math) {
                            let styled = apply_style_defaults(spans, &def);
                            words = Some(draw_spans(ui, &styled, size, color, tokens, page, justified, selected, floor, word_hit));
                        }
                        ui.add_space(4.0 * zoom);
                    }
                }
            }
            Block::Item { ordered, number, task, depth, spans, style, .. } => {
                let (base_size, color, def) = block_style(notecraft_model::StyleKind::Normal, &styles, tokens, body);
                let size = base_size * zoom;
                // A right-to-left item starts at the right: its bullet or box goes there,
                // and the indent of a nested item comes off the right edge too.
                let row = if dir_of(spans, page).is_rtl() {
                    egui::Layout::right_to_left(egui::Align::Min)
                } else {
                    egui::Layout::left_to_right(egui::Align::Min)
                };
                ui.with_layout(row, |ui| {
                    ui.add_space((8.0 + *depth as f32 * 18.0) * zoom);
                    match task {
                        Some(done) => {
                            task_set = task_box(ui, block, *done, live, tokens);
                        }
                        None => {
                            let marker_size = item_marker_size(spans, zoom);
                            let mark = notecraft_formats::list_style::marker_at_depth(*ordered, *number, style.as_deref(), *depth);
                            ui.label(RichText::new(mark).size(marker_size).color(tokens.muted));
                        }
                    }
                    ui.vertical(|ui| match tagged(spans) {
                        Some((tag, spans)) => with_tag(ui, tag, tokens, |ui| {
                            let styled = apply_style_defaults(&spans, &def);
                            words = Some(draw_spans(ui, &styled, size, color, tokens, page, None, selected, floor, word_hit));
                            draw_inline_images(ui, &spans, page_dir, zoom, i, &mut rendered_object_rect);
                        }),
                        None => {
                            let styled = apply_style_defaults(spans, &def);
                            words = Some(draw_spans(ui, &styled, size, color, tokens, page, None, selected, floor, word_hit));
                            draw_inline_images(ui, spans, page_dir, zoom, i, &mut rendered_object_rect);
                        }
                    });
                });
            }
            Block::Quote(spans, _) => {
                let (base_size, color, def) = block_style(notecraft_model::StyleKind::Quote, &styles, tokens, body);
                let size = base_size * zoom;
                egui::Frame::new().inner_margin(egui::Margin { left: 12, right: 4, top: 2, bottom: 2 }).show(ui, |ui| {
                    let rect = ui.available_rect_before_wrap();
                    ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, egui::vec2(3.0, 18.0)), 1.0, tokens.quote_bar);
                    let styled = apply_style_defaults(spans, &def);
                    words = Some(draw_spans(ui, &styled, size, color, tokens, page, None, selected, floor, word_hit));
                });
                ui.add_space(4.0 * zoom);
            }
            // A Mermaid diagram is shown as the drawing, in the page, and a click puts the caret in
            // it, which shows its source to edit. One that cannot be drawn says why and shows its
            // source instead, so nothing the page holds is ever hidden.
            Block::Code { lang, text, .. } if is_diagram(lang) => {
                egui::Frame::new().fill(tokens.editor).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    // The code block's header row, above the diagram: Copy gives its source (#898).
                    let numbered = notecraft_formats::markdown::code_lang(lang).0;
                    (code_edit, header_hit) = code_header(ui, i, "mermaid", numbered, text, tokens, zoom, page.is_some_and(Dir::is_rtl), live);
                    if let crate::diagramview::Shown::Failed(_) = crate::diagramview::show_zoomed(ui, text, tokens, zoom) {
                        ui.label(RichText::new(text).monospace().size(14.5 * zoom));
                    }
                });
                ui.add_space(4.0 * zoom);
            }
            Block::Code { lang, text, .. } => {
                let (numbered, language) = notecraft_formats::markdown::code_lang(lang);
                // The same card, header and colours as the block being written in (pageedit.rs),
                // so the block does not change its look when the caret arrives in it (#846, #898).
                // Code reads left to right on any page, so the card is laid out from its left.
                crate::codeview::code_card(tokens).show(ui, |ui| {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.set_width(ui.available_width());
                        (code_edit, header_hit) = code_header(ui, i, language, numbered, text, tokens, zoom, page.is_some_and(Dir::is_rtl), live);
                        let size = styles.code.size * zoom;
                        let wrap = code_wrap(ui.ctx());
                        // All of it, a blank last line too: the block being written in lays out the
                        // same rows, so it keeps its height when the caret comes or goes (#926).
                        let shown = text.as_str();
                        let wrap_width = code_wrap_width(ui, shown, numbered, wrap, size, ui.available_width());
                        let style = CodeStyle::new(ui, tokens, size, &styles.code);
                        let job = code_job(ui, language, shown, tokens, &style, wrap_width);
                        let galley = ui.fonts_mut(|f| f.layout_job(job));
                        ui.horizontal_top(|ui| {
                            if numbered {
                                code_numbers(ui, &galley, tokens, &style);
                            }
                            code_body(ui, i, wrap, tokens, |ui| {
                                let shown = ui.label(galley.clone());
                                note_drawn_code(ui, id, shown.rect, galley.clone());
                            });
                        });
                    })
                });
                ui.add_space(4.0 * zoom);
            }
            Block::MathBlock(tex, _) => {
                egui::Frame::new().fill(tokens.code_bg).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    crate::mathview::display(ui, tex, 22.0 * zoom, tokens.strong);
                });
                ui.add_space(4.0 * zoom);
            }
            Block::Table { head, rows, .. } => {
                egui::Grid::new(("table", i)).striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                    for cell in head {
                        ui.label(job(ui, cell, 14.5 * zoom, tokens.strong, tokens, page));
                    }
                    ui.end_row();
                    for row in rows {
                        for cell in row {
                            ui.label(job(ui, cell, 14.5 * zoom, body, tokens, page));
                        }
                        ui.end_row();
                    }
                });
                ui.add_space(6.0 * zoom);
            }
            Block::Rule(_) => {
                ui.separator();
            }
            // The page names its own ink so that its words say what is on it, but the ink
            // is drawn as a layer over the whole page, not as a picture in the middle of
            // the words. Another program opening the page sees the handwriting; here the
            // line itself takes no room.
            Block::Image { src, .. } if crate::inkpad::is_page_ink(src) => {}
            // A drawing is drawn as its picture by the early return above.
            Block::Drawing { .. } => {}
            Block::Image { alt, src, width, height, .. } => {
                match picture(ui.ctx(), page_dir, src) {
                    Picture::Loading => {
                        let size = match (width, height) {
                            (Some(width), Some(height)) => vec2(*width * zoom, *height * zoom),
                            _ => vec2(ui.available_width(), picture_max_height(src, zoom)),
                        };
                        loading_picture(ui, size);
                    }
                    Picture::Ready(uri, bytes) => {
                        let image = egui::Image::from_bytes(uri, bytes).sense(egui::Sense::hover());
                        let response = match (width, height) {
                            (Some(width), Some(height)) => {
                                ui.add(image.fit_to_exact_size(vec2(*width * zoom, *height * zoom)).maintain_aspect_ratio(false))
                            }
                            // At most its own size times the zoom, so it grows and shrinks with
                            // the words, and never wider than its column.
                            _ => ui.add(image.max_width(ui.available_width()).max_height(picture_max_height(src, zoom)).fit_to_original_size(zoom)),
                        };
                        outline_highlight(ui, page_dir, src, response.rect);
                        rendered_object_rect = Some(response.rect);
                        // Named by its alt text, so tests and screen readers can find the picture.
                        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, alt.as_str()));
                        if object_link(
                            &Block::Image { alt: alt.clone(), src: src.clone(), width: *width, height: *height, emoji: Vec::new() },
                            page_dir,
                        )
                        .is_none()
                        {
                            record_rendered_image(ui.ctx(), i, response.rect, src);
                        }
                        if response.hovered() {
                            log::debug!(
                                "image render hover: block={i} src={src:?} rect={:?} pointer={:?}",
                                response.rect,
                                ui.ctx().pointer_latest_pos()
                            );
                        }
                    }
                    Picture::Missing => {
                        ui.weak(format!("[image: {alt} ({src})]"));
                    }
                }
                ui.add_space(4.0 * zoom);
            }
        }
    }
    // A block with no words in it is still a line the writer can click into. Drawn as nothing it
    // was a few points tall, so clicking the empty box that held it went nowhere and no caret
    // appeared: give it the height of one line, for the eye and for the pointer.
    if is_blank(block) {
        let used = ui.cursor().min.y - start.y;
        let line = match block {
            Block::Heading { level: 1, .. } => 34.0,
            Block::Heading { level: 2, .. } => 28.0,
            Block::Heading { .. } => 24.0,
            _ => 22.0,
        } * zoom;
        if used < line {
            ui.add_space(line - used);
        }
    }
    // Give rich objects their own real hit target after painting them. The
    // paragraph response remains the fallback for text beside the object, but
    // this response preserves double-clicks on the attachment itself.
    if interactive && let Some(object_rect) = rendered_object_rect {
        let object_response = ui.interact(object_rect, id.with("object-hit"), egui::Sense::click());
        if object_response.double_clicked() && !header_hit {
            ui.data_mut(|data| data.insert_temp(object_double_clicked_id(), (i, object_kind(block).unwrap_or("image").to_string())));
        }
    }
    let end = ui.cursor().min;
    let rect = egui::Rect::from_min_max(start, egui::pos2(start.x + ui.available_width().max(1.0), end.y.max(start.y + 1.0)));
    if is_blank(block) {
        log::debug!(
            "empty block rendered: block={} rect=({:.1},{:.1})-({:.1},{:.1}) size=({:.1}x{:.1})",
            i,
            rect.min.x,
            rect.min.y,
            rect.max.x,
            rect.max.y,
            rect.width(),
            rect.height()
        );
    }
    let response = ui.interact(rect, id, if interactive { egui::Sense::click() } else { egui::Sense::hover() });
    if interactive && let Some(kind) = object_kind(block) {
        // Read every response flag before `data_mut`: `clicked` and
        // `double_clicked` take the context lock that `data_mut` holds.
        let clicked = response.clicked();
        let double_clicked = response.double_clicked();
        let pointer = response.interact_pointer_pos();
        ui.data_mut(|data| {
            // Added where it is kept, not copied out and back for every picture (see
            // `record_rendered_image`).
            data.get_temp_mut_or_default::<Vec<(usize, egui::Rect, String)>>(object_hits_id()).push((
                i,
                rendered_object_rect.unwrap_or(response.rect),
                kind.to_string(),
            ));
            // A press on a code block's header row (a diagram's Copy, say) is the header's, not a
            // pick of the diagram (CodeRabbit on #926).
            if clicked && !header_hit {
                data.insert_temp(object_clicked_id(), (i, kind.to_string()));
            }
            if double_clicked && !header_hit {
                data.insert_temp(object_double_clicked_id(), (i, kind.to_string()));
            }
        });
        if clicked {
            log::debug!("embedded object click: block={i} kind={kind} rect={:?} pointer={pointer:?}", response.rect);
        }
    }
    BlockResponse { response, words, task_set, code_edit, header_hit }
}

pub(crate) fn object_kind(block: &Block) -> Option<&'static str> {
    match block {
        Block::Image { .. } => Some("image"),
        Block::Drawing { .. } => Some("drawing"),
        Block::Code { lang, .. } if is_diagram(lang) => Some("diagram"),
        // Code is page text like a paragraph: a click places the caret in it (owner, 2026-11-11).
        Block::Code { .. } => None,
        Block::MathBlock(_, _) => Some("math"),
        Block::Table { .. } => Some("table"),
        Block::Paragraph(spans, _) | Block::Item { spans, .. } | Block::Heading { spans, .. } | Block::Quote(spans, _)
            if spans.iter().any(|s| s.image.is_some()) =>
        {
            Some("image")
        }
        _ => None,
    }
}

pub(crate) fn object_link(block: &Block, page_dir: &std::path::Path) -> Option<String> {
    match block {
        Block::Paragraph(spans, _) | Block::Item { spans, .. } | Block::Heading { spans, .. } | Block::Quote(spans, _) => {
            spans.iter().find_map(|span| span.link.clone())
        }
        // Attachment cards in stored Markdown are represented by the generated
        // file icon as a standalone image in some older/imported pages. The
        // icon's stem is the original attachment name, but only treat it as a
        // file card when that original is actually present beside the icon.
        Block::Image { src, .. } => {
            let name = src.strip_prefix("assets/")?;
            let (source, extension) = name.rsplit_once('.')?;
            if !matches!(extension.to_ascii_lowercase().as_str(), "png" | "svg") {
                return None;
            }
            crate::fscache::is_file(&page_dir.join("assets").join(source)).then(|| format!("assets/{source}"))
        }
        _ => None,
    }
}

pub(crate) fn object_hits_id() -> egui::Id {
    egui::Id::new("embedded-object-hits")
}

pub(crate) fn object_clicked_id() -> egui::Id {
    egui::Id::new("embedded-object-clicked")
}

pub(crate) fn object_double_clicked_id() -> egui::Id {
    egui::Id::new("embedded-object-double-clicked")
}

pub(crate) fn object_click_state_id() -> egui::Id {
    egui::Id::new("embedded-object-click-state")
}

/// A picture rendered in the preview, with its block index, bounds on screen, and source path.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderedImage {
    pub block: usize,
    pub rect: egui::Rect,
    pub src: String,
}

pub fn rendered_images_id() -> egui::Id {
    egui::Id::new("rendered-image-hits")
}

/// The boxes of a search hit on a picture, to outline when that picture is drawn. `src` is the
/// picture's name as the page writes it (`assets/x.png`); `pixels` is its size in pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct PictureHighlight {
    pub page_dir: std::path::PathBuf,
    pub src: String,
    pub pixels: (u32, u32),
    pub boxes: Vec<[[f32; 2]; 4]>,
}

fn highlight_id() -> egui::Id {
    egui::Id::new("notecraft-picture-highlight")
}

/// Sets, or with `None` clears, the picture whose matching lines are outlined.
pub fn set_picture_highlight(ctx: &egui::Context, highlight: Option<PictureHighlight>) {
    ctx.data_mut(|data| data.insert_temp(highlight_id(), highlight));
}

fn picture_highlight(ctx: &egui::Context) -> Option<PictureHighlight> {
    ctx.data_mut(|data| data.get_temp::<Option<PictureHighlight>>(highlight_id())).flatten()
}

/// Maps a box, in the picture's pixels, into the rectangle the picture is drawn in. The four
/// corners keep their order.
pub fn box_on_screen(quad: [[f32; 2]; 4], drawn: egui::Rect, pixels: (u32, u32)) -> [egui::Pos2; 4] {
    let (w, h) = (pixels.0.max(1) as f32, pixels.1.max(1) as f32);
    let at = |p: [f32; 2]| egui::pos2(drawn.left() + p[0] / w * drawn.width(), drawn.top() + p[1] / h * drawn.height());
    [at(quad[0]), at(quad[1]), at(quad[2]), at(quad[3])]
}

/// Outlines the boxes of the highlight when this is the picture it is for.
fn outline_highlight(ui: &Ui, page_dir: &Path, src: &str, drawn: egui::Rect) {
    let Some(h) = picture_highlight(ui.ctx()) else { return };
    if h.page_dir != page_dir || h.src != src {
        return;
    }
    let stroke = egui::Stroke::new(2.0, ui.visuals().selection.stroke.color);
    for quad in &h.boxes {
        let corners = box_on_screen(*quad, drawn, h.pixels).to_vec();
        ui.painter().add(egui::Shape::closed_line(corners, stroke));
    }
}

pub fn record_rendered_image(ctx: &egui::Context, block: usize, rect: egui::Rect, src: &str) {
    // Added where it is kept: taken out, added to and put back, the whole list was copied for
    // every picture drawn, which on a page of printouts was the most of a frame.
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<Vec<RenderedImage>>(rendered_images_id()).push(RenderedImage { block, rect, src: src.to_string() });
    });
}

/// A text block with no words, no maths and no picture in it: a blank line.
pub fn is_blank(block: &Block) -> bool {
    match block {
        Block::Paragraph(spans, _) | Block::Quote(spans, _) | Block::Heading { spans, .. } | Block::Item { spans, .. } => {
            text_of(spans).is_empty() && !spans.iter().any(|s| s.math || s.image.is_some())
        }
        _ => false,
    }
}

/// Whether a block is something its box is kept for, even with no words in it: words, maths or a
/// picture (not blank), emoji in its header, a to-do box, or a library style. This is the one
/// rule for dropping a box the caret left and for leaving a trailing box out of the saved page,
/// so a box somebody marked on purpose is never deleted for having no words yet. `is_blank`
/// stays the layout question (does this line need the height of a line), which is not the same.
pub fn keeps_its_box(block: &Block) -> bool {
    !is_blank(block) || !block.emoji().is_empty() || matches!(block, Block::Item { task: Some(_), .. } | Block::Item { style: Some(_), .. })
}

/// The tag at the start of a line, and the words without its marker.
pub fn tagged(spans: &[Span]) -> Option<(notecraft_model::Tag, Vec<Span>)> {
    let (tag, _) = notecraft_model::Tag::split(&text_of(spans));
    let tag = tag?;
    let marker = tag.marker();
    let mut out = spans.to_vec();
    if let Some(first) = out.first_mut() {
        if let Some(rest) = first.text.strip_prefix(&marker) {
            first.text = rest.to_string();
        } else if let Some(rest) = first.text.strip_prefix(marker.trim_end()) {
            first.text = rest.to_string();
        }
    }
    Some((tag, out))
}

/// Draws a line behind its tag mark.
fn with_tag(ui: &mut Ui, tag: notecraft_model::Tag, tokens: &Tokens, body: impl FnOnce(&mut Ui)) {
    ui.horizontal_top(|ui| {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(21.0, 20.0), egui::Sense::hover());
        crate::ribbon::paint_tag(
            &ui.painter_at(rect),
            egui::Rect::from_center_size(rect.center(), egui::vec2(17.0, 17.0)),
            tag,
            tokens.text,
            tokens.accent,
        );
        resp.on_hover_text(crate::tl!(tag.label()));
        ui.vertical(body);
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn inline_maths_takes_the_font_size_its_span_asks_for() {
        let plain = super::Span { text: "x^2".into(), math: true, ..Default::default() };
        let big = super::Span { font_size: Some(22), ..plain.clone() };
        assert!((super::math_size(&plain, 14.5) - 14.5 * 1.05).abs() < f32::EPSILON);
        assert!((super::math_size(&big, 14.5) - 14.5 * 2.0 * 1.05).abs() < f32::EPSILON);
    }

    /// Issue #1268: each letter of a laid-out run answers with its own span's link, past a
    /// maths span's dollars and a picture the run leaves out, and the room after the words
    /// answers with none.
    #[test]
    fn each_letter_answers_with_the_link_of_its_own_span() {
        let span = |text: &str, link: Option<&str>| super::Span { text: text.into(), link: link.map(Into::into), ..Default::default() };
        let spans = vec![
            span("Kyrie ", None),
            super::Span { text: "x".into(), math: true, ..Default::default() },
            super::Span { image: Some("assets/a.png".into()), link: Some("assets/a.png".into()), ..Default::default() },
            span(" here", Some("../format-ideas/")),
            span(" end", None),
        ];
        // What each written character belongs to: "Kyrie ", "$x$", " here", " end".
        let expected: Vec<Option<&str>> =
            std::iter::repeat_n(None, 6 + 3).chain(std::iter::repeat_n(Some("../format-ideas/"), 5)).chain(std::iter::repeat_n(None, 4)).collect();
        let ctx = egui::Context::default();
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            let tokens = crate::theme::Theme::all()[0].tokens();
            let job = super::job(ui, &spans, 14.5, egui::Color32::BLACK, &tokens, None);
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            let row = &galley.rows[0];
            assert_eq!(row.row.glyphs.len(), expected.len(), "one letter for each written character");
            for (glyph, want) in row.row.glyphs.iter().zip(&expected) {
                let at = egui::vec2(row.pos.x + glyph.pos.x + glyph.advance_width / 2.0, row.pos.y + row.row.size.y / 2.0);
                assert_eq!(super::link_at_letter(&galley, &spans, at).as_deref(), *want, "{:?}", glyph.chr);
            }
            // Letters sit on whole pixels, so one's width can stop short of the next: the gap
            // between them still belongs to the letter before it.
            for (pair, want) in row.row.glyphs.windows(2).zip(&expected) {
                let at = egui::vec2(row.pos.x + pair[1].pos.x - 0.1, row.pos.y + row.row.size.y / 2.0);
                assert_eq!(super::link_at_letter(&galley, &spans, at).as_deref(), *want, "just before {:?}", pair[1].chr);
            }
            let past = egui::vec2(row.pos.x + row.row.size.x + 20.0, row.pos.y + row.row.size.y / 2.0);
            assert_eq!(super::link_at_letter(&galley, &spans, past), None, "the room after the words is no link");
        });
        frame.textures_delta.clear();
    }

    /// Issue #1268: a run wrapped over several rows. A letter on a later row is counted past the
    /// rows above it, so it still answers with its own span's link; above the first row and
    /// below the last there is no letter and no link.
    #[test]
    fn a_letter_on_a_wrapped_row_answers_with_the_link_of_its_own_span() {
        let span = |text: &str, link: Option<&str>| super::Span { text: text.into(), link: link.map(Into::into), ..Default::default() };
        let spans = vec![span("one two three ", None), span("four five six", Some("../six/")), span(" seven eight", None)];
        let ctx = egui::Context::default();
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            let tokens = crate::theme::Theme::all()[0].tokens();
            let mut job = super::job(ui, &spans, 14.5, egui::Color32::BLACK, &tokens, None);
            job.wrap.max_width = 60.0;
            let text: Vec<char> = job.text.chars().collect();
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            assert!(galley.rows.len() >= 3, "the run wraps: {} rows", galley.rows.len());
            // Which span each written character is in: the link covers "four five six".
            let link_of = |at: usize| (14..27).contains(&at).then_some("../six/");
            let mut before = 0;
            for row in &galley.rows {
                for (n, glyph) in row.row.glyphs.iter().enumerate() {
                    assert_eq!(text.get(before + n), Some(&glyph.chr), "rows count the characters in order");
                    let at = egui::vec2(row.pos.x + glyph.pos.x + glyph.advance_width / 2.0, row.pos.y + row.row.size.y / 2.0);
                    assert_eq!(super::link_at_letter(&galley, &spans, at).as_deref(), link_of(before + n), "{:?} at {}", glyph.chr, before + n);
                }
                before += row.char_count_including_newline().0;
            }
            let x = galley.rows[0].pos.x + 2.0;
            assert_eq!(super::link_at_letter(&galley, &spans, egui::vec2(x, -1.0)), None, "above the first row");
            assert_eq!(super::link_at_letter(&galley, &spans, egui::vec2(x, galley.rect.max.y + 1.0)), None, "below the last row");
        });
        frame.textures_delta.clear();
    }

    /// The NoteCraft fonts, as the window has them, in a fresh context.
    fn context_with_our_fonts() -> egui::Context {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::fonts::definitions());
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        ctx
    }

    /// Issue #1268 (CodeRabbit on #1298): a row that reads right to left has its words moved
    /// along it without its letters being put in order, so the letter drawn next to one is not
    /// always the next one in the row. Each letter, and the room up to the letter drawn to its
    /// right, still answers with its own span's link. Hebrew alef and bet, each a word and a
    /// link of its own, then " X".
    #[test]
    fn a_letter_in_a_right_to_left_row_answers_with_the_link_of_its_own_span() {
        let span = |text: &str, link: Option<&str>| super::Span { text: text.into(), link: link.map(Into::into), ..Default::default() };
        let spans = vec![span("\u{5d0}", Some("../a/")), span(" ", None), span("\u{5d1}", Some("../b/")), span(" X", None)];
        let link_of = |at: usize| match at {
            0 => Some("../a/"),
            2 => Some("../b/"),
            _ => None,
        };
        let ctx = context_with_our_fonts();
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            let tokens = crate::theme::Theme::all()[0].tokens();
            let job = super::job(ui, &spans, 14.5, egui::Color32::BLACK, &tokens, None);
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            let row = &galley.rows[0];
            let glyphs = &row.row.glyphs;
            assert_eq!(glyphs.len(), 5, "one letter for each written character");
            let mut drawn: Vec<usize> = (0..glyphs.len()).collect();
            drawn.sort_by(|a, b| glyphs[*a].pos.x.total_cmp(&glyphs[*b].pos.x));
            assert_ne!(drawn, (0..glyphs.len()).collect::<Vec<_>>(), "the row is drawn out of its order");
            let y = row.pos.y + row.row.size.y / 2.0;
            for (n, glyph) in glyphs.iter().enumerate() {
                let at = egui::vec2(row.pos.x + glyph.pos.x + glyph.advance_width / 2.0, y);
                assert_eq!(super::link_at_letter(&galley, &spans, at).as_deref(), link_of(n), "{:?}", glyph.chr);
            }
            for pair in drawn.windows(2) {
                let at = egui::vec2(row.pos.x + glyphs[pair[1]].pos.x - 0.1, y);
                assert_eq!(super::link_at_letter(&galley, &spans, at).as_deref(), link_of(pair[0]), "just left of {:?}", glyphs[pair[1]].chr);
            }
        });
        frame.textures_delta.clear();
    }

    /// A galley whose letters do not match its characters one for one (the text layout gives a
    /// right-to-left word of several letters more letters than characters) cannot say which
    /// character is under the pointer, so it answers with no link rather than a wrong one. The
    /// click then puts the caret in the cell, as before.
    #[test]
    fn a_row_whose_letters_do_not_match_its_characters_answers_with_no_link() {
        let span = |text: &str, link: Option<&str>| super::Span { text: text.into(), link: link.map(Into::into), ..Default::default() };
        // "shalom" as a link, then " X".
        let spans = vec![span("\u{5e9}\u{5dc}\u{5d5}\u{5dd}", Some("../a/")), span(" X", Some("../x/"))];
        let ctx = context_with_our_fonts();
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            let tokens = crate::theme::Theme::all()[0].tokens();
            let job = super::job(ui, &spans, 14.5, egui::Color32::BLACK, &tokens, None);
            let chars = job.text.chars().count();
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            let row = &galley.rows[0];
            if row.row.glyphs.len() == chars {
                // The layout has been fixed: nothing left to guard here.
                return;
            }
            let y = row.pos.y + row.row.size.y / 2.0;
            let mut x = row.pos.x - 2.0;
            while x < row.pos.x + row.row.size.x + 2.0 {
                assert_eq!(super::link_at_letter(&galley, &spans, egui::vec2(x, y)), None, "at {x}");
                x += 0.5;
            }
        });
        frame.textures_delta.clear();
    }

    #[test]
    fn code_style_sets_plain_text_and_typography_without_erasing_syntax_colours() {
        let ctx = egui::Context::default();
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            let tokens = crate::theme::Theme::all()[0].tokens();
            let def = notecraft_model::StyleDef::new(19.0).with_color("#ffaaff").with_italic(true);
            let style = super::CodeStyle::new(ui, &tokens, def.size, &def);
            let plain = super::code_job(ui, "", "fn main() {}", &tokens, &style, 120.0);
            let rust = super::code_job(ui, "rust", "fn main() {}", &tokens, &style, 120.0);
            assert!(plain.sections.iter().all(|s| s.format.color == style.base_colour));
            assert!(rust.sections.iter().any(|s| s.format.color != style.base_colour));
            assert!(rust.sections.iter().all(|s| s.format.italics && s.format.font_id == style.font));
            assert!(crate::theme::contrast(style.base_colour, tokens.code_bg) >= 4.5);
        });
        frame.textures_delta.clear();
    }

    #[test]
    fn taps_use_the_wrapped_labels_rendered_character_positions() {
        use egui::{Align, Label, Layout, RawInput, Rect, pos2, text::CCursor, vec2};
        let text = "one two three four five six seven eight nine ten eleven twelve";
        let width = 135.0;
        for align in [Align::Min, Align::Center, Align::Max] {
            let ctx = egui::Context::default();
            let input = || RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(width, 260.0))), ..RawInput::default() };
            let label = || Label::new(egui::RichText::new(text).size(28.0).italics()).halign(align).wrap();
            let mut points = [None, None];
            let mut expected = [0, 0];
            let mut first = ctx.run_ui(input(), |ui| {
                ui.with_layout(Layout::top_down(align).with_cross_justify(align == Align::Min), |ui| {
                    let (origin, galley, _) = label().layout_in_ui(ui);
                    assert!(galley.rows.len() > 1, "the label spans multiple rows");
                    let cursor = CCursor::new(34_usize);
                    let tap = galley.pos_from_cursor(cursor).center();
                    assert!(tap.y > galley.rows[0].rect().bottom());
                    let start = galley.pos_from_cursor(CCursor::new(2)).center();
                    expected = [tap, start].map(|p| galley.cursor_from_pos(p.to_vec2()).index.0);
                    points = [tap, start].map(|p| Some(origin + p.to_vec2()));
                });
            });
            first.textures_delta.clear();
            let mut second = ctx.run_ui(input(), |ui| {
                ui.with_layout(Layout::top_down(align).with_cross_justify(align == Align::Min), |ui| {
                    let hit = super::draw_words_label(ui, label(), points);
                    assert_eq!([hit.character, hit.anchor], expected.map(Some), "{align:?}");
                });
            });
            second.textures_delta.clear();
        }
    }

    /// A printout's page is drawn as wide as its box, the way a sheet of paper fills the page
    /// it is put on; other pictures stay no taller than 480 points.
    #[test]
    fn a_printout_page_is_not_held_to_a_picture_height() {
        assert_eq!(super::picture_max_height("assets/Notes_13_Bloch-3l.pdf.printout-001.png", 1.0), f32::INFINITY);
        assert_eq!(super::picture_max_height("assets/a.pdf.printout-012.png", 0.5), f32::INFINITY);
        assert_eq!(super::picture_max_height("assets/photo.png", 1.0), 480.0);
        assert_eq!(super::picture_max_height("assets/photo.png", 0.5), 240.0);
        assert_eq!(super::picture_max_height("assets/printout.png", 1.0), 480.0);
    }

    /// Issue #526: the places found get a background behind just their words, the current one
    /// its own, across the marks of a span; a job whose words are not the spans' is left alone.
    #[test]
    fn the_places_found_are_lit_behind_their_words() {
        use egui::text::{ByteIndex, LayoutJob, TextFormat};
        let span = |text: &str, bold: bool| notecraft_formats::markdown::Span { text: text.into(), bold, ..Default::default() };
        let spans = vec![span("a parity ", false), span("marker", true), span(" and parity marker", false)];
        let mut job = LayoutJob::default();
        for s in &spans {
            job.append(&s.text, 0.0, TextFormat { italics: s.bold, ..Default::default() });
        }
        let _lit = super::light_found(vec![(2, 15, true), (20, 33, false)]);
        super::light_job(&mut job, &spans);
        let lit: Vec<(String, egui::Color32)> = job
            .sections
            .iter()
            .filter(|s| s.format.background != egui::Color32::TRANSPARENT)
            .map(|s| (job.text[s.byte_range.start.0..s.byte_range.end.0].to_string(), s.format.background))
            .collect();
        assert_eq!(
            lit,
            [
                ("parity ".to_string(), super::FOUND_CURRENT),
                ("marker".to_string(), super::FOUND_CURRENT),
                ("parity marker".to_string(), super::FOUND_OTHER)
            ]
        );
        let _ = ByteIndex(0);
        let mut other = LayoutJob::default();
        other.append("something else", 0.0, TextFormat::default());
        super::light_job(&mut other, &spans);
        assert_eq!(other.sections.len(), 1, "words that are not the spans' are not lit");
    }

    #[test]
    fn numbered_lines_have_a_bar_after_each_number() {
        let column: Vec<String> = (1..=3).map(super::line_number).collect();
        assert_eq!(column.join("\n"), "1 |\n2 |\n3 |");
    }

    #[test]
    fn the_bar_follows_every_number_including_two_digit_ones() {
        let column = (1..=12).map(super::line_number).collect::<Vec<_>>().join("\n");
        let lines: Vec<&str> = column.split('\n').collect();
        assert_eq!(lines.len(), 12);
        assert!(lines.iter().all(|l| l.ends_with(" |")), "{column}");
        assert_eq!(lines[9], "10 |");
        assert_eq!(lines[11], "12 |");
    }

    /// The picture once it has been read, asking as each frame does; it is read on a thread of
    /// its own, so the first asks find it still on its way.
    fn ready(ctx: &egui::Context, page: &Path, src: &str) -> (String, egui::load::Bytes) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            match picture(ctx, page, src) {
                Picture::Ready(uri, bytes) => return (uri, bytes),
                Picture::Loading if std::time::Instant::now() < until => std::thread::sleep(std::time::Duration::from_millis(5)),
                other => panic!("{src} was not read: {other:?}"),
            }
        }
    }

    /// Issue: the page read every picture from disk on every frame (a page of printouts on a
    /// network or cloud folder made the window crawl). A picture is read once, and again only
    /// when the file changes.
    #[test]
    fn an_unchanged_picture_is_read_from_disk_once() {
        let t = notecraft_store::testing::TempDir::new("page-image-once");
        std::fs::create_dir_all(t.path().join("assets")).expect("assets");
        std::fs::write(t.path().join("assets").join("a.png"), b"first picture bytes").expect("picture");
        let ctx = egui::Context::default();
        let first = ready(&ctx, t.path(), "assets/a.png");
        for _ in 0..4 {
            let again = ready(&ctx, t.path(), "assets/a.png");
            assert_eq!(again.0, first.0, "the same name while the file is unchanged");
        }
        assert_eq!(picture_reads(&ctx), 1, "five frames, one read");
        assert_eq!(&*first.1, b"first picture bytes");
    }

    #[test]
    fn a_changed_picture_is_read_again_under_a_new_name() {
        let t = notecraft_store::testing::TempDir::new("page-image-changed");
        std::fs::create_dir_all(t.path().join("assets")).expect("assets");
        let file = t.path().join("assets").join("a.png");
        std::fs::write(&file, b"first").expect("picture");
        let ctx = egui::Context::default();
        let first = ready(&ctx, t.path(), "assets/a.png");
        std::fs::write(&file, b"a different, longer picture").expect("replaced");
        // What the window knew about the file is kept a moment (see `fscache`); a change made
        // by a command lets it go at once, as here, and one made elsewhere shows within the moment.
        crate::fscache::forget_all();
        let second = ready(&ctx, t.path(), "assets/a.png");
        assert_eq!(picture_reads(&ctx), 2, "read again once it changed");
        assert_ne!(first.0, second.0, "a new name, so egui does not keep showing the old picture");
        assert_eq!(&*second.1, b"a different, longer picture");
    }

    #[test]
    fn pictures_with_the_same_name_on_two_pages_are_kept_apart() {
        let t = notecraft_store::testing::TempDir::new("page-image-two-pages");
        for (page, bytes) in [("one", b"page one's picture".as_slice()), ("two", b"page two's picture".as_slice())] {
            std::fs::create_dir_all(t.path().join(page).join("assets")).expect("assets");
            std::fs::write(t.path().join(page).join("assets").join("a.png"), bytes).expect("picture");
        }
        let ctx = egui::Context::default();
        let one = ready(&ctx, &t.path().join("one"), "assets/a.png");
        let two = ready(&ctx, &t.path().join("two"), "assets/a.png");
        assert_ne!(one.0, two.0, "each page's picture has a name of its own");
        assert_eq!(&*two.1, b"page two's picture");
    }

    #[test]
    fn a_picture_that_is_not_there_is_missing_not_loading() {
        let t = notecraft_store::testing::TempDir::new("page-image-missing");
        let ctx = egui::Context::default();
        assert!(matches!(picture(&ctx, t.path(), "assets/none.png"), Picture::Missing));
        assert!(matches!(picture(&ctx, t.path(), "../outside.png"), Picture::Missing));
    }

    /// Reads stuck for good, on a hung mount, say, take a reader each and never give it back.
    /// Readers are started as pictures wait for one, with no cap, so however many of a page's
    /// pictures are stuck, the next page's pictures still come.
    #[cfg(unix)]
    #[test]
    fn pictures_stuck_on_one_page_do_not_keep_another_pages_from_loading() {
        let t = notecraft_store::testing::TempDir::new("page-image-stuck");
        let (stuck, other) = (t.path().join("stuck"), t.path().join("other"));
        for page in [&stuck, &other] {
            std::fs::create_dir_all(page.join("assets")).expect("assets");
        }
        const STUCK: usize = 16;
        let pipes: Vec<std::path::PathBuf> = (0..STUCK).map(|n| stuck.join("assets").join(format!("p{n}.png"))).collect();
        for pipe in &pipes {
            assert!(std::process::Command::new("mkfifo").arg(pipe).status().expect("mkfifo").success());
        }
        std::fs::write(other.join("assets").join("a.png"), b"the other page's picture").expect("picture");
        let ctx = egui::Context::default();
        let (answers, answered) = std::sync::mpsc::channel();
        let asker = ctx.clone();
        std::thread::spawn(move || {
            for n in 0..STUCK {
                let _ = picture(&asker, &stuck, &format!("assets/p{n}.png"));
            }
            let (_, bytes) = ready(&asker, &other, "assets/a.png");
            let _ = answers.send(bytes.to_vec());
        });
        let got = answered.recv_timeout(std::time::Duration::from_secs(20));
        // Let the stuck reads go, so their readers are free again for the other tests. Opened
        // without waiting: a pipe no reader has opened yet is skipped instead of hanging here.
        for pipe in &pipes {
            let _ = nonblocking_write(pipe, b"x");
        }
        assert_eq!(got.ok().as_deref(), Some(b"the other page's picture".as_slice()), "the other page's picture came");
    }

    /// Writes into a named pipe if a reader has it open, without waiting for one.
    #[cfg(unix)]
    fn nonblocking_write(pipe: &Path, bytes: &[u8]) -> std::io::Result<()> {
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt as _;
        // Linux and Android share the generic value; macOS and the BSDs another.
        #[cfg(any(target_os = "linux", target_os = "android"))]
        const O_NONBLOCK: i32 = 0o4000;
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        const O_NONBLOCK: i32 = 0x0004;
        std::fs::OpenOptions::new().write(true).custom_flags(O_NONBLOCK).open(pipe)?.write_all(bytes)
    }

    /// A picture in a synced folder that is not on this computer yet is downloaded when it is
    /// first read, and the read waits for it: read while the page was drawn, it froze the whole
    /// window. A named pipe stands in for it here, since reading one waits until something is
    /// written into it. The window gets its answer at once, and the picture when it comes.
    #[cfg(unix)]
    #[test]
    fn a_picture_slow_to_read_does_not_hold_up_the_window() {
        let t = notecraft_store::testing::TempDir::new("page-image-slow");
        std::fs::create_dir_all(t.path().join("assets")).expect("assets");
        let pipe = t.path().join("assets").join("slow.png");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status().expect("mkfifo");
        assert!(made.success(), "a named pipe for the slow picture");
        let ctx = egui::Context::default();

        // Asked as the window asks, from one thread throughout (what is known about a file is
        // kept per thread), but not this one, so a read that waits fails the test instead of
        // hanging it.
        let (answers, answered) = std::sync::mpsc::channel();
        let (go_on, written) = std::sync::mpsc::channel::<()>();
        let (asker, page) = (ctx.clone(), t.path().to_path_buf());
        std::thread::spawn(move || {
            let _ = answers.send(format!("{:?}", picture(&asker, &page, "assets/slow.png")));
            if written.recv().is_ok() {
                let (_, bytes) = ready(&asker, &page, "assets/slow.png");
                let _ = answers.send(String::from_utf8_lossy(&bytes).into_owned());
            }
        });
        let first = answered.recv_timeout(std::time::Duration::from_secs(3));
        assert_eq!(first.as_deref(), Ok("Loading"), "the window is told it is on its way, without waiting for it");

        // Then the "download" finishes, and the picture is there for the next frame.
        // Written once a reader has the pipe open, and not waited for past a deadline: a reader
        // that never came would otherwise hang the test here rather than fail it.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while nonblocking_write(&pipe, b"the picture, downloaded").is_err() {
            assert!(std::time::Instant::now() < until, "no reader took the slow picture");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        go_on.send(()).expect("the asker is waiting");
        let then = answered.recv_timeout(std::time::Duration::from_secs(10));
        assert_eq!(then.as_deref(), Ok("the picture, downloaded"));
    }

    use super::*;

    #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
    #[test]
    fn preview_uses_an_installed_named_family_for_ltr_and_bidi() {
        let mut database = fontdb::Database::new();
        database.load_font_data(crate::fonts::BUNDLED[0].1.to_vec());
        let catalog = crate::fonts::system::Catalog::from_database(database);
        let family = catalog.families().first().expect("fixture family");
        let mut definitions = crate::fonts::definitions();
        let key = catalog.install(family, &mut definitions).expect("install the fixture family");
        let ctx = egui::Context::default();
        ctx.set_fonts(definitions);
        let tokens = crate::theme::Theme::DEFAULT.tokens();
        let span = Span { text: "Hello مرحبا".into(), font_family: Some(family.clone()), ..Span::default() };
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let job = job(ui, std::slice::from_ref(&span), 14.0, tokens.text, &tokens, None);
            assert_eq!(job.sections[0].format.font_id.family, key);
            let bidi = pieces(ui.ctx(), std::slice::from_ref(&span), 14.0, tokens.text, &tokens);
            assert_eq!(bidi[0].1.font_id.family, key);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn inline_font_size_scales_the_span_without_changing_the_base_size() {
        let tokens = crate::theme::Theme::DEFAULT.tokens();
        let span = Span { text: "larger".into(), font_size: Some(18), ..Span::default() };
        let format = format_of(&span, 11.0, tokens.text, &tokens);
        assert_eq!(format.font_id.size, 18.0);
    }

    #[test]
    fn underline_and_scripts_change_preview_text_format() {
        let tokens = crate::theme::Theme::DEFAULT.tokens();
        let underline = Span { underline: true, ..Span::default() };
        assert_ne!(format_of(&underline, 20.0, tokens.text, &tokens).underline, Stroke::NONE);
        for (script, alignment) in [
            (notecraft_formats::markdown::Script::Subscript, egui::Align::BOTTOM),
            (notecraft_formats::markdown::Script::Superscript, egui::Align::TOP),
        ] {
            let span = Span { script: Some(script), ..Span::default() };
            let format = format_of(&span, 20.0, tokens.text, &tokens);
            assert_eq!(format.font_id.size, 14.0);
            assert_eq!(format.valign, alignment);
        }
    }

    #[test]
    fn a_blank_line_is_a_line_tall_so_it_can_be_clicked() {
        use notecraft_formats::markdown::Block;
        let t = crate::theme::Theme::DEFAULT.tokens();
        let ctx = egui::Context::default();
        let mut heights = Vec::new();
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            crate::fonts::install_once(ui.ctx());
            for block in [
                Block::Paragraph(Vec::new(), Vec::new()),
                Block::Heading { level: 1, spans: Vec::new(), emoji: Vec::new() },
                Block::Quote(Vec::new(), Vec::new()),
            ] {
                let out = show_block(
                    ui,
                    &block,
                    0,
                    std::path::Path::new("."),
                    &t,
                    true,
                    Some(notecraft_model::Dir::Ltr),
                    None,
                    None,
                    ui.id().with("block"),
                );
                heights.push(out.response.rect.height());
            }
        });
        frame.textures_delta.clear();
        assert!(heights.iter().all(|h| *h >= 20.0), "an empty line has the height of a line, not a sliver: {heights:?}");
        assert!(is_blank(&Block::Paragraph(Vec::new(), Vec::new())) && !is_blank(&Block::Rule(Vec::new())));
    }

    #[test]
    fn both_formats_give_the_same_blocks_for_the_same_content() {
        let md = blocks_for(PageFormat::Cmgfm, "# Title\n\n- a\n- b\n");
        let html = blocks_for(PageFormat::Html, "<h1>Title</h1><ul><li>a</li><li>b</li></ul>");
        assert_eq!(md.len(), html.len());
        assert!(matches!(&html[0], Block::Heading { level: 1, .. }));
    }

    #[test]
    fn ordinary_percent_encoded_and_consecutive_dot_image_names_load() {
        let t = notecraft_store::testing::TempDir::new("preview-owned-image-names");
        let assets = t.path().join("assets");
        std::fs::create_dir(&assets).expect("assets directory");
        let png = include_bytes!("../../import/tests/fixtures/synthetic-pixel.png");
        for (file, reference) in [("Sketch-café.png", "Sketch-caf%C3%A9.png"), ("Daily-plan..png", "Daily-plan..png")] {
            std::fs::write(assets.join(file), png).expect("picture");
            let ctx = egui::Context::default();
            let src = format!("assets/{reference}");
            let (_, bytes) = ready(&ctx, t.path(), &src);
            assert_eq!(bytes.as_ref(), png);
            assert_eq!(crate::imagemenu::validate_and_read_image(t.path(), &src).expect("image action reads same asset").1, file);
        }
    }

    #[test]
    fn image_uris_only_for_attachments() {
        let dir = Path::new("/notes/nb/page");
        assert_eq!(image_uri(dir, "assets/a.png").as_deref(), Some("file:///notes/nb/page/assets/a.png"));
        assert_eq!(image_uri(Path::new("C:\\n\\p"), "assets/a b.png").as_deref(), Some("file:///C:/n/p/assets/a%20b.png"));
        assert_eq!(image_uri(Path::new(r"\\?\C:\n\p"), "assets/a.png").as_deref(), Some("file:///C:/n/p/assets/a.png"), "no verbatim prefix");
        assert_eq!(
            image_uri(Path::new(r"\\?\UNC\VBoxSvr\C_DRIVE\p"), "assets/a.png").as_deref(),
            Some("file:////VBoxSvr/C_DRIVE/p/assets/a.png"),
            "a network share keeps its two leading slashes, not a UNC folder"
        );
        assert_eq!(image_uri(dir, "https://x.test/a.png"), None);
        assert_eq!(image_uri(dir, "assets/../../secret.png"), None);
        assert_eq!(image_uri(dir, "assets/"), None);
        assert_eq!(image_uri(dir, "assets/a\\b.png"), None);
        assert_eq!(image_uri(dir, "../assets/a.png"), None);
    }

    #[test]
    fn html_attachment_cards_reach_the_preview_as_linked_images() {
        let blocks = blocks_for(
            PageFormat::Html,
            r#"<p><a href="assets/brief.docx"><img src="assets/brief.docx.png" alt="" width="48"><br>brief.docx</a></p>"#,
        );
        let Block::Paragraph(spans, _) = &blocks[0] else { panic!("attachment card was not a paragraph") };
        let image = spans.iter().find(|span| span.image.as_deref() == Some("assets/brief.docx.png")).expect("attachment icon");
        assert_eq!(image.link.as_deref(), Some("assets/brief.docx"));
    }

    #[test]
    fn an_attachment_card_hit_follows_its_file_link() {
        let blocks = blocks_for(
            PageFormat::Html,
            r#"<p><a href="assets/brief.docx"><img src="assets/brief.docx.png" alt="" width="48"><br>brief.docx</a></p>"#,
        );
        assert_eq!(link_at_point(&blocks[0], egui::vec2(24.0, 28.0), 400.0, Some(Dir::Ltr)).as_deref(), Some("assets/brief.docx"));
    }

    #[test]
    fn rich_blocks_share_object_selection_kinds() {
        assert_eq!(
            object_kind(&Block::Image { alt: "a".into(), src: "assets/a.png".into(), width: None, height: None, emoji: Vec::new() }),
            Some("image")
        );
        assert_eq!(object_kind(&Block::Code { lang: "mermaid".into(), text: "graph TD;".into(), emoji: Vec::new() }), Some("diagram"));
        assert_eq!(
            object_kind(&Block::Code { lang: "rust".into(), text: "fn main() {}".into(), emoji: Vec::new() }),
            None,
            "a code block is page text, not an object"
        );
        assert_eq!(object_kind(&Block::MathBlock("x^2".into(), Vec::new())), Some("math"));
        assert_eq!(object_kind(&Block::Table { head: vec![], rows: vec![], emoji: Vec::new() }), Some("table"));
        assert_eq!(object_kind(&Block::Paragraph(vec![Span { image: Some("assets/a.png".into()), ..Span::default() }], Vec::new())), Some("image"));
        assert_eq!(object_kind(&Block::Paragraph(vec![Span { text: "plain".into(), ..Span::default() }], Vec::new())), None);
    }

    /// An attachment link must resolve to something egui can actually load.
    #[test]
    fn attachment_images_load_through_the_file_loader() {
        use notecraft_store::testing::TempDir;
        let t = TempDir::new("preview-img");
        let page = t.path().join("page");
        std::fs::create_dir_all(page.join("assets")).expect("assets");
        std::fs::write(page.join("assets").join("logo.png"), crate::LOGO_PNG).expect("png");
        let uri = image_uri(&page, "assets/logo.png").expect("uri");
        let ctx = egui::Context::default();
        crate::pictures::install(&ctx);
        let mut last = String::new();
        for _ in 0..100 {
            match ctx.try_load_image(&uri, egui::SizeHint::default()) {
                Ok(egui::load::ImagePoll::Ready { image }) => {
                    assert_eq!(image.size, [256, 256]);
                    return;
                }
                Ok(egui::load::ImagePoll::Pending { .. }) => last = "pending".into(),
                Err(e) => panic!("{uri}: {e}"),
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("never ready: {last}");
    }

    /// A link in an Arabic line is found under the pointer through parley, and the words
    /// around it are not links.
    #[test]
    fn a_link_in_a_right_to_left_line_is_found_under_the_pointer() {
        let blocks = blocks_for(PageFormat::Cmgfm, "مرحبا بالعالم [هذه صفحة](../page-b/) والباقي كلام عادي\n");
        let block = blocks.first().expect("a paragraph");
        let hits: Vec<(i32, Option<String>)> =
            (0..400).step_by(8).map(|x| (x, link_at_point(block, egui::vec2(x as f32, 8.0), 400.0, Some(Dir::Ltr)))).collect();
        let on: Vec<i32> = hits.iter().filter(|(_, h)| h.is_some()).map(|(x, _)| *x).collect();
        assert!(!on.is_empty(), "the link is somewhere on the line: {hits:?}");
        assert!(hits.iter().all(|(_, h)| h.is_none() || h.as_deref() == Some("../page-b/")));
        // The line hangs from the right edge: the first words sit at the far right and are
        // not the link, and the link is left of them.
        assert!(hits.last().is_some_and(|(_, h)| h.is_none()), "the right edge is the first word, not the link");
        let (first_on, last_on) = (*on.first().unwrap_or(&0), *on.last().unwrap_or(&0));
        assert!(last_on < 392 && last_on - first_on > 30, "a contiguous stretch: {first_on}..{last_on}");
        // A left-to-right paragraph is not this painter's; the caller uses egui's layout.
        let ltr = blocks_for(PageFormat::Cmgfm, "Hello [there](../x/) world\n");
        assert_eq!(link_at_point(&ltr[0], egui::vec2(50.0, 8.0), 400.0, Some(Dir::Ltr)), None);
    }

    /// A picture is drawn at its full size even when the layout has no height left.
    ///
    /// This is the defect the Arabic showcase page found: the same picture drew at the top
    /// of one page and came out nothing at all low down another, because egui fits an image
    /// into the space the layout has left and a scrolling page has none once the blocks
    /// above have filled the view.
    #[test]
    fn a_picture_low_on_a_page_is_still_drawn() {
        use notecraft_store::testing::TempDir;
        let t = TempDir::new("preview-low");
        let page = t.path().join("page");
        std::fs::create_dir_all(page.join("assets")).expect("assets");
        std::fs::write(page.join("assets").join("logo.png"), crate::LOGO_PNG).expect("png");
        let blocks = blocks_for(
            PageFormat::Cmgfm,
            "![logo](assets/logo.png)
",
        );
        let ctx = egui::Context::default();
        crate::pictures::install(&ctx);
        let tokens = crate::theme::Theme { mode: crate::theme::Mode::Dark, accent: crate::theme::Accent::Default }.tokens();
        let mut tall = 0.0;
        for _ in 0..100 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                // The blocks above have taken the whole view: nothing is left below.
                let left = ui.available_height();
                ui.allocate_space(egui::vec2(0.0, left));
                let before = ui.cursor().min.y;
                show(ui, &blocks, &page, &tokens, Some(Dir::Ltr), &Justified::default());
                tall = ui.cursor().min.y - before;
            });
            out.textures_delta.clear();
            if tall > 100.0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("the picture came out {tall} points tall");
    }

    /// A picture grows with the page's zoom, also past its own pixel size: zoomed in on a printout,
    /// its page grows with the words, rather than stopping at the size of the picture's pixels.
    #[test]
    fn a_picture_grows_with_the_zoom_past_its_own_size() {
        let t = notecraft_store::testing::TempDir::new("picture-zoom");
        let page = t.path().to_path_buf();
        std::fs::create_dir_all(page.join("assets")).expect("assets");
        std::fs::write(page.join("assets").join("logo.png"), crate::LOGO_PNG).expect("png");
        let blocks = blocks_for(PageFormat::Cmgfm, "![logo](assets/logo.png)\n");
        let ctx = egui::Context::default();
        crate::pictures::install(&ctx);
        let tokens = crate::theme::Theme { mode: crate::theme::Mode::Light, accent: crate::theme::Accent::Default }.tokens();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(8000.0, 8000.0));
        let tall_at = |zoom: f32| {
            let mut tall = 0.0;
            for _ in 0..100 {
                let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
                let mut out = ctx.run_ui(input, |ui| {
                    let before = ui.cursor().min.y;
                    let id = ui.id().with("zoomed");
                    show_block_zoomed(ui, &blocks[0], 0, &page, &tokens, false, Some(Dir::Ltr), None, None, id, zoom);
                    tall = ui.cursor().min.y - before;
                });
                out.textures_delta.clear();
                if tall > 40.0 {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            tall
        };
        let (one, three) = (tall_at(1.0), tall_at(3.0));
        assert!(one > 40.0, "the picture is drawn: {one}");
        assert!(three > one * 2.5, "at 300% the picture is about three times as tall as at 100%: {one} -> {three}");
    }

    #[test]
    fn drawing_every_block_kind_does_not_panic() {
        let md = "# H\n\npara **b** *i* ~~s~~ `c` [l](https://x) $m$ ![a](assets/a.png)\n\n- [ ] t\n- [x] d\n1. n\n\n> q\n\n```mermaid\ngraph TD;\n```\n\n$$\nE\n$$\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n---\n\n![alt](assets/x.png)\n";
        let blocks = blocks_for(PageFormat::Cmgfm, md);
        let ctx = egui::Context::default();
        crate::pictures::install(&ctx);
        let tokens = crate::theme::Theme { mode: crate::theme::Mode::Dark, accent: crate::theme::Accent::Default }.tokens();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            show(ui, &blocks, Path::new("."), &tokens, Some(Dir::Ltr), &Justified::default());
        });
        out.textures_delta.clear();
    }

    #[test]
    fn list_marker_size_follows_effective_body_font_size_and_zoom() {
        let empty: [Span; 0] = [];
        let default_span = [Span { text: "default".into(), ..Span::default() }];
        let larger_span = [Span { text: "larger".into(), font_size: Some(18), ..Span::default() }];
        let huge_span = [Span { text: "huge".into(), font_size: Some(24), ..Span::default() }];

        // Default size at 100% zoom matches base preview body size (14.5).
        assert_eq!(item_marker_size(&empty, 1.0), 14.5);
        assert_eq!(item_marker_size(&default_span, 1.0), 14.5);

        // Larger sizes scale proportionally with font size in points relative to 11 pt.
        assert_eq!(item_marker_size(&larger_span, 1.0), 14.5 * 18.0 / 11.0);
        assert_eq!(item_marker_size(&huge_span, 1.0), 14.5 * 24.0 / 11.0);

        // Zoom scales proportionally for both default and custom font sizes.
        assert_eq!(item_marker_size(&default_span, 1.5), 14.5 * 1.5);
        assert_eq!(item_marker_size(&larger_span, 2.0), 14.5 * 2.0 * 18.0 / 11.0);

        // An inline image before the text does not prevent finding the text font size.
        let with_image =
            [Span { image: Some("assets/icon.png".into()), ..Span::default() }, Span { text: "item".into(), font_size: Some(20), ..Span::default() }];
        assert_eq!(item_marker_size(&with_image, 1.0), 14.5 * 20.0 / 11.0);
    }

    #[test]
    fn list_items_render_with_marker_scaled_for_ordered_and_unordered() {
        let tokens = crate::theme::Theme::DEFAULT.tokens();
        let ctx = egui::Context::default();
        crate::fonts::install_once(&ctx);

        let make_item = |ordered: bool, font_size: Option<u8>| Block::Item {
            ordered,
            number: 1,
            task: None,
            depth: 0,
            spans: vec![Span { text: "Item text".into(), font_size, ..Span::default() }],
            emoji: Vec::new(),
            style: None,
        };

        let height_of = |block: &Block, zoom: f32| {
            let mut height = 0.0;
            let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
                let out =
                    show_block_zoomed(ui, block, 0, Path::new("."), &tokens, false, Some(Dir::Ltr), None, None, ui.id().with("item_test"), zoom);
                height = out.response.rect.height();
            });
            frame.textures_delta.clear();
            height
        };

        // Unordered list: default size vs larger size.
        let bullet_default = height_of(&make_item(false, None), 1.0);
        let bullet_large = height_of(&make_item(false, Some(24)), 1.0);
        assert!(bullet_default > 10.0, "default bullet item renders: {bullet_default}");
        assert!(bullet_large > bullet_default * 1.3, "larger bullet item is taller: {bullet_default} -> {bullet_large}");

        // Ordered list: default size vs larger size.
        let number_default = height_of(&make_item(true, None), 1.0);
        let number_large = height_of(&make_item(true, Some(24)), 1.0);
        assert!(number_default > 10.0, "default numbered item renders: {number_default}");
        assert!(number_large > number_default * 1.3, "larger numbered item is taller: {number_default} -> {number_large}");

        // Zoom scaling increases rendered height.
        let bullet_zoomed = height_of(&make_item(false, Some(24)), 2.0);
        assert!(bullet_zoomed > bullet_large * 1.6, "zooming scales item height: {bullet_large} -> {bullet_zoomed}");

        // Nested and RTL items render without panicking.
        let rtl_nested = Block::Item {
            ordered: false,
            number: 1,
            task: None,
            depth: 2,
            spans: vec![Span { text: "مرحبا".into(), font_size: Some(18), ..Span::default() }],
            emoji: Vec::new(),
            style: None,
        };
        let rtl_height = height_of(&rtl_nested, 1.0);
        assert!(rtl_height > 10.0, "rtl nested item renders: {rtl_height}");
    }

    #[test]
    fn rendered_images_are_recorded_for_standalone_and_inline_images() {
        let t = notecraft_store::testing::TempDir::new("preview-img-hits");
        let page_dir = t.path();
        let assets_dir = page_dir.join("assets");
        std::fs::create_dir_all(&assets_dir).expect("assets");
        let png_bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDRtest";
        std::fs::write(assets_dir.join("pic.png"), png_bytes).expect("write pic.png");
        std::fs::write(assets_dir.join("inline.png"), png_bytes).expect("write inline.png");

        let ctx = egui::Context::default();
        crate::fonts::install_once(&ctx);
        let tokens = crate::theme::Theme::DEFAULT.tokens();

        let blocks = [
            Block::Image { alt: "Test picture".into(), src: "assets/pic.png".into(), width: Some(100.0), height: Some(80.0), emoji: Vec::new() },
            Block::Paragraph(
                vec![Span { text: "Some text ".into(), ..Span::default() }, Span { image: Some("assets/inline.png".into()), ..Span::default() }],
                Vec::new(),
            ),
        ];

        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            for (i, block) in blocks.iter().enumerate() {
                let id = ui.id().with(("block", i));
                let _ = show_block_zoomed(ui, block, i, page_dir, &tokens, false, Some(Dir::Ltr), None, None, id, 1.0);
            }
        });
        frame.textures_delta.clear();

        let images = ctx.data(|d| d.get_temp::<Vec<RenderedImage>>(rendered_images_id())).unwrap_or_default();
        assert_eq!(images.len(), 2, "both standalone and inline image are recorded");
        assert_eq!(images[0].block, 0);
        assert_eq!(images[0].src, "assets/pic.png");
        assert!(images[0].rect.width() > 0.0 && images[0].rect.height() > 0.0);
        assert_eq!(images[1].block, 1);
        assert_eq!(images[1].src, "assets/inline.png");
        assert!(images[1].rect.width() > 0.0 && images[1].rect.height() > 0.0);
    }

    #[test]
    fn a_box_in_picture_pixels_lands_on_the_drawn_picture_in_the_same_corners() {
        let drawn = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(200.0, 100.0));
        // A 100 x 50 picture drawn twice as large: every pixel is two points.
        let quad = [[0.0, 0.0], [50.0, 0.0], [50.0, 25.0], [0.0, 25.0]];
        let corners = box_on_screen(quad, drawn, (100, 50));
        assert_eq!(corners, [egui::pos2(10.0, 10.0), egui::pos2(110.0, 10.0), egui::pos2(110.0, 60.0), egui::pos2(10.0, 60.0)]);
    }
}

#[cfg(test)]
mod code_picker_tests {
    use super::code_language_choices;

    /// Issue #898: the picker's filter keeps Plain text and the listed languages that contain
    /// what is typed, and offers the typed name itself when no listed language is it.
    #[test]
    fn the_language_filter_keeps_matches_and_offers_any_name() {
        let all = code_language_choices("", "Plain text");
        assert_eq!(all.first(), Some(&(String::new(), false)), "Plain text comes first");
        assert!(all.iter().all(|(_, typed)| !typed), "nothing typed, nothing offered");
        let ya: Vec<_> = code_language_choices("YA", "Plain text").into_iter().map(|(l, _)| l).collect();
        assert_eq!(ya, ["yaml", "ya"], "matches ignore case; the typed name comes last");
        assert_eq!(code_language_choices("json", "Plain text"), [("json".to_string(), false)], "an exact name is not offered twice");
        assert_eq!(code_language_choices("pla", "Plain text"), [(String::new(), false), ("pla".to_string(), true)]);
        assert!(code_language_choices("two words", "Plain text").is_empty(), "a fence name has no spaces");
        // The names shown match too, and pick the fence's name.
        assert_eq!(code_language_choices("c++", "Plain text"), [("cpp".to_string(), false)]);
        assert_eq!(code_language_choices("shell", "Plain text"), [("bash".to_string(), false)]);
        // A name the fence cannot hold is not offered (CodeRabbit on #926).
        assert!(code_language_choices("`x", "Plain text").is_empty());
        assert!(code_language_choices("x`", "Plain text").is_empty());
        assert!(super::fence_language_ok("c++") && super::fence_language_ok("objective-c"));
        assert!(!super::fence_language_ok("a`b") && !super::fence_language_ok("a b"));
        // Nor one that starts with the mark for numbered lines, which would number the block.
        assert!(!super::fence_language_ok("123|rust") && super::fence_language_ok("a|b"));
        assert!(code_language_choices("123|rust", "Plain text").is_empty());
        // Nor `diagram`, which an HTML page reads back as a Mermaid diagram.
        assert!(!super::fence_language_ok("diagram") && !super::fence_language_ok("Diagram"));
        assert!(code_language_choices("diagram", "Plain text").is_empty());
    }
}

#[cfg(test)]
mod drawn_code_tests {
    /// CodeRabbit on #926: boxes on a page can overlap, so a click is matched to the code block
    /// it was on by that block's own id, not by whose rectangle it falls in first.
    #[test]
    fn a_click_finds_the_character_in_its_own_block_where_two_overlap() {
        let ctx = egui::Context::default();
        let (first, second) = (egui::Id::new("first"), egui::Id::new("second"));
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let font = egui::FontId::monospace(14.0);
            let galley = |text: &str| ui.fonts_mut(|f| f.layout_no_wrap(text.to_string(), font.clone(), egui::Color32::WHITE));
            let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(300.0, 20.0));
            super::note_drawn_code(ui, first, rect, galley("a"));
            super::note_drawn_code(ui, second, rect, galley("bbbbbbbbbb"));
        });
        out.textures_delta.clear();
        let block = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 40.0));
        let far = egui::pos2(200.0, 15.0);
        assert_eq!(super::drawn_code_char(&ctx, second, block, far), Some(10), "the second block's own text");
        assert_eq!(super::drawn_code_char(&ctx, first, block, far), Some(1), "and the first's");
    }
}

#[cfg(test)]
mod code_glyph_tests {
    /// Issue #898: every mark the code block's header and number column draw is in the app's own
    /// fonts. A missing one is a panic in the headless test runs on Linux and macOS, and a box on
    /// a machine without a system font that has it.
    #[test]
    fn the_code_block_marks_are_in_the_bundled_fonts() {
        // The app's fonts without the operating system's emoji face, which CI's Linux and macOS
        // runners don't have and which Windows has.
        let mut fonts = crate::fonts::definitions();
        for family in fonts.families.values_mut() {
            family.retain(|name| name != "system-emoji");
        }
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts);
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        let mut missing = Vec::new();
        for (font, marks) in [(egui::FontId::proportional(12.0), super::CODE_HEADER_MARKS), (egui::FontId::monospace(14.5), super::CODE_NUMBER_MARKS)]
        {
            for mark in marks {
                if !ctx.fonts_mut(|f| f.has_glyphs(&font, mark)) {
                    missing.push(format!("{mark:?} in {:?}", font.family));
                }
            }
        }
        assert!(missing.is_empty(), "these would not draw: {missing:?}");
    }
}
