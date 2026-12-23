//! The emoji a block header holds are part of the block, so both page formats must keep them.

use notecraft_formats::{Block, boxes, html, markdown, render};
use notecraft_model::{Container, PageFormat};

fn emoji(list: &[&str]) -> Vec<String> {
    list.iter().map(|e| e.to_string()).collect()
}

#[test]
fn emoji_survive_a_round_trip_through_cmgfm() {
    let mut blocks = markdown::parse("Hello there\n");
    blocks[0].set_emoji(emoji(&["\u{1F600}", "\u{1F44D}"]));
    let written = render::blocks_to_markdown(&blocks);
    let back = markdown::parse(&written);
    assert_eq!(back[0].emoji(), emoji(&["\u{1F600}", "\u{1F44D}"]).as_slice(), "written as: {written}");
    assert_eq!(back[0], blocks[0], "the rest of the block reads back unchanged");
}

#[test]
fn emoji_survive_a_round_trip_through_html() {
    let mut blocks = markdown::parse("Hello there\n");
    blocks[0].set_emoji(emoji(&["\u{1F389}"]));
    let written = render::blocks_to_html(&blocks);
    let back = markdown::parse(&html::to_markdown(&written));
    assert_eq!(back[0].emoji(), emoji(&["\u{1F389}"]).as_slice(), "written as: {written}");
}

#[test]
fn a_block_without_emoji_is_written_exactly_as_before() {
    let blocks = markdown::parse("# Title\n\nA paragraph.\n");
    assert!(blocks.iter().all(|b| b.emoji().is_empty()));
    let written = render::blocks_to_markdown(&blocks);
    assert!(!written.contains("emoji"), "no emoji marker is written: {written}");
    assert_eq!(markdown::parse(&written), blocks);
}

#[test]
fn every_kind_of_block_can_hold_emoji() {
    for src in ["# Heading\n", "A paragraph\n", "- an item\n", "> a quote\n", "```\ncode\n```\n", "---\n"] {
        let mut blocks = markdown::parse(src);
        blocks[0].set_emoji(emoji(&["\u{2705}"]));
        let back = markdown::parse(&render::blocks_to_markdown(&blocks));
        assert_eq!(back[0].emoji(), emoji(&["\u{2705}"]).as_slice(), "kind of block from {src:?}");
    }
}

#[test]
fn emoji_on_a_paragraph_and_a_list_item_survive_another_block_being_written() {
    // The owner hides a paragraph's and a list item's emoji from the display, but the data stays.
    let mut blocks = markdown::parse("First paragraph\n\nA paragraph\n\n- an item\n\nLast line\n");
    blocks[1].set_emoji(emoji(&["\u{1F642}"]));
    blocks[2].set_emoji(emoji(&["\u{1F3AF}"]));
    let written = render::blocks_to_markdown(&blocks);
    let back = markdown::parse(&written);
    assert_eq!(back[3], blocks[3], "the last line reads back unchanged");
    assert_eq!(back[1].emoji(), emoji(&["\u{1F642}"]).as_slice(), "paragraph emoji kept: {written}");
    assert_eq!(back[2].emoji(), emoji(&["\u{1F3AF}"]).as_slice(), "list item emoji kept: {written}");
}

#[test]
fn emoji_on_an_empty_paragraph_survive_a_box_round_trip() {
    // A box whose only block is an empty paragraph with emoji in its header: the emoji are the
    // whole of the block, so writing the box and reading it back keeps both, in either format.
    let blocks = vec![Block::Paragraph(Vec::new(), emoji(&["\u{1F600}"]))];
    let layout = vec![Container::new(40.0, 20.0, 320.0, 1)];
    for format in [PageFormat::Cmgfm, PageFormat::Html] {
        let written = boxes::write(format, &blocks, Some(&layout));
        let (back, boxes_back) = boxes::read(format, &written);
        assert_eq!(back, blocks, "{format:?} written as: {written}");
        assert_eq!(boxes_back.map(|b| b.len()), Some(1), "{format:?} keeps the box: {written}");
    }
    // The same block with no box around it, last on the page.
    let written = render::blocks_to_markdown(&blocks);
    assert_eq!(markdown::parse(&written), blocks, "written as: {written}");
}

