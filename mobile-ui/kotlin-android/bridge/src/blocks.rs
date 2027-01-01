//! The page's blocks and boxes as JSON, for the Kotlin page view.
//!
//! The shared content model is `notecraft_formats::markdown::{Block, Span}` (see
//! `docs/dom_serialization/page-model.md`). The app draws and edits that model; this module is
//! the one place that turns it into JSON and back. Reading back is total: a missing or wrong
//! field takes its default, so nothing the app sends can make the bridge fail.
//!
//! A block is an object with `t` (its kind) and `emoji`, plus the kind's own fields:
//!
//! ```text
//! heading    level, spans            item   ordered, number, task, depth, spans, style
//! paragraph  spans                   quote  spans
//! code       lang, text              math   text
//! table      head, rows              rule   (nothing more)
//! image      alt, src, width, height
//! ```
//!
//! A span is an object with `text`, and only the marks it has: `b`, `i`, `s`, `u` and `code`,
//! `math` (true), `script` (`sub` or `sup`), `size` (points), `family`, `colour`, `highlight`,
//! `link` and `image`.

use notecraft_formats::markdown::{Block, Script, Span};
use notecraft_model::Container;
use serde_json::{Map, Value, json};

/// The most blocks, rows or cells taken from the app at once. A page is never near it; it
/// keeps a damaged message from asking for unbounded memory.
const MAX_ITEMS: usize = 100_000;

/// The deepest list item taken from the app.
const MAX_DEPTH: usize = 32;

pub fn span_to_json(span: &Span) -> Value {
    let mut o = Map::new();
    o.insert("text".into(), json!(span.text));
    let flags = [("b", span.bold), ("i", span.italic), ("s", span.strike), ("u", span.underline), ("code", span.code), ("math", span.math)];
    for (key, on) in flags {
        if on {
            o.insert(key.into(), json!(true));
        }
    }
    match span.script {
        Some(Script::Subscript) => {
            o.insert("script".into(), json!("sub"));
        }
        Some(Script::Superscript) => {
            o.insert("script".into(), json!("sup"));
        }
        None => {}
    }
    if let Some(size) = span.font_size {
        o.insert("size".into(), json!(size));
    }
    let texts =
        [("family", &span.font_family), ("colour", &span.colour), ("highlight", &span.highlight), ("link", &span.link), ("image", &span.image)];
    for (key, value) in texts {
        if let Some(v) = value {
            o.insert(key.into(), json!(v));
        }
    }
    Value::Object(o)
}

pub fn spans_to_json(spans: &[Span]) -> Value {
    Value::Array(spans.iter().map(span_to_json).collect())
}

pub fn block_to_json(block: &Block) -> Value {
    let mut o = match block {
        Block::Heading { level, spans, .. } => json!({"t": "heading", "level": level, "spans": spans_to_json(spans)}),
        Block::Paragraph(spans, _) => json!({"t": "paragraph", "spans": spans_to_json(spans)}),
        Block::Item { ordered, number, task, depth, spans, style, .. } => {
            json!({"t": "item", "ordered": ordered, "number": number, "task": task, "depth": depth, "spans": spans_to_json(spans), "style": style})
        }
        Block::Quote(spans, _) => json!({"t": "quote", "spans": spans_to_json(spans)}),
        Block::Code { lang, text, .. } => json!({"t": "code", "lang": lang, "text": text}),
        Block::MathBlock(text, _) => json!({"t": "math", "text": text}),
        Block::Table { head, rows, .. } => json!({
            "t": "table",
            "head": Value::Array(head.iter().map(|cell| spans_to_json(cell)).collect()),
            "rows": Value::Array(rows.iter().map(|row| Value::Array(row.iter().map(|cell| spans_to_json(cell)).collect())).collect()),
        }),
        Block::Rule(_) => json!({"t": "rule"}),
        Block::Image { alt, src, width, height, .. } => json!({"t": "image", "alt": alt, "src": src, "width": width, "height": height}),
        // A drawing made of ink (its picture and the links to its stroke data): the app shows
        // the picture and hands the block back as it came.
        Block::Drawing { alt, svg, data, raw, .. } => json!({"t": "drawing", "alt": alt, "svg": svg, "data": data, "raw": raw}),
    };
    if let Some(obj) = o.as_object_mut() {
        obj.insert("emoji".into(), json!(block.emoji()));
    }
    o
}

