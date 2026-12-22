//! Handwriting and drawings.
//!
//! [MS-ONE] does not describe ink. The object types and property ids here were corroborated
//! from public parser source (onenote.rs) and checked against real files; no implementation
//! code is copied. What the path holds is published by Microsoft elsewhere: the signed
//! multi-byte numbers of Ink Serialized Format, the packet property GUIDs of the Tablet PC
//! API (X, Y, normal pressure) and COLORREF. Recorded in
//! `docs/research/onenote-file-format/ink.md`.

use crate::guid::CompactId;
use crate::props::{PropertySet, Value};
use crate::store::{Object, ObjectSpace};

const INK_CONTAINER: u32 = 0x0014;
const INK_DATA_NODE: u32 = 0x003B;
const INK_STROKE_NODE: u32 = 0x0047;
const STROKE_PROPERTIES_NODE: u32 = 0x0048;

const ELEMENT_CHILD_NODES: u32 = 0x2400_1C20;
const CONTENT_CHILD_NODES: u32 = 0x2400_1C1F;
const OFFSET_HORIZ: u32 = 0x1400_1C14;
const OFFSET_VERT: u32 = 0x1400_1C15;
const INK_DATA: u32 = 0x2000_3415;
const INK_STROKES: u32 = 0x2400_3416;
const INK_SCALING_X: u32 = 0x1400_1C46;
const INK_SCALING_Y: u32 = 0x1400_1C47;
const INK_STROKE_PROPERTIES: u32 = 0x2000_3409;
const INK_PATH: u32 = 0x1C00_340B;
const INK_DIMENSIONS: u32 = 0x1C00_340A;
const INK_HEIGHT: u32 = 0x1400_340C;
const INK_WIDTH: u32 = 0x1400_340D;
const INK_COLOR: u32 = 0x1400_340F;
const INK_IGNORE_PRESSURE: u32 = 0x0800_3411;
const INK_RASTER_OPERATION: u32 = 0x0C00_3413;
const INK_TRANSPARENCY: u32 = 0x0C00_3414;

// Packet property GUIDs of the Tablet PC API, as the bytes lie in the file.
const DIMENSION_X: [u8; 16] = guid(0x598A_6A8F, 0x52C0, 0x4BA0, [0x93, 0xAF, 0xAF, 0x35, 0x74, 0x11, 0xA5, 0x61]);
const DIMENSION_Y: [u8; 16] = guid(0xB53F_9F75, 0x04E0, 0x4498, [0xA7, 0xEE, 0xC3, 0x0D, 0xBB, 0x5A, 0x90, 0x11]);
const DIMENSION_PRESSURE: [u8; 16] = guid(0x7307_502D, 0xF9F4, 0x4E18, [0xB3, 0xF2, 0x2C, 0xE1, 0xB1, 0xA3, 0x61, 0x0C]);

const fn guid(a: u32, b: u16, c: u16, d: [u8; 8]) -> [u8; 16] {
    let a = a.to_le_bytes();
    let b = b.to_le_bytes();
    let c = c.to_le_bytes();
    [a[0], a[1], a[2], a[3], b[0], b[1], c[0], c[1], d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]]
}

/// One dimension record: GUID, lower limit, upper limit, unit, resolution.
const DIMENSION_RECORD: usize = 32;
/// Ink units in half an inch (the unit of OneNote's page offsets), when a record names none:
/// 0.01 mm each.
const DEFAULT_PER_HALF_INCH: f32 = 1270.0;
/// The pen width when a stroke says none, in half-inches: about half a millimetre.
const DEFAULT_WIDTH: f32 = 50.0 / DEFAULT_PER_HALF_INCH;
const RASTER_MASK_PEN: u64 = 9;
const MAX_DEPTH: usize = 24;
/// How many nodes the walk looks at, at most. The depth alone does not bound it: a damaged
/// file whose nodes list themselves, or one child many times, would have the walk go round
/// the same nodes more times than there are atoms.
const MAX_NODES: usize = 200_000;
const MAX_STROKES: usize = 200_000;
const MAX_POINTS: usize = 4_000_000;

