//! The pieces the File pages are built from (the File tab redesign): a section card, setting rows
//! with the label on the leading side and the control in a column on the trailing side, a switch
//! that says On or Off, and the entries of a side list.
//!
//! Every layout number is here, so a later change (the whole window drawn right to left, say)
//! has one place to look.

use egui::{Align, Align2, Layout, Response, RichText, Sense, Ui, vec2};

use crate::theme::Tokens;

/// The space around a card's rows, and between a row's two sides.
const PAD_X: f32 = 16.0;
const PAD_Y: f32 = 12.0;
const GAP: f32 = 24.0;
/// The leading side keeps at least this much room; under it the control goes below the label.
const LEAD_MIN: f32 = 200.0;
/// The size of the switch's track.
const TRACK: egui::Vec2 = vec2(36.0, 20.0);

/// The width the trailing column takes in a row `width` wide.
pub fn control_width(width: f32) -> f32 {
    (width * 0.45).clamp(160.0, 300.0).min(width)
}

/// Whether a row `width` wide puts its control below its label instead of beside it.
pub fn stacked(width: f32) -> bool {
    width - 2.0 * PAD_X - control_width(width - 2.0 * PAD_X) - GAP < LEAD_MIN
}

/// A card with a title over rows of settings. `body` adds the rows.
pub fn card<R>(ui: &mut Ui, title: &str, t: &Tokens, body: impl FnOnce(&mut Rows<'_>) -> R) -> R {
    let out = egui::Frame::new()
        .fill(t.editor)
        .stroke(egui::Stroke::new(1.0, t.container_border))
        .corner_radius(8.0)
        .inner_margin(egui::Margin { left: 0, right: 0, top: 14, bottom: 2 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // A text field is filled with the editor's colour, which is the card's own: filled with
            // the panel's here instead, it does not vanish into the card.
            ui.visuals_mut().text_edit_bg_color = Some(t.panel);
            // Fields and selects are outlined in the muted colour, which is 3:1 and more on the
            // card in every theme (WCAG 1.4.11); the border colour is not.
            ui.visuals_mut().widgets.inactive.bg_stroke = egui::Stroke::new(1.0, t.muted);
            ui.horizontal(|ui| {
                ui.add_space(PAD_X);
                ui.add(egui::Label::new(RichText::new(title).size(16.0).color(t.strong)).wrap());
            });
            ui.add_space(2.0);
            let mut rows = Rows { ui, t: *t, first: true };
            body(&mut rows)
        })
        .inner;
    ui.add_space(16.0);
    out
}

/// A card with no title, drawn like `card`: a notebook in a list, or a page's one main action.
pub fn plain_card<R>(ui: &mut Ui, t: &Tokens, body: impl FnOnce(&mut Ui) -> R) -> R {
    let out = egui::Frame::new()
        .fill(t.editor)
        .stroke(egui::Stroke::new(1.0, t.container_border))
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(PAD_X as i8, PAD_Y as i8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui)
        })
        .inner;
    ui.add_space(12.0);
    out
}

/// The rows of one card, each with a line between it and the one before.
pub struct Rows<'a> {
    pub ui: &'a mut Ui,
    t: Tokens,
    first: bool,
}

