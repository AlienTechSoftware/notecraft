//! The box a page draws an object in: a code block, a Mermaid diagram or chart, or an equation.
//!
//! One box, drawn the same whether the block is only read (preview.rs) or being written in
//! (pageedit.rs), so it keeps its look when the caret comes or goes (#846, #898, #926). The box
//! owns its frame and its header row: the language chip, the switch between what an object
//! draws and its source, and Copy. What goes in the body is given by the caller, since only
//! the page being written in has the caret's text field.
//!
//! An object that draws something (a diagram, a chart, an equation) has two views, the drawing
//! and its source; code has only its source. The page shows the drawing, and the source while
//! the caret is in the block.

use crate::preview::{CodeEdit, code_language_choices, code_language_name, code_switch, code_wrap, pressed_on};
use crate::theme::Tokens;
use egui::{RichText, Ui};

/// What an object shows in its box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// What the source draws: a diagram, a chart, an equation.
    Drawn,
    /// The text it is kept as, to read and change.
    Source,
}

/// What kind of object a box holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind<'a> {
    /// Code in a language, or plain text: it has only its source.
    Code { language: &'a str, numbered: bool },
    /// A Mermaid diagram or chart.
    Diagram { numbered: bool },
    /// An equation written in TeX.
    Math,
}

impl Kind<'_> {
    /// The kind of object `block` is, if it is drawn in an object box.
    pub fn of(block: &notecraft_formats::Block) -> Option<Kind<'_>> {
        match block {
            notecraft_formats::Block::Code { lang, .. } => {
                let (numbered, language) = notecraft_formats::markdown::code_lang(lang);
                Some(if crate::preview::is_diagram(lang) { Kind::Diagram { numbered } } else { Kind::Code { language, numbered } })
            }
            notecraft_formats::Block::MathBlock(..) => Some(Kind::Math),
            _ => None,
        }
    }

    /// The views it can be shown in, the one a page shows first.
    pub fn views(self) -> &'static [View] {
        match self {
            Kind::Code { .. } => &[View::Source],
            Kind::Diagram { .. } | Kind::Math => &[View::Drawn, View::Source],
        }
    }

    /// The view a block of this kind shows: its source while the caret is in it, else its first.
    pub fn view(self, editing: bool) -> View {
        if editing { View::Source } else { self.views()[0] }
    }

    /// What the drawing is called on the switch: Diagram, or Equation.
    fn drawn_name(self) -> &'static str {
        match self {
            Kind::Math => crate::tl_id!("ui.equation"),
            _ => crate::tl_id!("ui.diagram"),
        }
    }
}

/// One object's box, ready to draw.
pub struct ObjectBox<'a> {
    /// The block's place on the page: it keeps the box's lists open when the caret moves.
    pub block: usize,
    pub kind: Kind<'a>,
    /// The source, which Copy copies.
    pub text: &'a str,
    pub view: View,
    pub tokens: &'a Tokens,
    pub zoom: f32,
    /// The page reads from the right: the header row does too. Code always reads from the left.
    pub rtl: bool,
    /// The page can be changed here. Where it is only read, the language list offers only Wrap
    /// long lines, which is the device's (CodeRabbit on #926), and the switch is not offered.
    pub editable: bool,
}

/// What a box's header row was asked for, and what its body gave back.
pub struct Shown<R> {
    pub inner: R,
    /// What the language list changed.
    pub edit: Option<CodeEdit>,
    /// The press was on the header's controls rather than the object.
    pub header_hit: bool,
    /// The switch was pressed: show this view instead.
    pub switch_to: Option<View>,
}

