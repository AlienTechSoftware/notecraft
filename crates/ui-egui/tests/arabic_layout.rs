//! What egui 0.36 does with Arabic, measured rather than assumed, and what NoteCraft has to
//! undo because of it. If one of these tests starts failing, egui has changed underneath us
//! and `char_at` (and `docs/gaps.md`) should be revisited.

use egui_kittest::Harness;
use notecraft_model::Dir;
use notecraft_ui_egui::{fonts, pageedit, pagetext, theme::Theme};

/// A harness with NoteCraft's fonts in it, which is what puts Arabic glyphs there at all.
fn harness() -> Harness<'static> {
    let mut h = Harness::builder().with_size(egui::vec2(600.0, 200.0)).build_ui(|ui| fonts::install_once(ui.ctx()));
    h.run();
    h
}

/// One of the owner's test sentences: plain Arabic, an Arabic-Indic digit, a full stop.
const LINE: &str = "١. هذا اختبار بسيط لعرض الجمل العربية بشكل صحيح.";

#[test]
fn egui_lays_an_arabic_row_out_to_the_left_of_the_origin() {
    let t = Theme::DEFAULT.tokens();
    let h = harness();
    let latin = h.ctx.fonts_mut(|f| f.layout_job(pagetext::inline_job("Hello world", 16.0, false, &t, 400.0, Some(Dir::Ltr))));
    assert_eq!(latin.rect.min.x, 0.0, "a left-to-right row starts at the origin");
    assert!(latin.rect.max.x > 0.0);

    let arabic = h.ctx.fonts_mut(|f| f.layout_job(pagetext::inline_job(LINE, 16.0, false, &t, 400.0, Some(Dir::Rtl))));
    assert!(arabic.rect.max.x <= 0.0, "a right-to-left row ends at the origin: {:?}", arabic.rect);
    assert!(arabic.rect.width() > 100.0);
}

#[test]
fn eguis_cursor_index_counts_glyphs_and_the_advancing_ones_are_the_characters() {
    let t = Theme::DEFAULT.tokens();
    let h = harness();
    let galley = h.ctx.fonts_mut(|f| f.layout_job(pagetext::inline_job(LINE, 16.0, false, &t, 400.0, Some(Dir::Rtl))));
    let row = galley.rows.first().expect("one row");
    let chars = LINE.chars().count();
    assert!(row.glyphs.len() > chars, "shaping makes more glyphs than characters: {} vs {chars}", row.glyphs.len());
    assert_eq!(row.glyphs.iter().filter(|g| g.advance_width > 0.0).count(), chars, "the ones that advance are the characters");

    // Asking egui directly, with the pointer offsets a caller would have, gives the end of
    // the line wherever you click. That is the bug `char_at` works around.
    let naive: Vec<usize> = [0.0f32, 100.0, 200.0].iter().map(|x| galley.cursor_from_pos(egui::vec2(*x, 8.0)).index.0).collect();
    assert!(naive.iter().all(|i| *i > chars), "egui answers past the end of the text: {naive:?}");
}

#[test]
fn a_click_in_an_arabic_line_lands_on_the_character_under_it() {
    let t = Theme::DEFAULT.tokens();
    let h = harness();
    let chars = LINE.chars().count();
    let width = h.ctx.fonts_mut(|f| f.layout_job(pagetext::inline_job(LINE, 16.0, false, &t, 400.0, Some(Dir::Rtl)))).rect.width();
    let at = |fraction: f32| {
        let mut out = 0;
        let mut frame = h.ctx.run_ui(egui::RawInput::default(), |ui| {
            out = pageedit::char_at(ui, LINE, 16.0, false, &t, width, egui::vec2(fraction * width, 8.0), Some(Dir::Rtl));
        });
        frame.textures_delta.clear();
        out
    };
    // A right-to-left line starts at its right edge, so the far right is the first
    // character and the far left is the last.
    assert_eq!(at(1.0), 0, "the right edge is the start of the line");
    assert_eq!(at(0.0), chars, "the left edge is the end of it");
    let middle = at(0.5);
    assert!((chars / 2).abs_diff(middle) <= 3, "the middle of the line is about the middle character: {middle} of {chars}");
    // Monotonic: moving left through the line moves forward through the text.
    let steps: Vec<usize> = (0..=10).map(|i| at(1.0 - i as f32 / 10.0)).collect();
    assert!(steps.windows(2).all(|w| w[0] <= w[1]), "each step left moves forward: {steps:?}");
    assert!(steps.iter().all(|i| *i <= chars), "never past the end: {steps:?}");
}

