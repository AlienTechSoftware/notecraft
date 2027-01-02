//! Ink: what a pen leaves on a page.
//!
//! A [`Stroke`] is the readings of one press of the pen to its lift: where the tip was and
//! how hard it was pressed at each reading. A [`Drawing`] is a sheet of them. Nothing here
//! draws anything or knows about a window; the shape of a stroke is handed out as a polygon
//! ([`shape`]) that any painter can fill, and as the SVG it is stored as ([`svg`]).
//!
//! ## Why strokes are stored twice over
//!
//! SVG has no variable-width stroke. The W3C SVG working group has had the request open
//! since 2009 and the answer in every editor is the same: make a filled outline of the
//! ribbon and draw that. So a saved drawing holds the outline, which any browser or editor
//! renders correctly, with no idea it was ever a pen.
//!
//! But an outline is a dead end. Once a stroke is only its outline it cannot be re-smoothed,
//! re-weighted, or partly rubbed out, because the pen's own readings are gone. So the
//! readings are kept too, in our own XML namespace on the same path element, where other
//! programs ignore them and we can read the stroke back. The readings kept are the settled
//! ones: when the pen lifts, the hand's tremor is taken out ([`Stroke::settled`]) and the
//! raw readings are not kept, so a stroke read back is the settled stroke, not the raw
//! input. The owner asked for both and both is what a file carries:
//! [`svg::Flavour::Editable`] writes the readings beside the outline,
//! [`svg::Flavour::Plain`] leaves them out for a drawing that is being sent somewhere else.
//!
//! This is the shape of OneNote's own ink too: its exported ink is InkML, where pressure
//! travels on a channel of its own beside the coordinates. We are not reading its files
//! here; the resemblance is in the idea, which is older than either of us.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![doc(test(attr(deny(warnings))))]

pub mod pick;
pub mod rack;
pub mod recognise;
pub mod ruler;
pub mod scratch;
pub mod shape;
pub mod shapes;
pub mod svg;
pub mod thin;

/// One reading of the pen: where the tip was, and how hard it was pressed there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dab {
    pub x: f32,
    pub y: f32,
    /// 0 to 1. A mouse, and a pen on a platform that reports no pressure, is 1 throughout.
    pub pressure: f32,
}

impl Dab {
    pub fn new(x: f32, y: f32, pressure: f32) -> Self {
        Self { x, y, pressure }.sane()
    }

    /// Replaces anything that is not a finite number, and puts pressure back in range. Ink
    /// arrives from a device driver and from files, so nothing here trusts its input.
    pub fn sane(self) -> Self {
        let n = |v: f32| if v.is_finite() { v.clamp(-1.0e6, 1.0e6) } else { 0.0 };
        Self { x: n(self.x), y: n(self.y), pressure: if self.pressure.is_finite() { self.pressure.clamp(0.0, 1.0) } else { 1.0 } }
    }

    fn distance_to(self, other: Dab) -> f32 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }
}

/// What was drawing. The nibs OneNote offers under its Add button, and what each one
/// means here. They differ in how see-through the ink is, how much of the width the lightest
/// touch still lays down, and the shape of the nib ([`shape::nib`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    /// Opaque, and the width follows the pressure.
    #[default]
    Pen,
    /// See-through and flat: a highlighter does not thin when pressed lightly, and it is
    /// drawn under the words rather than over them.
    Highlighter,
    /// Thin, with less of a swell than the pen, and grainy: its edge wavers where graphite
    /// catches the paper, and the line is a little see-through, as graphite is.
    Pencil,
    /// A split nib: it answers pressure more than a pen does, so a light hand gives a
    /// hairline and a firm one a broad stroke. Its nib is flat and slanted, so a stroke down
    /// and to the right is broad and one up and to the right a hairline, as in calligraphy.
    FountainPen,
    /// A loaded brush: the widest range of all, nearly nothing at a touch, and each stroke
    /// comes to a point at both ends however evenly it is pressed.
    BrushPen,
}

impl Tool {
    /// Every nib, in the order the Draw tab offers them.
    pub const ALL: [Tool; 5] = [Tool::Pen, Tool::Pencil, Tool::FountainPen, Tool::BrushPen, Tool::Highlighter];

    pub fn id(self) -> &'static str {
        match self {
            Tool::Pen => "pen",
            Tool::Highlighter => "highlighter",
            Tool::Pencil => "pencil",
            Tool::FountainPen => "fountain-pen",
            Tool::BrushPen => "brush-pen",
        }
    }

    pub fn parse(id: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|t| t.id() == id.trim())
    }

    pub fn label(self) -> &'static str {
        match self {
            Tool::Pen => "Pen",
            Tool::Highlighter => "Highlighter",
            Tool::Pencil => "Pencil",
            Tool::FountainPen => "Fountain Pen",
            Tool::BrushPen => "Brush Pen",
        }
    }

    /// How see-through the ink is, 0 to 1.
    pub fn opacity(self) -> f32 {
        match self {
            Tool::Pen | Tool::FountainPen | Tool::BrushPen => 1.0,
            Tool::Pencil => 0.85,
            Tool::Highlighter => 0.4,
        }
    }

    /// How much of the width the lightest touch still lays down. A highlighter is a flat
    /// chisel and draws its whole width however it is held; a brush, at the other end,
    /// leaves almost nothing until it is pressed.
    pub fn floor(self) -> f32 {
        match self {
            Tool::Pen => 0.25,
            Tool::Pencil => 0.55,
            Tool::Highlighter => 1.0,
            Tool::FountainPen => 0.15,
            Tool::BrushPen => 0.08,
        }
    }
}

