//! A drawing as a file, and back again.
//!
//! What is written is ordinary SVG: one filled path per stroke, holding the outline of the
//! ribbon, because SVG has no variable-width stroke of its own and every editor fakes it
//! the same way. Any browser opens the file and draws the handwriting correctly.
//!
//! [`Flavour::Editable`], which is what a page saves, puts the stroke's readings on each
//! path as well, in our namespace (`nc:dabs`). Other programs ignore an attribute in a
//! namespace they do not know, so the file stays ordinary SVG; we read the readings back
//! and have the stroke as it was settled when the pen lifted, which is what makes it
//! possible to erase part of it later, or change its weight, or redraw it at another size.
//! The raw readings are not kept, and numbers are written to two decimals, so a stroke
//! read back is the settled stroke, not the raw input. [`Flavour::Plain`] leaves the
//! readings out, for a drawing that is going somewhere else.
//!
//! A dashed or dotted stroke (`nc:line`) is written as its dashes or dots, one closed subpath
//! each, so other programs draw it as NoteCraft does; its readings stay one unbroken line.
//!
//! Reading is deliberately small and forgiving: it looks for `<path>` elements and reads
//! the attributes it put there. A file it cannot make sense of gives an error, never a
//! panic, and a file with some good strokes and some bad gives the good ones.

use crate::thin;
use crate::{Dab, Drawing, LineType, Rgb, Stroke, Tool, shape};

/// Our namespace for the readings kept beside the drawn outline.
pub const NS: &str = "https://notecraft.org/ns/ink";

/// How much of a file this will read, in bytes. A drawing is small; anything approaching
/// this is a mistake or an attack, and is refused before it is parsed.
pub const MAX_BYTES: usize = 16 * 1024 * 1024;

/// Which of the two a file is written as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flavour {
    /// The outlines, and the pen's readings beside them. What a page saves.
    #[default]
    Editable,
    /// The outlines alone: a picture, for sending somewhere else.
    Plain,
}

/// What went wrong reading a drawing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InkError {
    /// The file is larger than [`MAX_BYTES`].
    TooBig(usize),
    /// More editable strokes than the reader can reopen.
    TooManyStrokes(usize),
    /// There is no `<svg` in it at all.
    NotSvg,
}

impl std::fmt::Display for InkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InkError::TooBig(n) => write!(f, "this drawing is {n} bytes, larger than a drawing may be"),
            InkError::TooManyStrokes(n) => write!(f, "this drawing has {n} strokes, more than a drawing may hold"),
            InkError::NotSvg => write!(f, "this is not an SVG drawing"),
        }
    }
}

impl std::error::Error for InkError {}

/// A number as short as it can be written without anyone seeing the difference: two
/// decimals on the page is a fortieth of a point, far below a pixel.
fn num(v: f32) -> String {
    if !v.is_finite() {
        return "0".to_string();
    }
    let mut s = format!("{:.2}", v);
    while s.contains('.') && (s.ends_with('0') || s.ends_with('.')) {
        s.pop();
    }
    if s.is_empty() || s == "-0" { "0".to_string() } else { s }
}

/// Whether this SVG is one of ours: an ink file, not an ordinary picture.
///
/// The namespace says so, not the name. A picture someone dropped into the page's folder
/// and called `ink.svg` is still a picture, and the plain copy written by Save Picture -
/// the same strokes without the pen's readings - is not an ink file either, which is what
/// keeps it from being adopted back as one.
///
/// Only the opening tag is read, so this can be asked of a large file cheaply. The first
/// 4096 bytes are cut at a character's edge: a character across that byte panicked the slice
/// and took down the page that held the file (issue #126).
pub fn is_ink(text: &str) -> bool {
    let head = &text[..text.floor_char_boundary(4096)];
    match find_tag(head, "<svg") {
        Some(open) => open.contains(NS),
        None => false,
    }
}

/// The drawing as SVG.
pub fn write(drawing: &Drawing, flavour: Flavour) -> String {
    // Writing into a string cannot fail, so this goes through the chunk
    // writer directly instead of expecting on a size limit that cannot bite.
    let mut out = String::with_capacity(1024);
    let written = write_chunks(drawing, flavour, |chunk| {
        out.push_str(chunk);
        Ok::<(), std::convert::Infallible>(())
    });
    match written {
        Ok(()) => out,
        Err(never) => match never {},
    }
}