#[test]
fn latin_hit_testing_is_unchanged() {
    let t = Theme::DEFAULT.tokens();
    let h = harness();
    let text = "Hello world";
    let at = |x: f32| {
        let mut out = 0;
        let mut frame = h.ctx.run_ui(egui::RawInput::default(), |ui| {
            out = pageedit::char_at(ui, text, 16.0, false, &t, 400.0, egui::vec2(x, 8.0), Some(Dir::Ltr));
        });
        frame.textures_delta.clear();
        out
    };
    assert_eq!(at(0.0), 0);
    assert_eq!(at(1000.0), text.chars().count());
    let middle = at(40.0);
    assert!((1..text.chars().count()).contains(&middle), "a click in the middle lands in the middle: {middle}");
}

/// The spike's deciding measurement: does what parley computes line up with what egui draws?
///
/// If the two agree on the width of a run, NoteCraft can let parley say where each run goes
/// and which character a click is on (both of which egui gets wrong for Arabic), while egui
/// keeps drawing the glyphs, which it does correctly inside one run. That is a much smaller
/// piece of work than drawing glyphs ourselves.
#[test]
fn parley_and_egui_agree_on_the_width_of_an_arabic_run() {
    let t = Theme::DEFAULT.tokens();
    let h = harness();
    let mut text = notecraft_text::Text::new();
    for sample in ["مرحبا", "مرحبا بالعالم", LINE] {
        for size in [14.0f32, 16.0, 22.0] {
            let parley = text.layout(sample, size, None).width();
            let egui = h.ctx.fonts_mut(|f| f.layout_job(pagetext::inline_job(sample, size, false, &t, 4000.0, Some(Dir::Rtl)))).rect.width();
            let off = (parley - egui).abs();
            // Both shape with HarfRust and the same bundled face, so what is left is egui
            // rounding each advance to a whole pixel: half a percent over a long sentence.
            // A pixel, plus half a percent over a long sentence. Small enough that parley can
            // say where the runs go and which character a click is on, while egui measures and
            // draws each run as it does today.
            assert!(off <= 1.0 + parley * 0.01, "{sample:?} at {size}: parley {parley:.2}, egui {egui:.2}, off by {off:.2}");
        }
    }
}

/// The point of the whole exercise: a price line with a number in it must read `123`, not
/// `321`. Two things are checked: the painter puts the digits in one left-to-right run
/// between the Arabic, and the page really draws through that painter.
#[test]
fn a_number_inside_an_arabic_line_is_drawn_in_order() {
    use notecraft_formats::markdown;
    use notecraft_ui_egui::bidi;
    let t = Theme::DEFAULT.tokens();
    let line = "السعر 17 ريال";
    assert!(bidi::is_mixed(line), "this is the case egui gets wrong");

    // The digits are one piece, written the way they were typed, and they sit between the
    // two Arabic runs rather than at one end of the line.
    let (drawn, size) = run_in_ui(|ui| bidi::runs(ui, line, &bidi::plain(line, 16.0, &t), 16.0, 400.0, None));
    assert!(size.x > 0.0);
    let digits = drawn.iter().position(|d| d.galley.text().contains("17"));
    let at = digits.unwrap_or(usize::MAX);
    assert!(at != usize::MAX, "the digits are one run: {:?}", drawn.iter().map(|d| d.galley.text().to_string()).collect::<Vec<_>>());
    assert!(at > 0 && at + 1 < drawn.len(), "with Arabic on both sides of it: run {at} of {}", drawn.len());
    assert!(!drawn.iter().any(|d| d.galley.text().contains("71")), "and not reversed");

    // The page draws through it: the same line through the page's own painter is not the
    // picture egui paints by itself, because egui puts the digits the other way round.
    let blocks = markdown::parse(line);
    let page = render(move |ui| {
        notecraft_ui_egui::preview::show(ui, &blocks, std::path::Path::new("."), &Theme::DEFAULT.tokens(), Some(Dir::Rtl), &Default::default());
    });
    let plain_egui = render(move |ui| {
        let t = Theme::DEFAULT.tokens();
        let job = pagetext::inline_job("السعر 17 ريال", 14.5, false, &t, 380.0, Some(Dir::Rtl));
        ui.label(job);
    });
    let differs = page.pixels().zip(plain_egui.pixels()).filter(|(a, b)| a != b).count();
    assert!(differs > 50, "the page does not draw this the way egui would: {differs} pixels differ");
}

