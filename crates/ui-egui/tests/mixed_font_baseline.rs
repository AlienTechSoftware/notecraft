//! Issue #1092: words in another font jump up or down on the same line.
//!
//! The reporter writes Bengali in the SutonnyMJ font next to English in Arial, and the Bengali
//! sits lower than the English, in the editor and on the finished page alike. egui puts every
//! section at the bottom of its row by its own font's line box, so two fonts with different
//! descents get two different baselines. NoteCraft's copy of epaint (`vendor/epaint`, see its
//! `NOTECRAFT.md`) now stands a section in another family on the row's shared baseline.
//!
//! These tests use two real faces that NoteCraft bundles and whose descents differ: the
//! interface face for English and Noto Sans Bengali, loaded the way a system font is when a
//! page names it. They go through the three layouts the page editor draws with: the block
//! being written in (`pagetext::inline_job_with_fonts` and `preview::edit_job`) and a
//! finished block (`preview::job`).
#![cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]

use std::sync::Arc;

use egui::text::Galley;
use egui_kittest::Harness;
use notecraft_formats::markdown::{Script, Span};
use notecraft_model::Dir;
use notecraft_ui_egui::{fonts, pagetext, preview, theme::Theme};

/// The family a page names, as the font picker writes it into a span.
const BENGALI: &str = "Noto Sans Bengali";
/// "Amar nam" (my name) in Bengali script.
const WORDS: &str = "আমার নাম";

/// A harness with NoteCraft's fonts, and Noto Sans Bengali registered as a page font, through
/// the same code that registers a font found on the computer.
fn harness() -> Harness<'static> {
    let mut h = Harness::builder().with_size(egui::vec2(800.0, 200.0)).build_ui(|ui| fonts::install_once(ui.ctx()));
    h.run();
    let mut definitions = h.ctx.fonts(|f| f.definitions().clone());
    let face = Arc::new(egui::FontData::from_static(include_bytes!("../../../assets/fonts/NotoSansBengali.ttf")));
    fonts::system::insert_face_arc(&mut definitions, BENGALI, face).expect("the family is registered");
    h.ctx.set_fonts(definitions);
    h.run();
    h
}

/// Every glyph of `part` (by its characters) with its baseline, from the first row.
fn baselines(galley: &Galley, part: &str) -> Vec<f32> {
    let row = galley.rows.first().expect("one row");
    let wanted: Vec<char> = part.chars().filter(|c| !c.is_whitespace()).collect();
    row.glyphs.iter().filter(|g| wanted.contains(&g.chr)).map(|g| g.pos.y).collect()
}

fn one(galley: &Galley, part: &str) -> f32 {
    let ys = baselines(galley, part);
    assert!(!ys.is_empty(), "the row has the glyphs of {part:?}");
    assert!(ys.iter().all(|y| *y == ys[0]), "the glyphs of {part:?} share a baseline: {ys:?}");
    ys[0]
}

/// Every glyph's line box (its font's ascent to its descent) fits inside its row. This checks
/// the metric boxes, not the ink: a glyph that draws past its own font's box is not caught.
fn boxes_fit(galley: &Galley) {
    for row in &galley.rows {
        let height = row.row.size.y;
        for g in &row.row.glyphs {
            let top = g.pos.y - g.font_ascent;
            assert!(top >= -0.5, "{:?} starts above its row: top {top}", g.chr);
            assert!(top + g.font_height <= height + 0.5, "{:?} ends below its row: {} > {height}", g.chr, top + g.font_height);
        }
    }
}

fn span(text: &str, family: Option<&str>) -> Span {
    Span { text: text.to_owned(), font_family: family.map(str::to_owned), ..Span::default() }
}

#[test]
fn the_two_faces_really_differ_where_the_bug_shows() {
    // Without a difference in descent there would be nothing to test: the bug is invisible
    // between two faces whose boxes sit the same way on the baseline.
    let h = harness();
    let (latin, bengali) = h.ctx.fonts_mut(|f| {
        let mut m = |family: egui::FontFamily| {
            let galley = f.layout_job(egui::text::LayoutJob::simple_singleline("x".into(), egui::FontId::new(20.0, family), egui::Color32::WHITE));
            let g = galley.rows[0].row.glyphs[0];
            (g.font_height - g.font_ascent).round() as i32
        };
        (m(egui::FontFamily::Proportional), m(fonts::named_family(BENGALI)))
    });
    assert_ne!(latin, bengali, "the interface face and Noto Sans Bengali have different descents");
}

