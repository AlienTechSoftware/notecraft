//! A formula for the Kotlin app to draw: `notecraft_math` typesets the TeX (KaTeX's layout, in
//! the KaTeX faces the app ships), and this hands its shapes over as JSON, in pixels from the
//! formula's top left corner. The app draws the glyphs in those faces, so they land where the
//! layout put them.

use notecraft_math::{Cmd, Metrics, Shape, typeset};
use serde_json::{Value, json};

/// Text KaTeX has no glyph for (Arabic or Chinese inside `\text{}`, or what the subset engine
/// draws) is measured here, where the app's fonts can't be: an average letter is a little over
/// half an em. The app draws that text in its own font, so this only spaces it.
struct Estimate;

impl Metrics for Estimate {
    fn width(&self, text: &str, size: f32, italic: bool) -> f32 {
        let per = if italic { 0.52 } else { 0.55 };
        text.chars().count() as f32 * size * per
    }
}

fn colour(c: Option<[u8; 4]>) -> Value {
    match c {
        Some([r, g, b, a]) => json!(format!("#{r:02x}{g:02x}{b:02x}{a:02x}")),
        None => Value::Null,
    }
}

fn round(v: f32) -> Value {
    if v.is_finite() { json!((v * 100.0).round() / 100.0) } else { json!(0.0) }
}

fn cmds(list: &[Cmd]) -> Value {
    Value::Array(
        list.iter()
            .map(|c| match *c {
                Cmd::Move(x, y) => json!(["M", round(x), round(y)]),
                Cmd::Line(x, y) => json!(["L", round(x), round(y)]),
                Cmd::Quad(a, b, x, y) => json!(["Q", round(a), round(b), round(x), round(y)]),
                Cmd::Cubic(a, b, c, d, x, y) => json!(["C", round(a), round(b), round(c), round(d), round(x), round(y)]),
                Cmd::Close => json!(["Z"]),
            })
            .collect(),
    )
}

/// `tex` typeset at `size` pixels to the em (`display` for a display equation), as JSON: its
/// `width`, `ascent`, `descent` and `shapes`, each with a `t` of glyph, text, line, rect or path.
pub fn layout(tex: &str, size: f32, display: bool) -> String {
    let set = typeset(tex, size, display, &Estimate);
    let shapes: Vec<Value> = set
        .shapes
        .iter()
        .map(|s| match s {
            Shape::Glyph { x, y, face, ch, size, color } => {
                json!({ "t": "glyph", "x": round(*x), "y": round(*y), "face": face, "ch": ch.to_string(), "size": round(*size), "color": colour(*color) })
            }
            Shape::Text { x, y, text, size, italic, color } => {
                json!({ "t": "text", "x": round(*x), "y": round(*y), "text": text, "size": round(*size), "italic": italic, "color": colour(*color) })
            }
            Shape::Line { from, to, thickness, dashed, color } => json!({
                "t": "line", "x1": round(from.0), "y1": round(from.1), "x2": round(to.0), "y2": round(to.1),
                "w": round(*thickness), "dashed": dashed, "color": colour(*color)
            }),
            Shape::Rect { x, y, width, height, color } => {
                json!({ "t": "rect", "x": round(*x), "y": round(*y), "w": round(*width), "h": round(*height), "color": colour(*color) })
            }
            Shape::Path { x, y, cmds: list, fill, stroke, color } => {
                json!({ "t": "path", "x": round(*x), "y": round(*y), "fill": fill, "w": round(*stroke), "cmds": cmds(list), "color": colour(*color) })
            }
        })
        .collect();
    json!({ "width": round(set.width), "ascent": round(set.ascent), "descent": round(set.descent), "shapes": shapes }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fraction_comes_out_as_glyphs_and_a_bar_with_a_size() {
        let out: Value = serde_json::from_str(&layout(r"\frac{a}{b}", 20.0, true)).expect("json");
        assert!(out["width"].as_f64().unwrap_or(0.0) > 0.0);
        assert!(out["ascent"].as_f64().unwrap_or(0.0) > 0.0);
        let shapes = out["shapes"].as_array().expect("shapes");
        assert!(shapes.iter().any(|s| s["t"] == "glyph" && s["ch"] == "a"), "{shapes:?}");
        assert!(shapes.iter().any(|s| s["t"] == "line" || s["t"] == "rect"), "the bar: {shapes:?}");
    }

    #[test]
    fn nonsense_is_drawn_as_what_it_says_and_nothing_breaks() {
        for tex in ["", "\\", "\\frac{", "{{{{", "\\unknowncommand x", "\u{0}"] {
            let out: Value = serde_json::from_str(&layout(tex, 18.0, false)).expect("json");
            assert!(out["shapes"].is_array(), "{tex}");
        }
        let _ = layout("x", f32::NAN, true);
    }
}