/// Runs `f` inside a context that has NoteCraft's fonts, and hands back what it returned.
fn run_in_ui<T>(f: impl FnMut(&egui::Ui) -> T) -> T {
    let ctx = egui::Context::default();
    let mut out = None;
    let mut f = f;
    let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
        fonts::install_once(ui.ctx());
        out = Some(f(ui));
    });
    frame.textures_delta.clear();
    out.unwrap_or_else(|| panic!("the closure ran"))
}

/// Draws into a small offscreen window and hands back the picture.
fn render(draw: impl Fn(&mut egui::Ui) + 'static) -> image::RgbaImage {
    let mut h = Harness::builder().with_size(egui::vec2(420.0, 90.0)).wgpu().build_ui(move |ui| {
        fonts::install_once(ui.ctx());
        draw(ui);
    });
    h.run();
    h.render().expect("render")
}

/// Where `c` is drawn in a one-row layout of `text` at the interface's size: the left edge of
/// the first glyph for it that moves the pen, so a mark or a continuation glyph does not count.
fn x_of(text: &str, c: char) -> f32 {
    run_in_ui(|ui| {
        let galley = ui.painter().layout_no_wrap(text.to_owned(), egui::FontId::proportional(14.0), egui::Color32::WHITE);
        let glyph = galley.rows[0].glyphs.iter().find(|g| g.chr == c && g.advance_width > 0.0);
        glyph.unwrap_or_else(|| panic!("{c:?} is drawn in {text:?}")).pos.x
    })
}

/// Issue #857: the words of an interface label in a right-to-left language read right to left,
/// the first word at the right. The space between two Hebrew words comes from the Latin face, so
/// egui made each word a run of its own and placed the runs left to right, backwards. Each pair
/// is a letter only in the first word and one only in the last, from the catalogs' "Add page".
#[test]
fn the_words_of_a_right_to_left_label_read_right_to_left() {
    for (language, text, first, last) in [
        ("Hebrew", "הוסף דף", 'ה', 'ד'),
        ("Arabic", "إضافة صفحة", 'إ', 'ص'),
        ("Persian", "افزودن صفحه", 'ن', 'ص'),
        ("Urdu", "صفحہ شامل کریں", 'ص', 'ک'),
        ("Hebrew, three words", "חפש בכל הדפים", 'ח', 'ה'),
    ] {
        let (first_x, last_x) = (x_of(text, first), x_of(text, last));
        assert!(first_x > last_x, "{language}: the first word is right of the last ({first_x} vs {last_x}) in {text:?}");
    }
}

/// The change for #857 is only for right-to-left runs: a label in Latin or Devanagari still reads
/// left to right, first word at the left.
#[test]
fn the_words_of_a_left_to_right_label_stay_left_to_right() {
    for (language, text, first, last) in [("English", "Add page", 'A', 'p'), ("Hindi", "पेज जोड़ें", 'प', 'ज')] {
        let (first_x, last_x) = (x_of(text, first), x_of(text, last));
        assert!(first_x < last_x, "{language}: the first word is left of the last ({first_x} vs {last_x}) in {text:?}");
    }
}

