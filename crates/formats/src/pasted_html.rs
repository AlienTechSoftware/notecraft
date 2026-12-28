//! Cleans the HTML another program puts on the clipboard into the plain HTML that
//! [`crate::html::to_markdown`] reads, so a paste keeps its formatting.
//!
//! Browsers, Word, Outlook and OneNote rarely write `<b>` or `<span style="font-size: 14pt">`.
//! A browser writes its computed styles (`font-weight: 700; font-size: 18.6667px;
//! color: rgb(192, 0, 0)`), Word and Outlook write single-quoted and unquoted attributes,
//! decimal points (`font-size:14.0pt`) and lists as paragraphs with a hidden bullet, and OneNote
//! writes bold as `font-weight:bold` on a span. Read as they are, all of that was dropped and a
//! paste came in as plain text (issue: formatting stripped on paste).
//!
//! Here each run of text gets the look it has where it is, from its tags and its inline styles
//! together. Runs are written as `<b>`, `<i>`, `<u>`, `<s>` and one NoteCraft `<span style>` with
//! sizes in whole points and colours as `#rrggbb`. Structure (paragraphs, headings, lists,
//! quotes, tables, links, pictures, code) is kept and every other attribute is dropped.

use crate::html::{escape, unescape};
use std::collections::HashMap;

/// The look of a run of text.
#[derive(Clone, Debug, Default, PartialEq)]
struct Look {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    size: Option<u8>,
    family: Option<String>,
    colour: Option<String>,
    highlight: Option<String>,
    hidden: bool,
}

/// Tags kept as structure, written without their attributes except those named in
/// [`kept_attributes`].
const STRUCTURE: &[&str] = &[
    "p",
    "div",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "ul",
    "ol",
    "li",
    "blockquote",
    "pre",
    "code",
    "br",
    "hr",
    "table",
    "thead",
    "tbody",
    "tfoot",
    "tr",
    "td",
    "th",
    "a",
    "img",
    "sub",
    "sup",
];

/// Tags whose content is never text on the page.
const SKIPPED: &[&str] = &["script", "style", "head", "title", "xml", "template", "noscript"];

/// Void tags, which have no closing tag of their own.
const VOID: &[&str] = &["br", "hr", "img", "meta", "link", "input", "wbr", "col", "area", "base", "source"];

/// One open element: its name, the look inside it, and whether it was written out.
struct Open {
    name: String,
    look: Look,
    written: bool,
    math: bool,
    content_start: usize,
}

#[derive(Default)]
struct Cleaner {
    out: String,
    stack: Vec<Open>,
    /// Positions of each open tag, so an unmatched close never rescans the stack.
    open_positions: HashMap<String, Vec<usize>>,
    /// Text waiting to be written, with the look it has.
    run: String,
    run_look: Look,
    in_pre: usize,
    in_code: usize,
    in_math: usize,
    in_heading: usize,
    in_link: usize,
    /// The lists opened for Word's list paragraphs: whether each is numbered.
    word_lists: Vec<bool>,
    /// A Word list paragraph whose bullet has not been read yet: its level.
    word_item: Option<usize>,
    /// Whether the open `p` is a Word list item, closed as `</li>`.
    word_item_open: bool,
}

