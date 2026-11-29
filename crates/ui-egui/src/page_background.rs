//! Page backgrounds: a small picture drawn on a page behind the words. The page file names the
//! picture (`leaves`, `cats` and so on). A name ending in `-margin` draws the picture as a strip
//! down the page's margin (the left edge, or the right in a right-to-left layout); any other name
//! repeats it across the whole page. Pictures are bundled with the app.

use egui::{Rect, Ui, UiBuilder, pos2, vec2};

/// The side of one tile across the whole page, in points.
pub const TILE: f32 = 120.0;
/// The width of the margin strip, in points.
pub const MARGIN_W: f32 = 56.0;

/// The bundled picture a name refers to, with the key its image is cached under. `None` for a
/// name the app does not have, so an unknown picture draws nothing rather than failing.
fn picture(name: &str) -> Option<(&'static str, &'static [u8])> {
    Some(match name {
        "leaves" => ("leaves", include_bytes!("../assets/page-backgrounds/leaves.svg")),
        "butterflies" => ("butterflies", include_bytes!("../assets/page-backgrounds/butterflies.svg")),
        "cats" => ("cats", include_bytes!("../assets/page-backgrounds/cats.svg")),
        "dogs" => ("dogs", include_bytes!("../assets/page-backgrounds/dogs.svg")),
        "bows" => ("bows", include_bytes!("../assets/page-backgrounds/bows.svg")),
        _ => return None,
    })
}

/// How a picture name is drawn: which picture, and whether it is the margin strip.
pub fn placement(name: &str) -> Option<(&str, bool)> {
    match name.strip_suffix("-margin") {
        Some(base) => Some((base, true)),
        None => Some((name, false)),
    }
}

/// Draws the picture `name` on the page area `area`: as a margin strip on the page's start edge
/// when the name says so, otherwise repeated across the whole area. Clipped to `area`.
pub fn paint(ui: &mut Ui, area: Rect, name: &str, rtl: bool) {
    paint_scaled(ui, area, name, rtl, 1.0);
}

/// [`paint`] with every size multiplied by `scale`, for a thumbnail of a page.
pub fn paint_scaled(ui: &mut Ui, area: Rect, name: &str, rtl: bool, scale: f32) {
    let Some((base, margin)) = placement(name) else { return };
    let Some((key, bytes)) = picture(base) else { return };
    if margin {
        let width = MARGIN_W * scale;
        let column = if rtl {
            Rect::from_min_max(pos2(area.right() - width, area.top()), pos2(area.right(), area.bottom()))
        } else {
            Rect::from_min_max(pos2(area.left(), area.top()), pos2(area.left() + width, area.bottom()))
        };
        tile(ui, column, key, bytes, width, true);
    } else {
        tile(ui, area, key, bytes, TILE * scale, false);
    }
}

/// Repeats one picture across `area` at `side` points a tile, clipped to `area`. A margin strip
/// repeats down the column only; a page is covered in both directions.
fn tile(ui: &mut Ui, area: Rect, key: &'static str, bytes: &'static [u8], side: f32, down_only: bool) {
    ui.scope_builder(UiBuilder::new().id_salt(("page-background", key, down_only)).max_rect(area), |ui| {
        ui.set_clip_rect(area);
        let mut y = area.top();
        while y < area.bottom() {
            let mut x = area.left();
            loop {
                let tile = Rect::from_min_size(pos2(x, y), vec2(side, side));
                egui::Image::from_bytes(format!("bytes://notecraft-page-background/{key}.svg"), bytes)
                    .fit_to_exact_size(vec2(side, side))
                    .paint_at(ui, tile);
                x += side;
                if down_only || x >= area.right() {
                    break;
                }
            }
            y += side;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_a_template_names_is_bundled() {
        for name in ["leaves", "butterflies", "cats", "dogs", "bows"] {
            let (_, bytes) = picture(name).expect("picture");
            assert!(String::from_utf8_lossy(bytes).contains("<svg"), "{name} is an SVG");
        }
    }

    #[test]
    fn an_unknown_picture_has_no_tiles() {
        assert!(picture("not-a-picture").is_none());
        assert!(placement("not-a-picture-margin").is_some_and(|(base, margin)| base == "not-a-picture" && margin));
    }

    #[test]
    fn a_margin_name_says_margin_and_a_plain_name_does_not() {
        assert_eq!(placement("cats-margin"), Some(("cats", true)));
        assert_eq!(placement("dogs"), Some(("dogs", false)));
    }
}
