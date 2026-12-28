//! Ink drawings as data (RFC 0003). The stroke data is the source of truth: a JSON form keeps it,
//! with any metadata a drawing carries, and an SVG form is only a view of it.

use std::collections::BTreeMap;

/// The version of the JSON form. A reader refuses a version it does not know.
pub const SCHEMA_VERSION: u32 = 1;

/// How deeply the JSON form may nest. Real ink data nests about four levels (the document, the
/// strokes, a stroke, its points); anything far past that is not ink data, and following it
/// would recurse until the stack gives out, which aborts the process instead of erroring.
const MAX_DEPTH: usize = 64;

/// One sampled point of a stroke, as the pen reported it.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
    /// 0 to 1, or `None` when the pen gave no pressure.
    pub pressure: Option<f32>,
}

/// One stroke: its points, colour and width.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub points: Vec<Point>,
    /// `#RRGGBB`, or `None` for the automatic colour.
    pub colour: Option<String>,
    pub width: f32,
    /// Drawn see-through, as a highlighter is.
    pub highlighter: bool,
}

/// A drawing's stroke data and the metadata it carries. The map is open-ended: keys this version
/// does not know are kept as they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InkData {
    pub strokes: Vec<Stroke>,
    pub meta: BTreeMap<String, String>,
}

impl InkData {
    /// The JSON form, with keys in a fixed order so the same data always writes the same bytes.
    pub fn to_json(&self) -> String {
        let mut out = format!("{{\n  \"schema\": {SCHEMA_VERSION},\n  \"strokes\": [");
        for (i, stroke) in self.strokes.iter().enumerate() {
            out.push_str(if i == 0 { "\n" } else { ",\n" });
            let colour = stroke.colour.as_deref().map_or("null".to_string(), json_string);
            out.push_str(&format!("    {{\"colour\": {colour}, \"width\": {}, \"highlighter\": {}, \"points\": [", stroke.width, stroke.highlighter));
            for (j, p) in stroke.points.iter().enumerate() {
                if j > 0 {
                    out.push_str(", ");
                }
                let pressure = p.pressure.map_or("null".to_string(), |v| v.to_string());
                out.push_str(&format!("[{}, {}, {pressure}]", p.x, p.y));
            }
            out.push_str("]}");
        }
        out.push_str(if self.strokes.is_empty() { "],\n" } else { "\n  ],\n" });
        out.push_str("  \"meta\": {");
        for (i, (key, value)) in self.meta.iter().enumerate() {
            out.push_str(if i == 0 { "\n" } else { ",\n" });
            out.push_str(&format!("    {}: {}", json_string(key), json_string(value)));
        }
        out.push_str(if self.meta.is_empty() { "}\n}\n" } else { "\n  }\n}\n" });
        out
    }

    /// Reads the JSON form. A document whose schema is not [`SCHEMA_VERSION`] is an error.
    pub fn from_json(text: &str) -> Result<InkData, String> {
        let root = Parser::new(text).value(0)?;
        let schema = root.field("schema").and_then(Json::number).ok_or("no schema version")?;
        if schema as u32 != SCHEMA_VERSION {
            return Err(format!("unknown ink schema version {schema}"));
        }
        let mut strokes = Vec::new();
        for stroke in root.field("strokes").and_then(Json::array).ok_or("no strokes")? {
            let colour = match stroke.field("colour") {
                Some(Json::String(text)) => Some(text.clone()),
                Some(Json::Null) | None => None,
                Some(_) => return Err("a stroke colour is not text".into()),
            };
            let width = stroke.field("width").and_then(Json::number).ok_or("a stroke has no width")? as f32;
            let highlighter = matches!(stroke.field("highlighter"), Some(Json::Bool(true)));
            let mut points = Vec::new();
            for p in stroke.field("points").and_then(Json::array).ok_or("a stroke has no points")? {
                let v = p.array().ok_or("a point is not a list")?;
                let num = |i: usize| v.get(i).and_then(Json::number).map(|n| n as f32).ok_or("a point is short");
                let pressure = match v.get(2) {
                    Some(Json::Null) | None => None,
                    Some(value) => Some(value.number().ok_or("a pressure is not a number")? as f32),
                };
                points.push(Point { x: num(0)?, y: num(1)?, pressure });
            }
            strokes.push(Stroke { points, colour, width, highlighter });
        }
        let mut meta = BTreeMap::new();
        if let Some(Json::Object(fields)) = root.field("meta") {
            for (key, value) in fields {
                meta.insert(key.clone(), value.string().ok_or("a metadata value is not text")?.to_string());
            }
        }
        Ok(InkData { strokes, meta })
    }

