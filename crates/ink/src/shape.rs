//! The shape a stroke makes on the page.
//!
//! A pen reports a scatter of points. Joining them with straight lines gives handwriting
//! that looks like a seismograph, so the readings are first smoothed into a curve
//! ([`centre`]), and then the curve is given width: at each point the ribbon is pushed out
//! on both sides by half the width there, which is what the pressure and the nib decide. Walking the
//! left side forwards and the right side back gives one closed polygon ([`outline`]) that
//! any painter can fill and that SVG can hold as a path.
//!
//! All of it is plain arithmetic on points, so it is tested without a window and draws the
//! same everywhere.

use crate::{Dab, LineType, Stroke, Tool};

/// How far apart the points of the smoothed curve are, in points. Smaller is smoother and
/// slower; at a third of a point the joins are invisible at any zoom a page is read at.
const STEP: f32 = 0.34;

/// How many points make the half-circle at each end of a stroke.
const CAP: usize = 6;

/// The smoothed middle of a stroke: the readings run through a Catmull-Rom spline, which
/// passes through every one of them rather than near it, and resampled evenly.
///
/// A stroke of one reading comes back as that reading: a dot is a dot.
pub fn centre(stroke: &Stroke) -> Vec<Dab> {
    centre_every(stroke, STEP)
}

/// As [`centre`], with a point every `step` along the curve instead of every third of a point.
/// The window draws a stroke at the zoom it is shown at with a point every screen point: a
/// third of one is finer than a screen shows, and zoomed in it made thousands of points a
/// stroke for the graphics card to take.
pub fn centre_every(stroke: &Stroke, step: f32) -> Vec<Dab> {
    let mut out = Vec::new();
    sample_centre(stroke, step, |d, _| out.push(d));
    out
}

// Emit each smoothed point with its position projected onto the corresponding raw
// segment. The brush and point eraser use this same distance coordinate so cutting
// a segment does not make the remaining ink acquire a new taper.
fn sample_centre(stroke: &Stroke, step: f32, mut emit: impl FnMut(Dab, f32)) {
    let step = step.max(STEP);
    let dabs = &stroke.dabs;
    let brush = stroke.tool == Tool::BrushPen;
    if brush {
        if let Some(first) = dabs.first()
            && dabs.iter().all(|d| d.distance_to(*first) <= 0.0)
        {
            let pressure = dabs.iter().map(|d| d.pressure).fold(first.pressure, f32::max);
            emit(Dab { pressure, ..*first }, 0.0);
            return;
        }
        if let [a, b] = dabs.as_slice() {
            // Straight brush strokes still need interior points for the taper.
            let span = a.distance_to(*b);
            let steps = ((span / step).ceil() as usize).clamp(2, 400);
            let steps = steps + steps % 2;
            for i in 0..=steps {
                let t = i as f32 / steps as f32;
                let dab = if i == steps {
                    *b
                } else {
                    Dab { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t, pressure: a.pressure + (b.pressure - a.pressure) * t }
                };
                emit(dab, span * t);
            }
            return;
        }
    }
    if dabs.len() < 3 {
        for &d in dabs {
            emit(d, 0.0);
        }
        return;
    }
    let at = |i: isize| -> Dab {
        let last = dabs.len() as isize - 1;
        let i = i.clamp(0, last).max(0) as usize;
        dabs.get(i).copied().unwrap_or(Dab { x: 0.0, y: 0.0, pressure: 1.0 })
    };
    let mut distance = 0.0;
    for i in 0..dabs.len().saturating_sub(1) {
        let (p0, p1, p2, p3) = (at(i as isize - 1), at(i as isize), at(i as isize + 1), at(i as isize + 2));
        let span = p1.distance_to(p2);
        let steps = ((span / step).ceil() as usize).clamp(1, 400);
        for s in 0..steps {
            #[allow(clippy::cast_precision_loss)]
            let t = s as f32 / steps as f32;
            let d = spline(p0, p1, p2, p3, t);
            let projected = if brush && span > 0.0 {
                ((d.x - p1.x) * ((p2.x - p1.x) / span) + (d.y - p1.y) * ((p2.y - p1.y) / span)).clamp(0.0, span)
            } else {
                0.0
            };
            emit(d, distance + projected);
        }
        if brush {
            distance += span;
        }
    }
    if let Some(last) = dabs.last() {
        emit(*last, distance);
    }
}

/// Catmull-Rom between `p1` and `p2`, with `p0` and `p3` giving the curve its lean.
/// Pressure rides along the same curve, so it swells and fades as smoothly as the line.
fn spline(p0: Dab, p1: Dab, p2: Dab, p3: Dab, t: f32) -> Dab {
    let (t2, t3) = (t * t, t * t * t);
    let f = |a: f32, b: f32, c: f32, d: f32| {
        0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3)
    };
    Dab {
        x: f(p0.x, p1.x, p2.x, p3.x),
        y: f(p0.y, p1.y, p2.y, p3.y),
        pressure: f(p0.pressure, p1.pressure, p2.pressure, p3.pressure).clamp(0.0, 1.0),
    }
}

/// How wide the stroke is where the pen was pressed this hard. Every tool lays down
/// something however lightly it is held, which is its floor; a highlighter's floor is its
/// whole width, because a chisel tip does not thin.
pub fn width_at(stroke: &Stroke, pressure: f32) -> f32 {
    width_at_scale(stroke, pressure, 1.0)
}

/// Width of a stroke already scaled for display; the minimum is in page points.
pub fn width_at_scale(stroke: &Stroke, pressure: f32, scale: f32) -> f32 {
    let floor = stroke.tool.floor();
    // The pen's answer to pressure, bent by the stroke's gain: above 1 a light hand
    // already lays down a broad line, below 1 it takes a firm press. A gain of 1 leaves
    // the reading exactly as the pen gave it.
    let felt = if (stroke.gain - 1.0).abs() < f32::EPSILON { pressure.clamp(0.0, 1.0) } else { pressure.clamp(0.0, 1.0).powf(1.0 / stroke.gain) };
    let share = floor + (1.0 - floor) * felt;
    (stroke.width * share).max(crate::MIN_WIDTH * scale)
}

/// How many points of the smoothed middle apart the direction of a stroke is read from:
/// one for a fine pen, more for a wide one, so that it covers about a quarter of the width.
pub fn heading_reach(stroke: &Stroke) -> usize {
    heading_reach_every(stroke, STEP)
}

/// As [`heading_reach`], for a middle with a point every `step` ([`centre_every`]).
pub fn heading_reach_every(stroke: &Stroke, step: f32) -> usize {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let reach = (stroke.width / 4.0 / step.max(STEP)).round() as usize;
    reach.clamp(1, 12)
}