impl ObjectBox<'_> {
    /// The frame the object is drawn in. Code has the code card; a diagram the page's own
    /// paper; an equation a plain card in the code colour.
    pub fn frame(&self) -> egui::Frame {
        let t = self.tokens;
        match self.kind {
            Kind::Code { .. } => crate::codeview::code_card(t),
            Kind::Diagram { .. } => egui::Frame::new().fill(t.editor).corner_radius(6.0).inner_margin(8.0),
            Kind::Math => egui::Frame::new().fill(t.code_bg).corner_radius(6.0).inner_margin(8.0),
        }
    }

    /// Draws the box: the frame, the header row, then `body` under it, top to bottom from the
    /// left, as wide as the page allows.
    pub fn show<R>(self, ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> Shown<R> {
        self.frame()
            .show(ui, |ui| {
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(ui.available_width());
                    let (edit, header_hit, switch_to) = if self.has_header() { header(ui, &self) } else { (None, false, None) };
                    let inner = body(ui);
                    Shown { inner, edit, header_hit, switch_to }
                })
                .inner
            })
            .inner
    }

    /// An equation that is only read has nothing in a header row: no language, and no switch.
    fn has_header(&self) -> bool {
        !matches!(self.kind, Kind::Math) || self.switchable()
    }

    /// The switch between the drawing and its source is offered where there are two views and
    /// the page can be changed.
    fn switchable(&self) -> bool {
        self.editable && self.kind.views().len() > 1
    }
}

/// What a Copy on a diagram asks the app to put on the clipboard: its source as text, and when it
/// has been drawn, the drawing as SVG as well. The app does the writing, since only it holds the
/// clipboard, and it does so on the next frame.
#[derive(Clone, Debug, Default)]
pub struct ObjectCopy {
    pub text: String,
    pub svg: Option<std::sync::Arc<[u8]>>,
}

fn copy_request_id() -> egui::Id {
    egui::Id::new("object-copy-request")
}

/// The copy a Copy button asked for, if one did, taken so that it is done once.
pub fn take_copy(ctx: &egui::Context) -> Option<ObjectCopy> {
    ctx.data_mut(|d| d.remove_temp::<ObjectCopy>(copy_request_id()))
}