/// How a stroke's line is drawn: whole, in dashes, or in dots. It is how the ink is shown, not
/// ink of its own: the readings stay one unbroken stroke, so it can be rubbed out, picked and
/// restyled like any other, and the gaps still count as the stroke.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LineType {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

impl LineType {
    /// Every line type, in the order the pen editor offers them.
    pub const ALL: [LineType; 3] = [LineType::Solid, LineType::Dashed, LineType::Dotted];

    pub fn id(self) -> &'static str {
        match self {
            LineType::Solid => "solid",
            LineType::Dashed => "dashed",
            LineType::Dotted => "dotted",
        }
    }

    pub fn parse(id: &str) -> Option<LineType> {
        LineType::ALL.into_iter().find(|t| t.id() == id.trim())
    }

    pub fn label(self) -> &'static str {
        match self {
            LineType::Solid => "Solid",
            LineType::Dashed => "Dashed",
            LineType::Dotted => "Dotted",
        }
    }
}

/// A colour as it is written in a file: red, green, blue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub const BLACK: Rgb = Rgb(0x20, 0x20, 0x20);

    /// `#rrggbb`.
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }

    /// Reads `#rrggbb` or `#rgb`. Anything else is `None`.
    pub fn parse(text: &str) -> Option<Rgb> {
        let digits = text.trim().strip_prefix('#')?;
        let byte = |s: &str| u8::from_str_radix(s, 16).ok();
        match digits.len() {
            6 => Some(Rgb(byte(digits.get(0..2)?)?, byte(digits.get(2..4)?)?, byte(digits.get(4..6)?)?)),
            3 => {
                let double = |s: &str| byte(s).map(|v| v * 17);
                Some(Rgb(double(digits.get(0..1)?)?, double(digits.get(1..2)?)?, double(digits.get(2..3)?)?))
            }
            _ => None,
        }
    }
}

/// One press of the pen to its lift.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub tool: Tool,
    pub colour: Rgb,
    /// The width in points at full pressure. The pressure of each reading scales it.
    pub width: f32,
    /// How hard the pen has to be pressed to lay down its full width. Above 1 a light
    /// hand already draws a broad line; below 1 it takes a firm press. The pen's own
    /// readings are kept as they came, and this shapes them when the stroke is drawn, so
    /// a stroke can be re-weighted later without the readings having been thrown away.
    pub gain: f32,
    /// Whether a fountain nib was turned or mirrored onto the opposite diagonal.
    pub fountain_flipped: bool,
    /// Raw distances trimmed from the start and end of a brush stroke, in page points.
    /// Its surviving ribbon keeps the same position in the original taper.
    pub brush_trim: [f32; 2],
    pub dabs: Vec<Dab>,
    /// The group the stroke is in (#738), shared with the strokes and boxes picked up and moved
    /// with it; 0 is none.
    pub group: u32,
    /// Whole, dashed or dotted ([`shape::outlines`]).
    pub line: LineType,
}

impl Default for Stroke {
    fn default() -> Self {
        Self::new(Tool::Pen, Rgb::BLACK, 3.0)
    }
}

/// How far a pen's answer to pressure may be turned up or down.
pub const MIN_GAIN: f32 = 0.3;
pub const MAX_GAIN: f32 = 3.0;

/// The smallest and largest a stroke may be asked to be, in points. A stroke outside this
/// is a file that has been meddled with, or a slider that got away.
pub const MIN_WIDTH: f32 = 0.4;
pub const MAX_WIDTH: f32 = 80.0;

/// No stroke may hold more readings than this. A pen reports about 200 a second, so this is
/// several minutes of one unbroken line, and it stops a damaged file eating the window.
pub const MAX_DABS: usize = 20_000;

/// Nor may a drawing hold more strokes than this.
pub const MAX_STROKES: usize = 20_000;

impl Stroke {
    pub fn new(tool: Tool, colour: Rgb, width: f32) -> Self {
        Self {
            tool,
            colour,
            width: Self::sane_width(width),
            gain: 1.0,
            fountain_flipped: false,
            brush_trim: [0.0; 2],
            dabs: Vec::new(),
            group: 0,
            line: LineType::Solid,
        }
    }

    /// The same, drawn with a pen set to answer pressure more or less readily.
    pub fn with_gain(tool: Tool, colour: Rgb, width: f32, gain: f32) -> Self {
        Self { gain: Self::sane_gain(gain), ..Self::new(tool, colour, width) }
    }

    fn sane_gain(gain: f32) -> f32 {
        if gain.is_finite() { gain.clamp(MIN_GAIN, MAX_GAIN) } else { 1.0 }
    }

    fn sane_width(width: f32) -> f32 {
        if width.is_finite() { width.clamp(MIN_WIDTH, MAX_WIDTH) } else { 3.0 }
    }

    /// Adds a reading, unless it is so close to the last one that it would only add noise.
    /// Returns whether it was kept.
    pub fn add(&mut self, dab: Dab) -> bool {
        let dab = dab.sane();
        if self.dabs.len() >= MAX_DABS {
            return false;
        }
        // A hair's breadth apart is the same place, but a change in pressure is worth
        // keeping even when the pen has not moved: that is a press, and it shows.
        if let Some(last) = self.dabs.last() {
            let still = last.distance_to(dab) < 0.35;
            let same_press = (last.pressure - dab.pressure).abs() < 0.02;
            if still && same_press {
                return false;
            }
        }
        self.dabs.push(dab);
        true
    }