impl Rows<'_> {
    fn divider(&mut self) {
        if !self.first {
            let y = self.ui.cursor().min.y;
            let x = self.ui.max_rect().x_range();
            self.ui.painter().hline(x, y, egui::Stroke::new(1.0, self.t.faint));
        }
        self.first = false;
    }

    /// A setting: its label (when there is one) and its description on the leading side, its
    /// control on the trailing side. The label is a label of its own, so a control that is a
    /// button keeps its own name.
    pub fn row<R>(&mut self, label: Option<&str>, description: Option<&str>, control: impl FnOnce(&mut Ui) -> R) -> R {
        let t = self.t;
        self.laid_out(0.0, move |ui| lead(ui, label, description, None, &t), control)
    }

    /// A row whose actions are as wide as `need` (see `button_width`), such as a button whose
    /// words hold a name: beside the label and description when they fit in the control column,
    /// else under them, one to a line.
    pub fn row_fitting<R>(&mut self, label: Option<&str>, description: Option<&str>, need: f32, control: impl FnOnce(&mut Ui) -> R) -> R {
        let t = self.t;
        self.laid_out(need, move |ui| lead(ui, label, description, None, &t), control)
    }

    /// A setting whose control is named by the row's label (a select): the label is drawn, and
    /// `control` gives its widget that name, so a screen reader hears "Interface language" on
    /// the select and not the label as a thing of its own.
    pub fn named_row<R>(&mut self, label: &str, description: Option<&str>, control: impl FnOnce(&mut Ui) -> R) -> R {
        let t = self.t;
        self.laid_out(0.0, move |ui| lead(ui, None, description, Some(label), &t), control)
    }

    /// Something that takes the card's whole width: a status line, or a block of fields.
    pub fn full<R>(&mut self, body: impl FnOnce(&mut Ui) -> R) -> R {
        self.divider();
        let ui = &mut *self.ui;
        ui.add_space(PAD_Y);
        let width = (ui.available_width() - 2.0 * PAD_X).max(40.0);
        let out = ui
            .horizontal(|ui| {
                ui.add_space(PAD_X);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    body(ui)
                })
                .inner
            })
            .inner;
        ui.add_space(PAD_Y);
        out
    }

    /// A setting that is on or off, and applies at once: the whole row is the switch, so a click
    /// on its words turns it over too. `indent` sets it under the setting it depends on.
    pub fn switch(&mut self, on: &mut bool, label: &str, description: Option<&str>, indent: bool) -> Response {
        self.divider();
        let t = self.t;
        let ui = &mut *self.ui;
        switch_row(ui, on, label, description, if indent { GAP } else { 0.0 }, &t)
    }

    /// Rows that can be used only when `enabled`: drawn dimmed and left alone otherwise, as the
    /// backup schedule is until there is a folder to back up into.
    pub fn enabled_if<R>(&mut self, enabled: bool, body: impl FnOnce(&mut Rows<'_>) -> R) -> R {
        let (t, first) = (self.t, self.first);
        let (out, first) = self
            .ui
            .add_enabled_ui(enabled, |ui| {
                let mut rows = Rows { ui, t, first };
                let out = body(&mut rows);
                (out, rows.first)
            })
            .inner;
        self.first = first;
        out
    }

    fn laid_out<R>(&mut self, need: f32, lead: impl FnOnce(&mut Ui), control: impl FnOnce(&mut Ui) -> R) -> R {
        self.divider();
        let ui = &mut *self.ui;
        ui.add_space(PAD_Y);
        let width = (ui.available_width() - 2.0 * PAD_X).max(40.0);
        let out = ui
            .horizontal(|ui| {
                ui.add_space(PAD_X);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    beside_fitting(ui, need, lead, control)
                })
                .inner
            })
            .inner;
        ui.add_space(PAD_Y);
        out
    }
}

/// Words on the leading side and a control in a column on the trailing side: a setting row's
/// two sides, or a page's one main action beside what it does (File > New). When the words would
/// be squeezed, the control goes under them instead.
pub fn beside<R>(ui: &mut Ui, words: impl FnOnce(&mut Ui), control: impl FnOnce(&mut Ui) -> R) -> R {
    beside_fitting(ui, 0.0, words, control)
}