/// The two edges of the ribbon, left and right of the smoothed middle, point for point
/// with it. A painter that fills triangles wants these; SVG wants them joined up, which is
/// what [`outline`] does. Both come from here, so the file and the screen agree.
pub fn sides(stroke: &Stroke) -> (Vec<(f32, f32)>, Vec<(f32, f32)>) {
    let (_, left, right) = ribbon_every(stroke, STEP);
    (left, right)
}

/// The smoothed middle and its two edges at the requested resolution.
pub fn ribbon_every(stroke: &Stroke, step: f32) -> (Vec<Dab>, Vec<(f32, f32)>, Vec<(f32, f32)>) {
    ribbon_every_scaled(stroke, step, 1.0)
}

/// The smoothed ribbon for an already scaled stroke, with its minimum width in page points.
pub fn ribbon_every_scaled(stroke: &Stroke, step: f32, scale: f32) -> (Vec<Dab>, Vec<(f32, f32)>, Vec<(f32, f32)>) {
    let mut line = Vec::new();
    let mut along = Vec::new();
    let mut run = 0.0;
    sample_centre(stroke, step, |d, raw| {
        run = match stroke.tool {
            Tool::BrushPen => raw,
            Tool::Pencil => run + line.last().map_or(0.0, |p: &Dab| d.distance_to(*p)),
            _ => 0.0,
        };
        along.push(run);
        line.push(d);
    });
    let mut left = Vec::with_capacity(line.len());
    let mut right = Vec::with_capacity(line.len());
    let reach = heading_reach_every(stroke, step);
    for (i, d) in line.iter().enumerate() {
        // The direction here is the way the line is going, taken from the points either
        // side so a corner leans the right way. For a wide nib the points are taken a little
        // further off, about a quarter of its width: the edges are that far from the middle,
        // so a wobble the eye cannot see in the middle would swing them into a zigzag (#44).
        let before = line.get(i.saturating_sub(reach)).copied().unwrap_or(*d);
        let after = line.get((i + reach).min(line.len().saturating_sub(1))).copied().unwrap_or(*d);
        let (dx, dy) = (after.x - before.x, after.y - before.y);
        let len = (dx * dx + dy * dy).sqrt();
        // Two readings in the same place say nothing about direction; the ends are round
        // anyway, so across the page is as good a guess as any.
        let (nx, ny) = if len > f32::EPSILON { (-dy / len, dx / len) } else { (0.0, 1.0) };
        let heading = if len > f32::EPSILON { Some((dx / len, dy / len)) } else { None };
        let half = width_at_scale(stroke, d.pressure, scale) * nib(stroke, heading, along[i], run) / 2.0;
        left.push((d.x + nx * half, d.y + ny * half));
        right.push((d.x - nx * half, d.y - ny * half));
    }
    (line, left, right)
}

/// How much of its width a tool's nib lays down at one point of a stroke, from 0 to 1, besides
/// what the pressure decides (#745). `heading` is the unit direction the pen is going, if it
/// is going anywhere; `at` is how far along the stroke the point is and `length` how long the
/// stroke is. Never more than 1, so the widest a stroke can be is still [`width_at`] at full
/// pressure, which the eraser's quick reject in [`touches`] counts on.
pub fn nib(stroke: &Stroke, heading: Option<(f32, f32)>, at: f32, length: f32) -> f32 {
    match stroke.tool {
        crate::Tool::FountainPen => {
            // A flat nib held at 45 degrees, its edge running up and to the right on the page
            // (y grows downwards). Drawn across the edge it lays down its whole breadth; drawn
            // along it, a hairline. The share across is the sine of the angle between the two.
            let Some((ux, uy)) = heading else { return 1.0 };
            let diagonal = std::f32::consts::FRAC_1_SQRT_2;
            let (ex, ey) = (diagonal, if stroke.fountain_flipped { diagonal } else { -diagonal });
            HAIRLINE + (1.0 - HAIRLINE) * (ux * ey - uy * ex).abs().min(1.0)
        }
        crate::Tool::BrushPen => {
            // A loaded brush is set down and lifted off on its point, however hard it is
            // pressed between: both ends taper over a couple of widths, or a third of a short
            // stroke each, so a mouse, which presses evenly, still draws a brush stroke.
            if length <= 0.0 || stroke.width <= 0.0 {
                return 1.0;
            }
            let [before, after] = stroke.brush_trim;
            let reach = (stroke.width * 2.5).min((before + length + after) * 0.35);
            let t = ((before + at).min(after + length - at) / reach).clamp(0.0, 1.0);
            BRUSH_TIP + (1.0 - BRUSH_TIP) * t * t * (3.0 - 2.0 * t)
        }
        crate::Tool::Pencil => {
            // Graphite catches on the paper's tooth, so its edge wavers. The grain is measured
            // in widths along the stroke, not in points on the screen, so a zoomed stroke keeps
            // the same grain, only larger, and the file draws it as the screen does.
            let s = at / stroke.width.max(crate::MIN_WIDTH) * 1.7;
            GRAIN + (1.0 - GRAIN) * value_noise(s)
        }
        _ => 1.0,
    }
}

/// The share of a fountain pen's breadth drawn along its nib's edge.
const HAIRLINE: f32 = 0.18;
/// The share of a brush pen's width at the very point of each end.
const BRUSH_TIP: f32 = 0.08;
/// The thinnest a pencil's grain makes its line, as a share of the width.
const GRAIN: f32 = 0.78;

