//! Regression coverage for literal text at persistence and live-editing boundaries.
use super::*;
use notecraft_model::PageFormat;

fn literal(text: &str) -> Block {
    Block::Paragraph(vec![Span { text: text.into(), ..Default::default() }], Vec::new())
}

#[test]
fn entering_and_leaving_literal_text_does_not_add_storage_escapes() {
    let original = r"世界 *literal* $5 or $6 [x](y) C:\Users\angel \*";
    let mut block = literal(original);
    for suffix in ["!", "!!", "!!!"] {
        assert_eq!(caret_text(&block), format!("{original}{}", "!".repeat(suffix.len() - 1)));
        set_caret_text(&mut block, &format!("{original}{suffix}"));
        assert_eq!(block, literal(&format!("{original}{suffix}")));
        for format in PageFormat::ALL {
            assert_eq!(preview::blocks_for(format, &to_body(format, &[block.clone()])), [block.clone()]);
        }
    }
}

#[test]
fn literal_image_syntax_stays_text_beside_a_real_image() {
    let mut block = Block::Paragraph(
        vec![
            Span { text: "![picture](asset.png) ".into(), ..Default::default() },
            Span { text: "picture".into(), image: Some("asset.png".into()), ..Default::default() },
        ],
        Vec::new(),
    );
    let wanted = "![picture](asset.png) \u{fffc}";
    assert_eq!(caret_text(&block), wanted);
    set_caret_text(&mut block, &format!("{wanted}!"));
    let Block::Paragraph(spans, _) = block else { panic!("paragraph") };
    assert_eq!(spans.iter().filter(|s| s.image.is_some()).count(), 1);
    assert_eq!(spans[0].text, "![picture](asset.png) ");
}

#[test]
fn unicode_click_offsets_include_font_tags_but_no_literal_escapes() {
    let spans = vec![
        Span { text: "*literal* ".into(), ..Default::default() },
        Span { text: "مرحبا".into(), font_size: Some(18), underline: true, ..Default::default() },
    ];
    let source = block_text(&Block::Paragraph(spans.clone(), Vec::new()));
    for (at, character) in "*literal* مرحبا".chars().enumerate() {
        assert_eq!(source.chars().nth(over_marks(&spans, at)), Some(character), "character {at}");
    }
}

#[test]
fn changing_kind_and_task_tag_preserves_literal_spans() {
    let original = literal(r"*literal* $5 or $6 [x](y) C:\Users\name");
    let mut blocks = vec![original.clone()];
    assert!(set_kind(&mut blocks, 0, "bullet"));
    assert!(set_kind(&mut blocks, 0, "bullet"));
    assert_eq!(blocks.as_slice(), std::slice::from_ref(&original));
    assert!(set_tag(&mut blocks, 0, Tag::ToDo));
    assert!(set_tag(&mut blocks, 0, Tag::ToDo));
    assert_eq!(blocks, [original]);
}

#[test]
fn splitting_and_joining_preserves_both_literal_halves() {
    let original = "before *literal* $5 or $6";
    let mut blocks = vec![literal(original)];
    let mut caret = Some(Caret { text: original.into(), selection: (7, 7), ..Default::default() });
    let mut changed = Changed::default();
    apply(Action::Split(0), &mut blocks, &mut caret, &mut changed);
    assert_eq!(blocks, [literal("before "), literal("*literal* $5 or $6")]);
    apply(Action::JoinBack(1), &mut blocks, &mut caret, &mut changed);
    assert_eq!(block_text(&blocks[0]), original);
    let Block::Paragraph(spans, _) = &blocks[0] else { panic!("paragraph") };
    assert!(spans.iter().all(|s| !s.italic && !s.math && s.link.is_none()));
}

#[test]
fn editing_and_reentering_a_table_cell_preserves_literal_text() {
    let original = r"*literal* C:\Users\name $5 or $6";
    let mut blocks = vec![Block::Table { head: vec![vec![Span { text: original.into(), ..Default::default() }]], rows: vec![], emoji: Vec::new() }];
    let mut caret = None;
    let mut changed = Changed::default();
    for suffix in ["!", "!!"] {
        apply(Action::EnterCell(0, (0, 0)), &mut blocks, &mut caret, &mut changed);
        let text = format!("{original}{suffix}");
        caret.as_mut().expect("cell caret").text = text.clone();
        apply(Action::SetCell(0, (0, 0), text.clone()), &mut blocks, &mut caret, &mut changed);
        apply(Action::Leave, &mut blocks, &mut caret, &mut changed);
        assert_eq!(cell_text(&blocks[0], (0, 0)), Some(text.clone()));
        let Block::Table { head, .. } = &blocks[0] else { panic!("table") };
        assert_eq!(head[0], [Span { text, ..Default::default() }]);
    }
}

