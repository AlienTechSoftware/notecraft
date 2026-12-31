//! A calendar page started from a template takes its month, week start, colours and layout
//! from the command, and refuses ones it does not know.

use notecraft_engine::{Output, Params, Session};
use notecraft_store::testing::TempDir;
use notecraft_store::{NodeKind, Settings, ops, page};
use std::path::PathBuf;

fn params(p: &[(&str, &str)]) -> Params {
    p.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn section(t: &TempDir) -> (Session, PathBuf) {
    let root = t.path().join("notebooks");
    std::fs::create_dir_all(&root).expect("root");
    let settings = Settings::at(t.path().join("settings.toml"));
    let nb = ops::create_notebook(&root, "Plans", None, &settings).expect("notebook");
    let sec = ops::create_node(&nb, "Year", NodeKind::Section, None, &settings).expect("section");
    (Session::new(&root, settings).expect("session"), sec)
}

#[test]
fn a_calendar_takes_its_month_colours_and_layout_from_the_command() {
    let t = TempDir::new("engine-calendar");
    let (mut s, sec) = section(&t);
    let parent = sec.to_string_lossy().into_owned();
    let out = s
        .run(
            "page.from_template",
            &params(&[
                ("parent", &parent),
                ("template", "builtin:monthly-calendar"),
                ("year", "2027"),
                ("month", "2"),
                ("week_start", "1"),
                ("style", "berry"),
                ("layout", "side"),
                ("size", "large"),
            ]),
        )
        .expect("made");
    let Output::Path(made) = out else { panic!("a path, got {out:?}") };
    let body = page::load_page(&made).expect("load").body;
    assert!(body.contains("February 2027") && body.contains("March 2027"), "{body}");
    assert!(body.contains("Mon | Tue | Wed | Thu | Fri | Sat | Sun") || body.contains("<th>Mon</th>"), "weeks from Monday: {body}");
    assert_eq!(page::containers(&made).expect("boxes").len(), 2, "side by side");
    let cols = page::table_columns(&made).expect("layout");
    assert!(!cols.is_empty(), "coloured and sized");
    assert!(
        (0..20).filter_map(|b| cols.of(b)).all(|w| (w[0] - 60.0).abs() <= 1.0),
        "compact months beside the notes: 48 points a day made 25% wider"
    );
}

#[test]
fn a_calendar_refuses_options_it_does_not_know() {
    let t = TempDir::new("engine-calendar-bad");
    let (mut s, sec) = section(&t);
    let parent = sec.to_string_lossy().into_owned();
    for (key, value) in
        [("style", "neon"), ("layout", "spiral"), ("month", "13"), ("week_start", "7"), ("year", "soon"), ("first_month", "0"), ("size", "huge")]
    {
        let got = s.run("page.from_template", &params(&[("parent", &parent), ("template", "builtin:yearly-calendar"), (key, value)]));
        assert!(got.is_err(), "{key}={value} is refused");
    }
}

/// Insert > Month Calendar and Year Calendar (owner, 2026-12-29): a calendar put into a page that
/// is already there, after the block given or at the end.
#[test]
fn a_calendar_goes_into_a_page_that_is_already_there() {
    let t = TempDir::new("engine-calendar-insert");
    let (mut s, sec) = section(&t);
    let parent = sec.to_string_lossy().into_owned();
    let Ok(Output::Path(made)) = s.run("node.create", &params(&[("parent", &parent), ("kind", "page"), ("title", "Plans")])) else {
        panic!("a page")
    };
    let path = made.to_string_lossy().into_owned();
    let before = page::load_page(&made).expect("load").body;
    s.run("page.insert_calendar", &params(&[("path", &path), ("kind", "month"), ("year", "2027"), ("month", "3"), ("style", "berry")]))
        .expect("a month");
    let body = page::load_page(&made).expect("load").body;
    assert!(body.contains("March 2027") && body.len() > before.len(), "{body}");
    assert!(
        (0..20).filter_map(|b| page::table_columns(&made).expect("layout").of(b).map(|w| w[0])).any(|w| (w - 48.0).abs() <= 1.0),
        "a compact month"
    );
    s.run("page.insert_calendar", &params(&[("path", &path), ("kind", "year"), ("year", "2027"), ("first_month", "4"), ("after", "0")]))
        .expect("a year");
    let body = page::load_page(&made).expect("load").body;
    assert!(body.contains("Fiscal year 2027-28") && body.find("Fiscal year") < body.find("March 2027"), "the year after the first block: {body}");
    for bad in [("kind", "week"), ("after", "many"), ("month", "13")] {
        let mut p = vec![("path", path.as_str()), ("kind", "month")];
        p.retain(|(k, _)| *k != bad.0);
        p.push(bad);
        assert!(s.run("page.insert_calendar", &params(&p)).is_err(), "{bad:?} is refused");
    }
}

/// Insert > Object's command: code, a diagram, a chart or an equation, into a page that is there.
#[test]
fn an_object_goes_into_a_page_that_is_already_there() {
    let t = TempDir::new("engine-object-insert");
    let (mut s, sec) = section(&t);
    let parent = sec.to_string_lossy().into_owned();
    let Ok(Output::Path(made)) = s.run("node.create", &params(&[("parent", &parent), ("kind", "page"), ("title", "Objects")])) else {
        panic!("a page")
    };
    let path = made.to_string_lossy().into_owned();
    s.run("page.insert_object", &params(&[("path", &path), ("kind", "pie")])).expect("a pie chart");
    s.run("page.insert_object", &params(&[("path", &path), ("kind", "equation"), ("after", "0")])).expect("an equation");
    let body = page::load_page(&made).expect("load").body;
    assert!(body.contains("pie title") && body.contains("\\frac{-b"), "both are in the page: {body}");
    assert!(body.find("\\frac{-b") < body.find("pie title"), "the equation after the first block: {body}");
    for bad in [("kind", "picture"), ("after", "many")] {
        let mut p = vec![("path", path.as_str()), ("kind", "code")];
        p.retain(|(k, _)| *k != bad.0);
        p.push(bad);
        assert!(s.run("page.insert_object", &params(&p)).is_err(), "{bad:?} is refused");
    }
}