    /// The SVG view: one path per stroke, sized to the strokes' extent. It is derived from the data
    /// and can be rebuilt at any time.
    pub fn to_svg(&self) -> String {
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in self.strokes.iter().flat_map(|s| &s.points) {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        if min_x > max_x {
            (min_x, min_y, max_x, max_y) = (0.0, 0.0, 1.0, 1.0);
        }
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\" class=\"ink\">\n",
            min_x,
            min_y,
            (max_x - min_x).max(1.0),
            (max_y - min_y).max(1.0)
        );
        for stroke in &self.strokes {
            let mut d = String::new();
            for (i, p) in stroke.points.iter().enumerate() {
                d.push_str(&format!("{} {} {} ", if i == 0 { "M" } else { "L" }, p.x, p.y));
            }
            out.push_str(&format!(
                "  <path d=\"{}\" stroke=\"{}\" stroke-width=\"{}\" fill=\"none\" stroke-linecap=\"round\"/>\n",
                d.trim_end(),
                xml_attr(stroke.colour.as_deref().unwrap_or("#000000")),
                stroke.width
            ));
        }
        out.push_str("</svg>\n");
        out
    }
}

fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn xml_attr(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;")
}

#[derive(Debug)]
enum Json {
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
    Bool(bool),
    Null,
}

impl Json {
    fn field(&self, name: &str) -> Option<&Json> {
        match self {
            Json::Object(fields) => fields.iter().find(|(k, _)| k == name).map(|(_, v)| v),
            _ => None,
        }
    }
    fn number(&self) -> Option<f64> {
        match self {
            Json::Number(n) => Some(*n),
            _ => None,
        }
    }
    fn string(&self) -> Option<&str> {
        match self {
            Json::String(s) => Some(s),
            _ => None,
        }
    }
    fn array(&self) -> Option<&Vec<Json>> {
        match self {
            Json::Array(a) => Some(a),
            _ => None,
        }
    }
}

struct Parser<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

impl<'a> Parser<'a> {
    fn new(text: &'a str) -> Self {
        Parser { chars: text.chars().peekable() }
    }

    fn skip_space(&mut self) {
        while matches!(self.chars.peek(), Some(c) if c.is_whitespace()) {
            self.chars.next();
        }
    }

    fn expect(&mut self, want: char) -> Result<(), String> {
        self.skip_space();
        match self.chars.next() {
            Some(c) if c == want => Ok(()),
            other => Err(format!("expected '{want}', found {other:?}")),
        }
    }

    fn value(&mut self, depth: usize) -> Result<Json, String> {
        if depth > MAX_DEPTH {
            return Err("the ink data is nested too deeply".into());
        }
        self.skip_space();
        match self.chars.peek().copied() {
            Some('{') => {
                self.chars.next();
                let mut fields = Vec::new();
                self.skip_space();
                if self.chars.peek() == Some(&'}') {
                    self.chars.next();
                    return Ok(Json::Object(fields));
                }
                loop {
                    let key = self.string()?;
                    self.expect(':')?;
                    fields.push((key, self.value(depth + 1)?));
                    self.skip_space();
                    match self.chars.next() {
                        Some(',') => continue,
                        Some('}') => return Ok(Json::Object(fields)),
                        other => return Err(format!("expected ',' or '}}', found {other:?}")),
                    }
                }
            }
            Some('[') => {
                self.chars.next();
                let mut items = Vec::new();
                self.skip_space();
                if self.chars.peek() == Some(&']') {
                    self.chars.next();
                    return Ok(Json::Array(items));
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    self.skip_space();
                    match self.chars.next() {
                        Some(',') => continue,
                        Some(']') => return Ok(Json::Array(items)),
                        other => return Err(format!("expected ',' or ']', found {other:?}")),
                    }
                }
            }
            Some('"') => Ok(Json::String(self.string()?)),
            Some(c) if c == '-' || c.is_ascii_digit() => {
                let mut text = String::new();
                while matches!(self.chars.peek(), Some(c) if c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E')) {
                    text.push(self.chars.next().unwrap_or_default());
                }
                text.parse::<f64>().map(Json::Number).map_err(|_| format!("bad number {text}"))
            }
            Some(_) => {
                let mut word = String::new();
                while matches!(self.chars.peek(), Some(c) if c.is_ascii_alphabetic()) {
                    word.push(self.chars.next().unwrap_or_default());
                }
                match word.as_str() {
                    "true" => Ok(Json::Bool(true)),
                    "false" => Ok(Json::Bool(false)),
                    "null" => Ok(Json::Null),
                    _ => Err(format!("unexpected text {word}")),
                }
            }
            None => Err("unexpected end of the ink data".into()),
        }
    }