    /// Puts a stroke read from a file back in its senses: a sane width, no silly readings,
    /// and not more of them than anything will draw.
    pub fn sane(mut self) -> Self {
        self.width = Self::sane_width(self.width);
        self.gain = Self::sane_gain(self.gain);
        self.brush_trim =
            if self.tool == Tool::BrushPen { self.brush_trim.map(|d| if d.is_finite() { d.clamp(0.0, 1.0e11) } else { 0.0 }) } else { [0.0; 2] };
        self.dabs.truncate(MAX_DABS);
        for d in &mut self.dabs {
            *d = d.sane();
        }
        self
    }

    pub fn is_empty(&self) -> bool {
        self.dabs.is_empty()
    }

    /// The stroke with the hand's tremor taken out, for when the pen is lifted (issue #44).
    ///
    /// A pen reports where it is to a fraction of a point, and a hand shakes by about that
    /// much. The spline that draws a stroke passes through every reading, so each wobble
    /// became a kink, and on a wide highlighter a kink turns the ribbon's edges into a zigzag.
    /// Each reading between the ends is drawn towards the average of itself and its
    /// neighbours, but never further than a tremor: at most a third of a point, or an eighth of
    /// the stroke's width for a wide one. A deliberate corner moves less than that relative to
    /// its size, so writing keeps its shape. The first and last readings and every pressure
    /// stay exactly as they were.
    #[must_use]
    pub fn settled(mut self) -> Self {
        if self.dabs.len() < 3 {
            return self;
        }
        let limit = (self.width / 8.0).max(0.35);
        for _ in 0..2 {
            let before = self.dabs.clone();
            for (i, dab) in self.dabs.iter_mut().enumerate().skip(1) {
                let (Some(prev), Some(next)) = (before.get(i - 1), before.get(i + 1)) else { continue };
                let (ax, ay) = ((prev.x + 2.0 * dab.x + next.x) / 4.0, (prev.y + 2.0 * dab.y + next.y) / 4.0);
                let (dx, dy) = (ax - dab.x, ay - dab.y);
                let len = dx.hypot(dy);
                let scale = if len > limit { limit / len } else { 1.0 };
                dab.x += dx * scale;
                dab.y += dy * scale;
            }
        }
        self
    }

    /// The box the ink covers, including smoothing and the selected full-width padding.
    /// `None` for a stroke with no readings.
    pub fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        let first = self.dabs.first()?;
        let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
        for d in &self.dabs {
            x0 = x0.min(d.x);
            y0 = y0.min(d.y);
            x1 = x1.max(d.x);
            y1 = y1.max(d.y);
        }
        // Catmull-Rom can bow beyond the readings. Keep the original padding and
        // extrema, but also enclose the same sampled curve that the painter and
        // saved outline use. Dots and two-reading lines need no smoothing.
        if self.dabs.len() >= 3 {
            for d in shape::centre(self) {
                x0 = x0.min(d.x);
                y0 = y0.min(d.y);
                x1 = x1.max(d.x);
                y1 = y1.max(d.y);
            }
        }
        let edge = self.width / 2.0;
        Some((x0 - edge, y0 - edge, x1 + edge, y1 + edge))
    }
}

/// A sheet of ink: the strokes on it, in the order they were drawn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    /// Left edge of the SVG view box in page coordinates.
    pub view_x: f32,
    /// Top edge of the SVG view box in page coordinates.
    pub view_y: f32,
    /// Width of the SVG view box, in points.
    pub width: f32,
    /// Height of the SVG view box, in points.
    pub height: f32,
    pub strokes: Vec<Stroke>,
    /// Receipts kept with the delivered strokes, so a stale page body can finish removing
    /// old references without importing the same sheet again.
    pub migrated_sheets: Vec<(String, String)>,
}

impl Drawing {
    pub fn new(width: f32, height: f32) -> Self {
        Self { view_x: 0.0, view_y: 0.0, width: width.max(1.0), height: height.max(1.0), strokes: Vec::new(), migrated_sheets: Vec::new() }
    }

