//! Reads plain text from the clipboard as Markdown when it is written in Markdown.
//!
//! The copy buttons of chat assistants, and many editors, put Markdown on the clipboard as
//! plain text, with no HTML flavour beside it. Read one paragraph a line, it came in with its
//! marks showing: `# Plan`, `- milk`, a code fence. Here such text is recognised by its block
//! structure and handed to the page's own reader, [`crate::markdown::parse`], so headings,
//! lists, quotes, code blocks and tables arrive as they were meant.
//!
//! The test is cautious. Lines with no block marks stay lines. A table copied from a
//! spreadsheet, with tabs between or after its cells, is never read as Markdown. A line that
//! only starts with `# `, such as a shell prompt or a code comment, is not proof of Markdown
//! unless a blank line follows it, as one does in written Markdown. Once other marks show the
//! text is Markdown, it is read as Markdown, so `## Summary` over a list is a heading. A Python
//! prompt keeps its `>>>`. Paste > Keep text only still pastes the text as it is.
//!
//! To-do lines written as `[ ] words` are not Markdown. Among plain lines they are read by
//! [`to_do_lines`], which leaves every other line as it is.

use crate::markdown::{Block, backtick_run, is_table_separator, list_marker, parse_inline};

/// The text, ready for [`crate::markdown::parse`], when `text` is written in Markdown. `None`
/// for any other text.
pub fn markdown(text: &str) -> Option<String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    // Trailing blank lines say nothing: a blank line after a heading counts only when more
    // text follows it. The last row itself is kept whole, since a tab at its end is a cell
    // boundary.
    let mut lines: Vec<&str> = text.split('\n').collect();
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    let mut found = false;
    let mut fence: Option<usize> = None;
    let mut maths = false;
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim();
        // Inside a code block anything goes, tabs included. A block counts once it closes.
        if let Some(open) = fence {
            if closes_fence(t, open) {
                fence = None;
                found = true;
            }
            continue;
        }
        if maths {
            if t == "$$" {
                maths = false;
                found = true;
            }
            continue;
        }
        let run = backtick_run(t);
        if run >= 3 {
            fence = Some(run);
            continue;
        }
        if t == "$$" {
            maths = true;
            continue;
        }
        // A tab after the first word is a cell boundary, a trailing one included: rows copied
        // from a spreadsheet or a table. Tabs before the first word only indent.
        if line.trim_start().contains('\t') {
            return None;
        }
        let next_is_blank = lines.get(i + 1).is_some_and(|n| n.trim().is_empty());
        if list_marker(line).is_some()
            || t == ">"
            || t.starts_with("> ")
            || (is_heading(t) && next_is_blank)
            || (t.contains('|') && lines.get(i + 1).is_some_and(|n| is_table_separator(n)))
        {
            found = true;
        }
    }
    found.then(|| prepare(&lines))
}

/// A to-do line with no list marker: whether it is done, and its words. NoteCraft's plain-text
/// copy writes `[ ] words`, and other programs write the ballot box characters.
fn task_line(t: &str) -> Option<(bool, &str)> {
    const BOXES: [(&str, bool); 6] = [("[ ]", false), ("[x]", true), ("[X]", true), ("\u{2610}", false), ("\u{2611}", true), ("\u{2612}", true)];
    BOXES.iter().find_map(|&(mark, done)| {
        let rest = t.strip_prefix(mark)?;
        if rest.is_empty() { Some((done, rest)) } else { rest.strip_prefix(' ').map(|words| (done, words)) }
    })
}

/// Plain text whose only mark is the to-do box: one block a line, as it was written. Read as
/// Markdown, neighbouring lines would join and a `#` comment would become a heading. `None`
/// when no line starts with a box, or a line has a tab between its words.
pub fn to_do_lines(text: &str) -> Option<Vec<Block>> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut levels: Vec<usize> = Vec::new();
    let mut found = false;
    let mut out: Vec<Block> = Vec::new();
    for line in text.trim_end_matches('\n').split('\n') {
        if line.trim_start().contains('\t') {
            return None;
        }
        out.push(match task_line(line.trim()) {
            Some((done, words)) => {
                found = true;
                let depth = list_level(&mut levels, indent_width(line));
                let spans = parse_inline(words);
                Block::Item { ordered: false, number: 0, task: Some(done), depth, spans, emoji: Vec::new(), style: None }
            }
            None => {
                if !line.trim().is_empty() && indent_width(line) == 0 {
                    levels.clear();
                }
                Block::Paragraph(parse_inline(line.trim_matches('\t')), Vec::new())
            }
        });
    }
    found.then_some(out)
}

