//! Home > Font Colour and Text Highlight Colour (issue #260).
//!
//! A span keeps the exact colour chosen, `#rrggbb`, in both page formats. What is drawn is
//! kept readable on every theme: a text colour too close to the page is moved towards the
//! theme's text colour until it can be read, and a highlight is laid over the page rather
//! than painted at full strength, so dark-theme text stays legible on a yellow mark. The
//! file is never changed by this; only the drawing is.

use crate::theme::Tokens;
use egui::Color32;

/// Office's theme base colours, in the order OneNote's Theme Colors row lists them (issue #603 follow-up).
pub const THEME_BASES: [&str; 10] = ["#FFFFFF", "#000000", "#E7E6E6", "#44546A", "#5B9BD5", "#ED7D31", "#A5A5A5", "#FFC000", "#4472C4", "#70AD47"];

/// The Theme Colors grid: the base row, then five tints of each base, lightest first, as OneNote
/// draws it (80%, 60%, 40% lighter; 25%, 50% darker). Returned as rows of #rrggbb.
pub fn theme_colour_grid() -> Vec<Vec<String>> {
    // Lightness steps: (multiplier, offset), applied to the base's HSL lightness.
    const STEPS: [(f32, f32); 5] = [(0.2, 0.8), (0.4, 0.6), (0.6, 0.4), (0.75, 0.0), (0.5, 0.0)];
    let mut rows = vec![THEME_BASES.iter().map(|hex| (*hex).to_owned()).collect::<Vec<String>>()];
    for (mul, off) in STEPS {
        rows.push(
            THEME_BASES
                .iter()
                .map(|hex| {
                    let (h, s, l) = rgb_to_hsl(parse(hex).unwrap_or(egui::Color32::BLACK));
                    let tinted = if off > 0.0 { l * mul + off } else { l * mul };
                    hsl_to_hex(h, s, tinted)
                })
                .collect(),
        );
    }
    rows
}

