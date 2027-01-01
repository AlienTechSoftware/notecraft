//! HTML pages: reading and replacing the body, page metadata, escaping, and a
//! conversion to a Markdown-like text that previews can draw.

/// The text between `<body ...>` and `</body>`, or the whole text if there is no body.
pub fn inner(text: &str) -> String {
    let Some(start) = body_start(text) else {
        return text.to_string();
    };
    let end = text.rfind("</body>").unwrap_or(text.len()).max(start);
    text.get(start..end).unwrap_or("").trim_matches('\n').to_string()
}

fn body_start(text: &str) -> Option<usize> {
    let i = text.find("<body")?;
    let j = text.get(i..)?.find('>')?;
    Some(i + j + 1)
}

/// Replaces the body of an HTML page, keeping the head. If the text has no body, a
/// complete minimal page is made around `body`.
pub fn replace_inner(text: &str, body: &str) -> String {
    match body_start(text) {
        Some(start) => {
            let end = text.rfind("</body>").unwrap_or(text.len()).max(start);
            format!("{}\n{}\n{}", text.get(..start).unwrap_or(""), body.trim_matches('\n'), text.get(end..).unwrap_or(""))
        }
        None => format!("<!doctype html>\n<html><head><meta charset=\"utf-8\"></head>\n<body>\n{body}\n</body></html>\n"),
    }
}

/// Sets `<meta name="NAME" content="VALUE">` in the head, adding it if missing.
pub fn set_meta(text: &str, name: &str, value: &str) -> String {
    let marker = format!("name=\"{name}\" content=\"");
    if let Some(i) = text.find(&marker) {
        let vstart = i + marker.len();
        if let Some(vend) = text.get(vstart..).and_then(|t| t.find('"')) {
            return format!("{}{}{}", text.get(..vstart).unwrap_or(""), value, text.get(vstart + vend..).unwrap_or(""));
        }
    }
    let tag = format!("<meta name=\"{name}\" content=\"{value}\">");
    match text.find("</head>") {
        Some(i) => format!("{}{tag}\n{}", text.get(..i).unwrap_or(""), text.get(i..).unwrap_or("")),
        None => text.to_string(),
    }
}

/// Where the tag that starts at `start` ends: after the first `>` outside a quoted attribute, so a
/// `>` inside a value does not end it early.
fn tag_end(text: &str, start: usize) -> Option<usize> {
    let mut quoted = false;
    for (i, c) in text.get(start..)?.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '>' if !quoted => return Some(start + i + 1),
            _ => {}
        }
    }
    None
}

/// Removes `<meta name="NAME" content="...">` from the head, with its line. Unchanged if absent.
pub fn remove_meta(text: &str, name: &str) -> String {
    let tag = format!("<meta name=\"{name}\" content=\"");
    let Some(start) = text.find(&tag) else { return text.to_string() };
    let Some(end) = tag_end(text, start) else { return text.to_string() };
    let line_start = text
        .get(..start)
        .and_then(|t| t.rfind('\n').map(|i| i + 1))
        .filter(|i| text.get(*i..start).is_some_and(|s| s.trim().is_empty()))
        .unwrap_or(start);
    let line_end = if text.as_bytes().get(end) == Some(&b'\n') { end + 1 } else { end };
    format!("{}{}", text.get(..line_start).unwrap_or(""), text.get(line_end..).unwrap_or(""))
}

/// The content of `<meta name="NAME" content="...">`, if present.
pub fn meta(text: &str, name: &str) -> Option<String> {
    let marker = format!("name=\"{name}\" content=\"");
    let start = text.find(&marker)? + marker.len();
    let end = text.get(start..)?.find('"')?;
    text.get(start..start + end).map(unescape)
}

const HEAD_END: &str = "</head>";

/// Where the head of a page ends in its bytes, `</head>` included. `None` when it is not there. One
/// written in a comment or in the value of an attribute does not end it.
pub fn head_end(bytes: &[u8]) -> Option<usize> {
    let mut at = 0;
    loop {
        at += bytes.get(at..)?.iter().position(|b| *b == b'<')?;
        let rest = bytes.get(at..)?;
        if rest.starts_with(HEAD_END.as_bytes()) {
            return Some(at + HEAD_END.len());
        }
        at += if rest.starts_with(b"<!--") {
            2 + rest.get(2..)?.windows(3).position(|w| w == b"-->")? + 3
        } else if rest.get(1).is_some_and(u8::is_ascii_alphabetic) {
            let mut quote = None;
            1 + rest.iter().position(|b| {
                match (quote, b) {
                    (None, b'"' | b'\'') => quote = Some(*b),
                    (Some(q), b) if q == *b => quote = None,
                    _ => {}
                }
                quote.is_none() && *b == b'>'
            })?
        } else {
            1
        };
    }
}

/// The page up to the end of its head, or all of it when it has none.
pub fn head(text: &str) -> &str {
    head_end(text.as_bytes()).and_then(|end| text.get(..end)).unwrap_or(text)
}

/// The text of `<title>...</title>`.
pub fn title(text: &str) -> Option<String> {
    between(text, "<title>", "</title>").map(|t| unescape(&t))
}

/// Replaces the text between `start` and `end` markers. Unchanged if either is missing.
pub fn replace_between(text: &str, start: &str, end: &str, with: &str) -> String {
    if let Some(s) = text.find(start) {
        let s2 = s + start.len();
        if let Some(e) = text.get(s2..).and_then(|t| t.find(end)) {
            return format!("{}{with}{}", text.get(..s2).unwrap_or(""), text.get(s2 + e..).unwrap_or(""));
        }
    }
    text.to_string()
}

pub fn between(text: &str, start: &str, end: &str) -> Option<String> {
    let s = text.find(start)? + start.len();
    let e = text.get(s..)?.find(end)? + s;
    text.get(s..e).map(str::to_string)
}

pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

