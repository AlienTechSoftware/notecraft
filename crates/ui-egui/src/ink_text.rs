//! Ink to Text (issue #271): the handwriting picked up on a page, drawn as a picture for the
//! text recogniser to read. The recogniser is the one Copy Text from Picture uses, on this
//! device, with the models the person set up: nothing about the page leaves the computer.
//!
//! The strokes are drawn dark on white whatever their colour, so pale ink reads as well as black.
//! Highlighter strokes are left out: they lie over words rather than being words.

use std::path::PathBuf;

use notecraft_ink::{Stroke, Tool};

/// Picture pixels to a page point: handwriting a line high (about 20 points) is then about 40
/// pixels tall, which the recogniser reads well.
const SCALE: f32 = 2.0;

/// White round the strokes, in pixels, so a letter at the edge is not cut.
const MARGIN: f32 = 24.0;

/// The longest side of the picture, in pixels. A selection larger than this is drawn smaller.
const LARGEST: f32 = 4000.0;

/// The thinnest line drawn, in pixels, so a hairline still shows.
const THINNEST: f32 = 2.0;

/// Whether a stroke is included in handwriting recognition.
pub(crate) fn is_writing(stroke: &Stroke) -> bool {
    stroke.tool != Tool::Highlighter && !stroke.dabs.is_empty()
}

fn writing(strokes: &[Stroke]) -> impl Iterator<Item = &Stroke> {
    strokes.iter().filter(|stroke| is_writing(stroke))
}

