//! Page backgrounds: a small picture repeated across a page, behind the words. The page file
//! names the picture (`leaves`, `cats` and so on); this module draws it, from the pictures
//! bundled with the app, one tile after another over the page's area.

use egui::{Rect, Ui, UiBuilder, pos2, vec2};

/// The side of one tile, in points.
pub const TILE: f32 = 120.0;

/// The bundled picture a page file names, with the key its image is cached under. `None` for a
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

/// Repeats the picture `name` across `area`, clipped to it, so the tiles stay on the page.
pub fn paint(ui: &mut Ui, area: Rect, name: &str) {
    let Some((key, bytes)) = picture(name) else { return };
    ui.scope_builder(UiBuilder::new().id_salt("page-background").max_rect(area), |ui| {
        ui.set_clip_rect(area);
        let mut y = area.top();
        while y < area.bottom() {
            let mut x = area.left();
            while x < area.right() {
                let tile = Rect::from_min_size(pos2(x, y), vec2(TILE, TILE));
                egui::Image::from_bytes(format!("bytes://notecraft-page-background/{key}.svg"), bytes)
                    .fit_to_exact_size(vec2(TILE, TILE))
                    .paint_at(ui, tile);
                x += TILE;
            }
            y += TILE;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_a_template_names_is_bundled() {
        for name in ["leaves", "butterflies", "cats", "dogs", "bows"] {
            assert!(picture(name).is_some(), "{name} has a bundled picture");
            let (_, bytes) = picture(name).expect("picture");
            assert!(String::from_utf8_lossy(bytes).contains("<svg"), "{name} is an SVG");
        }
    }

    #[test]
    fn an_unknown_picture_has_no_tiles() {
        assert!(picture("not-a-picture").is_none());
    }
}
