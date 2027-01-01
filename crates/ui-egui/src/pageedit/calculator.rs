//! The inline calculator in the page (issue #1077): `2+3=` and then a space or Enter gives
//! `2+3=5`, as OneNote does.
//!
//! It works in two frames, so the history holds what was typed before the answer goes in:
//!
//! 1. Before the page sees this frame's keys, [`ahead`] looks at what is about to happen. When
//!    the first key is a space or a plain Enter, the caret is at the end of a normal paragraph
//!    or of a table cell, and the words before it end in a sum and `=`, it returns a [`Pending`]
//!    answer. The key
//!    then goes to the page as usual, and the page notes the typed line in the history.
//! 2. On the next frame, [`put`] writes the answer just after the `=`, if the line still reads
//!    exactly as the key left it. The window notes that as a step of its own, so one Undo
//!    takes back the answer and keeps the expression, the space and the new line.
//!
//! In a table cell Enter starts a new line inside the cell (issue #1206), so the answer goes
//! after the `=` on the line above, in the same cell, and the caret stays below it.
//!
//! The answer is plain words: it is saved as typed, in HTML and in CMGFM alike.

use egui::{Event, Key};
use notecraft_formats::Block;

use super::{Caret, caret_text, cell_text};

/// An answer waiting for the key that asked for it to land.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Pending {
    /// The paragraph or table the sum is in.
    pub block: usize,
    /// The table cell the sum is in, as (row, column); `None` in a paragraph.
    pub cell: Option<(usize, usize)>,
    /// The line as the caret's view showed it, up to and including the `=`.
    pub line: String,
    /// What goes after the `=`.
    pub answer: String,
    /// Enter asked for it, so the caret is now on a new line below: a new paragraph, or a new
    /// line in the same cell. Otherwise a space did.
    pub enter: bool,
    /// How many blocks the page had before the key.
    pub blocks: usize,
}

/// Which key, if any, asks for an answer this frame: `Some(false)` for a space, `Some(true)`
/// for Enter with no modifier. It must be the first key that writes anything; a paste, a
/// letter, a shortcut or a click before it means no.
pub(crate) fn asking_key(events: &[Event]) -> Option<bool> {
    for event in events {
        match event {
            // A desktop sends a key's press before the character it types.
            Event::Key { key: Key::Space, .. } | Event::Key { pressed: false, .. } => continue,
            Event::Key { key: Key::Enter, pressed: true, modifiers, .. } => return modifiers.is_none().then_some(true),
            Event::Text(text) => return (text == " ").then_some(false),
            Event::Key { .. } | Event::Paste(_) | Event::Cut | Event::Copy | Event::Ime(_) | Event::PointerButton { .. } => return None,
            _ => continue,
        }
    }
    None
}

/// The answer the key about to land asks for, if the caret is at the end of a normal paragraph,
/// or of one table cell, whose words end in a sum and `=`. Not a heading, a list, a quote, code
/// or an equation, and not a block of cells dragged across.
pub(crate) fn ahead(blocks: &[Block], caret: &Caret, enter: bool) -> Option<Pending> {
    let block = blocks.get(caret.block)?;
    if !takes_answer(block, caret.cell) || caret.span.is_some() {
        return None;
    }
    let len = caret.text.chars().count();
    if caret.selection != (len, len) || !caret.text.ends_with('=') {
        return None;
    }
    // A cell can hold several lines: the sum is on the last one.
    let last = caret.text.rsplit('\n').next().unwrap_or_default();
    let answer = notecraft_math::calc::result_before(last)?;
    Some(Pending { block: caret.block, cell: caret.cell, line: caret.text.clone(), answer, enter, blocks: blocks.len() })
}

/// Whether an answer may go into `block`: a paragraph, or a cell of a table that has it.
fn takes_answer(block: &Block, cell: Option<(usize, usize)>) -> bool {
    match cell {
        None => matches!(block, Block::Paragraph(..)),
        Some(cell) => cell_text(block, cell).is_some(),
    }
}