/// The editable SVG for a page save. Refuse to produce a file that the ink reader cannot reopen.
pub fn write_editable(drawing: &Drawing) -> Result<String, InkError> {
    if drawing.strokes.len() > crate::MAX_STROKES {
        return Err(InkError::TooManyStrokes(drawing.strokes.len()));
    }
    write_with_limit(drawing, Flavour::Editable, MAX_BYTES)
}

fn check_size(size: usize, limit: usize) -> Result<(), InkError> {
    if size > limit { Err(InkError::TooBig(size)) } else { Ok(()) }
}

fn write_with_limit(drawing: &Drawing, flavour: Flavour, limit: usize) -> Result<String, InkError> {
    let mut out = String::with_capacity(1024.min(limit));
    write_chunks(drawing, flavour, |chunk| {
        check_size(out.len().saturating_add(chunk.len()), limit)?;
        out.push_str(chunk);
        Ok::<(), InkError>(())
    })?;
    Ok(out)
}

/// Export a recovery picture with the original pen readings, without buffering the whole drawing.
/// This is not a page save: the result can be larger than the editable page reader allows.
pub fn write_recovery(drawing: &Drawing, mut output: impl std::io::Write) -> std::io::Result<()> {
    write_chunks(drawing, Flavour::Editable, |chunk| output.write_all(chunk.as_bytes()))
}

fn write_chunks<E>(drawing: &Drawing, flavour: Flavour, mut emit: impl FnMut(&str) -> Result<(), E>) -> Result<(), E> {
    let mut out = String::with_capacity(1024);
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\"");
    if flavour == Flavour::Editable {
        out.push_str(&format!(" xmlns:nc=\"{NS}\""));
    }
    out.push_str(&format!(
        " width=\"{w}\" height=\"{h}\" viewBox=\"{x} {y} {w} {h}\">\n",
        x = num(drawing.view_x),
        y = num(drawing.view_y),
        w = num(drawing.width),
        h = num(drawing.height)
    ));
    out.push_str("  <title>Ink</title>\n");
    if flavour == Flavour::Editable && !drawing.migrated_sheets.is_empty() {
        let mut receipts = drawing.migrated_sheets.iter().filter(|(name, content)| receipt_digest(name) && receipt_digest(content));
        if let Some((name, content)) = receipts.next() {
            out.push_str(&format!("  <metadata nc:migrated=\"{name}.{content}"));
            for (name, content) in receipts {
                out.push_str(&format!(" {name}.{content}"));
            }
            out.push_str("\"/>\n");
        }
    }
    emit(&out)?;
    for stroke in &drawing.strokes {
        // One closed subpath for a solid line, one for each dash or dot of another.
        let mut d = String::new();
        for ring in shape::outlines(stroke).into_iter().map(lean).filter(|r| !r.is_empty()) {
            if !d.is_empty() {
                d.push(' ');
            }
            for (i, (x, y)) in ring.iter().enumerate() {
                d.push_str(if i == 0 { "M" } else { "L" });
                d.push_str(&num(*x));
                d.push(' ');
                d.push_str(&num(*y));
                d.push(' ');
            }
            d.push('Z');
        }
        if d.is_empty() {
            continue;
        }
        out.clear();
        out.push_str("  <path");
        if flavour == Flavour::Editable {
            out.push_str(&format!(" nc:tool=\"{}\" nc:width=\"{}\"", stroke.tool.id(), num(stroke.width)));
            if (stroke.gain - 1.0).abs() > 0.001 {
                out.push_str(&format!(" nc:gain=\"{}\"", num(stroke.gain)));
            }
            if stroke.tool == Tool::FountainPen && stroke.fountain_flipped {
                out.push_str(" nc:fountain-flipped=\"1\"");
            }
            if stroke.tool == Tool::BrushPen && stroke.brush_trim.iter().any(|d| *d > 0.0) {
                let [before, after] = stroke.brush_trim;
                out.push_str(&format!(" nc:brush-trim=\"{before},{after}\""));
            }
            if stroke.group != 0 {
                out.push_str(&format!(" nc:group=\"{}\"", stroke.group));
            }
            if stroke.line != LineType::Solid {
                out.push_str(&format!(" nc:line=\"{}\"", stroke.line.id()));
            }
            out.push_str(&format!(" nc:dabs=\"{}\"", dabs_text(&stroke.dabs)));
        }
        out.push_str(&format!(" fill=\"{}\"", stroke.colour.hex()));
        let opacity = stroke.tool.opacity();
        if opacity < 1.0 {
            out.push_str(&format!(" fill-opacity=\"{}\"", num(opacity)));
        }
        out.push_str(&format!(" d=\"{}\"/>\n", d.trim_end()));
        emit(&out)?;
    }
    emit("</svg>\n")
}