/// The box round the writing, in page points, with each stroke's width.
pub(crate) fn bounds(strokes: &[Stroke]) -> Option<[f32; 4]> {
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
pub fn picture(strokes: &[Stroke]) -> Option<image::GrayImage> {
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
    Some(out)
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

/// Owns the scratch picture and recognition output for one review.
pub struct ReviewFolder(PathBuf);

impl ReviewFolder {
    fn create(path: PathBuf) -> std::io::Result<Self> {
        // Never reuse or clean up a directory we did not create.
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            std::fs::DirBuilder::new().mode(0o700).create(&path)?;
        }
        #[cfg(not(unix))]
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for ReviewFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Writes a review picture into its own private scratch directory.
pub fn save_picture(picture: &image::GrayImage) -> Result<(ReviewFolder, PathBuf), String> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!("notecraft-ink-to-text-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let folder = ReviewFolder::create(path).map_err(|e| e.to_string())?;
    let path = folder.0.join("handwriting.png");
    picture.save(&path).map_err(|e| e.to_string())?;
    Ok((folder, path))
}

/// The TeX of an equation as the page keeps it: one line, without a matching pair of outer
/// dollar delimiters. A lone or escaped dollar within the TeX is not a delimiter.
pub fn equation(tex: &str) -> Option<String> {
    let tex = tex.split_whitespace().collect::<Vec<_>>().join(" ");
    if tex.is_empty() || tex.bytes().all(|b| b == b'$') {
        return None;
    }

    let open = tex.bytes().take_while(|&b| b == b'$').count();
    let trailing = tex.bytes().rev().take_while(|&b| b == b'$').count();
    // A backslash escapes the first dollar of a trailing run, not the rest.
    let escapes = tex[..tex.len() - trailing].bytes().rev().take_while(|&b| b == b'\\').count();
    let close = trailing.saturating_sub(escapes % 2);
    if matches!(open, 1 | 2) && close == open {
        let inner = tex[open..tex.len() - close].trim();
        return (!inner.is_empty()).then(|| inner.to_owned());
    }
    Some(tex)
}

/// The text as paragraphs: one a line, without the blank lines.
pub fn paragraphs(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_ink::{Dab, Rgb};

    fn line(tool: Tool, colour: Rgb, from: (f32, f32), to: (f32, f32)) -> Stroke {
        Stroke { tool, colour, width: 3.0, gain: 1.0, dabs: vec![Dab::new(from.0, from.1, 1.0), Dab::new(to.0, to.1, 1.0)] }
    }

    #[test]
    fn writing_is_drawn_black_on_white_with_room_round_it() {
        // A pale blue stroke across, from (100, 50) to (140, 50) on the page.
        let strokes = vec![line(Tool::Pen, Rgb(180, 200, 255), (100.0, 50.0), (140.0, 50.0))];
        let picture = picture(&strokes).expect("a picture");
        // 40 points and the pen's 3 across, 3 down, at two pixels a point, with the margin both sides.
        assert_eq!((picture.width(), picture.height()), (86 + 48, 6 + 48));
        let middle = picture.height() / 2;
        assert_eq!(picture.get_pixel(picture.width() / 2, middle).0, [0], "the line is black, whatever its colour");
        assert_eq!(picture.get_pixel(10, middle).0, [255], "the margin is white");
        assert_eq!(picture.get_pixel(picture.width() / 2, 4).0, [255], "and so is the paper above the line");
    }

    #[test]
    fn a_line_has_no_gaps_between_readings_far_apart() {
        let strokes = vec![line(Tool::Pencil, Rgb::BLACK, (0.0, 0.0), (300.0, 0.0))];
        let picture = picture(&strokes).expect("a picture");
        let middle = picture.height() / 2;
        let gaps = (MARGIN as u32 + 4..picture.width() - MARGIN as u32 - 4).filter(|&x| picture.get_pixel(x, middle).0 != [0]).count();
        assert_eq!(gaps, 0, "the line is unbroken");
    }

    #[test]
    fn highlighter_is_not_writing() {
        let strokes = vec![line(Tool::Highlighter, Rgb::BLACK, (0.0, 0.0), (300.0, 0.0))];
        assert!(picture(&strokes).is_none(), "a highlighter stroke alone gives nothing to read");
        assert!(picture(&[]).is_none());
        let both = vec![line(Tool::Highlighter, Rgb::BLACK, (0.0, 0.0), (300.0, 0.0)), line(Tool::Pen, Rgb::BLACK, (0.0, 100.0), (20.0, 100.0))];
        let picture = picture(&both).expect("the pen stroke");
        assert!(picture.width() < 100, "only the pen stroke is drawn: {}", picture.width());
    }

    #[test]
    fn a_large_selection_is_drawn_smaller() {
        let strokes = vec![line(Tool::Pen, Rgb::BLACK, (0.0, 0.0), (5000.0, 0.0))];
        let picture = picture(&strokes).expect("a picture");
        assert!(picture.width() <= LARGEST as u32 + 1, "{}", picture.width());
    }

    #[cfg(all(unix, not(target_os = "android")))]
    #[test]
    fn scratch_picture_is_private_and_a_preexisting_folder_is_not_used() {
        use std::os::unix::fs::PermissionsExt as _;
        let sample = image::GrayImage::new(2, 2);
        let (folder, path) = save_picture(&sample).unwrap();
        let dir = folder.0.clone();
        assert!(path.is_file());
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o077, 0);
        assert!(ReviewFolder::create(dir.clone()).is_err());
        assert!(path.is_file());
        drop(folder);
        assert!(!dir.exists());
    }

    #[test]
    fn an_equation_is_one_line_of_tex_without_its_dollars() {
        assert_eq!(equation(" x^2 +\n y^2 = z^2 ").as_deref(), Some("x^2 + y^2 = z^2"));
        assert_eq!(equation(r"$$\frac{a}{b}$$").as_deref(), Some(r"\frac{a}{b}"));
        assert_eq!(equation(r"$e^{i\pi}$").as_deref(), Some(r"e^{i\pi}"));
        assert_eq!(equation(" $$ \n $$ "), None);
    }

    #[test]
    fn equation_keeps_escaped_and_unmatched_dollars() {
        for input in [r"x + \$", r"$x + \$", r"x + \$$", "$x$$", "$$x$", "$x", "x$"] {
            assert_eq!(equation(input).as_deref(), Some(input));
        }
        assert_eq!(equation(r"$x + \$$").as_deref(), Some(r"x + \$"));
        assert_eq!(equation(r"$$x + \$$$").as_deref(), Some(r"x + \$"));
        assert_eq!(equation(r"$$x + \$ $$").as_deref(), Some(r"x + \$"));
        assert_eq!(equation(r"$x \\$").as_deref(), Some(r"x \\"));
        for empty in ["", " ", "$", "$$", "$ $", "$$ $$"] {
            assert_eq!(equation(empty), None, "{empty:?}");
        }
    }

    #[test]
    fn the_text_becomes_one_paragraph_a_line() {
        assert_eq!(paragraphs("  Buy milk \n\nCall Sam\n"), vec!["Buy milk".to_string(), "Call Sam".to_string()]);
        assert!(paragraphs(" \n ").is_empty());
    }
}
