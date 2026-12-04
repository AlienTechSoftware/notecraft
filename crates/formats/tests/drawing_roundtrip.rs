//! RFC 0003: a drawing block reads back the same from CommonMark and from HTML.

use notecraft_formats::{Block, blocks_to_html, blocks_to_markdown, html, markdown};

fn drawing() -> Block {
    Block::Drawing {
        alt: "Hand-drawn sketch".into(),
        svg: "assets/drawing-3.svg".into(),
        data: "assets/drawing-3.json".into(),
        raw: "assets/drawing-3.ink".into(),
        emoji: Vec::new(),
    }
}

#[test]
fn drawing_round_trips_through_commonmark() {
    let md = blocks_to_markdown(&[drawing()]);
    assert_eq!(markdown::parse(&md), vec![drawing()], "markdown was: {md}");
}

#[test]
fn drawing_round_trips_through_html() {
    let html_text = blocks_to_html(&[drawing()]);
    let md = html::to_markdown(&html_text);
    assert_eq!(markdown::parse(&md), vec![drawing()], "html was: {html_text}");
}

#[test]
fn drawing_keeps_the_paragraphs_around_it() {
    let md = "Before the sketch\n\n![Hand-drawn sketch](assets/drawing-3.svg)\n\n[ink data](assets/drawing-3.json) · [original ink](assets/drawing-3.ink)\n\nAfter the sketch\n";
    let blocks = markdown::parse(md);
    assert_eq!(blocks.len(), 3, "{blocks:?}");
    assert_eq!(blocks[1], drawing());
    assert!(matches!(blocks[0], Block::Paragraph(..)));
    assert!(matches!(blocks[2], Block::Paragraph(..)));
}

#[test]
fn an_ordinary_svg_picture_stays_an_image() {
    let blocks = markdown::parse("![Logo](assets/logo.svg)\n\nSome words\n");
    assert!(matches!(blocks[0], Block::Image { .. }), "{blocks:?}");
}
