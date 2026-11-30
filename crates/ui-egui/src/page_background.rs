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
        "leaves" => ("leaves", include_bytes!("../assets/page-backgrounds/leaves.svg")),
        "butterflies" => ("butterflies", include_bytes!("../assets/page-backgrounds/butterflies.svg")),
        "cats" => ("cats", include_bytes!("../assets/page-backgrounds/cats.svg")),
        "dogs" => ("dogs", include_bytes!("../assets/page-backgrounds/dogs.svg")),
        "bows" => ("bows", include_bytes!("../assets/page-backgrounds/bows.svg")),
        "arabesque" => ("arabesque", include_bytes!("../assets/page-backgrounds/arabesque.svg")),
        "arabesque-edge" => ("arabesque-edge", include_bytes!("../assets/page-backgrounds/arabesque-edge.svg")),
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
    // egui picks the image loader from the extension, so a bundled SVG needs `.svg` on its URI
    // (without it every tile shows the missing-image mark). A picture the user chose keeps its
    // own file name, which already has one.
    let uri =
        if key.contains('.') { format!("bytes://notecraft-page-background/{key}") } else { format!("bytes://notecraft-page-background/{key}.svg") };
    ui.scope_builder(UiBuilder::new().id_salt(("page-background", key, down_only)).max_rect(area), |ui| {
        ui.set_clip_rect(area);
        // The tiles move with the page's words when the canvas is panned: the first tile starts
        // one tile above or to the left of the area, at the phase the pan puts it in.
        let mut y = area.top() + pan.y.rem_euclid(side) - side;
        while y < area.bottom() {
            let mut x = if down_only { area.left() } else { area.left() + pan.x.rem_euclid(side) - side };
            loop {
                let cell = Rect::from_min_size(pos2(x, y), vec2(side, side));
                egui::Image::from_bytes(uri.clone(), bytes.clone()).fit_to_exact_size(vec2(side, side)).paint_at(ui, cell);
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