/// Smooth noise from 0 to 1 along one axis: a made-up value at each whole number, eased between.
/// The same `s` always gives the same value, so a stroke draws the same every time.
fn value_noise(s: f32) -> f32 {
    let cell = s.floor();
    let f = s - cell;
    #[allow(clippy::cast_possible_truncation)]
    let i = cell as i64;
    let hash = |n: i64| -> f32 {
        #[allow(clippy::cast_sign_loss)]
        let mut x = (n as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        x ^= x >> 29;
        x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x ^= x >> 32;
        #[allow(clippy::cast_precision_loss)]
        let v = (x >> 40) as f32 / (1u64 << 24) as f32;
        v
    };
    let (a, b) = (hash(i), hash(i + 1));
    a + (b - a) * f * f * (3.0 - 2.0 * f)
}

/// The closed polygon to fill for one stroke: down one side of the ribbon, round the end,
/// back up the other, round the start. Empty for a stroke with no readings.
pub fn outline(stroke: &Stroke) -> Vec<(f32, f32)> {
    let (line, left, right) = ribbon_every(stroke, STEP);
    let Some(first) = line.first().copied() else { return Vec::new() };
    if line.len() == 1 {
        return circle(first.x, first.y, width_at(stroke, first.pressure) / 2.0);
    }
    ring(&line, left, right, heading_reach(stroke))
}

/// The closed polygons to fill for one stroke, as [`outline`] for a solid line and one for each
/// dash or dot of a dashed or dotted one ([`pieces`]). Empty for a stroke with no readings.
pub fn outlines(stroke: &Stroke) -> Vec<Vec<(f32, f32)>> {
    if stroke.line == LineType::Solid {
        return Some(outline(stroke)).filter(|r| !r.is_empty()).into_iter().collect();
    }
    let (line, left, right) = ribbon_every(stroke, STEP);
    let reach = heading_reach(stroke);
    pieces(stroke, &line, &left, &right, 1.0).into_iter().map(|(line, left, right)| ring(&line, left, right, reach)).collect()
}

/// One stretch of a ribbon: its middle and its two edges, point for point.
pub type Piece = (Vec<Dab>, Vec<(f32, f32)>, Vec<(f32, f32)>);

/// Bound the number of separate meshes or SVG subpaths a single stroke produces.
const MAX_PATTERN_PIECES: u16 = 4096;

/// The stretches of a ribbon ([`ribbon_every`]) a stroke's line type inks: the whole of it for a
/// solid line, a stretch per dash, and a single point per dot. The ribbon is cut, not worked out
/// again for each dash, so a brush's taper and a pencil's grain run along the whole stroke.
///
/// Each dash, round ends and all, is three widths long with two widths to the next, and never
/// less than 4 points with 3 between, so a fine pen's dashes still read as dashes. Each dot is
/// as wide as the pen and two widths from the next. `scale` converts page points to
/// the supplied ribbon's units. Very long patterns spread the pieces out over the whole stroke
/// rather than allocating without a limit or leaving the end of the stroke unpainted.
pub fn pieces(stroke: &Stroke, line: &[Dab], left: &[(f32, f32)], right: &[(f32, f32)], scale: f32) -> Vec<Piece> {
    let n = line.len().min(left.len()).min(right.len());
    let whole = || vec![(line[..n].to_vec(), left[..n].to_vec(), right[..n].to_vec())];
    if stroke.line == LineType::Solid || n < 2 {
        return whole();
    }
    // How far along the middle each point is.
    let mut at = Vec::with_capacity(n);
    let mut run = 0.0f32;
    for i in 0..n {
        if i > 0 {
            run += line[i - 1].distance_to(line[i]);
        }
        at.push(run);
    }
    let total = run;
    if !total.is_finite() || !scale.is_finite() || scale <= 0.0 {
        return whole();
    }
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let lerp2 = |a: (f32, f32), b: (f32, f32), t: f32| (lerp(a.0, b.0, t), lerp(a.1, b.1, t));
    // The ribbon at `s` along it, between the points either side. `s` only grows, so the search
    // for the points either side carries on from `from` rather than starting again.
    let point = |s: f32, from: &mut usize| {
        while *from < n - 2 && s > at[*from + 1] {
            *from += 1;
        }
        let i = *from;
        let t = ((s - at[i]) / (at[i + 1] - at[i]).max(f32::EPSILON)).clamp(0.0, 1.0);
        let (a, b) = (line[i], line[i + 1]);
        let middle = Dab { x: lerp(a.x, b.x, t), y: lerp(a.y, b.y, t), pressure: lerp(a.pressure, b.pressure, t) };
        (middle, lerp2(left[i], left[i + 1], t), lerp2(right[i], right[i + 1], t))
    };
    let width = stroke.width;
    let (inked, period) = match stroke.line {
        // The round ends add half a width at each end of a dash's middle.
        LineType::Dashed => {
            let (dash, gap) = ((3.0 * width).max(4.0 * scale), (2.0 * width).max(3.0 * scale));
            ((dash - width).max(0.0), dash + gap)
        }
        _ => (0.0, (2.0 * width).max(1.5 * scale)),
    };
    if !period.is_finite() || period <= 0.0 {
        return whole();
    }
    let step = period.max(total / f32::from(MAX_PATTERN_PIECES));
    let inked = (inked / period) * step;
    let mut out = Vec::new();
    let mut cursor = 0;
    for index in 0..MAX_PATTERN_PIECES {
        let start = f32::from(index) * step;
        // Always keep the first piece, but omit one that starts at the very end.
        if index != 0 && start > total - 0.01 * scale {
            break;
        }
        let end = (start + inked).min(total);
        let (m, l, r) = point(start, &mut cursor);
        let mut piece: Piece = (vec![m], vec![l], vec![r]);
        if end > start {
            for i in (cursor..n).skip_while(|i| at[*i] <= start).take_while(|i| at[*i] < end) {
                piece.0.push(line[i]);
                piece.1.push(left[i]);
                piece.2.push(right[i]);
            }
            let (m, l, r) = point(end, &mut cursor);
            piece.0.push(m);
            piece.1.push(l);
            piece.2.push(r);
        }
        out.push(piece);
    }
    out
}

/// The closed polygon round one stretch of ribbon: down one side, round the end, back up the
/// other, round the start. A stretch of one point is a dot as wide as the ribbon is there.
fn ring(line: &[Dab], left: Vec<(f32, f32)>, right: Vec<(f32, f32)>, reach: usize) -> Vec<(f32, f32)> {
    let Some(first) = line.first().copied() else { return Vec::new() };
    if line.len() == 1 {
        let r = left.first().zip(right.first()).map_or(0.0, |(l, r)| (l.0 - r.0).hypot(l.1 - r.1) / 2.0);
        return circle(first.x, first.y, r);
    }
    let last = line.last().copied().unwrap_or(first);
    // Each end is as wide as the ribbon arrives there, which a nib may have thinned: a brush's
    // point stays a point, a fountain pen's hairline ends in a hairline.
    let end = |i: usize| left.get(i).zip(right.get(i)).map_or(0.0, |(l, r)| (l.0 - r.0).hypot(l.1 - r.1) / 2.0);
    let (r_first, r_last) = (end(0), end(line.len() - 1));
    let mut out = left;
    // Where the readings give no direction, `sides` assumed the pen was going across the
    // page, left to right; each end assumes the same, so a tap still closes into a dot.
    // The ends face the way the ribbon's edges arrive there, read over the same reach.
    let reach = reach.min(line.len() - 1);
    out.extend(half_circle(last, r_last, line.get(line.len().saturating_sub(1 + reach)).copied().unwrap_or(first), (1.0, 0.0)));
    out.extend(right.into_iter().rev());
    out.extend(half_circle(first, r_first, line.get(reach).copied().unwrap_or(last), (-1.0, 0.0)));
    out
}

/// A ring of points around a dot, for a stroke that never moved.
fn circle(x: f32, y: f32, r: f32) -> Vec<(f32, f32)> {
    let n = CAP * 2;
    (0..n)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            (x + r * a.cos(), y + r * a.sin())
        })
        .collect()
}

