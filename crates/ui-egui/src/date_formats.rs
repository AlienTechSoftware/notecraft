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
    let Block::Paragraph(spans, emoji) = block else { return None };
    // A custom pattern can reorder fields and replace their punctuation. Only substitute
    // a single text run: keep the original when it has distinct styles, links or images.
    let [span] = spans.as_slice() else { return None };
    if span.link.is_some() || span.image.is_some() {
        return None;
    }
    let mut span = span.clone();
    let original = span.text.clone();
    let locale = crate::i18n::current_code();
    span.text = formats.display_for(parse_stamp(&span.text)?, &locale);
    if span.text == original {
        return None;
    }
    Some(Block::Paragraph(vec![span], emoji.clone()))
}

fn draft_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("date-time-format-draft", ctx.viewport_id()))
}

fn save_error_id(ctx: &egui::Context) -> egui::Id {
    egui::Id::new(("date-time-format-save-error", ctx.viewport_id()))
}

pub fn set_save_error(ctx: &egui::Context, error: Option<String>) {
    let id = save_error_id(ctx);
    ctx.data_mut(|data| match error {
        Some(error) => {
            data.insert_temp(id, error);
        }
        None => data.remove::<String>(id),
    });
}

pub fn discard_draft(ctx: &egui::Context) {
    let id = draft_id(ctx);
    ctx.data_mut(|data| data.remove::<StampFormats>(id));
    set_save_error(ctx, None);
}

/// A change through the control channel replaces an untouched Options draft, but
/// must not erase anything the user is still entering.
pub fn saved_formats_changed(ctx: &egui::Context, before: &StampFormats, after: &StampFormats) {
    let id = draft_id(ctx);
    ctx.data_mut(|data| {
        if data.get_temp::<StampFormats>(id).as_ref() == Some(before) {
            data.insert_temp(id, after.clone());
        }
    });
    set_display(ctx, after);
    set_save_error(ctx, None);
}

// When Android's keyboard shortens the window, the focused field can fall below the
// new scroll viewport. Follow it on that transition only, not on ordinary user scrolls.
fn field_needs_reveal(focused: bool, previous_bottom: Option<f32>, viewport: egui::Rect, field: egui::Rect) -> bool {
    focused
        && previous_bottom.is_some_and(|previous| viewport.bottom() < previous - 1.0)
        && viewport.height() >= field.height()
        && field.bottom() > viewport.bottom()
}

pub fn options(ui: &mut egui::Ui, saved: &StampFormats, t: &crate::theme::Tokens) -> Option<StampFormats> {
    let id = draft_id(ui.ctx());
    let mut draft = ui.data(|data| data.get_temp::<StampFormats>(id)).unwrap_or_else(|| saved.clone());
    ui.horizontal_wrapped(|ui| {
        for (date, time) in [("%Y-%m-%d", "%H:%M"), ("%d/%m/%Y", "%H:%M"), ("%m/%d/%Y", "%I:%M %p")] {
            // A preset sets the two patterns and keeps what goes between them.
            let preset = StampFormats { date: date.into(), time: time.into(), between: draft.between.clone() };
            if ui.selectable_label(draft == preset, preset.display(FORMAT_EXAMPLE)).clicked() {
                draft = preset;
            }
        }
    });
    let mut field = |text: &mut String, label: &str, hint: &str| {
        let caption = ui.add(egui::Label::new(label).sense(egui::Sense::click()));
        let response = ui.add(egui::TextEdit::singleline(text).char_limit(96).hint_text(hint));
        if caption.clicked() {
            response.request_focus();
        }
        if cfg!(target_os = "android") {
            let viewport = ui.clip_rect();
            let reveal_id = response.id.with("date-format-viewport-bottom");
            let previous_bottom = ui.data_mut(|data| {
                let previous = data.get_temp::<f32>(reveal_id);
                data.insert_temp(reveal_id, viewport.bottom());
                previous
            });
            if field_needs_reveal(response.has_focus(), previous_bottom, viewport, response.rect) {
                response.scroll_to_me(Some(egui::Align::Center));
            }
        }
        ui.ctx().accesskit_node_builder(response.id, |node| node.set_label(label));
    };
    field(&mut draft.date, crate::tl_id!("ui.date_format"), "%Y-%m-%d");
    field(&mut draft.time, crate::tl_id!("ui.time_format"), "%H:%M");
    field(&mut draft.between, crate::tl_id!("ui.between_the_date_and_the_time"), ", ");
    ui.label(egui::RichText::new(crate::tl_id!("ui.date_time_format_hint")).small().color(t.muted));
    ui.label(egui::RichText::new(crate::tl_id!("ui.date_time_format_hint_bare")).small().color(t.muted));
    let valid = draft.is_valid();
    if valid {
        ui.label(draft.display(FORMAT_EXAMPLE));
    } else {
        ui.label(egui::RichText::new(crate::tl_id!("ui.date_time_format_invalid")).color(t.warn));
    }
    let error_id = save_error_id(ui.ctx());
    if let Some(error) = ui.data(|data| data.get_temp::<String>(error_id)) {
        ui.label(egui::RichText::new(error).color(t.warn));
    }
    let save = ui.add_enabled(valid && draft != *saved, egui::Button::new(crate::tl_id!("ui.date_time_format_save"))).clicked();
    ui.data_mut(|data| data.insert_temp(id, draft.clone()));
    save.then_some(draft)
}