/// Cleans clipboard HTML for [`crate::html::to_markdown`]. See the module documentation.
pub fn clean(html: &str) -> String {
    let mut c = Cleaner::default();
    // ASCII case conversion preserves offsets, including through non-ASCII text.
    let lower = html.to_ascii_lowercase();
    let lower_suffix = |rest: &str| lower.get(html.len() - rest.len()..).unwrap_or_default();
    let mut rest = html;
    while !rest.is_empty() {
        let Some(lt) = rest.find('<') else {
            c.text(rest);
            break;
        };
        if lt > 0 {
            c.text(rest.get(..lt).unwrap_or_default());
        }
        rest = rest.get(lt..).unwrap_or_default();
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after.find("-->").and_then(|end| after.get(end + 3..)).unwrap_or_default();
            continue;
        }
        if let Some(after) = rest.strip_prefix("<![") {
            // Word's `<![if !supportLists]>` holds the bullet it draws itself; its text tells a
            // numbered list from a bulleted one, and is not part of the item.
            let end = after.find("]>").unwrap_or(after.len());
            let directive = after.get(..end).unwrap_or_default().to_ascii_lowercase();
            rest = after.get(end + 2..).unwrap_or_default();
            if directive.contains("supportlists") {
                let close = lower_suffix(rest).find("<![endif]>").unwrap_or(rest.len());
                let marker = rest.get(..close).unwrap_or_default();
                rest = rest.get(close..).and_then(|r| r.get("<![endif]>".len().min(r.len())..)).unwrap_or_default();
                c.word_marker(&crate::html::strip_tags(marker));
            }
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            rest = rest.find('>').and_then(|end| rest.get(end + 1..)).unwrap_or_default();
            continue;
        }
        if !rest.get(1..).is_some_and(|after| after.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/')) {
            // A bare `<` is text, as in the HTML reader. Keep it and read on, so
            // the words and tags after it are still read as themselves.
            c.text("<");
            rest = rest.get(1..).unwrap_or_default();
            continue;
        }
        let Some(end) = tag_end(rest) else {
            c.text(rest);
            break;
        };
        let raw = rest.get(1..end).unwrap_or_default();
        rest = rest.get(end + 1..).unwrap_or_default();
        let (name, closing, attrs) = split_tag(raw);
        if name.is_empty() {
            c.text(&format!("<{raw}>"));
            continue;
        }
        if SKIPPED.contains(&name.as_str()) && !closing {
            let needle = format!("</{name}");
            rest = match lower_suffix(rest).find(&needle) {
                Some(at) => rest.get(at..).and_then(|r| r.find('>').map(|e| at + e + 1)).and_then(|e| rest.get(e..)).unwrap_or_default(),
                None => "",
            };
            continue;
        }
        // A checkbox, as in a web page's task list, becomes the ballot box of a to-do (#1107).
        if name == "input" && !closing && attribute(&attrs, "type").is_some_and(|kind| kind.eq_ignore_ascii_case("checkbox")) {
            c.text(if attribute(&attrs, "checked").is_some() { "\u{2611} " } else { "\u{2610} " });
            continue;
        }
        // Word's newer bullet: a span marked `mso-list:Ignore`, skipped with what is in it.
        if name == "span" && !closing && style_of(&attrs).is_some_and(|s| s.to_ascii_lowercase().replace(' ', "").contains("mso-list:ignore")) {
            let (inside, after) = span_content(rest, lower_suffix(rest));
            c.word_marker(&crate::html::strip_tags(inside));
            rest = after;
            continue;
        }
        if closing {
            c.close(&name);
        } else {
            c.open(&name, &attrs, raw.trim_end().ends_with('/'));
        }
    }
    c.flush();
    c.close_word_lists(0);
    c.out
}

impl Cleaner {
    fn look(&self) -> Look {
        self.stack.last().map(|o| o.look.clone()).unwrap_or_default()
    }