/// Writes the answer after the `=`, when the line still reads as the key left it. Returns
/// where the caret now is in its own line, for the text field, when the answer went into the
/// caret's line; `Some(None)` when it went into the line above the caret; `None` when nothing
/// was written.
pub(crate) fn put(blocks: &mut [Block], caret: &mut Caret, pending: &Pending) -> Option<Option<usize>> {
    let at = pending.line.chars().count();
    if pending.enter && pending.cell.is_none() {
        // Enter split the line: the caret is on the new line under the sum.
        if blocks.len() != pending.blocks + 1 || caret.block != pending.block + 1 {
            return None;
        }
        let block = blocks.get_mut(pending.block)?;
        if !matches!(block, Block::Paragraph(..)) || caret_text(block) != pending.line {
            return None;
        }
        let mut line = Caret { block: pending.block, text: pending.line.clone(), selection: (at, at), ..Default::default() };
        let before = block.clone();
        line.replace_words(&before, (at, at), &pending.answer);
        line.write(block);
        return Some(None);
    }
    // A space, or Enter in a cell, which starts a new line in the same cell.
    let typed = format!("{}{}", pending.line, if pending.enter { '\n' } else { ' ' });
    let end = typed.chars().count();
    if blocks.len() != pending.blocks
        || caret.block != pending.block
        || caret.cell != pending.cell
        || caret.span.is_some()
        || caret.text != typed
        || caret.selection != (end, end)
    {
        return None;
    }
    let block = blocks.get_mut(pending.block)?;
    if !takes_answer(block, pending.cell) {
        return None;
    }
    let before = block.clone();
    caret.replace_words(&before, (at, at), &pending.answer);
    // After the space, where the writer left the caret.
    let end = caret.text.chars().count();
    caret.selection = (end, end);
    caret.place = Some(end);
    caret.write(block);
    Some(Some(end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_formats::Span;

    fn paragraph(text: &str) -> Block {
        Block::Paragraph(vec![Span { text: text.into(), ..Default::default() }], Vec::new())
    }

    fn caret_at_end(blocks: &[Block], block: usize) -> Caret {
        let text = caret_text(&blocks[block]);
        let end = text.chars().count();
        Caret { block, text, selection: (end, end), ..Default::default() }
    }

    fn key(key: Key, pressed: bool, modifiers: egui::Modifiers) -> Event {
        Event::Key { key, physical_key: None, pressed, repeat: false, modifiers }
    }

    #[test]
    fn a_space_or_a_plain_enter_asks() {
        let none = egui::Modifiers::NONE;
        assert_eq!(asking_key(&[Event::Text(" ".into())]), Some(false));
        assert_eq!(asking_key(&[key(Key::Space, true, none), Event::Text(" ".into()), key(Key::Space, false, none)]), Some(false));
        assert_eq!(asking_key(&[key(Key::Enter, true, none)]), Some(true));
        assert_eq!(asking_key(&[Event::PointerMoved(egui::pos2(1.0, 1.0)), key(Key::Enter, true, none)]), Some(true));
    }

    #[test]
    fn other_keys_and_pastes_do_not_ask() {
        let none = egui::Modifiers::NONE;
        assert_eq!(asking_key(&[]), None);
        assert_eq!(asking_key(&[Event::Text("a".into())]), None);
        assert_eq!(asking_key(&[Event::Text("  ".into())]), None);
        assert_eq!(asking_key(&[Event::Text("a".into()), Event::Text(" ".into())]), None);
        assert_eq!(asking_key(&[Event::Paste(" ".into())]), None);
        assert_eq!(asking_key(&[Event::Paste("2+3= ".into())]), None);
        assert_eq!(asking_key(&[key(Key::Enter, true, egui::Modifiers::SHIFT)]), None);
        assert_eq!(asking_key(&[key(Key::Enter, true, egui::Modifiers::COMMAND)]), None);
        assert_eq!(asking_key(&[key(Key::Backspace, true, none), Event::Text(" ".into())]), None);
    }

    #[test]
    fn a_sum_at_the_end_of_a_paragraph_has_an_answer_waiting() {
        let blocks = vec![paragraph("Lunch 12+8=")];
        let pending = ahead(&blocks, &caret_at_end(&blocks, 0), false).expect("an answer");
        assert_eq!(pending.answer, "20");
        assert_eq!(pending.line, "Lunch 12+8=");
    }

    #[test]
    fn no_answer_waits_for_plain_numbers_bad_maths_or_other_blocks() {
        for text in ["42=", "2+=", "1/0=", "2+3", "hello="] {
            let blocks = vec![paragraph(text)];
            assert_eq!(ahead(&blocks, &caret_at_end(&blocks, 0), false), None, "{text:?}");
        }
        let spans = vec![Span { text: "2+3=".into(), ..Default::default() }];
        for block in [
            Block::Heading { level: 1, spans: spans.clone(), emoji: Vec::new() },
            Block::Quote(spans.clone(), Vec::new()),
            Block::Item { ordered: false, number: 1, task: None, depth: 0, spans, emoji: Vec::new(), style: None },
            Block::Code { lang: String::new(), text: "2+3=".into(), emoji: Vec::new() },
            Block::MathBlock("2+3=".into(), Vec::new()),
        ] {
            let blocks = vec![block];
            assert_eq!(ahead(&blocks, &caret_at_end(&blocks, 0), false), None, "{:?}", blocks[0]);
        }
    }

    #[test]
    fn the_caret_must_be_at_the_end_with_nothing_picked() {
        let blocks = vec![paragraph("2+3= and more")];
        let mut caret = caret_at_end(&blocks, 0);
        caret.selection = (4, 4);
        assert_eq!(ahead(&blocks, &caret, false), None);
        let blocks = vec![paragraph("2+3=")];
        let mut caret = caret_at_end(&blocks, 0);
        caret.selection = (0, 4);
        assert_eq!(ahead(&blocks, &caret, false), None);
    }

    #[test]
    fn after_a_space_the_answer_goes_after_the_equals_and_the_caret_after_the_space() {
        let mut blocks = vec![paragraph("2+3=")];
        let pending = ahead(&blocks, &caret_at_end(&blocks, 0), false).expect("an answer");
        // The space has landed.
        blocks[0] = paragraph("2+3= ");
        let mut caret = caret_at_end(&blocks, 0);
        assert_eq!(put(&mut blocks, &mut caret, &pending), Some(Some(6)));
        assert_eq!(blocks[0], paragraph("2+3=5 "));
        assert_eq!((caret.text.as_str(), caret.selection), ("2+3=5 ", (6, 6)));
    }

    #[test]
    fn after_enter_the_answer_goes_into_the_line_above() {
        let mut blocks = vec![paragraph("Lunch 12+8=")];
        let pending = ahead(&blocks, &caret_at_end(&blocks, 0), true).expect("an answer");
        blocks.push(paragraph(""));
        let mut caret = Caret { block: 1, ..Default::default() };
        assert_eq!(put(&mut blocks, &mut caret, &pending), Some(None));
        assert_eq!(blocks, vec![paragraph("Lunch 12+8=20"), paragraph("")]);
        assert_eq!(caret.block, 1);
    }

    /// A table of one heading row and one row, with `text` in the cell under `Total`.
    fn table(text: &str) -> Block {
        let cell = |t: &str| vec![Span { text: t.into(), ..Default::default() }];
        Block::Table { head: vec![cell("Item"), cell("Total")], rows: vec![vec![cell("Lunch"), cell(text)]], emoji: Vec::new() }
    }

    fn caret_in_cell(blocks: &[Block], cell: (usize, usize)) -> Caret {
        let text = cell_text(&blocks[0], cell).expect("a cell");
        let end = text.chars().count();
        Caret { block: 0, text, selection: (end, end), cell: Some(cell), ..Default::default() }
    }

    #[test]
    fn a_sum_at_the_end_of_a_table_cell_has_an_answer_waiting() {
        let blocks = vec![table("12+8=")];
        let pending = ahead(&blocks, &caret_in_cell(&blocks, (1, 1)), false).expect("an answer");
        assert_eq!((pending.answer.as_str(), pending.cell), ("20", Some((1, 1))));
        // A cell of several lines: the sum is the last one.
        let blocks = vec![table("Lunch\n2*3=")];
        assert_eq!(ahead(&blocks, &caret_in_cell(&blocks, (1, 1)), true).map(|p| p.answer), Some("6".into()));
        // Not a block of cells dragged across, and not words that are no sum.
        let blocks = vec![table("12+8=")];
        let mut caret = caret_in_cell(&blocks, (1, 1));
        caret.span = Some((0, 0));
        assert_eq!(ahead(&blocks, &caret, false), None);
        let blocks = vec![table("hello=")];
        assert_eq!(ahead(&blocks, &caret_in_cell(&blocks, (1, 1)), false), None);
    }

    #[test]
    fn in_a_cell_the_answer_goes_after_the_equals_after_a_space_or_enter() {
        for (enter, key) in [(false, " "), (true, "\n")] {
            let mut blocks = vec![table("12+8=")];
            let pending = ahead(&blocks, &caret_in_cell(&blocks, (1, 1)), enter).expect("an answer");
            // The key has landed in the cell; Enter starts a new line in it, not a new block.
            blocks[0] = table(&format!("12+8={key}"));
            let mut caret = caret_in_cell(&blocks, (1, 1));
            assert_eq!(put(&mut blocks, &mut caret, &pending), Some(Some(8)), "{key:?}");
            assert_eq!(blocks, vec![table(&format!("12+8=20{key}"))], "{key:?}");
            assert_eq!((caret.text.as_str(), caret.selection, caret.cell), (format!("12+8=20{key}").as_str(), (8, 8), Some((1, 1))), "{key:?}");
        }
    }

    #[test]
    fn in_a_cell_nothing_is_written_when_the_caret_moved_or_the_words_changed() {
        let mut blocks = vec![table("2+3=")];
        let pending = ahead(&blocks, &caret_in_cell(&blocks, (1, 1)), false).expect("an answer");
        blocks[0] = table("2+3= ");
        // The caret went to the next cell.
        let mut caret = caret_in_cell(&blocks, (1, 0));
        assert_eq!(put(&mut blocks, &mut caret, &pending), None);
        // A letter came with the space.
        blocks[0] = table("2+3= x");
        let mut caret = caret_in_cell(&blocks, (1, 1));
        assert_eq!(put(&mut blocks, &mut caret, &pending), None);
        assert_eq!(blocks, vec![table("2+3= x")]);
    }

    #[test]
    fn nothing_is_written_when_the_line_changed_under_the_answer() {
        let mut blocks = vec![paragraph("2+3=")];
        let pending = ahead(&blocks, &caret_at_end(&blocks, 0), false).expect("an answer");
        // A letter came with the space.
        blocks[0] = paragraph("2+3= x");
        let mut caret = caret_at_end(&blocks, 0);
        assert_eq!(put(&mut blocks, &mut caret, &pending), None);
        assert_eq!(blocks[0], paragraph("2+3= x"));
        // The key never landed.
        blocks[0] = paragraph("2+3=");
        let mut caret = caret_at_end(&blocks, 0);
        assert_eq!(put(&mut blocks, &mut caret, &pending), None);
        // Enter was asked for, but no line was made.
        let pending = Pending { enter: true, ..pending };
        assert_eq!(put(&mut blocks, &mut caret, &pending), None);
        assert_eq!(blocks, vec![paragraph("2+3=")]);
    }
}
