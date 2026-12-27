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

/// The Automatic row of the interface language lists. It names the language Automatic uses on
/// this computer (issue #1240).
pub fn automatic_language_row(ui: &Ui) -> String {
    let system = crate::i18n::system_language();
    let name = readable_name(ui, &system.code, &system.name);
    crate::i18n::format_message_id("ui.proofing_automatic_is", &[("language", name)])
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

    /// Issue #1240: the Automatic row says which language it stands for, also while another
    /// language is chosen.
    #[test]
    fn the_automatic_row_names_the_system_language() {
        // What Automatic picks on this computer, found the way the app applies it.
        crate::i18n::set_current(crate::i18n::AUTO);
        let code = crate::i18n::current_code();
        let name = crate::i18n::available_languages().into_iter().find(|language| language.code == code).expect("offered").name;
        // Another language is chosen, so the row must not just name the current one.
        crate::i18n::set_current(if code == "de" { "fr" } else { "de" });
        let _harness = egui_kittest::Harness::new_ui(|ui| {
            let row = automatic_language_row(ui);
            assert!(row.contains(readable_name(ui, &code, &name)), "{row}");
        });
        crate::i18n::set_current("en");
    }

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