#[test]
fn consecutive_marker_only_paragraphs_survive_a_box_round_trip() {
    // Two empty paragraphs in a row, each holding only its emoji, are written
    // with explicit empty bodies so each marker keeps its own block.
    let blocks = vec![Block::Paragraph(Vec::new(), emoji(&["\u{1F600}"])), Block::Paragraph(Vec::new(), emoji(&["\u{1F389}"]))];
    let layout = vec![Container::new(40.0, 20.0, 320.0, 2)];
    for format in [PageFormat::Cmgfm, PageFormat::Html] {
        let written = boxes::write(format, &blocks, Some(&layout));
        let (back, boxes_back) = boxes::read(format, &written);
        assert_eq!(back, blocks, "{format:?} written as: {written}");
        assert_eq!(boxes_back.map(|b| b.len()), Some(1), "{format:?} keeps the box: {written}");
    }
    // The same two blocks with no box around them.
    let written = render::blocks_to_markdown(&blocks);
    assert_eq!(markdown::parse(&written), blocks, "written as: {written}");
}

#[test]
fn empty_marked_paragraph_and_heading_keep_their_own_blocks() {
    let marked = emoji(&["\u{1F600}"]);
    let text = markdown::parse("Following words")[0].clone();
    let blocks =
        vec![Block::Paragraph(Vec::new(), marked.clone()), text.clone(), Block::Heading { level: 2, spans: Vec::new(), emoji: marked }, text];
    let layout = vec![Container::new(40.0, 20.0, 320.0, blocks.len())];
    for format in [PageFormat::Cmgfm, PageFormat::Html] {
        let written = boxes::write(format, &blocks, Some(&layout));
        let (back, boxes_back) = boxes::read(format, &written);
        assert_eq!(back, blocks, "{format:?} written as: {written}");
        assert_eq!(boxes_back.map(|b| b.len()), Some(1));
    }
    assert_eq!(markdown::parse(&render::blocks_to_markdown(&blocks)), blocks);
    assert_eq!(markdown::parse(&html::to_markdown(&render::blocks_to_html(&blocks))), blocks);
}

#[test]
fn marked_hash_only_paragraph_is_not_an_empty_heading() {
    for level in 1..=6 {
        let hashes = "#".repeat(level);
        let mut literal = markdown::parse(&hashes)[0].clone();
        literal.set_emoji(emoji(&["\u{1F600}"]));
        // The legacy writer did not quote a bare hash paragraph.
        let legacy = format!("<!-- nc-emoji: \u{1F600} -->\n{hashes}\n");
        assert_eq!(markdown::parse(&legacy), vec![literal.clone()]);
        let heading = Block::Heading { level: level as u8, spans: Vec::new(), emoji: emoji(&["\u{1F600}"]) };
        for blocks in [vec![literal.clone(), heading.clone()], vec![heading.clone(), literal.clone()], vec![literal.clone()], vec![heading]] {
            assert_eq!(markdown::parse(&render::blocks_to_markdown(&blocks)), blocks);
            let bridged = html::to_markdown(&render::blocks_to_html(&blocks));
            assert_eq!(markdown::parse(&bridged), blocks, "bridge wrote {bridged:?}");
            let layout = vec![Container::new(40.0, 20.0, 320.0, blocks.len())];
            for format in [PageFormat::Cmgfm, PageFormat::Html] {
                let written = boxes::write(format, &blocks, Some(&layout));
                let (back, box_layout) = boxes::read(format, &written);
                assert_eq!(back, blocks, "{format:?} box wrote {written:?}");
                assert_eq!(box_layout.map(|b| b.len()), Some(1));
            }
        }
    }
}

#[test]
fn externally_edited_marker_with_extra_blanks_still_marks_the_following_paragraph() {
    let marked = emoji(&["\u{1F600}"]);
    let mut paragraph = markdown::parse("Following words")[0].clone();
    paragraph.set_emoji(marked.clone());
    let legacy = "<!-- nc-emoji: \u{1F600} -->\n\n\nFollowing words\n";
    assert_eq!(markdown::parse(legacy), vec![paragraph]);
    let blocks = vec![Block::Paragraph(Vec::new(), marked.clone()), markdown::parse("Following words")[0].clone()];
    let written = render::blocks_to_markdown(&blocks);
    assert!(written.contains("<!-- nc-empty-emoji-paragraph -->"));
    assert_eq!(markdown::parse(&written), blocks);
    let bridged = html::to_markdown(&render::blocks_to_html(&blocks));
    assert!(bridged.contains("<!-- nc-empty-emoji-paragraph -->"));
    assert_eq!(markdown::parse(&bridged), blocks);
}
