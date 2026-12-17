//! The list styles a list's marks can take (#543): the bullet library and the numbering library, as
//! OneNote offers them. A style is stored by its name; `None` is the default for the item's kind,
//! a disc for bullets and a decimal number for ordered items.

/// The bullet styles, by name, with the mark each draws.
pub const BULLETS: &[(&str, &str)] = &[
    ("disc", "\u{2022}"),
    ("black-circle", "\u{25CF}"),
    ("circle", "\u{25E6}"),
    ("ring", "\u{25CB}"),
    ("fisheye", "\u{25CE}"),
    ("star-burst", "\u{2733}"),
    ("open-diamond", "\u{25C7}"),
    ("diamond", "\u{25C6}"),
    ("small-square", "\u{25AA}"),
    ("small-open-square", "\u{25AB}"),
    ("square", "\u{25A0}"),
    ("open-square", "\u{25A1}"),
    ("arrow", "\u{2192}"),
    ("chevron", "\u{003E}"),
    ("dash", "\u{2013}"),
    ("em-dash", "\u{2014}"),
    ("check", "\u{2713}"),
    ("heavy-check", "\u{2714}"),
    ("smile", "\u{263A}"),
    ("frown", "\u{2639}"),
    ("phone", "\u{260E}"),
    ("envelope", "\u{2709}"),
];

/// The numbering styles, by name. The mark is written with its number, so the closing text is part of the style.
pub const NUMBERINGS: &[&str] =
    &["decimal", "lower-alpha", "upper-alpha", "lower-roman", "upper-roman", "decimal-paren", "lower-alpha-paren", "upper-alpha-paren"];

/// The mark an item draws: its bullet, or its number in the style it is given.
pub fn marker(ordered: bool, number: usize, style: Option<&str>) -> String {
    if ordered {
        let style = style.filter(|name| NUMBERINGS.contains(name)).unwrap_or("decimal");
        let n = number.max(1);
        return match style {
            "lower-alpha" => format!("{}.", alpha(n, false)),
            "upper-alpha" => format!("{}.", alpha(n, true)),
            "lower-roman" => format!("{}.", roman(n, false)),
            "upper-roman" => format!("{}.", roman(n, true)),
            "decimal-paren" => format!("{n})"),
            "lower-alpha-paren" => format!("{})", alpha(n, false)),
            "upper-alpha-paren" => format!("{})", alpha(n, true)),
            _ => format!("{n}."),
        };
    }
    let mark = style.and_then(|name| BULLETS.iter().find(|(key, _)| *key == name)).map_or("\u{2022}", |(_, mark)| mark);
    mark.to_string()
}

/// The mark an item draws at its outline `depth` (0 is the top level). A numbered outline cycles
/// through the chosen style, then lower letters, then lower Roman, keeping the chosen closing
/// punctuation. Bullets do not change with depth (issue #998).
pub fn marker_at_depth(ordered: bool, number: usize, style: Option<&str>, depth: usize) -> String {
    // Only a style the person chose from the library cycles by level; a list without one keeps its
    // plain numbers at every depth, as it always has.
    let Some(chosen) = style.filter(|name| NUMBERINGS.contains(name)) else {
        return marker(ordered, number, style);
    };
    if !ordered {
        return marker(false, number, style);
    }
    let paren = chosen.ends_with("-paren");
    let n = number.max(1);
    let level = match depth % 3 {
        0 => chosen.trim_end_matches("-paren"),
        1 => "lower-alpha",
        _ => "lower-roman",
    };
    let mark = match level {
        "lower-alpha" => alpha(n, false),
        "upper-alpha" => alpha(n, true),
        "lower-roman" => roman(n, false),
        "upper-roman" => roman(n, true),
        _ => n.to_string(),
    };
    if paren { format!("{mark})") } else { format!("{mark}.") }
}

/// The letters of a number: 1 is a, 26 is z, 27 is aa.
fn alpha(mut n: usize, upper: bool) -> String {
    let mut letters = Vec::new();
    while n > 0 {
        n -= 1;
        letters.push((if upper { b'A' } else { b'a' } + (n % 26) as u8) as char);
        n /= 26;
    }
    letters.iter().rev().collect()
}

