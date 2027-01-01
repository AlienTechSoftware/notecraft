//! A CommonMark + GFM subset parsed into blocks that a front end can draw.
//!
//! Supported blocks: headings, paragraphs, bullet, numbered and task list items
//! (nested by indentation), block quotes, fenced code (a `mermaid` fence is kept as
//! code with its language), math blocks (`$$ ... $$`), tables, rules and standalone
//! images. Supported inline: bold, italic, strikethrough, code, links, images and
//! `$math$`, and NoteCraft font-size spans. Other HTML is not supported. Also not
//! supported: reference links, nested block quotes and lists inside quotes, setext
//! headings, footnotes.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Span {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub underline: bool,
    pub script: Option<Script>,
    pub code: bool,
    pub math: bool,
    /// Font size in points, carried by a NoteCraft inline `<span>`.
    pub font_size: Option<u8>,
    pub font_family: Option<String>,
    /// Text colour, as `#rrggbb`, from a NoteCraft inline `<span style="color: ...">` (#260).
    pub colour: Option<String>,
    /// Highlight behind the text, as `#rrggbb`, from `background-color` (#260).
    pub highlight: Option<String>,
    /// Link target, if this span is part of a link.
    pub link: Option<String>,
    /// Image source, if this span is an inline image (the text is the alt text).
    pub image: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Script {
    Subscript,
    Superscript,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading {
        level: u8,
        spans: Vec<Span>,
        emoji: Vec<String>,
    },
    Paragraph(Vec<Span>, Vec<String>),
    /// `style` names the library entry the item's marks come from (#543); `None` is the default for its kind.
    Item {
        ordered: bool,
        number: usize,
        task: Option<bool>,
        depth: usize,
        spans: Vec<Span>,
        emoji: Vec<String>,
        style: Option<String>,
    },
    Quote(Vec<Span>, Vec<String>),
    Code {
        lang: String,
        text: String,
        emoji: Vec<String>,
    },
    MathBlock(String, Vec<String>),
    Table {
        head: Vec<Vec<Span>>,
        rows: Vec<Vec<Vec<Span>>>,
        emoji: Vec<String>,
    },
    Rule(Vec<String>),
    Image {
        alt: String,
        src: String,
        width: Option<f32>,
        height: Option<f32>,
        emoji: Vec<String>,
    },
    /// A drawing made of ink (RFC 0003). `svg` is the rendered view; `data` and `raw` are the
    /// stored stroke data and the original ink bytes, both kept in the page's assets folder.
    Drawing {
        alt: String,
        svg: String,
        data: String,
        raw: String,
        emoji: Vec<String>,
    },
}

impl Block {
    /// The emoji the block's header holds, in the order they were chosen.
    pub fn emoji(&self) -> &[String] {
        match self {
            Block::Heading { emoji, .. }
            | Block::Item { emoji, .. }
            | Block::Code { emoji, .. }
            | Block::Table { emoji, .. }
            | Block::Image { emoji, .. }
            | Block::Drawing { emoji, .. }
            | Block::Paragraph(_, emoji)
            | Block::Quote(_, emoji)
            | Block::MathBlock(_, emoji)
            | Block::Rule(emoji) => emoji,
        }
    }

    /// Replaces the block's emoji.
    pub fn set_emoji(&mut self, list: Vec<String>) {
        match self {
            Block::Heading { emoji, .. }
            | Block::Item { emoji, .. }
            | Block::Code { emoji, .. }
            | Block::Table { emoji, .. }
            | Block::Image { emoji, .. }
            | Block::Drawing { emoji, .. }
            | Block::Paragraph(_, emoji)
            | Block::Quote(_, emoji)
            | Block::MathBlock(_, emoji)
            | Block::Rule(emoji) => *emoji = list,
        }
    }
}

/// What a code block's language starts with when its lines are numbered: `123|rust`, or `123|` for no language.
/// It is the block's own info string, so both page formats carry it the way they carry any language: the fence
/// in CMGFM, the class of the `pre` in HTML. A page read by something that knows nothing of it shows the code
/// under an odd language name, and loses nothing.
pub const NUMBERED: &str = "123|";

/// A code block's language split into whether its lines are numbered and the language itself.
pub fn code_lang(lang: &str) -> (bool, &str) {
    match lang.strip_prefix(NUMBERED) {
        Some(rest) => (true, rest),
        None => (false, lang),
    }
}

#[derive(Clone, Default)]
struct Style {
    bold: bool,
    italic: bool,
    strike: bool,
    underline: bool,
    script: Option<Script>,
    font_size: Option<u8>,
    font_family: Option<String>,
    colour: Option<String>,
    highlight: Option<String>,
}

/// Parses inline Markdown into styled spans.
pub fn parse_inline(text: &str) -> Vec<Span> {
    let chars: Vec<char> = text.chars().collect();
    inline(&chars, Style::default(), None, 0, false, 0, None)
}

const MAX_DEPTH: usize = 8;

// CommonMark consumes a backslash only before ASCII punctuation.
fn escapes(chars: &[char], at: usize) -> bool {
    chars.get(at) == Some(&'\\') && chars.get(at + 1).is_some_and(char::is_ascii_punctuation)
}

fn find(chars: &[char], from: usize, pat: &[char]) -> Option<usize> {
    let mut at = from;
    while !pat.is_empty() && at + pat.len() <= chars.len() {
        if escapes(chars, at) {
            at += 2;
        } else if chars.get(at..at + pat.len()) == Some(pat) {
            return Some(at);
        } else {
            at += 1;
        }
    }
    None
}

/// The backtick runs of a line, as [`tick_runs`] lists them.
type Ticks = std::collections::HashMap<usize, Vec<usize>>;

/// The end of the code that opens with the `run` backticks at `at`, if it closes.
fn code_end(ticks: &Ticks, at: usize, run: usize) -> Option<usize> {
    ticks.get(&run).and_then(|starts| starts.get(starts.partition_point(|&start| start < at + run))).copied()
}

/// Finds where the emphasis marks of a line close.
struct Emphasis<'a> {
    chars: &'a [char],
    ticks: &'a Ticks,
    /// [`bracket_closes`] for `chars`.
    closes: &'a [Option<usize>],
}

impl Emphasis<'_> {
    /// Where the mark of `width` characters, whose words start at `from`, closes.
    ///
    /// Code, links, pictures and formulas are read whole before any mark around them, as CommonMark
    /// has it: a mark's character in one closes nothing (issue #1331). When no mark closes that way,
    /// a backtick before it is a character after all, and the first mark closes.
    fn close(&self, from: usize, mark: char, width: usize) -> Option<usize> {
        self.scan(from, mark, width, true).or_else(|| self.scan(from, mark, width, false))
    }

    /// The end of the code, the link, the picture, the formula or the styled span's tag that starts
    /// at `at`, inside a `mark` of `width` characters.
    fn whole(&self, at: usize, mark: char, width: usize) -> Option<usize> {
        let chars = self.chars;
        match chars.get(at)? {
            '`' => {
                let run = chars.iter().skip(at).take_while(|&&c| c == '`').count();
                Some(code_end(self.ticks, at, run).unwrap_or(at) + run)
            }
            '[' => {
                let image = at.checked_sub(1).and_then(|before| chars.get(before)) == Some(&'!');
                parse_link(chars, at, self.closes, image).map(|(_, _, after, _)| after)
            }
            '$' => find(chars, at + 1, &['$']).filter(|&end| end > at + 1 && !self.price(at, end, mark, width)).map(|end| end + 1),
            '<' => font_style_open(chars, at).map(|(_, content)| content),
            _ => None,
        }
    }

    /// Whether the dollar signs at `at` and `end` are not those of a formula, but of a price before the
    /// end of the mark and one after it (`**$5** or $6`), or on two lines. A run as long as the mark
    /// ends it. A lone `*` between letters or digits is a multiplication, as in `$x*y$`, unless the
    /// second dollar sign starts a price: a space before it, or a digit after it.
    fn price(&self, at: usize, end: usize, mark: char, width: usize) -> bool {
        let words = slice(self.chars, at, end);
        let amount = words.last().is_some_and(|c| c.is_whitespace()) || self.chars.get(end + 1).is_some_and(char::is_ascii_digit);
        let times = |i: usize| width == 1 && !amount && words.get(i + 1).is_some_and(|c| c.is_alphanumeric());
        words.contains(&'\n') || words.windows(width).enumerate().any(|(i, run)| run.iter().all(|&c| c == mark) && !times(i))
    }

    /// The next run of `mark` from `at` on: where it starts and how long it is, counted to 4, which
    /// is enough to tell a mark from a longer run without counting a very long one again and again.
    fn run(&self, mut at: usize, mark: char, width: usize, whole: bool) -> Option<(usize, usize)> {
        while let Some(&c) = self.chars.get(at) {
            if escapes(self.chars, at) {
                at += 2;
            } else if c == mark {
                return Some((at, self.chars.iter().skip(at).take(4).take_while(|&&c| c == mark).count()));
            } else {
                at = if whole { self.whole(at, mark, width) } else { None }.unwrap_or(at + 1);
            }
        }
        None
    }

    /// [`Self::close`], one way or the other. Italic opened inside bold closes before it, so
    /// `**a*b***` ends with `*` and then `**`, and `***a*b**` is bold with only `a` italic.
    fn scan(&self, from: usize, mark: char, width: usize, whole: bool) -> Option<usize> {
        let spaced = |at: Option<usize>| at.and_then(|at| self.chars.get(at)).is_none_or(|c| c.is_whitespace());
        let mut italic = false;
        let mut at = from;
        while let Some((start, len)) = self.run(at, mark, width, whole) {
            let after_space = spaced(start.checked_sub(1));
            if len >= width {
                // A mark between a space and a word opens another one: the end was passed inside what
                // was read whole.
                let opens = after_space && !spaced(Some(start + len));
                return (!whole || !opens).then_some(start + usize::from(italic && len > width));
            }
            if mark == '*' && len == 1 {
                if width == 3 && start > from && !after_space {
                    return None;
                }
                italic = !italic && !spaced(Some(start + 1));
            }
            at = start + len;
        }
        None
    }
}