/// The level of a list line indented `indent` columns, given the indents of the open levels.
fn list_level(levels: &mut Vec<usize>, indent: usize) -> usize {
    while levels.last().is_some_and(|&top| indent < top) {
        levels.pop();
    }
    if levels.last().is_none_or(|&top| indent > top) {
        levels.push(indent);
    }
    levels.len().saturating_sub(1)
}

/// True for an ATX heading: one to six `#`, a space, then words.
fn is_heading(t: &str) -> bool {
    let level = t.chars().take_while(|&c| c == '#').count();
    let rest = t.get(level..).unwrap_or("");
    (1..=6).contains(&level) && rest.starts_with(' ') && !rest.trim().is_empty()
}

/// True when `t`, a trimmed line, closes a fence opened with `open` backticks.
fn closes_fence(t: &str, open: usize) -> bool {
    let run = backtick_run(t);
    run >= open && t.get(run..).is_some_and(str::is_empty)
}

/// How wide the indent of `line` is, a tab reaching the next multiple of four.
fn indent_width(line: &str) -> usize {
    let mut width = 0;
    for c in line.chars() {
        match c {
            ' ' => width += 1,
            '\t' => width += 4 - width % 4,
            _ => break,
        }
    }
    width
}

/// Removes up to `width` columns of indent from the start of `line`.
fn dedent(line: &str, width: usize) -> String {
    let content = line.trim_start_matches([' ', '\t']);
    let indent = &line[..line.len() - content.len()];
    if width == 0 {
        return line.to_owned();
    }
    // Rebase tab stops when the removed prefix is not a multiple of four. A tab
    // that crossed the removed prefix still contributes its remaining columns.
    if indent.contains('\t') && !width.is_multiple_of(4) {
        return format!("{}{}", " ".repeat(indent_width(indent).saturating_sub(width)), content);
    }
    let mut taken = 0;
    let mut at = 0;
    for (i, c) in indent.char_indices() {
        let step = if c == '\t' { 4 - taken % 4 } else { 1 };
        if taken + step > width {
            break;
        }
        taken += step;
        at = i + c.len_utf8();
    }
    line[at..].to_owned()
}