    fn text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let look = self.look();
        if look.hidden {
            return;
        }
        if self.word_item.is_some() && !text.trim().is_empty() {
            self.start_word_item(false);
        }
        if look != self.run_look {
            self.flush();
            self.run_look = look;
        }
        self.run.push_str(text);
    }

    /// Writes the waiting text in its look. Spaces at its edges stay outside the marks, where
    /// Markdown needs them to be.
    fn flush(&mut self) {
        let run = std::mem::take(&mut self.run);
        if run.is_empty() {
            return;
        }
        let look = &self.run_look;
        if self.in_pre > 0 || self.in_code > 0 || self.in_math > 0 {
            self.out.push_str(&run);
            return;
        }
        let core = run.trim_matches(is_html_space);
        if core.is_empty() {
            self.out.push_str(&run);
            return;
        }
        let start = run.len() - run.trim_start_matches(is_html_space).len();
        let lead = run.get(..start).unwrap_or_default();
        let trail = run.get(start + core.len()..).unwrap_or_default();
        let heading = self.in_heading > 0;
        let link = self.in_link > 0;
        let mut styles = Vec::new();
        if let Some(family) = &look.family {
            styles.push(format!("font-family: {}", crate::markdown::font_family_css(family)));
        }
        if let Some(size) = look.size.filter(|_| !heading) {
            styles.push(format!("font-size: {size}pt"));
        }
        if let Some(colour) = look.colour.as_ref().filter(|_| !link) {
            styles.push(format!("color: {colour}"));
        }
        if let Some(colour) = &look.highlight {
            styles.push(format!("background-color: {colour}"));
        }
        let marks: Vec<&str> = [(look.bold && !heading, "b"), (look.italic, "i"), (look.underline && !link, "u"), (look.strike, "s")]
            .into_iter()
            .filter_map(|(on, tag)| on.then_some(tag))
            .collect();
        self.out.push_str(lead);
        if !styles.is_empty() {
            self.out.push_str(&format!("<span style=\"{}\">", escape(&styles.join("; "))));
        }
        for tag in &marks {
            self.out.push_str(&format!("<{tag}>"));
        }
        self.out.push_str(core);
        for tag in marks.iter().rev() {
            self.out.push_str(&format!("</{tag}>"));
        }
        if !styles.is_empty() {
            self.out.push_str("</span>");
        }
        self.out.push_str(trail);
    }

    fn open(&mut self, name: &str, attrs: &str, self_closing: bool) {
        let parent = self.look();
        let math = self.in_code == 0 && self.in_math == 0 && matches!(name, "p" | "span") && attribute(attrs, "class").as_deref() == Some("math");
        let drawing = name == "figure" && attribute(attrs, "class").is_some_and(|classes| classes.split_whitespace().any(|class| class == "drawing"));
        let structural = STRUCTURE.contains(&name) || math || drawing;
        let word_list = matches!(name, "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
            && style_of(attrs).is_some_and(|s| s.to_ascii_lowercase().contains("mso-list:") && !s.to_ascii_lowercase().contains("mso-list:none"));
        if structural {
            self.flush();
        }
        let block = matches!(name, "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote" | "pre" | "table" | "ul" | "ol" | "hr");
        if block && !word_list && !self.word_lists.is_empty() && !self.inside(&["li", "td", "th"]) {
            self.close_word_lists(0);
        }
        let mut look = parent;
        apply_tag(&mut look, name, attrs);
        if let Some(style) = style_of(attrs) {
            apply_style(&mut look, &style);
        }
        let mut written = false;
        if word_list {
            self.word_item = Some(word_level(&style_of(attrs).unwrap_or_default()));
            self.word_item_open = true;
        } else if math {
            self.out.push_str(&format!("<{name} class=\"math\"{}>", kept_attributes(name, attrs)));
            written = true;
        } else if structural {
            if let Some(start) = self.dropped_block_start(name) {
                let before = self.out.get(start..).unwrap_or_default();
                if self.stack.iter().rev().find(|o| o.written).is_some_and(|o| o.name != "li") {
                    // A table's cell can hold lines, so its paragraphs stay lines (issue #1206).
                    let words = before.trim_end_matches(is_html_space);
                    if !words.is_empty() && !words.ends_with("<br>") {
                        let end = start + words.len();
                        self.out.truncate(end);
                        self.out.push_str("<br>");
                    }
                } else if !before.is_empty() && !before.ends_with(is_html_space) {
                    self.out.push(' ');
                }
            } else if self.in_code == 0 && self.in_math == 0 {
                self.out.push_str(&format!("<{name}{}>", kept_attributes(name, attrs)));
                written = true;
            }
        }
        match name {
            "pre" => self.in_pre += 1,
            "code" => self.in_code += 1,
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => self.in_heading += 1,
            "a" => self.in_link += 1,
            _ => {}
        }
        if VOID.contains(&name) || self_closing {
            self.undo_counters(name);
            return;
        }
        self.in_math += usize::from(math);
        self.open_positions.entry(name.to_string()).or_default().push(self.stack.len());
        self.stack.push(Open { name: name.to_string(), look, written, math, content_start: self.out.len() });
    }

    fn close(&mut self, name: &str) {
        let Some(at) = self.open_positions.get(name).and_then(|positions| positions.last()).copied() else { return };
        // Elements left open inside it end with it, as a browser ends them.
        while self.stack.len() > at {
            let Some(open) = self.stack.pop() else { break };
            if let Some(positions) = self.open_positions.get_mut(&open.name) {
                positions.pop();
                if positions.is_empty() {
                    self.open_positions.remove(&open.name);
                }
            }
            if STRUCTURE.contains(&open.name.as_str()) || open.written {
                self.flush();
            }
            if open.written {
                self.out.push_str(&format!("</{}>", open.name));
            } else if self.word_item_open && matches!(open.name.as_str(), "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
                if self.word_item.is_some() {
                    self.start_word_item(false);
                }
                self.flush();
                self.out.push_str("</li>");
                self.word_item_open = false;
            }
            self.in_math = self.in_math.saturating_sub(usize::from(open.math));
            self.undo_counters(&open.name);
        }
    }

    fn undo_counters(&mut self, name: &str) {
        match name {
            "pre" => self.in_pre = self.in_pre.saturating_sub(1),
            "code" => self.in_code = self.in_code.saturating_sub(1),
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => self.in_heading = self.in_heading.saturating_sub(1),
            "a" => self.in_link = self.in_link.saturating_sub(1),
            _ => {}
        }
    }

    fn inside(&self, names: &[&str]) -> bool {
        self.stack.iter().any(|o| o.written && names.contains(&o.name.as_str()))
    }

    /// A paragraph inside a list item or a table cell would split it: its words join the item,
    /// or become a line of the cell.
    fn dropped_block_start(&self, name: &str) -> Option<usize> {
        if !matches!(name, "p" | "div") || self.in_code > 0 || self.in_math > 0 {
            return None;
        }
        self.stack.iter().rev().find(|o| o.written).filter(|o| matches!(o.name.as_str(), "li" | "td" | "th")).map(|o| o.content_start)
    }

    /// The bullet or number Word drew for the list paragraph being read.
    fn word_marker(&mut self, marker: &str) {
        if self.word_item.is_none() {
            return;
        }
        let marker = unescape(marker);
        let marker = marker.trim_matches(|c: char| c.is_whitespace() || c == '\u{a0}');
        let numbered =
            marker.len() > 1 && marker.ends_with(['.', ')']) && marker.trim_end_matches(['.', ')']).chars().all(|c| c.is_ascii_alphanumeric());
        self.start_word_item(numbered);
    }

    fn start_word_item(&mut self, numbered: bool) {
        let Some(level) = self.word_item.take() else { return };
        self.flush();
        while self.word_lists.len() > level {
            self.close_last_word_list();
        }
        if self.word_lists.len() == level && self.word_lists.last() != Some(&numbered) {
            self.close_last_word_list();
        }
        while self.word_lists.len() < level {
            self.out.push_str(if numbered { "<ol>" } else { "<ul>" });
            self.word_lists.push(numbered);
        }
        self.out.push_str("<li>");
    }

    fn close_last_word_list(&mut self) {
        if let Some(numbered) = self.word_lists.pop() {
            self.out.push_str(if numbered { "</ol>" } else { "</ul>" });
        }
    }

    fn close_word_lists(&mut self, keep: usize) {
        self.flush();
        while self.word_lists.len() > keep {
            self.close_last_word_list();
        }
    }
}

