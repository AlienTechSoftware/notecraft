//! Retains formatting while the editor works on the words a reader sees. The spans are the
//! document; `text` is their visible projection (an inline image is one object character,
//! every other span is its own words). Edits arrive as visible text and are folded back into
//! the spans, so marks, links, fonts and literal punctuation survive without ever being
//! shown.
//!
//! `literal` marks which visible characters must stay words: everything that was already in
//! the block. Characters the user types arrive unmarked, so Markdown they type still parses
//! (`**bold**` becomes bold) while stored literal punctuation (`*literal*`) never does —
//! even when a formatting wrap is put around it. Storage quoting belongs to the formats
//! crate, never the widget.

use std::ops::Range;

use notecraft_formats::markdown::{Block, Span, parse_inline};
use notecraft_formats::render::editable_spans;
use notecraft_model::Tag;

use super::{FontSelection, INLINE_IMAGE_CHAR, InlineFormat, block_text, format_span_range, paint_span_range, spans_of, spans_to_editor};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct InlineEdit {
    spans: Vec<Span>,
    text: String,
    literal: Vec<bool>,
    /// The surrounding style to resume when typing after a just-closed Markdown run.
    trailing_style: Option<Span>,
    /// True while `spans`/`text` are the caret's view: the tag marker was taken off the
    /// front and goes back on when the block is written.
    caret: bool,
    /// In the caret's view: what the view left off the front of its line (a tag marker and
    /// any direction mark before it, or nothing), with the line's whole text as it stood
    /// then. The next write puts that head back only while the line still reads exactly
    /// so; once anything else has changed the line, the head is read from the line again.
    /// So words the person types that look like a tag stay words, and a line changed under
    /// the caret is never given an old head (#1068).
    head: Option<(String, String)>,
}

/// `head` ready to stand in front of `words`: a marker stored without its space (a page
/// read back trims the end of a line that holds only its tag) gets the space back once
/// words follow it, so they never run into the marker.
fn spaced(head: String, words: &str) -> String {
    if head.is_empty() || words.is_empty() || head.ends_with(char::is_whitespace) { head } else { format!("{head} ") }
}

/// The tag marker at the start of `text` with any direction mark before it, as it is
/// written: what the caret's view leaves out. Empty when the line has no tag.
fn tag_head(text: &str) -> String {
    let (tag, rest) = Tag::split(text);
    if tag.is_none() {
        return String::new();
    }
    let keep = text.chars().count() - rest.chars().count();
    text.chars().take(keep).collect()
}

/// Whether the `*` at `at` is a multiplication sign in a sum being typed (issue #1077): it
/// comes straight after a digit, a closing bracket, a percent sign or a name the calculator
/// knows (`pi`), and straight before a digit, a point, an opening bracket or a known name,
/// with any signs in between (`2*-3`), in a run of characters that does not itself start with
/// a star (`star_led`, worked out once for the whole line). So the stars in `2*3*4`, `(1+2)*pi*2` and `2*-3*4` stay stars, while `*10*`,
/// `**bold 5**` and `2*word*` typed for emphasis are still emphasis. A star with nothing after
/// it yet waits, as every unpaired mark does.
fn is_times_star(chars: &[char], at: usize, star_led: bool) -> bool {
    if chars.get(at) != Some(&'*') || at == 0 {
        return false;
    }
    let left = chars.get(at - 1).is_some_and(|c| c.is_ascii_digit() || matches!(c, ')' | '%')) || {
        let from = chars[..at].iter().rposition(|c| !c.is_ascii_lowercase()).map_or(0, |i| i + 1);
        let word: String = chars[from..at].iter().collect();
        notecraft_math::calc::is_name(&word)
    };
    if !left {
        return false;
    }
    let mut after = at + 1;
    while matches!(chars.get(after), Some('-' | '+' | '\u{2212}')) {
        after += 1;
    }
    let operand = match chars.get(after) {
        Some(c) if c.is_ascii_digit() || matches!(c, '.' | '(') => true,
        Some(c) if c.is_ascii_lowercase() => {
            let word: String = chars[after..].iter().take_while(|c| c.is_ascii_lowercase()).collect();
            notecraft_math::calc::is_name(&word)
        }
        _ => false,
    };
    operand && !star_led
}

/// For each character, whether the run of characters without spaces that holds it starts with a
/// star: one pass, so classifying many stars in a long line stays linear.
fn star_led_runs(chars: &[char]) -> Vec<bool> {
    let mut led = Vec::with_capacity(chars.len());
    let mut current = false;
    for (i, c) in chars.iter().enumerate() {
        if c.is_whitespace() {
            current = false;
        } else if i == 0 || chars[i - 1].is_whitespace() {
            current = *c == '*';
        }
        led.push(current);
    }
    led
}

/// The words one span shows while editing: an image is one object character, everything
/// else is its own text (code ticks, link targets, maths dollars and style tags are markup,
/// not words).
fn visible_piece(span: &Span) -> String {
    if span.image.is_some() { INLINE_IMAGE_CHAR.to_string() } else { span.text.clone() }
}

fn visible_text(spans: &[Span]) -> String {
    spans.iter().map(visible_piece).collect()
}

