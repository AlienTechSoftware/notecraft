//! A page's ink for the Kotlin app: the `ink.svg` beside the page, the same file the desktop's
//! Draw tab writes (`crates/ui-egui/src/inkpad.rs`), read and written with `notecraft_ink`.
//!
//! A stroke crosses to Kotlin as JSON: `tool`, `colour` (`#rrggbb`), `width` (points at full
//! pressure), `gain`, `dabs` (x, y, pressure, flat) and `outline` (x, y, flat: the filled shape
//! to paint, worked out here so the phone draws a stroke the way the desktop does). The desktop's
//! own settings, `fountain_flipped`, `brush_trim` (two numbers) and `group`, come only when set,
//! and go back as they came, so a save on the phone keeps them.

use notecraft_ink::{Dab, Drawing, MAX_DABS, MAX_STROKES, Rgb, Stroke, Tool, shape, svg};
use serde_json::{Value, json};
use std::path::Path;

/// The ink file's name in the page folder.
pub const FILE: &str = "ink.svg";

/// The largest ink file read: far more than any page's drawing.
const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;

fn too_large(file: &Path) -> bool {
    std::fs::metadata(file).is_ok_and(|m| m.len() > MAX_FILE_BYTES)
}

/// The sheet a new drawing starts on, as on the desktop; it grows to hold what is drawn.
const SHEET_W: f32 = 820.0;
const SHEET_H: f32 = 1100.0;

fn numbers(values: &[f32]) -> Value {
    // Two decimals are finer than a pen can place, and keep the JSON small.
    Value::Array(values.iter().map(|v| json!((v * 100.0).round() / 100.0)).collect())
}

/// A stroke as JSON, with the outline to paint.
pub fn stroke_json(stroke: &Stroke) -> Value {
    let dabs: Vec<f32> = stroke.dabs.iter().flat_map(|d| [d.x, d.y, d.pressure]).collect();
    let outline: Vec<f32> = shape::outline(stroke).into_iter().flat_map(|(x, y)| [x, y]).collect();
    let mut out = json!({
        "tool": stroke.tool.id(),
        "colour": stroke.colour.hex(),
        "width": stroke.width,
        "gain": stroke.gain,
        "dabs": numbers(&dabs),
        "outline": numbers(&outline),
    });
    if let Some(map) = out.as_object_mut() {
        if stroke.fountain_flipped {
            map.insert("fountain_flipped".into(), Value::Bool(true));
        }
        if stroke.brush_trim.iter().any(|d| *d > 0.0) {
            map.insert("brush_trim".into(), json!(stroke.brush_trim));
        }
        if stroke.group != 0 {
            map.insert("group".into(), json!(stroke.group));
        }
    }
    out
}

/// A stroke from JSON. Its readings are taken as they are, so a stroke read and written back is
/// the same stroke; anything out of range is put back in it. `None` when it has no readings.
pub fn stroke_from_json(value: &Value) -> Option<Stroke> {
    let tool = value.get("tool").and_then(Value::as_str).and_then(Tool::parse).unwrap_or_default();
    let colour = value.get("colour").and_then(Value::as_str).and_then(Rgb::parse).unwrap_or(Rgb::BLACK);
    let width = value.get("width").and_then(Value::as_f64).unwrap_or(3.0) as f32;
    let gain = value.get("gain").and_then(Value::as_f64).unwrap_or(1.0) as f32;
    let mut stroke = Stroke::with_gain(tool, colour, width, gain);
    stroke.fountain_flipped = value.get("fountain_flipped").and_then(Value::as_bool).unwrap_or(false);
    let trim: Vec<f32> =
        value.get("brush_trim").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).map(|n| n as f32).collect()).unwrap_or_default();
    if let [before, after] = trim[..] {
        stroke.brush_trim = [before, after];
    }
    stroke.group = value.get("group").and_then(Value::as_u64).and_then(|g| u32::try_from(g).ok()).unwrap_or(0);
    let flat: Vec<f32> = value.get("dabs")?.as_array()?.iter().filter_map(Value::as_f64).map(|n| n as f32).collect();
    stroke.dabs = flat.as_chunks::<3>().0.iter().map(|&[x, y, p]| Dab::new(x, y, p)).take(MAX_DABS).collect();
    (!stroke.is_empty()).then(|| stroke.sane())
}

