//! OneNote handwriting and drawings as NoteCraft ink.

use notecraft_formats::ink::{InkData, Point, Stroke as Original};
use notecraft_ink::{Dab, Drawing, MAX_DABS, MAX_STROKES, Rgb, Stroke, Tool, svg, thin};
use notecraft_onenote::{Ink, InkStroke};

/// NoteCraft's page units in half an inch, the unit of OneNote's page positions.
pub(crate) const PER_HALF_INCH: f32 = 48.0;

/// How far, in page units, a dropped reading may lie from the line through those kept. A
/// OneNote pen reads far more finely than the screen shows.
const TOLERANCE: f32 = 0.15;
/// The coarsest the readings may be thinned to make a very full page fit.
const COARSEST: f32 = 1.2;
/// Left under the ink file's limit, so there is room to go on writing on the page.
const ROOM: usize = svg::MAX_BYTES / 8;

/// A page's ink, ready to write.
pub(crate) struct Written {
    /// The ink file's text.
    pub svg: String,
    pub strokes: usize,
    /// Strokes that did not fit in one page's ink.
    pub left_out: usize,
}

/// The page's strokes exactly as OneNote read them, kept beside the ink file so nothing is lost
/// to the page's own limit (RFC 0003). `None` when the page has no strokes.
pub(crate) fn original(ink: &Ink) -> Option<String> {
    if ink.strokes.is_empty() {
        return None;
    }
    let mut data = InkData::default();
    data.meta.insert("source".into(), "OneNote ink".into());
    data.meta.insert("unread".into(), ink.unread.to_string());
    data.strokes = ink
        .strokes
        .iter()
        .map(|stroke| Original {
            points: stroke.points.iter().map(|p| Point { x: p.x, y: p.y, pressure: p.pressure }).collect(),
            colour: stroke.colour.map(|(r, g, b)| format!("#{r:02X}{g:02X}{b:02X}")),
            width: stroke.width,
            highlighter: stroke.highlighter,
        })
        .collect();
    Some(data.to_json())
}

/// `None` when the page has no ink. Ink too large to write at all comes back with no strokes
/// and every stroke left out, so the page and the report still say what was lost.
pub(crate) fn drawing(ink: &Ink) -> Option<Written> {
    drawing_within(ink, svg::MAX_BYTES - ROOM, svg::MAX_BYTES)
}

/// Thins until the file is no larger than `wanted`, as far as [`COARSEST`], then drops
/// strokes from the end until it is no larger than `limit`.
fn drawing_within(ink: &Ink, wanted: usize, limit: usize) -> Option<Written> {
    let total = ink.strokes.iter().filter(|s| !s.points.is_empty()).count();
    if total == 0 {
        return None;
    }
    let mut tolerance = TOLERANCE;
    let mut most = MAX_STROKES;
    loop {
        let mut drawing = Drawing::new(820.0, 1100.0);
        let mut strokes = 0;
        for source in ink.strokes.iter().filter(|s| !s.points.is_empty()) {
            let pieces = pieces(source, tolerance);
            if drawing.strokes.len() + pieces.len() > most {
                break;
            }
            strokes += 1;
            for stroke in pieces {
                drawing.add(stroke);
            }
        }
        let text = svg::write(&drawing, svg::Flavour::Editable);
        if text.len() <= wanted || (tolerance >= COARSEST && text.len() <= limit) {
            return Some(Written { svg: text, strokes, left_out: total - strokes });
        }
        if tolerance < COARSEST {
            tolerance = (tolerance * 2.0).min(COARSEST);
        } else {
            most = drawing.strokes.len() * 9 / 10;
            if most == 0 {
                return Some(Written { svg: String::new(), strokes: 0, left_out: total });
            }
        }
    }
}