/// How many visible characters a span covers.
fn visible_len(span: &Span) -> usize {
    if span.image.is_some() { 1 } else { span.text.chars().count() }
}

/// One run as it is written by itself, and where its words start in that.
fn written(span: &Span) -> (Vec<char>, usize) {
    let piece: Vec<char> = spans_to_editor(std::slice::from_ref(span)).chars().collect();
    // Written again with other words, the first difference is where they start. Searching for the words
    // would find them in the markup: the `p` of `<span>`. Backticks and spaces decide how code is written.
    let kept = |c: char| span.code && (c == '`' || c == ' ');
    let other = Span { text: span.text.chars().map(|c| if kept(c) { c } else { '\u{f8ff}' }).collect(), ..span.clone() };
    let changed = span.text.chars().position(|c| !kept(c));
    let differs = spans_to_editor(std::slice::from_ref(&other)).chars().zip(&piece).position(|(a, b)| a != *b);
    let open = match (changed, differs) {
        (Some(word), Some(at)) => at.saturating_sub(word),
        // Code of nothing but backticks and spaces is as far from either end.
        _ => piece.len().saturating_sub(span.text.chars().count()) / 2,
    };
    (piece, open)
}

/// A span that carries no formatting of its own: its words could still be read as Markdown.
fn plain(span: &Span) -> bool {
    span.image.is_none()
        && !span.math
        && !span.code
        && !span.bold
        && !span.italic
        && !span.strike
        && !span.underline
        && span.script.is_none()
        && span.font_size.is_none()
        && span.font_family.is_none()
        && span.colour.is_none()
        && span.highlight.is_none()
        && span.link.is_none()
}

/// Characters that can open or close inline markup; a stored one of these at the edge of
/// an edit may be the other half of syntax the user just typed.
fn is_markup_char(c: char) -> bool {
    matches!(c, '*' | '_' | '~' | '$' | '[' | ']' | '<' | '>' | '`' | '!' | '\\')
}

/// Adjacent spans with the same formatting are one run to the reader and to the writer.
/// Maths never merges: two formulas at the same size are still two formulas (#1070).
fn merge(spans: Vec<Span>) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    for span in spans {
        match out.last_mut() {
            Some(last)
                if last.image.is_none()
                    && span.image.is_none()
                    && !last.math
                    && !span.math
                    && Span { text: String::new(), ..last.clone() } == Span { text: String::new(), ..span.clone() } =>
            {
                last.text.push_str(&span.text);
            }
            _ => out.push(span),
        }
    }
    out
}