#[test]
fn a_word_in_another_font_stands_on_the_same_baseline_in_the_block_being_written() {
    let t = Theme::DEFAULT.tokens();
    let h = harness();
    let text = format!("Hello <span style=\"font-family: {BENGALI}\">{WORDS}</span> world");
    let mut galley = None;
    let mut frame = h.ctx.run_ui(egui::RawInput::default(), |ui| {
        let job = pagetext::inline_job_with_fonts(ui.ctx(), &text, 20.0, false, &t, 1000.0, Some(Dir::Ltr));
        assert!(job.sections.iter().any(|s| s.format.font_id.family == fonts::named_family(BENGALI)), "the span is laid out in the page's font");
        galley = Some(ui.ctx().fonts_mut(|f| f.layout_job(job)));
    });
    frame.textures_delta.clear();
    let galley = galley.expect("laid out");
    assert_eq!(galley.rows.len(), 1);
    assert_eq!(one(&galley, "Helo"), one(&galley, WORDS), "English and Bengali share one baseline");
    assert_eq!(one(&galley, "Helo"), one(&galley, "world"));
    boxes_fit(&galley);
}

#[test]
fn a_word_in_another_font_stands_on_the_same_baseline_on_the_finished_page() {
    let t = Theme::DEFAULT.tokens();
    let h = harness();
    let spans = [span("Hello ", None), span(WORDS, Some(BENGALI)), span(" world", None)];
    let mut laid = Vec::new();
    let mut frame = h.ctx.run_ui(egui::RawInput::default(), |ui| {
        let finished = preview::job(ui, &spans, 20.0, t.text, &t, Some(Dir::Ltr));
        let editing = preview::edit_job(ui, &spans, 20.0, t.text, &t, Some(Dir::Ltr), 1000.0);
        for job in [finished, editing] {
            laid.push(ui.ctx().fonts_mut(|f| f.layout_job(job)));
        }
    });
    frame.textures_delta.clear();
    for galley in &laid {
        assert_eq!(galley.rows.len(), 1);
        assert_eq!(one(galley, "Helo"), one(galley, WORDS), "English and Bengali share one baseline");
        boxes_fit(galley);
    }
    assert_eq!(one(&laid[0], WORDS), one(&laid[1], WORDS), "writing in a block does not move its words");
}

#[test]
fn a_line_in_one_font_is_laid_out_as_before() {
    // One family, two sizes: the smaller run is bottom-aligned, as egui always did it. That
    // is what makes a subscript drop and it must not change.
    let t = Theme::DEFAULT.tokens();
    let h = harness();
    let spans = [span("Big ", None), Span { font_size: Some(7), ..span("small", None) }];
    let mut galley = None;
    let mut frame = h.ctx.run_ui(egui::RawInput::default(), |ui| {
        let job = preview::job(ui, &spans, 20.0, t.text, &t, Some(Dir::Ltr));
        galley = Some(ui.ctx().fonts_mut(|f| f.layout_job(job)));
    });
    frame.textures_delta.clear();
    let galley = galley.expect("laid out");
    let row = &galley.rows[0].row;
    let big = row.glyphs.iter().find(|g| g.chr == 'B').expect("B");
    let small = row.glyphs.iter().find(|g| g.chr == 's').expect("s");
    let bottom = |g: &egui::epaint::text::Glyph| g.pos.y - g.font_ascent + g.line_height;
    assert_eq!(row.size.y, big.line_height.round(), "the row is as tall as its tallest font");
    assert!((bottom(big) - row.size.y).abs() <= 0.5, "the big run sits on the row's bottom");
    assert!((bottom(small) - row.size.y).abs() <= 0.5, "so does the small one, so it sits a little lower");
    assert!(small.pos.y > big.pos.y, "a smaller run in the same font still sits a little lower");
}

#[test]
fn scripts_keep_their_place_next_to_another_font() {
    let t = Theme::DEFAULT.tokens();
    let h = harness();
    let spans = [
        span("H", None),
        Span { script: Some(Script::Subscript), ..span("2", None) },
        span("O ", None),
        span(WORDS, Some(BENGALI)),
        span(" x", None),
        Span { script: Some(Script::Superscript), ..span("3", None) },
    ];
    let mut galley = None;
    let mut frame = h.ctx.run_ui(egui::RawInput::default(), |ui| {
        let job = preview::job(ui, &spans, 20.0, t.text, &t, Some(Dir::Ltr));
        galley = Some(ui.ctx().fonts_mut(|f| f.layout_job(job)));
    });
    frame.textures_delta.clear();
    let galley = galley.expect("laid out");
    let base = one(&galley, "HOx");
    assert_eq!(base, one(&galley, WORDS), "Bengali stands on the line's baseline");
    assert!(one(&galley, "2") > base, "the subscript still drops below the baseline");
    assert!(one(&galley, "3") < base, "the superscript still rises above it");
    boxes_fit(&galley);
}