/// One reading of the pen. Positions are in half-inches from the page's origin, the unit
/// OneNote places everything else on a page in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InkPoint {
    pub x: f32,
    pub y: f32,
    /// 0 to 1, or `None` when the stroke carries no pressure.
    pub pressure: Option<f32>,
}

/// One stroke, from pen down to pen up.
#[derive(Clone, Debug, PartialEq)]
pub struct InkStroke {
    pub points: Vec<InkPoint>,
    /// Red, green, blue. `None` is OneNote's automatic colour.
    pub colour: Option<(u8, u8, u8)>,
    /// The nib's width, in half-inches.
    pub width: f32,
    /// Drawn see-through, as a highlighter is.
    pub highlighter: bool,
}

/// The ink of a page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ink {
    pub strokes: Vec<InkStroke>,
    /// Strokes or drawings that were there and could not be read, so an import can say so.
    pub unread: usize,
    /// The walk stopped at its depth or node limit, so ink below where it stopped, if any, was
    /// not looked at. An import says so, as it does for strokes it could not read.
    pub cut_short: bool,
}

/// Gathers the ink under a page node, wherever it sits: on the page itself, in a group of
/// drawings, or inside an outline.
pub(crate) fn of_page(space: &ObjectSpace, page: &PropertySet) -> Ink {
    of_page_within(space, page, MAX_DEPTH, MAX_NODES)
}

/// [`of_page`] with the walk's limits given: how deep it goes and how many references it
/// follows, at most.
fn of_page_within(space: &ObjectSpace, page: &PropertySet, max_depth: usize, max_nodes: usize) -> Ink {
    let mut reader = Reader { space, ink: Ink::default(), points: 0, nodes: 0, max_depth, max_nodes };
    for id in page.object_ids(ELEMENT_CHILD_NODES) {
        reader.walk(*id, (0.0, 0.0), 0);
    }
    reader.ink
}

struct Reader<'a> {
    space: &'a ObjectSpace,
    ink: Ink,
    points: usize,
    nodes: usize,
    max_depth: usize,
    max_nodes: usize,
}

impl Reader<'_> {
    /// `origin` is the sum of the offsets above this node.
    fn walk(&mut self, id: CompactId, origin: (f32, f32), depth: usize) {
        // Every reference followed counts, found or not: a list of references to nothing
        // would otherwise cost nothing against the limit and could be walked over and over.
        self.nodes += 1;
        if self.nodes > self.max_nodes {
            self.ink.cut_short = true;
            return;
        }
        let space = self.space;
        let Some(object) = space.object(id) else { return };
        let Some(props) = object.props() else { return };
        if depth > self.max_depth {
            self.ink.cut_short = true;
            return;
        }
        let origin = (origin.0 + float(props, OFFSET_HORIZ).unwrap_or(0.0), origin.1 + float(props, OFFSET_VERT).unwrap_or(0.0));
        if object.kind() == INK_CONTAINER
            && let Some(data) = props.object_ids(INK_DATA).first()
        {
            self.drawing(props, *data, origin);
        }
        for list in [ELEMENT_CHILD_NODES, CONTENT_CHILD_NODES] {
            for child in props.object_ids(list) {
                if self.nodes >= self.max_nodes {
                    self.ink.cut_short = true;
                    return;
                }
                self.walk(*child, origin, depth + 1);
            }
        }
    }

    fn drawing(&mut self, container: &PropertySet, data: CompactId, origin: (f32, f32)) {
        let space = self.space;
        let Some(node) = space.object(data).filter(|o| o.kind() == INK_DATA_NODE).and_then(Object::props) else {
            self.ink.unread += 1;
            return;
        };
        let scale = |id| float(container, id).filter(|v| *v > 0.0).unwrap_or(1.0);
        let scale = (scale(INK_SCALING_X), scale(INK_SCALING_Y));
        // A stroke that cannot be read is remembered for this drawing: a list naming
        // it a hundred thousand times must not parse its path a hundred thousand times.
        let mut unreadable: std::collections::BTreeSet<(u32, u8)> = std::collections::BTreeSet::new();
        for id in node.object_ids(INK_STROKES) {
            // Every stroke reference counts against the walk budget, read or not, as
            // every other reference does: an unreadable stroke never trips the stroke
            // or point limits, so without this the list could be walked without end.
            self.nodes += 1;
            if self.nodes > self.max_nodes {
                self.ink.cut_short = true;
                break;
            }
            if unreadable.contains(&(id.index, id.n)) {
                self.ink.unread += 1;
                continue;
            }
            let full = self.ink.strokes.len() >= MAX_STROKES || self.points >= MAX_POINTS;
            let stroke = space
                .object(*id)
                .filter(|o| !full && o.kind() == INK_STROKE_NODE)
                .and_then(Object::props)
                .and_then(|stroke| stroke_of(space, stroke, scale, origin));
            match stroke {
                Some(stroke) => {
                    self.points += stroke.points.len();
                    self.ink.strokes.push(stroke);
                }
                None => {
                    if !full {
                        unreadable.insert((id.index, id.n));
                    }
                    self.ink.unread += 1;
                }
            }
        }
    }
}

