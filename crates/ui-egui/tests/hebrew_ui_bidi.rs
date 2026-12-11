//! Regression for #857: measure actual painted glyph positions in the Hebrew window.
use egui::{Rect, Shape, pos2, vec2};
use notecraft_engine::{Session, sample::create_sample};
use notecraft_store::{Settings, testing::TempDir};
use notecraft_ui_egui::{LOGO_PNG, NoteCraftApp, theme::Theme};

fn visit(shape: &Shape, f: &mut impl FnMut(&egui::epaint::TextShape)) {
    match shape {
        Shape::Text(t) => f(t),
        Shape::Vec(shapes) => {
            for shape in shapes {
                visit(shape, f);
            }
        }
        _ => {}
    }
}

#[test]
fn hebrew_interface_labels_read_right_to_left() {
    let dir = TempDir::new("hebrew-ui-bidi");
    let settings = Settings::at(dir.path().join("settings.toml"));
    settings.set("privacy_welcome_seen", "true").expect("settings");
    settings.set("ui_language", "he").expect("language");
    let mut session = Session::new(&dir.path().join("notebooks"), settings).expect("session");
    create_sample(&mut session, Some(LOGO_PNG)).expect("sample");
    session.refresh();
    let mut app = NoteCraftApp::new(session);
    app.set_frameless(true);
    app.set_redact_paths(true);
    app.set_theme(Theme::parse("light-default").expect("theme"));
    let ctx = egui::Context::default();
    let frame = || egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0))), ..Default::default() };
    for _ in 0..6 {
        let mut warmup = ctx.run_ui(frame(), |ui| app.show(ui));
        warmup.textures_delta.clear();
    }
    let mut out = ctx.run_ui(frame(), |ui| app.show(ui));
    out.textures_delta.clear();
    // Actual text shapes, not the translation strings or a mock widget.
    let cases = [
        ("הוסף דף", 'ה', 'ד', Rect::from_min_max(pos2(245.0, 175.0), pos2(480.0, 255.0))),
        ("הערות מהירות", 'ע', 'מ', Rect::from_min_max(pos2(0.0, 240.0), pos2(245.0, 355.0))),
        ("חפש בכל הדפים", 'ח', 'ד', Rect::from_min_max(pos2(800.0, 0.0), pos2(1090.0, 45.0))),
    ];
    let mut failures = Vec::new();
    for (label, first, last, region) in cases {
        let mut a = None;
        let mut b = None;
        for shape in &out.shapes {
            visit(&shape.shape, &mut |t| {
                let text = t.galley.text();
                if !(text == label || label.split_whitespace().any(|word| word == text || word.trim_end_matches('.') == text)) {
                    return;
                }
                for row in &t.galley.rows {
                    for glyph in &row.glyphs {
                        let p = t.pos + row.pos.to_vec2() + glyph.pos.to_vec2();
                        if !region.contains(p) {
                            continue;
                        }
                        if glyph.chr == first {
                            a = Some(p.x);
                        }
                        if glyph.chr == last {
                            b = Some(p.x);
                        }
                    }
                }
            });
        }
        println!("{label}: first={a:?}, last={b:?}");
        if !matches!((a, b), (Some(x), Some(y)) if x > y) {
            failures.push((label, a, b));
        }
    }
    assert!(failures.is_empty(), "Wrong visual order or missing text: {failures:?}");
}