/// `beside`, for a control as wide as `need`: when that is wider than the control column, the
/// control goes under the words, one widget to a line with the whole width to wrap in, so it is
/// never drawn over the words or past the edge.
pub fn beside_fitting<R>(ui: &mut Ui, need: f32, words: impl FnOnce(&mut Ui), control: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.available_width();
    if stacked(width + 2.0 * PAD_X) {
        words(ui);
        ui.add_space(6.0);
        return if need > width { ui.vertical(control).inner } else { ui.horizontal_wrapped(control).inner };
    }
    let control_w = control_width(width);
    if need > control_w {
        words(ui);
        ui.add_space(6.0);
        return ui.vertical(control).inner;
    }
    let lead_w = width - control_w - GAP;
    let spacing = ui.spacing().item_spacing.x;
    ui.horizontal(|ui| {
        // The gap is GAP alone: egui's spacing between the two sides would push the control past
        // the edge. Each side keeps the usual spacing between its own widgets.
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.allocate_ui_with_layout(vec2(lead_w, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.x = spacing;
            ui.set_width(lead_w);
            words(ui);
        });
        ui.add_space(GAP);
        ui.allocate_ui_with_layout(vec2(control_w, 0.0), Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = spacing;
            ui.set_width(control_w);
            control(ui)
        })
        .inner
    })
    .inner
}

/// The leading side of a row: the label, then the description under it.
fn lead(ui: &mut Ui, label: Option<&str>, description: Option<&str>, drawn: Option<&str>, t: &Tokens) {
    if let Some(label) = label {
        ui.add(egui::Label::new(RichText::new(label).size(13.5).color(t.text)).wrap().selectable(false));
    }
    if let Some(drawn) = drawn {
        // Drawn, not a label of its own: the control carries this name.
        let galley = ui.painter().layout(drawn.to_string(), egui::FontId::proportional(13.5), t.text, ui.available_width());
        let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
        ui.painter().galley(rect.min, galley, t.text);
    }
    if let Some(description) = description {
        ui.add_space(2.0);
        ui.add(egui::Label::new(RichText::new(description).size(12.0).color(t.muted)).wrap().selectable(false));
    }
}

/// A numbered step of a task done in order, drawn as a `card` whose title starts with its number:
/// File > Export's What to export, Where to put it, Review and write.
pub fn step_card<R>(ui: &mut Ui, number: u8, title: &str, t: &Tokens, body: impl FnOnce(&mut Rows<'_>) -> R) -> R {
    card(ui, &format!("{number}  {title}"), t, body)
}

/// A select named by its row's label: `ComboBox` with the name a screen reader says.
pub fn name(response: &Response, label: &str) {
    let enabled = response.enabled();
    let label = label.to_string();
    response.widget_info(move || egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, enabled, label.clone()));
}

/// Names a number set with a drag value after its row, so a screen reader hears "New page text
/// size, 11" and not a number on its own.
pub fn name_number(response: &Response, label: &str, value: f64) {
    let enabled = response.enabled();
    let label = label.to_string();
    response.widget_info(move || {
        let mut info = egui::WidgetInfo::drag_value(enabled, value);
        info.label = Some(label.clone());
        info
    });
}