/// What a dimension record says about one of the values of a path.
struct Dimension {
    id: [u8; 16],
    lower: i32,
    upper: i32,
    per_half_inch: f32,
}

fn dimensions(bytes: &[u8]) -> Vec<Dimension> {
    bytes
        .as_chunks::<DIMENSION_RECORD>()
        .0
        .iter()
        .filter_map(|record| {
            let word = |at: usize| record.get(at..at + 4).and_then(|b| <[u8; 4]>::try_from(b).ok());
            let resolution = f32::from_le_bytes(word(28)?);
            // Units of Ink Serialized Format: 1 is inches, 2 is centimetres.
            let per_half_inch = match u32::from_le_bytes(word(24)?) {
                1 => resolution * 0.5,
                2 => resolution * 1.27,
                _ => 0.0,
            };
            Some(Dimension {
                id: record.get(..16).and_then(|b| <[u8; 16]>::try_from(b).ok())?,
                lower: i32::from_le_bytes(word(16)?),
                upper: i32::from_le_bytes(word(20)?),
                per_half_inch: if per_half_inch.is_finite() && per_half_inch > 0.0 { per_half_inch } else { DEFAULT_PER_HALF_INCH },
            })
        })
        .collect()
}

fn stroke_of(space: &ObjectSpace, stroke: &PropertySet, scale: (f32, f32), origin: (f32, f32)) -> Option<InkStroke> {
    let pen = stroke
        .object_ids(INK_STROKE_PROPERTIES)
        .first()
        .and_then(|id| space.object(*id))
        .filter(|o| o.kind() == STROKE_PROPERTIES_NODE)
        .and_then(Object::props)?;
    let dims = dimensions(pen.bytes(INK_DIMENSIONS)?);
    let at = |id: [u8; 16]| dims.iter().position(|d| d.id == id);
    let (x, y) = (at(DIMENSION_X)?, at(DIMENSION_Y)?);
    let values = path(stroke.bytes(INK_PATH)?)?;
    if !values.len().is_multiple_of(dims.len()) {
        return None;
    }
    let count = values.len() / dims.len();
    if count == 0 {
        return None;
    }
    // The path holds all of one dimension, then all of the next, each as a first value and
    // the differences that follow it.
    let run = |dimension: usize| {
        values.iter().skip(dimension * count).take(count).scan(0i64, |sum, step| {
            *sum = sum.saturating_add(*step);
            Some(*sum)
        })
    };
    let units_x = dims.get(x)?.per_half_inch;
    let units_y = dims.get(y)?.per_half_inch;
    let pressure = at(DIMENSION_PRESSURE).filter(|_| pen.bool(INK_IGNORE_PRESSURE) != Some(true)).and_then(|p| {
        // From the dimension's lower limit to its upper one, which need not start at 0.
        let d = dims.get(p)?;
        let (lower, span) = (d.lower as f32, d.upper as f32 - d.lower as f32);
        (span > 0.0).then(|| run(p).map(|v| ((v as f32 - lower) / span).clamp(0.0, 1.0)).collect::<Vec<_>>())
    });
    let points = run(x)
        .zip(run(y))
        .enumerate()
        .map(|(i, (px, py))| InkPoint {
            x: origin.0 + px as f32 * scale.0 / units_x,
            y: origin.1 + py as f32 * scale.1 / units_y,
            pressure: pressure.as_ref().and_then(|p| p.get(i).copied()),
        })
        .collect();
    let width = [INK_WIDTH, INK_HEIGHT]
        .into_iter()
        .filter_map(|id| float(pen, id))
        .filter(|v| *v > 0.0)
        .reduce(f32::max)
        .map_or(DEFAULT_WIDTH, |v| v / units_x)
        * stretch(scale);
    // COLORREF: red in the low byte. A high byte of 0xFF is "automatic".
    let colour = pen.number(INK_COLOR).and_then(|v| {
        let [r, g, b, auto] = u32::try_from(v).ok()?.to_le_bytes();
        (auto != 0xFF).then_some((r, g, b))
    });
    let highlighter = pen.number(INK_RASTER_OPERATION) == Some(RASTER_MASK_PEN) || pen.number(INK_TRANSPARENCY).is_some_and(|t| t >= 128);
    Some(InkStroke { points, colour, width, highlighter })
}