fn is_html_space(c: char) -> bool {
    c.is_ascii_whitespace()
}

/// Where the tag starting at `<` ends, past quoted attribute values. A `<` that
/// does not start a tag (not before a letter or `/`) has no tag end.
fn tag_end(s: &str) -> Option<usize> {
    if !s.get(1..).is_some_and(|after| after.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/')) {
        return None;
    }
    let mut quote: Option<char> = None;
    for (at, c) in s.char_indices().skip(1) {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return Some(at),
            (None, '<') if at == 1 => return None,
            _ => {}
        }
    }
    None
}

fn split_tag(raw: &str) -> (String, bool, String) {
    let raw = raw.trim();
    let (closing, body) = match raw.strip_prefix('/') {
        Some(r) => (true, r.trim_start()),
        None => (false, raw),
    };
    let end = body.find(|c: char| c.is_whitespace() || c == '/').unwrap_or(body.len());
    let name = body.get(..end).unwrap_or_default().to_ascii_lowercase();
    let valid =
        name.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '-'));
    if !valid {
        return (String::new(), closing, String::new());
    }
    (name, closing, body.get(end..).unwrap_or_default().trim().trim_end_matches('/').to_string())
}

/// The value of attribute `key`, double-quoted, single-quoted or bare, with its entities read.
pub(crate) fn attribute(attrs: &str, key: &str) -> Option<String> {
    let chars: Vec<char> = attrs.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        while chars.get(i).is_some_and(|c| c.is_whitespace() || *c == '/') {
            i += 1;
        }
        let start = i;
        while chars.get(i).is_some_and(|c| !c.is_whitespace() && *c != '=' && *c != '/') {
            i += 1;
        }
        let name: String = chars.get(start..i).map(|s| s.iter().collect()).unwrap_or_default();
        while chars.get(i).is_some_and(|c| c.is_whitespace()) {
            i += 1;
        }
        let mut value = None;
        if chars.get(i) == Some(&'=') {
            i += 1;
            while chars.get(i).is_some_and(|c| c.is_whitespace()) {
                i += 1;
            }
            match chars.get(i) {
                Some(&q) if q == '"' || q == '\'' => {
                    let from = i + 1;
                    let to = chars.get(from..).and_then(|s| s.iter().position(|&c| c == q)).map_or(chars.len(), |p| from + p);
                    value = Some(chars.get(from..to).map(|s| s.iter().collect::<String>()).unwrap_or_default());
                    i = to + 1;
                }
                _ => {
                    let from = i;
                    while chars.get(i).is_some_and(|c| !c.is_whitespace()) {
                        i += 1;
                    }
                    value = Some(chars.get(from..i).map(|s| s.iter().collect::<String>()).unwrap_or_default());
                }
            }
        }
        if name.eq_ignore_ascii_case(key) {
            return Some(unescape(&value.unwrap_or_default()));
        }
        if start == i {
            i += 1;
        }
    }
    None
}

fn style_of(attrs: &str) -> Option<String> {
    attribute(attrs, "style")
}

/// The attributes a kept tag still needs, written double-quoted.
fn kept_attributes(name: &str, attrs: &str) -> String {
    let keys: &[&str] = match name {
        "a" => &["href", "title"],
        "img" => &["src", "alt", "width", "height"],
        "code" => &["class"],
        "pre" => &["class", "data-nc-emoji"],
        "li" => &["data-list", "data-nc-emoji"],
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "blockquote" | "table" | "hr" => &["data-nc-emoji"],
        "figure" => &["data-ink", "data-raw"],
        _ => &[],
    };
    let attributes: String =
        keys.iter().filter_map(|key| attribute(attrs, key).filter(|v| !v.is_empty()).map(|v| format!(" {key}=\"{}\"", escape(&v)))).collect();
    if name == "figure" { format!(" class=\"drawing\"{attributes}") } else { attributes }
}

/// What a tag itself says about the look of its text.
fn apply_tag(look: &mut Look, name: &str, attrs: &str) {
    match name {
        "b" | "strong" => look.bold = true,
        "i" | "em" | "cite" | "dfn" | "var" => look.italic = true,
        "u" | "ins" => look.underline = true,
        "s" | "strike" | "del" => look.strike = true,
        "th" => look.bold = true,
        "font" => {
            if let Some(colour) = attribute(attrs, "color").and_then(|c| colour(&c)) {
                look.colour = text_colour(colour);
            }
            if let Some(face) = attribute(attrs, "face").and_then(|f| family(&f)) {
                look.family = Some(face);
            }
            if let Some(size) = attribute(attrs, "size").and_then(|s| s.trim().parse::<usize>().ok()) {
                look.size = [8u8, 10, 12, 14, 18, 24, 36].get(size.clamp(1, 7) - 1).copied();
            }
        }
        _ => {}
    }
}