/// The switch's row: the label and description drawn on the leading side, the track and the
/// word On or Off on the trailing side, one target for the click and one checkbox for a screen
/// reader, named by the label.
fn switch_row(ui: &mut Ui, on: &mut bool, label: &str, description: Option<&str>, indent: f32, t: &Tokens) -> Response {
    let width = ui.available_width();
    let word = if *on { crate::tl_id!("ui.switch_on") } else { crate::tl_id!("ui.switch_off") };
    let word_galley = ui.painter().layout_no_wrap(word.to_string(), egui::FontId::proportional(13.0), if *on { t.text } else { t.muted });
    let trailing = TRACK.x + 8.0 + word_galley.size().x.max(24.0);
    let content_w = width - 2.0 * PAD_X;
    let lead_w = content_w - indent - GAP - trailing;
    let stacked = lead_w < LEAD_MIN;
    let lead_w = if stacked { (content_w - indent).max(1.0) } else { lead_w };
    let label_galley = ui.painter().layout(label.to_string(), egui::FontId::proportional(13.5), t.text, lead_w);
    let desc_galley = description.map(|d| ui.painter().layout(d.to_string(), egui::FontId::proportional(12.0), t.muted, lead_w));
    let words_h = label_galley.size().y + desc_galley.as_ref().map_or(0.0, |g| 2.0 + g.size().y);
    let control_h = TRACK.y.max(word_galley.size().y);
    let height = if stacked { words_h + 6.0 + control_h } else { words_h.max(control_h) } + 2.0 * PAD_Y;
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let enabled = ui.is_enabled();
    let (named, checked) = (label.to_string(), *on);
    response.widget_info(move || egui::WidgetInfo::selected(egui::WidgetType::CheckBox, enabled, checked, named.clone()));
    // The words under the label are painted, so a screen reader is given them as the switch's
    // description.
    if let Some(words) = description {
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_description(words));
    }
    let painter = ui.painter_at(rect);
    if response.hovered() {
        painter.rect_filled(rect.shrink(1.0), 4.0, t.row_hover);
    }
    let x = rect.min.x + PAD_X + indent;
    let top = if stacked { rect.min.y + PAD_Y } else { rect.center().y - words_h / 2.0 };
    let label_h = label_galley.size().y;
    painter.galley(egui::pos2(x, top), label_galley, t.text);
    if let Some(g) = desc_galley {
        painter.galley(egui::pos2(x, top + label_h + 2.0), g, t.muted);
    }
    // Keep the control at the trailing edge, below the words in a narrow card.
    let control_y = if stacked { top + words_h + 6.0 + control_h / 2.0 } else { rect.center().y };
    let track = egui::Rect::from_min_size(egui::pos2(rect.max.x - PAD_X - TRACK.x, control_y - TRACK.y / 2.0), TRACK);
    let knob_r = TRACK.y / 2.0 - 3.0;
    let shown = ui.ctx().animate_bool(response.id, *on);
    if *on {
        painter.rect_filled(track, TRACK.y / 2.0, t.accent);
    } else {
        painter.rect_filled(track, TRACK.y / 2.0, t.editor);
        painter.rect_stroke(track, TRACK.y / 2.0, egui::Stroke::new(1.0, t.muted), egui::StrokeKind::Inside);
    }
    let knob_x = egui::lerp((track.min.x + TRACK.y / 2.0)..=(track.max.x - TRACK.y / 2.0), shown);
    painter.circle_filled(egui::pos2(knob_x, track.center().y), knob_r, if *on { t.band_text } else { t.muted });
    painter.galley(egui::pos2(track.min.x - 8.0 - word_galley.size().x, control_y - word_galley.size().y / 2.0), word_galley, t.text);
    if response.has_focus() {
        painter.rect_stroke(track.expand(3.0), TRACK.y / 2.0 + 3.0, egui::Stroke::new(2.0, t.accent), egui::StrokeKind::Outside);
    }
    response
}

/// An entry of a side list (File's side bar, the Options categories): a selected one is filled
/// and marked with a bar on its leading edge. `note` is drawn small at the trailing end.
pub fn nav_item(ui: &mut Ui, text: &str, selected: bool, dim: bool, note: Option<&str>, t: &Tokens) -> Response {
    let font = egui::FontId::proportional(13.5);
    let width = ui.available_width();
    let galley = ui.painter().layout(text.to_string(), font, if dim { t.muted } else { t.text }, (width - 24.0).max(40.0));
    let height = (galley.size().y + 14.0).max(30.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let painter = ui.painter_at(rect);
    if selected {
        painter.rect_filled(rect, 4.0, t.row_selected);
        painter.rect_filled(egui::Rect::from_min_size(rect.min, vec2(3.0, rect.height())), 2.0, t.accent);
    } else if resp.hovered() {
        painter.rect_filled(rect, 4.0, t.row_hover);
    }
    if resp.has_focus() {
        painter.rect_stroke(rect.shrink(1.0), 4.0, egui::Stroke::new(2.0, t.accent), egui::StrokeKind::Inside);
    }
    painter.galley(egui::pos2(rect.min.x + 12.0, rect.center().y - galley.size().y / 2.0), galley, t.text);
    if let Some(note) = note {
        painter.text(egui::pos2(rect.max.x - 8.0, rect.center().y), Align2::RIGHT_CENTER, note, egui::FontId::proportional(10.0), t.muted);
    }
    let enabled = ui.is_enabled();
    let label = text.to_string();
    resp.widget_info(move || egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, selected, label.clone()));
    resp
}

