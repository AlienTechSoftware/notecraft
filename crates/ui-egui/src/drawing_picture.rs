//! A diagram's drawing as a picture, for the clipboard, so a paste into a program that takes
//! pictures but not SVG still gets the drawing.

use crate::clipboard::RawPicture;
use resvg::{tiny_skia, usvg};

/// How many pixels each way a drawing is made, per unit of its size: twice, so it stays sharp when
/// it is pasted on a screen with a high scale.
const SCALE: f32 = 2.0;

/// The most a side may be, so a very large drawing is still a picture a program can take.
const MAX_SIDE: f32 = 4096.0;

/// The drawing `svg` as a picture, unmultiplied RGBA. The words in a drawing are outlines already
/// (see the diagram view), so no fonts are read here. `None` when the bytes are not an SVG drawing,
/// or the drawing has no size.
pub fn rasterize(svg: &[u8]) -> Option<RawPicture> {
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let (w, h) = (size.width(), size.height());
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let scale = SCALE.min(MAX_SIDE / w.max(h));
    let width = (w * scale).ceil() as u32;
    let height = (h * scale).ceil() as u32;
    let mut pixmap = tiny_skia::Pixmap::new(width, height)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Some(RawPicture { rgba: unpremultiply(pixmap.data()), width, height })
}

/// Turns premultiplied colour back into plain colour, which is what a picture format stores.
fn unpremultiply(premultiplied: &[u8]) -> Vec<u8> {
    let mut out = premultiplied.to_vec();
    let (pixels, _) = out.as_chunks_mut::<4>();
    for px in pixels {
        let alpha = u32::from(px[3]);
        if alpha == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if alpha < 255 {
            px[0] = unmultiply(px[0], alpha);
            px[1] = unmultiply(px[1], alpha);
            px[2] = unmultiply(px[2], alpha);
        }
    }
    out
}

fn unmultiply(channel: u8, alpha: u32) -> u8 {
    ((u32::from(channel) * 255 + alpha / 2) / alpha).min(255) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_is_a_picture_twice_its_size_with_its_colours() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="20" viewBox="0 0 10 20"><rect width="10" height="20" fill="#ff0000"/></svg>"##;
        let picture = rasterize(svg).expect("the drawing is a picture");
        assert_eq!((picture.width, picture.height), (20, 40), "drawn at two times its size");
        let centre = ((20 * 20 + 10) * 4) as usize;
        assert_eq!(&picture.rgba[centre..centre + 4], &[255, 0, 0, 255], "the fill is opaque red");
    }

    #[test]
    fn what_is_not_a_drawing_is_no_picture() {
        assert!(rasterize(b"this is not svg").is_none());
    }
}