/// One OneNote stroke as NoteCraft's: thinned, and cut where it is longer than a stroke may be.
fn pieces(source: &InkStroke, tolerance: f32) -> Vec<Stroke> {
    let tool = if source.highlighter { Tool::Highlighter } else { Tool::Pen };
    let colour = source.colour.map_or(Rgb::BLACK, |(r, g, b)| Rgb(r, g, b));
    let width = source.width * PER_HALF_INCH;
    let dabs: Vec<Dab> = source.points.iter().map(|p| Dab::new(p.x * PER_HALF_INCH, p.y * PER_HALF_INCH, p.pressure.unwrap_or(1.0))).collect();
    // Pressure changes the drawn width, so it counts as distance from the line.
    let shaped: Vec<[f32; 3]> = dabs.iter().map(|d| [d.x, d.y, d.pressure * width / 2.0]).collect();
    let dabs: Vec<Dab> = dabs.into_iter().zip(thin::keep(&shaped, tolerance)).filter_map(|(dab, kept)| kept.then_some(dab)).collect();
    let mut out = Vec::new();
    let mut at = 0;
    while at < dabs.len() {
        let end = (at + MAX_DABS).min(dabs.len());
        let mut stroke = Stroke::new(tool, colour, width);
        stroke.dabs = dabs.get(at..end).unwrap_or_default().to_vec();
        out.push(stroke);
        if end == dabs.len() {
            break;
        }
        // The next piece starts where this one ended, so no gap shows.
        at = end - 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_onenote::InkPoint;

    fn stroke(points: usize, highlighter: bool) -> InkStroke {
        let points = (0..points).map(|i| InkPoint { x: i as f32 * 0.01, y: 1.0 + (i % 2) as f32 * 0.05, pressure: Some(0.5) }).collect();
        InkStroke { points, colour: Some((231, 18, 37)), width: 0.1, highlighter }
    }

    fn read(written: &Written) -> Drawing {
        let (drawing, lost) = svg::read(&written.svg).expect("our own ink");
        assert_eq!(lost, 0);
        drawing
    }

    #[test]
    fn strokes_keep_their_place_colour_width_and_pen() {
        let ink = Ink { strokes: vec![stroke(3, false), stroke(3, true)], unread: 0, ..Ink::default() };
        let written = drawing(&ink).expect("ink");
        assert_eq!((written.strokes, written.left_out), (2, 0));
        let drawing = read(&written);
        let [pen, marker] = drawing.strokes.as_slice() else { panic!("{drawing:?}") };
        assert_eq!((pen.tool, marker.tool), (Tool::Pen, Tool::Highlighter));
        assert_eq!(pen.colour, Rgb(231, 18, 37));
        assert!((pen.width - 4.8).abs() < 0.01, "{}", pen.width);
        let first = pen.dabs.first().expect("a reading");
        assert!((first.x - 0.0).abs() < 0.01 && (first.y - 48.0).abs() < 0.01 && (first.pressure - 0.5).abs() < 0.01, "{first:?}");
    }

    #[test]
    fn width_units_and_neutral_pressure_are_converted() {
        let points = vec![InkPoint { x: 0.0, y: 0.0, pressure: None }, InkPoint { x: 0.5, y: 0.5, pressure: None }];
        let ink = Ink { strokes: vec![InkStroke { points, colour: None, width: 50.0, highlighter: false }], unread: 0, ..Ink::default() };
        let written = drawing(&ink).expect("ink");
        let drawing = read(&written);
        let [stroke] = drawing.strokes.as_slice() else { panic!("{drawing:?}") };
        assert!((stroke.width - 80.0).abs() < 0.01, "{}", stroke.width);
        let first = stroke.dabs.first().expect("first dab");
        assert!((first.pressure - 1.0).abs() < 0.01, "{}", first.pressure);
    }

    #[test]
    fn variable_pressure_low_to_high_is_preserved() {
        let points = vec![
            InkPoint { x: 0.0, y: 0.0, pressure: Some(0.2) },
            InkPoint { x: 0.5, y: 0.5, pressure: Some(0.5) },
            InkPoint { x: 1.0, y: 0.0, pressure: Some(0.9) },
        ];
        let ink = Ink { strokes: vec![InkStroke { points, colour: None, width: 0.1, highlighter: false }], unread: 0, ..Ink::default() };
        let drawing = read(&drawing(&ink).expect("ink"));
        let [stroke] = drawing.strokes.as_slice() else { panic!("{drawing:?}") };
        assert!(stroke.dabs.len() >= 2, "expected multiple dabs: {:?}", stroke.dabs);
        let first = stroke.dabs.first().expect("first");
        let last = stroke.dabs.last().expect("last");
        assert!(first.pressure < last.pressure, "expected low-to-high pressure: {first:?} -> {last:?}");
    }

    #[test]
    fn single_dot_preserves_varying_pressures() {
        for p in [0.2_f32, 0.85_f32] {
            let ink = Ink {
                strokes: vec![InkStroke {
                    points: vec![InkPoint { x: 0.25, y: 0.25, pressure: Some(p) }],
                    colour: None,
                    width: 0.1,
                    highlighter: false,
                }],
                unread: 0,
                ..Ink::default()
            };
            let drawing = read(&drawing(&ink).expect("ink"));
            let [stroke] = drawing.strokes.as_slice() else { panic!("{drawing:?}") };
            assert_eq!(stroke.dabs.len(), 1);
            assert!((stroke.dabs[0].pressure - p).abs() < 0.01, "expected {p}, got {}", stroke.dabs[0].pressure);
        }
    }

    #[test]
    fn open_closed_and_intersecting_shapes_are_preserved() {
        let open = InkStroke {
            points: vec![
                InkPoint { x: 0.0, y: 0.0, pressure: Some(0.5) },
                InkPoint { x: 1.0, y: 0.0, pressure: Some(0.5) },
                InkPoint { x: 1.0, y: 1.0, pressure: Some(0.5) },
            ],
            colour: None,
            width: 0.1,
            highlighter: false,
        };
        let closed = InkStroke {
            points: vec![
                InkPoint { x: 2.0, y: 0.0, pressure: Some(0.5) },
                InkPoint { x: 3.0, y: 0.0, pressure: Some(0.5) },
                InkPoint { x: 3.0, y: 1.0, pressure: Some(0.5) },
                InkPoint { x: 2.0, y: 0.0, pressure: Some(0.5) },
            ],
            colour: None,
            width: 0.1,
            highlighter: false,
        };
        let cross_a = InkStroke {
            points: vec![InkPoint { x: 0.0, y: 2.0, pressure: Some(0.5) }, InkPoint { x: 1.0, y: 3.0, pressure: Some(0.5) }],
            colour: None,
            width: 0.1,
            highlighter: false,
        };
        let cross_b = InkStroke {
            points: vec![InkPoint { x: 0.0, y: 3.0, pressure: Some(0.5) }, InkPoint { x: 1.0, y: 2.0, pressure: Some(0.5) }],
            colour: None,
            width: 0.1,
            highlighter: false,
        };
        let ink = Ink { strokes: vec![open, closed, cross_a, cross_b], unread: 0, ..Ink::default() };
        let written = drawing(&ink).expect("ink");
        assert_eq!((written.strokes, written.left_out), (4, 0));
        let drawing = read(&written);
        assert_eq!(drawing.strokes.len(), 4);
    }

    #[test]
    fn a_page_without_ink_has_no_ink_file() {
        assert!(drawing(&Ink::default()).is_none());
    }

    #[test]
    fn a_stroke_longer_than_allowed_is_cut_not_shortened() {
        let written = drawing(&Ink { strokes: vec![stroke(MAX_DABS + 10, false)], unread: 0, ..Ink::default() }).expect("ink");
        assert_eq!((written.strokes, written.left_out), (1, 0));
        let drawing = read(&written);
        assert_eq!(drawing.strokes.iter().map(|s| s.dabs.len()).sum::<usize>(), MAX_DABS + 11);
    }

    #[test]
    fn a_page_too_full_to_fit_says_how_much_was_left_out() {
        let ink = Ink { strokes: (0..40).map(|_| stroke(50, false)).collect(), unread: 0, ..Ink::default() };
        let whole = drawing(&ink).expect("ink").svg.len();
        let written = drawing_within(&ink, whole / 4, whole / 4).expect("some of it");
        assert!(written.svg.len() <= whole / 4);
        assert!(written.left_out > 0);
        assert_eq!(written.strokes + written.left_out, 40);
        assert_eq!(read(&written).strokes.len(), written.strokes);
    }

    /// Ink that cannot be made small enough even as one stroke is not dropped without a word:
    /// every stroke is counted as left out, for the page's note and the report.
    #[test]
    fn ink_that_cannot_fit_at_all_is_all_counted_as_left_out() {
        let ink = Ink { strokes: (0..3).map(|_| stroke(50, false)).collect(), unread: 0, ..Ink::default() };
        let written = drawing_within(&ink, 10, 10).expect("an account of the ink");
        assert_eq!((written.strokes, written.left_out), (0, 3));
        assert!(written.svg.is_empty());
    }
}