/// The one main action of a page: filled with the title band's colour, which keeps its words
/// readable (7:1 and more) in light and dark themes alike.
pub fn primary_button(ui: &mut Ui, label: &str, t: &Tokens) -> Response {
    ui.add(primary(label, t)).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The filled button, for a page's one main action when it needs more than `primary_button`.
pub fn primary<'a>(label: &str, t: &Tokens) -> egui::Button<'a> {
    egui::Button::new(RichText::new(label).size(13.5).color(t.band_text)).min_size(vec2(0.0, 30.0)).fill(t.band)
}

/// The way out of a screen: an arrow pointing left, then the words, filled with the title band's
/// colour so it is seen to be a button without the pointer on it (issue #1356). Long words wrap
/// beside the arrow.
pub fn back_button(ui: &mut Ui, label: &str, t: &Tokens) -> Response {
    const ARROW: f32 = 16.0;
    const PAD: f32 = 8.0;
    const LEAD: f32 = PAD + ARROW + 6.0;
    let room = (ui.available_width() - LEAD - PAD).max(40.0);
    let galley = ui.painter().layout(label.to_string(), egui::FontId::proportional(13.5), t.band_text, room);
    let size = vec2(LEAD + galley.size().x + PAD, (galley.size().y + 12.0).max(30.0));
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, if resp.hovered() && !resp.is_pointer_button_down_on() { t.band_hover } else { t.band });
    if resp.has_focus() {
        painter.rect_stroke(rect.shrink(2.0), 3.0, egui::Stroke::new(2.0, t.band_text), egui::StrokeKind::Inside);
    }
    let arrow = egui::Rect::from_center_size(egui::pos2(rect.min.x + PAD + ARROW / 2.0, rect.center().y), vec2(ARROW, ARROW));
    crate::ribbon_icons::paint(&painter, arrow, crate::ribbon_icons::Mark::Back, t.band_text);
    painter.galley(egui::pos2(rect.min.x + LEAD, rect.center().y - galley.size().y / 2.0), galley, t.band_text);
    let enabled = ui.is_enabled();
    let said = label.to_string();
    resp.widget_info(move || egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, said.clone()));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// How wide a button with these words is when they are on one line, as `primary` and
/// `secondary` draw them: what `Rows::row_fitting` needs to know.
pub fn button_width(ui: &Ui, label: &str) -> f32 {
    let galley = egui::WidgetText::from(RichText::new(label).size(13.5)).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Button,
    );
    galley.size().x + 2.0 * ui.spacing().button_padding.x
}

