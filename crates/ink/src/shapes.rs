//! The regular shapes a pen can draw: a line, a box, a circle, a star.
//!
//! OneNote's Draw tab has a row of them, and a drawn shape there is ink like any other
//! stroke: it can be rubbed out, picked up and moved. NoteCraft does the same, and for
//! the same reason - a shape that is ink needs no second kind of thing on the page, and
//! everything the pen can already do to a stroke works on it the day it is drawn.
//!
//! A flat shape is traced as the dabs of one stroke, from the corner the drag started at to
//! the corner it ended at. The pressure is even along it, because a drawn shape is not a
//! hand stroke and should not thin and thicken as if it were.
//!
//! Axes and the solid shapes (a cube, a cylinder, a cone and the rest) take several lines
//! ([`strokes`]). A solid is drawn as a school drawing shows one: seen from above and to the
//! right, with the edges it hides drawn dashed, each one stroke with a dashed line type. The window
//! keeps a solid's lines together as one group, so they are picked up and moved as one.

use crate::{Dab, Rgb};

/// The shapes offered: the flat ones the ribbon shows, in its order, then the flat ones the
/// pencil case adds, then the solids.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Line,
    Arrow,
    Rectangle,
    RoundedRectangle,
    Square,
    Ellipse,
    Circle,
    Diamond,
    Triangle,
    Star,
    DoubleArrow,
    Parallelogram,
    Trapezoid,
    Pentagon,
    Hexagon,
    Octagon,
    /// Two axes crossing in the middle, an arrow at each end of each.
    Axes,
    /// Three axes from one corner: up, to the right and towards the viewer.
    Axes3d,
    Cube,
    /// A box whose sides follow the drag, so it can be long and flat.
    Cuboid,
    Cylinder,
    Cone,
    Sphere,
    TriangularPrism,
    TriangularPyramid,
    SquarePyramid,
}

impl Shape {
    pub const ALL: [Shape; 26] = [
        Shape::Line,
        Shape::Arrow,
        Shape::Rectangle,
        Shape::RoundedRectangle,
        Shape::Square,
        Shape::Ellipse,
        Shape::Circle,
        Shape::Diamond,
        Shape::Triangle,
        Shape::Star,
        Shape::DoubleArrow,
        Shape::Parallelogram,
        Shape::Trapezoid,
        Shape::Pentagon,
        Shape::Hexagon,
        Shape::Octagon,
        Shape::Axes,
        Shape::Axes3d,
        Shape::Cube,
        Shape::Cuboid,
        Shape::Cylinder,
        Shape::Cone,
        Shape::Sphere,
        Shape::TriangularPrism,
        Shape::TriangularPyramid,
        Shape::SquarePyramid,
    ];

    /// True for the ten the Draw tab's Shapes group shows; the rest are offered by the pencil
    /// case.
    pub fn on_draw_tab(self) -> bool {
        matches!(
            self,
            Shape::Line
                | Shape::Arrow
                | Shape::Rectangle
                | Shape::RoundedRectangle
                | Shape::Square
                | Shape::Ellipse
                | Shape::Circle
                | Shape::Diamond
                | Shape::Triangle
                | Shape::Star
        )
    }

    /// True for a solid: drawn in several lines, its hidden edges dashed.
    pub fn solid(self) -> bool {
        matches!(
            self,
            Shape::Cube
                | Shape::Cuboid
                | Shape::Cylinder
                | Shape::Cone
                | Shape::Sphere
                | Shape::TriangularPrism
                | Shape::TriangularPyramid
                | Shape::SquarePyramid
        )
    }