/// What an inline `style` says about the look of its text.
fn apply_style(look: &mut Look, style: &str) {
    for declaration in crate::markdown::style_declarations(style) {
        let Some((property, value)) = declaration.split_once(':') else { continue };
        let property = property.trim().to_ascii_lowercase();
        let value = value.trim().trim_end_matches("!important").trim();
        let lower = value.to_ascii_lowercase();
        match property.as_str() {
            "font-weight" => {
                look.bold = match lower.as_str() {
                    "bold" | "bolder" => true,
                    "normal" | "lighter" => false,
                    number => number.parse::<u16>().map_or(look.bold, |w| w >= 600),
                }
            }
            "font-style" => look.italic = lower.starts_with("italic") || lower.starts_with("oblique"),
            "text-decoration" | "text-decoration-line" => {
                if lower.contains("none") {
                    look.underline = false;
                    look.strike = false;
                }
                look.underline |= lower.contains("underline");
                look.strike |= lower.contains("line-through");
            }
            "font-size" => {
                if let Some(size) = points(&lower) {
                    look.size = Some(size);
                }
            }
            "font-family" => {
                if let Some(name) = family(value) {
                    look.family = Some(name);
                }
            }
            "color" => {
                if let Some(c) = colour(&lower) {
                    look.colour = text_colour(c);
                }
            }
            "background-color" | "background" | "mso-highlight" => {
                if let Some(c) = colour(&lower) {
                    look.highlight = (c != "#ffffff").then_some(c);
                } else if lower == "transparent" || lower == "none" {
                    look.highlight = None;
                }
            }
            "display" if lower == "none" => look.hidden = true,
            "visibility" if lower == "hidden" => look.hidden = true,
            "mso-hide" if lower == "all" => look.hidden = true,
            _ => {}
        }
    }
}

