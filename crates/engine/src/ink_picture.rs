//! Ink drawn as a picture for the text recogniser to read: Draw > Ink to Text and Ink to Math
//! read the strokes picked up (issues #271, #272), and search reads a page's whole drawing (issue
//! #549). The recogniser is the one Copy Text from Picture uses, on this device, with the models
//! the person set up: nothing about the page leaves the computer.
//!
//! The strokes are drawn dark on white whatever their colour, so pale ink reads as well as black.
//! Highlighter strokes are left out: they lie over words rather than being words.

use notecraft_ink::{Stroke, Tool};

/// Picture pixels to a page point: handwriting a line high (about 20 points) is then about 40
/// pixels tall, which the recogniser reads well.
const SCALE: f32 = 2.0;

/// White round the strokes, in pixels, so a letter at the edge is not cut.
const MARGIN: f32 = 24.0;

/// The longest side of the picture, in pixels. A larger drawing is drawn smaller.
const LARGEST: f32 = 4000.0;

/// The thinnest line drawn, in pixels, so a hairline still shows.
const THINNEST: f32 = 2.0;

/// Writing drawn as a picture, with where it was on the page.
pub struct InkPicture {
    pub image: image::GrayImage,
    /// The page point at the picture's margin corner, and picture pixels to a page point.
    left: f32,
    top: f32,
    scale: f32,
}

impl InkPicture {
    /// Move out the image for OCR, keeping its coordinate mapping independently.
    pub fn into_parts(self) -> (image::GrayImage, impl Fn(f32, f32) -> (f32, f32)) {
        let Self { image, left, top, scale } = self;
        (image, move |x, y| to_page(x, y, left, top, scale))
    }
}

fn to_page(x: f32, y: f32, left: f32, top: f32, scale: f32) -> (f32, f32) {
    ((x - MARGIN) / scale + left, (y - MARGIN) / scale + top)
}

/// Whether a stroke is included in handwriting recognition.
pub fn is_writing(stroke: &Stroke) -> bool {
    stroke.tool != Tool::Highlighter && !stroke.dabs.is_empty()
}

fn writing(strokes: &[Stroke]) -> impl Iterator<Item = &Stroke> {
    strokes.iter().filter(|stroke| is_writing(stroke))
}

/// The box round the writing, in page points, with each stroke's width.
pub fn bounds(strokes: &[Stroke]) -> Option<[f32; 4]> {
    let mut b: Option<[f32; 4]> = None;
    for stroke in writing(strokes) {
        let half = stroke.width.max(0.0) / 2.0;
        for dab in &stroke.dabs {
            let [x0, y0, x1, y1] = b.get_or_insert([dab.x, dab.y, dab.x, dab.y]);
            *x0 = x0.min(dab.x - half);
            *y0 = y0.min(dab.y - half);
            *x1 = x1.max(dab.x + half);
            *y1 = y1.max(dab.y + half);
        }
    }
    b.filter(|b| b.iter().all(|v| v.is_finite()))
}

/// The writing among `strokes` drawn black on white, or `None` when there is no writing.
pub fn draw(strokes: &[Stroke]) -> Option<InkPicture> {
    let [x0, y0, x1, y1] = bounds(strokes)?;
    let (w, h) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
    let scale = SCALE.min((LARGEST - 2.0 * MARGIN) / w.max(h));
    let width = (w * scale + 2.0 * MARGIN).ceil() as u32;
    let height = (h * scale + 2.0 * MARGIN).ceil() as u32;
    let mut out = image::GrayImage::from_pixel(width, height, image::Luma([255]));
    let at = |x: f32, y: f32| ((x - x0) * scale + MARGIN, (y - y0) * scale + MARGIN);
    for stroke in writing(strokes) {
        let radius = |pressure: f32| (stroke.width * pressure.clamp(0.3, 1.0) * scale / 2.0).max(THINNEST / 2.0);
        let mut last: Option<(f32, f32, f32)> = None;
        for dab in &stroke.dabs {
            let (x, y) = at(dab.x, dab.y);
            let r = radius(dab.pressure);
            match last {
                // Disks every half pixel along the line between two readings, so it has no gaps.
                Some((lx, ly, lr)) => {
                    let steps = ((x - lx).hypot(y - ly) * 2.0).ceil().max(1.0) as usize;
                    for i in 1..=steps {
                        let f = i as f32 / steps as f32;
                        disk(&mut out, lx + (x - lx) * f, ly + (y - ly) * f, lr + (r - lr) * f);
                    }
                }
                None => disk(&mut out, x, y, r),
            }
            last = Some((x, y, r));
        }
    }
    Some(InkPicture { image: out, left: x0, top: y0, scale })
}