#[test]
fn hebrew_search_popup_and_empty_page_read_right_to_left() {
    let dir = TempDir::new("hebrew-ui-popup-bidi");
    let settings = Settings::at(dir.path().join("settings.toml"));
    settings.set("privacy_welcome_seen", "true").expect("settings");
    settings.set("ui_language", "he").expect("language");
    let mut session = Session::new(&dir.path().join("notebooks"), settings).expect("session");
    create_sample(&mut session, Some(LOGO_PNG)).expect("sample");
    session.refresh();
    let mut app = NoteCraftApp::new(session);
    app.set_frameless(true);
    app.set_redact_paths(true);
    app.set_theme(Theme::parse("light-default").expect("theme"));
    let ctx = egui::Context::default();
    let input = || egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0))), ..Default::default() };
    for _ in 0..6 {
        let mut out = ctx.run_ui(input(), |ui| app.show(ui));
        out.textures_delta.clear();
    }
    let mut home = ctx.run_ui(input(), |ui| app.show(ui));
    home.textures_delta.clear();
    let mut failures = Vec::new();
    let mut check = |frame: &egui::FullOutput, label: &str, first: char, second: char, region: Rect| {
        let mut a = None;
        let mut b = None;
        for shape in &frame.shapes {
            visit(&shape.shape, &mut |t| {
                let text = t.galley.text();
                if !(text == label || label.split_whitespace().any(|word| word == text || word.trim_end_matches('.') == text)) {
                    return;
                }
                for row in &t.galley.rows {
                    for g in &row.glyphs {
                        let p = t.pos + row.pos.to_vec2() + g.pos.to_vec2();
                        if region.contains(p) {
                            if g.chr == first {
                                a = Some(p.x);
                            }
                            if g.chr == second {
                                b = Some(p.x);
                            }
                        }
                    }
                }
            });
        }
        println!("{label}: first={a:?}, second={b:?}");
        if !matches!((a, b), (Some(x), Some(y)) if x > y) {
            failures.push((label.to_owned(), a, b));
        }
    };
    check(&home, "הערות כתיקיות רגילות. פתח דף, או צור מחברת כדי להתחיל.", 'ע', 'ק', Rect::from_min_max(pos2(500.0, 400.0), pos2(1440.0, 600.0)));
    let ribbon = Rect::from_min_max(pos2(0.0, 60.0), pos2(720.0, 170.0));
    check(&home, "לוח ההעתקה", 'ל', 'ק', ribbon);
    check(&home, "טקסט בסיסי", 'ק', 'ב', ribbon);
    check(&home, "מברשת עיצוב", 'ר', 'ע', ribbon);
    ctx.memory_mut(|m| m.request_focus(egui::Id::unique(("page-search", egui::ViewportId::ROOT))));
    for _ in 0..5 {
        let mut out = ctx.run_ui(input(), |ui| app.show(ui));
        out.textures_delta.clear();
    }
    let mut popup = ctx.run_ui(input(), |ui| app.show(ui));
    popup.textures_delta.clear();
    let region = Rect::from_min_max(pos2(800.0, 35.0), pos2(1440.0, 210.0));
    check(&popup, "כל המחברות", 'כ', 'ב', region);
    check(&popup, "מילים שנאמרו", 'ל', 'ש', region);
    check(&popup, "הקלידו כדי למצוא הערות.", 'ק', 'ע', region);
    assert!(failures.is_empty(), "Wrong popup or welcome visual order: {failures:?}");
}

#[test]
fn mixed_interface_labels_have_visually_correct_brackets() {
    use notecraft_ui_egui::{bidi, fonts};
    let ctx = egui::Context::default();
    let mut warmup = ctx.run_ui(egui::RawInput::default(), |ui| fonts::install_once(ui.ctx()));
    warmup.textures_delta.clear();
    let mut failures = Vec::new();
    for (label, start, end, content) in [
        ("קבוצת מקטעים זו (Work)", '(', ')', "Work"),
        ("גרסה [2.0]", '[', ']', "2.0"),
        ("עברית (בדיקה) סוף", '(', ')', "בדיקה"),
        ("English (עברית) notes", '(', ')', "עברית"),
        ("العربية (Work)", '(', ')', "Work"),
    ] {
        let mut refs = None;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let font = egui::FontId::proportional(14.0);
            let reference = |c: char| {
                let g = ui.fonts_mut(|f| f.layout_no_wrap(c.to_string(), font.clone(), egui::Color32::WHITE));
                g.rows[0].glyphs[0].uv_rect
            };
            refs = Some((reference(start), reference(end)));
            bidi::line_at(ui, ui.painter(), pos2(50.0, 50.0), egui::Align2::LEFT_CENTER, label, 14.0, egui::Color32::WHITE, None);
        });
        out.textures_delta.clear();
        let (open, close) = refs.expect("reference glyphs");
        let mut brackets = Vec::new();
        let mut inner = Vec::new();
        for shape in &out.shapes {
            visit(&shape.shape, &mut |t| {
                for row in &t.galley.rows {
                    for g in &row.glyphs {
                        if g.uv_rect.is_nothing() {
                            continue;
                        }
                        let x = t.pos.x + row.pos.x + g.pos.x;
                        if g.chr == start || g.chr == end {
                            let actual = if g.uv_rect.min == open.min && g.uv_rect.max == open.max {
                                start
                            } else if g.uv_rect.min == close.min && g.uv_rect.max == close.max {
                                end
                            } else {
                                '?'
                            };
                            brackets.push((x, actual));
                            println!("BRACKET {label:?}: logical={:?}, visible={actual}, x={x}, text={:?}", g.chr, t.galley.text());
                        } else if content.contains(g.chr) && !g.chr.is_whitespace() && t.galley.text().contains(content) {
                            inner.push(x);
                        }
                    }
                }
            });
        }
        brackets.sort_by(|a, b| a.0.total_cmp(&b.0));
        println!("ORDER {label:?}: {brackets:?}, content={inner:?}");
        if brackets.len() != 2
            || brackets[0].1 != start
            || brackets[1].1 != end
            || inner.is_empty()
            || !inner.iter().all(|x| *x > brackets[0].0 && *x < brackets[1].0)
        {
            failures.push((label, brackets, inner));
        }
    }
    assert!(failures.is_empty(), "Wrong visible bracket glyphs: {failures:?}");
}
