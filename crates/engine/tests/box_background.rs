//! One box's own paper and colour: set, changed and cleared through `page.box_background`, in both
//! formats, with unknown values and boxes that are not there refused.

use notecraft_engine::{Params, Session};
use notecraft_model::container::BoxColour;
use notecraft_model::{Container, NodeColor, PageFormat};
use notecraft_store::testing::TempDir;
use notecraft_store::{NodeKind, Settings, ops, page};
use std::path::PathBuf;

fn params(p: &[(&str, &str)]) -> Params {
    p.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// A page in `format` with two boxes, one paragraph each.
fn boxed_page(t: &TempDir, format: PageFormat) -> (Session, PathBuf) {
    let root = t.path().join("notebooks");
    std::fs::create_dir_all(&root).expect("root");
    let settings = Settings::at(t.path().join("settings.toml"));
    let nb = ops::create_notebook(&root, "Plans", Some(format), &settings).expect("notebook");
    let sec = ops::create_node(&nb, "Week", NodeKind::Section, None, &settings).expect("section");
    let page_dir = ops::create_node(&sec, "Notes", NodeKind::Page, None, &settings).expect("page");
    let words = match format {
        PageFormat::Html => "<h1>Notes</h1>\n<p>Calendar</p>\n<p>Write here</p>\n",
        PageFormat::Cmgfm => "# Notes\n\nCalendar\n\nWrite here\n",
    };
    page::save_body(&page_dir, words).expect("words");
    let total = notecraft_formats::boxes::read(format, &page::load_page(&page_dir).expect("load").body).0.len();
    assert!(total >= 2, "{format:?}: room for two boxes");
    page::set_containers(&page_dir, &[Container::new(0.0, 0.0, 300.0, total - 1), Container::new(340.0, 0.0, 300.0, 1)]).expect("boxes");
    (Session::new(&root, settings).expect("session"), page_dir)
}

#[test]
fn a_box_background_is_set_changed_and_cleared_in_either_format() {
    for format in PageFormat::ALL {
        let t = TempDir::new("engine-box-background");
        let (mut s, dir) = boxed_page(&t, format);
        let path = dir.to_string_lossy().into_owned();
        s.run("page.box_background", &params(&[("path", &path), ("box", "1"), ("paper", "college"), ("color", "yellow")])).expect("set");
        let boxes = page::containers(&dir).expect("boxes");
        assert_eq!((boxes[1].paper, boxes[1].colour), (Some("college"), Some(BoxColour::Named(NodeColor::Yellow))), "{format:?}");
        assert_eq!((boxes[0].paper, boxes[0].colour), (None, None), "{format:?}: the other box is untouched");

        // Only what is given changes.
        s.run("page.box_background", &params(&[("path", &path), ("box", "1"), ("color", "#D6EBFA")])).expect("recolour");
        let boxes = page::containers(&dir).expect("boxes");
        assert_eq!((boxes[1].paper, boxes[1].colour), (Some("college"), Some(BoxColour::Exact([0xD6, 0xEB, 0xFA]))), "{format:?}");

        // Clear block background: both off, and the box writes as a plain box again.
        s.run("page.box_background", &params(&[("path", &path), ("box", "1"), ("paper", "none"), ("color", "none")])).expect("clear");
        let boxes = page::containers(&dir).expect("boxes");
        assert_eq!((boxes[1].paper, boxes[1].colour), (None, None), "{format:?}");
        let file = notecraft_store::tree::page_file(&dir).expect("a page").1;
        let text = std::fs::read_to_string(file).expect("file");
        assert!(!text.contains("data-paper") && !text.contains("data-color"), "{format:?}: nothing left behind:\n{text}");
    }
}

#[test]
fn a_box_background_refuses_what_it_does_not_know() {
    let t = TempDir::new("engine-box-background-bad");
    let (mut s, dir) = boxed_page(&t, PageFormat::Cmgfm);
    let path = dir.to_string_lossy().into_owned();
    for (key, value) in [("paper", "tartan"), ("color", "crimson"), ("color", "#12"), ("box", "7"), ("box", "one")] {
        let mut p = vec![("path", path.as_str()), ("box", "1"), (key, value)];
        if key == "box" {
            p.remove(1);
        }
        assert!(s.run("page.box_background", &params(&p)).is_err(), "{key}={value} is refused");
    }
    assert!(s.run("page.box_background", &params(&[("path", &path), ("box", "1")])).is_err(), "nothing to change is refused");
    let boxes = page::containers(&dir).expect("boxes");
    assert!(boxes.iter().all(|b| b.paper.is_none() && b.colour.is_none()), "nothing changed");
}