pub fn unescape(s: &str) -> String {
    let named = s.replace("&nbsp;", " ").replace("&quot;", "\"").replace("&gt;", ">").replace("&lt;", "<");
    // Numeric references (&#9744; and &#x2610;), then &amp; last so "&amp;#9744;" stays literal.
    let mut out = String::with_capacity(named.len());
    let mut rest = named.as_str();
    while let Some(i) = rest.find("&#") {
        out.push_str(rest.get(..i).unwrap_or(""));
        let tail = rest.get(i + 2..).unwrap_or("");
        let end = tail.find(';').filter(|&e| e > 0 && e <= 8);
        let decoded = end.and_then(|e| {
            let digits = tail.get(..e)?;
            let code = match digits.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => digits.parse::<u32>().ok()?,
            };
            char::from_u32(code)
        });
        match (decoded, end) {
            (Some(c), Some(e)) => {
                out.push(c);
                rest = tail.get(e + 1..).unwrap_or("");
            }
            _ => {
                out.push_str("&#");
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out.replace("&amp;", "&")
}

/// Tags that mark words inside a line. They join what is on either side of them, so the
/// letters of `for<b>mat</b>` stay one word; every other tag ends a word.
const INLINE_TAGS: &[&str] = &[
    "a", "abbr", "b", "bdi", "bdo", "big", "cite", "code", "del", "dfn", "em", "font", "i", "ins", "kbd", "mark", "q", "s", "samp", "small", "span",
    "strike", "strong", "sub", "sup", "time", "tt", "u", "var", "wbr",
];

/// A `<` starts a tag only before a letter, `/`, `!` or `?`, as in the HTML tokenizer.
/// Before anything else it is text: `a < b` keeps its words instead of opening a tag
/// that runs to the next `>`.
fn starts_tag(next: Option<char>) -> bool {
    next.is_some_and(|c| c.is_ascii_alphabetic() || matches!(c, '/' | '!' | '?'))
}

/// Plain text of an HTML fragment: tags removed, entities decoded. A tag that starts or ends
/// a block, a line break or a cell leaves a space behind; formatting inside a line leaves
/// nothing, so a word that is partly bold is still one word (issue #105).
pub fn strip_tags(html: &str) -> String {
    let (mut out, mut tag, mut in_tag) = (String::new(), String::new(), false);
    let mut chars = html.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '<' if !in_tag && starts_tag(chars.peek().copied()) => {
                in_tag = true;
                tag.clear();
            }
            '>' if in_tag => {
                in_tag = false;
                let name: String = tag
                    .trim_start()
                    .trim_start_matches('/')
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric())
                    .collect::<String>()
                    .to_ascii_lowercase();
                if !INLINE_TAGS.contains(&name.as_str()) {
                    out.push(' ');
                }
            }
            c if in_tag => tag.push(c),
            c => out.push(c),
        }
    }
    unescape(&out)
}

/// Converts an HTML fragment to Markdown-like text, so previews of both formats can
/// share one renderer. Handles headings, paragraphs, line breaks, lists (nested by
/// indentation), emphasis, code, preformatted blocks, links, images, block quotes,
/// rules, tables, and the NoteCraft markers for equations (`span.math`) and diagrams
/// (`pre.diagram`). Unknown tags are skipped and their text kept. Scripts and styles
/// are dropped.
/// Tags the block model can hold. Everything NoteCraft writes uses only these.
const KNOWN_TAGS: &[&str] = &[
    "html",
    "head",
    "body",
    "meta",
    "title",
    "link",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "p",
    "br",
    "hr",
    "ul",
    "ol",
    "li",
    "blockquote",
    "pre",
    "code",
    "table",
    "thead",
    "tbody",
    "tr",
    "th",
    "td",
    "img",
    "a",
    "b",
    "strong",
    "i",
    "em",
    "s",
    "del",
    "u",
    "sub",
    "sup",
    "span",
    "div",
];

/// The first tag in `html` that the block model cannot hold, if there is one. A page that
/// has one is shown but not written on, because writing it back would drop that markup.
pub fn unsupported_tag(html: &str) -> Option<String> {
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        let after = rest.get(at + 1..)?;
        if !starts_tag(after.chars().next()) {
            // A bare `<` is text. Skip it alone, so a real tag after it is still seen.
            rest = after;
            continue;
        }
        let end = after.find('>')?;
        let raw = after.get(..end).unwrap_or("");
        rest = after.get(end + 1..).unwrap_or("");
        if raw.starts_with('!') {
            continue;
        }
        let name: String = raw.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        if name.is_empty() {
            continue;
        }
        if !KNOWN_TAGS.contains(&name.as_str()) {
            return Some(name);
        }
        let (_, closing, attrs) = parse_tag(raw);
        if name == "span" && !closing && attrs.to_ascii_lowercase().contains("style") && !supported_span_style(&attrs) {
            return Some(name);
        }
    }
    None
}

fn supported_span_style(attrs: &str) -> bool {
    let attrs = attrs.trim();
    if !attrs.get(..7).is_some_and(|prefix| prefix.eq_ignore_ascii_case("style=\"")) {
        return false;
    }
    let Some(value) = attrs.get(7..) else { return false };
    if value.find('"') != Some(value.len().saturating_sub(1)) {
        return false;
    }
    let Some(style) = attr(attrs, "style") else { return false };
    let mut size = false;
    let mut family = false;
    let mut colour = false;
    let mut highlight = false;
    for declaration in crate::markdown::style_declarations(&style) {
        if declaration.trim().is_empty() {
            continue;
        }
        let Some((property, value)) = declaration.split_once(':') else { return false };
        if property.trim().eq_ignore_ascii_case("font-size") && !size {
            size = true;
            if !value.trim().strip_suffix("pt").and_then(|v| v.trim().parse::<u8>().ok()).is_some_and(|v| (8..=72).contains(&v)) {
                return false;
            }
        } else if property.trim().eq_ignore_ascii_case("font-family") && !family {
            family = true;
            if crate::markdown::font_family_from_css(value).is_none() {
                return false;
            }
        } else if property.trim().eq_ignore_ascii_case("color") && !colour {
            // Font colour as the Home ribbon writes it; it must not lock the page (#800).
            colour = true;
            if crate::markdown::css_colour(value).is_none() {
                return false;
            }
        } else if property.trim().eq_ignore_ascii_case("background-color") && !highlight {
            // Text highlight as the Home ribbon writes it (#800).
            highlight = true;
            if crate::markdown::css_colour(value).is_none() {
                return false;
            }
        } else {
            return false;
        }
    }
    size || family || colour || highlight
}