/// How much a drawing's scaling thickens or thins its pen: the mean of the two scales, as
/// areas go (assumed, as positions are scaled; see the ink research note).
fn stretch(scale: (f32, f32)) -> f32 {
    let s = (scale.0 * scale.1).abs().sqrt();
    if s.is_finite() && s > 0.0 { s } else { 1.0 }
}

/// The numbers of a path: a count, then that many signed numbers, all as little-endian base
/// 128 with the sign in the lowest bit. `None` if it ends early or holds fewer than it says.
fn path(bytes: &[u8]) -> Option<Vec<i64>> {
    let mut rest = bytes;
    let mut next = || {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let (byte, tail) = rest.split_first()?;
            rest = tail;
            value |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    };
    let count = usize::try_from(next()? >> 1).ok().filter(|n| *n <= bytes.len())?;
    (0..count)
        .map(|_| {
            let v = next()?;
            let magnitude = i64::try_from(v >> 1).ok()?;
            Some(if v & 1 == 1 { -magnitude } else { magnitude })
        })
        .collect()
}

/// A property holding a 32-bit float.
pub(crate) fn float(props: &PropertySet, id: u32) -> Option<f32> {
    match props.get(id) {
        Some(Value::U32(bits)) => Some(f32::from_bits(*bits)).filter(|v| v.is_finite()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::one::section;
    use crate::store::build::{OneNote, Pen};

    fn read(pages: OneNote) -> crate::one::Page {
        let data = pages.finish();
        let store = crate::store::read(&data).expect("read");
        section(&store).pages.into_iter().next().expect("a page")
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn a_path_is_a_count_and_signed_numbers() {
        assert_eq!(path(&[0x04, 0x06, 0x05]), Some(vec![3, -2]));
        assert_eq!(path(&[0x06, 0x06]), None, "fewer numbers than it says");
        assert_eq!(path(&[0x04, 0x86]), None, "a number cut short");
    }

    #[test]
    fn a_page_of_ink_alone_keeps_its_strokes_in_place_with_pressure_and_colour() {
        let mut one = OneNote::new();
        // Half an inch is 1270 units: one half-inch right and two down, then a step.
        let pen = Pen { colour: Some(0x0025_12E7), width: 127.0, pressure: true, ..Pen::default() };
        one.page_with_ink("Drawing", &[], pen, &[&[(1270, 2540, 0), (2540, 2540, 32767)]]);
        let page = read(one);
        assert_eq!(page.ink.unread, 0);
        let [stroke] = page.ink.strokes.as_slice() else { panic!("{:?}", page.ink) };
        assert_eq!(stroke.colour, Some((0xE7, 0x12, 0x25)));
        assert!(close(stroke.width, 0.1), "{}", stroke.width);
        assert!(!stroke.highlighter);
        let [a, b] = stroke.points.as_slice() else { panic!("{stroke:?}") };
        assert!(close(a.x, 1.0) && close(a.y, 2.0) && close(b.x, 2.0) && close(b.y, 2.0), "{stroke:?}");
        assert_eq!((a.pressure, b.pressure), (Some(0.0), Some(1.0)));
    }

    /// A page of 42 lines and a drawing: the test writer numbered the drawing at 128, which the
    /// 42nd line also took, and the line replaced it.
    #[test]
    fn a_page_of_many_lines_keeps_its_drawing() {
        // 42 lines put the drawing where a line's text was numbered; 83 and more number the
        // stroke past 255, where an identity of one byte would have been the manifest's.
        for count in [42, 83, 100] {
            let mut one = OneNote::new();
            let words: Vec<String> = (0..count).map(|n| format!("line {n}")).collect();
            let lines: Vec<_> = words.iter().map(|w| OneNote::line(w)).collect();
            one.page_with_ink("Long", &lines, Pen::default(), &[&[(1270, 2540, 0)]]);
            let page = read(one);
            assert_eq!((page.title.as_str(), page.blocks.len()), ("Long", count), "{count} lines");
            assert_eq!((page.ink.strokes.len(), page.ink.unread, page.ink.cut_short), (1, 0, false), "{count} lines");
        }
    }

    /// The walk's limits stop it, and the ink says so, whether it ran out of references to
    /// follow or of depth.
    #[test]
    fn a_walk_stopped_at_its_limits_says_so() {
        let mut one = OneNote::new();
        one.page_with_ink("Marked", &[OneNote::line("words")], Pen::default(), &[&[(1270, 2540, 0)]]);
        let data = one.finish();
        let store = crate::store::read(&data).expect("read");
        let (space, page) = store
            .spaces
            .iter()
            .find_map(|s| s.objects.values().find(|o| o.kind() == 0x000B).and_then(Object::props).map(|p| (s, p)))
            .expect("a page");
        let whole = of_page_within(space, page, MAX_DEPTH, MAX_NODES);
        assert_eq!((whole.strokes.len(), whole.cut_short), (1, false), "{whole:?}");
        // One reference: the words' outline, and nothing below it or beside it.
        let few = of_page_within(space, page, MAX_DEPTH, 1);
        assert_eq!((few.strokes.len(), few.cut_short), (0, true), "{few:?}");
        // No depth: the drawing on the page is read, the lines in the outline are not.
        let shallow = of_page_within(space, page, 0, MAX_NODES);
        assert_eq!((shallow.strokes.len(), shallow.cut_short), (1, true), "{shallow:?}");
    }

    #[test]
    fn offsets_and_scaling_move_a_stroke_and_a_highlighter_is_known() {
        let mut one = OneNote::new();
        let pen = Pen { highlighter: true, offset: (3.0, 4.0), scale: (2.0, 0.5), ..Pen::default() };
        one.page_with_ink("Marked", &[OneNote::line("words")], pen, &[&[(1270, 2540, 0)]]);
        let page = read(one);
        assert_eq!(page.blocks.len(), 1, "the words stay");
        let stroke = page.ink.strokes.first().expect("a stroke");
        assert!(stroke.highlighter);
        assert_eq!(stroke.colour, None);
        let point = stroke.points.first().expect("a point");
        assert!(close(point.x, 5.0) && close(point.y, 5.0), "{point:?}");
        assert_eq!(point.pressure, None);
    }

    /// A drawing made larger or smaller in OneNote has its pen made thicker or thinner with it.
    #[test]
    fn scaling_a_drawing_scales_its_pen() {
        let width = |scale: (f32, f32)| {
            let mut one = OneNote::new();
            one.page_with_ink("Pen", &[], Pen { width: 127.0, scale, ..Pen::default() }, &[&[(1270, 2540, 0)]]);
            read(one).ink.strokes.first().expect("a stroke").width
        };
        let plain = width((1.0, 1.0));
        assert!(close(width((3.0, 3.0)), plain * 3.0), "{} vs {plain}", width((3.0, 3.0)));
        assert!(close(width((0.25, 0.25)), plain * 0.25));
        assert!(close(width((2.0, 0.5)), plain), "a drawing stretched one way and squeezed the other keeps its pen");
    }

    /// Pressure runs from the dimension's lower limit to its upper one.
    #[test]
    fn pressure_is_read_from_the_lower_limit_up() {
        let mut one = OneNote::new();
        let pen = Pen { pressure: true, pressure_floor: 16384, ..Pen::default() };
        one.page_with_ink("Pressed", &[], pen, &[&[(0, 0, 16384), (10, 10, 24575), (20, 20, 32767)]]);
        let page = read(one);
        let pressures: Vec<f32> = page.ink.strokes[0].points.iter().filter_map(|p| p.pressure).collect();
        assert_eq!(pressures.len(), 3, "{pressures:?}");
        assert!(close(pressures[0], 0.0) && close(pressures[2], 1.0), "{pressures:?}");
        assert!((pressures[1] - 0.5).abs() < 0.01, "{pressures:?}");
    }

    #[test]
    fn a_stroke_that_cannot_be_read_is_counted_and_the_rest_stay() {
        let mut one = OneNote::new();
        one.page_with_ink("Half", &[], Pen { damaged: 1, ..Pen::default() }, &[&[(0, 0, 0)], &[(10, 10, 0)]]);
        let page = read(one);
        assert_eq!((page.ink.strokes.len(), page.ink.unread), (1, 1));
    }

    /// One unreadable stroke named a hundred thousand times over: the references
    /// count against the walk budget, so the drawing stops and says so instead of
    /// parsing the same path for every naming.
    #[test]
    fn repeated_unreadable_stroke_references_count_against_the_budget() {
        let mut space = ObjectSpace::default();
        let mut add = |space: &mut ObjectSpace, index: u32, kind: u32, props: PropertySet| {
            let guid = crate::guid::Guid([index as u8; 16]);
            space.ids.insert(index, guid);
            let oid = crate::guid::ExtendedGuid { guid, n: 1 };
            space.objects.insert(oid, Object { oid, jcid: kind, data: crate::store::ObjectData::Props(props) });
        };
        let strokes = PropertySet {
            properties: vec![crate::props::Property {
                id: INK_STROKES,
                value: Value::ObjectIds(vec![CompactId { n: 1, index: 2 }; MAX_NODES + 50_000]),
            }],
        };
        add(&mut space, 1, INK_DATA_NODE, strokes);
        add(&mut space, 2, INK_STROKE_NODE, PropertySet::default());
        let mut reader = Reader { space: &space, ink: Ink::default(), points: 0, nodes: 0, max_depth: MAX_DEPTH, max_nodes: MAX_NODES };
        reader.drawing(&PropertySet::default(), CompactId { n: 1, index: 1 }, (0.0, 0.0));
        assert!(reader.ink.strokes.is_empty());
        assert!(reader.ink.cut_short, "the walk stopped at its budget");
        assert!(reader.ink.unread <= MAX_NODES, "{} unread counted", reader.ink.unread);
    }
}