    /// Sets the SVG view box while keeping all stroke coordinates in page space.
    pub fn set_view_box(&mut self, x: f32, y: f32, width: f32, height: f32) {
        if x.is_finite() && y.is_finite() && width.is_finite() && height.is_finite() {
            self.view_x = x;
            self.view_y = y;
            self.width = width.max(1.0);
            self.height = height.max(1.0);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.strokes.iter().all(Stroke::is_empty)
    }

    /// Adds a stroke, unless it has nothing in it or the sheet is already full.
    pub fn add(&mut self, stroke: Stroke) -> bool {
        self.strokes.len() < MAX_STROKES && self.add_past_limit(stroke)
    }

    /// Adds a stroke just drawn by hand even to a full sheet. Such a sheet cannot be saved, but the
    /// stroke stays on screen, where it can be copied out, instead of vanishing (issue #1259).
    pub fn add_past_limit(&mut self, stroke: Stroke) -> bool {
        if stroke.is_empty() {
            return false;
        }
        let stroke = stroke.sane();
        if let Some((left, top, right, bottom)) = stroke.bounds() {
            let old_right = self.view_x + self.width;
            let old_bottom = self.view_y + self.height;
            self.view_x = self.view_x.min(left);
            self.view_y = self.view_y.min(top);
            self.width = (old_right.max(right) - self.view_x).max(1.0);
            self.height = (old_bottom.max(bottom) - self.view_y).max(1.0);
        }
        self.strokes.push(stroke);
        true
    }

    /// Takes the last stroke off, as Undo does. Returns whether there was one.
    pub fn undo(&mut self) -> bool {
        self.strokes.pop().is_some()
    }

    /// Rubs out every stroke the eraser passes over, and says how many went. `radius` is
    /// how wide the eraser is.
    pub fn erase_at(&mut self, x: f32, y: f32, radius: f32) -> usize {
        let before = self.strokes.len();
        self.strokes.retain(|s| !shape::touches(s, x, y, radius));
        before - self.strokes.len()
    }

    /// The point eraser (issue #545): takes out only the ink within `radius` of (`x`, `y`),
    /// cutting a stroke in two where the eraser crosses it, rather than the whole stroke as
    /// [`Drawing::erase_at`] does. The pieces left keep the stroke's pen, colour, width, gain
    /// and place in the order; a piece too short to be a line is dropped with what was
    /// erased. Returns whether any ink changed.
    pub fn erase_points_at(&mut self, x: f32, y: f32, radius: f32) -> bool {
        if !x.is_finite() || !y.is_finite() || !radius.is_finite() {
            return false;
        }
        let mut changed = false;
        let mut kept = Vec::with_capacity(self.strokes.len());
        for stroke in std::mem::take(&mut self.strokes) {
            if !shape::touches(&stroke, x, y, radius) {
                kept.push(stroke);
                continue;
            }
            let pieces = cut_round(&stroke, x, y, radius.max(0.0) + stroke.width / 2.0);
            if pieces.len() == 1 && pieces[0].dabs == stroke.dabs {
                kept.push(stroke);
                continue;
            }
            changed = true;
            for piece in pieces {
                let brush_trim =
                    if stroke.tool == Tool::BrushPen { [stroke.brush_trim[0] + piece.before, stroke.brush_trim[1] + piece.after] } else { [0.0; 2] };
                kept.push(Stroke { dabs: piece.dabs, brush_trim, ..stroke.clone() });
            }
        }
        self.strokes = kept;
        changed
    }

    /// The box all the ink covers, which may be larger than the sheet if a stroke ran over
    /// the edge. `None` for a drawing with no ink in it.
    ///
    /// The window asks for this every frame, and a stroke's own box follows its smoothed curve,
    /// which is slow to work out for a page of thousands of strokes (35 ms for 7,000). So each
    /// stroke is first boxed cheaply, by the hull its curve stays inside, and the curve itself is
    /// followed only for the strokes whose cheap box could reach past what has been found.
    pub fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        let rough: Vec<Option<[f32; 4]>> = self
            .strokes
            .iter()
            .map(|s| {
                let (x0, y0, x1, y1) = shape::curve_bounds(s)?;
                let rounding = x0.abs().max(y0.abs()).max(x1.abs()).max(y1.abs()).max(1.0) * f32::EPSILON * 8.0;
                let edge = s.width / 2.0 + rounding;
                Some([x0 - edge, y0 - edge, x1 + edge, y1 + edge])
            })
            .collect();
        let mut exact: Vec<Option<Option<[f32; 4]>>> = vec![None; self.strokes.len()];
        let mut found = [0.0f32; 4];
        for (side, out) in found.iter_mut().enumerate() {
            // The left and top are least, the right and bottom greatest: flipped, all four are least.
            let sign = if side < 2 { 1.0 } else { -1.0 };
            let mut order: Vec<(f32, usize)> = rough.iter().enumerate().filter_map(|(i, r)| r.map(|r| (sign * r[side], i))).collect();
            order.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut best = f32::INFINITY;
            for (reach, i) in order {
                if reach >= best {
                    break;
                }
                let Some(slot) = exact.get_mut(i) else { continue };
                let stroke = self.strokes.get(i);
                if let Some(b) = *slot.get_or_insert_with(|| stroke.and_then(Stroke::bounds).map(|b| [b.0, b.1, b.2, b.3])) {
                    best = best.min(sign * b[side]);
                }
            }
            if !best.is_finite() {
                return None;
            }
            *out = sign * best;
        }
        Some((found[0], found[1], found[2], found[3]))
    }
}

struct CutPiece {
    dabs: Vec<Dab>,
    before: f32,
    after: f32,
}

