//! Page backgrounds: a picture drawn on a page behind the words. The page file names the
//! picture. A bundled name (`leaves`, `cats` and so on) draws one of the pictures the app ships;
//! a name ending in `-margin` draws it as a strip down the page's margin (the left edge, or the
//! right in a right-to-left layout); any other name repeats it across the whole page. A picture
//! the user chose (`assets/<file>`) is read by the page and repeats across it.

use egui::load::Bytes;
use egui::{Rect, Ui, UiBuilder, Vec2, pos2, vec2};

/// The side of one tile across the whole page, in points.
pub const TILE: f32 = 120.0;
/// The width of the margin strip, in points.
pub const MARGIN_W: f32 = 56.0;

/// The bundled picture a name refers to, with the key its image is cached under. `None` for a
/// name the app does not have, so an unknown picture draws nothing rather than failing.
fn picture(name: &str) -> Option<(&'static str, &'static [u8])> {
    Some(match name {
        "leaves" => ("leaves", include_bytes!(concat!(env!("NOTECRAFT_ASSETS"), "/shared/page-backgrounds/leaves.svg"))),
        "butterflies" => ("butterflies", include_bytes!(concat!(env!("NOTECRAFT_ASSETS"), "/shared/page-backgrounds/butterflies.svg"))),
        "cats" => ("cats", include_bytes!(concat!(env!("NOTECRAFT_ASSETS"), "/shared/page-backgrounds/cats.svg"))),
        "dogs" => ("dogs", include_bytes!(concat!(env!("NOTECRAFT_ASSETS"), "/shared/page-backgrounds/dogs.svg"))),
        "bows" => ("bows", include_bytes!(concat!(env!("NOTECRAFT_ASSETS"), "/shared/page-backgrounds/bows.svg"))),
        "arabesque" => ("arabesque", include_bytes!(concat!(env!("NOTECRAFT_ASSETS"), "/shared/page-backgrounds/arabesque.svg"))),
        "arabesque-edge" => ("arabesque-edge", include_bytes!(concat!(env!("NOTECRAFT_ASSETS"), "/shared/page-backgrounds/arabesque-edge.svg"))),
        _ => return None,
    })
}

/// Where a picture is drawn on the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// Repeated across the whole page.
    Tiled,
    /// A strip down the left edge (`-margin-ltr`).
    Left,
    /// A strip down the right edge (`-margin-rtl`).
    Right,
    /// A strip down the page's start edge: left, or right in a right-to-left layout (`-margin`).
    Start,
}

/// How a picture name is drawn: which picture, and on which edge.
pub fn placement(name: &str) -> Option<(&str, Edge)> {
    if let Some(base) = name.strip_suffix("-margin-ltr") {
        Some((base, Edge::Left))
    } else if let Some(base) = name.strip_suffix("-margin-rtl") {
        Some((base, Edge::Right))
    } else if let Some(base) = name.strip_suffix("-margin") {
        Some((base, Edge::Start))
    } else {
        Some((name, Edge::Tiled))
    }
}

/// Draws the bundled picture `name` on the page area `area`: as a margin strip on the page's
/// start edge when the name says so, otherwise repeated across the whole area. Clipped to `area`.
pub fn paint(ui: &mut Ui, area: Rect, name: &str, rtl: bool, pan: Vec2) {
    paint_scaled_at(ui, area, name, rtl, 1.0, pan);
}

/// [`paint`] with every size multiplied by `scale`, for a thumbnail of a page (which does not
/// scroll, so it takes no pan).
pub fn paint_scaled(ui: &mut Ui, area: Rect, name: &str, rtl: bool, scale: f32) {
    paint_scaled_at(ui, area, name, rtl, scale, Vec2::ZERO);
}

fn paint_scaled_at(ui: &mut Ui, area: Rect, name: &str, rtl: bool, scale: f32, pan: Vec2) {
    let Some((base, edge)) = placement(name) else { return };
    let Some((key, bytes)) = picture(base) else { return };
    let right = match edge {
        Edge::Tiled => {
            tile(ui, area, key, Bytes::from(bytes), TILE * scale, false, pan);
            return;
        }
        Edge::Left => false,
        Edge::Right => true,
        Edge::Start => rtl,
    };
    let width = MARGIN_W * scale;
    let column = margin_column(area, width, right);
    tile(ui, column, key, Bytes::from(bytes), width, true, pan);
}