pub fn blocks_to_json(blocks: &[Block]) -> Value {
    Value::Array(blocks.iter().map(block_to_json).collect())
}

pub fn boxes_to_json(boxes: &[Container]) -> Value {
    Value::Array(
        boxes
            .iter()
            .map(|b| {
                json!({
                    "x": b.x,
                    "y": b.y,
                    "width": b.width,
                    "blocks": b.blocks,
                    "background": b.background,
                    "group": b.group,
                    // A box's own paper, colour and least height, null when it has none, so a
                    // save from the app keeps them.
                    "paper": b.paper,
                    "color": b.colour.map(notecraft_model::container::write_colour),
                    "min_height": b.min_height,
                })
            })
            .collect(),
    )
}

fn text_of(o: &Map<String, Value>, key: &str) -> String {
    o.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn opt_text(o: &Map<String, Value>, key: &str) -> Option<String> {
    o.get(key).and_then(Value::as_str).map(str::to_string)
}

fn flag(o: &Map<String, Value>, key: &str) -> bool {
    o.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn whole(o: &Map<String, Value>, key: &str) -> usize {
    o.get(key).and_then(Value::as_u64).map(|n| usize::try_from(n).unwrap_or(usize::MAX)).unwrap_or(0)
}

fn float(o: &Map<String, Value>, key: &str) -> Option<f32> {
    o.get(key).and_then(Value::as_f64).filter(|v| v.is_finite()).map(|v| v as f32)
}

fn list(v: Option<&Value>) -> impl Iterator<Item = &Value> {
    v.and_then(Value::as_array).into_iter().flatten().take(MAX_ITEMS)
}

pub fn span_from_json(v: &Value) -> Span {
    let empty = Map::new();
    let o = v.as_object().unwrap_or(&empty);
    Span {
        text: text_of(o, "text"),
        bold: flag(o, "b"),
        italic: flag(o, "i"),
        strike: flag(o, "s"),
        underline: flag(o, "u"),
        script: match o.get("script").and_then(Value::as_str) {
            Some("sub") => Some(Script::Subscript),
            Some("sup") => Some(Script::Superscript),
            _ => None,
        },
        code: flag(o, "code"),
        math: flag(o, "math"),
        font_size: o.get("size").and_then(Value::as_u64).and_then(|n| u8::try_from(n).ok()),
        font_family: opt_text(o, "family"),
        colour: opt_text(o, "colour"),
        highlight: opt_text(o, "highlight"),
        link: opt_text(o, "link"),
        image: opt_text(o, "image"),
    }
}

pub fn spans_from_json(v: Option<&Value>) -> Vec<Span> {
    list(v).map(span_from_json).collect()
}

/// One block from the app, or `None` for something that is not a block (left out).
pub fn block_from_json(v: &Value) -> Option<Block> {
    let o = v.as_object()?;
    let emoji: Vec<String> = list(o.get("emoji")).filter_map(Value::as_str).map(str::to_string).collect();
    let spans = || spans_from_json(o.get("spans"));
    let block = match o.get("t").and_then(Value::as_str)? {
        "heading" => Block::Heading { level: u8::try_from(whole(o, "level").clamp(1, 6)).unwrap_or(1), spans: spans(), emoji },
        "paragraph" => Block::Paragraph(spans(), emoji),
        "item" => Block::Item {
            ordered: flag(o, "ordered"),
            number: whole(o, "number"),
            task: o.get("task").and_then(Value::as_bool),
            depth: whole(o, "depth").min(MAX_DEPTH),
            spans: spans(),
            emoji,
            style: opt_text(o, "style"),
        },
        "quote" => Block::Quote(spans(), emoji),
        "code" => Block::Code { lang: text_of(o, "lang"), text: text_of(o, "text"), emoji },
        "math" => Block::MathBlock(text_of(o, "text"), emoji),
        "table" => Block::Table {
            head: list(o.get("head")).map(|cell| spans_from_json(Some(cell))).collect(),
            rows: list(o.get("rows")).map(|row| list(Some(row)).map(|cell| spans_from_json(Some(cell))).collect()).collect(),
            emoji,
        },
        "rule" => Block::Rule(emoji),
        "image" => Block::Image { alt: text_of(o, "alt"), src: text_of(o, "src"), width: float(o, "width"), height: float(o, "height"), emoji },
        "drawing" => Block::Drawing { alt: text_of(o, "alt"), svg: text_of(o, "svg"), data: text_of(o, "data"), raw: text_of(o, "raw"), emoji },
        _ => return None,
    };
    Some(block)
}

/// Whether `blocks` come back from the app exactly as they were sent. A page past the limits the
/// app's messages are read with (more than [`MAX_ITEMS`] blocks, rows or spans, or a list deeper
/// than [`MAX_DEPTH`]) would lose the rest on its next save, so it stays read only.
pub fn survive_the_app(blocks: &[Block]) -> bool {
    blocks_from_json(&blocks_to_json(blocks)) == blocks
}

pub fn blocks_from_json(v: &Value) -> Vec<Block> {
    list(Some(v)).filter_map(block_from_json).collect()
}

/// The boxes from the app, or `None` when it sent none (`null` or not a list). The block counts
/// are trimmed so they never claim more blocks than the page has.
pub fn boxes_from_json(v: &Value, blocks: usize) -> Option<Vec<Container>> {
    let items = v.as_array()?;
    let mut left = blocks;
    let mut out = Vec::new();
    for item in items.iter().take(MAX_ITEMS) {
        let Some(o) = item.as_object() else { continue };
        let count = whole(o, "blocks").min(left);
        left -= count;
        out.push(Container {
            x: float(o, "x").unwrap_or(0.0),
            y: float(o, "y").unwrap_or(0.0),
            width: float(o, "width").unwrap_or(notecraft_model::container::MIN_WIDTH),
            blocks: count,
            background: flag(o, "background"),
            // The group a box is moved with on the desktop, kept as it came (0: none).
            group: u32::try_from(whole(o, "group")).unwrap_or(0),
            paper: o.get("paper").and_then(Value::as_str).and_then(notecraft_model::container::paper_id),
            colour: o.get("color").and_then(Value::as_str).and_then(notecraft_model::container::parse_colour),
            min_height: float(o, "min_height").filter(|h| *h > 0.0),
        });
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_formats::boxes;
    use notecraft_model::PageFormat;

    /// Every kind of block, with marks, goes to JSON and comes back the same.
    #[test]
    fn every_block_kind_survives_the_trip_through_json() {
        let md = "# Title\n\nSome **bold** and *italic* and ~~gone~~ and `code`.\n\n- [x] done\n- [ ] open\n  1. inner\n\n> quoted\n\n```rust\nfn main() {}\n```\n\n$$\nx^2\n$$\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n---\n\n![a cat](assets/cat.png)\n\n![a sketch](assets/sketch.svg)\n\n[ink data](assets/sketch.json) \u{b7} [original ink](assets/sketch.isf)\n";
        let (blocks, _) = boxes::read(PageFormat::Cmgfm, md);
        assert!(blocks.len() >= 9, "the sample reads as many blocks: {blocks:?}");
        assert!(blocks.iter().any(|b| matches!(b, Block::Drawing { .. })), "the sample has a drawing: {blocks:?}");
        let back = blocks_from_json(&blocks_to_json(&blocks));
        assert_eq!(back.len(), blocks.len());
        for (i, (got, want)) in back.iter().zip(&blocks).enumerate() {
            assert_eq!(got, want, "block {i} changed on the way: {}", block_to_json(want));
        }
    }

    #[test]
    fn spans_keep_their_styles() {
        let span = Span {
            text: "x".into(),
            bold: true,
            script: Some(Script::Superscript),
            font_size: Some(14),
            font_family: Some("Noto Sans".into()),
            colour: Some("#ff0000".into()),
            highlight: Some("#ffff00".into()),
            link: Some("https://example.com".into()),
            ..Span::default()
        };
        assert_eq!(span_from_json(&span_to_json(&span)), span);
    }

    #[test]
    fn junk_from_the_app_reads_as_nothing_rather_than_failing() {
        for junk in [json!(null), json!(7), json!("text"), json!([1, "two", null, {"t": "no-such-kind"}, {"t": 3}])] {
            assert!(blocks_from_json(&junk).is_empty(), "{junk}");
        }
        let odd = json!([{"t": "heading", "level": 99, "spans": "not a list"}, {"t": "item", "depth": 1_000_000, "number": 0}]);
        let blocks = blocks_from_json(&odd);
        assert_eq!(blocks.len(), 2);
        assert!(matches!(blocks.first(), Some(Block::Heading { level: 6, .. })));
        assert!(matches!(blocks.get(1), Some(Block::Item { depth: 32, number: 0, .. })));
    }

    /// A table made on the phone (Insert Table: 3 x 3, every cell empty) is saved and read back
    /// as a 3 x 3 table in both page formats, and the page stays one the app can edit.
    #[test]
    fn an_empty_new_table_survives_a_save_in_both_formats() {
        let app = json!([
            {"t": "paragraph", "spans": [{"text": "Before"}]},
            {"t": "table", "head": [[], [], []], "rows": [[[], [], []], [[], [], []]]},
            {"t": "paragraph", "spans": [{"text": "After"}]},
        ]);
        let blocks = blocks_from_json(&app);
        for format in [PageFormat::Html, PageFormat::Cmgfm] {
            let written = boxes::write(format, &blocks, None);
            let (back, _) = boxes::read(format, &written);
            assert_eq!(back.len(), 3, "{format:?}: {written}");
            let Some(Block::Table { head, rows, .. }) = back.get(1) else { panic!("{format:?}: no table in {written}") };
            assert_eq!(head.len(), 3, "{format:?}: {written}");
            assert_eq!(rows.len(), 2, "{format:?}: {written}");
            assert!(rows.iter().all(|r| r.len() == 3), "{format:?}: {written}");
            assert!(crate::round_trips(format, &written), "{format:?}: the page would open read only: {written}");
        }
    }

    /// Words in a cell given a look on the phone (bold, a colour, a highlight, a font size) are
    /// written and read back with it in both page formats, and the page stays editable.
    #[test]
    fn a_cells_marks_and_colours_survive_a_save_in_both_formats() {
        let app = json!([
            {"t": "table",
             "head": [[{"text": "Day"}], [{"text": "Plan"}]],
             "rows": [[[{"text": "Sat"}], [
                {"text": "Hike", "b": true},
                {"text": " at "},
                {"text": "nine", "colour": "#c00000", "highlight": "#ffff00", "size": 14},
             ]]]},
        ]);
        let blocks = blocks_from_json(&app);
        for format in [PageFormat::Html, PageFormat::Cmgfm] {
            let written = boxes::write(format, &blocks, None);
            let (back, _) = boxes::read(format, &written);
            let Some(Block::Table { rows, .. }) = back.first() else { panic!("{format:?}: no table in {written}") };
            let cell = &rows[0][1];
            let bold = cell.iter().find(|s| s.text == "Hike").unwrap_or_else(|| panic!("{format:?}: {written}"));
            assert!(bold.bold, "{format:?}: {written}");
            if format == PageFormat::Html {
                let nine = cell.iter().find(|s| s.text == "nine").unwrap_or_else(|| panic!("{format:?}: {written}"));
                assert_eq!(nine.colour.as_deref().map(str::to_ascii_lowercase).as_deref(), Some("#c00000"), "{written}");
                assert_eq!(nine.highlight.as_deref().map(str::to_ascii_lowercase).as_deref(), Some("#ffff00"), "{written}");
                assert_eq!(nine.font_size, Some(14), "{written}");
            }
            assert!(crate::round_trips(format, &written), "{format:?}: the page would open read only: {written}");
        }
    }

    /// An empty line is written but not read back as a block, while an empty heading or list
    /// item is. The app numbers its alignment and table looks by the blocks as they are read
    /// back, so it leaves empty paragraphs and quotes out of a save (`PageEditor.savedPlaces`);
    /// this says when the page formats stop agreeing with that.
    #[test]
    fn an_empty_line_is_not_read_back_but_an_empty_heading_or_item_is() {
        for (kind, kept) in [("paragraph", false), ("heading", true), ("item", true)] {
            let app = json!([
                {"t": "paragraph", "spans": [{"text": "a"}]},
                {"t": kind, "spans": [], "level": 1, "ordered": false, "number": 0, "task": null, "depth": 0},
                {"t": "paragraph", "spans": [{"text": "b"}]},
            ]);
            for format in [PageFormat::Html, PageFormat::Cmgfm] {
                let written = boxes::write(format, &blocks_from_json(&app), None);
                let (back, _) = boxes::read(format, &written);
                assert_eq!(back.len(), if kept { 3 } else { 2 }, "{kind} {format:?}: {written:?}");
            }
        }
        // A line of only spaces is read back as no line too, and so is a quote of them in HTML;
        // in CMGFM `> ` starts a quote, so there it is read back.
        for text in [" ", "  \t ", "\u{a0}"] {
            for (kind, format, kept) in [
                ("paragraph", PageFormat::Html, false),
                ("paragraph", PageFormat::Cmgfm, false),
                ("quote", PageFormat::Html, false),
                ("quote", PageFormat::Cmgfm, true),
            ] {
                let app = json!([
                    {"t": "paragraph", "spans": [{"text": "a"}]},
                    {"t": kind, "spans": [{"text": text}]},
                    {"t": "paragraph", "spans": [{"text": "b"}]},
                ]);
                let written = boxes::write(format, &blocks_from_json(&app), None);
                let (back, _) = boxes::read(format, &written);
                assert_eq!(back.len(), if kept { 3 } else { 2 }, "{kind} {text:?} {format:?}: {written:?}");
            }
        }
    }

    #[test]
    fn a_page_past_the_apps_limits_is_not_cut_short_by_a_save() {
        let item = |depth: u64| block_from_json(&json!({"t": "item", "depth": depth, "spans": [{"text": "x"}]})).expect("item");
        let x = vec![span_from_json(&json!({"text": "x"}))];
        let deep = Block::Item { ordered: false, number: 0, task: None, depth: MAX_DEPTH + 1, spans: x, emoji: Vec::new(), style: None };
        assert!(survive_the_app(&[item(3), item(MAX_DEPTH as u64)]));
        assert!(!survive_the_app(&[deep]), "a list deeper than the app reads");
        let line = block_from_json(&json!({"t": "paragraph", "spans": [{"text": "x"}]})).expect("line");
        assert!(survive_the_app(&vec![line.clone(); 3]));
        assert!(!survive_the_app(&vec![line; MAX_ITEMS + 1]), "more lines than the app reads");
    }

    #[test]
    fn boxes_never_claim_more_blocks_than_the_page_has() {
        let boxes =
            boxes_from_json(&json!([{"x": 10, "y": 20, "width": 300, "blocks": 5}, {"x": 0, "y": 0, "width": 200, "blocks": 5}]), 6).expect("boxes");
        assert_eq!(boxes.iter().map(|b| b.blocks).collect::<Vec<_>>(), [5, 1]);
        assert_eq!(boxes_from_json(&json!(null), 3), None);
    }

    /// A box's own paper, colour and least height from the desktop go to the app and come back,
    /// so a save on the phone doesn't take a box's background off; unknown values read as none.
    #[test]
    fn a_boxs_background_survives_the_trip_through_the_app() {
        use notecraft_model::container::BoxColour;
        let sent = vec![
            Container {
                paper: Some("college"),
                colour: Some(BoxColour::Named(notecraft_model::NodeColor::Teal)),
                min_height: Some(260.0),
                ..Container::new(0.0, 0.0, 300.0, 1)
            },
            Container { colour: Some(BoxColour::Exact([0xFF, 0xF4, 0xB8])), ..Container::new(340.0, 0.0, 300.0, 1) },
        ];
        let back = boxes_from_json(&boxes_to_json(&sent), 2).expect("boxes");
        assert_eq!(back, sent);
        let odd = boxes_from_json(&json!([{"blocks": 1, "paper": "tartan", "color": "crimson", "min_height": -3.0}]), 1).expect("boxes");
        assert_eq!((odd[0].paper, odd[0].colour, odd[0].min_height), (None, None, None));
    }

    /// A box's group from the desktop goes to the app and comes back, so a save on the phone
    /// doesn't break the group up; nonsense reads as no group.
    #[test]
    fn a_boxs_group_survives_the_trip_through_the_app() {
        let sent = vec![Container { group: 7, ..Container::new(1.0, 2.0, 300.0, 2) }];
        let back = boxes_from_json(&boxes_to_json(&sent), 2).expect("boxes");
        assert_eq!(back, sent);
        let odd = boxes_from_json(&json!([{"blocks": 1, "group": 1_u64 << 40}, {"blocks": 1, "group": "x"}]), 2).expect("boxes");
        assert_eq!(odd.iter().map(|b| b.group).collect::<Vec<_>>(), [0, 0]);
    }
}