/// The runs of a stroke's readings that lie outside a circle, for the point eraser. Each line
/// from one reading to the next is solved against the circle itself, so where it goes into
/// the circle or comes out of it the run is cut at the edge, however far apart the readings
/// are: a stroke rubbed at its very end is shortened rather than lost, and a long line from
/// the shape tool is cut where the eraser crossed it, not where a sample happened to land.
/// A run of one reading is no line, and is dropped; a stroke that was a single dot outside
/// the circle is kept as it was.
fn cut_round(stroke: &Stroke, x: f32, y: f32, reach: f32) -> Vec<CutPiece> {
    let inside = |d: Dab| (d.x - x).hypot(d.y - y) <= reach;
    if let [only] = stroke.dabs.as_slice() {
        return if inside(*only) { Vec::new() } else { vec![CutPiece { dabs: vec![*only], before: 0.0, after: 0.0 }] };
    }
    let lerp =
        |a: Dab, b: Dab, t: f32| Dab { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t, pressure: a.pressure + (b.pressure - a.pressure) * t };
    // Where the line from `a` to `b` crosses the circle, as the two parameters along it
    // between which it lies inside, when it crosses at all. Solved in f64: readings can be
    // thousands of points apart, and f32 would put the edge in the wrong place.
    let crossings = |a: Dab, b: Dab| -> Option<(f64, f64)> {
        let (vx, vy) = (f64::from(b.x - a.x), f64::from(b.y - a.y));
        let (wx, wy) = (f64::from(a.x - x), f64::from(a.y - y));
        let (qa, qb, qc) = (vx * vx + vy * vy, 2.0 * (vx * wx + vy * wy), wx * wx + wy * wy - f64::from(reach) * f64::from(reach));
        if qa <= 0.0 {
            return None;
        }
        let disc = qb * qb - 4.0 * qa * qc;
        if disc < 0.0 {
            return None;
        }
        let root = disc.sqrt();
        Some(((-qb - root) / (2.0 * qa), (-qb + root) / (2.0 * qa)))
    };
    let mut pieces = Vec::new();
    let mut run: Vec<Dab> = Vec::new();
    // `after` holds the finishing coordinate until total travel is known.
    let finish = |run: &mut Vec<Dab>, pieces: &mut Vec<CutPiece>, before, end| {
        if run.len() >= 2 {
            pieces.push(CutPiece { dabs: std::mem::take(run), before, after: end });
        } else {
            run.clear();
        }
    };
    // A reading in the same place as the one before is kept when its pressure differs, as
    // `Stroke::add` keeps it: that is a press, and it shows.
    let push = |run: &mut Vec<Dab>, d: Dab| {
        if run.last().is_none_or(|last| last.distance_to(d) > 0.01 || (last.pressure - d.pressure).abs() >= 0.02) {
            run.push(d);
        }
    };
    let mut travel = 0.0;
    let mut start = 0.0;
    if let Some(&first) = stroke.dabs.first()
        && !inside(first)
    {
        run.push(first);
    }
    for pair in stroke.dabs.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let span = a.distance_to(b);
        // The cut at parameter `t` along this line, and how far along the stroke it falls.
        let cut = |t: f64| (lerp(a, b, t.clamp(0.0, 1.0) as f32), travel + (t.clamp(0.0, 1.0) as f32) * span);
        match (inside(a), inside(b), crossings(a, b)) {
            // Both ends out, but the line dips through the circle between them: the run
            // ends at the near edge and a new one starts at the far edge.
            (false, false, Some((enter, exit))) if enter >= 0.0 && exit <= 1.0 && enter <= exit => {
                let (near, near_at) = cut(enter);
                push(&mut run, near);
                finish(&mut run, &mut pieces, start, near_at);
                let (far, far_at) = cut(exit);
                start = far_at;
                push(&mut run, far);
                push(&mut run, b);
            }
            // Going in: the run ends at the edge. The entry crossing is the first root.
            (false, true, Some((enter, _))) => {
                let (edge, at) = cut(enter);
                push(&mut run, edge);
                finish(&mut run, &mut pieces, start, at);
            }
            // Coming out: a new run starts at the edge. The exit crossing is the second root.
            (true, false, Some((_, exit))) => {
                let (edge, at) = cut(exit);
                start = at;
                push(&mut run, edge);
                push(&mut run, b);
            }
            // On the edge itself, where the two ways of measuring can disagree by a
            // rounding step: end or start the run at the reading that is inside.
            (false, true, _) => {
                push(&mut run, b);
                finish(&mut run, &mut pieces, start, travel + span);
            }
            (true, false, _) => {
                start = travel;
                push(&mut run, a);
                push(&mut run, b);
            }
            // No crossing the cases above take: the line stays out (the run carries on to
            // `b`), stays in (nothing to keep), or touches the circle only past its ends.
            // A press in one place outside the circle also lands here, and is kept.
            (false, false, _) => push(&mut run, b),
            _ => {}
        }
        travel += span;
    }
    finish(&mut run, &mut pieces, start, travel);
    for piece in &mut pieces {
        piece.after = (travel - piece.after).max(0.0);
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_round_a_drawing_is_the_box_round_its_strokes() {
        // Wavy strokes of many widths, so smoothing bows past the readings at every edge.
        let mut seed = 7u32;
        let mut next = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1u32 << 24) as f32
        };
        for _ in 0..40 {
            let mut drawing = Drawing::default();
            for _ in 0..(1 + (next() * 60.0) as usize) {
                let mut stroke = Stroke::new(Tool::Pen, Rgb::BLACK, 0.5 + next() * 30.0);
                let (x, y) = (next() * 800.0 - 100.0, next() * 1200.0 - 100.0);
                for k in 0..(1 + (next() * 12.0) as usize) {
                    stroke.dabs.push(Dab::new(x + k as f32 * 9.0 + next() * 40.0, y + next() * 60.0 - 30.0, next()));
                }
                drawing.strokes.push(stroke);
            }
            let each = drawing.strokes.iter().filter_map(Stroke::bounds).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)));
            assert_eq!(drawing.bounds(), each);
        }
        assert_eq!(Drawing::default().bounds(), None);
    }

    #[test]
    fn cutting_a_brush_keeps_the_taper_outside_the_eraser() {
        let mut drawing = Drawing::new(200.0, 200.0);
        let mut brush = Stroke::new(Tool::BrushPen, Rgb::BLACK, 12.0);
        brush.dabs = vec![Dab::new(0.0, 20.0, 1.0), Dab::new(120.0, 20.0, 1.0)];
        drawing.add(brush);
        let hit = |d: &Drawing, x, y| d.strokes.iter().any(|stroke| shape::touches(stroke, x, y, 0.0));
        assert!(!hit(&drawing, 8.0, 23.0));
        assert!(hit(&drawing, 100.0, 22.0));
        assert!(drawing.erase_points_at(50.0, 20.0, 5.0));
        assert!(!hit(&drawing, 8.0, 23.0), "cutting the middle added ink near the original tip");
        assert!(hit(&drawing, 100.0, 22.0));
        assert!(!hit(&drawing, 50.0, 20.0));
    }

    /// A line type is how a stroke is drawn, not ink of its own: the point eraser leaves pieces
    /// drawn as the stroke was, and a stroke's gaps still count as the stroke when it is picked.
    #[test]
    fn a_dashed_stroke_cut_in_two_stays_dashed_and_its_gaps_still_pick_it() {
        let mut drawing = Drawing::new(200.0, 100.0);
        let mut stroke = Stroke::new(Tool::Pen, Rgb::BLACK, 2.0);
        stroke.line = LineType::Dashed;
        stroke.dabs = vec![Dab::new(0.0, 20.0, 1.0), Dab::new(160.0, 20.0, 1.0)];
        // Dashes of 6 with gaps of 4: 7 is in the first gap.
        assert!(shape::touches(&stroke, 7.0, 20.0, 0.0), "a gap is still the stroke");
        drawing.add(stroke);
        assert!(drawing.erase_points_at(80.0, 20.0, 5.0));
        assert_eq!(drawing.strokes.len(), 2);
        assert!(drawing.strokes.iter().all(|s| s.line == LineType::Dashed), "both pieces are dashed");
        assert_eq!(Stroke::default().line, LineType::Solid, "a stroke is solid unless it says otherwise");
        for line in LineType::ALL {
            assert_eq!(LineType::parse(line.id()), Some(line));
        }
        assert_eq!(LineType::parse("wavy"), None);
    }

    #[test]
    fn cuts_keep_the_width_of_a_curved_brush_after_saving_and_cutting_again() {
        let (x, y) = (8.0, 21.0);
        let mut drawing = Drawing::new(200.0, 200.0);
        let mut brush = Stroke::new(Tool::BrushPen, Rgb::BLACK, 12.0);
        brush.dabs = [(0.0, 20.0), (x, y), (22.0, 28.0), (38.0, 34.0), (53.0, 32.0), (70.0, 20.0), (100.0, 24.0), (120.0, 20.0)]
            .into_iter()
            .map(|(x, y)| Dab::new(x, y, 1.0))
            .collect();
        drawing.add(brush);
        let width_at_dab = |d: &Drawing| {
            let (centre, left, right) = shape::ribbon_every(&d.strokes[0], 0.34);
            let i = centre.iter().position(|p| (p.x - x).abs() < 0.001 && (p.y - y).abs() < 0.001).expect("original dab");
            (left[i].0 - right[i].0).hypot(left[i].1 - right[i].1)
        };
        let original = width_at_dab(&drawing);
        assert!(drawing.erase_points_at(70.0, 20.0, 5.0));
        assert!((width_at_dab(&drawing) - original).abs() < 0.005);
        let svg = svg::write(&drawing, svg::Flavour::Editable);
        drawing = svg::read(&svg).expect("editable SVG").0;
        assert!((width_at_dab(&drawing) - original).abs() < 0.005);
        assert!(drawing.erase_points_at(38.0, 34.0, 4.0));
        assert!((width_at_dab(&drawing) - original).abs() < 0.005);
    }

    /// Issue #545: the point eraser cuts a stroke where it crosses it, even between readings
    /// far apart, keeps the pieces' pen and order, and leaves ink it does not reach alone; at
    /// either end it shortens the stroke, and a dot under it goes.
    #[test]
    fn the_point_eraser_cuts_only_what_it_touches() {
        let mut d = Drawing::new(300.0, 300.0);
        let mut long = Stroke::new(Tool::Pencil, Rgb(10, 20, 30), 2.0);
        // Two readings 200 points apart: the line between them is crossed in the middle.
        long.dabs = vec![Dab::new(0.0, 50.0, 0.5), Dab::new(200.0, 50.0, 0.5)];
        d.add(long.clone());
        let mut other = Stroke::new(Tool::Pen, Rgb::BLACK, 2.0);
        other.dabs = vec![Dab::new(0.0, 150.0, 0.5), Dab::new(200.0, 150.0, 0.5)];
        d.add(other.clone());
        assert!(d.erase_points_at(100.0, 50.0, 5.0), "it crossed the long line");
        assert_eq!(d.strokes.len(), 3, "two pieces and the line it missed: {:?}", d.strokes);
        let (left, right) = (&d.strokes[0], &d.strokes[1]);
        assert_eq!((left.tool, left.colour, left.width), (Tool::Pencil, Rgb(10, 20, 30), 2.0));
        assert!(left.dabs.iter().all(|p| p.x < 95.0) && left.dabs.last().is_some_and(|p| p.x > 90.0), "{:?}", left.dabs);
        assert!(right.dabs.iter().all(|p| p.x > 105.0) && right.dabs.first().is_some_and(|p| p.x < 110.0), "{:?}", right.dabs);
        assert_eq!(d.strokes[2], other, "the other line is as it was, after the pieces");
        assert!(!d.erase_points_at(100.0, 250.0, 5.0), "nothing there");
        // At the end: the stroke is shorter, not cut.
        assert!(d.erase_points_at(200.0, 150.0, 5.0));
        assert_eq!(d.strokes.len(), 3);
        assert!(d.strokes[2].dabs.iter().all(|p| p.x < 196.0));
        // Rubbed just past its last reading, which alone is under it: shortened, not lost.
        let mut d2 = Drawing::new(300.0, 300.0);
        let mut line = Stroke::new(Tool::Pen, Rgb::BLACK, 2.0);
        line.dabs = vec![Dab::new(0.0, 50.0, 1.0), Dab::new(200.0, 50.0, 1.0)];
        d2.add(line);
        assert!(d2.erase_points_at(202.4, 50.0, 1.5));
        assert_eq!(d2.strokes.len(), 1, "the line is still there");
        let end = d2.strokes[0].dabs.last().copied().expect("an end");
        assert!(end.x > 199.0 && end.x < 200.0, "cut at the edge: {end:?}");
        // A press in one place, away from the rub, keeps its readings as they were.
        let mut d3 = Drawing::new(300.0, 300.0);
        let mut pressed = Stroke::new(Tool::Pen, Rgb::BLACK, 2.0);
        pressed.dabs = vec![Dab::new(0.0, 50.0, 0.2), Dab::new(0.0, 50.0, 1.0), Dab::new(200.0, 50.0, 1.0)];
        d3.add(pressed);
        assert!(d3.erase_points_at(100.0, 50.0, 3.0));
        let left = &d3.strokes[0].dabs;
        assert!(left.len() >= 3 && (left[0].pressure - 0.2).abs() < 1e-6 && (left[1].pressure - 1.0).abs() < 1e-6, "{left:?}");
        // A dot under it goes.
        let mut dot = Stroke::new(Tool::Pen, Rgb::BLACK, 2.0);
        dot.dabs = vec![Dab::new(250.0, 250.0, 0.5)];
        d.add(dot);
        assert!(d.erase_points_at(250.0, 250.0, 3.0));
        assert_eq!(d.strokes.len(), 3);
    }

    #[test]
    fn the_point_eraser_cuts_a_segment_far_longer_than_its_reach() {
        // Two readings 7000 points apart, as a long shape-tool line leaves them. The
        // eraser's reach is 2 (radius 1, width 2), so sampling the line in a bounded
        // number of steps stepped clean over the circle and erased nothing.
        let mut d = Drawing::new(8000.0, 100.0);
        let mut line = Stroke::new(Tool::Pen, Rgb::BLACK, 2.0);
        line.dabs = vec![Dab::new(0.0, 0.0, 1.0), Dab::new(7000.0, 0.0, 1.0)];
        d.add(line);
        assert!(d.erase_points_at(3510.0, 0.0, 1.0), "the eraser was on the ink");
        assert_eq!(d.strokes.len(), 2, "cut in two: {:?}", d.strokes);
        let (left, right) = (&d.strokes[0], &d.strokes[1]);
        assert!(
            left.dabs.iter().all(|p| p.x <= 3508.01) && left.dabs.last().is_some_and(|p| p.x > 3507.0),
            "left piece ends at the edge: {:?}",
            left.dabs
        );
        assert!(
            right.dabs.iter().all(|p| p.x >= 3511.99) && right.dabs.first().is_some_and(|p| p.x < 3513.0),
            "right piece starts at the edge: {:?}",
            right.dabs
        );
        // A long segment the eraser only grazes, and one it misses, behave too.
        let mut d2 = Drawing::new(8000.0, 100.0);
        let mut line2 = Stroke::new(Tool::Pen, Rgb::BLACK, 2.0);
        line2.dabs = vec![Dab::new(0.0, 0.0, 1.0), Dab::new(7000.0, 0.0, 1.0)];
        d2.add(line2);
        assert!(!d2.erase_points_at(3510.0, 50.0, 1.0), "nothing there");
        assert_eq!(d2.strokes.len(), 1);
        assert!(d2.erase_points_at(3510.0, 1.5, 1.0), "the reach grazes the line");
        assert_eq!(d2.strokes.len(), 2);
    }

    #[test]
    fn a_colour_goes_to_a_file_and_comes_back() {
        assert_eq!(Rgb(0x20, 0x20, 0x20).hex(), "#202020");
        assert_eq!(Rgb::parse("#202020"), Some(Rgb(0x20, 0x20, 0x20)));
        assert_eq!(Rgb::parse("#f0a"), Some(Rgb(0xff, 0x00, 0xaa)), "the short form doubles each digit");
        for junk in ["", "#", "202020", "#2020", "#gggggg", "#20202020", "  "] {
            assert_eq!(Rgb::parse(junk), None, "{junk:?} is not a colour");
        }
        // Every colour survives the round trip.
        for c in [Rgb(0, 0, 0), Rgb(255, 255, 255), Rgb(1, 128, 254)] {
            assert_eq!(Rgb::parse(&c.hex()), Some(c));
        }
    }

    #[test]
    fn a_tool_knows_how_it_marks_the_page() {
        for t in Tool::ALL {
            assert_eq!(Tool::parse(t.id()), Some(t), "{} round trips", t.label());
            assert!((0.0..=1.0).contains(&t.opacity()));
            assert!((0.0..=1.0).contains(&t.floor()));
        }
        assert_eq!(Tool::parse("crayon"), None);
        assert_eq!(Tool::ALL.len(), 5, "every nib is offered");
        // The nibs are ordered by how much they answer the pen: a brush most, a
        // highlighter not at all.
        assert!(Tool::BrushPen.floor() < Tool::FountainPen.floor());
        assert!(Tool::FountainPen.floor() < Tool::Pen.floor());
        assert!(Tool::Pen.floor() < Tool::Pencil.floor());
        assert!(Tool::Pencil.floor() < Tool::Highlighter.floor());
        assert!(Tool::Highlighter.opacity() < Tool::Pen.opacity(), "a highlighter is see-through");
        // Graphite is a little see-through, but far less than a highlighter (#745).
        assert!(Tool::Pencil.opacity() < Tool::Pen.opacity() && Tool::Pencil.opacity() > 0.7, "graphite is a little see-through");
        assert_eq!(Tool::Highlighter.floor(), 1.0, "and it is a flat chisel, so pressure does not thin it");
    }

    #[test]
    fn settling_a_stroke_takes_out_tremor_but_keeps_corners_and_ends() {
        // Issue #44: a straight line drawn by a shaking hand.
        let mut shaky = Stroke::new(Tool::Highlighter, Rgb::BLACK, 12.0);
        for i in 0..60 {
            let wobble = if i % 2 == 0 { 0.6 } else { -0.6 };
            shaky.add(Dab::new(i as f32 * 2.0, 50.0 + wobble, 0.7));
        }
        let worst = |s: &Stroke| s.dabs.iter().skip(1).take(s.dabs.len() - 2).map(|d| (d.y - 50.0).abs()).fold(0.0_f32, f32::max);
        let settled = shaky.clone().settled();
        assert!(worst(&settled) < worst(&shaky) / 3.0, "{} then {}", worst(&shaky), worst(&settled));
        assert_eq!(settled.dabs.first(), shaky.dabs.first(), "the start stays put");
        assert_eq!(settled.dabs.last(), shaky.dabs.last(), "the end stays put");
        assert!(settled.dabs.iter().zip(&shaky.dabs).all(|(a, b)| a.pressure == b.pressure), "pressure is untouched");

        // A V written with a fine pen: the corner moves no further than a tremor.
        let mut vee = Stroke::new(Tool::Pen, Rgb::BLACK, 2.0);
        for (x, y) in [(0.0, 0.0), (5.0, 10.0), (10.0, 20.0), (15.0, 10.0), (20.0, 0.0)] {
            vee.add(Dab::new(x, y, 0.5));
        }
        let corner = vee.clone().settled().dabs[2];
        assert!((corner.y - 20.0).abs() <= 0.35 * 2.0 + 1e-4, "{corner:?}");
        // Too short to have a middle: left alone.
        let mut two = Stroke::new(Tool::Pen, Rgb::BLACK, 2.0);
        two.add(Dab::new(0.0, 0.0, 0.5));
        two.add(Dab::new(9.0, 1.0, 0.5));
        assert_eq!(two.clone().settled(), two);
    }

    #[test]
    fn readings_that_say_nothing_new_are_dropped() {
        let mut s = Stroke::new(Tool::Pen, Rgb::BLACK, 3.0);
        assert!(s.add(Dab::new(10.0, 10.0, 0.5)));
        assert!(!s.add(Dab::new(10.1, 10.0, 0.5)), "the pen has not moved and is not pressing differently");
        assert!(s.add(Dab::new(10.1, 10.0, 0.9)), "but a change of pressure in one place is a press");
        assert!(s.add(Dab::new(30.0, 10.0, 0.9)), "and so is moving");
        assert_eq!(s.dabs.len(), 3);
    }

    #[test]
    fn nothing_mad_gets_into_a_stroke() {
        let mut s = Stroke::new(Tool::Pen, Rgb::BLACK, f32::NAN);
        assert_eq!(s.width, 3.0, "a width that is not a number falls back");
        assert_eq!(Stroke::new(Tool::Pen, Rgb::BLACK, 1.0e9).width, MAX_WIDTH);
        assert_eq!(Stroke::new(Tool::Pen, Rgb::BLACK, 0.0).width, MIN_WIDTH);
        s.add(Dab::new(f32::NAN, f32::INFINITY, f32::NAN));
        let d = s.dabs.first().copied().unwrap_or(Dab::new(9.0, 9.0, 9.0));
        assert_eq!((d.x, d.y, d.pressure), (0.0, 0.0, 1.0), "a junk reading is replaced, not kept");

        // A stroke cannot grow without end.
        let mut long = Stroke::default();
        for i in 0..(MAX_DABS + 50) {
            long.add(Dab::new(i as f32, 0.0, 1.0));
        }
        assert_eq!(long.dabs.len(), MAX_DABS);
    }

    #[test]
    fn a_drawing_holds_strokes_and_gives_them_up_again() {
        let mut d = Drawing::new(200.0, 100.0);
        assert!(d.is_empty());
        assert!(!d.add(Stroke::default()), "a stroke with no readings is not ink");

        let mut s = Stroke::new(Tool::Pen, Rgb(255, 0, 0), 4.0);
        s.add(Dab::new(10.0, 10.0, 1.0));
        s.add(Dab::new(50.0, 10.0, 1.0));
        assert!(d.add(s));
        assert!(!d.is_empty());
        assert_eq!(d.bounds(), Some((8.0, 8.0, 52.0, 12.0)), "the box takes in the width of the line");

        assert_eq!(d.erase_at(30.0, 10.0, 2.0), 1, "the eraser passed over it");
        assert!(d.is_empty());
        assert!(!d.undo(), "and there is nothing left to take back");
    }

    #[test]
    fn a_sheet_is_never_nothing_wide() {
        let d = Drawing::new(0.0, -5.0);
        assert!(d.width >= 1.0 && d.height >= 1.0);
    }
}