/// The round end of a stroke: a half turn around `at`, starting on the side the ribbon
/// arrived on. `from` is the point before it, which says which way the pen was going;
/// `otherwise` is the way out to assume when `from` is in the same place.
fn half_circle(at: Dab, r: f32, from: Dab, otherwise: (f32, f32)) -> Vec<(f32, f32)> {
    let (dx, dy) = (at.x - from.x, at.y - from.y);
    let len = (dx * dx + dy * dy).sqrt();
    let (ux, uy) = if len > f32::EPSILON { (dx / len, dy / len) } else { otherwise };
    // Start at the left edge, which is where `sides` put it: the normal (-uy, ux), the
    // heading turned a quarter anticlockwise. Its angle is atan2(ux, -uy). Swinging half a
    // turn clockwise from there passes through the heading itself, the tip, and ends on the
    // right edge. At the start of a stroke `from` is the point after, so the heading points
    // back out of the stroke and its "left" is the ribbon's right edge, which is where the
    // outline has just arrived.
    let start = ux.atan2(-uy);
    (0..=CAP)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let a = start - std::f32::consts::PI * i as f32 / CAP as f32;
            (at.x + r * a.cos(), at.y + r * a.sin())
        })
        .collect()
}

/// Whether a circle of `radius` at (`x`, `y`) touches the stroke: the eraser's question,
/// and the one a click on a drawing asks. The saved outline includes the smoothed curve,
/// changing pressure and round ends, so a hit follows the ink that is actually visible.
pub fn touches(stroke: &Stroke, x: f32, y: f32, radius: f32) -> bool {
    if let Some((x0, y0, x1, y1)) = curve_bounds(stroke) {
        let rounding = x0.abs().max(y0.abs()).max(x1.abs()).max(y1.abs()).max(1.0) * f32::EPSILON * 8.0;
        let edge = width_at(stroke, 1.0) / 2.0 + radius.max(0.0) + rounding;
        if x < x0 - edge || y < y0 - edge || x > x1 + edge || y > y1 + edge {
            return false;
        }
    }
    let ring = outline(stroke);
    if encloses(&ring, x, y) {
        return true;
    }
    ring.iter().zip(ring.iter().cycle().skip(1)).any(|(&a, &b)| distance_to_segment(x, y, a, b) <= radius)
}

