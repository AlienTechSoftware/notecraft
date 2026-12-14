//! Small locale badges that show each language's ISO code (issue: language menu uses codes, not flags).
//! Drawn with the text font, so they do not depend on platform emoji or flag images.

use egui::{Align2, Color32, FontId, Rect, Sense, Ui, vec2};

/// The short code a locale is shown with: its ISO initials, with the pseudo-locales as AX and BX.
pub fn code_label(code: &str) -> String {
    match code.to_ascii_lowercase().as_str() {
        "en-xa" => "AX".to_owned(),
        "ar-xb" => "BX".to_owned(),
        other => other.chars().take(2).collect::<String>().to_ascii_uppercase(),
    }
}

/// A failed optional font download must leave an identifiable language.
#[cfg(target_arch = "wasm32")]
static NEEDS_CJK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(target_arch = "wasm32")]
pub fn needs_cjk() -> bool {
    NEEDS_CJK.load(std::sync::atomic::Ordering::Relaxed)
}

/// Use the native name as soon as the face is ready.
pub fn readable_name<'a>(ui: &Ui, code: &'a str, name: &'a str) -> &'a str {
    if ui.ctx().fonts_mut(|fonts| fonts.has_glyphs(&FontId::proportional(14.0), name)) {
        name
    } else {
        #[cfg(target_arch = "wasm32")]
        if matches!(code, "zh" | "ja" | "ko") {
            NEEDS_CJK.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        code
    }
}

/// Draws the locale's code badge in a 20 by 14 point slot.
pub fn paint(ui: &mut Ui, code: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(20.0, 14.0), Sense::hover());
    paint_at(ui, rect, code);
}

pub fn paint_at(ui: &Ui, rect: Rect, code: &str) {
    let p = ui.painter();
    // A dark chip with white letters reads on the purple menus and on light pages alike.
    p.rect_filled(rect.expand2(vec2(1.0, 0.0)), 3.0, Color32::from_rgb(0x3a, 0x3a, 0x3a));
    p.text(rect.center(), Align2::CENTER_CENTER, code_label(code), FontId::new(11.0, egui::FontFamily::Proportional), Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_locale_shows_its_iso_code_and_the_pseudo_locales_show_ax_and_bx() {
        for (code, expected) in [
            ("ar", "AR"),
            ("de", "DE"),
            ("en", "EN"),
            ("es", "ES"),
            ("fa", "FA"),
            ("fr", "FR"),
            ("he", "HE"),
            ("hi", "HI"),
            ("it", "IT"),
            ("ja", "JA"),
            ("ko", "KO"),
            ("pl", "PL"),
            ("pt-BR", "PT"),
            ("ru", "RU"),
            ("tr", "TR"),
            ("ur", "UR"),
            ("zh", "ZH"),
            ("en-XA", "AX"),
            ("ar-XB", "BX"),
        ] {
            assert_eq!(code_label(code), expected, "{code}");
        }
    }

    #[test]
    fn a_locale_badge_paints_its_code_text() {
        for (code, expected) in [("ja", "JA"), ("en-XA", "AX")] {
            let ctx = egui::Context::default();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ctx| {
                crate::fonts::install_once(ctx);
                egui::CentralPanel::default().show(ctx, |ui| paint(ui, code));
            });
            let painted: Vec<String> = output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) => Some(text.galley.text().to_string()),
                    _ => None,
                })
                .collect();
            output.textures_delta.clear();
            assert_eq!(painted, vec![expected.to_string()], "{code} paints its code");
        }
    }
}