/// Index whole run starts by length. A closing delimiter must have exactly the
/// opener's length; repeated unmatched runs must not scan the rest of the input.
fn tick_runs(chars: &[char]) -> Ticks {
    let mut runs = Ticks::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '`' {
            let len = chars[i..].iter().take_while(|&&c| c == '`').count();
            runs.entry(len).or_default().push(i);
            i += len;
        } else {
            i += 1;
        }
    }
    runs
}

fn slice(chars: &[char], a: usize, b: usize) -> &[char] {
    chars.get(a..b).unwrap_or(&[])
}

fn push_text(out: &mut Vec<Span>, buf: &mut String, st: &Style, link: &Option<String>) {
    if !buf.is_empty() {
        out.push(Span {
            text: std::mem::take(buf),
            bold: st.bold,
            italic: st.italic,
            strike: st.strike,
            underline: st.underline,
            script: st.script,
            font_size: st.font_size,
            font_family: st.font_family.clone(),
            colour: st.colour.clone(),
            highlight: st.highlight.clone(),
            link: link.clone(),
            ..Span::default()
        });
    }
}

fn span_open_end(chars: &[char], start: usize) -> Option<usize> {
    let remaining = chars.get(start..)?;
    let end = remaining.iter().position(|c| *c == '>')?;
    let tag: String = remaining.get(..=end)?.iter().collect();
    tag.to_ascii_lowercase().starts_with("<span ").then_some(start + end + 1)
}

pub fn valid_font_family(name: &str) -> bool {
    !name.is_empty() && name.trim() == name && name.len() <= 128 && !name.chars().any(char::is_control)
}

pub(crate) fn font_family_css(name: &str) -> String {
    let simple = name.split(' ').all(|word| {
        let mut chars = word.chars();
        chars.next().is_some_and(|c| c.is_alphabetic() || c == '_') && chars.all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
    });
    if simple { name.to_string() } else { format!("'{}'", name.replace('\\', "\\\\").replace('\'', "\\'")) }
}

pub(crate) fn font_family_from_css(value: &str) -> Option<String> {
    let value = value.trim();
    let name = if let Some(inner) = value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')) {
        let mut name = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                let escaped = chars.next()?;
                if !matches!(escaped, '\\' | '\'') {
                    return None;
                }
                name.push(escaped);
            } else if c == '\'' {
                return None;
            } else {
                name.push(c);
            }
        }
        name
    } else {
        if !value.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.')) {
            return None;
        }
        value.to_string()
    };
    valid_font_family(&name).then_some(name)
}

pub(crate) fn style_declarations(style: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    let mut escaped = false;
    for (at, c) in style.char_indices() {
        if quoted && c == '\\' && !escaped {
            escaped = true;
            continue;
        }
        if c == '\'' && !escaped {
            quoted = !quoted;
        } else if c == ';' && !quoted {
            result.push(&style[start..at]);
            start = at + 1;
        }
        escaped = false;
    }
    result.push(&style[start..]);
    result
}

/// What a NoteCraft inline `<span style="...">` sets. Every declaration must be one NoteCraft
/// writes, or the span is not one of ours and is left as text.
struct SpanStyle {
    size: Option<u8>,
    family: Option<String>,
    colour: Option<String>,
    highlight: Option<String>,
}

/// A colour as NoteCraft writes it, `#rrggbb` in lower case; `#rgb` is widened (#260).
pub fn css_colour(value: &str) -> Option<String> {
    let hex = value.trim().strip_prefix('#')?;
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match hex.len() {
        6 => Some(format!("#{}", hex.to_ascii_lowercase())),
        3 => Some(format!("#{}", hex.chars().flat_map(|c| [c, c]).collect::<String>().to_ascii_lowercase())),
        _ => None,
    }
}

fn font_style_open(chars: &[char], start: usize) -> Option<(SpanStyle, usize)> {
    let end = span_open_end(chars, start)?;
    let tag: String = chars.get(start..end)?.iter().collect();
    let lower = tag.to_ascii_lowercase();
    let style_start = lower.find("style=\"")? + "style=\"".len();
    let style_end = lower.get(style_start..)?.find('"')? + style_start;
    let style = crate::html::unescape(tag.get(style_start..style_end)?);
    let mut found = SpanStyle { size: None, family: None, colour: None, highlight: None };
    for declaration in style_declarations(&style).into_iter().filter(|part| !part.trim().is_empty()) {
        let (property, value) = declaration.split_once(':')?;
        let value = value.trim();
        let property = property.trim().to_ascii_lowercase();
        match property.as_str() {
            "font-size" => {
                let points = value.strip_suffix("pt")?.parse::<u8>().ok()?;
                if !(8..=72).contains(&points) {
                    return None;
                }
                found.size = Some(points);
            }
            "font-family" => found.family = Some(font_family_from_css(value)?),
            "color" => found.colour = Some(css_colour(value)?),
            "background-color" => found.highlight = Some(css_colour(value)?),
            _ => return None,
        }
    }
    let any = found.size.is_some() || found.family.is_some() || found.colour.is_some() || found.highlight.is_some();
    any.then_some((found, end))
}

fn font_size_close(chars: &[char], start: usize) -> Option<usize> {
    let close = ['<', '/', 's', 'p', 'a', 'n', '>'];
    let mut depth = 1usize;
    let mut at = start;
    while at < chars.len() {
        if escapes(chars, at) {
            at += 2;
            continue;
        }
        if chars.get(at..at + close.len()) == Some(close.as_slice()) {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(at);
            }
            at += close.len();
        } else if let Some(after) = span_open_end(chars, at) {
            depth += 1;
            at = after;
        } else {
            at += 1;
        }
    }
    None
}

fn inline_tag_close(chars: &[char], start: usize, open: &[char], close: &[char]) -> Option<usize> {
    let mut depth = 1usize;
    let mut at = start;
    while at < chars.len() {
        if escapes(chars, at) {
            at += 2;
            continue;
        }
        if chars.get(at..at + close.len()) == Some(close) {
            depth -= 1;
            if depth == 0 {
                return Some(at);
            }
            at += close.len();
        } else if chars.get(at..at + open.len()) == Some(open) {
            depth += 1;
            at += open.len();
        } else {
            at += 1;
        }
    }
    None
}

/// A rendered Markdown image's exact source range, excluding linked attachment icons.
#[derive(Debug, PartialEq, Eq)]
pub struct ImageSource {
    pub range: std::ops::Range<usize>,
    pub alt: String,
    pub target: String,
    pub table_cell: bool,
}

struct InlineImage {
    chars: std::ops::Range<usize>,
    alt: String,
    target: String,
}

