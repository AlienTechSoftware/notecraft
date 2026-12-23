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
    for (label, first, last, region) in cases {
        assert_reading_order(&out, label, first, last, region);
    }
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
    assert_reading_order(
        &home,
        "הערות כתיקיות רגילות. פתח דף, או צור מחברת כדי להתחיל.",
        'ע',
        'ק',
        Rect::from_min_max(pos2(500.0, 400.0), pos2(1440.0, 600.0)),
    );
    let ribbon = Rect::from_min_max(pos2(0.0, 60.0), pos2(720.0, 170.0));
    assert_reading_order(&home, "לוח ההעתקה", 'ל', 'ק', ribbon);
    assert_reading_order(&home, "טקסט בסיסי", 'ק', 'ב', ribbon);
    assert_reading_order(&home, "מברשת עיצוב", 'ר', 'ע', ribbon);
    let (request, reply) = notecraft_ui_egui::control::ControlRequest::new("ui.key", serde_json::json!({"key":"F","ctrl":true}));
    app.handle_control(&ctx, request);
    reply.try_recv().expect("control response").expect("focus search");
    for _ in 0..12 {
        let mut next = input();
        next.events.extend(app.take_events());
        let mut out = ctx.run_ui(next, |ui| app.show(ui));
        out.textures_delta.clear();
    }
    let mut popup = ctx.run_ui(input(), |ui| app.show(ui));
    popup.textures_delta.clear();
    let region = Rect::from_min_max(pos2(800.0, 35.0), pos2(1440.0, 210.0));
    assert_reading_order(&popup, "כל המחברות", 'כ', 'ב', region);
    assert_reading_order(&popup, "מילים שנאמרו", 'ל', 'ש', region);
    assert_reading_order(&popup, "הקלידו כדי למצוא הערות.", 'ק', 'ע', region);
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
        let matches = |frame: &egui::FullOutput| {
            let mut brackets = Vec::new();
            let mut inner = Vec::new();
            for shape in &frame.shapes {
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
                            } else if content.contains(g.chr) && !g.chr.is_whitespace() && t.galley.text().contains(content) {
                                inner.push(x);
                            }
                        }
                    }
                });
            }
            brackets.sort_by(|a, b| a.0.total_cmp(&b.0));
            let correct = brackets.len() == 2
                && brackets[0].1 == start
                && brackets[1].1 == end
                && !inner.is_empty()
                && inner.iter().all(|x| *x > brackets[0].0 && *x < brackets[1].0);
            (correct, brackets, inner)
        };
        let reference = |correct: bool| {
            let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
                let font = egui::FontId::proportional(14.0);
                let (left, right) = if correct { (start, end) } else { (end, start) };
                for (x, text) in [(50.0, left.to_string()), (80.0, content.to_owned()), (240.0, right.to_string())] {
                    ui.painter().text(pos2(x, 50.0), egui::Align2::LEFT_CENTER, text, font.clone(), egui::Color32::WHITE);
                }
            });
            frame.textures_delta.clear();
            frame
        };
        assert!(matches(&reference(true)).0, "independent correct bracket reference: {label}");
        assert!(!matches(&reference(false)).0, "reversed bracket reference must fail: {label}");
        let (correct, brackets, inner) = matches(&out);
        if !correct {
            failures.push((label, brackets, inner));
        }
    }
    assert!(failures.is_empty(), "Wrong visible bracket glyphs: {failures:?}");
}

fn controlled_app(label: &str, size: egui::Vec2) -> (TempDir, egui_kittest::Harness<'static, NoteCraftApp>, notecraft_engine::sample::Sample) {
    let dir = TempDir::new(label);
    let settings = Settings::at(dir.path().join("settings.toml"));
    settings.set("privacy_welcome_seen", "true").expect("settings");
    settings.set("ui_language", "he").expect("language");
    let mut session = Session::new(&dir.path().join("notebooks"), settings).expect("session");
    let sample = create_sample(&mut session, Some(LOGO_PNG)).expect("sample");
    session.refresh();
    let mut app = NoteCraftApp::new(session);
    app.set_frameless(true);
    app.set_redact_paths(true);
    app.set_theme(Theme::parse("light-default").expect("theme"));
    let mut h = egui_kittest::Harness::builder()
        .with_size(size)
        .with_accessibility_check(false)
        .build_ui_state(|ui, app: &mut NoteCraftApp| app.show(ui), app);
    settle_control(&mut h);
    (dir, h, sample)
}