/// A filled black disk.
fn disk(out: &mut image::GrayImage, cx: f32, cy: f32, r: f32) {
    let (w, h) = (out.width() as i64, out.height() as i64);
    let (left, right) = (((cx - r).floor() as i64).max(0), ((cx + r).ceil() as i64).min(w - 1));
    let (top, bottom) = (((cy - r).floor() as i64).max(0), ((cy + r).ceil() as i64).min(h - 1));
    for y in top..=bottom {
        for x in left..=right {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            if dx * dx + dy * dy <= r * r {
                out.put_pixel(x as u32, y as u32, image::Luma([0]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_ink::{Dab, Rgb};

    fn line(tool: Tool, colour: Rgb, from: (f32, f32), to: (f32, f32)) -> Stroke {
        let mut stroke = Stroke::new(tool, colour, 3.0);
        stroke.dabs = vec![Dab::new(from.0, from.1, 1.0), Dab::new(to.0, to.1, 1.0)];
        stroke
    }

    #[test]
    fn writing_is_drawn_black_on_white_with_room_round_it() {
        // A pale blue stroke across, from (100, 50) to (140, 50) on the page.
        let strokes = vec![line(Tool::Pen, Rgb(180, 200, 255), (100.0, 50.0), (140.0, 50.0))];
        let picture = draw(&strokes).expect("a picture").image;
        // 40 points and the pen's 3 across, 3 down, at two pixels a point, with the margin both sides.
        assert_eq!((picture.width(), picture.height()), (86 + 48, 6 + 48));
        let middle = picture.height() / 2;
        assert_eq!(picture.get_pixel(picture.width() / 2, middle).0, [0], "the line is black, whatever its colour");
        assert_eq!(picture.get_pixel(10, middle).0, [255], "the margin is white");
        assert_eq!(picture.get_pixel(picture.width() / 2, 4).0, [255], "and so is the paper above the line");
    }

    #[test]
    fn a_point_of_the_picture_is_found_again_on_the_page() {
        let strokes = vec![line(Tool::Pen, Rgb::BLACK, (100.0, 50.0), (140.0, 50.0))];
        let picture = draw(&strokes).expect("a picture");
        // The picture's middle is the stroke's middle; its margin corner is the box's corner.
        let (image, to_page) = picture.into_parts();
        let (x, y) = to_page(image.width() as f32 / 2.0, image.height() as f32 / 2.0);
        assert!((x - 120.0).abs() < 0.5 && (y - 50.0).abs() < 0.5, "({x}, {y})");
        assert_eq!(to_page(MARGIN, MARGIN), (98.5, 48.5));
    }

    #[test]
    fn a_line_has_no_gaps_between_readings_far_apart() {
        let strokes = vec![line(Tool::Pencil, Rgb::BLACK, (0.0, 0.0), (300.0, 0.0))];
        let picture = draw(&strokes).expect("a picture").image;
        let middle = picture.height() / 2;
        let gaps = (MARGIN as u32 + 4..picture.width() - MARGIN as u32 - 4).filter(|&x| picture.get_pixel(x, middle).0 != [0]).count();
        assert_eq!(gaps, 0, "the line is unbroken");
    }

    #[test]
    fn highlighter_is_not_writing() {
        let strokes = vec![line(Tool::Highlighter, Rgb::BLACK, (0.0, 0.0), (300.0, 0.0))];
        assert!(draw(&strokes).is_none(), "a highlighter stroke alone gives nothing to read");
        assert!(draw(&[]).is_none());
        let both = vec![line(Tool::Highlighter, Rgb::BLACK, (0.0, 0.0), (300.0, 0.0)), line(Tool::Pen, Rgb::BLACK, (0.0, 100.0), (20.0, 100.0))];
        let picture = draw(&both).expect("the pen stroke").image;
        assert!(picture.width() < 100, "only the pen stroke is drawn: {}", picture.width());
    }

    #[test]
    fn a_large_drawing_is_drawn_smaller_and_still_found_on_the_page() {
        let strokes = vec![line(Tool::Pen, Rgb::BLACK, (0.0, 0.0), (5000.0, 0.0))];
        let picture = draw(&strokes).expect("a picture");
        let (image, to_page) = picture.into_parts();
        assert!(image.width() <= LARGEST as u32 + 1, "{}", image.width());
        let (right, _) = to_page(image.width() as f32 - MARGIN, 0.0);
        assert!((right - 5001.5).abs() < 3.0, "the right edge is the stroke's: {right}");
    }
}