/// The spans covering visible characters `range`, edge spans trimmed to the range. An image
/// is atomic: it is in whole or not at all.
fn take_spans(spans: &[Span], range: Range<usize>) -> Vec<Span> {
    let (start, end) = (range.start, range.end);
    if start >= end {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut at = 0usize;
    for span in spans {
        let len = visible_len(span);
        let next = at + len;
        if next > start && at < end {
            if span.image.is_some() {
                out.push(span.clone());
            } else {
                let a = start.saturating_sub(at).min(span.text.chars().count());
                let b = end.saturating_sub(at).min(span.text.chars().count());
                if a < b {
                    let chars: Vec<char> = span.text.chars().collect();
                    out.push(Span { text: chars[a..b].iter().collect(), ..span.clone() });
                }
            }
        }
        at = next;
        if at >= end {
            break;
        }
    }
    out
}

/// Fill the fields a fragment does not set itself from the span the caret sits in, the way
/// typing inside a bold or sized run continues it. Explicit marks in the fragment win.
fn inherit(span: &mut Span, donor: Option<&Span>) {
    let Some(donor) = donor.filter(|d| d.image.is_none()) else { return };
    span.bold |= donor.bold;
    span.italic |= donor.italic;
    span.strike |= donor.strike;
    span.underline |= donor.underline;
    if span.script.is_none() {
        span.script = donor.script;
    }
    span.code |= donor.code;
    span.math |= donor.math;
    if span.font_size.is_none() {
        span.font_size = donor.font_size;
    }
    if span.font_family.is_none() {
        span.font_family = donor.font_family.clone();
    }
    if span.colour.is_none() {
        span.colour = donor.colour.clone();
    }
    if span.highlight.is_none() {
        span.highlight = donor.highlight.clone();
    }
    if span.link.is_none() {
        span.link = donor.link.clone();
    }
}

/// Which old character each new character continues, by longest common subsequence, so a
/// stored literal character copied into an edit (a wrap puts marks around it) keeps its
/// protection while the marks around it are free to parse.
fn lcs_align(old: &[char], new: &[char]) -> Vec<Option<usize>> {
    let (n, m) = (old.len(), new.len());
    let mut out = vec![None; m];
    if n == 0 || m == 0 || n.saturating_mul(m) > 1_000_000 {
        return out;
    }
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i][j] = if old[i] == new[j] { dp[i + 1][j + 1] + 1 } else { dp[i + 1][j].max(dp[i][j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if old[i] == new[j] && dp[i][j] == dp[i + 1][j + 1] + 1 {
            out[j] = Some(i);
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// The link a visible character position sits in: where it starts and ends in visible
/// characters, its words and its address. For the Link dialog and Ctrl+click.
pub(super) fn link_span(spans: &[Span], at: usize) -> Option<(usize, usize, String, String)> {
    let mut pos = 0usize;
    let len = spans.iter().map(visible_len).sum::<usize>();
    let at = at.min(len.saturating_sub(1));
    for span in spans {
        let len = visible_len(span);
        let next = pos + len;
        if at < next {
            let href = span.link.clone().filter(|_| span.image.is_none())?;
            return Some((pos, next, span.text.clone(), href));
        }
        pos = next;
    }
    None
}

impl InlineEdit {
    pub(super) fn from_spans(spans: &[Span]) -> Self {
        let text = visible_text(spans);
        Self { spans: spans.to_vec(), literal: vec![true; text.chars().count()], text, trailing_style: None, caret: false, head: None }
    }

    pub(super) fn new(block: &Block, caret: bool) -> Self {
        let fallback = [Span { text: block_text(block), ..Default::default() }];
        let mut result = Self::from_spans(spans_of(block).unwrap_or(&fallback));
        result.caret = caret;
        let emptied = super::emptied_run(block).cloned();
        if caret {
            // The tag marker is drawn as a mark beside the line, not as words.
            let whole = spans_to_editor(&result.spans);
            let prefix = tag_head(&whole).chars().count();
            let line = block_text(block);
            result.head = Some((tag_head(&line), line));
            result.spans = take_spans(&result.spans, prefix..usize::MAX);
            result.text = visible_text(&result.spans);
            result.literal = vec![true; result.text.chars().count()];
            if let Some(run) = emptied.filter(|_| result.text.is_empty()) {
                result.take_typing_style(&run);
                result.spans = vec![run];
            }
        }
        result
    }

    /// The caret's text was read again from its line (the ribbon rewrote the line): what the
    /// view leaves off is the line's own head again, not the one this view last wrote.
    pub(super) fn forget_head(&mut self) {
        self.head = None;
    }

    /// What this view knows of the line it leaves its head off (see `head`), to keep past a
    /// write on a copy of that line.
    pub(super) fn head_record(&self) -> Option<(String, String)> {
        self.head.clone()
    }

    /// Puts back a record taken with `head_record` before a write on a copy of the line.
    pub(super) fn keep_head_record(&mut self, record: Option<(String, String)>) {
        self.head = record;
    }

    /// Use the previous line's style when typing into a fresh, empty line. Links and
    /// inline objects end on their own line, rather than being extended by typing.
    pub(super) fn take_typing_style(&mut self, previous: &Span) {
        self.trailing_style = Some(Span { text: String::new(), link: None, image: None, code: false, math: false, ..previous.clone() });
    }

    /// The typing style an empty line carries without any stored content.
    pub(super) fn empty_line_style(&self) -> Option<&Span> {
        self.trailing_style.as_ref().filter(|_| self.text.is_empty())
    }

    pub(super) fn text(&self) -> &str {
        &self.text
    }

    /// The spans the visible text stands for.
    pub(super) fn spans(&self) -> &[Span] {
        &self.spans
    }

    /// Fold an edited visible text back into spans.
    ///
    /// The unchanged head and tail keep their spans. The changed middle is reparsed as
    /// inline Markdown over the run of unmarked characters around it — the characters the
    /// user has been typing — so `**bold**` becomes bold while stored `*literal*` stars,
    /// which are marked, stay literal even inside a formatting wrap. When the run replaces
    /// most of what was there (a selection typed over), the new characters are all fresh
    /// input and parse as Markdown outright. The run then inherits the style of the span
    /// it landed in, so typing inside a sized or coloured run continues it. `text` itself
    /// may still carry markup the parse consumed (a wrap puts `<span ...>` around the
    /// selection); the stored text is always the canonical visible projection of the spans.
    pub(super) fn parse(&mut self, text: &str) -> Vec<Span> {
        let old = std::mem::take(&mut self.text);
        if old == text {
            self.text = old;
            return self.spans.clone();
        }
        // The run the last words of a line stood in, for what is typed once they are all deleted.
        let emptied = text.is_empty().then(|| super::last_typing_run(&self.spans).cloned()).flatten();
        let old_chars: Vec<char> = old.chars().collect();
        let new_chars: Vec<char> = text.chars().collect();
        let prefix = old_chars.iter().zip(&new_chars).take_while(|(a, b)| a == b).count();
        let suffix = old_chars[prefix..].iter().rev().zip(new_chars[prefix..].iter().rev()).take_while(|(a, b)| a == b).count();
        let old_end = old_chars.len().saturating_sub(suffix);
        let new_end = new_chars.len().saturating_sub(suffix);
        // Old characters the run absorbed at its edges: they parse as fresh markup input.
        let mut freed = vec![false; old_chars.len()];
        // The hot run: the unmarked characters around the edit, in both texts. Everything
        // outside it is stored words and keeps its spans and its marks. When the common
        // head and tail cannot be told apart (they overlap), the whole line is the run.
        let (run_start, run_end, new_run_end, whole) = if prefix > old_end || prefix > new_end {
            (0, old_chars.len(), new_chars.len(), true)
        } else {
            let (mut run_start, mut run_end) = (prefix, old_end);
            while run_start > 0 && !self.literal.get(run_start - 1).copied().unwrap_or(true) {
                run_start -= 1;
            }
            while run_end < old_chars.len() && !self.literal.get(run_end).copied().unwrap_or(true) {
                run_end += 1;
            }
            let mut new_run_end = new_chars.len().saturating_sub(old_chars.len() - run_end).min(new_chars.len());
            // A stored character that coincides with markup the edit put at the run's edge
            // is part of the edit, not an unchanged neighbour: `**bold**` typed where
            // `*literal*` stood must see both stars, or `*bold*` parses as italic between
            // leftover stars. The absorbed character is freed from literal protection.
            while run_start > 0
                && self.literal.get(run_start - 1).copied().unwrap_or(false)
                && new_chars.get(run_start) == old_chars.get(run_start - 1)
                && is_markup_char(old_chars[run_start - 1])
            {
                run_start -= 1;
                freed[run_start] = true;
            }
            while run_end < old_chars.len()
                && new_run_end > run_start
                && self.literal.get(run_end).copied().unwrap_or(false)
                && new_chars.get(new_run_end - 1) == old_chars.get(run_end)
                && is_markup_char(old_chars[run_end])
            {
                run_end += 1;
                new_run_end += 1;
                freed[run_end - 1] = true;
            }
            // In the new text the same run ends where the marked suffix resumes.
            (run_start, run_end, new_run_end.min(new_chars.len()), false)
        };
        let old_run = &old_chars[run_start..run_end];
        let new_run = &new_chars[run_start..new_run_end];
        let aligned = lcs_align(old_run, new_run);
        // A run that replaced most of the old words is fresh input: nothing in it continues
        // a stored character, so nothing keeps literal protection. That is what lets
        // `**bold**` typed over a selection become bold instead of `*` + italic + `*`.
        let matched: std::collections::HashSet<usize> = aligned.iter().flatten().copied().collect();
        let fresh = matched.len() * 2 < old_run.len();
        // Where the run lands: the span holding its first character, for inherited style.
        let mut at = 0usize;
        let mut donor = self.trailing_style.take().filter(|_| prefix == old_chars.len());
        if donor.is_none() && !whole {
            for (index, span) in self.spans.iter().enumerate() {
                let len = visible_len(span);
                if run_start < at + len || (run_start == at + len && index + 1 == self.spans.len()) {
                    donor = Some(span.clone());
                    break;
                }
                at += len;
            }
        }
        // The images the run's object characters stand for, in document order.
        let image_pool: Vec<Span> = self.spans.iter().filter(|s| s.image.is_some()).cloned().collect();
        let mut image_at = 0usize;
        // Project the run: characters that continue a marked old character become private
        // markers so the parser keeps them words; everything else is free to be Markdown.
        let mut markers =
            ('\u{e000}'..='\u{f8ff}').chain('\u{f0000}'..='\u{ffffd}').chain('\u{100000}'..='\u{10fffd}').filter(|c| !text.contains(*c));
        // Characters continuing a stored marked character stay literal for good; the rest
        // are fresh input the parser may read as Markdown.
        let stored: Vec<bool> = new_run
            .iter()
            .enumerate()
            .map(|(i, _)| !fresh && aligned[i].map(|j| run_start + j).is_some_and(|g| self.literal.get(g).copied().unwrap_or(false) && !freed[g]))
            .collect();
        // A mark with no partner yet is still being typed: `**bold*` must stay words until
        // the closing stars arrive, or the half-formed pair italicises "bold" and the
        // canonical text loses the stars the next keystroke needs. These stay pending, so
        // the completed `**bold**` parses as bold on the next edit.
        // A star typed straight after a number in a sum, as in `2*3*4` (issue #1077), is a
        // multiplication sign: it stays a star and never pairs up into italics. It is decided
        // again on every edit, so `2*e` on its way to `2*every*` still ends in italics.
        let led = star_led_runs(&new_chars);
        let times: Vec<bool> =
            (0..new_run.len()).map(|i| !stored[i] && new_run[i] == '*' && is_times_star(&new_chars, run_start + i, led[run_start + i])).collect();
        let mut typed = vec![false; new_run.len()];
        for mark in ['*', '_', '~'] {
            let free = |i: usize| !stored[i] && !times[i] && new_run[i] == mark;
            if (0..new_run.len()).filter(|&i| free(i)).count() % 2 == 1 {
                for (i, t) in typed.iter_mut().enumerate() {
                    if free(i) {
                        *t = true;
                    }
                }
            }
        }
        let marked: Vec<bool> = (0..new_run.len()).map(|i| stored[i] || typed[i] || times[i]).collect();
        let mut projected = String::new();
        let mut restore: Vec<(char, char, bool)> = Vec::new();
        for (i, c) in new_run.iter().enumerate() {
            if marked[i] {
                let marker = markers.next().unwrap_or(*c);
                projected.push(marker);
                restore.push((marker, *c, stored[i]));
            } else {
                projected.push(*c);
            }
        }
        // A protected character the parser read into a link's address or a picture's source or
        // description is put back there too, not left as a private marker (#1099 review).
        let unproject =
            |s: &str| -> String { s.chars().map(|c| restore.iter().find(|(m, _, _)| *m == c).map_or(c, |(_, original, _)| *original)).collect() };
        let fragment: Vec<Span> = parse_inline(&projected)
            .into_iter()
            .map(|mut span| {
                span.link = span.link.as_deref().map(unproject);
                if span.image.is_some() {
                    span.image = span.image.as_deref().map(unproject);
                    span.text = unproject(&span.text);
                }
                span
            })
            .collect();
        // A styled run produced by wrapping existing words (such as a ribbon font choice)
        // remains the typing style. Resume the donor only after completing markup by appending.
        let closed_at_end = prefix == old_chars.len() && fragment.last().is_some_and(|span| !plain(span));
        let mut spans = take_spans(&self.spans, 0..run_start);
        let mut literal = self.literal[..run_start.min(self.literal.len())].to_vec();
        for span in fragment {
            // Whether the parser gave this run marks of its own, decided before the donor's
            // style is inherited: inherited formatting does not finish pending syntax.
            let finished = !plain(&span);
            if span.image.is_some() {
                let mut span = span;
                inherit(&mut span, donor.as_ref());
                literal.push(true);
                spans.push(span);
                continue;
            }
            let mut pending = span.clone();
            inherit(&mut pending, donor.as_ref());
            let mut buf = String::new();
            let mut flags: Vec<bool> = Vec::new();
            let flush = |buf: &mut String, flags: &mut Vec<bool>, spans: &mut Vec<Span>, literal: &mut Vec<bool>| {
                if buf.is_empty() {
                    return;
                }
                spans.push(Span { text: std::mem::take(buf), ..pending.clone() });
                literal.append(flags);
            };
            for c in span.text.chars() {
                if let Some((_, original, kept)) = restore.iter().find(|(m, _, _)| *m == c) {
                    if *original == INLINE_IMAGE_CHAR {
                        flush(&mut buf, &mut flags, &mut spans, &mut literal);
                        match image_pool.get(image_at) {
                            Some(image) => {
                                image_at += 1;
                                spans.push(image.clone());
                                literal.push(true);
                            }
                            None => {
                                buf.push(*original);
                                flags.push(true);
                            }
                        }
                    } else {
                        buf.push(*original);
                        // A stored character stays literal; one protected only because its
                        // mark was still being typed finishes with the run around it.
                        flags.push(*kept || finished);
                    }
                } else if c == INLINE_IMAGE_CHAR {
                    flush(&mut buf, &mut flags, &mut spans, &mut literal);
                    match image_pool.get(image_at) {
                        Some(image) => {
                            image_at += 1;
                            spans.push(image.clone());
                            literal.push(true);
                        }
                        None => {
                            buf.push(c);
                            flags.push(true);
                        }
                    }
                } else {
                    buf.push(c);
                    flags.push(finished);
                }
            }
            flush(&mut buf, &mut flags, &mut spans, &mut literal);
        }
        spans.extend(take_spans(&self.spans, run_end..usize::MAX));
        literal.extend_from_slice(&self.literal[run_end.min(self.literal.len())..]);
        self.adopt_with_literal(spans, literal);
        if closed_at_end {
            self.trailing_style = Some(Span { text: String::new(), ..donor.unwrap_or_default() });
        }
        if let Some(run) = emptied {
            self.take_typing_style(&run);
            // An empty run keeps that format in the line once the caret has left it, the default one too:
            // the line would go on in the format of the line above. It is never written to the page's
            // file (see `boxes::write`).
            self.spans = self.trailing_style.iter().cloned().collect();
        }
        self.spans.clone()
    }

    /// [`adopt`], keeping the per-character literal flags the edit computed.
    fn adopt_with_literal(&mut self, spans: Vec<Span>, mut literal: Vec<bool>) {
        self.spans = merge(spans);
        self.text = visible_text(&self.spans);
        if literal.len() != self.text.chars().count() {
            literal = vec![true; self.text.chars().count()];
        }
        self.literal = literal;
        self.trailing_style = None;
    }

    /// The serialized-source entry point kept for callers that still hand over `block_text`:
    /// tags, direction marks and block-kind changes arrive as serialized text. Literal
    /// punctuation lines up with the mask the spans' own serialization reports.
    pub(super) fn parse_source(&self, text: &str) -> Vec<Span> {
        let source = spans_to_editor(&self.spans);
        let (source_chars, text_chars): (Vec<char>, Vec<char>) = (source.chars().collect(), text.chars().collect());
        let prefix = source_chars.iter().zip(&text_chars).take_while(|(a, b)| a == b).count();
        let suffix = source_chars[prefix..].iter().rev().zip(text_chars[prefix..].iter().rev()).take_while(|(a, b)| a == b).count();
        let (_, mask) = editable_spans(&self.spans);
        let mut literal = vec![false; text_chars.len()];
        let n = prefix.min(mask.len());
        literal[..n].copy_from_slice(&mask[..n]);
        let tail_start = text_chars.len() - suffix;
        let source_tail = source_chars.len() - suffix;
        for i in 0..suffix {
            if let Some(m) = mask.get(source_tail + i) {
                literal[tail_start + i] = *m;
            }
        }
        let mut markers =
            ('\u{e000}'..='\u{f8ff}').chain('\u{f0000}'..='\u{ffffd}').chain('\u{100000}'..='\u{10fffd}').filter(|c| !text.contains(*c));
        let mut projected = String::new();
        let mut restore = Vec::new();
        for (i, c) in text_chars.iter().enumerate() {
            if literal.get(i).copied().unwrap_or(false) {
                let marker = markers.next().unwrap_or(*c);
                projected.push(marker);
                restore.push((marker, *c));
            } else {
                projected.push(*c);
            }
        }
        let mut spans = parse_inline(&projected);
        if !restore.is_empty() {
            for span in &mut spans {
                span.text = span.text.chars().map(|c| restore.iter().find(|(m, _)| *m == c).map_or(c, |(_, original)| *original)).collect();
            }
        }
        spans
    }

    pub(super) fn slice(&self, range: Range<usize>) -> Self {
        let spans = take_spans(&self.spans, range.clone());
        let text = visible_text(&spans);
        let literal = self.literal.get(range.start..range.end).map(<[bool]>::to_vec).unwrap_or_else(|| vec![true; text.chars().count()]);
        Self { spans, text, literal, trailing_style: None, caret: self.caret, head: self.head.clone() }
    }

    pub(super) fn join(&mut self, other: Self) {
        self.spans.extend(other.spans);
        self.spans = merge(std::mem::take(&mut self.spans));
        self.text = visible_text(&self.spans);
        self.literal.extend(other.literal);
        self.trailing_style = None;
        if self.literal.len() != self.text.chars().count() {
            self.literal = vec![true; self.text.chars().count()];
        }
    }

    /// [`format_span_range`] on the visible selection: the words change marks, the text the
    /// caret edits does not.
    pub(super) fn format(&mut self, _text: &str, selection: (usize, usize), format: InlineFormat) -> Option<(String, (usize, usize))> {
        let mut spans = self.spans.clone();
        if !format_span_range(&mut spans, selection.0.min(selection.1)..selection.0.max(selection.1), format) {
            return Some((self.text.clone(), selection));
        }
        self.spans = merge(spans);
        self.text = visible_text(&self.spans);
        self.trailing_style = None;
        self.keep_as_words(selection);
        Some((self.text.clone(), selection))
    }

    /// [`paint_span_range`] on the visible selection.
    pub(super) fn paint(&mut self, _text: &str, selection: (usize, usize), style: &Span) -> Option<(String, (usize, usize))> {
        let mut spans = self.spans.clone();
        if !paint_span_range(&mut spans, selection.0.min(selection.1)..selection.0.max(selection.1), style) {
            return Some((self.text.clone(), selection));
        }
        self.spans = merge(spans);
        self.text = visible_text(&self.spans);
        self.trailing_style = None;
        self.keep_as_words(selection);
        Some((self.text.clone(), selection))
    }

    /// Marks the visible characters of `selection` as stored words. Formatting chosen for words
    /// that were just typed is stored formatting: left unmarked, the next edit on the line would
    /// read them again as typed Markdown, which has no marks of its own (issue #1311).
    /// Characters outside the selection stay available for normal Markdown typing.
    fn keep_as_words(&mut self, selection: (usize, usize)) {
        let len = self.literal.len();
        let (a, b) = (selection.0.min(selection.1).min(len), selection.0.max(selection.1).min(len));
        self.literal[a..b].fill(true);
    }

    /// The formatting at the caret or of its selection, read off the spans directly.
    pub(super) fn style(&self, _text: &str, selection: (usize, usize)) -> Option<Span> {
        let (lo, hi) = (selection.0.min(selection.1), selection.0.max(selection.1));
        let len = self.text.chars().count();
        if hi > len {
            return None;
        }
        let at = if lo == hi { lo.saturating_sub(1).min(len.saturating_sub(1)) } else { lo };
        let mut pos = 0usize;
        for span in &self.spans {
            let len = visible_len(span);
            if at < pos + len {
                if span.image.is_some() || span.math {
                    return None;
                }
                return Some(Span { text: String::new(), link: None, image: None, math: false, ..span.clone() });
            }
            pos += len;
        }
        self.spans.last().and_then(|span| {
            (!span.text.is_empty() && span.image.is_none() && !span.math).then(|| Span {
                text: String::new(),
                link: None,
                image: None,
                math: false,
                ..span.clone()
            })
        })
    }

    pub(super) fn fonts(&self, _text: &str, selection: (usize, usize)) -> Option<FontSelection> {
        let (lo, hi) = (selection.0.min(selection.1), selection.0.max(selection.1));
        let len = self.text.chars().count();
        if hi > len {
            return None;
        }
        let spans = if lo == hi {
            let at = lo.saturating_sub(1).min(len.saturating_sub(1));
            let mut pos = 0usize;
            self.spans
                .iter()
                .find(|span| {
                    let l = visible_len(span);
                    let hit = at < pos + l;
                    pos += l;
                    hit
                })
                .cloned()
                .into_iter()
                .collect::<Vec<_>>()
        } else {
            take_spans(&self.spans, lo..hi)
        };
        // An empty line shows what its first letter will be.
        if let Some(style) = self.empty_line_style() {
            return Some(FontSelection::from_spans(&[Span { text: "x".into(), ..style.clone() }]));
        }
        let spans: Vec<Span> = spans.into_iter().filter(|s| !s.text.is_empty() && s.image.is_none()).collect();
        (!spans.is_empty()).then(|| FontSelection::from_spans(&spans))
    }

    /// Where each visible character is in `block_text`, in characters: a picture's whole markup, or
    /// the one character of a word. An empty run is not in `block_text`, so it has no place here.
    fn places(&self) -> Vec<Range<usize>> {
        let spans: Vec<Span> = self.spans.iter().filter(|span| !super::is_empty_run(span)).cloned().collect();
        let source: Vec<char> = spans_to_editor(&spans).chars().collect();
        let mut places = Vec::with_capacity(self.text.len());
        let mut at = 0usize;
        for span in spans {
            // Neighbours share the marks for bold, italic and strikethrough, so those belong to no run.
            // What is left of each run is in the line as it is, with marks put in here and there.
            let own = Span { bold: false, italic: false, strike: false, ..span };
            let words = visible_len(&own);
            let (piece, open) = written(&own);
            let mut first = None;
            for (i, c) in piece.iter().enumerate() {
                while source.get(at).is_some_and(|s| s != c) {
                    at += 1;
                }
                if own.image.is_some() {
                    first.get_or_insert(at);
                } else if (open..open + words).contains(&i) {
                    places.push(at..at + 1);
                }
                at += 1;
            }
            if let Some(first) = first {
                places.push(first..at);
            }
        }
        places
    }

    /// The visible character position of a serialized-source character position, for the
    /// across-block selection that still counts bytes of `block_text`.
    pub(super) fn visible_pos_of_source(&self, source_pos: usize) -> usize {
        self.places().partition_point(|place| place.start < source_pos)
    }

    /// The serialized-source character position of a visible character position.
    pub(super) fn source_pos_of_visible(&self, visible_pos: usize) -> usize {
        let places = self.places();
        match visible_pos.min(places.len()).checked_sub(1) {
            Some(before) => places[before].end,
            None => places.first().map_or(0, |place| place.start),
        }
    }

    /// The spans covering a visible range, for the clipboard.
    pub(super) fn selected(&mut self, _text: &str, range: Range<usize>) -> Option<Vec<Span>> {
        let spans = take_spans(&self.spans, range);
        (!spans.is_empty()).then_some(spans)
    }

    /// Write the spans back into a block without reparsing: the text already is the
    /// canonical visible projection, so the formatting `format`/`paint` applied is kept
    /// exactly, and the tag marker goes back on the front for the caret's view.
    fn commit(&mut self, block: &mut Block) {
        // In the caret's view the tag marker, and any direction mark in front of it, goes
        // back on the front: on the spans of words, and on the source of code, an equation or
        // a picture's description. It is the head the view left out while the line still
        // reads as the view last left it, and the line's own head otherwise.
        let head = if self.caret {
            let line = block_text(block);
            let head = match &self.head {
                Some((head, seen)) if *seen == line => head.clone(),
                _ => tag_head(&line),
            };
            spaced(head, &self.text)
        } else {
            String::new()
        };
        let source = format!("{head}{}", self.text);
        let mut spans = self.spans.clone();
        if !head.is_empty() {
            spans.insert(0, Span { text: head.clone(), ..Default::default() });
        }
        let spans = merge(spans);
        match block {
            Block::Heading { spans: value, .. } | Block::Paragraph(value, _) | Block::Quote(value, _) | Block::Item { spans: value, .. } => {
                *value = spans
            }
            Block::Code { text: value, .. } | Block::MathBlock(value, _) => *value = source,
            Block::Image { alt, .. } | Block::Drawing { alt, .. } => *alt = source,
            Block::Table { .. } | Block::Rule(_) => {}
        }
        if self.caret {
            self.head = Some((head, block_text(block)));
        }
    }

    /// Replace the visible characters `range` with `text` parsed as inline markup, keeping
    /// the spans and literal marks on both sides. For dialog edits (links, video) whose
    /// replacement may carry markup the caret's text cannot show — and whose visible words
    /// may be identical to what was there, which a text diff could never tell apart.
    pub(super) fn replace(&mut self, range: Range<usize>, text: &str) {
        let len = self.text.chars().count();
        let (a, b) = (range.start.min(range.end).min(len), range.start.max(range.end).min(len));
        // The span the replacement lands in lends its style, the way typing inherits it.
        let mut at = 0usize;
        let mut donor = None;
        for (index, span) in self.spans.iter().enumerate() {
            let l = visible_len(span);
            if a < at + l || (a == at + l && index + 1 == self.spans.len()) {
                donor = Some(span.clone());
                break;
            }
            at += l;
        }
        let mut spans = take_spans(&self.spans, 0..a);
        let mut literal = self.literal[..a.min(self.literal.len())].to_vec();
        for mut span in parse_inline(text) {
            if span.image.is_some() {
                literal.push(true);
                spans.push(span);
                continue;
            }
            let finished = !plain(&span);
            // The replacement's own markup decides the link: plain words must be able to
            // take a link off, which inheriting the donor's address would prevent.
            let link = span.link.clone();
            inherit(&mut span, donor.as_ref());
            span.link = link;
            literal.extend(std::iter::repeat_n(finished, span.text.chars().count()));
            spans.push(span);
        }
        spans.extend(take_spans(&self.spans, b..usize::MAX));
        literal.extend_from_slice(&self.literal[b.min(self.literal.len())..]);
        self.adopt_with_literal(spans, literal);
    }

    /// Sets the link on the visible characters `range`, or takes it off with `None`, and keeps
    /// every other mark the words carry: linking `**Bold** plain` leaves `plain` unbolded
    /// (#802). Pictures keep their own link. The words themselves do not change.
    pub(super) fn set_link(&mut self, range: Range<usize>, link: Option<&str>) {
        let len = self.text.chars().count();
        let (a, b) = (range.start.min(range.end).min(len), range.start.max(range.end).min(len));
        let mut spans = take_spans(&self.spans, 0..a);
        for mut span in take_spans(&self.spans, a..b) {
            if span.image.is_none() {
                span.link = link.map(str::to_owned);
            }
            spans.push(span);
        }
        spans.extend(take_spans(&self.spans, b..usize::MAX));
        // A committed link is stored formatting, even when its words were just typed.
        // Leave characters outside the link available for normal Markdown typing.
        let mut literal = self.literal.clone();
        if link.is_some() {
            literal[a..b].fill(true);
        }
        self.adopt_with_literal(spans, literal);
    }

    /// Puts `text` in place of the visible characters `range`, as plain words with the style
    /// and link of the first character replaced (issue #276): a word corrected in a bold link
    /// is still bold and still the link. `text` is words, not markup, so a `*` in it stays one.
    pub(super) fn replace_keeping(&mut self, range: Range<usize>, text: &str) {
        let len = self.text.chars().count();
        let (a, b) = (range.start.min(range.end).min(len), range.start.max(range.end).min(len));
        let mut spans = take_spans(&self.spans, 0..a);
        let mut literal = self.literal[..a.min(self.literal.len())].to_vec();
        let style = take_spans(&self.spans, a..b.max(a + 1)).into_iter().find(|s| s.image.is_none()).unwrap_or_default();
        if !text.is_empty() {
            spans.push(Span { text: text.to_string(), ..style });
            literal.extend(std::iter::repeat_n(true, text.chars().count()));
        }
        spans.extend(take_spans(&self.spans, b..usize::MAX));
        literal.extend_from_slice(&self.literal[b.min(self.literal.len())..]);
        self.adopt_with_literal(spans, literal);
    }

    pub(super) fn write(&mut self, block: &mut Block, text: &str) {
        if text == self.text {
            self.commit(block);
            return;
        }
        if self.caret {
            if spans_of(block).is_none() {
                // Code, an equation or a picture's description is source, not words with
                // marks: it is stored as typed, Markdown and all, and the caret keeps it as
                // typed too; `commit` puts the line's tag marker back on the front.
                let spans = if text.is_empty() { Vec::new() } else { vec![Span { text: text.to_owned(), ..Default::default() }] };
                *self = Self { caret: true, head: self.head.take(), ..Self::from_spans(&spans) };
                self.commit(block);
                return;
            }
            // The caret's view never holds the tag marker. Fold the edit into that view and
            // let `commit` put the block's marker back on the front.
            self.parse(text);
            self.commit(block);
            return;
        }
        // The tag is not part of the visible text; it goes back on before parsing so it
        // lands in the words exactly where the block already carries it.
        let tag = Tag::split(&block_text(block)).0;
        let text = match tag {
            Some(tag) => format!("{}{text}", tag.marker()),
            None => text.to_owned(),
        };
        let spans = self.parse(&text);
        match block {
            Block::Heading { spans: value, .. } | Block::Paragraph(value, _) | Block::Quote(value, _) | Block::Item { spans: value, .. } => {
                *value = spans
            }
            Block::Code { text: value, .. } | Block::MathBlock(value, _) => *value = text.to_owned(),
            Block::Image { alt, .. } | Block::Drawing { alt, .. } => *alt = text.to_owned(),
            Block::Table { .. } | Block::Rule(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizing_adjacent_formulas_to_one_size_keeps_both_formulas() {
        let spans = vec![
            Span { text: "\\alpha".into(), math: true, font_size: Some(18), ..Default::default() },
            Span { text: "x".into(), math: true, font_size: Some(22), ..Default::default() },
        ];
        let mut edit = InlineEdit::from_spans(&spans);
        let len = edit.text.chars().count();
        edit.format("", (0, len), InlineFormat::Size(22));
        let maths: Vec<(&str, Option<u8>)> = edit.spans.iter().filter(|s| s.math).map(|s| (s.text.as_str(), s.font_size)).collect();
        assert_eq!(maths, [("\\alpha", Some(22)), ("x", Some(22))]);
    }
}