    /// The name it is stored and scripted by.
    pub fn id(self) -> &'static str {
        match self {
            Shape::Line => "line",
            Shape::Arrow => "arrow",
            Shape::Rectangle => "rectangle",
            Shape::RoundedRectangle => "rounded-rectangle",
            Shape::Square => "square",
            Shape::Ellipse => "ellipse",
            Shape::Circle => "circle",
            Shape::Diamond => "diamond",
            Shape::Triangle => "triangle",
            Shape::Star => "star",
            Shape::DoubleArrow => "double-arrow",
            Shape::Parallelogram => "parallelogram",
            Shape::Trapezoid => "trapezoid",
            Shape::Pentagon => "pentagon",
            Shape::Hexagon => "hexagon",
            Shape::Octagon => "octagon",
            Shape::Axes => "axes",
            Shape::Axes3d => "axes-3d",
            Shape::Cube => "cube",
            Shape::Cuboid => "cuboid",
            Shape::Cylinder => "cylinder",
            Shape::Cone => "cone",
            Shape::Sphere => "sphere",
            Shape::TriangularPrism => "triangular-prism",
            Shape::TriangularPyramid => "triangular-pyramid",
            Shape::SquarePyramid => "square-pyramid",
        }
    }

    /// What the button says.
    pub fn label(self) -> &'static str {
        match self {
            Shape::Line => "Line",
            Shape::Arrow => "Arrow",
            Shape::Rectangle => "Rectangle",
            Shape::RoundedRectangle => "Rounded",
            Shape::Square => "Square",
            Shape::Ellipse => "Ellipse",
            Shape::Circle => "Circle",
            Shape::Diamond => "Diamond",
            Shape::Triangle => "Triangle",
            Shape::Star => "Star",
            Shape::DoubleArrow => "Double Arrow",
            Shape::Parallelogram => "Parallelogram",
            Shape::Trapezoid => "Trapezoid",
            Shape::Pentagon => "Pentagon",
            Shape::Hexagon => "Hexagon",
            Shape::Octagon => "Octagon",
            Shape::Axes => "Axes",
            Shape::Axes3d => "3D Axes",
            Shape::Cube => "Cube",
            Shape::Cuboid => "Cuboid",
            Shape::Cylinder => "Cylinder",
            Shape::Cone => "Cone",
            Shape::Sphere => "Sphere",
            Shape::TriangularPrism => "Triangular Prism",
            Shape::TriangularPyramid => "Triangular Pyramid",
            Shape::SquarePyramid => "Square Pyramid",
        }
    }

    pub fn parse(text: &str) -> Option<Shape> {
        Shape::ALL.into_iter().find(|s| s.id().eq_ignore_ascii_case(text.trim()))
    }

    /// True for the ones that are drawn inside a square, however the drag was shaped.
    fn even(self) -> bool {
        matches!(self, Shape::Square | Shape::Circle | Shape::Star | Shape::Pentagon | Shape::Hexagon | Shape::Octagon | Shape::Cube | Shape::Sphere)
    }

    /// True for a flat shape that comes back to where it started.
    pub fn closed(self) -> bool {
        !self.solid() && !matches!(self, Shape::Line | Shape::Arrow | Shape::DoubleArrow | Shape::Axes | Shape::Axes3d)
    }
}

/// How finely a curve is traced. Enough that a circle the size of a page reads as round,
/// few enough that the file does not carry hundreds of points for one shape.
const ROUND_STEPS: usize = 48;

/// The dabs of the first line of `shape` between the two corners of the drag: the whole of a
/// flat shape, which is drawn in one line. [`strokes`] gives every line of a shape.
///
/// `pressure` is the same at every dab: a drawn shape has an even line, not the swell of a
/// hand stroke. A drag that went nowhere gives no dabs, so a click does not leave a dot.
pub fn trace(shape: Shape, from: (f32, f32), to: (f32, f32), pressure: f32) -> Vec<Dab> {
    strokes(shape, from, to, pressure).into_iter().next().map(|line| line.dabs).unwrap_or_default()
}

/// One line of a drawn shape, one stroke on the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// The dabs along the line.
    pub dabs: Vec<Dab>,
    /// True for an edge a solid hides. The window draws it as one dashed stroke.
    pub hidden: bool,
    /// The colour an axis is drawn in, whatever the pen's ([AXIS_X], [AXIS_Y], [AXIS_Z]);
    /// None for every other line, which takes the pen's.
    pub colour: Option<Rgb>,
}

/// The colours axes are drawn in, as a school drawing gives them: x red, y green, z blue. They are
/// the red, green and blue of the pen colours.
pub const AXIS_X: Rgb = Rgb(0xd0, 0x21, 0x21);
pub const AXIS_Y: Rgb = Rgb(0x16, 0x7f, 0x3d);
pub const AXIS_Z: Rgb = Rgb(0x18, 0x55, 0xc4);