fn inline(
    chars: &[char],
    st: Style,
    link: Option<String>,
    depth: usize,
    cell_breaks: bool,
    offset: usize,
    mut trace: Option<&mut Vec<InlineImage>>,
) -> Vec<Span> {
    // Every bracket's match, worked out once: a `[` that never closes used to rescan to the
    // end of the line, so a long run of them took quadratic time.
    let closes = bracket_closes(chars);
    let ticks = tick_runs(chars);
    let emphasis = Emphasis { chars, ticks: &ticks, closes: &closes };
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars.get(i).copied().unwrap_or(' ');
        let next = chars.get(i + 1).copied();
        // A table row stays on one source line; an explicit break is part of its cell.
        if cell_breaks
            && c == '<'
            && let Some((len, newline)) = table_break(chars, i)
        {
            buf.push_str(newline);
            i += len;
            continue;
        }
        if c == '<'
            && depth < MAX_DEPTH
            && let Some((found, content_start)) = font_style_open(chars, i)
            && let Some(content_end) = font_size_close(chars, content_start)
        {
            push_text(&mut out, &mut buf, &st, &link);
            let mut sized = st.clone();
            if found.size.is_some() {
                sized.font_size = found.size;
            }
            if found.family.is_some() {
                sized.font_family = found.family;
            }
            if found.colour.is_some() {
                sized.colour = found.colour;
            }
            if found.highlight.is_some() {
                sized.highlight = found.highlight;
            }
            out.extend(inline(
                slice(chars, content_start, content_end),
                sized,
                link.clone(),
                depth + 1,
                cell_breaks,
                offset + content_start,
                trace.as_deref_mut(),
            ));
            i = content_end + "</span>".chars().count();
            continue;
        }
        if c == '<' && depth < MAX_DEPTH {
            let remaining: String = chars[i..].iter().collect();
            let tag = [("<u>", "</u>", None), ("<sub>", "</sub>", Some(Script::Subscript)), ("<sup>", "</sup>", Some(Script::Superscript))]
                .into_iter()
                .find(|(open, _, _)| remaining.starts_with(open));
            if let Some((open, close, script)) = tag {
                let open_len = open.chars().count();
                let opening: Vec<char> = open.chars().collect();
                let closing: Vec<char> = close.chars().collect();
                if let Some(end) = inline_tag_close(chars, i + open_len, &opening, &closing) {
                    push_text(&mut out, &mut buf, &st, &link);
                    let mut inner = st.clone();
                    if let Some(script) = script {
                        inner.script = Some(script);
                    } else {
                        inner.underline = true;
                    }
                    out.extend(inline(
                        slice(chars, i + open_len, end),
                        inner,
                        link.clone(),
                        depth + 1,
                        cell_breaks,
                        offset + i + open_len,
                        trace.as_deref_mut(),
                    ));
                    i = end + closing.len();
                    continue;
                }
            }
        }
        match c {
            '\\' if escapes(chars, i) => {
                if let Some(n) = next {
                    buf.push(n);
                }
                i += 2;
            }
            '`' => {
                // A code span opens with a run of backticks and closes at the next run of
                // exactly as many, so a backtick inside it is code (issue #107). A run with no
                // partner is literal text.
                let run = chars[i..].iter().take_while(|&&c| c == '`').count();
                if let Some(end) = code_end(&ticks, i, run) {
                    push_text(&mut out, &mut buf, &st, &link);
                    let code: String = slice(chars, i + run, end).iter().collect();
                    // One space each side is padding when both are there, as CommonMark has it,
                    // so a span can start or end with a backtick.
                    let code = match code.strip_prefix(' ').and_then(|c| c.strip_suffix(' ')) {
                        Some(inner) if !code.chars().all(|c| c == ' ') => inner.to_string(),
                        _ => code,
                    };
                    out.push(Span {
                        text: code,
                        code: true,
                        bold: st.bold,
                        italic: st.italic,
                        strike: st.strike,
                        underline: st.underline,
                        script: st.script,
                        font_size: st.font_size,
                        font_family: st.font_family.clone(),
                        colour: st.colour.clone(),
                        highlight: st.highlight.clone(),
                        link: link.clone(),
                        ..Span::default()
                    });
                    i = end + run;
                } else {
                    buf.extend(std::iter::repeat_n('`', run));
                    i += run;
                }
            }
            // `***x***` is bold and italic together, which is how both marks on one run are written.
            '*' if next == Some('*')
                && chars.get(i + 2) == Some(&'*')
                && depth < MAX_DEPTH
                && emphasis.close(i + 3, '*', 3).is_some_and(|end| end > i + 3) =>
            {
                if let Some(end) = emphasis.close(i + 3, '*', 3) {
                    push_text(&mut out, &mut buf, &st, &link);
                    let inner = Style { bold: true, italic: true, ..st.clone() };
                    out.extend(inline(slice(chars, i + 3, end), inner, link.clone(), depth + 1, cell_breaks, offset + i + 3, trace.as_deref_mut()));
                    i = end + 3;
                }
            }
            '*' | '~' if next == Some(c) && depth < MAX_DEPTH => match emphasis.close(i + 2, c, 2) {
                Some(end) if end > i + 2 => {
                    push_text(&mut out, &mut buf, &st, &link);
                    let mut inner = st.clone();
                    if c == '*' {
                        inner.bold = true;
                    } else {
                        inner.strike = true;
                    }
                    out.extend(inline(slice(chars, i + 2, end), inner, link.clone(), depth + 1, cell_breaks, offset + i + 2, trace.as_deref_mut()));
                    i = end + 2;
                }
                _ => {
                    buf.push(c);
                    i += 1;
                }
            },
            '*' if depth < MAX_DEPTH && next.is_some_and(|n| !n.is_whitespace()) => match emphasis.close(i + 1, '*', 1) {
                Some(end) if end > i + 1 => {
                    push_text(&mut out, &mut buf, &st, &link);
                    let mut inner = st.clone();
                    inner.italic = true;
                    out.extend(inline(slice(chars, i + 1, end), inner, link.clone(), depth + 1, cell_breaks, offset + i + 1, trace.as_deref_mut()));
                    i = end + 1;
                }
                _ => {
                    buf.push(c);
                    i += 1;
                }
            },
            '$' => match find(chars, i + 1, &['$']) {
                Some(end) if end > i + 1 && !slice(chars, i + 1, end).contains(&'\n') => {
                    push_text(&mut out, &mut buf, &st, &link);
                    out.push(Span {
                        text: slice(chars, i + 1, end).iter().collect(),
                        math: true,
                        font_size: st.font_size,
                        font_family: st.font_family.clone(),
                        colour: st.colour.clone(),
                        highlight: st.highlight.clone(),
                        underline: st.underline,
                        script: st.script,
                        link: link.clone(),
                        ..Span::default()
                    });
                    i = end + 1;
                }
                _ => {
                    buf.push(c);
                    i += 1;
                }
            },
            '!' if next == Some('[') => match parse_link(chars, i + 1, &closes, true) {
                Some((alt, url, after, quoted_terminal)) => {
                    let alt = unescape_alt(&alt, quoted_terminal);
                    if link.is_none()
                        && let Some(hits) = trace.as_deref_mut()
                    {
                        hits.push(InlineImage { chars: offset + i..offset + after, alt: alt.clone(), target: url.clone() });
                    }
                    push_text(&mut out, &mut buf, &st, &link);
                    // Preserve the surrounding link when an image is nested in one. This is
                    // how attachment cards (`[![icon](icon) name](file)`) retain their target.
                    out.push(Span {
                        text: alt,
                        image: Some(url),
                        font_size: st.font_size,
                        font_family: st.font_family.clone(),
                        colour: st.colour.clone(),
                        highlight: st.highlight.clone(),
                        underline: st.underline,
                        script: st.script,
                        link: link.clone(),
                        ..Span::default()
                    });
                    i = after;
                }
                None => {
                    buf.push(c);
                    i += 1;
                }
            },
            '[' if depth < MAX_DEPTH => match parse_link(chars, i, &closes, false) {
                Some((label, url, after, _)) => {
                    push_text(&mut out, &mut buf, &st, &link);
                    let label_chars: Vec<char> = label.chars().collect();
                    out.extend(inline(&label_chars, st.clone(), Some(url), depth + 1, cell_breaks, 0, None));
                    i = after;
                }
                None => {
                    buf.push(c);
                    i += 1;
                }
            },
            _ => {
                buf.push(c);
                i += 1;
            }
        }
    }
    push_text(&mut out, &mut buf, &st, &link);
    out
}