/// Any other action: outlined.
pub fn secondary_button(ui: &mut Ui, label: &str, t: &Tokens) -> Response {
    ui.add(secondary(label, t)).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The outlined button, for `add_enabled` when it is not always available.
pub fn secondary<'a>(label: &str, t: &Tokens) -> egui::Button<'a> {
    egui::Button::new(RichText::new(label).size(13.5).color(t.text))
        .min_size(vec2(0.0, 30.0))
        .fill(t.editor)
        .stroke(egui::Stroke::new(1.0, t.container_border))
}

/// An action that removes something: outlined and written in the warning colour. It always
/// opens a confirmation.
pub fn danger_button(ui: &mut Ui, label: &str, t: &Tokens) -> Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(13.5).color(t.warn))
            .min_size(vec2(0.0, 30.0))
            .fill(t.editor)
            .stroke(egui::Stroke::new(1.0, t.warn)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_keeps_its_control_beside_its_label_until_the_label_would_be_squeezed() {
        assert!(!stacked(720.0), "the content column at its widest");
        assert!(!stacked(560.0), "a mid-sized window");
        assert!(stacked(400.0), "a narrow window puts the control under the label");
        assert_eq!(control_width(720.0), 300.0);
        assert_eq!(control_width(300.0), 160.0);
    }

    /// The File tab redesign: the one filled button, a danger button and a row's description are
    /// readable in every theme and accent (WCAG AA, 4.5:1). The accent fill it replaced was
    /// 2.85:1 in the dark default theme.
    #[test]
    fn buttons_and_descriptions_are_readable_in_every_theme() {
        for theme in crate::theme::Theme::all() {
            let t = theme.tokens();
            let checks =
                [("primary", t.band_text, t.band), ("danger", t.warn, t.editor), ("description", t.muted, t.editor), ("label", t.text, t.editor)];
            for (what, fg, bg) in checks {
                let ratio = crate::theme::contrast(fg, bg);
                assert!(ratio >= 4.5, "{theme:?}: {what} is {ratio:.2}:1");
            }
            // A link inside a card, such as Info's Open folder, is read on the card's colour.
            let link = crate::theme::contrast(t.link, t.editor);
            assert!(link >= 4.5, "{theme:?}: a link in a card is {link:.2}:1");
            // The edge of a field or a select against its card (3:1, WCAG 1.4.11).
            let edge = crate::theme::contrast(t.muted, t.editor);
            assert!(edge >= 3.0, "{theme:?}: a field's outline is {edge:.2}:1");
        }
    }

    /// Issue #1356: with no pointer near it, the way back is a filled button in a colour that stands
    /// out from the panel in every theme, with its arrow before its words, in a wide and a narrow column.
    #[test]
    fn the_back_button_looks_like_a_button_at_rest_with_its_arrow_first() {
        for theme in crate::theme::Theme::all() {
            let t = theme.tokens();
            assert_ne!(t.band, t.panel, "{theme:?}: the fill is not the panel's own colour");
            for width in [94.0, 170.0, 500.0] {
                let ctx = egui::Context::default();
                let input =
                    egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))), ..Default::default() };
                let mut button = egui::Rect::NOTHING;
                let mut out = ctx.run_ui(input, |ui| {
                    ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(width);
                        button = back_button(ui, "Back to the notebook", &t).rect;
                    });
                });
                out.textures_delta.clear();
                assert!(button.width() <= width + 0.5 && button.height() >= 30.0, "{theme:?}: it fits {width}: {button:?}");
                let filled = out.shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == t.band && r.rect == button));
                assert!(filled, "{theme:?}: it is filled at rest");
                let words = out
                    .shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(text) => Some(text.visual_bounding_rect()),
                        _ => None,
                    })
                    .expect("the words are drawn");
                assert!(button.contains_rect(words), "{theme:?}: the words are inside it: {words:?} in {button:?}");
                let arrow = out
                    .shapes
                    .iter()
                    .filter(|s| matches!(s.shape, egui::Shape::LineSegment { .. } | egui::Shape::Path(_)))
                    .map(|s| s.shape.visual_bounding_rect())
                    .reduce(|a, b| a.union(b))
                    .expect("the arrow is drawn");
                assert!(button.contains_rect(arrow) && arrow.right() < words.left(), "{theme:?}: the arrow leads: {arrow:?} {words:?}");
            }
        }
    }

    /// A card with no title is drawn as a titled one is: filled with the editor's colour and
    /// outlined in the border colour, inside the width it is given.
    #[test]
    fn a_plain_card_is_filled_and_outlined_like_a_titled_one() {
        let t = crate::theme::Theme::DEFAULT.tokens();
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            ui.set_width(500.0);
            plain_card(ui, &t, |ui| ui.label("Archive"));
        });
        out.textures_delta.clear();
        let frame = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Rect(r) if r.fill == t.editor => Some(r.clone()),
                _ => None,
            })
            .expect("the card is filled with the editor's colour");
        assert_eq!(frame.stroke.color, t.container_border);
        assert!(frame.rect.width() <= 500.5 && frame.rect.width() > 400.0, "it takes the width it is given: {:?}", frame.rect);
    }

    #[test]
    fn beside_puts_the_control_on_the_trailing_side_until_the_words_would_be_squeezed() {
        let measure = |width: f32| {
            let ctx = egui::Context::default();
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1000.0, 600.0))), ..Default::default() };
            let mut rects = (egui::Rect::NOTHING, egui::Rect::NOTHING);
            let mut out = ctx.run_ui(input, |ui| {
                ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(width);
                    beside(ui, |ui| rects.0 = ui.label("A new notebook is a folder.").rect, |ui| rects.1 = ui.button("New notebook").rect);
                });
            });
            out.textures_delta.clear();
            rects
        };
        let (words, control) = measure(700.0);
        assert!(control.left() > words.right() && control.top() < words.bottom(), "wide: side by side, {words:?} {control:?}");
        assert!(control.right() > 690.0, "the control keeps to the trailing edge: {control:?}");
        let (words, control) = measure(300.0);
        assert!(control.top() >= words.bottom(), "narrow: the control goes under the words, {words:?} {control:?}");
    }

    #[test]
    fn an_indented_switch_stacks_at_the_leading_width_threshold() {
        let t = crate::theme::Theme::DEFAULT.tokens();
        let label = "Outline new boxes";
        let measure = |width| {
            let ctx = egui::Context::default();
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(width);
                    switch_row(ui, &mut false, label, Some("A border around each box."), GAP, &t);
                });
            });
            out.textures_delta.clear();
            let text = |content: &str| {
                out.shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(shape) if shape.galley.job.text == content => Some((shape.pos.y, shape.pos.y + shape.galley.size().y)),
                        _ => None,
                    })
                    .expect("text was painted")
            };
            (text(label), text("A border around each box."), text(crate::tl_id!("ui.switch_off")))
        };
        let (_, description, off) = measure(300.0);
        assert!(off.0 > description.1, "the control goes below the description");
        let (heading, _, off) = measure(450.0);
        assert!(off.0 < heading.1, "the control stays beside the words in a wider card");
    }

    #[test]
    fn a_switch_turns_over_on_a_click_anywhere_on_its_row_and_says_what_it_is() {
        let t = crate::theme::Theme::DEFAULT.tokens();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut on = false;
        let mut rect = egui::Rect::NOTHING;
        let frame = |events: Vec<egui::Event>, on: &mut bool, rect: &mut egui::Rect| {
            let input =
                egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                card(ui, "Pen and touch", &t, |rows| {
                    *rect = rows.switch(on, "Erase ink with a scratch-out gesture", Some("A quick zigzag rubs ink out."), false).rect;
                });
            });
            out.textures_delta.clear();
            out
        };
        frame(Vec::new(), &mut on, &mut rect);
        // On the words, far from the track.
        let at = egui::pos2(rect.min.x + 40.0, rect.center().y);
        let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(vec![egui::Event::PointerMoved(at), press(true)], &mut on, &mut rect);
        let out = frame(vec![press(false)], &mut on, &mut rect);
        assert!(on, "a click on the words turned it on");
        let update = out.platform_output.accesskit_update.expect("accesskit");
        let node = update
            .nodes
            .iter()
            .map(|(_, n)| n)
            .find(|n| n.label() == Some("Erase ink with a scratch-out gesture"))
            .expect("the switch is named by its label");
        assert_eq!(node.role(), egui::accesskit::Role::CheckBox);
        assert_eq!(node.toggled(), Some(egui::accesskit::Toggled::True));
    }
}