/// How far, in points, a written outline may stray from the one computed. The outline is
/// sampled far more finely than a line needs; written whole, a page of handwriting (thousands
/// of strokes) comes to more than [`MAX_BYTES`] and cannot be read back.
const OUTLINE_TOLERANCE: f32 = 0.1;

fn lean(ring: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    let flat: Vec<[f32; 3]> = ring.iter().map(|(x, y)| [*x, *y, 0.0]).collect();
    ring.into_iter().zip(thin::keep(&flat, OUTLINE_TOLERANCE)).filter_map(|(point, kept)| kept.then_some(point)).collect()
}

/// The readings as one attribute: `x,y,p x,y,p ...`.
fn dabs_text(dabs: &[Dab]) -> String {
    let mut out = String::with_capacity(dabs.len() * 12);
    for (i, d) in dabs.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        out.push_str(&num(d.x));
        out.push(',');
        out.push_str(&num(d.y));
        out.push(',');
        out.push_str(&num(d.pressure));
    }
    out
}

/// Reads them back.
fn dabs_from(text: &str) -> Vec<Dab> {
    text.split_whitespace()
        .filter_map(|piece| {
            let mut parts = piece.split(',');
            let x: f32 = parts.next()?.parse().ok()?;
            let y: f32 = parts.next()?.parse().ok()?;
            let p: f32 = parts.next().and_then(|v| v.parse().ok()).unwrap_or(1.0);
            Some(Dab::new(x, y, p))
        })
        .take(crate::MAX_DABS)
        .collect()
}

/// Reads a drawing written by [`write`]. Strokes saved without their readings
/// ([`Flavour::Plain`]) cannot be given back as strokes, so they are skipped and the count
/// of them is returned beside the drawing: a caller can then say that the file holds ink it
/// will not be able to edit. The count is also nonzero when the stroke cap truncated the drawing.
pub fn read(text: &str) -> Result<(Drawing, usize), InkError> {
    if text.len() > MAX_BYTES {
        return Err(InkError::TooBig(text.len()));
    }
    let Some(open) = find_tag(text, "<svg") else { return Err(InkError::NotSvg) };
    let width = attr(open, "width").and_then(|v| v.trim().parse().ok()).unwrap_or(600.0);
    let height = attr(open, "height").and_then(|v| v.trim().parse().ok()).unwrap_or(400.0);
    let view_box = attr(open, "viewBox").as_deref().and_then(parse_view_box).unwrap_or([0.0, 0.0, width, height]);
    let mut drawing = Drawing::new(view_box[2], view_box[3]);
    drawing.set_view_box(view_box[0], view_box[1], view_box[2], view_box[3]);
    // Older receipt-bearing files put them on the root tag. Keep reading those files.
    let receipts = tags(text, "<metadata").find_map(|tag| attr(tag, "nc:migrated")).or_else(|| attr(open, "nc:migrated"));
    if let Some(receipts) = receipts {
        drawing.migrated_sheets.extend(
            receipts
                .split_ascii_whitespace()
                .filter_map(|pair| pair.split_once('.'))
                .filter(|(name, content)| receipt_digest(name) && receipt_digest(content))
                .map(|(name, content)| (name.to_owned(), content.to_owned())),
        );
    }
    let mut flat = 0usize;
    for tag in tags(text, "<path") {
        let Some(dabs) = attr(tag, "nc:dabs") else {
            flat += 1;
            continue;
        };
        let mut stroke = Stroke {
            tool: attr(tag, "nc:tool").and_then(|v| Tool::parse(&v)).unwrap_or_default(),
            colour: attr(tag, "fill").and_then(|v| Rgb::parse(&v)).unwrap_or(Rgb::BLACK),
            width: attr(tag, "nc:width").and_then(|v| v.trim().parse().ok()).unwrap_or(3.0),
            gain: attr(tag, "nc:gain").and_then(|v| v.trim().parse().ok()).unwrap_or(1.0),
            fountain_flipped: attr(tag, "nc:fountain-flipped").is_some_and(|v| v == "1"),
            brush_trim: attr(tag, "nc:brush-trim")
                .and_then(|v| {
                    let (before, after) = v.split_once(',')?;
                    Some([before.parse().ok()?, after.parse().ok()?])
                })
                .unwrap_or_default(),
            dabs: dabs_from(&dabs),
            group: attr(tag, "nc:group").and_then(|v| v.trim().parse().ok()).unwrap_or(0),
            // A line type a later build added is drawn solid here rather than lost.
            line: attr(tag, "nc:line").and_then(|v| LineType::parse(&v)).unwrap_or_default(),
        }
        .sane();
        if stroke.is_empty() {
            flat += 1;
            continue;
        }
        stroke.dabs.shrink_to_fit();
        if !drawing.add(stroke) {
            // Distinguish a drawing that fits exactly from one that lost a stroke.
            // The caller already treats any non-editable content as an incomplete read.
            flat += 1;
            break;
        }
    }
    Ok((drawing, flat))
}