/// The `]` that matches each `[`, by index, in one pass. Escaped brackets are not brackets.
/// This is the match `parse_link` used to scan for from every `[`: the `]` that closes the
/// label, not one belonging to an image nested inside it (`[![icon](icon) name](file)`).
fn bracket_closes(chars: &[char]) -> Vec<Option<usize>> {
    let mut closes = vec![None; chars.len()];
    let mut open: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if escapes(chars, i) {
            i += 2;
            continue;
        }
        match chars.get(i) {
            Some('[') => open.push(i),
            Some(']') => {
                if let Some(start) = open.pop()
                    && let Some(slot) = closes.get_mut(start)
                {
                    *slot = Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    closes
}

/// Picture alt text as it was written between the brackets, with the quoting the writer
/// puts round `[`, `]` and `\` taken off again. Any other backslash is left as it stands.
pub fn unescape_alt(alt: &str, quoted_terminal: bool) -> String {
    if !alt.contains('\\') {
        return alt.to_string();
    }
    let mut out = String::with_capacity(alt.len());
    let mut chars = alt.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let mut count = 1_usize;
        while chars.peek() == Some(&'\\') {
            chars.next();
            count += 1;
        }
        if matches!(chars.peek(), Some('[' | ']')) {
            // New writers use an odd run before a quoted bracket. An even run ahead of
            // a balanced bracket can only be a pre-quoting label; preserve it as written.
            let decoded = if count.is_multiple_of(2) { count } else { count / 2 };
            out.extend(std::iter::repeat_n('\\', decoded));
            if let Some(bracket) = chars.next() {
                out.push(bracket);
            }
        } else if chars.peek().is_none() && quoted_terminal {
            out.extend(std::iter::repeat_n('\\', count.div_ceil(2)));
        } else {
            // Old labels could contain runs of literal backslashes, for example a UNC path.
            // Do not interpret them as quotes when they cannot protect a bracket.
            out.extend(std::iter::repeat_n('\\', count));
        }
    }
    out
}

/// The source portion and whether a terminal alt run was explicitly quoted.
/// `raw` is the full text between the destination parentheses.
fn image_destination(raw: &str, terminal_run: bool) -> Option<(&str, bool)> {
    let right = raw.trim_end();
    let (source, marked) = match right.strip_suffix(crate::render::LEGACY_ALT_ESCAPE_DEST_MARKER) {
        Some(source) if terminal_run => (source.trim_start(), true),
        Some(_) => return None,
        None => (right.trim_start(), false),
    };
    (!source.contains(char::is_whitespace)).then_some((source, marked))
}

/// `[label](url)` starting at `start` (the `[`). Returns label, url and the index after `)`.
/// `closes` is [`bracket_closes`] for `chars`, so finding the label's end is a lookup.
fn parse_link(chars: &[char], start: usize, closes: &[Option<usize>], image: bool) -> Option<(String, String, usize, bool)> {
    let close = closes.get(start).copied().flatten()?;
    if chars.get(close + 1) != Some(&'(') {
        return None;
    }
    // Read first with `\(` and `\)` as quoted parentheses. A link written before quoting
    // existed may end in a Windows folder, `C:\Notes\)`, whose last backslash is part of the
    // path: when the quoted reading finds no end, or one that takes in words after the link,
    // the backslashes are read as they stand.
    for quoted in [true, false] {
        let Some(end) = destination_end(chars, close + 2, quoted) else { continue };
        let raw: String = slice(chars, close + 2, end).iter().collect();
        let (url, quoted_terminal) = if image {
            // Only inspect the final run when a possible marker is present, and before
            // allocating a potentially long nested label.
            let terminal_run = if raw.trim_end().ends_with(crate::render::LEGACY_ALT_ESCAPE_DEST_MARKER) {
                let count = slice(chars, start + 1, close).iter().rev().take_while(|&&c| c == '\\').count();
                count > 0 && count.is_multiple_of(2)
            } else {
                false
            };
            let Some(destination) = image_destination(&raw, terminal_run) else { continue };
            destination
        } else {
            let url = raw.trim();
            if url.contains(char::is_whitespace) {
                continue;
            }
            (url, false)
        };
        let url = if quoted { url.replace("\\(", "(").replace("\\)", ")") } else { url.to_owned() };
        let mut label: String = slice(chars, start + 1, close).iter().collect();
        let mut quoted_terminal = quoted_terminal;
        if image && let Some(prefix) = label.strip_suffix(crate::render::ALT_ESCAPE_MARKER) {
            let run = prefix.bytes().rev().take_while(|&b| b == b'\\').count();
            if run > 0 && run.is_multiple_of(2) {
                label.truncate(prefix.len());
                quoted_terminal = true;
            }
        }
        return Some((label, url, end + 1, quoted_terminal));
    }
    None
}

/// The `)` that ends a link's destination starting at `from`. Parentheses inside it nest, as
/// in `a(b).pdf`, and with `quoted`, `\(` or `\)` is a parenthesis that does not count, so
/// the first `)` is not taken for the end (issue #108).
fn destination_end(chars: &[char], from: usize, quoted: bool) -> Option<usize> {
    let mut depth = 0usize;
    let mut i = from;
    while let Some(&c) = chars.get(i) {
        match c {
            '\\' if quoted && matches!(chars.get(i + 1), Some('(' | ')')) => i += 1,
            '(' if depth < 32 => depth += 1,
            '(' => return None,
            ')' if depth == 0 => return Some(i),
            ')' => depth -= 1,
            _ => {}
        }
        i += 1;
    }
    None
}

pub(crate) fn is_table_separator(line: &str) -> bool {
    let t = line.trim();
    t.contains('-') && t.contains('|') && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn table_break(chars: &[char], at: usize) -> Option<(usize, &'static str)> {
    crate::render::TABLE_BREAKS
        .iter()
        .find_map(|&(newline, tag)| chars.get(at..at + tag.len()).filter(|slice| slice.iter().copied().eq(tag.chars())).map(|_| (tag.len(), newline)))
}

/// The inline renderer owns both the image recognition and its source positions.
/// A joined paragraph may contain synthetic spaces outside an original source line;
/// refuse to edit an image crossing one rather than guessing at a raw source range.
fn traced_inline(text: &str, table_cell: bool, source: Option<(&mut Vec<ImageSource>, &[Option<std::ops::Range<usize>>])>) -> Vec<Span> {
    let chars: Vec<char> = text.chars().collect();
    let Some((images, positions)) = source else {
        return inline(&chars, Style::default(), None, 0, table_cell, 0, None);
    };
    let mut hits = Vec::new();
    let spans = inline(&chars, Style::default(), None, 0, table_cell, 0, Some(&mut hits));
    for hit in hits {
        let Some(mapped) = positions.get(hit.chars) else { continue };
        let (Some(Some(first)), Some(Some(last))) = (mapped.first(), mapped.last()) else { continue };
        // All original source characters, including an outer table escape, must be contiguous.
        if mapped.windows(2).all(|pair| matches!((&pair[0], &pair[1]), (Some(a), Some(b)) if a.end == b.start)) {
            images.push(ImageSource { range: first.start..last.end, alt: hit.alt, target: hit.target, table_cell });
        }
    }
    spans
}

fn inline_parts(src: &str, parts: &[&str], text: &str, trace: &mut Option<&mut Vec<ImageSource>>) -> Vec<Span> {
    let Some(images) = trace.as_deref_mut() else { return parse_inline(text) };
    let mut positions = Vec::new();
    for (n, part) in parts.iter().enumerate() {
        if n > 0 {
            positions.push(None);
        }
        let base = part.as_ptr() as usize - src.as_ptr() as usize;
        positions.extend(part.char_indices().map(|(at, ch)| Some(base + at..base + at + ch.len_utf8())));
    }
    traced_inline(text, false, Some((images, &positions)))
}

fn table_cell(cell: &str, positions: &[Option<std::ops::Range<usize>>], trace: &mut Option<&mut Vec<ImageSource>>) -> Vec<Span> {
    let text = cell.trim();
    let source = trace.as_deref_mut().map(|images| {
        let leading_bytes = cell.len() - cell.trim_start().len();
        let leading_chars = cell[..leading_bytes].chars().count();
        let count = text.chars().count();
        (images, &positions[leading_chars..leading_chars + count])
    });
    traced_inline(text, true, source)
}

fn cells(src: &str, line: &str, trace: &mut Option<&mut Vec<ImageSource>>) -> Vec<Vec<Span>> {
    let t = line.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let border = t.ends_with('|') && t[..t.len() - 1].chars().rev().take_while(|c| *c == '\\').count() % 2 == 0;
    let t = if border { &t[..t.len() - 1] } else { t };
    let base = t.as_ptr() as usize - src.as_ptr() as usize;
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut positions = Vec::new();
    let mut chars = t.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        // Table quoting is an outer layer, including inside code, maths and destinations.
        if c == '\\' && chars.peek().is_some_and(|(_, c)| matches!(c, '\\' | '|')) {
            if let Some((next_at, next)) = chars.next() {
                cell.push(next);
                if trace.is_some() {
                    positions.push(Some(base + at..base + next_at + next.len_utf8()));
                }
            }
        } else if c == '|' {
            cells.push(table_cell(&cell, &positions, trace));
            cell.clear();
            positions.clear();
        } else {
            cell.push(c);
            if trace.is_some() {
                positions.push(Some(base + at..base + at + c.len_utf8()));
            }
        }
    }
    cells.push(table_cell(&cell, &positions, trace));
    cells
}

pub(crate) fn list_marker(line: &str) -> Option<(bool, usize, usize, &str)> {
    // Returns (ordered, number, indent width, rest after the marker).
    let indent = line.len() - line.trim_start().len();
    let t = line.trim_start();
    for m in ["- ", "* ", "+ "] {
        if let Some(rest) = t.strip_prefix(m) {
            return Some((false, 0, indent, rest));
        }
    }
    let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
    if !digits.is_empty() {
        let after = t.get(digits.len()..).unwrap_or("");
        if let Some(rest) = after.strip_prefix(". ") {
            return Some((true, digits.parse().unwrap_or(1), indent, rest));
        }
    }
    None
}

fn starts_block(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with('#') || backtick_fence(t).is_some() || t.starts_with('>') || t.starts_with("$$") || list_marker(line).is_some()
}

fn parse_attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_lowercase();
    let marker = format!("{name}=\"");
    let start = lower.find(&marker)? + marker.len();
    let end = tag.get(start..)?.find('"')?;
    // The value as it was before it was escaped for the tag: `&quot;` is a quote in the text.
    tag.get(start..start + end).map(crate::html::unescape)
}

/// The data and raw-ink links of a drawing, from its links line:
/// `[ink data](assets/x.json) · [original ink](assets/x.ink)`.
pub(crate) fn drawing_links(line: &str) -> Option<(String, String)> {
    let rest = line.trim().strip_prefix("[ink data](")?;
    let (data, rest) = rest.split_once(") · [original ink](")?;
    let raw = rest.strip_suffix(')')?;
    (!data.is_empty() && !raw.is_empty()).then(|| (data.to_string(), raw.to_string()))
}

fn try_parse_img_block(line: &str) -> Option<Block> {
    let trimmed = line.trim();
    if !trimmed.starts_with("<img ") || !trimmed.ends_with('>') {
        return None;
    }
    let src = parse_attr(trimmed, "src")?;
    let alt = parse_attr(trimmed, "alt").unwrap_or_default();
    let width = parse_attr(trimmed, "width").and_then(|w| w.parse::<f32>().ok()).filter(|v| v.is_finite());
    let height = parse_attr(trimmed, "height").and_then(|h| h.parse::<f32>().ok()).filter(|v| v.is_finite());
    Some(Block::Image { alt, src, width, height, emoji: Vec::new() })
}

/// How many backticks `text` starts with.
pub(crate) fn backtick_run(text: &str) -> usize {
    text.bytes().take_while(|&b| b == b'`').count()
}

/// The backticks of the fence that `line` opens or closes, or `None` when it is no fence. As
/// CommonMark has it, no backtick comes after them on the line: one that starts with inline code
/// written with three backticks or more is a paragraph (issue #1331).
pub fn backtick_fence(line: &str) -> Option<usize> {
    let line = line.trim_start();
    let run = backtick_run(line);
    (run >= 3 && !line[run..].contains('`')).then_some(run)
}

/// Follows the lines of a page through its code blocks. A fence closes at one of its own kind, at least
/// as long and with nothing after it: a shorter one, or one with a language, is part of the code.
#[derive(Default)]
pub(crate) struct Fences(Option<(char, usize)>);

impl Fences {
    /// Whether `line`, the next one, is a fence or inside a code block.
    pub(crate) fn holds(&mut self, line: &str) -> bool {
        let line = line.trim();
        let mark = if line.starts_with('~') { '~' } else { '`' };
        let run = line.chars().take_while(|&c| c == mark).count();
        match self.0 {
            Some((open, length)) => {
                if mark == open && run >= length && run == line.len() {
                    self.0 = None;
                }
                true
            }
            None => {
                let opens = if mark == '~' { run >= 3 } else { backtick_fence(line).is_some() };
                self.0 = opens.then_some((mark, run));
                opens
            }
        }
    }
}

/// The fence to write round `code`: three backticks, or one more than the longest run that
/// starts a line of the code, so no line of it can close the block early (issue #106).
pub(crate) fn code_fence(code: &str) -> String {
    let longest = code.lines().map(|line| backtick_run(line.trim_start())).max().unwrap_or(0);
    "`".repeat(longest.max(2) + 1)
}

/// An empty paragraph needs an explicit, non-whitespace body, as more blank lines mean nothing in
/// Markdown. The invisible sequence also survives an older reader/writer, which sees it as
/// literal text.
pub(crate) const EMPTY_PARAGRAPH: &str = "\u{2063}\u{200b}\u{2063}";

/// A paragraph made entirely of marker sequences. Writers add one sequence when
/// serializing a literal repetition, so one means empty and two means one literal.
pub(crate) fn empty_sequences(mut text: &str) -> Option<usize> {
    let mut count = 0;
    while let Some(rest) = text.strip_prefix(EMPTY_PARAGRAPH) {
        count += 1;
        text = rest;
    }
    (count != 0 && text.is_empty()).then_some(count)
}

/// Reads an emoji marker line, `<!-- nc-emoji: 😀 👍 -->`, into the emoji it holds. `None` for any other line.
pub fn emoji_marker(line: &str) -> Option<Vec<String>> {
    let inner = line.trim().strip_prefix("<!--")?.strip_suffix("-->")?.trim();
    let list = inner.strip_prefix("nc-emoji:")?;
    Some(list.split_whitespace().map(str::to_string).collect())
}

/// Parses a Markdown page body into blocks. Never panics.
pub fn parse(src: &str) -> Vec<Block> {
    parse_body(src, None)
}

/// Source positions of rendered inline Markdown images in an already extracted page body.
/// Raw HTML image tags and linked attachment icons are not Markdown alt edit targets.
pub fn image_sources(src: &str) -> Vec<ImageSource> {
    let mut images = Vec::new();
    parse_body(src, Some(&mut images));
    images
}

fn parse_body(src: &str, mut trace: Option<&mut Vec<ImageSource>>) -> Vec<Block> {
    // Keep the original byte positions instead of allocating a CRLF-normalized copy.
    let mut lines: Vec<&str> = src.split('\n').collect();
    let preceding = lines.len().saturating_sub(1);
    for line in &mut lines[..preceding] {
        *line = line.strip_suffix('\r').unwrap_or(line);
    }
    let mut out: Vec<Block> = Vec::new();
    // The indentation of each list item still open above the current line (issue #998).
    let mut list_indents: Vec<usize> = Vec::new();
    let mut i = 0;
    // An emoji marker line holds for the block that follows it, at position `pending_at`.
    let mut pending: Vec<String> = Vec::new();
    let mut pending_at = 0;
    while i < lines.len() {
        if !pending.is_empty()
            && out.len() > pending_at
            && let Some(block) = out.get_mut(pending_at)
        {
            block.set_emoji(std::mem::take(&mut pending));
        }
        let line = lines.get(i).copied().unwrap_or("");
        let t = line.trim();
        if let Some(list) = emoji_marker(t) {
            // A marker straight after a marker: the first one held for an empty paragraph,
            // which is written as its marker and a blank line.
            if !pending.is_empty() && out.len() == pending_at {
                out.push(Block::Paragraph(Vec::new(), std::mem::take(&mut pending)));
            }
            pending = list;
            pending_at = out.len();
            i += 1;
            continue;
        }
        // Without an emoji only a single mark is an empty line: more of them are somebody's text, and
        // taking one off each time the page is read would wear it away.
        if let Some(count) = empty_sequences(t)
            && (count == 1 || !pending.is_empty())
        {
            let spans = if count == 1 { Vec::new() } else { vec![Span { text: EMPTY_PARAGRAPH.repeat(count - 1), ..Span::default() }] };
            out.push(Block::Paragraph(spans, std::mem::take(&mut pending)));
            i += 1;
        } else if t.is_empty() {
            // Keep allowing arbitrary whitespace between a marker and its next block.
            i += 1;
        } else if let Some(open) = backtick_fence(t) {
            // The fence is as long as its run of backticks, and only a run at least as long,
            // with nothing after it, closes it: a shorter fence inside is part of the code.
            let lang = t[open..].trim().to_string();
            let closes = |l: &str| {
                let l = l.trim();
                let run = backtick_run(l);
                run >= open && l[run..].is_empty()
            };
            let mut body = Vec::new();
            i += 1;
            while i < lines.len() && !lines.get(i).is_some_and(|l| closes(l)) {
                body.push(lines.get(i).copied().unwrap_or(""));
                i += 1;
            }
            i += 1;
            out.push(Block::Code { lang, text: body.join("\n"), emoji: Vec::new() });
        } else if t == "$$" {
            let mut body = Vec::new();
            i += 1;
            while i < lines.len() && lines.get(i).map(|l| l.trim()) != Some("$$") {
                body.push(lines.get(i).copied().unwrap_or(""));
                i += 1;
            }
            i += 1;
            out.push(Block::MathBlock(body.join(" ").trim().to_string(), Vec::new()));
        } else if let Some(img_block) = try_parse_img_block(line) {
            out.push(img_block);
            i += 1;
        } else if t.starts_with('#') && t.chars().take_while(|&c| c == '#').count() <= 6 && line.trim_start().trim_start_matches('#').starts_with(' ')
        {
            let level = t.chars().take_while(|&c| c == '#').count();
            let rest = t.trim_start_matches('#').trim();
            out.push(Block::Heading {
                level: u8::try_from(level).unwrap_or(6),
                spans: inline_parts(src, &[rest], rest, &mut trace),
                emoji: Vec::new(),
            });
            i += 1;
        } else if t.len() >= 3 && (t.chars().all(|c| c == '-') || t.chars().all(|c| c == '*') || t.chars().all(|c| c == '_')) {
            out.push(Block::Rule(Vec::new()));
            i += 1;
        } else if t.starts_with('>') {
            let mut parts = Vec::new();
            while i < lines.len() && lines.get(i).is_some_and(|l| l.trim_start().starts_with('>')) {
                parts.push(lines.get(i).copied().unwrap_or("").trim_start().trim_start_matches('>').trim());
                i += 1;
            }
            let joined = parts.join(" ");
            out.push(Block::Quote(inline_parts(src, &parts, &joined, &mut trace), Vec::new()));
        } else if line.contains('|') && lines.get(i + 1).is_some_and(|l| is_table_separator(l)) {
            let head = cells(src, line, &mut trace);
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() && lines.get(i).is_some_and(|l| l.contains('|') && !l.trim().is_empty()) {
                rows.push(cells(src, lines.get(i).copied().unwrap_or(""), &mut trace));
                i += 1;
            }
            out.push(Block::Table { head, rows, emoji: Vec::new() });
        } else if let Some((ordered, number, indent, rest)) = list_marker(line) {
            // A library style is written first, as a comment that shows nothing (#543).
            // The space after the comment is optional, so an empty styled item reads back too (review of #612).
            let (style, rest) = match rest.strip_prefix("<!--list:").and_then(|r| r.split_once("-->")) {
                Some((name, after)) => (Some(name.to_string()), after.strip_prefix(' ').unwrap_or(after)),
                None => (None, rest),
            };
            let (task, rest) = if let Some(r) = rest.strip_prefix("[ ] ") {
                (Some(false), r)
            } else if let Some(r) = rest.strip_prefix("[x] ").or_else(|| rest.strip_prefix("[X] ")) {
                (Some(true), r)
            } else {
                (None, rest)
            };
            // An item sits under the nearest open item with less indentation, so its level is that of
            // its parent plus one. Two-space and three-space nesting then read the same.
            while list_indents.last().is_some_and(|&top| top >= indent) {
                list_indents.pop();
            }
            let level = list_indents.len();
            list_indents.push(indent);
            out.push(Block::Item {
                ordered,
                number,
                task,
                depth: level,
                spans: inline_parts(src, &[rest], rest, &mut trace),
                emoji: Vec::new(),
                style,
            });
            i += 1;
        } else {
            let mut parts = vec![t];
            i += 1;
            while i < lines.len() {
                let next = lines.get(i).copied().unwrap_or("");
                if next.trim().is_empty() || starts_block(next) || (next.contains('|') && lines.get(i + 1).is_some_and(|l| is_table_separator(l))) {
                    break;
                }
                parts.push(next.trim());
                i += 1;
            }
            let joined = parts.join(" ");
            // The links line that follows a drawing's picture makes the pair one drawing (RFC 0003).
            if let Some((data, raw)) = drawing_links(&joined)
                && let Some(Block::Image { alt, src, .. }) = out.last()
                && src.ends_with(".svg")
            {
                let drawing = Block::Drawing { alt: alt.clone(), svg: src.clone(), data, raw, emoji: Vec::new() };
                out.pop();
                out.push(drawing);
                continue;
            }
            let spans = inline_parts(src, &parts, &joined, &mut trace);
            // A line that is only an image becomes an image block.
            if let [only] = spans.as_slice()
                && let Some(src) = &only.image
            {
                out.push(Block::Image { alt: only.text.clone(), src: src.clone(), width: None, height: None, emoji: Vec::new() });
                continue;
            }
            out.push(Block::Paragraph(spans, Vec::new()));
        }
    }
    if !pending.is_empty() {
        match out.get_mut(pending_at) {
            Some(block) => block.set_emoji(std::mem::take(&mut pending)),
            // No block followed the marker: it held for an empty paragraph, written as its
            // marker and a blank line, and the emoji are the whole of that block.
            None => out.push(Block::Paragraph(Vec::new(), std::mem::take(&mut pending))),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_attachment_image_keeps_file_link() {
        let spans = parse_inline("[![ ](assets/file.docx.png) file.docx](assets/file.docx)");
        let image = spans.iter().find(|span| span.image.is_some()).expect("image span");
        assert_eq!(image.image.as_deref(), Some("assets/file.docx.png"));
        assert_eq!(image.link.as_deref(), Some("assets/file.docx"));
    }

    fn text_of(spans: &[Span]) -> String {
        spans.iter().map(|s| s.text.as_str()).collect()
    }

    #[test]
    fn inline_styles() {
        let s = parse_inline("a **bold** b *it* c ~~gone~~ d `code` e");
        assert_eq!(text_of(&s), "a bold b it c gone d code e");
        assert!(s.iter().any(|x| x.bold && x.text == "bold"));
        assert!(s.iter().any(|x| x.italic && x.text == "it"));
        assert!(s.iter().any(|x| x.strike && x.text == "gone"));
        assert!(s.iter().any(|x| x.code && x.text == "code"));
    }

    #[test]
    fn nested_styles_combine() {
        let s = parse_inline("**bold and *italic* inside**");
        assert!(s.iter().any(|x| x.bold && x.italic && x.text == "italic"));
    }

    #[test]
    fn font_size_spans_round_trip_and_nest() {
        let source = "<span style=\"font-size: 18pt\">outer <span style=\"font-size: 12pt\">inner</span> outer</span>";
        let spans = parse_inline(source);
        assert!(spans.iter().any(|span| span.text == "outer " && span.font_size == Some(18)));
        assert!(spans.iter().any(|span| span.text == "inner" && span.font_size == Some(12)));
        assert!(spans.iter().any(|span| span.text == " outer" && span.font_size == Some(18)));
        assert_eq!(parse_inline(&crate::render::spans_to_markdown(&spans)), spans);

        let invalid = parse_inline("<span style=\"font-size: 73pt\">too large</span>");
        assert_eq!(text_of(&invalid), "<span style=\"font-size: 73pt\">too large</span>");
        assert!(invalid.iter().all(|span| span.font_size.is_none()));
    }

    #[test]
    fn nested_identical_inline_tags_preserve_all_text_and_marks() {
        for tag in ["u", "sub", "sup"] {
            let source = format!("<{tag}>before <{tag}>inside</{tag}> after</{tag}>");
            let spans = parse_inline(&source);
            assert_eq!(text_of(&spans), "before inside after", "{tag}");
            for span in &spans {
                match tag {
                    "u" => assert!(span.underline),
                    "sub" => assert_eq!(span.script, Some(Script::Subscript)),
                    "sup" => assert_eq!(span.script, Some(Script::Superscript)),
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn links_images_and_math() {
        let s = parse_inline("see [the **site**](https://x.test) and ![pic](assets/a.png) with $E=mc^2$");
        assert!(s.iter().any(|x| x.link.as_deref() == Some("https://x.test") && x.bold && x.text == "site"));
        assert!(s.iter().any(|x| x.image.as_deref() == Some("assets/a.png") && x.text == "pic"));
        assert!(s.iter().any(|x| x.math && x.text == "E=mc^2"));
    }

    #[test]
    fn unmatched_markers_stay_literal() {
        assert_eq!(text_of(&parse_inline("2 * 3 and a_b and $5 and [x] and `open")), "2 * 3 and a_b and $5 and [x] and `open");
        assert_eq!(text_of(&parse_inline("**never closed")), "**never closed");
        assert_eq!(text_of(&parse_inline("\\*not italic\\*")), "*not italic*");
    }

    #[test]
    fn headings_and_paragraphs() {
        let b = parse("# One\n\ntwo\nlines\n\n###### six\n####### seven\n");
        assert!(matches!(&b[0], Block::Heading { level: 1, .. }));
        assert!(matches!(&b[1], Block::Paragraph(s, _) if text_of(s) == "two lines"));
        assert!(matches!(&b[2], Block::Heading { level: 6, .. }));
        assert!(matches!(&b[3], Block::Paragraph(_, _)), "seven hashes is a paragraph");
    }

    #[test]
    fn lists_and_tasks() {
        let b = parse("- a\n- [ ] todo\n- [x] done\n  - nested\n1. one\n2. two\n");
        assert!(matches!(&b[0], Block::Item { ordered: false, task: None, depth: 0, .. }));
        assert!(matches!(&b[1], Block::Item { task: Some(false), .. }));
        assert!(matches!(&b[2], Block::Item { task: Some(true), .. }));
        assert!(matches!(&b[3], Block::Item { depth: 1, .. }));
        assert!(matches!(&b[4], Block::Item { ordered: true, number: 1, .. }));
        assert!(matches!(&b[5], Block::Item { ordered: true, number: 2, .. }));
    }

    #[test]
    fn code_math_quote_rule() {
        let b = parse("```mermaid\ngraph TD;\n  A-->B;\n```\n\n$$\nE = mc^2\n$$\n\n> quoted\n> text\n\n---\n");
        assert!(matches!(&b[0], Block::Code { lang, text, .. } if lang == "mermaid" && text.contains("A-->B")));
        assert!(matches!(&b[1], Block::MathBlock(m, _) if m == "E = mc^2"));
        assert!(matches!(&b[2], Block::Quote(s, _) if text_of(s) == "quoted text"));
        assert!(matches!(&b[3], Block::Rule(_)));
    }

    #[test]
    fn tables() {
        let b = parse("| a | b |\n|---|:-:|\n| 1 | **2** |\n| 3 | 4 |\n\nafter");
        match &b[0] {
            Block::Table { head, rows, .. } => {
                assert_eq!(head.len(), 2);
                assert_eq!(rows.len(), 2);
                assert!(rows[0][1].iter().any(|s| s.bold));
            }
            other => panic!("expected a table, got {other:?}"),
        }
        assert!(matches!(&b[1], Block::Paragraph(_, _)));
    }

    #[test]
    fn a_lone_image_is_an_image_block() {
        let b = parse("![alt text](assets/x.png)\n");
        assert_eq!(b, vec![Block::Image { alt: "alt text".into(), src: "assets/x.png".into(), width: None, height: None, emoji: Vec::new() }]);
    }

    #[test]
    fn crlf_and_unclosed_fences() {
        assert_eq!(parse("# T\r\n\r\ntext\r\n").len(), 2);
        let b = parse("```\nno end\nmore");
        assert!(matches!(&b[0], Block::Code { text, .. } if text.contains("more")));
    }

    #[test]
    fn picture_alt_with_brackets_round_trips() {
        for alt in ["a]b", "a[b", "x \\ y", "a\\", "Figure [1]", "a\\]b", "a\\\\]b", "a\\\\[b", "a\\\\\\]b", "a\\\\"] {
            let blocks = vec![Block::Image { alt: alt.to_string(), src: "assets/x.png".to_string(), width: None, height: None, emoji: Vec::new() }];
            let written = crate::render::blocks_to_markdown(&blocks);
            assert_eq!(parse(&written), blocks, "alt {alt:?} written as: {written}");
            let html = crate::render::blocks_to_html(&blocks);
            assert_eq!(parse(&crate::html::to_markdown(&html)), blocks, "alt {alt:?} through HTML: {html}");
            // Inline, in a paragraph with words round it.
            let spans = parse_inline(&format!("before {} after", crate::render::markdown_image(alt, "assets/x.png")));
            let picture = spans.iter().find(|s| s.image.is_some()).expect("the picture is a span");
            assert_eq!(picture.text, alt, "inline alt {alt:?}");
        }
        // A drawing's alt is written the same way.
        for alt in ["a]b", "a\\", "a\\\\"] {
            let drawing = vec![Block::Drawing {
                alt: alt.to_string(),
                svg: "assets/d.svg".to_string(),
                data: "assets/d.ink".to_string(),
                raw: "assets/d.raw".to_string(),
                emoji: Vec::new(),
            }];
            let written = crate::render::blocks_to_markdown(&drawing);
            assert_eq!(parse(&written), drawing, "drawing written as: {written}");
        }
        // An image nested in a link label still reads as one picture with its link.
        let spans = parse_inline("[![icon](assets/i.png) name](assets/f.pdf)");
        let picture = spans.iter().find(|s| s.image.is_some()).expect("the nested picture");
        assert_eq!(picture.text, "icon");
        assert_eq!(picture.link.as_deref(), Some("assets/f.pdf"));
        // The same, with a bracket in the nested picture's alt text.
        let spans = parse_inline("[![a\\]b](assets/i.png) name](assets/f.pdf)");
        let picture = spans.iter().find(|s| s.image.is_some()).expect("the nested picture with a bracket");
        assert_eq!(picture.text, "a]b");
        assert_eq!(picture.link.as_deref(), Some("assets/f.pdf"));
        // Pages written before alt quoting existed: a balanced label was written bare and
        // still reads with the same meaning, and a backslash before an ordinary character
        // was never quoting and still is not.
        let spans = parse_inline("![Figure [1]](assets/x.png)");
        let picture = spans.iter().find(|s| s.image.is_some()).expect("the balanced picture");
        assert_eq!(picture.text, "Figure [1]", "a balanced label keeps its meaning");
        for alt in [r"\\server\share", r"a\\\b"] {
            let spans = parse_inline(&format!("![{alt}](assets/x.png)"));
            assert_eq!(spans.iter().find(|s| s.image.is_some()).expect("old picture").text, alt);
            assert_eq!(crate::render::escape_alt(alt), alt, "ordinary runs are not quoted");
        }
        // A valid legacy trailing run was even and stayed literal. Only an explicitly
        // marked new image decodes the final run; it can round-trip odd and even runs.
        let legacy = parse_inline(r"![a\\](assets/x.png)");
        assert_eq!(legacy.iter().find(|s| s.image.is_some()).expect("legacy picture").text, r"a\\");
        let unmarked_link = parse_inline(r#"[label](assets/x.png "nc-alt-v1")"#);
        assert!(unmarked_link.iter().all(|span| span.link.is_none()), "the reserved marker is for images only");
        let marker_in_source = crate::render::markdown_image("plain", r#"assets/x.png "nc-alt-v1""#);
        assert!(
            parse_inline(&marker_in_source).iter().all(|span| span.image.is_none()),
            "unsupported whitespace sources must not turn into a different image"
        );
        let marked = crate::render::markdown_image("a\\", "assets/x.png");
        assert!(marked.contains(crate::render::ALT_ESCAPE_MARKER));
        assert!(marked.ends_with("](assets/x.png)"), "the destination remains readable to old clients");
        assert!(!marked.contains(crate::render::LEGACY_ALT_ESCAPE_DEST_MARKER));
        let literal = format!("a\\{}", crate::render::ALT_ESCAPE_MARKER);
        let encoded_literal = crate::render::markdown_image(&literal, "assets/x.png");
        assert!(!encoded_literal.contains(crate::render::ALT_ESCAPE_MARKER), "literal marker brackets are escaped");
        assert_eq!(parse_inline(&encoded_literal).iter().find(|s| s.image.is_some()).expect("literal marker picture").text, literal);
        let decoded = parse_inline(&marked);
        assert_eq!(decoded.iter().find(|s| s.image.is_some()).expect("marked picture").text, "a\\");
        let empty = crate::render::markdown_image(r"a\\", "");
        let spans = parse_inline(&empty);
        let restored = spans.iter().find(|s| s.image.is_some()).expect("empty source remains an image");
        assert_eq!(restored.image.as_deref(), Some(""));
        assert_eq!(restored.text, r"a\\");
        let padded = parse_inline(r#"![a\\]( assets/x.png "nc-alt-v1" )"#);
        assert!(padded.iter().any(|s| s.image.as_deref() == Some("assets/x.png") && s.text == "a\\"));
        let residual = parse_inline(r#"![a\\](assets/x.png  "nc-alt-v1")"#);
        assert!(residual.iter().all(|s| s.image.is_none()), "residual whitespace is not a source");
        let spans = parse_inline("![x \\ y](assets/x.png)");
        let picture = spans.iter().find(|s| s.image.is_some()).expect("the backslash picture");
        assert_eq!(picture.text, "x \\ y", "an ordinary backslash is kept as it stands");
    }

    #[test]
    fn many_distinct_unmatched_ticks_do_not_hide_a_real_image() {
        let mut source = String::from("x");
        for n in 1..=2_000 {
            source.push(' ');
            source.extend(std::iter::repeat_n('`', n));
        }
        source.push_str(" ![end](assets/end.png)");
        let images = image_sources(&source);
        assert_eq!(images.len(), 1);
        assert_eq!(&source[images[0].range.clone()], "![end](assets/end.png)");
        assert_eq!(images[0].target, "assets/end.png");
    }

    #[test]
    fn a_long_run_of_marks_does_not_rescan_the_line() {
        // Each mark of the run used to count all those after it, so this was quadratic. A letter
        // first, so the line is not a rule or a fence.
        let started = std::time::Instant::now();
        for mark in ["*", "~"] {
            let line = format!("x{}", mark.repeat(200_000));
            assert_eq!(text_of(&parse_inline(&line)), line, "the marks are kept as text");
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "took {:?}", started.elapsed());
    }

    /// Issue #1331: the same for italic, where a lone `*` in a formula is a multiplication.
    #[test]
    fn italic_closes_after_a_price_and_past_a_multiplication() {
        let italic = |source: &str| parse_inline(source).iter().filter(|s| s.italic).map(|s| s.text.clone()).collect::<Vec<_>>().join("|");
        for (source, want) in [
            ("*$5* or $6", "$5"),
            ("*$5*or $6 and c*d*", "$5|d"),
            ("*$5*or$6 and c*d*", "$5|d"),
            ("*a $2*3$ b*", "a | b"),
            ("*a $x*y$ b* c", "a | b"),
        ] {
            assert_eq!(italic(source), want, "{source}: {:?}", parse_inline(source));
        }
    }

    /// Issue #1331: a mark skips what is read whole inside it, so a backtick in a link's address, in
    /// a formula or in a style opens no code, and a price is not taken for a formula.
    #[test]
    fn a_mark_closes_past_code_links_and_maths() {
        let bold = |source: &str| parse_inline(source).iter().filter(|s| s.bold).map(|s| s.text.clone()).collect::<Vec<_>>().join("|");
        for (source, want) in [
            ("**[x](a`b)** and `c`", "x"),
            ("**[x](a**b)** c", "x"),
            ("**![x](a`b)** and `c`", "x"),
            ("**[a`b](u)** and `c`", "a`b"),
            ("**$a`b$** and `c`", "a`b"),
            ("**$5** or $6", "$5"),
            ("**$x*y$ z** or $6", " z"),
            ("**$5**or $6 and c**d**", "$5|d"),
            ("**`** $a`b$", "`"),
            ("**`$a`**`$b`", "$a"),
            ("**`a**$b`**$x$", "a**$b"),
            ("**`a**[x](b`**)", "a**[x](b"),
            ("**before $a`b`c`d$ after** `z`", "before | after"),
            ("**$a`b$** and `c` **d**", "d"),
            ("**before $x*y`z$ after** `q` c**d**", "before | after|d"),
            ("**`** [x](a`b)", "`"),
            ("**~~$~~`$`**`x`", "$|$"),
            ("**`a**b`** c", "a**b"),
            ("**a`b** c", "a`b"),
            ("**a*b*** c", "a|b"),
            ("***a*b** c", "a|b"),
            ("**2 * 3** c", "2 * 3"),
            ("***2 * 3*** c", "2 * 3"),
        ] {
            let spans = parse_inline(source);
            // Maths and pictures carry no emphasis of their own: their words are as they were.
            let words = bold(source);
            let held = spans.iter().any(|s| (s.math || s.image.is_some()) && s.text == want);
            assert!(words == want || held, "{source}: {spans:?}");
            assert!(!text_of(&spans).starts_with('*'), "{source}: no mark is left in the words: {spans:?}");
        }
    }

    #[test]
    fn a_long_bracket_run_does_not_rescan_the_line() {
        // Every `[` used to scan to the end of the line for its match, so this was quadratic.
        let started = std::time::Instant::now();
        let spans = parse_inline(&"[".repeat(200_000));
        assert_eq!(text_of(&spans).len(), 200_000, "the brackets are kept as text");
        let spans = parse_inline(&"![".repeat(100_000));
        assert_eq!(text_of(&spans).len(), 200_000);
        let _ = parse_inline(&"[](".repeat(50_000));
        let malformed = format!("{}{}", "[".repeat(50_000), "](".repeat(50_000));
        assert_eq!(text_of(&parse_inline(&malformed)), malformed, "invalid nested labels remain literal");
        assert!(started.elapsed() < std::time::Duration::from_secs(2), "took {:?}", started.elapsed());
    }

    #[test]
    fn hostile_input_never_panics() {
        let samples = [
            "",
            "\n\n\n",
            "#",
            "# ",
            "|",
            "| |\n|-|",
            "**",
            "[](",
            "![](",
            "[a](b c)",
            "$$",
            "```",
            "- ",
            "1. ",
            "> ",
            "\u{0}\u{1}",
            "é**é*é~~é",
            &"*".repeat(500),
            &"[".repeat(300),
            &"**a ".repeat(200),
            &"> ".repeat(100),
        ];
        for s in samples {
            let _ = parse(s);
            let _ = parse_inline(s);
        }
    }
}

#[cfg(test)]
mod nesting_levels {
    use super::{Block, parse};

    fn depths(src: &str) -> Vec<usize> {
        parse(src)
            .iter()
            .filter_map(|b| match b {
                Block::Item { depth, .. } => Some(*depth),
                _ => None,
            })
            .collect()
    }

    // Issue #998 follow-up: a nested item's level is its place in the outline, so 2-space and
    // 3-space nesting (both common in Markdown) read as the same levels.
    #[test]
    fn three_space_nesting_reads_as_levels_not_raw_indent() {
        assert_eq!(depths("1. One\n   1. Under\n      1. Deeper\n         1. Deepest\n2. Two\n"), [0, 1, 2, 3, 0]);
    }

    #[test]
    fn two_space_nesting_reads_the_same() {
        assert_eq!(depths("1. One\n  1. Under\n    1. Deeper\n      1. Deepest\n2. Two\n"), [0, 1, 2, 3, 0]);
    }

    #[test]
    fn a_sibling_returns_to_its_level() {
        assert_eq!(depths("- a\n  - b\n  - c\n- d\n"), [0, 1, 1, 0]);
    }
}