fn settle_control(h: &mut egui_kittest::Harness<'_, NoteCraftApp>) {
    for _ in 0..12 {
        let events = h.state_mut().take_events();
        h.input_mut().events.extend(events);
        h.step();
    }
}

fn control(h: &mut egui_kittest::Harness<'_, NoteCraftApp>, method: &str, params: serde_json::Value) {
    let (req, reply) = notecraft_ui_egui::control::ControlRequest::new(method, params);
    let ctx = h.ctx.clone();
    h.state_mut().handle_control(&ctx, req);
    settle_control(h);
    reply.try_recv().expect("control response").expect("control succeeded");
}

fn click_control(h: &mut egui_kittest::Harness<'_, NoteCraftApp>, rect: Rect) {
    control(h, "ui.click", serde_json::json!({"x": rect.center().x, "y": rect.center().y}));
}

fn order_in(frame: &egui::FullOutput, label: &str, first: char, second: char, region: Rect) -> Option<bool> {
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
                    if !region.contains(p) || g.uv_rect.is_nothing() {
                        continue;
                    }
                    if g.chr == first {
                        a = Some(p.x);
                    }
                    if g.chr == second {
                        b = Some(p.x);
                    }
                }
            }
        });
    }
    a.zip(b).map(|(a, b)| a > b)
}

/// The reference is drawn independently, word by word with the native painter.
/// Compare the same visible-glyph relation in the app and in both references;
/// deliberately reversing the reference must be detected by the comparator.
fn assert_reading_order(frame: &egui::FullOutput, label: &str, first: char, last: char, region: Rect) {
    let ctx = egui::Context::default();
    notecraft_ui_egui::fonts::install_once(&ctx);
    let reference = |correct: bool| {
        let mut rendered = ctx.run_ui(egui::RawInput::default(), |ui| {
            let font = egui::FontId::proportional(14.0);
            let words: Vec<_> = label.split_whitespace().collect();
            for (index, word) in words.iter().enumerate() {
                let slot = if correct { words.len() - index - 1 } else { index };
                ui.painter().text(pos2(40.0 + slot as f32 * 100.0, 50.0), egui::Align2::LEFT_CENTER, *word, font.clone(), egui::Color32::WHITE);
            }
        });
        rendered.textures_delta.clear();
        order_in(&rendered, label, first, last, Rect::EVERYTHING)
    };
    let expected = reference(true);
    assert_eq!(expected, Some(true), "independently rendered reference: {label}");
    assert_eq!(reference(false), Some(false), "wrong-order reference must fail: {label}");
    assert_eq!(order_in(frame, label, first, last, region), expected, "actual rendered label: {label}");
}

#[test]
fn narrow_hebrew_search_hint_does_not_enlarge_the_field() {
    use egui_kittest::kittest::Queryable as _;
    use serde_json::json;
    let mut smallest = f32::INFINITY;
    // Search now wraps before it can collide with Quick Access. Cover both
    // sides of that transition, including a narrow field on a shared row.
    for width in [320.0, 480.0, 505.0, 506.0, 510.0, 520.0, 530.0, 540.0, 550.0, 560.0, 599.0, 600.0, 640.0, 650.0, 800.0] {
        let (_dir, mut h, _) = controlled_app("narrow-search-bidi", vec2(width, 760.0));
        let field = |h: &egui_kittest::Harness<'_, NoteCraftApp>| {
            h.ctx.read_response(egui::Id::unique(("page-search", egui::ViewportId::ROOT))).expect("search field").rect
        };
        let empty = field(&h);
        let arrow = h.get_by_label(&notecraft_ui_egui::i18n::format_message_id("ui.customize_quick_access_toolbar", &[])).rect();
        assert!(!arrow.intersects(empty) && empty.width() >= 90.0 && empty.right() <= width, "width {width}: {arrow:?} {empty:?}");
        click_control(&mut h, empty);
        control(&mut h, "ui.text", json!({"text":"x"}));
        let typed = field(&h);
        smallest = smallest.min(typed.width());
        assert!(
            (empty.width() - typed.width()).abs() <= 0.5 && empty.min.distance(typed.min) <= 0.5,
            "width {width}: empty {empty:?}, typed {typed:?}"
        );
    }
    assert!(smallest <= 120.0, "exercise a narrow inline hint, got {smallest}");
}