/// The Roman numeral of a number, for 1 and up.
fn roman(mut n: usize, upper: bool) -> String {
    const TABLE: [(usize, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut out = String::new();
    for (value, text) in TABLE {
        while n >= value {
            out.push_str(text);
            n -= value;
        }
    }
    if upper { out.to_uppercase() } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_marks_are_the_disc_and_the_decimal_number() {
        assert_eq!(marker(false, 1, None), "\u{2022}");
        assert_eq!(marker(true, 3, None), "3.");
    }

    #[test]
    fn numbering_styles_draw_their_sequences() {
        assert_eq!(marker(true, 1, Some("lower-alpha")), "a.");
        assert_eq!(marker(true, 27, Some("upper-alpha")), "AA.");
        assert_eq!(marker(true, 4, Some("lower-roman")), "iv.");
        assert_eq!(marker(true, 14, Some("upper-roman")), "XIV.");
        assert_eq!(marker(true, 2, Some("decimal-paren")), "2)");
        assert_eq!(marker(true, 2, Some("upper-alpha-paren")), "B)");
    }

    #[test]
    fn each_outline_level_has_its_own_numbering_style() {
        // Issue #998: a three-level outline numbers I., a., i. under the chosen Roman style.
        assert_eq!(marker_at_depth(true, 1, Some("upper-roman"), 0), "I.");
        assert_eq!(marker_at_depth(true, 1, Some("upper-roman"), 1), "a.");
        assert_eq!(marker_at_depth(true, 1, Some("upper-roman"), 2), "i.");
        assert_eq!(marker_at_depth(true, 1, Some("upper-roman"), 3), "I.", "the cycle starts again");
        // No chosen style: the plain number at every depth, as before.
        assert_eq!(marker_at_depth(true, 2, None, 1), "2.");
        // The chosen closing punctuation stays on every level.
        assert_eq!(marker_at_depth(true, 2, Some("decimal-paren"), 1), "b)");
        // A bullet is the same at every level.
        assert_eq!(marker_at_depth(false, 1, Some("square"), 2), marker(false, 1, Some("square")));
    }

    #[test]
    fn a_library_style_survives_a_markdown_round_trip() {
        let blocks = crate::markdown::parse("- <!--list:square--> first\n- second\n");
        assert!(matches!(&blocks[0], crate::markdown::Block::Item { style: Some(name), .. } if name == "square"));
        assert!(matches!(&blocks[1], crate::markdown::Block::Item { style: None, .. }));
        let written = crate::render::blocks_to_markdown(&blocks);
        assert!(written.contains("- <!--list:square--> first"), "the style is written: {written}");
        let again = crate::markdown::parse(&written);
        assert!(matches!(&again[0], crate::markdown::Block::Item { style: Some(name), .. } if name == "square"));
        assert!(matches!(&again[1], crate::markdown::Block::Item { style: None, .. }));
    }

    #[test]
    fn a_library_style_survives_an_html_round_trip() {
        let blocks = crate::markdown::parse("- <!--list:square--> first\n- second\n");
        let html = crate::render::blocks_to_html(&blocks);
        assert!(html.contains("data-list=\"square\""), "the style is written on its item: {html}");
        let back = crate::markdown::parse(&crate::html::to_markdown(&html));
        assert!(matches!(&back[0], crate::markdown::Block::Item { style: Some(name), .. } if name == "square"), "{back:?}");
        assert!(matches!(&back[1], crate::markdown::Block::Item { style: None, .. }));
    }

    #[test]
    fn literal_style_text_with_no_style_reads_back_as_text() {
        let blocks = crate::markdown::parse("- \\<!--list:square--> not a style\n");
        assert!(matches!(&blocks[0], crate::markdown::Block::Item { style: None, .. }), "{blocks:?}");
        let written = crate::render::blocks_to_markdown(&blocks);
        let again = crate::markdown::parse(&written);
        assert!(matches!(&again[0], crate::markdown::Block::Item { style: None, .. }), "still text after a save: {written}");
    }

    #[test]
    fn a_styled_task_keeps_its_checkbox_through_html() {
        let blocks = crate::markdown::parse("- <!--list:square--> [x] done\n");
        let html = crate::render::blocks_to_html(&blocks);
        let back = crate::markdown::parse(&crate::html::to_markdown(&html));
        assert!(
            matches!(&back[0], crate::markdown::Block::Item { task: Some(true), style: Some(name), .. } if name == "square"),
            "{back:?} from {html}"
        );
    }

    #[test]
    fn an_empty_styled_item_keeps_its_style_through_html() {
        let blocks = crate::markdown::parse("- <!--list:square-->\n");
        let html = crate::render::blocks_to_html(&blocks);
        let back = crate::markdown::parse(&crate::html::to_markdown(&html));
        assert!(matches!(&back[0], crate::markdown::Block::Item { style: Some(name), .. } if name == "square"), "{back:?} from {html}");
    }

    #[test]
    fn a_ballot_box_inside_a_code_block_is_left_as_code() {
        let md = crate::html::to_markdown("<pre><code>\u{2610} buy milk</code></pre>");
        assert!(!md.contains("- [ ]"), "the code is not turned into a task: {md}");
        assert!(md.contains('\u{2610}'), "the code keeps its box: {md}");
    }

    #[test]
    fn a_style_name_with_a_quote_is_escaped_in_html() {
        let blocks = vec![crate::markdown::Block::Item {
            ordered: false,
            number: 0,
            task: None,
            depth: 0,
            spans: Vec::new(),
            emoji: Vec::new(),
            style: Some("a\"b".to_string()),
        }];
        let html = crate::render::blocks_to_html(&blocks);
        assert!(html.contains("data-list=\"a&quot;b\""), "the quote is escaped: {html}");
    }

    #[test]
    fn a_bullet_style_draws_its_mark_and_an_unknown_name_falls_back() {
        assert_eq!(marker(false, 1, Some("square")), "\u{25A0}");
        assert_eq!(marker(false, 1, Some("no-such-style")), "\u{2022}");
        assert_eq!(marker(true, 2, Some("square")), "2.", "a bullet name on a number is not a numbering");
    }
}