#[cfg(test)]
#[test]
fn custom_stamp_display_reformats_a_plain_span_but_leaves_mixed_styles_alone() {
    use notecraft_formats::Span;
    let ctx = egui::Context::default();
    set_display(&ctx, &StampFormats { date: "%Y".into(), time: "%H.%M".into(), ..Default::default() });
    let plain = Block::Paragraph(vec![Span { text: "Saturday, 3 February 2001, 17:08".into(), ..Default::default() }], vec![]);
    let mixed = Block::Paragraph(
        vec![
            Span { text: "Saturday, 3 February 2001".into(), italic: true, ..Default::default() },
            Span { text: ", 17:08".into(), ..Default::default() },
        ],
        vec![],
    );
    assert_eq!(display_block(&ctx, &plain), Some(Block::Paragraph(vec![Span { text: "2001, 17.08".into(), ..Default::default() }], vec![])));
    assert_eq!(display_block(&ctx, &mixed), None, "keep both original text styles");
}

#[cfg(test)]
#[test]
fn a_shorter_keyboard_viewport_reveals_only_the_obscured_focused_format_field() {
    let viewport = egui::Rect::from_min_max(egui::pos2(0.0, 50.0), egui::pos2(320.0, 381.0));
    let field = egui::Rect::from_min_size(egui::pos2(124.0, 466.0), egui::vec2(170.0, 20.0));
    assert!(field_needs_reveal(true, Some(615.0), viewport, field));
    assert!(!field_needs_reveal(false, Some(615.0), viewport, field));
    assert!(!field_needs_reveal(true, Some(381.0), viewport, field), "manual scrolling must not snap back");
    assert!(!field_needs_reveal(true, Some(615.0), viewport, field.translate(egui::vec2(0.0, -200.0))));
}

#[test]
fn brazilian_portuguese_display_localizes_an_existing_stamp_without_writing_it() {
    crate::i18n::set_current("pt-BR");
    let ctx = egui::Context::default();
    let original = "Friday, 11 December 2026, 10:00";
    let block = Block::Paragraph(vec![notecraft_formats::Span { text: original.into(), ..Default::default() }], vec![]);
    let displayed = display_block(&ctx, &block).expect("localized display block");
    let Block::Paragraph(displayed_spans, _) = displayed else { panic!("paragraph") };
    assert_eq!(displayed_spans[0].text, "sexta-feira, 11 de dezembro de 2026, 10:00");
    let Block::Paragraph(original_spans, _) = block else { panic!("paragraph") };
    assert_eq!(original_spans[0].text, original, "the saved block is unchanged");
}
