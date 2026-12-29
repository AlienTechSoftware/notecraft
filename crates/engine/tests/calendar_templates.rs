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