pub fn to_markdown(html: &str) -> String {
    let mut w = Writer::default();
    let chars: Vec<char> = html.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars.get(i).copied().unwrap_or(' ');
        if c == '<' && starts_tag(chars.get(i + 1).copied()) {
            let Some(close) = chars.get(i..).and_then(|s| s.iter().position(|&x| x == '>')) else {
                w.text(&chars.get(i..).map(|s| s.iter().collect::<String>()).unwrap_or_default());
                break;
            };
            let raw: String = chars.get(i + 1..i + close).map(|s| s.iter().collect()).unwrap_or_default();
            i += close + 1;
            if raw.starts_with("!--") {
                continue;
            }
            let (name, closing, attrs) = parse_tag(&raw);
            if (name == "script" || name == "style") && !closing {
                // Skip to the matching close tag.
                let needle = format!("</{name}");
                let rest: String = chars.get(i..).map(|s| s.iter().collect()).unwrap_or_default();
                // ASCII lowercasing keeps byte offsets. Full lowercasing expands some
                // characters (U+0130 grows by a byte), which would move the cut.
                match rest.to_ascii_lowercase().find(&needle) {
                    Some(p) => i += rest.get(..p).map(|s| s.chars().count()).unwrap_or(0),
                    None => i = chars.len(),
                }
                continue;
            }
            w.tag(&name, closing, &attrs);
        } else {
            let start = i;
            while let Some(&c) = chars.get(i) {
                if c == '<' && starts_tag(chars.get(i + 1).copied()) {
                    break;
                }
                i += 1;
            }
            let t: String = chars.get(start..i).map(|s| s.iter().collect()).unwrap_or_default();
            w.text(&unescape(&t));
        }
    }
    w.finish()
}

fn parse_tag(raw: &str) -> (String, bool, String) {
    let raw = raw.trim();
    let (closing, body) = match raw.strip_prefix('/') {
        Some(r) => (true, r),
        None => (false, raw),
    };
    let mut parts = body.splitn(2, |c: char| c.is_whitespace());
    let name = parts.next().unwrap_or("").trim_end_matches('/').to_lowercase();
    (name, closing, parts.next().unwrap_or("").to_string())
}

fn attr(attrs: &str, key: &str) -> Option<String> {
    let lower = attrs.to_lowercase();
    let marker = format!("{key}=\"");
    let start = lower.find(&marker)? + marker.len();
    let end = attrs.get(start..)?.find('"')?;
    attrs.get(start..start + end).map(unescape)
}

/// Whether the `class` attribute holds `wanted` as a whole word. Math and diagram
/// markers are class words, so a font name or other attribute that merely contains
/// the same letters does not count.
fn has_class(attrs: &str, wanted: &str) -> bool {
    attr(attrs, "class").is_some_and(|class| class.split_whitespace().any(|word| word.eq_ignore_ascii_case(wanted)))
}

fn font_size(attrs: &str) -> Option<u8> {
    let style = attr(attrs, "style")?;
    crate::markdown::style_declarations(&style).into_iter().find_map(|declaration| {
        let (property, value) = declaration.split_once(':')?;
        if !property.trim().eq_ignore_ascii_case("font-size") {
            return None;
        }
        let points = value.trim().strip_suffix("pt")?.trim().parse::<u8>().ok()?;
        (8..=72).contains(&points).then_some(points)
    })
}

/// The text colour or highlight of an HTML span, when it is a colour NoteCraft writes (#260).
fn span_colour(attrs: &str, wanted: &str) -> Option<String> {
    let style = attr(attrs, "style")?;
    crate::markdown::style_declarations(&style).into_iter().find_map(|declaration| {
        let (property, value) = declaration.split_once(':')?;
        property.trim().eq_ignore_ascii_case(wanted).then(|| crate::markdown::css_colour(value)).flatten()
    })
}

fn font_family(attrs: &str) -> Option<String> {
    let style = attr(attrs, "style")?;
    crate::markdown::style_declarations(&style).into_iter().find_map(|declaration| {
        let (property, value) = declaration.split_once(':')?;
        property.trim().eq_ignore_ascii_case("font-family").then(|| crate::markdown::font_family_from_css(value)).flatten()
    })
}

#[derive(Default)]
struct Writer {
    out: String,
    lists: Vec<(bool, usize)>, // (ordered, counter)
    in_pre: bool,
    in_code: bool,
    /// Where the open inline code's text starts, in `cell` inside a table and `out` elsewhere.
    code_at: Option<usize>,
    pre_diagram: bool,
    /// Inside a `<div class="mermaid">`, which Mermaid's own pages use instead of a `pre`.
    div_diagram: bool,
    /// Where the open code block's fence starts in `out`, so it can be made longer when the
    /// code turns out to hold a fence of its own.
    fence_at: Option<usize>,
    in_math: bool,
    in_math_block: bool,
    /// Open spans: whether each one wrote a style tag, and whether it is math.
    spans: Vec<(bool, bool)>,
    href: Vec<Option<String>>,
    row: Option<Vec<String>>,
    cell: String,
    in_cell: bool,
    rows_in_table: usize,
    quote: bool,
    /// Where the words of the open quote start in `out`, so one left empty is kept.
    quote_start: Option<usize>,
    /// Where the words of the open paragraph start in `out`, so one left empty is kept.
    paragraph_start: Option<usize>,
    /// The stored data and raw-ink links of the drawing whose `<figure>` is open (RFC 0003).
    drawing: Option<(String, String)>,
}

impl Writer {
    /// Remembers where the fence of a code block about to be written starts.
    fn open_fence(&mut self) {
        self.fence_at = (!self.in_cell).then_some(self.out.len());
    }

    /// Writes the fence that closes the open code block. When a line of the code starts with
    /// three or more backticks, both fences are made longer than that run, so the code stays
    /// one block when it is read again (issue #106).
    fn close_fence(&mut self) {
        let mut fence = "```".to_string();
        if let Some(at) = self.fence_at.take().filter(|&at| self.out.is_char_boundary(at)) {
            let code_from = self.out[at..].find('\n').map_or(self.out.len(), |n| at + n + 1);
            fence = crate::markdown::code_fence(&self.out[code_from..]);
            if fence.len() > 3 {
                self.out.insert_str(at, &fence[3..]);
            }
        }
        self.out.push_str(&fence);
    }

    fn push(&mut self, s: &str) {
        if self.in_cell {
            self.cell.push_str(s);
        } else {
            self.out.push_str(s);
        }
    }