fn frame(ctx: &egui::Context, blocks: &mut Vec<Block>, caret: &mut Option<Caret>, events: Vec<egui::Event>) {
    let tokens = crate::theme::Theme { mode: crate::theme::Mode::Light, accent: crate::theme::Accent::Default }.tokens();
    let mut output = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
        egui::CentralPanel::default().show_inside(ui, |ui| {
            show(ui, blocks, caret, std::path::Path::new("."), &tokens, None, &mut Default::default(), &mut Default::default(), &mut None, "");
        });
    });
    output.textures_delta.clear();
    fn check(shape: &egui::Shape) {
        match shape {
            egui::Shape::Text(text) => {
                let job = &text.galley.job;
                if let Some(at) = job.text.find("*literal*") {
                    let end = at + "*literal*".len();
                    for section in &job.sections {
                        let (start, stop) = (usize::from(section.byte_range.start), usize::from(section.byte_range.end));
                        if start < end && stop > at {
                            assert!(!section.format.italics, "literal stars must stay literal in the widget");
                        }
                    }
                }
            }
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    check(shape)
                }
            }
            _ => {}
        }
    }
    for shape in &output.shapes {
        check(&shape.shape)
    }
}

/// Issue #1206: Enter and Alt+Enter each start a new line in a table cell, several pasted lines go
/// into the cell too, and both page formats keep them.
#[test]
fn a_table_cell_holds_several_lines_in_both_page_formats() {
    let head = vec![vec![Span { text: "Day".into(), ..Default::default() }]];
    let mut blocks = vec![Block::Table { head, rows: vec![vec![Vec::new()]], emoji: Vec::new() }];
    let mut caret = Some(Caret { cell: Some((1, 0)), focus: true, ..Default::default() });
    let ctx = egui::Context::default();
    let enter = |modifiers| egui::Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers };
    frame(&ctx, &mut blocks, &mut caret, vec![]);
    for event in [
        egui::Event::Text("one".into()),
        enter(egui::Modifiers::NONE),
        egui::Event::Text("two".into()),
        enter(egui::Modifiers::ALT),
        egui::Event::Text("three".into()),
    ] {
        frame(&ctx, &mut blocks, &mut caret, vec![event]);
    }
    assert_eq!(cell_text(&blocks[0], (1, 0)).as_deref(), Some("one\ntwo\nthree"));

    paste_at(&mut blocks, &mut caret, 0, vec![literal(" and"), literal("four")]);
    assert_eq!(blocks.len(), 1, "the pasted lines are in the cell, not under the table");
    assert_eq!(cell_text(&blocks[0], (1, 0)).as_deref(), Some("one\ntwo\nthree and\nfour"));

    let markdown = notecraft_formats::render::blocks_to_markdown(&blocks);
    assert_eq!(notecraft_formats::markdown::parse(&markdown), blocks);
    let html = notecraft_formats::render::blocks_to_html(&blocks);
    assert_eq!(notecraft_formats::markdown::parse(&notecraft_formats::html::to_markdown(&html)), blocks);

    // Lines copied from the cell come back as lines through the clipboard's HTML.
    let before = blocks.clone();
    let copying = caret.as_mut().expect("the caret is in the cell");
    copying.selection = (4, 17);
    let copied = copying.copied_blocks(&blocks[0]).expect("words are picked");
    assert_eq!(copied, [literal("two"), literal("three and")]);
    let html = copied_html(&copied);
    paste_at(&mut blocks, &mut caret, 0, pasted_blocks(pasted(&html)));
    assert_eq!(blocks, before);

    // A picture, which a cell does not draw, and a list go under the table, and the table stays.
    let picture = Span { text: "a picture".into(), image: Some("picture.png".into()), ..Default::default() };
    let line = Block::Paragraph(vec![Span { text: "see ".into(), ..Default::default() }, picture], Vec::new());
    let list = notecraft_formats::markdown::parse("- one\n- two\n");
    for new in [vec![line], list] {
        let (mut page, mut caret) = (before.clone(), caret.clone());
        paste_at(&mut page, &mut caret, 0, new.clone());
        assert_eq!(page, [before.clone(), new].concat());
    }

    // Words before a list go into the cell, and the list goes under the table.
    let list = notecraft_formats::markdown::parse("- one\n- two\n");
    paste_at(&mut blocks, &mut caret, 0, [vec![literal(" more")], list.clone()].concat());
    assert_eq!(cell_text(&blocks[0], (1, 0)).as_deref(), Some("one\ntwo\nthree and more\nfour"));
    assert_eq!(blocks[1..], list);
}