    fn string(&mut self) -> Result<String, String> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            match self.chars.next() {
                Some('"') => return Ok(out),
                Some('\\') => match self.chars.next() {
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('u') => {
                        let hex: String = (0..4).filter_map(|_| self.chars.next()).collect();
                        let code = u32::from_str_radix(&hex, 16).map_err(|_| "bad escape".to_string())?;
                        out.push(char::from_u32(code).ok_or("bad escape")?);
                    }
                    Some(c) => out.push(c),
                    None => return Err("unterminated string".into()),
                },
                Some(c) => out.push(c),
                None => return Err("unterminated string".into()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> InkData {
        let mut meta = BTreeMap::new();
        meta.insert("source".into(), "OneNote \"page\" 3".into());
        meta.insert("tool".into(), "pen\nfine".into());
        InkData {
            strokes: vec![
                Stroke {
                    points: vec![Point { x: 1.5, y: 2.0, pressure: Some(0.25) }, Point { x: 3.0, y: 4.5, pressure: None }],
                    colour: Some("#1E8A44".into()),
                    width: 3.0,
                    highlighter: false,
                },
                Stroke { points: vec![Point { x: 10.0, y: 10.0, pressure: Some(0.5) }], colour: None, width: 1.0, highlighter: true },
            ],
            meta,
        }
    }

    #[test]
    fn the_json_form_reads_back_the_same_data() {
        let data = sample();
        assert_eq!(InkData::from_json(&data.to_json()).expect("read"), data);
    }

    #[test]
    fn unknown_metadata_keys_survive_a_round_trip() {
        let mut data = sample();
        data.meta.insert("a-future-field".into(), "kept".into());
        let back = InkData::from_json(&data.to_json()).expect("read");
        assert_eq!(back.meta.get("a-future-field").map(String::as_str), Some("kept"));
    }

    #[test]
    fn an_empty_drawing_round_trips() {
        let data = InkData::default();
        assert_eq!(InkData::from_json(&data.to_json()).expect("read"), data);
    }

    #[test]
    fn the_same_data_writes_the_same_bytes() {
        assert_eq!(sample().to_json(), sample().to_json());
    }

    #[test]
    fn a_newer_schema_is_refused() {
        let text = sample().to_json().replace("\"schema\": 1", "\"schema\": 2");
        assert!(InkData::from_json(&text).is_err());
    }

    #[test]
    fn deeply_nested_ink_json_is_refused_instead_of_overflowing_the_stack() {
        // Each of these is small as a file and deep as a structure. The reader must answer
        // with an error; following the nesting would abort the process.
        assert!(InkData::from_json(&"[".repeat(100_000)).is_err());
        assert!(InkData::from_json(&"{\"a\":".repeat(100_000)).is_err());
        let deep = format!("{{\"schema\": 1, \"strokes\": [], \"meta\": {{}}, \"x\": {}1{}}}", "[".repeat(1_000), "]".repeat(1_000));
        assert!(InkData::from_json(&deep).is_err());
    }

    #[test]
    fn nesting_a_real_document_could_have_still_reads() {
        // An unknown field nested well past the four levels real ink data uses, but inside
        // the limit, is still read and passed over.
        let nested = format!("{{\"schema\": 1, \"strokes\": [], \"meta\": {{}}, \"x\": {}1{}}}", "[".repeat(32), "]".repeat(32));
        assert_eq!(InkData::from_json(&nested).expect("read"), InkData::default());
    }

    #[test]
    fn the_svg_view_has_one_path_per_stroke_and_escapes_colour() {
        let mut data = sample();
        data.strokes[0].colour = Some("red\"><script>".into());
        let svg = data.to_svg();
        assert_eq!(svg.matches("<path ").count(), 2);
        assert!(!svg.contains("<script>"), "{svg}");
    }
}