/// The row above an object (issue #898): a chip with its language, which opens a list; the
/// switch between its drawing and its source; and Copy. On a right-to-left page the row reads
/// from the right; code always reads from the left.
///
/// Returns what the list changed, whether the press was on the row's controls rather than the
/// object, and the view the switch asked for.
fn header(ui: &mut Ui, b: &ObjectBox<'_>) -> (Option<CodeEdit>, bool, Option<View>) {
    let (t, zoom, rtl) = (b.tokens, b.zoom, b.rtl);
    let copy_id = egui::Id::new(("code-copy", b.block));
    let picker_id = egui::Id::new(("code-language-picker", b.block));
    let mut edit = None;
    let mut hit = false;
    let mut switch_to = None;
    let row = if rtl { egui::Layout::right_to_left(egui::Align::Center) } else { egui::Layout::left_to_right(egui::Align::Center) };
    let plain_text = crate::tl_id!("ui.plain_text");
    // One row high: a horizontal layout given the rest of the block would centre its buttons
    // in all of it.
    let row_size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y.max(18.0 * zoom));
    ui.allocate_ui_with_layout(row_size, row, |ui| {
        ui.set_width(ui.available_width());
        let (language, numbered) = match b.kind {
            Kind::Code { language, numbered } => (Some(language), numbered),
            Kind::Diagram { numbered } => (Some("mermaid"), numbered),
            // An equation has no language to pick.
            Kind::Math => (None, false),
        };
        let mut chip_resp = None;
        if let Some(language) = language {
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
            chip_resp = Some((chip, chip_pressed));
        }
        // The switch, after the chip: the drawing, or its source.
        if b.switchable() {
            if language.is_some() {
                ui.add_space(8.0 * zoom);
            }
            for view in b.kind.views() {
                let (name, tip) = match view {
                    View::Drawn => (b.kind.drawn_name(), crate::tl_id!("ui.show_the_drawing")),
                    View::Source => (crate::tl_id!("ui.source"), crate::tl_id!("ui.show_the_source_to_change_it")),
                };
                let on = *view == b.view;
                let colour = if on { t.text } else { t.muted };
                let button = egui::Button::new(RichText::new(name).size(12.0 * zoom).color(colour)).frame(on).small();
                let resp = ui.add(button).on_hover_text(tip);
                // Named for what it does, which is also its tip: its words alone ("Equation",
                // "Source") would be taken for the ribbon's buttons of those names.
                resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, tip));
                if (resp.clicked() || pressed_on(ui, resp.rect)) && !on {
                    hit = true;
                    switch_to = Some(*view);
                } else if resp.clicked() || pressed_on(ui, resp.rect) {
                    hit = true;
                }
            }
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
                let text = b.text.trim_end_matches('\n').to_string();
                match b.kind {
                    // A diagram goes on as its source and its drawing together; the app writes both.
                    Kind::Diagram { .. } => {
                        let svg = crate::diagramview::drawing(ui.ctx(), b.text, &crate::diagramview::palette(t));
                        ui.ctx().data_mut(|d| d.insert_temp(copy_request_id(), ObjectCopy { text, svg }));
                        ui.ctx().request_repaint();
                    }
                    Kind::Code { .. } | Kind::Math => ui.ctx().copy_text(text),
                }
                ui.data_mut(|d| d.insert_temp(copy_id, now));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(2100));
            }
        });
        if let (Some((chip, chip_pressed)), Some(language)) = (chip_resp, language)
            && ui.data(|d| d.get_temp::<bool>(picker_id)).unwrap_or(false)
        {
            edit = language_picker(ui, picker_id, &chip, language, numbered, t, rtl, chip_pressed, b.editable);
        }
    });
    // The row's divider, a hairline as faint as the card's edge.
    let width = ui.available_width();
    let (line, _) = ui.allocate_exact_size(egui::vec2(width, 5.0 * zoom), egui::Sense::hover());
    ui.painter().hline(line.x_range(), line.center().y, egui::Stroke::new(1.0, crate::theme::mix(t.code_bg, t.text, 0.10)));
    // Where the page is only read, nothing but Wrap leaves here, whatever the list did.
    if !b.editable && !matches!(edit, Some(CodeEdit::Wrap(_))) {
        edit = None;
    }
    (edit, hit, switch_to)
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
            // Delete, last and apart: the block itself goes, and Undo brings it back.
            if editable {
                ui.separator();
                let label = crate::tl_id!("ui.delete_object");
                let delete = egui::Button::new(RichText::new(label).color(t.warn)).frame(false).min_size(egui::vec2(width, 22.0));
                let resp = ui.add(delete);
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
                if resp.clicked() {
                    edit = Some(CodeEdit::Delete);
                }
            }
        });
    });
    if matches!(edit, Some(CodeEdit::Language(_) | CodeEdit::Delete)) || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_formats::Block;

    fn code(lang: &str) -> Block {
        Block::Code { lang: lang.into(), text: "x".into(), emoji: Vec::new() }
    }

    /// Every diagram and chart Insert > Object offers starts from an example the page draws, so
    /// a pick from the list never lands as an error.
    #[test]
    fn every_diagram_and_chart_insert_object_offers_is_drawn() {
        let palette = notecraft_diagram::Palette::default();
        let mut drawn = 0;
        for kind in notecraft_store::objects::KINDS {
            let block = notecraft_store::objects::block(kind);
            if Kind::of(&block).is_some_and(|k| matches!(k, Kind::Diagram { .. })) {
                let svg = notecraft_diagram::draw(kind.starter, &palette).unwrap_or_else(|e| panic!("{} is drawn: {e}", kind.id));
                assert!(svg.contains("<svg"), "{}: a picture", kind.id);
                drawn += 1;
            }
        }
        assert_eq!(drawn, 9, "seven diagrams and two charts");
    }

    #[test]
    fn a_drawn_object_has_a_drawing_and_its_source_and_code_has_only_its_source() {
        assert_eq!(Kind::of(&code("mermaid")), Some(Kind::Diagram { numbered: false }));
        assert_eq!(Kind::of(&code("rust")), Some(Kind::Code { language: "rust", numbered: false }));
        assert_eq!(Kind::of(&code("markdown")).map(Kind::views), Some(&[View::Source][..]), "Markdown is code: nothing to draw");
        assert_eq!(Kind::of(&Block::MathBlock("x".into(), Vec::new())), Some(Kind::Math));
        assert_eq!(Kind::of(&Block::Paragraph(Vec::new(), Vec::new())), None);
        for kind in [Kind::Diagram { numbered: false }, Kind::Math] {
            assert_eq!(kind.views(), &[View::Drawn, View::Source]);
            assert_eq!(kind.view(false), View::Drawn, "{kind:?}: the page shows the drawing");
            assert_eq!(kind.view(true), View::Source, "{kind:?}: and the source while it is being written in");
        }
        let plain = Kind::Code { language: "", numbered: false };
        assert_eq!((plain.view(false), plain.view(true)), (View::Source, View::Source));
    }
}
