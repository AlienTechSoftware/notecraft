//! Preferences for how the app displays and inserts dates and times.

use notecraft_formats::Block;
use notecraft_model::time::{FORMAT_EXAMPLE, Stamp, StampFormats, parse_stamp};

/// Make a current local stamp through the same clock as automatically generated page stamps.
pub fn at(formats: &StampFormats, iso: &str, date: bool, time: bool) -> String {
    if let Some(stamp) = notecraft_model::time::long_from_iso(iso).as_deref().and_then(parse_stamp) {
        return formats.display(Stamp { date: stamp.date.filter(|_| date), time: stamp.time.filter(|_| time) });
    }
    // The ribbon preview and insertion use this same fallback.
    iso.to_owned()
}

fn display_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("date-time-formats", ctx.viewport_id()))
}

pub fn set_display(ctx: &egui::Context, formats: &StampFormats) {
    let id = display_id(ctx);
    ctx.data_mut(|data| data.insert_temp(id, formats.clone()));
}

pub fn current(ctx: &egui::Context) -> StampFormats {
    let id = display_id(ctx);
    ctx.data(|data| data.get_temp(id)).unwrap_or_default()
}

/// Apply a display preference to a readable header without modifying its stored block.
pub fn display_block(ctx: &egui::Context, block: &Block) -> Option<Block> {
    let formats = current(ctx);
    if formats == StampFormats::default() {
        return None;
    }
    let Block::Paragraph(spans, emoji) = block else { return None };
    let mut span = spans.first()?.clone();
    let words: String = spans.iter().map(|span| span.text.as_str()).collect();
    span.text = formats.display(parse_stamp(&words)?);
    Some(Block::Paragraph(vec![span], emoji.clone()))
}

fn draft_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("date-time-format-draft", ctx.viewport_id()))
}

pub fn discard_draft(ctx: &egui::Context) {
    let id = draft_id(ctx);
    ctx.data_mut(|data| data.remove::<StampFormats>(id));
}

pub fn options(ui: &mut egui::Ui, saved: &StampFormats, t: &crate::theme::Tokens) -> Option<StampFormats> {
    let id = draft_id(ui.ctx());
    let mut draft = ui.data(|data| data.get_temp::<StampFormats>(id)).unwrap_or_else(|| saved.clone());
    let mut field = |text: &mut String, label: &str, hint: &str| {
        let caption = ui.add(egui::Label::new(label).sense(egui::Sense::click()));
        let response = ui.add(egui::TextEdit::singleline(text).char_limit(96).hint_text(hint));
        if caption.clicked() {
            response.request_focus();
        }
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(label));
    };
    field(&mut draft.date, crate::tl_id!("ui.date_format"), "%Y-%m-%d");
    field(&mut draft.time, crate::tl_id!("ui.time_format"), "%H:%M");
    ui.label(egui::RichText::new(crate::tl_id!("ui.date_time_format_hint")).small().color(t.muted));
    let valid = draft.is_valid();
    if valid {
        ui.label(draft.display(FORMAT_EXAMPLE));
    } else {
        ui.label(egui::RichText::new(crate::tl_id!("ui.date_time_format_invalid")).color(t.warn));
    }
    let save = ui.add_enabled(valid && draft != *saved, egui::Button::new(crate::tl_id!("ui.date_time_format_save"))).clicked();
    ui.data_mut(|data| data.insert_temp(id, draft.clone()));
    save.then_some(draft)
}