/// The lines again, ready for the page reader. Each list item is indented two spaces a level,
/// which is the indent the reader counts: pasted Markdown nests by any indent, three spaces
/// under a numbered item, four spaces, or a tab. A code block opened inside a list item loses
/// the item's indent, so its code starts at the margin. A Python prompt keeps its `>>>` rather
/// than becoming a quote. Code and maths blocks end where [`markdown`] found them to end.
fn prepare(lines: &[&str]) -> String {
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    // The indent of each open list level, outermost first.
    let mut levels: Vec<usize> = Vec::new();
    // The backticks and the indent of the open fence.
    let mut fence: Option<(usize, usize)> = None;
    let mut maths = false;
    for line in lines {
        let t = line.trim();
        if let Some((open, indent)) = fence {
            if closes_fence(t, open) {
                fence = None;
                out.push(t.to_string());
            } else {
                out.push(dedent(line, indent));
            }
            continue;
        }
        // Inside a maths block nothing is a fence or a list.
        if maths {
            maths = t != "$$";
            out.push((*line).to_string());
            continue;
        }
        let run = backtick_run(t);
        if run >= 3 {
            fence = Some((run, indent_width(line)));
            out.push(t.to_string());
            continue;
        }
        if t == "$$" {
            maths = true;
            out.push((*line).to_string());
            continue;
        }
        let task = task_line(t);
        if task.is_some() || list_marker(line).is_some() {
            let pad = "  ".repeat(list_level(&mut levels, indent_width(line)));
            out.push(match task {
                Some((done, words)) => format!("{pad}- [{}] {words}", if done { 'x' } else { ' ' }),
                None => format!("{pad}{}", line.trim_start()),
            });
            continue;
        }
        // Words at the margin end the list; the next list starts again at the top.
        if !t.is_empty() && indent_width(line) == 0 {
            levels.clear();
        }
        // The reader would take `>>> x` for a quote of `x`. The backslash keeps it text.
        if t.starts_with(">>>") {
            out.push(format!("\\{}", line.trim_start()));
            continue;
        }
        out.push((*line).to_string());
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::parse;

    fn blocks(text: &str) -> Vec<Block> {
        parse(&markdown(text).unwrap_or_default())
    }

    fn depths(blocks: &[Block]) -> Vec<usize> {
        blocks
            .iter()
            .filter_map(|b| match b {
                Block::Item { depth, .. } => Some(*depth),
                _ => None,
            })
            .collect()
    }

    /// What the copy button of a chat assistant puts on the clipboard.
    const ANSWER: &str = "## Summary

OneNote does **not** read Markdown.

1. **Native support**: none
   - Windows
   - Mac
2. Workarounds

```bash
cargo run --release -p notecraft
```

| App | Markdown |
|---|---|
| OneNote | No |
| NoteCraft | Yes |

> Keep text only still pastes the text as it is.
";

    #[test]
    fn an_answer_copied_from_a_chat_assistant_is_read_as_markdown() {
        let got = blocks(ANSWER);
        assert!(matches!(got.first(), Some(Block::Heading { level: 2, .. })), "a heading first: {got:?}");
        assert!(matches!(got.get(1), Some(Block::Paragraph(spans, _)) if spans.iter().any(|s| s.bold && s.text == "not")));
        let items: Vec<(bool, usize)> = got
            .iter()
            .filter_map(|b| match b {
                Block::Item { ordered, depth, .. } => Some((*ordered, *depth)),
                _ => None,
            })
            .collect();
        assert_eq!(items, vec![(true, 0), (false, 1), (false, 1), (true, 0)], "the list keeps its levels: {got:?}");
        assert!(got.iter().any(|b| matches!(b, Block::Code { lang, text, .. } if lang == "bash" && text == "cargo run --release -p notecraft")));
        assert!(got.iter().any(|b| matches!(b, Block::Table { head, rows, .. } if head.len() == 2 && rows.len() == 2)));
        assert!(matches!(got.last(), Some(Block::Quote(..))), "and the quote last: {got:?}");
    }

    #[test]
    fn windows_line_endings_read_the_same() {
        assert_eq!(blocks(&ANSWER.replace('\n', "\r\n")), blocks(ANSWER));
    }

    #[test]
    fn lines_with_no_block_marks_are_not_markdown() {
        assert_eq!(markdown("first line\nsecond line"), None);
        assert_eq!(markdown("Meet at #3 at 5\nBring 2 * 3 chairs\n"), None);
        assert_eq!(markdown("a **bold** word\nand a [link](https://example.org)"), None, "inline marks alone are read already");
        assert_eq!(markdown(""), None);
    }

    #[test]
    fn shell_prompts_and_code_comments_are_not_headings() {
        assert_eq!(markdown("# apt update\n# apt install -y git\n"), None);
        assert_eq!(markdown("# compute it\nx = 1\n# show it\nprint(x)\n"), None);
    }

    #[test]
    fn a_heading_followed_by_a_blank_line_is_markdown() {
        let got = blocks("# Plan\n\nShip it on Friday.\n");
        assert!(matches!(got.as_slice(), [Block::Heading { level: 1, .. }, Block::Paragraph(..)]), "{got:?}");
    }

    /// The blank line is only proof that the text is Markdown. Once it is, a heading right over
    /// a list, as chat assistants often write one, is a heading.
    #[test]
    fn once_the_text_is_markdown_a_heading_needs_no_blank_line() {
        let got = blocks("## Summary\n- one\n- two\n");
        assert!(matches!(got.as_slice(), [Block::Heading { level: 2, .. }, Block::Item { .. }, Block::Item { .. }]), "{got:?}");
    }

    #[test]
    fn a_list_or_a_quote_alone_is_markdown() {
        let got = blocks("Buy:\n- milk\n- eggs\n");
        assert!(matches!(got.as_slice(), [Block::Paragraph(..), Block::Item { .. }, Block::Item { .. }]), "{got:?}");
        let got = blocks("> quoted\n> and more\n");
        assert!(matches!(got.as_slice(), [Block::Quote(..)]), "{got:?}");
        let got = blocks("- [ ] write it\n- [x] test it\n");
        assert!(matches!(got.as_slice(), [Block::Item { task: Some(false), .. }, Block::Item { task: Some(true), .. }]), "{got:?}");
    }

    /// Issue #1107: what NoteCraft's own plain-text copy writes, and the boxes of other programs.
    #[test]
    fn to_do_lines_without_a_list_marker_are_to_dos() {
        let text = "Shopping list\nfor Saturday\n# not a heading\n[ ] pear\n  [x] apple\n\u{2611} plum\n[ ]\nask Anna\nbefore noon";
        // Boxes alone do not make the text Markdown, so plain lines neither join nor change.
        assert_eq!(markdown(text), None);
        let got = to_do_lines(text).unwrap_or_default();
        assert_eq!(
            crate::render::blocks_to_text(&got),
            "Shopping list\nfor Saturday\n# not a heading\n[ ] pear\n  [x] apple\n[x] plum\n[ ] \nask Anna\nbefore noon"
        );
        assert_eq!(got.iter().filter(|b| matches!(b, Block::Item { task: Some(_), .. })).count(), 4, "{got:?}");
        // In text that is Markdown, a box line is a to-do too.
        assert!(matches!(blocks("- a\n[x] b").as_slice(), [Block::Item { task: None, .. }, Block::Item { task: Some(true), .. }]));
    }

    #[test]
    fn a_python_prompt_is_not_a_quote() {
        assert_eq!(markdown(">>> x = 1\n>>> x\n1\n"), None);
    }

    /// Review of #1032: Markdown found elsewhere in the text must not turn a prompt into a quote
    /// and drop its `>>>`.
    #[test]
    fn a_python_prompt_inside_markdown_keeps_its_marks() {
        let got = blocks("- note\n\n>>> x = 1\n");
        assert!(!got.iter().any(|b| matches!(b, Block::Quote(..))), "no quote: {got:?}");
        assert!(
            got.iter().any(|b| matches!(b, Block::Paragraph(spans, _) if spans.iter().map(|s| s.text.as_str()).collect::<String>() == ">>> x = 1")),
            "the prompt as it was typed: {got:?}"
        );
        assert!(matches!(blocks("> quoted\n> more\n").as_slice(), [Block::Quote(..)]), "a quote is still a quote");
    }

    #[test]
    fn rows_copied_from_a_spreadsheet_are_never_markdown() {
        assert_eq!(markdown("- item\t5\n- other\t6\n"), None);
        assert_eq!(markdown("Name\tQty\n# one\t1\n\n"), None);
        // Review of #1032: a tab at the end of a row is a cell boundary too. Two sparse columns
        // stay a table, as they were before Markdown was read.
        assert_eq!(markdown("- a\t\n\t- b\n"), None);
        assert_eq!(markdown("- a\t\n- b\t\n"), None);
        assert_eq!(markdown("- a\n\t- b\t\n"), None, "the last row keeps its trailing tab");
    }

    #[test]
    fn tabs_inside_a_code_fence_are_kept() {
        let got = blocks("Run this:\n\n```go\nfunc main() {\n\tfmt.Println(1)\n}\n```\n");
        assert!(
            got.iter().any(|b| matches!(b, Block::Code { lang, text, .. } if lang == "go" && text == "func main() {\n\tfmt.Println(1)\n}")),
            "{got:?}"
        );
    }

    #[test]
    fn a_list_nests_by_whatever_indent_it_uses() {
        assert_eq!(depths(&blocks("- a\n    - b\n        - c\n    - d\n- e\n")), vec![0, 1, 2, 1, 0], "four spaces a level");
        assert_eq!(depths(&blocks("1. a\n   - b\n2. c\n")), vec![0, 1, 0], "three spaces under a number");
        assert_eq!(depths(&blocks("- a\n\t- b\n\t\t- c\n")), vec![0, 1, 2], "a tab a level");
        assert_eq!(depths(&blocks("- a\n  - b\n")), vec![0, 1], "two spaces, as a page writes it");
    }

    /// Review of #1032: both passes agree on where a maths block ends, so backticks inside one
    /// do not open a code fence that hides the list after it.
    #[test]
    fn backticks_inside_a_maths_block_do_not_open_a_fence() {
        let got = blocks("$$\n```\n$$\n- a\n    - b\n");
        assert!(matches!(got.first(), Some(Block::MathBlock(..))), "{got:?}");
        assert_eq!(depths(&got), vec![0, 1], "the list after it keeps its levels: {got:?}");
    }

    #[test]
    fn a_paragraph_at_the_margin_ends_the_list() {
        assert_eq!(depths(&blocks("- a\n    - b\n\nWords.\n\n    - c\n")), vec![0, 1, 0], "the next list starts again at the top");
    }

    #[test]
    fn a_code_fence_inside_a_list_item_drops_the_item_indent() {
        let got = blocks("1. Run it:\n   ```sh\n   ls -la\n     indented\n   ```\n2. Done\n");
        assert!(got.iter().any(|b| matches!(b, Block::Code { lang, text, .. } if lang == "sh" && text == "ls -la\n  indented")), "{got:?}");
        assert_eq!(depths(&got), vec![0, 0]);
    }

    #[test]
    fn a_fence_inside_a_list_rebases_code_tab_stops() {
        let got = blocks("1. Run it:\n   ```sh\n\tfirst\n   \t\tsecond\n   ```\n2. Done\n");
        assert!(got.iter().any(|b| matches!(b, Block::Code { text, .. } if text == " first\n     second")), "{got:?}");
    }

    #[test]
    fn a_fence_with_no_end_still_counts_when_other_marks_are_there() {
        let got = blocks("- one\n\n```\nlast words");
        assert!(matches!(got.last(), Some(Block::Code { text, .. }) if text == "last words"), "{got:?}");
        assert_eq!(markdown("```\nonly an open fence"), None, "a fence that never closes is not proof by itself");
    }
}