/// Issue #1206: the empty lines of a cell, at its start and end too, come back from the clipboard
/// as they were, from its HTML and from its text.
#[test]
fn empty_lines_copied_from_a_table_cell_come_back() {
    let text = "\na\n\nb\n";
    let head = vec![vec![Span { text: text.into(), ..Default::default() }]];
    let page = vec![Block::Table { head, rows: Vec::new(), emoji: Vec::new() }];
    let all = Caret { text: text.into(), selection: (0, text.chars().count()), cell: Some((0, 0)), ..Default::default() };
    let copied = all.copied_blocks(&page[0]).expect("the whole cell is picked");

    let html = copied_html(&copied);
    let (mut blocks, mut caret) = (page.clone(), Some(all.clone()));
    paste_at(&mut blocks, &mut caret, 0, pasted_blocks(pasted(&html)));
    assert_eq!(blocks, page);

    // A line of spaces stays a line too.
    let spaces = copied_html(&[literal("a"), literal(" "), literal("b")]);
    assert_eq!(pasted_blocks(pasted(&spaces)), [literal("a"), Block::Paragraph(Vec::new(), Vec::new()), literal("b")]);

    let plain = notecraft_formats::render::blocks_to_text(&copied);
    assert_eq!(without_final_break(&plain, Some(&html)), plain, "NoteCraft's own copy keeps its last line break");
    assert_eq!(without_final_break("value\r\n", None), "value", "the end of a line copied elsewhere is not a line");
    let (mut blocks, mut caret) = (page.clone(), all);
    insert_plain_lines(&mut blocks, &mut caret, &plain.split('\n').collect::<Vec<_>>());
    assert_eq!(blocks, page);
}

#[test]
fn the_real_widget_keeps_literals_across_edits_and_accepts_new_markdown() {
    let original = "世界 *literal* $5 or $6 [x](y) ";
    let mut blocks = vec![literal(original)];
    let mut caret = Some(Caret { text: caret_text(&blocks[0]), focus: true, ..Default::default() });
    let ctx = egui::Context::default();
    frame(&ctx, &mut blocks, &mut caret, vec![]);
    for c in "**bold**".chars() {
        frame(&ctx, &mut blocks, &mut caret, vec![egui::Event::Text(c.to_string())]);
    }
    let mut changed = Changed::default();
    apply(Action::Leave, &mut blocks, &mut caret, &mut changed);
    let Block::Paragraph(spans, _) = &blocks[0] else { panic!("paragraph") };
    assert_eq!(spans.iter().map(|s| s.text.as_str()).collect::<String>(), format!("{original}bold"));
    assert!(spans.iter().any(|s| s.bold && s.text == "bold"));
    apply(Action::Move(0), &mut blocks, &mut caret, &mut changed);
    assert_eq!(caret.as_ref().expect("returned caret").text, format!("{original}bold"));
}

#[test]
fn replacing_a_selected_literal_uses_the_new_characters_identity() {
    let mut blocks = vec![literal("*literal*")];
    let mut caret = Some(Caret { text: caret_text(&blocks[0]), focus: true, ..Default::default() });
    let ctx = egui::Context::default();
    frame(&ctx, &mut blocks, &mut caret, vec![]);
    let restore_id = restore_selection_id(&ctx);
    ctx.data_mut(|data| data.insert_temp(restore_id, (0usize, 0usize, 9usize)));
    frame(&ctx, &mut blocks, &mut caret, vec![]);
    frame(&ctx, &mut blocks, &mut caret, vec![egui::Event::Text("**bold**".into())]);
    let Block::Paragraph(spans, _) = &blocks[0] else { panic!("paragraph") };
    assert_eq!(spans.as_slice(), &[Span { text: "bold".into(), bold: true, ..Default::default() }]);
}