#[test]
fn long_hebrew_search_scope_wraps_inside_the_popup() {
    use egui_kittest::kittest::Queryable;
    use serde_json::json;
    let (_dir, mut h, sample) = controlled_app("long-search-scope-bidi", vec2(1440.0, 900.0));
    let group = sample.html_page.parent().expect("section").parent().expect("group");
    let name = "קבוצת מחקר ופיתוח ארוכה במיוחד ".repeat(6).trim().to_owned();
    control(&mut h, "engine.execute", json!({"command":"node.title","params":{"path":group.to_string_lossy(),"title":name}}));
    // Renaming renamed the group's folder too (issue #1093); the page is under it now.
    let moved = group.parent().expect("notebook").join(notecraft_model::names::slug(&name));
    let page = moved.join(sample.html_page.strip_prefix(group).expect("page in group"));
    control(&mut h, "ui.open", json!({"path":page.to_string_lossy()}));
    control(&mut h, "ui.key", json!({"key":"F","ctrl":true}));
    let label = notecraft_ui_egui::i18n::format_message_id("ui.this_section_group_name", &[("name", &name)]);
    let group_button = h.get_by_label(&label).rect();
    let single = h.get_by_label("כל המחברות").rect();
    assert!(
        group_button.width() <= 420.5 && group_button.height() > single.height() + 1.0,
        "long group {group_button:?}, single-line button {single:?}"
    );
    // A search with a query stays open when focus moves from the text field to a scope
    // button. Check the wrapped button again in that state, then select the group.
    control(&mut h, "ui.text", json!({"text":"Project"}));
    let group_button = h.get_by_label(&label).rect();
    assert!(group_button.width() <= 420.5 && group_button.height() > single.height() + 1.0);
    click_control(&mut h, group_button);
    // Click is still on the original button, not a replacement interaction.
    let (req, reply) = notecraft_ui_egui::control::ControlRequest::new("ui.inspect", json!({}));
    let ctx = h.ctx.clone();
    h.state_mut().handle_control(&ctx, req);
    let state = reply.try_recv().expect("inspect").expect("inspect result");
    assert_eq!(state.pointer("/search/scope").and_then(serde_json::Value::as_str), Some("group"));
}

#[test]
fn hebrew_screen_clipping_popup_row_reads_right_to_left() {
    use egui_kittest::kittest::Queryable;
    use serde_json::json;
    let (_dir, mut h, sample) = controlled_app("hebrew-clip-popup", vec2(1800.0, 900.0));
    control(&mut h, "ui.open", json!({"path":sample.html_page.to_string_lossy()}));
    let insert = h.get_by_label("הוספה").rect();
    click_control(&mut h, insert);
    let options = notecraft_ui_egui::i18n::format_message_id("ui.name_options", &[("name", "צילום אזור במסך")]);
    let arrow = h.get_by_label(&options).rect();
    click_control(&mut h, arrow);
    let label = "צלם אזור במסך";
    let row = h.get_by_label(label).rect();
    assert_reading_order(h.output(), label, 'צ', 'מ', row);
}

#[test]
fn live_dictation_label_reads_right_to_left() {
    use notecraft_ui_egui::{fonts, i18n, ribbon};
    let ctx = egui::Context::default();
    fonts::install_once(&ctx);
    let previous = i18n::current_code();
    i18n::set_current("he");
    let mut out =
        ctx.run_ui(egui::RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0))), ..Default::default() }, |ui| {
            ribbon::tab_strip(
                ui,
                "Home",
                false,
                false,
                ribbon::Display { collapsed: false, layout: ribbon::Layout::Classic, compact: false, full_screen: false, qat_hidden: false },
                ribbon::Mic::Live,
                &Theme::DEFAULT.tokens(),
                &mut Vec::new(),
            );
        });
    i18n::set_current(&previous);
    out.textures_delta.clear();
    assert_reading_order(&out, "סיים הכתבה", 'ס', 'כ', Rect::EVERYTHING);
}