fn rgb_to_hsl(c: egui::Color32) -> (f32, f32, f32) {
    let (r, g, b) = (c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    if (max - min).abs() < f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if (max - r).abs() < f32::EPSILON {
        (g - b) / d + if g < b { 6.0 } else { 0.0 }
    } else if (max - g).abs() < f32::EPSILON {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h / 6.0, s, l)
}

fn hsl_to_hex(h: f32, s: f32, l: f32) -> String {
    let (r, g, b) = if s.abs() < f32::EPSILON {
        (l, l, l)
    } else {
        let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
        let p = 2.0 * l - q;
        let hue = |mut t: f32| {
            if t < 0.0 {
                t += 1.0;
            }
            if t > 1.0 {
                t -= 1.0;
            }
            if t < 1.0 / 6.0 {
                p + (q - p) * 6.0 * t
            } else if t < 0.5 {
                q
            } else if t < 2.0 / 3.0 {
                p + (q - p) * (2.0 / 3.0 - t) * 6.0
            } else {
                p
            }
        };
        (hue(h + 1.0 / 3.0), hue(h), hue(h - 1.0 / 3.0))
    };
    format!("#{:02X}{:02X}{:02X}", (r * 255.0).round() as u8, (g * 255.0).round() as u8, (b * 255.0).round() as u8)
}
/// The text colours offered, as OneNote's Standard Colors row has them, Black first (issue #603): name and value.
pub fn font_colours() -> [(&'static str, &'static str); 11] {
    [
        (crate::tl_id!("ui.colour_black"), "#000000"),
        (crate::tl_id!("ui.colour_dark_red"), "#c00000"),
        (crate::tl_id!("ui.colour_red"), "#ff0000"),
        (crate::tl_id!("ui.colour_orange"), "#ffc000"),
        (crate::tl_id!("ui.colour_yellow"), "#ffff00"),
        (crate::tl_id!("ui.colour_light_green"), "#92d050"),
        (crate::tl_id!("ui.colour_green"), "#00b050"),
        (crate::tl_id!("ui.colour_light_blue"), "#00b0f0"),
        (crate::tl_id!("ui.colour_blue"), "#0070c0"),
        (crate::tl_id!("ui.colour_dark_blue"), "#002060"),
        (crate::tl_id!("ui.colour_purple"), "#7030a0"),
    ]
}

/// The highlight colours offered, as OneNote's highlighter has them.
pub fn highlights() -> [(&'static str, &'static str); 16] {
    // Word's highlight colours, in its order (Highlight::ALL in Wordcraft's doc crate, without No Color).
    [
        (crate::tl_id!("ui.colour_yellow"), "#ffff00"),
        (crate::tl_id!("ui.colour_bright_green"), "#00ff00"),
        (crate::tl_id!("ui.colour_turquoise"), "#00ffff"),
        (crate::tl_id!("ui.colour_pink"), "#ff00ff"),
        (crate::tl_id!("ui.colour_blue"), "#0000ff"),
        (crate::tl_id!("ui.colour_red"), "#ff0000"),
        (crate::tl_id!("ui.colour_dark_blue"), "#000080"),
        (crate::tl_id!("ui.colour_teal"), "#008080"),
        (crate::tl_id!("ui.colour_green"), "#008000"),
        (crate::tl_id!("ui.colour_violet"), "#800080"),
        (crate::tl_id!("ui.colour_dark_red"), "#800000"),
        (crate::tl_id!("ui.colour_dark_yellow"), "#808000"),
        (crate::tl_id!("ui.colour_gray50"), "#808080"),
        (crate::tl_id!("ui.colour_gray25"), "#c0c0c0"),
        (crate::tl_id!("ui.colour_black"), "#000000"),
        (crate::tl_id!("ui.colour_white"), "#ffffff"),
    ]
}

/// A `#rrggbb` value as a colour.
pub fn parse(hex: &str) -> Option<Color32> {
    let hex = notecraft_formats::markdown::css_colour(hex)?;
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).ok()?;
    #[allow(clippy::cast_possible_truncation)]
    Some(Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

/// The colour text of `hex` is drawn in on `page`: the chosen colour, or, when it would be too
/// faint to read there, the nearest blend towards `text` that can be read (contrast 3:1).
pub fn shown_text(hex: &str, page: Color32, text: Color32) -> Option<Color32> {
    let chosen = parse(hex)?;
    if crate::theme::contrast(chosen, page) >= 3.0 {
        return Some(chosen);
    }
    for step in 1..=10 {
        #[allow(clippy::cast_precision_loss)]
        let blended = crate::theme::mix(chosen, text, step as f32 / 10.0);
        if crate::theme::contrast(blended, page) >= 3.0 {
            return Some(blended);
        }
    }
    Some(text)
}

/// The colour a highlight of `hex` is drawn in behind text on this theme.
pub fn shown_highlight(hex: &str, t: &Tokens) -> Option<Color32> {
    let chosen = parse(hex)?;
    let dark = crate::theme::luminance(t.editor) < 0.3;
    // Light pages take the mark nearly as it is; dark ones a softer wash, so the light text
    // on them stays readable.
    Some(crate::theme::mix(t.editor, chosen, if dark { 0.45 } else { 0.85 }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_read_and_kept_readable_on_any_page() {
        assert_eq!(parse("#c00000"), Some(Color32::from_rgb(0xc0, 0, 0)));
        assert_eq!(parse("red"), None);
        let (white, black) = (Color32::WHITE, Color32::BLACK);
        assert_eq!(shown_text("#c00000", white, black), parse("#c00000"), "dark red reads on white as it is");
        let on_dark = shown_text("#002060", Color32::from_rgb(30, 30, 30), Color32::from_rgb(230, 230, 230)).expect("colour");
        assert!(crate::theme::contrast(on_dark, Color32::from_rgb(30, 30, 30)) >= 3.0, "dark blue is lifted on a dark page");
        assert!(shown_text("#ffff00", white, black).is_some_and(|c| crate::theme::contrast(c, white) >= 3.0), "yellow text is darkened on white");
    }

    /// Issue #603: the Font Colour picker offers Black, so text can be made black.
    #[test]
    fn the_font_colour_palette_offers_black() {
        assert!(font_colours().iter().any(|(_, hex)| parse(hex) == Some(Color32::BLACK)), "Black is in the Font Colour palette");
    }
    #[test]
    fn every_offered_colour_is_a_plain_value_with_a_name() {
        for (name, hex) in font_colours().iter().chain(highlights().iter()) {
            assert!(parse(hex).is_some(), "{hex}");
            assert!(!name.is_empty() && !name.starts_with("ui."), "{name} has words in the catalog");
        }
    }
}