/// Issue #857, when a right-to-left label wraps: the first words are on the first row, and each
/// row reads right to left. The empty-page hint, in Hebrew and in Arabic, wrapped narrow.
#[test]
fn a_wrapped_right_to_left_label_starts_on_its_first_row() {
    for (language, text, first, last) in [
        ("Hebrew", "הערות כתיקיות רגילות. פתח דף, או צור מחברת כדי להתחיל.", "הערות", "להתחיל"),
        ("Arabic", "الملاحظات كمجلدات عادية. افتح صفحة، أو أنشئ دفتراً للبدء.", "الملاحظات", "للبدء"),
    ] {
        let rows: Vec<String> = run_in_ui(|ui| {
            let galley = ui.painter().layout(text.to_owned(), egui::FontId::proportional(14.0), egui::Color32::WHITE, 150.0);
            galley.rows.iter().map(|r| r.glyphs.iter().map(|g| g.chr).collect()).collect()
        });
        assert!(rows.len() > 1, "{language}: it wraps: {rows:?}");
        assert!(rows[0].contains(first), "{language}: the first row starts the sentence: {rows:?}");
        assert!(rows.last().is_some_and(|r| r.contains(last)), "{language}: the last row ends it: {rows:?}");
    }
    // And within the first Hebrew row, the first word is at the right.
    let (first_x, second_x) = (x_of("הערות כתיקיות", 'ה'), x_of("הערות כתיקיות", 'כ'));
    assert!(first_x > second_x, "the first word is right of the second ({first_x} vs {second_x})");
}

/// A number in a right-to-left label stays in place and in order: in "page 3 of 5" in Hebrew the
/// words and the numbers read right to left, and "12" is not turned into "21".
#[test]
fn a_number_in_a_right_to_left_label_keeps_its_place_and_its_digits_order() {
    let text = "עמוד 12 מתוך 5";
    let (word, twelve_1, twelve_2, of, five) = (x_of(text, 'ע'), x_of(text, '1'), x_of(text, '2'), x_of(text, 'ת'), x_of(text, '5'));
    assert!(word > twelve_1 && twelve_1 > of && of > five, "right to left: {word} {twelve_1} {of} {five}");
    assert!(twelve_1 < twelve_2, "12 reads left to right");
}

/// An English label with a Hebrew name in it still reads left to right, with the name in place.
#[test]
fn a_left_to_right_label_with_a_hebrew_name_keeps_its_order() {
    let text = "Open הוסף דף now";
    let (open, name_start, name_end, now) = (x_of(text, 'O'), x_of(text, 'ה'), x_of(text, 'ד'), x_of(text, 'w'));
    assert!(open < name_end && name_end < name_start && name_start < now, "{open} {name_end} {name_start} {now}");
}

/// Whether `c`'s glyph in a one-row layout of `text` is drawn mirrored: its texture is read from
/// right to left.
fn mirrored(text: &str, c: char) -> bool {
    run_in_ui(|ui| {
        let galley = ui.painter().layout_no_wrap(text.to_owned(), egui::FontId::proportional(14.0), egui::Color32::WHITE);
        let glyph = galley.rows[0].glyphs.iter().find(|g| g.chr == c).unwrap_or_else(|| panic!("{c:?} is drawn in {text:?}"));
        glyph.uv_rect.min[0] > glyph.uv_rect.max[0]
    })
}

/// Issue #857, brackets: in a Hebrew sentence the brackets round an English phrase read right to
/// left with it, so each is drawn mirrored (UAX #9, L4), the way a Hebrew reader expects. In an
/// English line they are drawn as they are.
#[test]
fn brackets_in_a_right_to_left_label_are_mirrored() {
    let hebrew = "קבוצת מקטעים (Work) חדשה";
    assert!(mirrored(hebrew, '(') && mirrored(hebrew, ')'), "both brackets mirrored in {hebrew:?}");
    let english = "A section group (Work) here";
    assert!(!mirrored(english, '(') && !mirrored(english, ')'), "not mirrored in {english:?}");
    // A mirrored bracket stays inside its own advance, so it does not touch the letter beside it.
    let inside = run_in_ui(|ui| {
        let galley = ui.painter().layout_no_wrap(hebrew.to_owned(), egui::FontId::proportional(14.0), egui::Color32::WHITE);
        galley.rows[0]
            .glyphs
            .iter()
            .filter(|g| g.chr == '(' || g.chr == ')')
            .all(|g| g.uv_rect.offset.x >= 0.0 && g.uv_rect.offset.x + g.uv_rect.size.x <= g.advance_width.max(g.uv_rect.size.x))
    });
    assert!(inside, "each mirrored bracket is drawn inside its advance");
    // And the bracket sits where it belongs: the opening one is at the right of the phrase.
    let (open, close, w) = (x_of(hebrew, '('), x_of(hebrew, ')'), x_of(hebrew, 'W'));
    assert!(open > w && w > close, "( is right of Work and ) left of it: {open} {w} {close}");
}