/// A row of English at `latin` points, a Bengali word at `bengali` points and, first, a small
/// centre-aligned letter, laid out as one unwrapped row.
fn mixed_row(h: &Harness<'static>, latin: f32, bengali: f32) -> std::sync::Arc<Galley> {
    let mut job = egui::text::LayoutJob::default();
    let format = |size: f32, family: egui::FontFamily, valign: egui::Align| egui::TextFormat {
        font_id: egui::FontId::new(size, family),
        valign,
        ..Default::default()
    };
    job.append("c", 0.0, format(10.0, egui::FontFamily::Proportional, egui::Align::Center));
    job.append("Hello ", 0.0, format(latin, egui::FontFamily::Proportional, egui::Align::BOTTOM));
    job.append(WORDS, 0.0, format(bengali, fonts::named_family(BENGALI), egui::Align::BOTTOM));
    h.ctx.fonts_mut(|f| f.layout_job(job))
}

/// The tallest line box in the first row: the height the row had before #1092.
fn tallest_box(galley: &Galley) -> f32 {
    galley.rows[0].row.glyphs.iter().map(|g| g.line_height).fold(0.0, f32::max).round()
}

#[test]
fn a_row_made_taller_by_the_shared_baseline_reports_that_height() {
    // When the other font stands lower or higher than the reference font's box reaches, the
    // row grows. The size egui is asked for before it lays a widget out must grow with it, or
    // the bottom of the row would be cut off.
    let h = harness();
    let mut grew = 0;
    for (latin, bengali) in [(20.0, 20.0), (30.0, 20.0), (40.0, 20.0), (20.0, 30.0), (20.0, 14.0), (14.0, 20.0)] {
        let galley = mixed_row(&h, latin, bengali);
        assert_eq!(galley.rows.len(), 1);
        assert_eq!(galley.intrinsic_size().y, galley.size().y, "{latin}/{bengali}: the reported height is the drawn height");
        if galley.size().y > tallest_box(&galley) {
            grew += 1;
        }
        boxes_fit(&galley);
    }
    assert!(grew > 0, "at least one of the rows is made taller, or the test proves nothing");
}

#[test]
fn a_centre_aligned_section_keeps_its_place_when_the_row_grows() {
    // A centre-aligned section is not part of the shared baseline: it is centred in the height
    // the row had without it, as before #1092, even when the shared baseline adds height.
    let h = harness();
    let galley = mixed_row(&h, 30.0, 20.0);
    let height = tallest_box(&galley);
    assert!(galley.size().y > height, "this row is made taller: {} > {height}", galley.size().y);
    let c = galley.rows[0].row.glyphs[0];
    assert_eq!(c.chr, 'c');
    let expected =
        (c.font_face_ascent + 0.5 * (height - c.line_height) + 0.5 * (c.line_height - c.font_height) + 0.5 * (c.font_height - c.font_face_height))
            .round();
    assert_eq!(c.pos.y, expected, "centred in the row's height before the shared baseline");
}

#[test]
fn a_tall_superscript_grows_the_line_and_leaves_the_words_where_they_were() {
    // A large top-aligned run sets the row's height, and a smaller Bengali word reaches below
    // the English line box. The English stays exactly where egui put it before #1092, on the
    // line's baseline, and the line grows to fit the Bengali, as Word does, rather than lifting
    // the English to make room.
    let h = harness();
    let mut job = egui::text::LayoutJob::default();
    let format = |size: f32, family: egui::FontFamily, valign: egui::Align| egui::TextFormat {
        font_id: egui::FontId::new(size, family),
        valign,
        ..Default::default()
    };
    job.append("X", 0.0, format(60.0, egui::FontFamily::Proportional, egui::Align::TOP));
    job.append("Hello ", 0.0, format(30.0, egui::FontFamily::Proportional, egui::Align::BOTTOM));
    job.append(WORDS, 0.0, format(20.0, fonts::named_family(BENGALI), egui::Align::BOTTOM));
    let galley = h.ctx.fonts_mut(|f| f.layout_job(job));
    let height = tallest_box(&galley);
    assert!(galley.size().y > height, "the line grows: {} > {height}", galley.size().y);
    let e = galley.rows[0].row.glyphs.iter().find(|g| g.chr == 'H').copied().expect("H");
    let before =
        (e.font_face_ascent + (height - e.line_height) + 0.5 * (e.line_height - e.font_height) + 0.5 * (e.font_height - e.font_face_height)).round();
    assert_eq!(e.pos.y, before, "the English stands where it stood before #1092");
    assert_eq!(galley.intrinsic_size().y, galley.size().y);
    boxes_fit(&galley);
}