fn receipt_digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn parse_view_box(value: &str) -> Option<[f32; 4]> {
    let values: Vec<f32> =
        value.split(|c: char| c.is_ascii_whitespace() || c == ',').filter(|v| !v.is_empty()).map(str::parse).collect::<Result<_, _>>().ok()?;
    let [x, y, width, height] = values.as_slice() else { return None };
    if ![x, y, width, height].into_iter().all(|v| v.is_finite()) || *width <= 0.0 || *height <= 0.0 {
        return None;
    }
    Some([*x, *y, *width, *height])
}

/// The text of the first tag that begins with `open`, without its angle brackets.
fn find_tag<'a>(text: &'a str, open: &'a str) -> Option<&'a str> {
    tags(text, open).next()
}

/// Every tag beginning with `open`, each without its angle brackets.
fn tags<'a>(text: &'a str, open: &'a str) -> impl Iterator<Item = &'a str> {
    let mut from = 0usize;
    std::iter::from_fn(move || {
        loop {
            let rest = text.get(from..)?;
            let at = rest.find(open)?;
            let start = from + at + open.len();
            // `<pathological` is not `<path`: the name has to end here.
            let next = text.get(start..).and_then(|s| s.chars().next());
            let end = text.get(start..).and_then(|s| s.find('>')).map(|e| start + e);
            from = end.map_or(text.len(), |e| e + 1);
            match (next, end) {
                (Some(c), Some(e)) if c.is_whitespace() || c == '/' || c == '>' => return text.get(start..e),
                (_, Some(_)) => continue,
                _ => return None,
            }
        }
    })
}

/// The value of `name="..."` inside a tag's text, with the five XML entities put back.
fn attr(tag: &str, name: &str) -> Option<String> {
    let mut from = 0usize;
    loop {
        let rest = tag.get(from..)?;
        let at = rest.find(name)?;
        let before = tag.get(..from + at).and_then(|s| s.chars().last());
        let after = tag.get(from + at + name.len()..)?;
        from += at + name.len();
        // The name must stand alone, so `width` does not match inside `nc:width`.
        if before.is_some_and(|c| !c.is_whitespace()) {
            continue;
        }
        let value = after.trim_start();
        let Some(value) = value.strip_prefix('=') else { continue };
        let value = value.trim_start();
        let quote = value.chars().next()?;
        if quote != '"' && quote != '\'' {
            continue;
        }
        let value = value.get(1..)?;
        let end = value.find(quote)?;
        return Some(unescape(value.get(..end)?));
    }
}

fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_ink_file_is_known_by_its_namespace_not_its_name() {
        let drawing = {
            let mut d = super::Drawing::new(100.0, 100.0);
            let mut stroke = crate::Stroke::new(crate::Tool::Pen, crate::Rgb::BLACK, 3.0);
            stroke.add(crate::Dab { x: 1.0, y: 1.0, pressure: 0.5 });
            stroke.add(crate::Dab { x: 9.0, y: 9.0, pressure: 0.5 });
            d.add(stroke);
            d
        };
        assert!(super::is_ink(&super::write(&drawing, super::Flavour::Editable)), "ours");
        assert!(!super::is_ink(&super::write(&drawing, super::Flavour::Plain)), "the plain copy is a picture, not ink");
        assert!(!super::is_ink("<svg xmlns=\"http://www.w3.org/2000/svg\"><rect/></svg>"), "someone else's picture");
        assert!(!super::is_ink("not svg at all"));
    }

    /// Issue #126: a character across byte 4096 does not panic the look at the head, whether
    /// the text is whole or a head read lossily, which can end in a replacement character.
    #[test]
    fn a_character_across_byte_4096_is_not_split() {
        let mut svg = "<svg xmlns=\"http://www.w3.org/2000/svg\"><!--".to_string();
        svg.push_str(&"a".repeat(4095 - svg.len()));
        svg.push_str("\u{e9}--><rect width=\"1\" height=\"1\"/></svg>");
        assert!(!svg.is_char_boundary(4096));
        assert!(!super::is_ink(&svg));
        let lossy = String::from_utf8_lossy(&svg.as_bytes()[..4096]).into_owned();
        assert!(lossy.ends_with('\u{fffd}') && !lossy.is_char_boundary(4096));
        assert!(!super::is_ink(&lossy));
        let ours = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:nc=\"{}\">{}\u{e9}", super::NS, "a".repeat(4096));
        assert!(super::is_ink(&ours), "ink is still known with long text after its tag");
    }

    use super::*;

    #[test]
    fn editable_output_budget_counts_the_complete_document() {
        let drawing = sample();
        let ordinary = write(&drawing, Flavour::Editable);
        assert_eq!(write_editable(&drawing).expect("normal page fits"), ordinary);
        assert_eq!(write_with_limit(&drawing, Flavour::Editable, ordinary.len()), Ok(ordinary.clone()));
        assert!(matches!(write_with_limit(&drawing, Flavour::Editable, ordinary.len() - 1), Err(InkError::TooBig(_))));
        assert!(matches!(write_with_limit(&drawing, Flavour::Editable, 150), Err(InkError::TooBig(_))));
        assert_eq!(read(&ordinary).expect("reopen output").0.strokes.len(), 2);
    }

    #[test]
    fn exact_stroke_limit_is_complete_but_an_extra_path_is_not() {
        let path = r#"<path nc:dabs="10,20,1" d="M10 20Z"/>"#;
        let read_count = |count| read(&format!("<svg>{}</svg>", path.repeat(count))).expect("ink paths");
        let (full, skipped) = read_count(crate::MAX_STROKES);
        assert_eq!(full.strokes.len(), crate::MAX_STROKES);
        assert_eq!(skipped, 0);
        let (truncated, skipped) = read_count(crate::MAX_STROKES + 1);
        assert_eq!(truncated.strokes.len(), crate::MAX_STROKES);
        assert_ne!(skipped, 0);
    }

    #[test]
    fn editable_output_rejects_stroke_overflow_even_within_the_byte_budget() {
        let sample = sample();
        let mut drawing = Drawing::new(sample.width, sample.height);
        let mut stroke = sample.strokes[0].clone();
        stroke.dabs.truncate(1);
        drawing.strokes = vec![stroke.clone(); crate::MAX_STROKES];
        assert!(write_editable(&drawing).is_ok(), "a drawing at the exact limit is allowed");
        drawing.strokes.push(stroke);
        assert_eq!(write_editable(&drawing), Err(InkError::TooManyStrokes(crate::MAX_STROKES + 1)));
        let mut backup = Vec::new();
        write_recovery(&drawing, &mut backup).expect("recovery remains available above the editable limit");
        assert!(backup.len() < MAX_BYTES);
    }

    #[test]
    fn receipts_do_not_push_the_opening_tag_past_ink_detection() {
        let mut drawing = sample();
        for n in 0..64 {
            drawing.migrated_sheets.push((format!("{n:064x}"), format!("{:064x}", n + 100)));
        }
        let ink = write_editable(&drawing).expect("sheet with many receipts");
        assert!(is_ink(&ink));
        let (reopened, skipped) = read(&ink).expect("reopen receipts");
        assert_eq!(reopened.migrated_sheets, drawing.migrated_sheets);
        assert_eq!(skipped, 0);
        assert!(!write(&drawing, Flavour::Plain).contains("nc:migrated"));
        let first = &drawing.migrated_sheets[0];
        let old = format!(r#"<svg xmlns:nc="{NS}" nc:migrated="{}.{}"></svg>"#, first.0, first.1);
        assert_eq!(read(&old).expect("read earlier receipt format").0.migrated_sheets.as_slice(), std::slice::from_ref(first));
    }

    #[test]
    fn recovery_stream_includes_the_same_editable_metadata() {
        let d = sample();
        let mut recovered = Vec::new();
        write_recovery(&d, &mut recovered).expect("recovery stream");
        assert_eq!(recovered, write_editable(&d).expect("normal page").as_bytes());
    }

    fn sample() -> Drawing {
        let mut d = Drawing::new(300.0, 200.0);
        let mut pen = Stroke::new(Tool::Pen, Rgb(0x20, 0x20, 0x20), 4.0);
        for (x, p) in [(10.0, 0.2), (40.0, 0.6), (70.0, 1.0), (100.0, 0.4)] {
            pen.dabs.push(Dab::new(x, 50.0, p));
        }
        d.add(pen);
        let mut marker = Stroke::with_gain(Tool::Highlighter, Rgb(0xff, 0xe0, 0x30), 14.0, 1.8);
        marker.dabs.push(Dab::new(10.0, 120.0, 1.0));
        marker.dabs.push(Dab::new(180.0, 120.0, 1.0));
        d.add(marker);
        d
    }

    #[test]
    fn a_drawing_written_and_read_is_the_same_drawing() {
        let before = sample();
        let text = write(&before, Flavour::Editable);
        let (after, flat) = read(&text).expect("read it back");
        assert_eq!(flat, 0, "nothing was lost");
        assert_eq!(after.width, before.width);
        assert_eq!(after.height, before.height);
        assert_eq!(after.strokes.len(), before.strokes.len());
        for (a, b) in after.strokes.iter().zip(&before.strokes) {
            assert_eq!(a.tool, b.tool);
            assert!((a.gain - b.gain).abs() < 0.01, "the pen's setting came back too");
            assert_eq!(a.colour, b.colour);
            assert_eq!(a.width, b.width);
            assert_eq!(a.dabs.len(), b.dabs.len());
            for (x, y) in a.dabs.iter().zip(&b.dabs) {
                assert!((x.x - y.x).abs() < 0.01 && (x.y - y.y).abs() < 0.01 && (x.pressure - y.pressure).abs() < 0.01, "{x:?} is {y:?}");
            }
        }
        // Writing it again gives the same file, so saving an unchanged page changes nothing.
        assert_eq!(write(&after, Flavour::Editable), text);
    }

    #[test]
    fn an_unbounded_stroke_expands_and_round_trips_the_svg_view_box() {
        let mut drawing = Drawing::new(820.0, 1100.0);
        let mut stroke = Stroke::new(Tool::Pen, Rgb::BLACK, 4.0);
        stroke.add(Dab::new(-40.0, -60.0, 1.0));
        stroke.add(Dab::new(900.0, 1200.0, 1.0));
        drawing.add(stroke);

        let text = write(&drawing, Flavour::Editable);
        assert!(text.contains("viewBox=\"-42 -62 944 1264\""), "the SVG encloses the whole stroke: {text}");
        let (after, flat) = read(&text).expect("read the expanded drawing");
        assert_eq!(flat, 0);
        assert_eq!((after.view_x, after.view_y, after.width, after.height), (-42.0, -62.0, 944.0, 1264.0));
        assert_eq!(after.strokes, drawing.strokes);
        assert_eq!(write(&after, Flavour::Editable), text, "re-saving does not move or grow the view box");
    }

    #[test]
    fn the_file_is_ordinary_svg_that_anything_can_draw() {
        let text = write(&sample(), Flavour::Editable);
        assert!(text.starts_with("<?xml"), "it says what it is");
        assert!(text.contains("xmlns=\"http://www.w3.org/2000/svg\""), "in the SVG namespace");
        assert!(text.contains("<path"), "with the strokes as paths");
        assert!(text.contains("fill=\"#202020\""), "filled, because SVG has no variable-width stroke");
        assert!(text.contains("fill-opacity"), "and the highlighter is see-through");
        assert!(text.ends_with("</svg>\n"));
        // Every number in a path is a number.
        for piece in text.split("d=\"").skip(1).filter_map(|s| s.split('"').next()) {
            for word in piece.split_whitespace() {
                let word = word.trim_start_matches(['M', 'L']).trim_end_matches('Z');
                assert!(word.is_empty() || word.parse::<f32>().is_ok(), "{word:?} in {piece:?}");
            }
        }
    }

    /// Issue #217: what a saved file paints at the ends of a wide stroke is a whole round
    /// lobe, in both flavours and for the pen and the highlighter alike, and the Editable
    /// file still carries the readings exactly as they were taken.
    #[test]
    fn a_saved_stroke_keeps_whole_round_ends() {
        for tool in [Tool::Pen, Tool::Highlighter] {
            let mut d = Drawing::new(200.0, 80.0);
            let mut s = Stroke::new(tool, Rgb::BLACK, 40.0);
            s.dabs.push(Dab::new(40.0, 40.0, 1.0));
            s.dabs.push(Dab::new(160.0, 40.0, 1.0));
            d.add(s);
            for flavour in [Flavour::Plain, Flavour::Editable] {
                let text = write(&d, flavour);
                let path = tags(&text, "<path").next().expect("one path");
                let ring: Vec<(f32, f32)> = attr(path, "d")
                    .expect("the path has its outline")
                    .split(['M', 'L', 'Z'])
                    .filter_map(|p| {
                        let mut xy = p.split_whitespace().map(str::parse::<f32>);
                        Some((xy.next()?.ok()?, xy.next()?.ok()?))
                    })
                    .collect();
                for (x, y) in [(26.0, 30.0), (26.0, 50.0), (174.0, 30.0), (174.0, 50.0)] {
                    assert!(crate::shape::encloses(&ring, x, y), "{tool:?} {flavour:?}: ({x}, {y}) is painted");
                }
                for (x, y) in [(15.0, 40.0), (185.0, 40.0)] {
                    assert!(!crate::shape::encloses(&ring, x, y), "{tool:?} {flavour:?}: ({x}, {y}) is not");
                }
            }
            let (back, _) = read(&write(&d, Flavour::Editable)).expect("read");
            assert_eq!(back.strokes, d.strokes, "{tool:?}: the readings come back untouched");
        }
    }

    #[test]
    fn the_plain_flavour_keeps_the_picture_and_drops_the_readings() {
        let plain = write(&sample(), Flavour::Plain);
        assert!(!plain.contains("nc:"), "no readings, and no namespace for them:\n{plain}");
        assert!(plain.contains("<path"), "but the drawing is all there");
        assert_eq!(plain.matches("<path").count(), 2, "both strokes");

        // It is still readable, and says honestly that its strokes cannot be edited.
        let (drawing, flat) = read(&plain).expect("read");
        assert!(drawing.is_empty(), "there are no strokes to give back");
        assert_eq!(flat, 2, "and it says how many were only a picture");
    }

    /// Issue #738: a stroke's group is kept in the file and read back; a stroke in no group
    /// writes the line it always did, and the plain copy, a picture only, keeps no groups.
    #[test]
    fn a_stroke_keeps_its_group() {
        let mut drawing = sample();
        drawing.strokes[0].group = 4;
        let text = write(&drawing, Flavour::Editable);
        assert_eq!(text.matches("nc:group=\"4\"").count(), 1, "only the grouped stroke says so:\n{text}");
        let (back, _) = read(&text).expect("read");
        assert_eq!(back.strokes.iter().map(|s| s.group).collect::<Vec<_>>(), vec![4, 0]);
        assert!(!write(&drawing, Flavour::Plain).contains("group"), "the plain copy is only a picture");
    }

    /// A dashed or dotted stroke is written as the dashes any program draws, one subpath each,
    /// and keeps its unbroken readings and its line type for NoteCraft. A solid stroke writes
    /// the line it always did, and the plain copy says nothing of line types.
    #[test]
    fn a_stroke_keeps_its_line_type_and_is_drawn_dashed_everywhere() {
        let mut drawing = sample();
        drawing.strokes[0].line = LineType::Dashed;
        drawing.strokes[1].line = LineType::Dotted;
        let text = write(&drawing, Flavour::Editable);
        assert_eq!(text.matches("nc:line=\"dashed\"").count(), 1, "{text}");
        assert_eq!(text.matches("nc:line=\"dotted\"").count(), 1, "{text}");
        let paths: Vec<String> = tags(&text, "<path").filter_map(|t| attr(t, "d")).collect();
        assert!(paths.iter().all(|d| d.matches('M').count() > 2), "each dash and dot is its own subpath");
        let (back, flat) = read(&text).expect("read");
        assert_eq!(flat, 0);
        assert_eq!(back.strokes, drawing.strokes, "the readings come back unbroken, with their line types");
        assert_eq!(write(&back, Flavour::Editable), text);

        assert!(!write(&sample(), Flavour::Editable).contains("nc:line"), "a solid stroke says nothing");
        let plain = write(&drawing, Flavour::Plain);
        assert!(!plain.contains("nc:"), "the plain copy is only a picture");
        assert!(plain.matches('M').count() > 4, "but its dashes are drawn");

        let odd = text.replacen("nc:line=\"dashed\"", "nc:line=\"wavy\"", 1);
        let (back, _) = read(&odd).expect("read");
        assert_eq!(back.strokes[0].line, LineType::Solid, "a line type this build does not know is drawn solid");
    }

    #[test]
    fn reading_junk_gives_an_error_or_nothing_but_never_a_panic() {
        assert_eq!(read("not a drawing"), Err(InkError::NotSvg));
        assert_eq!(read(&"x".repeat(MAX_BYTES + 1)), Err(InkError::TooBig(MAX_BYTES + 1)));

        for junk in [
            "<svg>",
            "<svg><path/></svg>",
            "<svg width=\"nonsense\" height=\"\"><path nc:dabs=\"\"/></svg>",
            "<svg><path nc:dabs=\"1,2,3,4,5 , ,, 6\"/></svg>",
            "<svg><path nc:dabs=\"NaN,inf,-inf\" nc:width=\"NaN\"/></svg>",
            "<svg><path nc:dabs='1,1,1 2,2,1' nc:tool=\"crayon\" fill=\"not a colour\"/></svg>",
            "<svg><pathological nc:dabs=\"1,1,1\"/></svg>",
            "<svg><path nc:dabs=\"1,1,1\"",
            "<svg\u{0}><path nc:dabs=\"1,1,1\"/></svg>",
        ] {
            // Either a drawing that makes sense, or a plain error. Never a panic, and
            // never a drawing with nonsense in it.
            let got = read(junk);
            if let Ok((d, _)) = got {
                assert!(d.width >= 1.0 && d.height >= 1.0, "{junk:?} gave a sheet of a sane size");
                for s in &d.strokes {
                    assert!(s.width >= crate::MIN_WIDTH && s.width <= crate::MAX_WIDTH, "{junk:?} gave width {}", s.width);
                    assert!(s.dabs.iter().all(|p| p.x.is_finite() && p.y.is_finite() && (0.0..=1.0).contains(&p.pressure)), "{junk:?}");
                }
            }
        }
    }

    #[test]
    fn an_attribute_is_read_whole_and_not_mistaken_for_another() {
        // `width` must not be found inside `nc:width`, and the other way round.
        let tag = "path nc:width=\"9\" width=\"3\" fill=\"#010203\"";
        assert_eq!(attr(tag, "nc:width").as_deref(), Some("9"));
        assert_eq!(attr(tag, "width").as_deref(), Some("3"));
        assert_eq!(attr(tag, "fill").as_deref(), Some("#010203"));
        assert_eq!(attr(tag, "height"), None);
        // Both kinds of quote, spaces around the equals, and the entities.
        assert_eq!(attr("path a = 'one two'", "a").as_deref(), Some("one two"));
        assert_eq!(attr("path a=\"&lt;&amp;&gt;\"", "a").as_deref(), Some("<&>"));
    }

    #[test]
    fn a_drawing_with_nothing_in_it_is_still_a_file() {
        let empty = Drawing::new(100.0, 80.0);
        let text = write(&empty, Flavour::Editable);
        let (back, flat) = read(&text).expect("read");
        assert_eq!(flat, 0);
        assert!(back.is_empty());
        assert_eq!((back.width, back.height), (100.0, 80.0), "the sheet is the size it was");
    }
}