#[test]
fn formatted_text_enters_the_editor_as_visible_runs() {
    let block = Block::Paragraph(
        vec![
            Span { text: "Testing ".into(), ..Default::default() },
            Span { text: "wierd".into(), font_family: Some("Bahnschrift".into()), ..Default::default() },
            Span { text: " html tags".into(), ..Default::default() },
        ],
        Vec::new(),
    );
    assert_eq!(caret_text(&block), "Testing wierd html tags");

    let mut edited = block.clone();
    set_caret_text(&mut edited, "Testing weird html tags");
    let Block::Paragraph(spans, _) = edited else { panic!("paragraph") };
    assert_eq!(spans.iter().map(|span| span.text.as_str()).collect::<String>(), "Testing weird html tags");
    assert!(spans.iter().any(|span| span.text == "weird" && span.font_family.as_deref() == Some("Bahnschrift")));
}

#[test]
fn markdown_marks_do_not_enter_the_normal_editor_as_source() {
    let block = Block::Paragraph(
        vec![
            Span { text: "plain ".into(), ..Default::default() },
            Span { text: "bold".into(), bold: true, ..Default::default() },
            Span { text: " italic".into(), italic: true, ..Default::default() },
            Span { text: " struck".into(), strike: true, ..Default::default() },
        ],
        Vec::new(),
    );
    assert_eq!(caret_text(&block), "plain bold italic struck");

    let mut caret = Some(Caret { text: caret_text(&block), focus: true, ..Default::default() });
    let mut changed = Changed::default();
    apply(Action::Move(0), &mut vec![block], &mut caret, &mut changed);
}

#[test]
fn deleting_across_blocks_keeps_literal_identity_from_the_last_block() {
    let literal = "*literal* $5 or $6";
    let mut blocks = vec![
        Block::Paragraph(vec![Span { text: "before left".into(), ..Default::default() }], Vec::new()),
        Block::Paragraph(vec![Span { text: literal.into(), ..Default::default() }], Vec::new()),
    ];
    let (block, at) = delete_span(&mut blocks, Across { from: (0, "before ".len()), to: (1, 0) });
    assert_eq!((block, at), (0, "before ".chars().count()));
    assert_eq!(blocks, vec![Block::Paragraph(vec![Span { text: format!("before {literal}"), ..Default::default() }], Vec::new())]);
}

#[test]
fn linking_mixed_words_keeps_each_words_own_formatting() {
    // #802: linking `**Bold** plain` must not bold `plain`, and unlinking keeps both marks.
    let mut block = Block::Paragraph(
        vec![Span { text: "Bold".into(), bold: true, ..Default::default() }, Span { text: " plain".into(), ..Default::default() }],
        Vec::new(),
    );
    let mut caret = Caret { text: caret_text(&block), focus: true, ..Default::default() };
    caret.link_words(&block, (0, 10), Some("notecraft:/page"));
    caret.write(&mut block);
    assert_eq!(
        spans_of(&block).expect("spans"),
        [
            Span { text: "Bold".into(), bold: true, link: Some("notecraft:/page".into()), ..Default::default() },
            Span { text: " plain".into(), link: Some("notecraft:/page".into()), ..Default::default() },
        ]
    );
    assert_eq!(caret.selection, (10, 10));

    let mut caret = Caret { text: caret_text(&block), focus: true, ..Default::default() };
    caret.link_words(&block, (0, 10), None);
    caret.write(&mut block);
    assert_eq!(
        spans_of(&block).expect("spans"),
        [Span { text: "Bold".into(), bold: true, ..Default::default() }, Span { text: " plain".into(), ..Default::default() }]
    );
}

#[test]
fn editor_review_fixes_linked_fresh_text_survives_more_typing() {
    let mut block = Block::Paragraph(Vec::new(), Vec::new());
    let mut caret = Caret { text: "hello world".into(), focus: true, ..Default::default() };
    caret.write(&mut block);
    caret.link_words(&block, (6, 11), Some("notecraft:/page"));
    caret.write(&mut block);
    caret.text.push('!');
    caret.write(&mut block);
    let spans = spans_of(&block).expect("paragraph");
    assert!(spans.iter().any(|span| span.text.starts_with("world") && span.link.as_deref() == Some("notecraft:/page")));
    assert!(spans.iter().any(|span| span.text == "hello " && span.link.is_none()));
}