    fn block_break(&mut self) {
        if self.in_cell {
            return;
        }
        let trimmed = self.out.trim_end_matches([' ', '\t']).len();
        self.out.truncate(trimmed);
        // Opening a paragraph inside a blockquote follows the quote's empty `> ` prefix.
        // It is already a valid start for that paragraph; breaking it here creates empty
        // quote blocks around the actual text.
        if self.quote && self.out.lines().last() == Some(">") {
            return;
        }
        if !self.out.is_empty() && !self.out.ends_with("\n\n") {
            if self.out.ends_with('\n') {
                self.out.push('\n');
            } else {
                self.out.push_str("\n\n");
            }
        }
        if self.quote {
            self.out.push_str("> ");
        }
    }

    fn line_break(&mut self, attrs: &str) {
        if self.in_cell {
            let newline = match attr(attrs, "data-nc-break").as_deref() {
                Some("crlf") => "\r\n",
                Some("cr") => "\r",
                _ => "\n",
            };
            self.cell.push_str(&crate::render::table_line_breaks(newline));
        } else if !self.href.is_empty() {
            // An attachment card uses <br> between its icon and file name while
            // keeping both inside one link. Markdown links cannot contain a
            // newline, so keep that link target intact as a space.
            self.push(" ");
        } else if !self.out.ends_with('\n') {
            self.out.push('\n');
        }
    }

    fn text(&mut self, t: &str) {
        if self.in_pre || self.in_math_block || (self.in_code && t.bytes().all(|b| matches!(b, b' ' | b'\t'))) {
            let s = t.to_string();
            self.push(&s);
            return;
        }
        let mut s = String::new();
        let mut last_space =
            if self.in_cell { self.cell.ends_with(' ') } else { self.out.ends_with(' ') || self.out.ends_with('\n') || self.out.is_empty() };
        for c in t.chars() {
            if c.is_whitespace() {
                if !last_space {
                    s.push(' ');
                    last_space = true;
                }
            } else {
                s.push(c);
                last_space = false;
            }
        }
        if self.in_math || self.in_code {
            // Keep the TeX as written between dollar signs.
            self.push(&s);
        } else {
            let quoted = crate::render::escape_markdown(&s);
            let quoted = if self.out.is_empty() || self.out.ends_with('\n') { crate::render::escape_block_start(&quoted) } else { quoted };
            self.push(&quoted);
        }
    }