/// Every line of `shape` between the two corners of the drag, one stroke each: one line for a
/// flat shape, several for axes and a solid, whose hidden edges are marked. Empty for a drag
/// that went nowhere.
pub fn strokes(shape: Shape, from: (f32, f32), to: (f32, f32), pressure: f32) -> Vec<Line> {
    let Some(b) = Drag::of(shape, from, to) else { return Vec::new() };
    let mut out: Vec<Line> = outline(shape, &b)
        .into_iter()
        .map(|piece| match piece {
            Piece::Seen(points) => Line { dabs: along(&points, pressure), hidden: false, colour: None },
            Piece::Hidden(points) => Line { dabs: along(&points, pressure), hidden: true, colour: None },
            Piece::Axis(points, colour) => Line { dabs: along(&points, pressure), hidden: false, colour: Some(colour) },
        })
        .collect();
    out.retain(|line| line.dabs.len() >= 2);
    out
}

/// The drag a shape is drawn in: where it began, where it ended (made even for a shape that
/// must be), and the box between the two.
struct Drag {
    from: (f32, f32),
    to: (f32, f32),
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

impl Drag {
    fn of(shape: Shape, from: (f32, f32), to: (f32, f32)) -> Option<Drag> {
        let (x0, y0) = from;
        let (mut x1, mut y1) = to;
        if !x0.is_finite() || !y0.is_finite() || !x1.is_finite() || !y1.is_finite() {
            return None;
        }
        if shape.even() {
            // A square, a circle, a star and the others keep their shape whatever the drag
            // did: the shorter side decides, and the longer one follows the way the drag went.
            let side = (x1 - x0).abs().min((y1 - y0).abs());
            x1 = x0 + side * (x1 - x0).signum();
            y1 = y0 + side * (y1 - y0).signum();
        }
        if (x1 - x0).abs() < 1.0 && (y1 - y0).abs() < 1.0 {
            return None;
        }
        Some(Drag { from, to: (x1, y1), left: x0.min(x1), top: y0.min(y1), right: x0.max(x1), bottom: y0.max(y1) })
    }

    fn width(&self) -> f32 {
        self.right - self.left
    }

    fn height(&self) -> f32 {
        self.bottom - self.top
    }

    fn middle(&self) -> (f32, f32) {
        ((self.left + self.right) / 2.0, (self.top + self.bottom) / 2.0)
    }