/// Types "one two three" in a fresh line, gives "two" the formatting `mark` applies, then types
/// one more character at `at`. Returns the line's spans before and after that last character.
fn typed_after_formatting(at: usize, mark: impl Fn(&mut Caret, &Block)) -> (Vec<Span>, Vec<Span>) {
    let mut block = Block::Paragraph(Vec::new(), Vec::new());
    let mut caret = Caret { focus: true, ..Default::default() };
    for c in "one two three".chars() {
        caret.text.push(c);
        caret.write(&mut block);
    }
    caret.selection = (4, 7);
    mark(&mut caret, &block);
    caret.write(&mut block);
    let formatted = spans_of(&block).expect("paragraph").to_vec();
    let byte = caret.text.char_indices().nth(at).map_or(caret.text.len(), |(byte, _)| byte);
    caret.text.insert(byte, 'x');
    caret.write(&mut block);
    (formatted, spans_of(&block).expect("paragraph").to_vec())
}

/// Issue #1311: formatting put on words typed since the line was entered stays on them, and on
/// them alone, when something is typed before, between or after them.
#[test]
fn typing_on_a_line_keeps_the_formatting_just_applied_to_its_words() {
    for format in [
        InlineFormat::Bold,
        InlineFormat::Italic,
        InlineFormat::Underline,
        InlineFormat::Strike,
        InlineFormat::Subscript,
        InlineFormat::Superscript,
        InlineFormat::Code,
        InlineFormat::Size(20),
        InlineFormat::Family("Noto Serif".into()),
        InlineFormat::Colour(Some("#c00000".into())),
        InlineFormat::Highlight(Some("#ffff00".into())),
    ] {
        for (at, words) in [(0, ["xone ", "two", " three"]), (5, ["one ", "txwo", " three"]), (13, ["one ", "two", " threex"])] {
            let (formatted, typed) = typed_after_formatting(at, |caret, block| {
                caret.format(block, format.clone()).expect("the selected word takes the formatting");
            });
            assert_eq!(formatted.len(), 3, "{format:?} is on one word: {formatted:?}");
            assert_ne!(formatted[1], Span { text: "two".into(), ..Default::default() }, "{format:?} is on the word");
            let expected: Vec<Span> = formatted.iter().zip(words).map(|(span, text)| Span { text: text.into(), ..span.clone() }).collect();
            assert_eq!(typed, expected, "{format:?}, typed at {at}");
        }
    }
}

/// Issue #1311, for the Format Painter, which puts a whole style on the selected words.
#[test]
fn typing_on_a_line_keeps_the_style_just_painted_on_its_words() {
    let style = Span { bold: true, underline: true, colour: Some("#c00000".into()), ..Default::default() };
    let (_, typed) = typed_after_formatting(13, |caret, block| {
        caret.paint(block, &style).expect("the selected word takes the style");
    });
    assert_eq!(
        typed,
        [
            Span { text: "one ".into(), ..Default::default() },
            Span { text: "two".into(), ..style },
            Span { text: " threex".into(), ..Default::default() },
        ]
    );
}

/// Issue #1311: only the formatted words are settled. Markdown typed beside them still works.
#[test]
fn markdown_typed_beside_words_just_formatted_still_becomes_formatting() {
    let mut block = Block::Paragraph(Vec::new(), Vec::new());
    let mut caret = Caret { text: "one".into(), focus: true, ..Default::default() };
    caret.write(&mut block);
    caret.text.push_str(" two");
    caret.write(&mut block);
    caret.selection = (0, 3);
    caret.format(&block, InlineFormat::Underline).expect("the selected word takes the formatting");
    caret.write(&mut block);
    for c in " **three**".chars() {
        caret.text.push(c);
        caret.write(&mut block);
    }
    assert_eq!(
        spans_of(&block).expect("paragraph"),
        [
            Span { text: "one".into(), underline: true, ..Default::default() },
            Span { text: " two ".into(), ..Default::default() },
            Span { text: "three".into(), bold: true, ..Default::default() },
        ]
    );
}