/// A stroke just drawn, as the pen lifts: the hand's tremor settled out, as the desktop does,
/// and its outline. `null` for one with no readings.
pub fn finished(stroke_json_text: &str) -> Value {
    serde_json::from_str::<Value>(stroke_json_text).ok().and_then(|v| stroke_from_json(&v)).map(|s| stroke_json(&s.settled())).unwrap_or(Value::Null)
}

/// The page's ink: `text` (the file as read, to hand back to [`save`] as `expected`, or null
/// when there is none), `complete` (false when the file holds lines that cannot be read back, or
/// could not be read at all: drawing over it would lose them) and `strokes`.
pub fn open(dir: &Path) -> Value {
    // A file far larger than any drawing is not read at all (its strokes, with their outlines,
    // could take more memory than the phone has); it is left as it is and not drawn over.
    if too_large(&dir.join(FILE)) {
        return json!({"text": null, "complete": false, "strokes": []});
    }
    match std::fs::read_to_string(dir.join(FILE)) {
        Ok(text) => match svg::read(&text) {
            Ok((drawing, flat)) => {
                json!({"text": text, "complete": flat == 0, "strokes": drawing.strokes.iter().map(stroke_json).collect::<Vec<_>>()})
            }
            Err(_) => json!({"text": text, "complete": false, "strokes": []}),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({"text": null, "complete": true, "strokes": []}),
        Err(_) => json!({"text": null, "complete": false, "strokes": []}),
    }
}

/// Writes `strokes` as the page's ink, or takes the file away when there are none, so a page
/// with no ink has no ink file. `expected` is the file's text when the page was opened or last
/// saved (`None`: it had none); when the file is no longer that, nothing is written. Answers
/// the file's text now, the next save's `expected`.
pub fn save(dir: &Path, strokes: &[Value], expected: Option<&str>) -> Result<Option<String>, String> {
    let file = dir.join(FILE);
    if too_large(&file) {
        return Err("the page's drawing is too large to change here".into());
    }
    let current = match std::fs::read_to_string(&file) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("the drawing could not be read: {e}")),
    };
    if current.as_deref() != expected {
        return Err("This drawing was changed somewhere else since the page was opened. Open the page again to see it.".into());
    }
    let mut drawing = Drawing::new(SHEET_W, SHEET_H);
    for stroke in strokes.iter().filter_map(stroke_from_json).take(MAX_STROKES) {
        drawing.add(stroke);
    }
    if drawing.is_empty() {
        return match std::fs::remove_file(&file) {
            Ok(()) => Ok(None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("the drawing could not be taken off the page: {e}")),
        };
    }
    let text = svg::write(&drawing, svg::Flavour::Editable);
    write_capped(&file, &text, svg::MAX_BYTES)?;
    Ok(Some(text))
}