    fn tag(&mut self, name: &str, closing: bool, attrs: &str) {
        // A block that carries emoji keeps them as the marker line above it, the same form the
        // CMGFM page uses, so both formats read back to the same blocks.
        if !closing
            && !self.in_cell
            && !self.in_pre
            && matches!(name, "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "li" | "blockquote" | "pre" | "table" | "hr")
            && let Some(list) = attr(attrs, "data-nc-emoji")
        {
            let names: Vec<&str> = list.split_whitespace().collect();
            if !names.is_empty() {
                self.block_break();
                self.push(&format!(
                    "<!-- nc-emoji: {} -->

",
                    names.join(" ")
                ));
                if name == "p" {
                    self.paragraph_start = Some(self.out.len());
                }
            }
        }
        match (name, closing) {
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", false) => {
                self.block_break();
                let level = name.get(1..2).and_then(|d| d.parse::<usize>().ok()).unwrap_or(1);
                self.push(&format!("{} ", "#".repeat(level)));
            }
            // A div with the class `mermaid` holds a diagram, as a pre does. Its text is the source.
            ("div", false) if !self.in_pre && has_class(attrs, "mermaid") => {
                self.block_break();
                self.open_fence();
                self.push("```mermaid\n");
                self.in_pre = true;
                self.pre_diagram = true;
                self.div_diagram = true;
            }
            ("div", true) if self.div_diagram => {
                self.div_diagram = false;
                self.in_pre = false;
                if !self.out.ends_with('\n') {
                    self.out.push('\n');
                }
                self.close_fence();
                self.block_break();
            }
            ("p", true) if self.in_math_block => {
                self.in_math_block = false;
                if !self.out.ends_with('\n') {
                    self.out.push('\n');
                }
                self.out.push_str("$$");
                self.block_break();
            }
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" | "div" | "blockquote", true) => {
                if let Some(level) = name.strip_prefix('h').and_then(|n| n.parse::<usize>().ok())
                    && self.out.lines().last().is_some_and(|line| line.trim_end() == "#".repeat(level) && line.ends_with(' '))
                {
                    // Keep the heading separator on an otherwise empty heading, so a
                    // literal hash-only paragraph is not needed as an empty-heading alias.
                    self.push("\n");
                }
                if name == "p"
                    && let Some(start) = self.paragraph_start.take()
                    && self.out.get(start..).is_some_and(|body| body.trim().is_empty())
                {
                    // Give the empty paragraph an explicit body, so ordinary whitespace in
                    // externally edited Markdown keeps its old meaning.
                    self.push(crate::markdown::EMPTY_PARAGRAPH);
                    self.push("\n");
                }
                if name == "blockquote" {
                    self.quote = false;
                    // A quote with nothing in it is a line too, and its prefix is all it has.
                    let empty = self.quote_start.take() == Some(self.out.len());
                    // A paragraph end leaves a quote prefix ready for another paragraph.
                    // Drop that unused prefix when the blockquote itself ends.
                    if !empty && self.out.ends_with("> ") {
                        self.out.truncate(self.out.len().saturating_sub(2));
                    }
                }
                self.block_break();
            }
            ("p", false) if has_class(attrs, "math") => {
                self.block_break();
                self.push("$$\n");
                self.in_math_block = true;
            }
            ("p" | "div", false) => {
                self.block_break();
                // A paragraph with nothing in it is a line the writer left empty (issue #1370). In a
                // list, a quote or a cell it is only how the words there are wrapped.
                if name == "p" && !self.in_cell && !self.in_pre && !self.quote && self.lists.is_empty() {
                    self.paragraph_start = Some(self.out.len());
                }
            }
            ("blockquote", false) => {
                self.quote = true;
                self.block_break();
                self.quote_start = Some(self.out.len());
            }
            ("br", _) => self.line_break(attrs),
            ("hr", _) => {
                self.block_break();
                self.push("---");
                self.block_break();
            }
            ("ul" | "ol", false) => {
                if !self.lists.is_empty() {
                    let trimmed = self.out.trim_end_matches([' ', '\t']).len();
                    self.out.truncate(trimmed);
                }
                self.lists.push((name == "ol", 0));
                if !self.out.is_empty() && !self.out.ends_with('\n') {
                    self.out.push('\n');
                }
            }
            ("ul" | "ol", true) => {
                self.lists.pop();
                if self.lists.is_empty() {
                    self.block_break();
                }
            }
            ("li", false) => {
                if !self.out.ends_with('\n') && !self.out.is_empty() {
                    self.out.push('\n');
                }
                let depth = self.lists.len().saturating_sub(1);
                let marker = match self.lists.last_mut() {
                    Some((true, n)) => {
                        *n += 1;
                        format!("{n}. ")
                    }
                    _ => "- ".to_string(),
                };
                // A library style written on the item comes back as the comment the Markdown form uses (#543).
                let style = attr(attrs, "data-list").map(|name| format!("<!--list:{name}--> ")).unwrap_or_default();
                self.out.push_str(&format!("{}{marker}{style}", "  ".repeat(depth)));
            }
            ("li", true) => {
                let trimmed = self.out.trim_end_matches([' ', '\t']).len();
                self.out.truncate(trimmed);
                self.line_break("");
            }
            ("b" | "strong", _) => self.push("**"),
            ("i" | "em", _) => self.push("*"),
            ("s" | "del" | "strike", _) => self.push("~~"),
            ("u" | "sub" | "sup", closing) => self.push(&format!("<{}{name}>", if closing { "/" } else { "" })),
            ("code", false) if !self.in_pre => {
                self.in_code = true;
                self.code_at = Some(if self.in_cell { self.cell.len() } else { self.out.len() });
            }
            ("code", true) if !self.in_pre => {
                self.in_code = false;
                // The code is written with the delimiters it needs once all of it is known: a
                // backtick inside it would otherwise end it early (issue #107).
                if let Some(at) = self.code_at.take() {
                    let buffer = if self.in_cell { &mut self.cell } else { &mut self.out };
                    if buffer.is_char_boundary(at) {
                        let code = buffer.split_off(at);
                        if !code.is_empty() {
                            buffer.push_str(&crate::render::code_span(&code));
                        }
                    }
                }
            }
            ("pre", false) => {
                self.block_break();
                // `diagram` is how NoteCraft has always written one; `mermaid` is how Mermaid's own
                // pages and most other tools do, so a page from elsewhere is read the same.
                let class = attr(attrs, "class").unwrap_or_default();
                self.pre_diagram = class.eq_ignore_ascii_case("diagram") || class.eq_ignore_ascii_case("mermaid");
                // A backtick after the fence would make the line a paragraph.
                let language = if self.pre_diagram { "mermaid".to_string() } else { class.replace('`', "") };
                self.open_fence();
                self.push(&format!("```{language}\n"));
                self.in_pre = true;
            }
            ("pre", true) => {
                self.in_pre = false;
                if !self.out.ends_with('\n') {
                    self.out.push('\n');
                }
                self.close_fence();
                self.block_break();
            }
            ("span", false) => {
                let size = font_size(attrs);
                let family = font_family(attrs);
                let colour = span_colour(attrs, "color");
                let highlight = span_colour(attrs, "background-color");
                let styled = size.is_some() || family.is_some() || colour.is_some() || highlight.is_some();
                self.spans.push((styled, has_class(attrs, "math")));
                self.in_math = self.spans.iter().any(|&(_, math)| math);
                if styled {
                    let mut styles = Vec::new();
                    if let Some(family) = family {
                        styles.push(format!("font-family: {}", escape(&crate::markdown::font_family_css(&family))));
                    }
                    if let Some(size) = size {
                        styles.push(format!("font-size: {size}pt"));
                    }
                    if let Some(colour) = colour {
                        styles.push(format!("color: {colour}"));
                    }
                    if let Some(colour) = highlight {
                        styles.push(format!("background-color: {colour}"));
                    }
                    self.push(&format!("<span style=\"{}\">", styles.join("; ")));
                }
            }
            ("span", true) => {
                // The close restores the math state of the spans still open, so a
                // styled span inside math, or after it, changes nothing.
                let (styled, _) = self.spans.pop().unwrap_or_default();
                if styled {
                    self.push("</span>");
                }
                self.in_math = self.spans.iter().any(|&(_, math)| math);
            }
            ("figure", false) if attr(attrs, "class").is_some_and(|c| c.split_whitespace().any(|w| w == "drawing")) => {
                self.block_break();
                self.drawing = Some((attr(attrs, "data-ink").unwrap_or_default(), attr(attrs, "data-raw").unwrap_or_default()));
            }
            ("figure", true) if self.drawing.is_some() => {
                let (data, raw) = self.drawing.take().unwrap_or_default();
                self.block_break();
                self.push(&format!("[ink data]({data}) · [original ink]({raw})"));
                self.block_break();
            }
            ("a", false) => {
                let href = attr(attrs, "href");
                self.push("[");
                self.href.push(href);
            }
            ("a", true) => {
                let href = self.href.pop().flatten().unwrap_or_default();
                self.push(&format!("]({})", crate::render::destination(&href)));
            }
            ("img", _) => {
                let alt = attr(attrs, "alt").unwrap_or_default();
                let src = attr(attrs, "src").unwrap_or_default();
                let width = attr(attrs, "width").and_then(|w| w.parse::<f32>().ok()).filter(|v| v.is_finite());
                let height = attr(attrs, "height").and_then(|h| h.parse::<f32>().ok()).filter(|v| v.is_finite());

                // Block-level img with size: output as HTML. Inline or no size: use markdown.
                if (width.is_some() || height.is_some()) && self.href.is_empty() && !self.in_cell {
                    self.block_break();
                    // `attr` gave the values unescaped; they are escaped again for the tag, so a quote
                    // in the text cannot end the attribute (issue #109).
                    let mut img_tag = format!("<img src=\"{}\" alt=\"{}\"", escape(&src), escape(&alt));
                    if let Some(w) = width {
                        img_tag.push_str(&format!(" width=\"{}\"", w as i32));
                    }
                    if let Some(h) = height {
                        img_tag.push_str(&format!(" height=\"{}\"", h as i32));
                    }
                    img_tag.push('>');
                    self.push(&img_tag);
                    self.block_break();
                } else {
                    self.push(&crate::render::markdown_image(&alt, &src));
                }
            }
            ("video" | "audio", false) => {
                let src = attr(attrs, "src").unwrap_or_default();
                self.push(&format!("![{name}]({})", crate::render::destination(&src)));
            }
            ("table", false) => {
                self.block_break();
                self.rows_in_table = 0;
            }
            ("table", true) => self.block_break(),
            ("tr", false) => self.row = Some(Vec::new()),
            ("tr", true) => {
                if let Some(cells) = self.row.take() {
                    self.out.push_str(&format!("| {} |\n", cells.join(" | ")));
                    if self.rows_in_table == 0 {
                        self.out.push_str(&format!("|{}\n", "---|".repeat(cells.len().max(1))));
                    }
                    self.rows_in_table += 1;
                }
            }
            ("td" | "th", false) => {
                self.in_cell = true;
                self.cell.clear();
            }
            ("td" | "th", true) => {
                self.in_cell = false;
                let cell = self.cell.trim().to_string();
                if let Some(row) = self.row.as_mut() {
                    row.push(crate::render::escape_table_cell(&cell));
                }
            }
            _ => {}
        }
    }

    fn finish(self) -> String {
        // Lines inside a fenced code block are its words: they are never changed here (review of #612).
        let mut fences = crate::markdown::Fences::default();
        let mut s = self
            .out
            .lines()
            .map(|l| {
                if fences.holds(l) {
                    return l.to_string();
                }
                // A ballot box starts a to-do, whether it is a paragraph of its own or a
                // list item: "&#9744; buy milk" and "<li>&#9744; buy milk</li>" both mean
                // the same thing, and NoteCraft writes the second one.
                let (prefix, rest) = match l.find(['\u{2610}', '\u{2611}', '\u{2612}']) {
                    // A library style comment may sit between the marker and the box (#543).
                    Some(at)
                        if l.get(..at).is_some_and(|p| {
                            p.trim_end().is_empty() || p.trim_end().ends_with('-') || (p.contains("<!--list:") && p.trim_end().ends_with("-->"))
                        }) =>
                    {
                        (l.get(..at).unwrap_or(""), l.get(at..).unwrap_or(""))
                    }
                    _ => return l.to_string(),
                };
                let indent = prefix.trim_end_matches("- ").trim_end_matches('-');
                if prefix.contains("<!--list:") {
                    // Keep the style comment in front of the task box, so both survive the round trip.
                    if let Some(rest) = rest.strip_prefix("\u{2610} ") {
                        return format!("{prefix}[ ] {rest}");
                    } else if let Some(rest) = rest.strip_prefix("\u{2611} ").or_else(|| rest.strip_prefix("\u{2612} ")) {
                        return format!("{prefix}[x] {rest}");
                    }
                    return l.to_string();
                }
                if let Some(rest) = rest.strip_prefix("\u{2610} ") {
                    format!("{indent}- [ ] {rest}")
                } else if let Some(rest) = rest.strip_prefix("\u{2611} ").or_else(|| rest.strip_prefix("\u{2612} ")) {
                    format!("{indent}- [x] {rest}")
                } else {
                    l.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        // A heading's final space is its separator even when the heading is empty.
        let trimmed = s.trim_end_matches(['\n', ' ']);
        let last = trimmed.lines().last().unwrap_or_default();
        let empty_heading = s.as_bytes().get(trimmed.len()) == Some(&b' ') && (1..=6).contains(&last.len()) && last.bytes().all(|b| b == b'#');
        s.truncate(trimmed.len() + usize::from(empty_heading));
        s.push('\n');
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n<title>A &amp; B</title>\n<meta name=\"notecraft:id\" content=\"x1\">\n</head>\n<body>\n<h1>A &amp; B</h1>\n</body>\n</html>\n";

    #[test]
    fn reads_and_replaces_the_body() {
        assert_eq!(inner(PAGE), "<h1>A &amp; B</h1>");
        let out = replace_inner(PAGE, "<p>new</p>");
        assert!(out.contains("<title>A &amp; B</title>"));
        assert_eq!(inner(&out), "<p>new</p>");
    }

    /// Issue #1370: a line left empty is a paragraph of the page. Inside a list, a quote or a cell
    /// an empty paragraph is only how the words there are wrapped.
    #[test]
    fn a_line_left_empty_is_read_back() {
        let blocks = |html: &str| crate::markdown::parse(&to_markdown(html));
        for empty in ["<p></p>", "<p> </p>", "<p>&nbsp;</p>", "<p><br></p>", "<p class=\"x\">\n</p>"] {
            let read = blocks(&format!("{empty}<p>a</p>{empty}{empty}<table><tr><td>b</td></tr></table>{empty}"));
            assert_eq!(read.len(), 6, "{empty}: {read:?}");
            for at in [0, 2, 3, 5] {
                assert_eq!(read[at], crate::markdown::Block::Paragraph(Vec::new(), Vec::new()), "{empty}: {read:?}");
            }
        }
        for html in [
            "<ul><li><p></p><p>a</p></li></ul>",
            "<blockquote><p></p><p>a</p></blockquote>",
            "<table><tr><td><p></p><p>a</p></td></tr></table>",
            "<div></div><div>a</div>",
        ] {
            let read = blocks(html);
            assert!(!read.iter().any(|b| matches!(b, crate::markdown::Block::Paragraph(spans, _) if spans.is_empty())), "{html}: {read:?}");
        }
    }

    #[test]
    fn the_head_ends_at_its_own_closing_tag() {
        for before in
            ["<!-- </head> -->", "<!--></head>-->", "<meta name=\"x\" content=\"</head> it's\">", "<meta name='x' content='</head> \"'>", "1 < 2 "]
        {
            let page = format!("<head>{before}<title>Plan</title></head><body></body>");
            let expected = if before == "<!--></head>-->" { "<head><!--></head>" } else { page.strip_suffix("<body></body>").expect("body") };
            assert_eq!(head(&page), expected);
            assert_eq!(head_end(page.as_bytes()), Some(expected.len()));
        }
        assert_eq!(head_end(b"<head><!-- </head>"), None, "the rest of the comment is still to be read");
        assert_eq!(head("<p>no head</p>"), "<p>no head</p>");
    }

    #[test]
    fn text_without_a_body_is_made_into_a_page() {
        assert_eq!(inner("<p>x</p>"), "<p>x</p>");
        assert!(replace_inner("", "<p>x</p>").contains("<body>"));
    }

    #[test]
    fn meta_and_title() {
        assert_eq!(title(PAGE).as_deref(), Some("A & B"));
        assert_eq!(meta(PAGE, "notecraft:id").as_deref(), Some("x1"));
        let updated = set_meta(PAGE, "notecraft:updated", "now");
        assert_eq!(meta(&updated, "notecraft:updated").as_deref(), Some("now"));
        let again = set_meta(&updated, "notecraft:updated", "later");
        assert_eq!(meta(&again, "notecraft:updated").as_deref(), Some("later"));
        assert_eq!(again.matches("notecraft:updated").count(), 1);
    }

    #[test]
    fn replace_between_is_safe_when_markers_are_missing() {
        assert_eq!(replace_between("abc", "<x>", "</x>", "n"), "abc");
        assert_eq!(replace_between("a<x>b</x>c", "<x>", "</x>", "n"), "a<x>n</x>c");
    }

    #[test]
    fn numeric_character_references_are_decoded() {
        assert_eq!(unescape("&#9744; to do"), "\u{2610} to do");
        assert_eq!(unescape("&#x2611; done &amp; dusted"), "\u{2611} done & dusted");
        assert_eq!(unescape("&amp;#9744;"), "&#9744;", "an escaped ampersand stays literal");
        for junk in ["&#", "&#;", "&#x;", "&#99999999999;", "&#12345678901;", "&#abc;", "x&#", "&#9744"] {
            let _ = unescape(junk);
        }
        assert_eq!(unescape("&#9744"), "&#9744", "no closing semicolon: left as it is");
    }

    #[test]
    fn to_do_lines_become_task_items() {
        let md = to_markdown("<p>&#9744; write the proposal</p><p>&#9745; ship it</p>");
        assert!(md.contains("- [ ] write the proposal"), "{md}");
        assert!(md.contains("- [x] ship it"), "{md}");
    }

    #[test]
    fn escaping_round_trips() {
        let s = "a < b & \"c\" > d";
        assert_eq!(unescape(&escape(s)), s);
    }

    #[test]
    fn strips_tags() {
        assert_eq!(strip_tags("<p>Hello <b>big</b> world</p>").split_whitespace().collect::<Vec<_>>().join(" "), "Hello big world");
    }

    /// Issue #105: formatting inside a word keeps the word whole, and blocks, line breaks
    /// and cells still keep their words apart.
    #[test]
    fn stripping_tags_keeps_a_partly_formatted_word_whole() {
        let words = |html: &str| strip_tags(html).split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(words("<p>for<b>mat</b></p>"), "format");
        assert_eq!(words("<p>co<B>op</B>er<span style=\"color: red\">ate</span> <a href=\"x\">li</a>nk</p>"), "cooperate link");
        assert_eq!(words("<p>one</p><p>two</p>"), "one two");
        assert_eq!(words("<p>one<br>two<br/>three</p>"), "one two three");
        assert_eq!(words("<ul><li>a</li><li>b</li></ul><table><tr><td>c</td><td>d</td></tr></table>"), "a b c d");
        assert_eq!(words("<h1>Title</h1>Body &amp; more"), "Title Body & more");
    }

    #[test]
    fn converts_blocks_and_inline_markup() {
        let md = to_markdown("<h1>Title</h1><p>One <b>bold</b> and <i>italic</i> and <code>code</code>.</p><ul><li>a</li><li>b</li></ul>");
        assert!(md.contains("# Title"), "{md}");
        assert!(md.contains("One **bold** and *italic* and `code`."), "{md}");
        assert!(md.contains("- a\n- b"), "{md}");
    }

    #[test]
    fn unsupported_span_styles_are_not_silently_discarded() {
        for html in [
            "<p><span style=\"font-family: Noto Sans; color: red\">words</span></p>",
            "<p><span style=\"font-size: 18pt; font-size: 24pt\">words</span></p>",
            "<p><span style=\"font-size: 99pt\">words</span></p>",
            "<p><span style='font-family: Noto Sans'>words</span></p>",
        ] {
            assert_eq!(unsupported_tag(html).as_deref(), Some("span"), "{html}");
        }
        assert_eq!(unsupported_tag("<p><span style=\"font-family: Noto Sans; font-size: 18pt\">words</span></p>"), None);
    }

    #[test]
    fn colour_and_highlight_spans_keep_a_page_editable() {
        // #800: the font colour and highlight NoteCraft writes must not lock the page on reopen.
        for html in [
            "<p><span style=\"background-color: #ffffff\">white</span></p>",
            "<p><span style=\"color: #c00000\">red</span></p>",
            "<p><span style=\"font-size: 18pt; color: #1a5fd0; background-color: #ccffcc\">all three</span></p>",
            "<p><span style=\"color: #fff\">short hex</span></p>",
        ] {
            assert_eq!(unsupported_tag(html), None, "{html}");
        }
        for html in [
            "<p><span style=\"color: red\">named</span></p>",
            "<p><span style=\"color: #c00000; color: #000000\">twice</span></p>",
            "<p><span style=\"background-color: url(x)\">url</span></p>",
        ] {
            assert_eq!(unsupported_tag(html).as_deref(), Some("span"), "{html}");
        }
    }

    #[test]
    fn converts_ordered_and_nested_lists() {
        let md = to_markdown("<ol><li>x</li><li>y<ul><li>z</li></ul></li></ol>");
        assert!(md.contains("1. x"), "{md}");
        assert!(md.contains("2. y"), "{md}");
        assert!(md.contains("  - z"), "{md}");
    }

    #[test]
    fn converts_links_images_and_tables() {
        let md = to_markdown(
            "<p><a href=\"https://x.test\">site</a> <img src=\"assets/a.png\" alt=\"pic\"></p><table><tr><th>A</th><th>B</th></tr><tr><td>1</td><td>2</td></tr></table>",
        );
        assert!(md.contains("[site](https://x.test)"), "{md}");
        assert!(md.contains("![pic](assets/a.png)"), "{md}");
        assert!(md.contains("| A | B |\n|---|---|\n| 1 | 2 |"), "{md}");
    }

    #[test]
    fn attachment_card_keeps_image_and_file_link_together() {
        let md = to_markdown("<p><a href=\"assets/brief.docx\"><img src=\"assets/brief.docx.png\" alt=\"\" width=\"48\"><br>brief.docx</a></p>");
        assert_eq!(md, "[![](assets/brief.docx.png) brief.docx](assets/brief.docx)\n");
    }

    #[test]
    fn keeps_equations_and_diagrams() {
        let md = to_markdown("<span class=\"math\">$ E = mc^2 $</span><pre class=\"diagram\">graph TD; A--&gt;B;</pre>");
        assert!(md.contains("$ E = mc^2 $"), "{md}");
        assert!(md.contains("```mermaid\ngraph TD; A-->B;\n```"), "{md}");
    }

    #[test]
    fn a_diagram_is_read_from_a_pre_or_a_div_by_either_name() {
        let want = "```mermaid\ngraph TD; A-->B;\n```";
        for html in [
            "<pre class=\"diagram\">graph TD; A--&gt;B;</pre>",
            "<pre class=\"mermaid\">graph TD; A--&gt;B;</pre>",
            "<div class=\"mermaid\">graph TD; A--&gt;B;</div>",
            "<p>before</p><div class=\"mermaid\">graph TD; A--&gt;B;</div><p>after</p>",
        ] {
            let md = to_markdown(html);
            assert!(md.contains(want), "{html} gave {md}");
        }
        let md = to_markdown("<p>before</p><div class=\"mermaid\">graph TD; A--&gt;B;</div><p>after</p>");
        assert!(md.contains("before") && md.contains("after"), "the words round it are kept: {md}");
        // An ordinary div is still just a block of text.
        let md = to_markdown("<div class=\"note\">plain words</div>");
        assert!(!md.contains("mermaid") && md.contains("plain words"), "{md}");
    }

    #[test]
    fn a_font_name_with_math_does_not_turn_later_text_into_markup() {
        // The span is styled, and its font name holds the word Math. Neither fact
        // makes it an equation, and the next paragraph stays literal text.
        let md = to_markdown("<p><span style=\"font-family: Cambria Math\">x</span></p><p>*a* and [b](c)</p>");
        assert!(md.contains("\\*a\\* and \\[b\\](c)"), "{md}");
    }

    #[test]
    fn math_is_a_class_word_and_closes_with_its_span() {
        let md = to_markdown("<span class=\"display math\">$a*b$</span><p>*c*</p>");
        assert!(md.contains("$a*b$"), "{md}");
        assert!(md.contains("\\*c\\*"), "text after the math span is escaped again: {md}");
        // A styled span nested in math does not end the equation early.
        let md = to_markdown("<span class=\"math\">$a <span style=\"font-family: Cambria Math\">b</span> c*d$</span><p>*e*</p>");
        assert!(md.contains("c*d$"), "{md}");
        assert!(md.contains("\\*e\\*"), "{md}");
    }

    #[test]
    fn a_mermaid_div_is_found_by_its_class_not_its_style() {
        let md = to_markdown("<div class=\"chart mermaid\">graph TD; A--&gt;B;</div>");
        assert!(md.contains("```mermaid\ngraph TD; A-->B;\n```"), "{md}");
        let md = to_markdown("<div style=\"font-family: Mermaid Sans\">plain words</div>");
        assert!(!md.contains("```"), "{md}");
        assert!(md.contains("plain words"), "{md}");
    }

    #[test]
    fn a_bare_less_than_is_text_not_a_tag() {
        let md = to_markdown("<p>x < y and z > w</p>");
        assert!(md.contains("x \\< y and z > w"), "{md}");
        let md = to_markdown("<p>if a < b then c</p>");
        assert!(md.contains("if a \\< b then c"), "{md}");
        assert!(!md.contains("**"), "no bold mark is opened: {md}");
        // The stray `<` must not hide the unsupported span after it.
        let page = "<p>x < y <span style=\"background-image: url(a)\">z</span></p>";
        assert_eq!(unsupported_tag(page).as_deref(), Some("span"));
        let words = strip_tags("<p>x < y and z > w</p>").split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(words, "x < y and z > w");
    }

    #[test]
    fn skipping_a_style_block_keeps_its_offsets_through_dotted_capital_i() {
        // U+0130 grows by a byte when fully lowercased, which used to move the
        // cut past the close tag and leak part of it into the page.
        let md = to_markdown("<style>\u{130}{x}</style><p>Hello</p>");
        assert!(md.contains("Hello"), "{md}");
        assert!(!md.contains("style") && !md.contains("{x}"), "{md}");
        let md = to_markdown("<script>\u{130}()</script><p>Hello</p>");
        assert!(md.contains("Hello") && !md.contains("()"), "{md}");
    }

    #[test]
    fn drops_scripts_and_styles_and_survives_junk() {
        let md = to_markdown("<p>a</p><script>alert(1)</script><style>p{}</style><p>b</p>");
        assert!(!md.contains("alert"), "{md}");
        assert!(md.contains('a') && md.contains('b'));
        for junk in ["<", "<<>>", "<p", "</p></p></div>", "<li>x", "&", "<script>never closed"] {
            let _ = to_markdown(junk);
        }
    }
}

#[cfg(test)]
mod remove_meta_tests {
    use super::*;

    /// Locking adds one meta line to the head, and unlocking takes exactly that line back out, so
    /// the file reads as it did before the lock.
    #[test]
    fn removing_a_meta_line_leaves_the_head_as_it_was() {
        let before = "<!doctype html>\n<html><head><meta charset=\"utf-8\">\n<title>T</title>\n</head>\n<body><p>x</p></body></html>\n";
        let locked = set_meta(before, "notecraft:read-only", "true");
        assert_eq!(meta(&locked, "notecraft:read-only").as_deref(), Some("true"));
        assert_eq!(remove_meta(&locked, "notecraft:read-only"), before);
        assert_eq!(remove_meta(before, "notecraft:read-only"), before, "absent is unchanged");
    }

    /// A `>` inside an attribute value does not end the tag early, so unlocking takes the whole tag.
    #[test]
    fn removing_a_meta_line_with_a_greater_than_in_a_value_takes_the_whole_tag() {
        let before = "<!doctype html>
<html><head>
<title>T</title>
</head><body></body></html>
";
        let tagged = "<!doctype html>
<html><head>
<meta name=\"notecraft:read-only\" content=\"true\" data-note=\"a>b\">
<title>T</title>
</head><body></body></html>
";
        assert_eq!(remove_meta(tagged, "notecraft:read-only"), before, "no part of the tag is left in the page");
    }
}