#[test]
fn editor_review_fixes_clear_line_and_cell_keep_links_separate() {
    let link = |text: &str, href: &str| Span { text: text.into(), link: Some(href.into()), bold: true, ..Default::default() };
    let words =
        vec![link("First", "notecraft:/a"), link("Second", "notecraft:/b"), Span { text: "plain".into(), italic: true, ..Default::default() }];
    let mut block = Block::Paragraph(words.clone(), Vec::new());
    let mut caret = Caret { text: caret_text(&block), ..Default::default() };
    caret.clear_marks(&mut block);
    let expected = [
        Span { text: "First".into(), link: Some("notecraft:/a".into()), ..Default::default() },
        Span { text: "Second".into(), link: Some("notecraft:/b".into()), ..Default::default() },
        Span { text: "plain".into(), ..Default::default() },
    ];
    assert_eq!(spans_of(&block).expect("paragraph"), expected);
    let mut table = Block::Table { head: vec![words], rows: Vec::new(), emoji: Vec::new() };
    let mut caret = Caret { cell: Some((0, 0)), text: cell_text(&table, (0, 0)).expect("header cell"), ..Default::default() };
    caret.clear_marks(&mut table);
    assert_eq!(cell_spans_mut(&mut table, (0, 0)).expect("header cell").as_slice(), expected);
}

/// Types `typed` a character at a time at the end of an empty paragraph in the real widget,
/// and leaves the line.
fn typed_line(typed: &str) -> Block {
    let mut blocks = vec![literal("")];
    let mut caret = Some(Caret { text: String::new(), focus: true, ..Default::default() });
    let ctx = egui::Context::default();
    frame(&ctx, &mut blocks, &mut caret, vec![]);
    for c in typed.chars() {
        frame(&ctx, &mut blocks, &mut caret, vec![egui::Event::Text(c.to_string())]);
    }
    apply(Action::Leave, &mut blocks, &mut caret, &mut Changed::default());
    blocks.remove(0)
}

/// #1077: the stars of a sum typed into a line stay multiplication signs. Before, `2*3*4`
/// turned the 3 italic and the stars were gone, so the calculator read `234=`.
#[test]
fn stars_typed_in_a_sum_stay_stars_and_round_trip_in_both_formats() {
    for typed in ["2*3*4=", "(1+2)*3*4=", "Total 10%*2*3", "2*pi*3", "(1+2)*pi*2=", "2*.5*4=", "2*-3*4=", "2*+3*4=", "pi*2*3=", "e*2*3="] {
        let block = typed_line(typed);
        assert_eq!(block, literal(typed), "{typed:?}");
        for format in PageFormat::ALL {
            let saved = preview::blocks_for(format, &to_body(format, std::slice::from_ref(&block)));
            assert_eq!(saved.as_slice(), std::slice::from_ref(&block), "{typed:?} in {format:?}");
        }
    }
}

/// #1077: only a star straight after a number in a sum is kept. Stars typed around words or a
/// number for italics still make italics.
#[test]
fn stars_typed_for_italics_still_make_italics() {
    for (typed, words) in [
        ("*10* items", "10"),
        ("a *word* here", "word"),
        ("**2026**", "2026"),
        ("**bold 5**", "bold 5"),
        ("*word 5*", "word 5"),
        ("2*word*", "word"),
        ("(note)*word*", "word"),
        ("2*every*", "every"),
        ("2*-every*", "-every"),
        ("the*word*", "word"),
    ] {
        let Block::Paragraph(spans, _) = typed_line(typed) else { panic!("paragraph") };
        assert!(spans.iter().any(|s| s.text == words && (s.italic || s.bold)), "{typed:?}: {spans:?}");
    }
}

/// #1077 review: a sum's stars inside a link's address or a picture's description, pasted in
/// one go, are not left as the editor's private markers.
#[test]
fn stars_in_a_pasted_link_address_or_picture_text_stay_as_they_were() {
    let mut edit = InlineEdit::new(&literal(""), true);
    let spans = edit.parse("[file](https://example.com/?q=2*3*4) and 2*3*4");
    assert!(spans.iter().any(|s| s.link.as_deref() == Some("https://example.com/?q=2*3*4")), "{spans:?}");
    assert_eq!(spans.iter().map(|s| s.text.as_str()).collect::<String>(), "file and 2*3*4", "{spans:?}");
    let mut edit = InlineEdit::new(&literal(""), true);
    let spans = edit.parse("![2*3*4](image.png)");
    assert!(spans.iter().any(|s| s.image.as_deref() == Some("image.png") && s.text == "2*3*4"), "{spans:?}");
}