    /// How far a solid's back face sits behind its front one, up and to the right.
    fn depth(&self) -> f32 {
        self.width().min(self.height()) * 0.3
    }
}

/// One line of a shape: one that shows, or a hidden edge, drawn dashed.
enum Piece {
    Seen(Vec<(f32, f32)>),
    Hidden(Vec<(f32, f32)>),
    /// An axis, in its own colour.
    Axis(Vec<(f32, f32)>, Rgb),
}

/// The lines of `shape` in the drag `b`, corner by corner.
fn outline(shape: Shape, b: &Drag) -> Vec<Piece> {
    use Piece::{Axis, Hidden, Seen};
    let (left, top, right, bottom) = (b.left, b.top, b.right, b.bottom);
    let (cx, cy) = b.middle();
    let (rx, ry) = (b.width() / 2.0, b.height() / 2.0);
    let d = b.depth();
    match shape {
        Shape::Line => vec![Seen(vec![b.from, b.to])],
        Shape::Arrow => vec![Seen(arrow_points(b.from, b.to))],
        Shape::DoubleArrow => vec![Seen(double_arrow_points(b.from, b.to))],
        Shape::Rectangle | Shape::Square => vec![Seen(vec![(left, top), (right, top), (right, bottom), (left, bottom), (left, top)])],
        Shape::RoundedRectangle => vec![Seen(rounded(left, top, right, bottom))],
        Shape::Ellipse | Shape::Circle => vec![Seen(arc(cx, cy, rx, ry, 0.0, std::f32::consts::TAU, ROUND_STEPS))],
        Shape::Diamond => vec![Seen(vec![(cx, top), (right, cy), (cx, bottom), (left, cy), (cx, top)])],
        Shape::Triangle => vec![Seen(vec![(cx, top), (right, bottom), (left, bottom), (cx, top)])],
        Shape::Star => vec![Seen(star(cx, cy, rx, ry))],
        Shape::Parallelogram => {
            let s = b.width() * 0.25;
            vec![Seen(vec![(left + s, top), (right, top), (right - s, bottom), (left, bottom), (left + s, top)])]
        }
        Shape::Trapezoid => {
            let s = b.width() * 0.2;
            vec![Seen(vec![(left + s, top), (right - s, top), (right, bottom), (left, bottom), (left + s, top)])]
        }
        // A pentagon and a hexagon stand on a point at the top; an octagon has a flat top.
        Shape::Pentagon => vec![Seen(regular(cx, cy, rx, 5, 0.0))],
        Shape::Hexagon => vec![Seen(regular(cx, cy, rx, 6, 0.0))],
        Shape::Octagon => vec![Seen(regular(cx, cy, rx, 8, 0.5))],
        Shape::Axes => vec![Axis(double_arrow_points((left, cy), (right, cy)), AXIS_X), Axis(double_arrow_points((cx, bottom), (cx, top)), AXIS_Y)],
        Shape::Axes3d => {
            let origin = (left + b.width() * 0.35, top + b.height() * 0.6);
            vec![
                // z up, y to the right, x towards the reader.
                Axis(arrow_points(origin, (origin.0, top)), AXIS_Z),
                Axis(arrow_points(origin, (right, origin.1)), AXIS_Y),
                Axis(arrow_points(origin, (left, bottom)), AXIS_X),
            ]
        }
        Shape::Cube | Shape::Cuboid => {
            let (ftl, ftr, fbr, fbl) = ((left, top + d), (right - d, top + d), (right - d, bottom), (left, bottom));
            let (btl, btr, bbr, bbl) = ((left + d, top), (right, top), (right, bottom - d), (left + d, bottom - d));
            vec![
                Seen(vec![ftl, ftr, fbr, fbl, ftl]),
                Seen(vec![ftl, btl, btr, bbr, fbr]),
                Seen(vec![ftr, btr]),
                Hidden(vec![btl, bbl]),
                Hidden(vec![bbl, bbr]),
                Hidden(vec![fbl, bbl]),
            ]
        }
        Shape::TriangularPrism => {
            let (a, bb, c) = ((left, bottom), (right - d, bottom), ((left + right - d) / 2.0, top + d));
            let (a2, b2, c2) = ((left + d, bottom - d), (right, bottom - d), (c.0 + d, top));
            vec![Seen(vec![a, bb, c, a]), Seen(vec![c, c2, b2, bb]), Hidden(vec![a, a2]), Hidden(vec![a2, b2]), Hidden(vec![a2, c2])]
        }
        Shape::SquarePyramid => {
            let (dx, dy) = (b.width() * 0.25, b.height() * 0.2);
            let (a, bb, c, dd, apex) = ((left, bottom), (right - dx, bottom), (right, bottom - dy), (left + dx, bottom - dy), (cx, top));
            vec![Seen(vec![a, bb, c, apex, a]), Seen(vec![apex, bb]), Hidden(vec![c, dd, a]), Hidden(vec![apex, dd])]
        }
        Shape::TriangularPyramid => {
            let dy = b.height() * 0.25;
            let (a, bb, c, apex) =
                ((left, bottom - dy * 0.6), (left + b.width() * 0.45, bottom), (right, bottom - dy), (left + b.width() * 0.5, top));
            vec![Seen(vec![a, bb, c, apex, a]), Seen(vec![apex, bb]), Hidden(vec![a, c])]
        }
        Shape::Cylinder => {
            let e = (b.height() * 0.15).min(b.width() * 0.25);
            let (upper, lower) = (top + e, bottom - e);
            let mut body = vec![(left, upper)];
            body.extend(arc(cx, lower, rx, e, std::f32::consts::PI, 0.0, ROUND_STEPS / 2));
            body.push((right, upper));
            vec![
                Seen(arc(cx, upper, rx, e, 0.0, std::f32::consts::TAU, ROUND_STEPS)),
                Seen(body),
                Hidden(arc(cx, lower, rx, e, std::f32::consts::PI, std::f32::consts::TAU, ROUND_STEPS / 2)),
            ]
        }
        Shape::Cone => {
            let e = (b.height() * 0.15).min(b.width() * 0.25);
            let base = bottom - e;
            let mut body = vec![(cx, top)];
            body.extend(arc(cx, base, rx, e, std::f32::consts::PI, 0.0, ROUND_STEPS / 2));
            body.push((cx, top));
            vec![Seen(body), Hidden(arc(cx, base, rx, e, std::f32::consts::PI, std::f32::consts::TAU, ROUND_STEPS / 2))]
        }
        Shape::Sphere => {
            let e = rx * 0.3;
            vec![
                Seen(arc(cx, cy, rx, ry, 0.0, std::f32::consts::TAU, ROUND_STEPS)),
                Seen(arc(cx, cy, rx, e, std::f32::consts::PI, 0.0, ROUND_STEPS / 2)),
                Hidden(arc(cx, cy, rx, e, std::f32::consts::PI, std::f32::consts::TAU, ROUND_STEPS / 2)),
            ]
        }
    }
}

/// Points along an ellipse from angle `from` to angle `to`, in `steps` steps. Angles go
/// clockwise on the page, which runs downwards: a quarter turn is the bottom.
fn arc(cx: f32, cy: f32, rx: f32, ry: f32, from: f32, to: f32, steps: usize) -> Vec<(f32, f32)> {
    (0..=steps)
        .map(|i| {
            let a = from + (to - from) * i as f32 / steps as f32;
            (cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}

/// A regular polygon of `n` corners on a circle of radius `r`, the first at the top, turned on
/// by `turn` of a side.
fn regular(cx: f32, cy: f32, r: f32, n: usize, turn: f32) -> Vec<(f32, f32)> {
    let step = std::f32::consts::TAU / n as f32;
    (0..=n)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + (i % n) as f32 * step + turn * step;
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// The dabs tracing the straight lines between `points`, corners kept sharp: for a shape that
/// is not one of the drawn set, such as a triangle the pen drew (`recognise`).
pub fn polygon(points: &[(f32, f32)], pressure: f32) -> Vec<Dab> {
    along(points, pressure)
}

/// The dabs along a traced outline: a sample every few points, and each corner repeated.
///
/// A stroke is drawn through its dabs with a curve, which is what makes handwriting look
/// written. A shape must not be rounded off by it: the samples keep the line straight
/// between corners, and a corner repeated three times pulls the curve into a point.
fn along(points: &[(f32, f32)], pressure: f32) -> Vec<Dab> {
    const STEP: f32 = 7.0;
    const CORNER: usize = 3;
    let mut out: Vec<Dab> = Vec::with_capacity(points.len() * 4);
    let mut push = |x: f32, y: f32| out.push(Dab { x, y, pressure });
    for pair in points.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        for _ in 0..CORNER {
            push(x0, y0);
        }
        let length = (x1 - x0).hypot(y1 - y0);
        let steps = (length / STEP).floor() as usize;
        for i in 1..steps {
            let t = i as f32 / steps as f32;
            push(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
        }
    }
    if let Some(&(x, y)) = points.last() {
        for _ in 0..CORNER {
            push(x, y);
        }
    }
    out
}

/// A line with a head on the end, drawn as one stroke that goes up one side of the head
/// and back down the other, the way a pen draws an arrow without leaving the paper.
fn arrow_points(from: (f32, f32), to: (f32, f32)) -> Vec<(f32, f32)> {
    let (x0, y0) = from;
    let (x1, y1) = to;
    let (dx, dy) = (x1 - x0, y1 - y0);
    let length = (dx * dx + dy * dy).sqrt();
    if length < 1.0 {
        return Vec::new();
    }
    let (a, b) = barbs(from, to);
    vec![(x0, y0), (x1, y1), a, (x1, y1), b]
}

/// The two ends of an arrow's head at `to`, for a line coming from `from`. The head is a fifth
/// of the line, within reason, and its barbs stand out at 30 degrees or so: cos and sin of that,
/// near enough for a drawn arrow.
fn barbs(from: (f32, f32), to: (f32, f32)) -> ((f32, f32), (f32, f32)) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx.hypot(dy).max(f32::EPSILON);
    let (ux, uy) = (dx / length, dy / length);
    let head = (length * 0.2).clamp(6.0, 40.0);
    let (bx, by) = (to.0 - ux * head, to.1 - uy * head);
    let (px, py) = (-uy * head * 0.5, ux * head * 0.5);
    ((bx + px, by + py), (bx - px, by - py))
}

/// A line with a head on both ends, in one stroke: round the first head, along the line, and
/// round the second.
fn double_arrow_points(from: (f32, f32), to: (f32, f32)) -> Vec<(f32, f32)> {
    if (to.0 - from.0).hypot(to.1 - from.1) < 1.0 {
        return Vec::new();
    }
    let (a, b) = barbs(to, from);
    let (c, d) = barbs(from, to);
    vec![a, from, b, from, to, c, to, d]
}

/// A rectangle with its corners cut round, traced corner by corner.
fn rounded(left: f32, top: f32, right: f32, bottom: f32) -> Vec<(f32, f32)> {
    let r = ((right - left).abs().min((bottom - top).abs()) * 0.2).clamp(2.0, 40.0);
    let corner = |cx: f32, cy: f32, from: f32| {
        (0..=6).map(move |i| {
            let a = from + i as f32 / 6.0 * std::f32::consts::FRAC_PI_2;
            (cx + r * a.cos(), cy + r * a.sin())
        })
    };
    let mut out: Vec<(f32, f32)> = Vec::with_capacity(32);
    out.push((left + r, top));
    out.push((right - r, top));
    out.extend(corner(right - r, top + r, -std::f32::consts::FRAC_PI_2));
    out.push((right, bottom - r));
    out.extend(corner(right - r, bottom - r, 0.0));
    out.push((left + r, bottom));
    out.extend(corner(left + r, bottom - r, std::f32::consts::FRAC_PI_2));
    out.push((left, top + r));
    out.extend(corner(left + r, top + r, std::f32::consts::PI));
    out.push((left + r, top));
    out
}

/// A five-pointed star inside the box, drawn in one line as a child draws it.
fn star(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<(f32, f32)> {
    let inner = 0.382; // the ratio that makes a five-pointed star look right
    (0..=10)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 / 10.0 * std::f32::consts::TAU;
            let (sx, sy) = if i % 2 == 0 { (rx, ry) } else { (rx * inner, ry * inner) };
            (cx + sx * a.cos(), cy + sy * a.sin())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn box_of(dabs: &[Dab]) -> (f32, f32, f32, f32) {
        let left = dabs.iter().map(|d| d.x).fold(f32::MAX, f32::min);
        let right = dabs.iter().map(|d| d.x).fold(f32::MIN, f32::max);
        let top = dabs.iter().map(|d| d.y).fold(f32::MAX, f32::min);
        let bottom = dabs.iter().map(|d| d.y).fold(f32::MIN, f32::max);
        (left, top, right, bottom)
    }

    fn length(dabs: &[Dab]) -> f32 {
        dabs.windows(2).map(|p| (p[1].x - p[0].x).hypot(p[1].y - p[0].y)).sum()
    }

    /// How far (x, y) is from the segment a to b.
    fn off_segment((x, y): (f32, f32), (ax, ay): (f32, f32), (bx, by): (f32, f32)) -> f32 {
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        (x - ax - t * dx).hypot(y - ay - t * dy)
    }

    #[test]
    fn every_shape_stays_inside_the_drag() {
        for shape in Shape::ALL {
            let lines = strokes(shape, (10.0, 20.0), (110.0, 120.0), 0.6);
            assert!(!lines.is_empty() && lines.iter().all(|l| l.dabs.len() >= 2), "{}: every line of a shape has a length", shape.id());
            assert_eq!(lines.iter().any(|l| l.hidden), shape.solid(), "{}: a solid hides an edge, a flat shape none", shape.id());
            let all: Vec<Dab> = lines.into_iter().flat_map(|l| l.dabs).collect();
            let (left, top, right, bottom) = box_of(&all);
            assert!(
                left >= 9.9 && top >= 19.9 && right <= 110.1 && bottom <= 120.1,
                "{} stays in the drag: {left},{top} {right},{bottom}",
                shape.id()
            );
            assert!(all.iter().all(|d| (d.pressure - 0.6).abs() < 0.001), "{}: an even line", shape.id());
            // It fills the drag too: no shape is drawn as a speck in one corner of it.
            assert!(right - left >= 60.0 && bottom - top >= 60.0, "{} fills its drag: {left},{top} {right},{bottom}", shape.id());
        }
    }

    #[test]
    fn flat_shapes_are_one_line_and_solid_ones_are_several() {
        for shape in Shape::ALL {
            let lines = strokes(shape, (0.0, 0.0), (120.0, 90.0), 0.5);
            let several = shape.solid() || matches!(shape, Shape::Axes | Shape::Axes3d);
            assert_eq!(lines.len() > 1, several, "{}: {} lines", shape.id(), lines.len());
            if !several {
                assert_eq!(lines[0].dabs, trace(shape, (0.0, 0.0), (120.0, 90.0), 0.5), "{}: the one line is the traced one", shape.id());
            }
        }
        assert!(Shape::ALL.iter().filter(|s| s.solid()).count() == 8, "eight solid shapes");
    }

    /// A cube is seen from above and to the right: nine edges show, and the three that meet at
    /// the hidden back corner are dashed. The test works the corners out itself: a drag from
    /// (0, 0) to (100, 100) gives a side of 100 and a depth of 30.
    #[test]
    fn a_cube_shows_its_hidden_edges_dashed() {
        let lines = strokes(Shape::Cube, (0.0, 0.0), (100.0, 100.0), 0.5);
        let hidden = [((30.0, 0.0), (30.0, 70.0)), ((30.0, 70.0), (100.0, 70.0)), ((0.0, 100.0), (30.0, 70.0))];
        let on_hidden = |d: &Dab| hidden.iter().any(|(a, b)| off_segment((d.x, d.y), *a, *b) < 0.5);
        let (dashed, solid): (Vec<&Line>, Vec<&Line>) = lines.iter().partition(|l| l.hidden);
        assert_eq!(dashed.len(), 3, "one whole line per hidden edge, dashed by its line type");
        assert!(dashed.iter().all(|l| l.dabs.iter().all(on_hidden)), "hidden lines lie on hidden edges");
        let drawn: f32 = dashed.iter().map(|l| length(&l.dabs)).sum();
        let hidden_length = 70.0 + 70.0 + 30.0 * std::f32::consts::SQRT_2;
        assert!((drawn - hidden_length).abs() < 1.0, "each hidden edge is one full line: {drawn} against {hidden_length}");
        // The front face, the top and the right side are solid lines, none of them on a hidden edge.
        let visible: f32 = solid.iter().map(|l| length(&l.dabs)).sum();
        let edges = 4.0 * 70.0 + 2.0 * 70.0 + 3.0 * 30.0 * std::f32::consts::SQRT_2;
        assert!((visible - edges).abs() < 1.0, "nine edges, each drawn once: {visible} against {edges}");
        assert!(solid.iter().all(|l| !l.dabs.iter().all(on_hidden)));
    }

    /// Axes are drawn in the colours a school drawing gives them: x red, y green, z blue. Flat
    /// axes have x across and y up; 3D axes have z up, y to the right and x coming towards the
    /// reader, down and to the left. Every other line keeps the pen's colour.
    #[test]
    fn each_axis_has_its_own_colour() {
        let lines = strokes(Shape::Axes, (0.0, 0.0), (100.0, 100.0), 0.5);
        let colour_along = |wide: bool| {
            lines
                .iter()
                .find(|l| {
                    let (left, top, right, bottom) = box_of(&l.dabs);
                    (right - left > bottom - top) == wide
                })
                .and_then(|l| l.colour)
        };
        assert_eq!(colour_along(true), Some(AXIS_X), "x runs across, in red");
        assert_eq!(colour_along(false), Some(AXIS_Y), "y runs up, in green");

        // The 3D axes meet at (35, 60) in a drag from (0, 0) to (100, 100). Each line's tip is the
        // dab furthest from there.
        let lines = strokes(Shape::Axes3d, (0.0, 0.0), (100.0, 100.0), 0.5);
        let tip = |l: &Line| {
            l.dabs.iter().map(|d| (d.x - 35.0, d.y - 60.0)).fold((0.0f32, 0.0f32), |far, p| if p.0.hypot(p.1) > far.0.hypot(far.1) { p } else { far })
        };
        let colour_towards = |dx: f32, dy: f32| {
            lines
                .iter()
                .find(|l| {
                    let (x, y) = tip(l);
                    x * dx + y * dy > 20.0
                })
                .and_then(|l| l.colour)
        };
        assert_eq!(colour_towards(0.0, -1.0), Some(AXIS_Z), "z points up, in blue");
        assert_eq!(colour_towards(1.0, 0.0), Some(AXIS_Y), "y points right, in green");
        assert_eq!(colour_towards(-0.7, 0.7), Some(AXIS_X), "x comes towards the reader, in red");

        for shape in Shape::ALL.into_iter().filter(|s| !matches!(s, Shape::Axes | Shape::Axes3d)) {
            assert!(strokes(shape, (0.0, 0.0), (100.0, 80.0), 0.5).iter().all(|l| l.colour.is_none()), "{shape:?} keeps the pen's colour");
        }
    }

    #[test]
    fn a_regular_polygon_has_its_corners_on_one_circle() {
        for (shape, n) in [(Shape::Pentagon, 5), (Shape::Hexagon, 6), (Shape::Octagon, 8)] {
            // Dragged long and low, it is still regular: the shorter side decides.
            let line = trace(shape, (0.0, 0.0), (300.0, 100.0), 0.5);
            let mut corners: Vec<(f32, f32)> = Vec::new();
            for d in &line {
                if !corners.iter().any(|c| (c.0 - d.x).hypot(c.1 - d.y) < 0.5) && line.iter().filter(|e| e.x == d.x && e.y == d.y).count() >= 3 {
                    corners.push((d.x, d.y));
                }
            }
            assert_eq!(corners.len(), n, "{}: {corners:?}", shape.id());
            let (cx, cy) = (corners.iter().map(|c| c.0).sum::<f32>() / n as f32, corners.iter().map(|c| c.1).sum::<f32>() / n as f32);
            let r: Vec<f32> = corners.iter().map(|c| (c.0 - cx).hypot(c.1 - cy)).collect();
            assert!(r.iter().all(|r0| (r0 - r[0]).abs() < 0.5), "{}: corners at {r:?} from the middle", shape.id());
        }
    }

    #[test]
    fn every_shape_stays_inside_the_drag_and_flat_ones_are_drawn_in_one_line() {
        for shape in Shape::ALL.into_iter().filter(|s| !s.solid() && !matches!(s, Shape::Axes | Shape::Axes3d)) {
            let dabs = trace(shape, (10.0, 20.0), (110.0, 120.0), 0.6);
            assert!(dabs.len() >= 2, "{}: a shape has a line to it", shape.id());
            let (left, top, right, bottom) = box_of(&dabs);
            assert!(
                left >= 9.9 && top >= 19.9 && right <= 110.1 && bottom <= 120.1,
                "{} stays in the drag: {left},{top} {right},{bottom}",
                shape.id()
            );
            assert!(dabs.iter().all(|d| (d.pressure - 0.6).abs() < 0.001), "{}: an even line", shape.id());
            if shape.closed() {
                let (first, last) = (dabs[0], dabs[dabs.len() - 1]);
                assert!((first.x - last.x).abs() < 0.5 && (first.y - last.y).abs() < 0.5, "{} comes back to where it started", shape.id());
            }
        }
    }

    #[test]
    fn a_square_a_circle_and_a_star_are_even_however_the_drag_went() {
        for shape in [Shape::Square, Shape::Circle] {
            let dabs = trace(shape, (0.0, 0.0), (200.0, 50.0), 0.5);
            let (left, top, right, bottom) = box_of(&dabs);
            let (w, h) = (right - left, bottom - top);
            assert!((w - h).abs() < 1.0, "{}: {w} by {h} is not even", shape.id());
        }
        // A star is drawn in an even circle, but its own box is not square: the top point
        // reaches the edge and the bottom two do not. What matters is that the drag's
        // longer side did not stretch it.
        let star = trace(Shape::Star, (0.0, 0.0), (200.0, 50.0), 0.5);
        let (left, top, right, bottom) = box_of(&star);
        assert!(right - left <= 50.5 && bottom - top <= 50.5, "the star kept to the shorter side: {left},{top} {right},{bottom}");
        // And the shorter side follows the way the drag went, up and to the left as well.
        let up = trace(Shape::Square, (100.0, 100.0), (20.0, 0.0), 0.5);
        let (left, top, right, bottom) = box_of(&up);
        assert!((right - left - 80.0).abs() < 1.0 && (bottom - top - 80.0).abs() < 1.0, "{left},{top} {right},{bottom}");
        assert!(right <= 100.5 && bottom <= 100.5, "drawn up and to the left of where it started");
    }

    #[test]
    fn a_drag_that_went_nowhere_leaves_nothing() {
        for shape in Shape::ALL {
            assert!(strokes(shape, (5.0, 5.0), (5.4, 5.2), 0.5).is_empty(), "{}: a click is not a shape", shape.id());
        }
        assert!(strokes(Shape::Cube, (f32::NAN, 0.0), (10.0, 10.0), 0.5).is_empty(), "nonsense in, nothing out");
        assert!(trace(Shape::Line, (f32::NAN, 0.0), (10.0, 10.0), 0.5).is_empty(), "nonsense in, nothing out");
    }

    #[test]
    fn shapes_are_named_the_same_way_coming_and_going() {
        for shape in Shape::ALL {
            assert_eq!(Shape::parse(shape.id()), Some(shape));
            assert_eq!(Shape::parse(&shape.id().to_uppercase()), Some(shape));
        }
        let ids: std::collections::HashSet<&str> = Shape::ALL.iter().map(|s| s.id()).collect();
        assert_eq!(ids.len(), Shape::ALL.len(), "no two shapes share a name");
        assert_eq!(Shape::parse("hexagon"), Some(Shape::Hexagon));
        assert_eq!(Shape::parse("dodecahedron"), None);
    }
}