/// A picture the user chose for the page, repeated across the page. `key` is the picture's name
/// in the page (its path), which tells the image loader its file type.
pub fn paint_image(ui: &mut Ui, area: Rect, key: &str, bytes: Bytes, pan: Vec2) {
    tile(ui, area, key, bytes, TILE, false, pan);
}

fn margin_column(area: Rect, width: f32, rtl: bool) -> Rect {
    if rtl {
        Rect::from_min_max(pos2(area.right() - width, area.top()), pos2(area.right(), area.bottom()))
    } else {
        Rect::from_min_max(pos2(area.left(), area.top()), pos2(area.left() + width, area.bottom()))
    }
}

/// Repeats one picture across `area` at `side` points a tile, clipped to `area`. A margin strip
/// repeats down the column only; a page is covered in both directions.
fn tile(ui: &mut Ui, area: Rect, key: &str, bytes: Bytes, side: f32, down_only: bool, pan: Vec2) {
    let shown = area.intersect(ui.clip_rect());
    if !shown.is_positive() || !side.is_finite() || side <= 0.0 {
        return;
    }
    // Skip hidden rows and columns without moving the pattern's origin.
    let first_x = if down_only { area.left() } else { first_visible_tile(shown.left(), area.left(), pan.x, side) };
    let first_y = first_visible_tile(shown.top(), area.top(), pan.y, side);
    // egui picks the image loader from the extension, so a bundled SVG needs `.svg` on its URI
    // (without it every tile shows the missing-image mark). A picture the user chose keeps its
    // own file name, which already has one.
    let uri =
        if key.contains('.') { format!("bytes://notecraft-page-background/{key}") } else { format!("bytes://notecraft-page-background/{key}.svg") };
    ui.scope_builder(UiBuilder::new().id_salt(("page-background", key, down_only)).max_rect(area), |ui| {
        ui.set_clip_rect(shown);
        let mut y = first_y;
        while y < shown.bottom() {
            let mut x = first_x;
            while x < shown.right() {
                let cell = Rect::from_min_size(pos2(x, y), vec2(side, side));
                egui::Image::from_bytes(uri.clone(), bytes.clone()).fit_to_exact_size(vec2(side, side)).paint_at(ui, cell);
                if down_only {
                    break;
                }
                x += side;
            }
            y += side;
        }
    });
}

/// The tile overlapping the visible edge, on the grid fixed to the page and pan.
fn first_visible_tile(edge: f32, origin: f32, pan: f32, side: f32) -> f32 {
    let phase = origin + pan.rem_euclid(side);
    phase + ((edge - phase) / side).floor() * side
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deep_clip_skips_hidden_tiles_without_resetting_the_pan_phase() {
        for side in [TILE, MARGIN_W, TILE * 0.5] {
            for pan in [-17.0_f32, 0.0, 23.0] {
                let origin = -30_000.0;
                let phase = origin + pan.rem_euclid(side);
                for edge in [0.0, 37.0, 211.0] {
                    let tile = first_visible_tile(edge, origin, pan, side);
                    assert!(tile <= edge && edge < tile + side, "{tile} covers {edge}");
                    assert_eq!((tile - phase).rem_euclid(side), 0.0);
                }
            }
        }
    }

    #[test]
    fn every_bundled_picture_is_an_svg() {
        for name in ["leaves", "butterflies", "cats", "dogs", "bows"] {
            let (_, bytes) = picture(name).expect("picture");
            assert!(String::from_utf8_lossy(bytes).contains("<svg"), "{name} is an SVG");
        }
    }

    #[test]
    fn an_unknown_picture_has_no_tiles() {
        assert!(picture("not-a-picture").is_none());
    }

    #[test]
    fn each_margin_name_says_its_edge() {
        assert_eq!(placement("cats-margin-ltr"), Some(("cats", Edge::Left)));
        assert_eq!(placement("cats-margin-rtl"), Some(("cats", Edge::Right)));
        assert_eq!(placement("cats-margin"), Some(("cats", Edge::Start)));
        assert_eq!(placement("dogs"), Some(("dogs", Edge::Tiled)));
    }
}