/// A Catmull-Rom segment stays inside the hull of its equivalent Bezier controls.
/// Unlike the raw readings' box, this also contains the curve's overshoot. Rejecting
/// distant eraser movements here avoids building every stroke's outline each frame.
pub(crate) fn curve_bounds(stroke: &Stroke) -> Option<(f32, f32, f32, f32)> {
    let first = stroke.dabs.first()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
    for (i, pair) in stroke.dabs.windows(2).enumerate() {
        let (p1, p2) = (pair[0], pair[1]);
        let p0 = stroke.dabs.get(i.saturating_sub(1)).copied().unwrap_or(p1);
        let p3 = stroke.dabs.get(i + 2).copied().unwrap_or(p2);
        for (x, y) in
            [(p1.x + (p2.x - p0.x) / 6.0, p1.y + (p2.y - p0.y) / 6.0), (p2.x - (p3.x - p1.x) / 6.0, p2.y - (p3.y - p1.y) / 6.0), (p2.x, p2.y)]
        {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    Some((x0, y0, x1, y1))
}

/// How far (`x`, `y`) is from one edge of the ink outline.
fn distance_to_segment(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let len2 = vx * vx + vy * vy;
    if len2 <= f32::EPSILON {
        return (a.0 - x).hypot(a.1 - y);
    }
    let t = (((x - a.0) * vx + (y - a.1) * vy) / len2).clamp(0.0, 1.0);
    (a.0 + vx * t - x).hypot(a.1 + vy * t - y)
}

/// Whether the outline covers a point under SVG's default nonzero winding rule.
pub(crate) fn encloses(ring: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut winding = 0;
    for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
        let cross = (b.0 - a.0) * (y - a.1) - (x - a.0) * (b.1 - a.1);
        if a.1 <= y && b.1 > y && cross > 0.0 {
            winding += 1;
        } else if a.1 > y && b.1 <= y && cross < 0.0 {
            winding -= 1;
        }
    }
    winding != 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Dab, Rgb, Stroke, Tool};

    fn drawn(tool: Tool, points: &[(f32, f32, f32)]) -> Stroke {
        let mut s = Stroke::new(tool, Rgb::BLACK, 6.0);
        for (x, y, p) in points {
            s.dabs.push(Dab::new(*x, *y, *p));
        }
        s
    }

    fn painted(rings: &[Vec<(f32, f32)>], x: f32, y: f32) -> bool {
        rings.iter().any(|r| encloses(r, x, y))
    }

    /// A dash is three widths long with a gap of two widths after it, round ends and all, and
    /// never shorter than 4 points with a gap of 3, so a fine pen's dashes still read as dashes.
    /// A dot is a round dot the width of the pen, two widths from the next. The test works the
    /// places out itself.
    #[test]
    fn a_line_type_cuts_the_stroke_by_its_width() {
        let straight = |width: f32, line: crate::LineType| {
            let mut s = Stroke::new(Tool::Pen, Rgb::BLACK, width);
            s.line = line;
            s.dabs = vec![Dab::new(0.0, 0.0, 1.0), Dab::new(100.0, 0.0, 1.0)];
            s
        };
        let solid = outlines(&straight(2.0, crate::LineType::Solid));
        assert_eq!(solid, vec![outline(&straight(2.0, crate::LineType::Solid))], "a solid stroke is the outline it always was");

        // Width 10: dashes 30 long, gaps 20. The ends are round, so ink shows over -5 to 25 and
        // 45 to 75, and the third dash would start at the very end.
        let wide = outlines(&straight(10.0, crate::LineType::Dashed));
        assert_eq!(wide.len(), 2, "two dashes");
        for x in [15.0, 65.0] {
            assert!(painted(&wide, x, 0.0), "{x} is in a dash");
        }
        for x in [40.0, 90.0] {
            assert!(!painted(&wide, x, 0.0), "{x} is in a gap");
        }

        // Width 1: 3 and 2 are below the least, so dashes of 4 and gaps of 3, starting every 7
        // up to 98: 15 in all. Ink shows over -0.5 to 3.5, then 6.5 to 10.5.
        let fine = outlines(&straight(1.0, crate::LineType::Dashed));
        assert_eq!(fine.len(), 15);
        assert!(painted(&fine, 2.0, 0.0) && !painted(&fine, 5.5, 0.0) && painted(&fine, 9.0, 0.0));

        // Width 4: dots of radius 2 every 8.
        let dots = outlines(&straight(4.0, crate::LineType::Dotted));
        assert_eq!(dots.len(), 13, "a dot at 0, 8, ... 96");
        assert!(painted(&dots, 8.0, 1.5) && painted(&dots, 96.0, 0.0));
        assert!(!painted(&dots, 4.0, 0.0) && !painted(&dots, 8.0, 2.5), "a dot is no wider than the pen");
    }

    /// Cutting a stroke into dashes walks it once: a fine pen's minutes-long line has thousands
    /// of dashes and dots, and looking each one up from the start took seconds.
    #[test]
    fn a_very_long_fine_dotted_line_is_not_slow() {
        let mut s = Stroke::new(Tool::Pen, Rgb::BLACK, 0.4);
        s.line = crate::LineType::Dotted;
        s.dabs = (0..crate::MAX_DABS).map(|i| Dab::new(i as f32 * 0.5, (i as f32 * 0.05).sin() * 30.0, 1.0)).collect();
        let started = std::time::Instant::now();
        let dots = outlines(&s);
        assert_eq!(dots.len(), usize::from(MAX_PATTERN_PIECES));
        let last = dots.last().expect("last dot");
        let end = s.dabs.last().expect("last reading");
        assert!(last.iter().any(|(x, y)| (x - end.x).hypot(y - end.y) < 12.0), "dots cover the end of the path");
        assert!(started.elapsed() < std::time::Duration::from_millis(300), "{:?}", started.elapsed());
    }

    #[test]
    fn minimum_pattern_spacing_scales_with_the_page() {
        for (kind, width) in [(LineType::Dotted, 0.4), (LineType::Dashed, 1.0)] {
            let cuts = |scale| {
                let mut s = Stroke::new(Tool::Pen, Rgb::BLACK, width * scale);
                s.line = kind;
                s.dabs = vec![Dab::new(0.0, 0.0, 1.0), Dab::new(40.0 * scale, 0.0, 1.0)];
                let (mid, left, right) = ribbon_every(&s, STEP);
                pieces(&s, &mid, &left, &right, scale)
            };
            let (page, zoomed) = (cuts(1.0), cuts(2.0));
            assert_eq!(page.len(), zoomed.len());
            assert!(page.len() > 1);
            for (a, b) in page.iter().zip(&zoomed) {
                for (a, b) in [(&a.0[0], &b.0[0]), (a.0.last().expect("end"), b.0.last().expect("end"))] {
                    assert!((a.x - b.x / 2.0).abs() < 0.001);
                }
            }
        }
    }

    /// A brush comes to a point at both ends of the whole stroke, not at each dash.
    #[test]
    fn a_dashed_brush_tapers_over_the_whole_stroke() {
        let mut s = Stroke::new(Tool::BrushPen, Rgb::BLACK, 10.0);
        s.line = crate::LineType::Dashed;
        s.dabs = vec![Dab::new(0.0, 0.0, 1.0), Dab::new(200.0, 0.0, 1.0)];
        let rings = outlines(&s);
        let half_height = |ring: &Vec<(f32, f32)>| ring.iter().map(|p| p.1.abs()).fold(0.0, f32::max);
        assert_eq!(rings.len(), 4);
        assert!(half_height(&rings[0]) < 4.7, "the first dash still starts at the brush's point");
        assert!(half_height(&rings[2]) > 4.9, "a dash in the middle is the full width");
    }

    #[test]
    fn a_wide_highlighter_edge_does_not_fold_back_on_a_shaky_line() {
        // Issue #44: a highlighter drawn left to right by a hand that shakes a little. Each
        // edge must keep going the same way; an edge that steps backwards is a fold, which a
        // see-through highlighter paints twice, and that is the zigzag users saw.
        let mut s = Stroke::new(Tool::Highlighter, Rgb::BLACK, 14.0);
        for i in 0..40 {
            let wobble = [0.0, 0.5, -0.3, 0.4, -0.5][i % 5];
            s.dabs.push(Dab::new(i as f32 * 1.5, 40.0 + wobble, 1.0));
        }
        let folds = |s: &Stroke| {
            let (left, right) = sides(s);
            [left, right].iter().map(|edge| edge.windows(2).filter(|w| w[1].0 < w[0].0 - 0.05).count()).sum::<usize>()
        };
        assert!(folds(&s) > 0, "the shaky readings as they came do fold");
        // As the pen lays it down: settled when lifted, then given its width.
        assert_eq!(folds(&s.clone().settled()), 0, "a settled stroke's edges do not fold");
    }

    #[test]
    fn a_smoothed_line_passes_through_every_reading() {
        let s = drawn(Tool::Pen, &[(0.0, 0.0, 1.0), (20.0, 14.0, 1.0), (40.0, 0.0, 1.0), (60.0, 14.0, 1.0)]);
        let line = centre(&s);
        assert!(line.len() > s.dabs.len() * 4, "it was resampled finely: {} points", line.len());
        for d in &s.dabs {
            let nearest = line.iter().map(|c| (c.x - d.x).hypot(c.y - d.y)).fold(f32::MAX, f32::min);
            assert!(nearest < 0.5, "the curve goes through ({}, {}); nearest point was {nearest}", d.x, d.y);
        }
        // And it never wanders far from the readings it was made from.
        for c in &line {
            let nearest = s.dabs.iter().map(|d| (c.x - d.x).hypot(c.y - d.y)).fold(f32::MAX, f32::min);
            assert!(nearest < 20.0, "the curve stays near the ink: {nearest}");
        }
    }

    #[test]
    fn a_dot_is_a_dot_and_two_readings_are_a_line() {
        let dot = drawn(Tool::Pen, &[(5.0, 5.0, 1.0)]);
        assert_eq!(centre(&dot).len(), 1);
        let ring = outline(&dot);
        assert_eq!(ring.len(), CAP * 2, "a dot is drawn as a ring");
        for (x, y) in &ring {
            let r = (x - 5.0).hypot(y - 5.0);
            assert!((r - 3.0).abs() < 0.01, "every point of the ring is half a width out: {r}");
        }
        assert_eq!(centre(&drawn(Tool::Pen, &[(0.0, 0.0, 1.0), (9.0, 0.0, 1.0)])).len(), 2);
    }

    #[test]
    fn pressing_harder_makes_a_wider_stroke() {
        let pen = drawn(Tool::Pen, &[(0.0, 0.0, 0.1)]);
        assert!(width_at(&pen, 1.0) > width_at(&pen, 0.1), "the pen swells");
        assert!(width_at(&pen, 0.0) > 0.0, "and still marks the page at nothing");
        assert_eq!(width_at(&pen, 1.0), 6.0, "at full pressure it is the width it was given");

        let marker = drawn(Tool::Highlighter, &[(0.0, 0.0, 0.1)]);
        assert_eq!(width_at(&marker, 0.1), width_at(&marker, 1.0), "a highlighter does not thin");

        let pencil = drawn(Tool::Pencil, &[(0.0, 0.0, 0.1)]);
        assert!(width_at(&pencil, 0.2) > width_at(&pen, 0.2), "a pencil varies less than a pen");

        // Turning the pen up lays down more ink for the same press, and down less; full
        // pressure is the pen's full width whatever it is set to.
        let eager = crate::Stroke::with_gain(Tool::Pen, Rgb::BLACK, 6.0, 2.5);
        let shy = crate::Stroke::with_gain(Tool::Pen, Rgb::BLACK, 6.0, 0.4);
        assert!(width_at(&eager, 0.3) > width_at(&pen, 0.3), "turned up, a light press draws more");
        assert!(width_at(&shy, 0.3) < width_at(&pen, 0.3), "turned down, it draws less");
        for s in [&eager, &shy] {
            assert!((width_at(s, 1.0) - 6.0).abs() < 0.01, "a full press is the full width either way");
            assert!(width_at(s, 0.0) > 0.0, "and nothing still marks the page");
        }
    }

    #[test]
    fn an_outline_is_a_closed_ribbon_as_wide_as_the_pressure() {
        // A straight line drawn lightly at one end and hard at the other.
        let s = drawn(Tool::Pen, &[(0.0, 50.0, 0.1), (40.0, 50.0, 0.5), (80.0, 50.0, 1.0)]);
        let ring = outline(&s);
        assert!(ring.len() > 20, "the ribbon has many points: {}", ring.len());

        // Its height at the light end is smaller than at the heavy end.
        let spread = |near: f32| {
            let ys: Vec<f32> = ring.iter().filter(|(x, _)| (x - near).abs() < 3.0).map(|(_, y)| *y).collect();
            let hi = ys.iter().copied().fold(f32::MIN, f32::max);
            let lo = ys.iter().copied().fold(f32::MAX, f32::min);
            hi - lo
        };
        let (light, heavy) = (spread(5.0), spread(75.0));
        assert!(heavy > light * 1.5, "the hard end is much fatter: {light} then {heavy}");
        assert!((heavy - 6.0).abs() < 0.6, "and the hard end is about the full width: {heavy}");

        // Every point of the ribbon is within half a width of the line it was drawn along.
        for (x, y) in &ring {
            assert!((0.0..=80.0).contains(&x.clamp(0.0, 80.0)));
            assert!((y - 50.0).abs() <= 3.2, "the ribbon stays beside the line: {y}");
        }
    }

    /// Issue #217: the reproduction from the report. A wide straight stroke's saved outline
    /// covers whole round lobes at both ends, not lobes with a diagonal chord cut off them.
    #[test]
    fn both_ends_of_a_wide_stroke_are_whole_round_lobes() {
        let mut s = Stroke::new(Tool::Pen, Rgb::BLACK, 40.0);
        s.dabs.push(Dab::new(40.0, 40.0, 1.0));
        s.dabs.push(Dab::new(160.0, 40.0, 1.0));
        let ring = outline(&s);
        // Inside each round end, in all four corners of it, and right out at its tip.
        for (x, y) in [(26.0, 30.0), (26.0, 50.0), (21.0, 40.0), (174.0, 30.0), (174.0, 50.0), (179.0, 40.0)] {
            assert!(encloses(&ring, x, y), "({x}, {y}) is inside a round end of the stroke");
        }
        // And nothing beyond the radius is painted.
        for (x, y) in [(15.0, 40.0), (185.0, 40.0), (25.0, 24.0), (175.0, 56.0)] {
            assert!(!encloses(&ring, x, y), "({x}, {y}) is outside the stroke");
        }
    }

    /// Issue #217: whichever way the pen went and however hard each end was pressed, each
    /// round end starts where the ribbon edge it follows stops, finishes where the next edge
    /// begins, and swings outward, away from the stroke, the whole way round.
    #[test]
    fn the_round_ends_join_the_ribbon_and_bulge_outward_in_every_direction() {
        let lines: [((f32, f32), (f32, f32)); 6] = [
            ((40.0, 40.0), (160.0, 40.0)), // left to right
            ((160.0, 40.0), (40.0, 40.0)), // right to left
            ((50.0, 20.0), (50.0, 140.0)), // down the page
            ((50.0, 140.0), (50.0, 20.0)), // up the page
            ((10.0, 10.0), (90.0, 70.0)),  // a diagonal
            ((90.0, 130.0), (10.0, 20.0)), // the other diagonal, backwards
        ];
        for ((ax, ay), (bx, by)) in lines {
            for (pa, pb) in [(1.0, 1.0), (0.2, 1.0), (1.0, 0.3)] {
                let mut s = Stroke::new(Tool::Pen, Rgb::BLACK, 30.0);
                s.dabs.push(Dab::new(ax, ay, pa));
                s.dabs.push(Dab::new((ax + bx) / 2.0, (ay + by) / 2.0, (pa + pb) / 2.0));
                s.dabs.push(Dab::new(bx, by, pb));
                let what = format!("({ax}, {ay}) at {pa} to ({bx}, {by}) at {pb}");

                let line = centre(&s);
                let (left, right) = sides(&s);
                let ring = outline(&s);
                let n = line.len();
                assert_eq!(ring.len(), 2 * n + 2 * (CAP + 1), "{what}: two edges and two ends");
                let end_cap = &ring[n..n + CAP + 1];
                let start_cap = &ring[2 * n + CAP + 1..];

                let near = |p: (f32, f32), q: (f32, f32)| (p.0 - q.0).hypot(p.1 - q.1) < 0.01;
                assert!(near(end_cap[0], left[n - 1]), "{what}: the far end starts on the left edge: {:?} vs {:?}", end_cap[0], left[n - 1]);
                assert!(near(end_cap[CAP], right[n - 1]), "{what}: and finishes on the right edge: {:?} vs {:?}", end_cap[CAP], right[n - 1]);
                assert!(near(start_cap[0], right[0]), "{what}: the near end starts on the right edge: {:?} vs {:?}", start_cap[0], right[0]);
                assert!(near(start_cap[CAP], left[0]), "{what}: and finishes on the left edge: {:?} vs {:?}", start_cap[CAP], left[0]);

                // Outward is the way the pen was going at the far end, and back the way it
                // came at the near one.
                let (len, ux, uy) = {
                    let (dx, dy) = (bx - ax, by - ay);
                    let len = dx.hypot(dy);
                    (len, dx / len, dy / len)
                };
                assert!(len > 0.0);
                let first = line[0];
                let last = line[n - 1];
                for (cap, at, (ox, oy)) in [(end_cap, last, (ux, uy)), (start_cap, first, (-ux, -uy))] {
                    let r = width_at(&s, at.pressure) / 2.0;
                    for &(x, y) in cap {
                        assert!(((x - at.x).hypot(y - at.y) - r).abs() < 0.01, "{what}: every point of an end is a radius out");
                        let ahead = (x - at.x) * ox + (y - at.y) * oy;
                        assert!(ahead > -0.01, "{what}: no point of an end swings back over the stroke: {ahead}");
                    }
                    let tip = cap[CAP / 2];
                    assert!(near(tip, (at.x + r * ox, at.y + r * oy)), "{what}: the middle of an end is its tip: {tip:?}");
                }
            }
        }
    }

    #[test]
    fn the_eraser_catches_what_it_passes_over_and_nothing_else() {
        let s = drawn(Tool::Pen, &[(0.0, 0.0, 1.0), (100.0, 0.0, 1.0)]);
        assert!(touches(&s, 50.0, 0.0, 1.0), "straight through the middle");
        assert!(touches(&s, 50.0, 3.5, 1.0), "and along its edge, because the line has width");
        assert!(!touches(&s, 50.0, 40.0, 1.0), "well clear of it");
        assert!(!touches(&s, -40.0, 0.0, 1.0), "before it starts");
        assert!(touches(&s, -2.0, 0.0, 3.0), "but a fat eraser reaches the end of it");
        assert!(!touches(&Stroke::default(), 0.0, 0.0, 100.0), "a stroke with no readings is not there");
    }

    #[test]
    fn hit_testing_follows_the_visible_pressure_width_in_either_direction() {
        for reverse in [false, true] {
            let mut stroke = Stroke::new(Tool::Pen, Rgb::BLACK, 40.0);
            stroke.add(Dab::new(0.0, 40.0, 0.0));
            stroke.add(Dab::new(100.0, 40.0, 1.0));
            if reverse {
                stroke.dabs.reverse();
            }
            let ring = outline(&stroke);
            assert!(!encloses(&ring, 10.0, 54.0), "query is outside the visible narrow part");
            assert!(encloses(&ring, 90.0, 54.0), "query is inside the visible thick part");
            assert!(!touches(&stroke, 10.0, 54.0, 3.0), "eraser stays clear of narrow ink, reverse={reverse}");
            assert!(touches(&stroke, 90.0, 54.0, 3.0), "eraser reaches thick ink, reverse={reverse}");
            let mut drawing = crate::Drawing::new(150.0, 90.0);
            drawing.add(stroke);
            assert_eq!(crate::pick::at(&drawing, 10.0, 54.0, 3.0), None, "outside pointer does not select ink");
            assert_eq!(crate::pick::at(&drawing, 90.0, 54.0, 3.0), Some(0), "inside pointer selects ink");
            assert_eq!(drawing.erase_at(10.0, 54.0, 3.0), 0, "outside eraser preserves stroke");
            assert_eq!(drawing.erase_at(90.0, 54.0, 3.0), 1, "inside eraser removes stroke");
        }
    }

    #[test]
    fn hits_include_the_smoothed_curve_dots_caps_and_eraser_radius() {
        let mut curve = drawn(Tool::Pen, &[(0.0, 0.0, 1.0), (40.0, 40.0, 1.0), (80.0, 0.0, 1.0)]);
        curve.width = 1.0;
        let line = centre(&curve);
        let at = line.iter().min_by(|a, b| (a.x - 20.0).abs().total_cmp(&(b.x - 20.0).abs())).expect("curve point");
        assert!(encloses(&outline(&curve), at.x, at.y), "smoothed centre is visible ink");
        assert!(touches(&curve, at.x, at.y, 0.0), "hit follows the curve rather than raw chords");

        for count in [1, 5] {
            let dot = drawn(Tool::Highlighter, &vec![(20.0, 20.0, 1.0); count]);
            assert!(touches(&dot, 20.0, 20.0, 0.0), "stationary readings remain a dot");
            assert!(touches(&dot, 24.0, 20.0, 1.1), "eraser radius reaches the dot edge");
            assert!(!touches(&dot, 25.0, 20.0, 1.0), "eraser clear of dot preserves it");
        }
        let line = drawn(Tool::Highlighter, &[(20.0, 20.0, 1.0), (80.0, 20.0, 1.0)]);
        assert!(touches(&line, 16.0, 20.0, 1.1), "eraser reaches the round start cap");
        assert!(touches(&line, 84.0, 20.0, 1.1), "eraser reaches the round end cap");
        assert!(!touches(&line, 85.0, 20.0, 1.0), "eraser remains outside the round cap");
    }

    #[test]
    fn outline_containment_uses_nonzero_winding_for_retraced_loops() {
        let twice = [(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0), (0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0)];
        assert!(encloses(&twice, 10.0, 10.0), "same-direction loops remain filled as in SVG");
        assert!(!encloses(&twice, 30.0, 10.0), "outside remains empty");
        let cancelling = [(0.0, 0.0), (20.0, 0.0), (20.0, 20.0), (0.0, 20.0), (0.0, 0.0), (0.0, 20.0), (20.0, 20.0), (20.0, 0.0)];
        assert!(!encloses(&cancelling, 10.0, 10.0), "opposite winding cancels");
    }

    #[test]
    fn hit_rejection_preserves_visible_spline_overshoot() {
        let mut stroke = drawn(Tool::Pen, &[(0.0, 0.0, 1.0), (100.0, 0.0, 1.0), (101.0, 0.0, 1.0), (200.0, 200.0, 1.0)]);
        stroke.width = 1.0;
        let curve = centre(&stroke);
        let ring = outline(&stroke);
        let low = curve.iter().find(|point| point.y < -5.0 && encloses(&ring, point.x, point.y)).expect("visible spline overshoot beyond raw bounds");
        assert!(touches(&stroke, low.x, low.y, 0.0), "conservative rejection retains overshoot");
        assert!(!touches(&stroke, -100.0, -100.0, 3.0), "distant miss remains a miss");
    }

    #[test]
    fn a_stroke_of_junk_still_makes_a_shape_and_does_not_hang() {
        let mut s = Stroke::new(Tool::Pen, Rgb::BLACK, 3.0);
        for _ in 0..40 {
            s.dabs.push(Dab::new(7.0, 7.0, 1.0));
        }
        let ring = outline(&s);
        assert!(!ring.is_empty(), "readings all in one place still draw something");
        assert!(ring.iter().all(|(x, y)| x.is_finite() && y.is_finite()), "and nothing came out as a non-number");
        // A tap is many readings in one place; it is a whole dot, not half of one.
        for (x, y) in [(8.3, 7.0), (5.7, 7.0), (7.0, 8.3), (7.0, 5.7)] {
            assert!(encloses(&ring, x, y), "({x}, {y}) is inside the dot");
        }
    }

    /// A straight line from `from` to `to` at one pressure, a reading every two points.
    fn line_of(tool: Tool, width: f32, from: (f32, f32), to: (f32, f32), pressure: f32) -> Stroke {
        let mut s = Stroke::new(tool, Rgb::BLACK, width);
        let n = ((to.0 - from.0).hypot(to.1 - from.1) / 2.0).ceil().max(1.0) as usize;
        for i in 0..=n {
            let t = i as f32 / n as f32;
            s.dabs.push(Dab::new(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t, pressure));
        }
        s
    }

    /// How wide the ribbon is at each point of the smoothed middle.
    fn widths(s: &Stroke) -> Vec<f32> {
        let (left, right) = sides(s);
        left.iter().zip(&right).map(|(l, r)| (l.0 - r.0).hypot(l.1 - r.1)).collect()
    }

    fn middle(w: &[f32]) -> f32 {
        let n = w.len();
        w[n / 3..2 * n / 3].iter().sum::<f32>() / (n / 3).max(1) as f32
    }

    /// Issue #745: a fountain pen has a flat, slanted nib. A stroke drawn across the nib (down and
    /// to the right) is broad and one drawn along it (up and to the right) is a hairline, as with
    /// a calligraphy pen. An ordinary pen's round tip draws both alike.
    #[test]
    fn a_fountain_pen_is_broad_across_its_nib_and_thin_along_it() {
        let across = |tool| middle(&widths(&line_of(tool, 10.0, (0.0, 0.0), (60.0, 60.0), 1.0)));
        let along = |tool| middle(&widths(&line_of(tool, 10.0, (0.0, 60.0), (60.0, 0.0), 1.0)));
        let (broad, thin) = (across(Tool::FountainPen), along(Tool::FountainPen));
        assert!(broad > thin * 3.0, "broad {broad} against hairline {thin}");
        assert!(broad <= 10.0 + 0.01, "never wider than the nib: {broad}");
        let (a, b) = (across(Tool::Pen), along(Tool::Pen));
        assert!((a - b).abs() < 0.01, "a pen draws both ways alike: {a} and {b}");
    }

    /// Issue #745: a brush pen comes to a point at both ends of a stroke, however evenly it is
    /// pressed (a mouse presses evenly), as a loaded brush lifted off the paper does.
    #[test]
    fn a_brush_pen_tapers_to_a_point_at_both_ends() {
        let w = widths(&line_of(Tool::BrushPen, 12.0, (0.0, 0.0), (120.0, 0.0), 1.0));
        let mid = middle(&w);
        let (first, last) = (w[0], w[w.len() - 1]);
        assert!(first < mid * 0.3 && last < mid * 0.3, "pointed ends: {first} and {last} against {mid}");
        let pen = widths(&line_of(Tool::Pen, 12.0, (0.0, 0.0), (120.0, 0.0), 1.0));
        assert!((pen[0] - middle(&pen)).abs() < 0.01, "a pen keeps its width to the end");
        // The ends of the outline are as fine as the ribbon there: no round blob is put back on.
        let ring = outline(&line_of(Tool::BrushPen, 12.0, (0.0, 0.0), (120.0, 0.0), 1.0));
        let left_most = ring.iter().map(|p| p.0).fold(f32::MAX, f32::min);
        assert!(left_most > -2.0, "the brush's start is a point, not a 6-point round cap: {left_most}");
    }

    #[test]
    fn a_two_reading_brush_has_a_full_middle_even_at_coarse_sampling() {
        let s = drawn(Tool::BrushPen, &[(0.0, 0.0, 1.0), (120.0, 0.0, 1.0)]);
        for step in [STEP, 1.0, 200.0] {
            let (_, left, right) = ribbon_every(&s, step);
            let widths: Vec<_> = left.iter().zip(&right).map(|(l, r)| (l.1 - r.1).abs()).collect();
            assert!(widths.first().unwrap() < &(s.width * 0.1));
            assert!(widths.last().unwrap() < &(s.width * 0.1));
            assert!(widths.iter().any(|w| *w >= s.width * 0.99), "step {step}: no full-width middle");
        }
    }

    #[test]
    fn a_stationary_brush_uses_its_peak_pressure_for_the_dot() {
        let repeated = drawn(Tool::BrushPen, &[(10.0, 5.0, 0.3), (10.0, 5.0, 0.9), (10.0, 5.0, 0.2)]);
        let peak = drawn(Tool::BrushPen, &[(10.0, 5.0, 0.9)]);
        assert_eq!(centre(&repeated), centre(&peak));
        assert_eq!(outline(&repeated), outline(&peak));
    }

    #[test]
    fn a_short_brush_taper_scales_with_zoom() {
        let mut s = Stroke::new(Tool::BrushPen, Rgb::BLACK, 1.0);
        let before = nib(&s, Some((1.0, 0.0)), 0.5, 4.0);
        s.width *= 2.0;
        let after = nib(&s, Some((1.0, 0.0)), 1.0, 8.0);
        assert!((before - after).abs() < 0.001);
    }

    /// Issue #745: a pencil's line is grainy: its edge wavers a little along an even stroke, and
    /// never beyond the width it was given. The grain follows the stroke, not the screen, so the
    /// same stroke zoomed in has the same grain, only larger.
    #[test]
    fn a_pencil_line_has_a_grain_that_zooms_with_it() {
        let s = line_of(Tool::Pencil, 6.0, (0.0, 0.0), (120.0, 0.0), 1.0);
        let w = widths(&s);
        let (lo, hi) = w[5..w.len() - 5].iter().fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(*x), hi.max(*x)));
        assert!(hi - lo > 0.4, "the edge wavers: {lo} to {hi}");
        assert!(hi <= 6.0 + 0.01, "never wider than the pencil: {hi}");
        let mut zoomed = s.clone();
        zoomed.width *= 2.0;
        for d in &mut zoomed.dabs {
            (d.x, d.y) = (d.x * 2.0, d.y * 2.0);
        }
        let z = widths(&zoomed);
        // Compare at the same places along the stroke: twice the points, twice the width.
        for (i, wi) in w.iter().enumerate().step_by(7).skip(1) {
            let at = (i as f32 / (w.len() - 1) as f32 * (z.len() - 1) as f32).round() as usize;
            assert!((z[at] - wi * 2.0).abs() < 0.6, "the grain zooms with the stroke at {i}: {wi} and {}", z[at]);
        }
        let pen = widths(&line_of(Tool::Pen, 6.0, (0.0, 0.0), (120.0, 0.0), 1.0));
        let spread = pen.iter().fold(0.0_f32, |m, x| m.max((x - pen[0]).abs()));
        assert!(spread < 0.01, "a pen's edge is clean: {spread}");
    }

    /// The width a stroke can reach, which the eraser's quick reject uses, still holds for every
    /// nib: no point of any ribbon is further from the middle than half of it.
    #[test]
    fn no_nib_reaches_beyond_its_widest() {
        for tool in Tool::ALL {
            for (from, to) in [((0.0, 0.0), (80.0, 30.0)), ((0.0, 80.0), (50.0, 0.0)), ((0.0, 0.0), (0.0, 90.0))] {
                let s = line_of(tool, 9.0, from, to, 0.7);
                let widest = width_at(&s, 1.0);
                assert!(widths(&s).iter().all(|w| *w <= widest + 0.01), "{tool:?} {from:?}->{to:?}");
            }
        }
    }
}