/// Near-black text is the page's own automatic colour, so it follows a dark theme; web pages and
/// Word mark almost every word with one.
fn text_colour(colour: String) -> Option<String> {
    let channel = |at: usize| colour.get(at..at + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(0);
    let dark = [1, 3, 5].iter().all(|&at| channel(at) <= 0x33);
    (!dark).then_some(colour)
}

/// A CSS length as whole points, when it is one NoteCraft writes (8 to 72 points).
fn points(value: &str) -> Option<u8> {
    let value = value.trim();
    let (number, factor) = match value.strip_suffix("pt") {
        Some(n) => (n, 1.0),
        None => (value.strip_suffix("px")?, 0.75),
    };
    let points = (number.trim().parse::<f32>().ok()? * factor).round();
    (8.0..=72.0).contains(&points).then_some(points as u8)
}

/// The first named font of a CSS `font-family` list; generic families are left to the page.
fn family(value: &str) -> Option<String> {
    let first = value.split(',').map(|f| f.trim().trim_matches(|c| c == '"' || c == '\'').trim()).find(|f| !f.is_empty())?;
    let generic = [
        "serif",
        "sans-serif",
        "monospace",
        "cursive",
        "fantasy",
        "system-ui",
        "inherit",
        "initial",
        "unset",
        "ui-sans-serif",
        "ui-serif",
        "ui-monospace",
    ];
    if first.starts_with('-') || generic.iter().any(|g| first.eq_ignore_ascii_case(g)) || first.chars().any(|c| c.is_control() || c == ';') {
        return None;
    }
    Some(first.to_string())
}

/// A CSS colour as `#rrggbb`: hex, `rgb()`/`rgba()`, or a common colour name.
fn colour(value: &str) -> Option<String> {
    let value = value.trim().to_ascii_lowercase();
    if let Some(hex) = crate::markdown::css_colour(&value) {
        return Some(hex);
    }
    if let Some(inner) = value.strip_prefix("rgba(").or_else(|| value.strip_prefix("rgb(")).and_then(|v| v.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split([',', ' ', '/']).map(str::trim).filter(|p| !p.is_empty()).collect();
        if let Some(alpha) = parts.get(3) {
            let alpha = alpha.strip_suffix('%').map_or_else(|| alpha.parse::<f32>().ok(), |p| p.parse::<f32>().ok().map(|p| p / 100.0))?;
            if alpha <= 0.0 {
                return None;
            }
        }
        let channel = |at: usize| parts.get(at).and_then(|p| p.parse::<f32>().ok()).map(|v| v.round().clamp(0.0, 255.0) as u8);
        return Some(format!("#{:02x}{:02x}{:02x}", channel(0)?, channel(1)?, channel(2)?));
    }
    let named = match value.as_str() {
        "black" => "#000000",
        "white" => "#ffffff",
        "red" => "#ff0000",
        "darkred" => "#8b0000",
        "maroon" => "#800000",
        "green" => "#008000",
        "darkgreen" => "#006400",
        "lime" => "#00ff00",
        "blue" => "#0000ff",
        "darkblue" | "navy" => "#000080",
        "yellow" => "#ffff00",
        "darkyellow" => "#808000",
        "olive" => "#808000",
        "orange" => "#ffa500",
        "purple" => "#800080",
        "fuchsia" | "magenta" => "#ff00ff",
        "darkmagenta" => "#8b008b",
        "aqua" | "cyan" => "#00ffff",
        "darkcyan" => "#008b8b",
        "teal" => "#008080",
        "silver" | "lightgray" | "lightgrey" => "#c0c0c0",
        "gray" | "grey" | "darkgray" | "darkgrey" => "#808080",
        "pink" => "#ffc0cb",
        "brown" => "#a52a2a",
        "gold" => "#ffd700",
        _ => return None,
    };
    Some(named.to_string())
}

/// The level of a Word list paragraph, from `mso-list:l0 level2 lfo1`.
fn word_level(style: &str) -> usize {
    let lower = style.to_ascii_lowercase();
    lower
        .find("level")
        .and_then(|at| lower.get(at + 5..))
        .map(|rest| rest.chars().take_while(char::is_ascii_digit).collect::<String>())
        .and_then(|digits| digits.parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, 9)
}

/// The inside of the span whose opening tag was just read, and what follows its closing tag.
fn span_content<'a>(rest: &'a str, lower: &str) -> (&'a str, &'a str) {
    let mut depth = 1usize;
    let mut at = 0;
    while at < lower.len() {
        let Some(next) = lower.get(at..).and_then(|r| r.find("span")) else { break };
        let pos = at + next;
        let before = pos.checked_sub(1).and_then(|p| lower.get(p..pos));
        let before2 = pos.checked_sub(2).and_then(|p| lower.get(p..pos));
        if before2 == Some("</") {
            depth -= 1;
            if depth == 0 {
                let close = pos - 2;
                let after = rest.get(close..).and_then(|r| r.find('>')).map_or(rest.len(), |e| close + e + 1);
                return (rest.get(..close).unwrap_or_default(), rest.get(after..).unwrap_or_default());
            }
        } else if before == Some("<") {
            depth += 1;
        }
        at = pos + 4;
    }
    (rest, "")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::{Block, Span, parse};

    fn blocks(html: &str) -> Vec<Block> {
        parse(&crate::html::to_markdown(&clean(html)))
    }

    fn spans(html: &str) -> Vec<Span> {
        match blocks(html).into_iter().next() {
            Some(Block::Paragraph(spans, _)) => spans,
            other => panic!("not a paragraph: {other:?} from {}", clean(html)),
        }
    }

    fn span<'a>(spans: &'a [Span], text: &str) -> &'a Span {
        spans.iter().find(|s| s.text.trim() == text).unwrap_or_else(|| panic!("no span {text:?} in {spans:?}"))
    }

    #[test]
    fn a_browser_s_computed_styles_become_marks_sizes_and_colours() {
        let html = r#"<meta charset="utf-8"><p style="margin: 0px; font-family: Arial, sans-serif;"><span style="font-weight: 700; color: rgb(192, 0, 0); font-size: 24px;">Big red</span> <span style="font-style: italic;">slanted</span> <span style="text-decoration: underline;">under</span> plain</p>"#;
        let spans = spans(html);
        let big = span(&spans, "Big red");
        assert!(big.bold);
        assert_eq!(big.font_size, Some(18));
        assert_eq!(big.colour.as_deref(), Some("#c00000"));
        assert_eq!(big.font_family.as_deref(), Some("Arial"));
        assert!(span(&spans, "slanted").italic);
        assert!(span(&spans, "under").underline);
        let plain = span(&spans, "plain");
        assert!(!plain.bold && !plain.italic && plain.colour.is_none());
    }

    #[test]
    fn word_s_single_quoted_and_decimal_styles_are_read() {
        let html = "<p class=MsoNormal><b><span style='font-size:14.0pt;font-family:\"Calibri\",sans-serif;color:#2F5496'>Heading words</span></b><span style='mso-highlight:yellow'>marked</span><o:p></o:p></p>";
        let spans = spans(html);
        let words = span(&spans, "Heading words");
        assert!(words.bold);
        assert_eq!(words.font_size, Some(14));
        assert_eq!(words.font_family.as_deref(), Some("Calibri"));
        assert_eq!(words.colour.as_deref(), Some("#2f5496"));
        assert_eq!(span(&spans, "marked").highlight.as_deref(), Some("#ffff00"));
    }

    #[test]
    fn onenote_s_css_bold_and_italic_are_marks() {
        let html = "<p style='margin:0in;font-family:Calibri;font-size:11.0pt'><span style='font-weight:bold'>strong</span> and <span style='font-style:italic'>soft</span></p>";
        let spans = spans(html);
        assert!(span(&spans, "strong").bold);
        assert!(span(&spans, "soft").italic);
        assert_eq!(span(&spans, "strong").font_size, Some(11));
    }

    #[test]
    fn near_black_text_and_white_backgrounds_are_left_automatic() {
        let spans = spans("<p><span style=\"color: rgb(32, 33, 36); background-color: rgb(255, 255, 255);\">body text</span></p>");
        let s = span(&spans, "body text");
        assert_eq!(s.colour, None);
        assert_eq!(s.highlight, None);
    }

    #[test]
    fn headings_lists_and_links_keep_their_structure() {
        let html = r#"<h2 style="font-size: 24px; font-weight: 700;">Title</h2><ul><li><p>one</p></li><li>two <a href="https://example.org/a?b&amp;c" style="color: rgb(5, 99, 193);">link</a></li></ul>"#;
        let blocks = blocks(html);
        assert!(
            matches!(&blocks[0], Block::Heading { level: 2, spans, .. } if spans.iter().any(|s| s.text == "Title" && !s.bold && s.font_size.is_none())),
            "{blocks:?}"
        );
        let items: Vec<&Block> = blocks.iter().filter(|b| matches!(b, Block::Item { .. })).collect();
        assert_eq!(items.len(), 2, "{blocks:?}");
        let Block::Item { spans, ordered: false, .. } = items[1] else { panic!() };
        let link = span(spans, "link");
        assert_eq!(link.link.as_deref(), Some("https://example.org/a?b&c"));
        assert_eq!(link.colour, None, "a link's own blue is the link's look");
    }

    #[test]
    fn word_list_paragraphs_become_lists() {
        let html = "<p class=MsoListParagraphCxSpFirst style='text-indent:-.25in;mso-list:l0 level1 lfo1'><![if !supportLists]><span style='font-family:Symbol'>·<span style='font:7.0pt \"Times New Roman\"'>&nbsp;&nbsp;&nbsp; </span></span><![endif]>First</p>\
<p class=MsoListParagraphCxSpMiddle style='mso-list:l0 level2 lfo1'><![if !supportLists]><span>o<span>&nbsp; </span></span><![endif]>Inner</p>\
<p class=MsoListParagraphCxSpLast style='mso-list:l1 level1 lfo2'><![if !supportLists]><span>1.<span>&nbsp; </span></span><![endif]>Numbered</p>\
<p class=MsoNormal>After</p>";
        let blocks = blocks(html);
        let summary: Vec<(bool, usize, String)> = blocks
            .iter()
            .filter_map(|b| match b {
                Block::Item { ordered, depth, spans, .. } => Some((*ordered, *depth, spans.iter().map(|s| s.text.as_str()).collect())),
                _ => None,
            })
            .collect();
        assert_eq!(
            summary,
            vec![(false, 0, "First".to_string()), (false, 1, "Inner".to_string()), (true, 0, "Numbered".to_string())],
            "{}",
            clean(html)
        );
        assert!(matches!(blocks.last(), Some(Block::Paragraph(spans, _)) if spans.iter().any(|s| s.text == "After")));
    }

    #[test]
    fn word_s_ignored_bullet_span_is_dropped() {
        let html = "<p style='mso-list:l0 level1 lfo1'><span style='mso-list:Ignore'>2.<span style='font:7.0pt'>&nbsp;</span></span>Second</p>";
        let blocks = blocks(html);
        assert!(
            matches!(&blocks[0], Block::Item { ordered: true, spans, .. } if spans.iter().map(|s| s.text.as_str()).collect::<String>() == "Second"),
            "{blocks:?}"
        );
    }

    #[test]
    fn a_bare_less_than_in_pasted_text_is_kept_as_text() {
        let cleaned = clean("<p>x < y and <b>z</b></p>");
        assert!(cleaned.contains("x < y and"), "{cleaned}");
        assert!(cleaned.contains("<b>z</b>"), "the real tag after it still counts: {cleaned}");
        let cleaned = clean("<p>if a < b then c</p>");
        assert!(cleaned.contains("if a < b then c"), "{cleaned}");
        assert!(!cleaned.contains("<b>"), "no bold tag is invented: {cleaned}");
    }

    #[test]
    fn scripts_styles_and_hidden_text_are_not_pasted() {
        let spans = spans("<style>p{color:red}</style><p>seen<span style='display:none'>hidden</span><script>x()</script></p>");
        assert_eq!(spans.iter().map(|s| s.text.as_str()).collect::<String>(), "seen");
    }

    #[test]
    fn attributes_are_read_however_they_are_quoted() {
        assert_eq!(attribute("class=MsoNormal style='a:b'", "style").as_deref(), Some("a:b"));
        assert_eq!(attribute("data-style=\"x\" style=\"y\"", "style").as_deref(), Some("y"));
        assert_eq!(attribute("href=https://a.b/c title=x", "href").as_deref(), Some("https://a.b/c"));
        assert_eq!(attribute("checked", "style"), None);
    }

    #[test]
    fn inline_code_does_not_include_formatting_markup() {
        let html = r#"<p><b>before</b> <code><span style="color: red"><em>map&lt;T&gt;</em></span></code></p>"#;
        let spans = spans(html);
        assert!(span(&spans, "before").bold);
        assert!(spans.iter().any(|s| s.code && s.text == "map<T>"), "{spans:?}");
    }

    #[test]
    fn successive_wrapped_blocks_stay_separate_within_one_item() {
        let html = "<ul><li><p>First</p><div>second</div></li><li><p>Solo</p></li></ul>";
        assert_eq!(clean(html), "<ul><li>First second</li><li>Solo</li></ul>");
        let blocks = blocks(html);
        assert!(matches!(&blocks[0], Block::Item { spans, .. } if spans.iter().map(|s| s.text.as_str()).collect::<String>() == "First second"));
    }

    #[test]
    fn paragraphs_in_a_pasted_table_cell_stay_lines_of_the_cell() {
        let html = "<table><tr><td>\n<p>First</p>\n<div><p>second</p></div>\n</td><td>a<br><p>b</p></td></tr></table>";
        let blocks = blocks(html);
        let Block::Table { head, .. } = &blocks[0] else { panic!("a table: {blocks:?}") };
        let words: Vec<String> = head.iter().map(|cell| cell.iter().map(|s| s.text.as_str()).collect()).collect();
        assert_eq!(words, ["First\nsecond", "a\nb"]);
    }

    #[test]
    fn notecraft_equations_keep_their_semantics() {
        let html = r#"<p><span class=math style="color:red">$a_b$</span></p><p class='math' data-other="drop">x^2_y</p>"#;
        let cleaned = clean(html);
        assert_eq!(cleaned, r#"<p><span class="math">$a_b$</span></p><p class="math">x^2_y</p>"#);
        let blocks = blocks(html);
        assert!(matches!(&blocks[0], Block::Paragraph(spans, _) if spans.iter().any(|s| s.math && s.text == "a_b")), "{blocks:?}");
        assert!(matches!(&blocks[1], Block::MathBlock(body, _) if body == "x^2_y"), "{blocks:?}");
    }

    #[test]
    fn notecraft_paste_keeps_drawing_emoji_and_list_metadata() {
        let html = r#"<figure data-extra="drop" class="drawing" data-ink="strokes.json" data-raw="original.isf"><img src="ink.svg" alt="ink"></figure><p data-nc-emoji="&#128512;">note</p><ul><li data-list="custom">item</li></ul>"#;
        let pasted = blocks(html);
        assert!(
            matches!(&pasted[0], Block::Drawing { svg, data, raw, .. } if svg == "ink.svg" && data == "strokes.json" && raw == "original.isf"),
            "{pasted:?}"
        );
        assert_eq!(pasted[1].emoji(), ["😀"]);
        assert!(matches!(&pasted[2], Block::Item { style: Some(style), .. } if style == "custom"), "{pasted:?}");
        assert!(!clean(html).contains("data-extra"));
    }

    #[test]
    fn checkboxes_of_a_task_list_are_to_do_boxes() {
        let html = r#"<ul><li><input type="checkbox" disabled> pear</li><li><input type=checkbox checked=""> apple</li></ul>"#;
        let tasks: Vec<Option<bool>> =
            blocks(html).iter().filter_map(|b| if let Block::Item { task, .. } = b { Some(*task) } else { None }).collect();
        assert_eq!(tasks, [Some(false), Some(true)], "{}", clean(html));
    }

    #[test]
    fn closing_tags_unwind_open_positions_and_ignore_absent_names() {
        let mut cleaner = Cleaner::default();
        cleaner.open("p", "", false);
        cleaner.open("b", "", false);
        cleaner.open("b", "", false);
        cleaner.close("span");
        assert_eq!(cleaner.open_positions.get("b").map(Vec::as_slice), Some(&[1, 2][..]));
        cleaner.close("b");
        assert_eq!(cleaner.open_positions.get("b").map(Vec::as_slice), Some(&[1][..]));
        cleaner.close("p");
        assert!(cleaner.stack.is_empty());
        assert!(cleaner.open_positions.is_empty());
        assert_eq!(cleaner.out, "<p></p>");
    }

    #[test]
    fn many_word_markers_keep_case_and_unicode_offsets() {
        let item = "<p style='mso-list:l0 level1 lfo1'><SPAN style='MSO-LIST:IGNORE'>1.<span>&nbsp;</span></SPAN>Élan</p>";
        let cleaned = clean(&item.repeat(512));
        assert_eq!(cleaned.matches("<li>Élan</li>").count(), 512);
    }

    #[test]
    fn sizes_and_colours_convert() {
        assert_eq!(points("14.0pt"), Some(14));
        assert_eq!(points("18.6667px"), Some(14));
        assert_eq!(points("2em"), None);
        assert_eq!(points("200pt"), None);
        assert_eq!(colour("rgb(255, 0, 0)").as_deref(), Some("#ff0000"));
        assert_eq!(colour("rgba(0, 0, 0, 0)"), None);
        assert_eq!(colour("Yellow").as_deref(), Some("#ffff00"));
        assert_eq!(colour("#ABC").as_deref(), Some("#aabbcc"));
        assert_eq!(family("\"Segoe UI\", -apple-system, sans-serif").as_deref(), Some("Segoe UI"));
        assert_eq!(family("sans-serif"), None);
    }
}