/// Writes the ink file, unless `text` is more than `max` bytes: the reader refuses a file over
/// [`svg::MAX_BYTES`], so a drawing that large would be saved but never open again. The file
/// already there is left as it was.
fn write_capped(file: &Path, text: &str, max: usize) -> Result<(), String> {
    if text.len() > max {
        return Err("This drawing is too large to save. Rub some of it out to keep the rest.".into());
    }
    notecraft_store::page::write_atomic(file, text).map_err(|e| format!("the drawing could not be saved: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_store::testing::TempDir;

    fn line(colour: &str) -> Value {
        json!({"tool": "pen", "colour": colour, "width": 3.0, "gain": 1.0, "dabs": [10.0, 20.0, 0.5, 40.0, 22.0, 0.8, 80.0, 25.0, 1.0]})
    }

    #[test]
    fn a_drawing_is_saved_beside_the_page_and_read_back() {
        let t = TempDir::new("bridge-ink");
        let dir = t.path();
        assert_eq!(open(dir)["text"], Value::Null, "a page nobody drew on has no ink file");
        let text = save(dir, &[line("#d02121")], None).expect("save").expect("a file");
        assert!(text.contains("nc:dabs"), "the readings are kept, as the desktop keeps them");
        let opened = open(dir);
        assert_eq!(opened["complete"], true);
        assert_eq!(opened["strokes"][0]["colour"], "#d02121");
        assert_eq!(opened["strokes"][0]["dabs"].as_array().map(Vec::len), Some(9));
        assert!(opened["strokes"][0]["outline"].as_array().is_some_and(|o| o.len() > 6), "an outline to paint");

        // A save against the file as it was before is refused; rubbing it all out removes it.
        assert!(save(dir, &[line("#000000")], None).is_err(), "the file changed since: not written over");
        assert_eq!(save(dir, &[], Some(&text)).expect("clear"), None);
        assert!(!dir.join(FILE).exists(), "a page rubbed clean keeps no ink file");
    }

    #[test]
    fn junk_strokes_are_dropped_not_a_crash() {
        assert!(stroke_from_json(&json!({"dabs": []})).is_none());
        assert!(stroke_from_json(&json!({"dabs": "nope"})).is_none());
        let odd = stroke_from_json(&json!({"tool": "laser", "colour": "red", "width": 1e9, "dabs": [1.0, 2.0, 9.0, 3.0]})).expect("one reading");
        assert_eq!(odd.dabs.len(), 1, "a trailing part-reading is dropped");
        assert!(odd.width <= notecraft_ink::MAX_WIDTH && odd.dabs[0].pressure <= 1.0, "put back in range");
        assert_eq!(finished("not json"), Value::Null);
        assert!(finished(&line("#123456").to_string())["outline"].is_array());
    }

    /// The desktop's settings for a stroke (a turned fountain nib, a trimmed brush stroke, a
    /// group) go to the app and come back, so a save on the phone keeps them.
    #[test]
    fn a_strokes_desktop_settings_survive_the_trip_through_the_app() {
        let mut fountain = Stroke::new(Tool::FountainPen, Rgb::BLACK, 4.0);
        fountain.dabs = vec![Dab::new(10.0, 10.0, 0.5), Dab::new(30.0, 12.0, 0.7), Dab::new(50.0, 18.0, 0.9)];
        fountain.fountain_flipped = true;
        fountain.group = 7;
        let mut brush = Stroke::new(Tool::BrushPen, Rgb::BLACK, 6.0);
        brush.dabs = fountain.dabs.clone();
        brush.brush_trim = [1.5, 2.25];
        for stroke in [fountain, brush] {
            let sent = stroke_json(&stroke);
            let back = stroke_from_json(&sent).expect("a stroke");
            assert_eq!(back.fountain_flipped, stroke.fountain_flipped, "{sent}");
            assert_eq!(back.brush_trim, stroke.brush_trim, "{sent}");
            assert_eq!(back.group, stroke.group, "{sent}");
        }
        // A plain stroke says nothing of them, and nonsense reads as none.
        let plain = stroke_json(&Stroke { dabs: vec![Dab::new(1.0, 2.0, 1.0)], ..Stroke::default() });
        assert!(plain.get("fountain_flipped").is_none() && plain.get("brush_trim").is_none() && plain.get("group").is_none(), "{plain}");
        let odd = stroke_from_json(&json!({"dabs": [1.0, 2.0, 1.0], "fountain_flipped": "yes", "brush_trim": [1.0], "group": 1_u64 << 40}))
            .expect("one reading");
        assert!(!odd.fountain_flipped && odd.brush_trim == [0.0; 2] && odd.group == 0);
    }

    #[test]
    fn the_settings_are_kept_in_the_file_the_phone_saves() {
        let t = TempDir::new("bridge-ink-settings");
        let mut sent = line("#202020");
        sent["tool"] = json!("fountain-pen");
        sent["fountain_flipped"] = json!(true);
        sent["group"] = json!(3);
        let text = save(t.path(), &[sent], None).expect("save").expect("a file");
        let opened = open(t.path());
        assert_eq!(opened["strokes"][0]["fountain_flipped"], true, "{text}");
        assert_eq!(opened["strokes"][0]["group"], 3, "{text}");
    }

    /// A drawing larger than the reader takes is not written: it could not be opened again.
    #[test]
    fn a_drawing_too_large_to_read_back_is_not_saved() {
        let t = TempDir::new("bridge-ink-big");
        let file = t.path().join(FILE);
        std::fs::write(&file, "<svg/>").expect("write");
        assert!(write_capped(&file, &"x".repeat(11), 10).is_err());
        assert_eq!(std::fs::read_to_string(&file).expect("read"), "<svg/>", "the file there is left as it was");
        write_capped(&file, "<svg>1</svg>", 100).expect("a drawing that fits is written");
        assert_eq!(std::fs::read_to_string(&file).expect("read"), "<svg>1</svg>");
    }

    #[test]
    fn an_unreadable_file_is_not_drawn_over() {
        let t = TempDir::new("bridge-ink-bad");
        std::fs::write(t.path().join(FILE), "<svg><path d=\"M0 0\"/></svg>").expect("write");
        let opened = open(t.path());
        assert_eq!(opened["complete"], false, "{opened}");
    }
}
