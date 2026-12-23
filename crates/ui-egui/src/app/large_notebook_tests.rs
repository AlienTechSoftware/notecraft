//! The window over a section of many pages: what a frame looks at, draws and reads, counted. None
//! of it may grow with the pages out of view.

use super::*;
use notecraft_store::ops;
use notecraft_store::testing::TempDir;

const PAGES: usize = 400;

struct Large {
    t: TempDir,
    section: PathBuf,
    other: PathBuf,
}

impl Large {
    fn page(&self, n: usize) -> PathBuf {
        self.section.join(format!("page-{n:04}"))
    }
}

fn write_page(dir: &Path, n: usize) {
    std::fs::create_dir_all(dir).expect("page folder");
    let front = format!("id: page{n:04}\ntitle: \"Page {n}\"\norder: {}\nupdated: 2026-01-01T00:00:00Z", n * 10 + 10);
    std::fs::write(dir.join("index.md"), format!("---\n{front}\n---\n\nWords of page {n}.\n")).expect("page file");
}

/// A notebook with a section of four hundred pages and one of two.
fn large(name: &str) -> (Large, NoteCraftApp) {
    let t = TempDir::new(name);
    let settings = notecraft_store::Settings::at(t.path().join("settings.toml"));
    settings.set("privacy_welcome_seen", "true").expect("settings");
    let root = t.path().join("notebooks");
    let notebook = ops::create_notebook(&root, "Large", None, &settings).expect("notebook");
    let section = ops::create_node(&notebook, "Many", NodeKind::Section, None, &settings).expect("section");
    let other = ops::create_node(&notebook, "Few", NodeKind::Section, None, &settings).expect("section");
    for n in 0..PAGES {
        write_page(&section.join(format!("page-{n:04}")), n);
    }
    for n in 0..2 {
        write_page(&other.join(format!("few-{n}")), 9000 + n);
    }
    // Written a while ago, as settings mostly were.
    let old = std::time::SystemTime::now() - Duration::from_secs(60);
    for file in [settings.path(), &notebook.join("_node.toml")] {
        std::fs::File::options().write(true).open(file).and_then(|f| f.set_modified(old)).expect("time");
    }
    let session = Session::new(&root, settings).expect("session");
    let root = session.root().to_path_buf();
    let within = |p: &Path| root.join(p.strip_prefix(t.path().join("notebooks")).expect("inside"));
    let (section, other) = (within(&section), within(&other));
    (Large { t, section, other }, NoteCraftApp::new(session))
}

/// The window drawn without a screen reader, as it mostly is.
struct Bare {
    ctx: Context,
    app: NoteCraftApp,
    time: f64,
}

impl Bare {
    fn new(app: NoteCraftApp) -> Bare {
        let mut bare = Bare { ctx: Context::default(), app, time: 0.0 };
        for _ in 0..6 {
            bare.frame(Vec::new());
        }
        bare
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1400.0, 800.0))),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        self.ctx.run_ui(input, |ui| app.show(ui)).drop_without_applying_deltas();
    }

    /// A page is read away from the window, and on a busy computer is not in by the next frame.
    fn until_opened(&mut self) {
        let end = Instant::now() + Duration::from_secs(20);
        self.frame(Vec::new());
        while self.app.opening.is_some() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
            self.frame(Vec::new());
        }
    }

    fn key(&mut self, key: Key) {
        let event = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        self.frame(vec![event(true)]);
        self.frame(vec![event(false)]);
    }

    /// Where the row of `page` was drawn in the last frame, if it was.
    fn row(&self, page: &Path) -> Option<egui::Rect> {
        let id = Id::new(("drawn-row", page));
        let (pass, rect) = self.ctx.data(|d| d.get_temp::<(u64, egui::Rect)>(id))?;
        (pass + 1 >= self.ctx.cumulative_pass_nr()).then_some(rect)
    }

    fn rows_drawn(&mut self) -> usize {
        let before = ROWS_DRAWN.with(std::cell::Cell::get);
        self.frame(Vec::new());
        ROWS_DRAWN.with(std::cell::Cell::get) - before
    }
}

#[test]
fn a_frame_draws_the_rows_in_view_and_not_the_others() {
    let (large, mut app) = large("large-rows");
    app.open_path(&large.page(0).to_string_lossy());
    let mut w = Bare::new(app);
    let drawn = w.rows_drawn();
    assert!(w.row(&large.page(0)).is_some() && w.row(&large.page(10)).is_some(), "the first pages are in view");
    assert!(w.row(&large.page(200)).is_none(), "one far below is not");
    assert!(drawn < 60, "{drawn} rows were drawn of {PAGES} pages");
}

#[test]
fn a_page_opened_far_down_the_list_is_scrolled_to() {
    let (large, mut app) = large("large-reveal");
    app.open_path(&large.page(0).to_string_lossy());
    let mut w = Bare::new(app);
    w.app.open_path(&large.page(300).to_string_lossy());
    for _ in 0..60 {
        w.frame(Vec::new());
    }
    let row = w.row(&large.page(300)).expect("its row is drawn");
    assert!(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1400.0, 800.0)).contains_rect(row), "and in view: {row:?}");
    assert!(w.row(&large.page(0)).is_none() && w.row(&large.page(150)).is_none(), "those above are not drawn");
}

#[test]
fn rows_are_where_they_were_when_every_one_was_drawn() {
    let (large, mut app) = large("large-places");
    app.open_path(&large.page(0).to_string_lossy());
    let mut w = Bare::new(app);
    // A row the keyboard is sent to is drawn wherever it is.
    w.app.focus_nav_row(&large.page(PAGES - 1));
    w.frame(Vec::new());
    let (first, last) = (w.row(&large.page(0)).expect("first"), w.row(&large.page(PAGES - 1)).expect("last"));
    let step = w.row(&large.page(1)).expect("second").min.y - first.min.y;
    assert_eq!(last.min.y - first.min.y, step * (PAGES - 1) as f32);
}

#[test]
fn the_keyboard_goes_down_the_list_past_the_rows_in_view() {
    let (large, mut app) = large("large-keys");
    app.open_path(&large.page(0).to_string_lossy());
    let mut w = Bare::new(app);
    w.app.focus_nav_row(&large.page(20));
    for _ in 0..4 {
        w.frame(Vec::new());
    }
    let focused_page = |w: &Bare| {
        let focused = w.ctx.memory(|m| m.focused());
        (0..PAGES).find(|n| w.ctx.data(|d| d.get_temp::<Id>(Id::new(("drawn-row-id", large.page(*n))))) == focused && focused.is_some())
    };
    assert_eq!(focused_page(&w), Some(20));
    // A page row, its plus and the gap under it: three stops to the next page's row.
    for _ in 0..(3 * 60) {
        w.key(Key::Tab);
    }
    assert_eq!(focused_page(&w), Some(80), "Tab went on through rows that were out of view");
    // Out of view, the row still has the keyboard.
    for _ in 0..5 {
        w.frame(Vec::new());
    }
    assert_eq!(focused_page(&w), Some(80));
}

#[test]
fn a_frame_with_nothing_happening_reads_no_styles_and_looks_at_few_nodes() {
    let (large, mut app) = large("large-idle");
    app.open_path(&large.page(0).to_string_lossy());
    let mut w = Bare::new(app);
    let (styles, nodes) = (crate::ownstyles::reads(), crate::intree::looked_at());
    for _ in 0..10 {
        w.frame(Vec::new());
    }
    // The watcher may only now tell of the folder just made, and what was kept is then read again.
    let read = crate::ownstyles::reads() - styles;
    assert!(read <= 2, "the notebook's own styles are kept: read {read} times in 10 frames");
    let looked = (crate::intree::looked_at() - nodes) / 10;
    assert!(looked < 400, "{looked} nodes were looked at in a frame, to find a page that comes first");
}

#[test]
fn a_screen_reader_is_told_of_every_page_and_can_open_one_out_of_view() {
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    let (large, mut app) = large("large-heard");
    app.open_path(&large.page(0).to_string_lossy());
    let mut h = egui_kittest::Harness::builder()
        .with_size(vec2(1400.0, 800.0))
        .with_accessibility_check(false)
        .build_ui_state(|ui, app: &mut NoteCraftApp| app.show(ui), app);
    for _ in 0..5 {
        h.step();
    }
    let before = (ROWS_DRAWN.with(std::cell::Cell::get), QUIET_LINES.with(std::cell::Cell::get));
    h.step();
    assert!(ROWS_DRAWN.with(std::cell::Cell::get) - before.0 < 60, "still only the rows in view are painted");
    assert!(QUIET_LINES.with(std::cell::Cell::get) - before.1 > PAGES);
    let near = h.get_by_role_and_label(egui::accesskit::Role::Button, "Page 3");
    let far = h.get_by_role_and_label(egui::accesskit::Role::Button, "Page 250");
    let about = |node: &egui_kittest::Node<'_>| {
        let node = node.accesskit_node();
        (node.data().level(), node.data().description().map(|d| d.replace("page-0250", "page-0003")), node.data().is_disabled())
    };
    assert_eq!(about(&near), about(&far), "a page out of view is described as one in view is");
    assert!(h.query_by_label("Add a sub-page: Page 250").is_some(), "with what can be done with it");
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Page 250").click_accesskit();
    let end = Instant::now() + Duration::from_secs(20);
    while h.state().current_page() != Some(large.page(250).as_path()) {
        assert!(Instant::now() < end, "the page did not open");
        std::thread::sleep(Duration::from_millis(5));
        h.step();
    }
}

#[test]
fn a_page_menu_reads_the_page_once_for_as_long_as_it_is_open() {
    let ctx = Context::default();
    let reads = std::cell::Cell::new(0);
    let frame = |open: bool| {
        ctx.run_ui(egui::RawInput::default(), |ui| {
            if open {
                floating::on_opening(ui.ctx(), Id::new("menu"), || reads.set(reads.get() + 1));
            }
        })
        .drop_without_applying_deltas();
    };
    for open in [true, true, true, false, false, true, true] {
        frame(open);
    }
    assert_eq!(reads.get(), 2, "once each time it opens");
    // What a closed one was given goes when another asks.
    let places = std::sync::Arc::new(());
    let show = |id: &'static str| {
        ctx.run_ui(egui::RawInput::default(), |ui| drop(floating::on_opening(ui.ctx(), Id::new(id), || places.clone())))
            .drop_without_applying_deltas();
    };
    for id in ["move a", "move b", "move c", "move c"] {
        show(id);
    }
    assert!(std::sync::Arc::strong_count(&places) <= 3, "{} are kept", std::sync::Arc::strong_count(&places) - 1);
}

#[test]
fn pages_changed_by_another_program_show_as_unread_after_the_next_check() {
    let (large, mut app) = large("large-unread");
    app.open_path(&large.page(0).to_string_lossy());
    let mut w = Bare::new(app);
    assert!(w.app.unread.is_empty());
    let file = large.page(7).join("index.md");
    let text = std::fs::read_to_string(&file).expect("read").replace("2026-01-01", "2099-01-01");
    std::fs::write(&file, text).expect("write");
    let end = Instant::now() + Duration::from_secs(20);
    while w.app.unread.is_empty() && Instant::now() < end {
        // Half a minute has gone by at each frame: the check goes by what the watcher told.
        w.app.unread_checked = Instant::now().checked_sub(Duration::from_secs(31));
        w.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(w.app.unread, HashSet::from([large.page(7)]));
}

#[test]
fn only_the_newest_words_typed_are_shown() {
    let (large, mut app) = large("large-search");
    app.open_path(&large.other.join("few-0").to_string_lossy());
    let mut w = Bare::new(app);
    for words in ["w", "wo", "words of page 3", "words of page 399"] {
        w.app.search = words.into();
        w.app.refresh_search();
    }
    let end = Instant::now() + Duration::from_secs(60);
    while (w.app.search_coming.is_some() || w.app.search_next.is_some()) && Instant::now() < end {
        w.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(w.app.searched, "words of page 399");
    assert_eq!(w.app.hits.first().map(|hit| hit.title.as_str()), Some("Page 399"));
    assert_eq!(w.app.hits.len(), w.app.hit_trails.len());
}

#[test]
fn enter_waits_for_the_results_of_the_words_typed() {
    let (large, mut app) = large("large-enter");
    app.open_path(&large.other.join("few-0").to_string_lossy());
    // As if a search for older words were still being made.
    let (tx, rx) = std::sync::mpsc::channel();
    app.search_coming = Some(rx);
    app.search = "words of page 123".into();
    app.refresh_search();
    assert!(app.search_next.is_some(), "one search at a time");
    tx.send(SearchFound::default()).expect("the older answer");
    app.finish_search();
    assert_eq!(app.hits.first().map(|hit| hit.title.as_str()), Some("Page 123"));
}

#[test]
fn a_search_dismissed_while_it_is_made_shows_nothing_later() {
    let (large, app) = large("large-dismiss");
    let mut w = Bare::new(app);
    w.app.search = "words".into();
    w.app.refresh_search();
    w.app.dismiss_search();
    for _ in 0..20 {
        w.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(w.app.hits.is_empty() && w.app.search_coming.is_none());
    drop(large.t);
}

#[test]
fn a_page_saved_in_the_background_is_found_by_its_new_words_and_dated_in_the_tree() {
    let (large, mut app) = large("large-saved");
    let page = large.page(5);
    app.open_path(&page.to_string_lossy());
    let mut w = Bare::new(app);
    let find = |w: &mut Bare, words: &str| {
        w.app.search = words.into();
        w.app.refresh_search();
        w.app.finish_search();
        w.app.hits.iter().map(|hit| hit.path.clone()).collect::<Vec<_>>()
    };
    assert!(find(&mut w, "pangolin").is_empty());
    let dated = |w: &Bare| node_at(w.app.session.tree(), &page).and_then(|n| n.info.updated.clone());
    let before = dated(&w);
    let ed = w.app.editor.as_mut().expect("page");
    ed.body = "pangolin\n".into();
    ed.dirty_since = Some(Instant::now());
    w.app.save_in_background();
    let end = Instant::now() + Duration::from_secs(20);
    while w.app.saver.busy() && Instant::now() < end {
        w.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
    w.frame(Vec::new());
    assert_eq!(find(&mut w, "pangolin"), std::slice::from_ref(&page));
    assert_ne!(dated(&w), before);
}

#[test]
fn a_page_another_program_changed_is_read_again_and_the_others_are_not() {
    let (large, mut app) = large("large-watched");
    app.open_path(&large.page(0).to_string_lossy());
    let mut w = Bare::new(app);
    let title = |w: &Bare, page: &Path| node_at(w.app.session.tree(), page).map(|n| n.info.title.clone());
    // Told of one page only: what else changed on disk is not looked at.
    for n in [3, 4] {
        let file = large.page(n).join("index.md");
        let text = std::fs::read_to_string(&file).expect("read").replace(&format!("\"Page {n}\""), "\"Renamed\"");
        std::fs::write(&file, text).expect("write");
    }
    w.app.watcher = Default::default();
    w.app.tree_changes.take();
    w.app.tree_changes.note(&[large.page(3)]);
    w.frame(Vec::new());
    assert_eq!(title(&w, &large.page(3)).as_deref(), Some("Renamed"));
    assert_eq!(title(&w, &large.page(4)).as_deref(), Some("Page 4"));
}

/// At ten thousand pages that held one frame up for two tenths of a second.
#[test]
fn a_page_added_while_the_folders_are_first_looked_through_does_not_reload_them_all() {
    let (large, mut app) = large("large-add");
    app.open_path(&large.page(0).to_string_lossy());
    let mut w = Bare::new(app);
    let reloads = FULL_RELOADS.with(std::cell::Cell::get);
    let made = w.app.run("node.create", &params(&[("parent", &path_str(&large.other)), ("kind", "page"), ("title", "Added")]));
    assert!(matches!(made, Some(Output::Path(_))));
    // A page another program adds is what tells that the changes have been looked through.
    let theirs = large.other.join("theirs");
    write_page(&theirs, 9999);
    let end = Instant::now() + Duration::from_secs(30);
    while node_at(w.app.session.tree(), &theirs).is_none() && Instant::now() < end {
        w.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(node_at(w.app.session.tree(), &theirs).is_some(), "the watcher told of it");
    assert_eq!(FULL_RELOADS.with(std::cell::Cell::get), reloads);
}

fn shown(w: &Bare) -> Option<PathBuf> {
    w.app.editor.as_ref().map(|ed| ed.dir.clone())
}

/// Puts another page, with the same words, in the place of `page`, as a sync tool does.
fn replace_page(page: &Path) {
    let file = page.join("index.md");
    let text = std::fs::read_to_string(&file).expect("read");
    let id = text.lines().find(|line| line.starts_with("id: ")).expect("its id").to_string();
    std::fs::write(file, text.replace(&id, "id: replacement-id")).expect("replace");
}

/// The page is read, then the files beside it. Taken as it was read, it was given the revision of
/// the page that had come in its place meanwhile, and its words were saved into that one.
#[cfg(unix)]
#[test]
fn a_page_replaced_while_the_files_beside_it_are_read_is_opened_as_it_is_now() {
    let (large, mut app) = large("large-replaced");
    app.open_path(&large.page(0).to_string_lossy());
    let mut w = Bare::new(app);
    let page = large.page(3);
    let pipe = page.join("still-coming.bin");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().expect("mkfifo").success());
    let replaced = page.clone();
    // The pipe is opened for reading once the page itself was read.
    let other = std::thread::spawn(move || {
        let mut out = std::fs::File::options().write(true).open(&pipe).expect("pipe");
        replace_page(&replaced);
        std::io::Write::write_all(&mut out, b"in").expect("write");
        drop(out);
        // Opened again, it is read as it is now.
        std::fs::remove_file(&pipe).expect("remove");
    });
    w.app.open_page_soon(&page);
    let end = Instant::now() + Duration::from_secs(20);
    while shown(&w).as_deref() != Some(page.as_path()) && Instant::now() < end {
        w.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(2));
    }
    other.join().expect("the other program");
    let ed = w.app.editor.as_ref().expect("page");
    assert_eq!((ed.dir.as_path(), ed.page_id.as_deref()), (page.as_path(), Some("replacement-id")));
}

/// `page` read already, on its way to the window.
fn coming_in(page: &Path) -> PendingOpen {
    let (tx, done) = std::sync::mpsc::channel();
    tx.send(notecraft_store::page::open_page(page)).expect("read");
    PendingOpen { dir: page.to_path_buf(), done, keep_list: false, retry_at: None, refresh_ocr: false }
}

#[test]
fn a_page_that_took_long_to_read_is_not_read_again_on_the_windows_thread() {
    let (large, mut app) = large("large-slow-open");
    app.open_path(&large.page(0).to_string_lossy());
    let mut w = Bare::new(app);
    let here = || PAGES_READ_HERE.with(std::cell::Cell::get);
    let before = here();
    w.app.opening = Some(coming_in(&large.page(3)));
    w.frame(Vec::new());
    assert_eq!(shown(&w), Some(large.page(3)));
    assert_eq!(here(), before);
    // One that is not on disk as it was read is.
    w.app.opening = Some(coming_in(&large.page(4)));
    replace_page(&large.page(4));
    w.frame(Vec::new());
    assert_eq!(w.app.editor.as_ref().and_then(|ed| ed.page_id.as_deref()), Some("replacement-id"));
    assert_eq!(here(), before + 1);
}

/// Next Unread found page 5 to be unread, on its way to the window.
fn unread_found(w: &mut Bare, page: &Path) {
    let node = notecraft_store::tree::read_node(page).expect("page");
    let (tx, rx) = std::sync::mpsc::channel();
    let found =
        UnreadCheck { stamps: Default::default(), pages: vec![(page.to_path_buf(), node.id)], updated: vec![Some("2099-01-01T00:00:00Z".into())] };
    assert!(tx.send(found).is_ok());
    w.app.unread_coming = Some(rx);
    w.app.unread_from = Some(shown(w));
}

#[test]
fn next_unread_waits_for_an_open_dialog_and_gives_way_to_a_page_opened_since() {
    let (large, mut app) = large("large-next-unread");
    // Unread on disk as well: the answer is made again from there if the watcher speaks first.
    let file = large.page(5).join("index.md");
    let text = std::fs::read_to_string(&file).expect("read").replace("2026-01-01", "2099-01-01");
    std::fs::write(&file, text).expect("write");
    app.session.refresh();
    app.open_path(&large.page(0).to_string_lossy());
    let mut w = Bare::new(app);
    unread_found(&mut w, &large.page(5));
    w.app.dialog = Some(Dialog::InsertTable { rows: "3".into(), columns: "3".into(), first: true });
    for _ in 0..5 {
        w.frame(Vec::new());
    }
    assert_eq!(shown(&w), Some(large.page(0)), "the dialog is for the page shown");
    w.app.finish_lookups();
    assert_eq!(shown(&w), Some(large.page(0)));
    w.app.dialog = None;
    w.until_opened();
    assert_eq!(shown(&w), Some(large.page(5)), "it goes on once the dialog is closed");

    w.app.open_path(&large.page(0).to_string_lossy());
    unread_found(&mut w, &large.page(5));
    w.app.open_path(&large.page(9).to_string_lossy());
    w.until_opened();
    assert_eq!(shown(&w), Some(large.page(9)), "the page opened since stays");
}

#[test]
fn results_of_older_words_are_not_listed_under_newer_ones() {
    let (large, mut app) = large("large-old-hits");
    app.open_path(&large.page(0).to_string_lossy());
    let mut w = Bare::new(app);
    w.app.search = "words of page 7".into();
    w.app.refresh_search();
    w.app.finish_search();
    assert!(!w.app.hits.is_empty());
    // Newer words wait for a search still being made.
    let (tx, rx) = std::sync::mpsc::channel();
    w.app.search_coming = Some(rx);
    w.app.search = "pangolin".into();
    w.app.refresh_search();
    assert!(w.app.hits.is_empty() && w.app.hit_trails.is_empty() && w.app.search_pick.is_none());
    assert!(tx.send(SearchFound::default()).is_ok());
}

#[test]
fn a_result_taken_in_is_drawn_in_the_next_frame() {
    let (large, mut app) = large("large-repaint");
    app.open_path(&large.page(0).to_string_lossy());
    app.ribbon_act(ribbon::Act::FindTags);
    let mut w = Bare::new(app);
    w.app.finish_lookups();
    let wait = |w: &mut Bare| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(1400.0, 800.0))),
            time: Some(w.time + 1.0),
            ..Default::default()
        };
        w.time += 1.0;
        let app = &mut w.app;
        let out = w.ctx.run_ui(input, |ui| app.show(ui));
        let wait = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        out.drop_without_applying_deltas();
        wait
    };
    let end = Instant::now() + Duration::from_secs(20);
    while wait(&mut w).is_zero() && Instant::now() < end {}
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send(Vec::new()).expect("tags");
    w.app.tags_coming = Some(rx);
    assert_eq!(wait(&mut w), Duration::ZERO);
}

/// Draws frames until `done`, for as long as the watcher may take.
fn until(w: &mut Bare, done: impl Fn(&Bare) -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(20);
    while !done(w) && Instant::now() < end {
        w.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
    done(w)
}

#[test]
fn a_page_changed_before_the_first_frame_is_read_again() {
    let (large, app) = large("large-before-first");
    let file = large.page(6).join("index.md");
    let text = std::fs::read_to_string(&file).expect("read").replace("\"Page 6\"", "\"Renamed\"");
    std::fs::write(&file, text).expect("write");
    let mut w = Bare::new(app);
    let renamed = |w: &Bare| node_at(w.app.session.tree(), &large.page(6)).is_some_and(|n| n.info.title == "Renamed");
    assert!(until(&mut w, renamed));
}

/// A sync tool can put a file there of the same size, with the time the old one had.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[test]
fn an_open_page_replaced_by_one_of_the_same_size_and_time_is_shown() {
    let (large, mut app) = large("large-same-stamp");
    let page = large.page(0);
    app.open_path(&page.to_string_lossy());
    let mut w = Bare::new(app);
    // The watcher has to have seen the page as it was.
    std::thread::sleep(Duration::from_millis(600));
    w.frame(Vec::new());
    let file = page.join("index.md");
    let time = file.metadata().and_then(|m| m.modified()).expect("time");
    let text = std::fs::read_to_string(&file).expect("read").replace("Words of", "Other in");
    std::fs::write(&file, text).expect("write");
    std::fs::File::options().write(true).open(&file).and_then(|f| f.set_modified(time)).expect("set the time");
    let shown = |w: &Bare| w.app.editor.as_ref().is_some_and(|ed| ed.saved_body.contains("Other in page 0"));
    assert!(until(&mut w, shown));
    assert!(!w.app.page_conflict);
}

#[test]
fn opening_a_section_before_the_watcher_catches_up_finds_its_new_first_page() {
    let (large, mut app) = large("large-first");
    let first = large.section.join("new-first");
    write_page(&first, 500);
    let file = first.join("index.md");
    let text = std::fs::read_to_string(&file).expect("read").replace("order: 5010", "order: 1");
    std::fs::write(file, text).expect("write");

    app.open_path(&large.section.to_string_lossy());
    assert_eq!(app.current_page(), Some(first.as_path()));
}

// Linux counts the bytes read by this thread, including reads served from memory.
#[cfg(target_os = "linux")]
fn bytes_read() -> u64 {
    let counts = std::fs::read_to_string("/proc/thread-self/io").expect("thread counters");
    counts.lines().find_map(|line| line.strip_prefix("rchar: ")).expect("bytes read").parse().expect("count")
}

#[cfg(target_os = "linux")]
#[test]
fn an_idle_frame_with_keyboard_focus_on_a_page_row_does_not_read_the_page() {
    let (large, mut app) = large("large-focus");
    let page = large.page(3);
    let file = page.join("index.md");
    let mut text = std::fs::read_to_string(&file).expect("read");
    text.push_str(&"a".repeat(256 * 1024));
    std::fs::write(&file, &text).expect("write");
    app.open_path(&large.page(0).to_string_lossy());
    let mut w = Bare::new(app);
    w.app.focus_nav_row(&page);
    for _ in 0..4 {
        w.frame(Vec::new());
    }
    let id = w.ctx.data(|d| d.get_temp::<Id>(Id::new(("drawn-row-id", &page)))).expect("row");
    assert!(w.ctx.memory(|m| m.has_focus(id)));
    let before = bytes_read();
    w.frame(Vec::new());
    let read = bytes_read() - before;
    eprintln!("Focused idle frame read {read} bytes");
    assert!(read < text.len() as u64, "read {read} bytes with the row focused");
}

#[test]
fn tab_in_move_or_copy_reaches_the_next_section_across_group_headings() {
    let places: Vec<Destination> =
        (0..=100).map(|i| (PathBuf::from(format!("place-{i}")), format!("Place {i}"), 0, matches!(i, 0 | 60 | 100))).collect();
    let ctx = Context::default();
    let mut chosen = None;
    let mut frame = |key: Option<Key>| {
        let mut input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(300.0, 400.0))), ..Default::default() };
        if let Some(key) = key {
            for pressed in [true, false] {
                input.events.push(egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE });
            }
        }
        ctx.run_ui(input, |ui| {
            egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                destination_rows(ui, &places, None, &mut chosen, &Theme::DEFAULT.tokens());
            });
        })
        .drop_without_applying_deltas();
    };
    for key in [None, None, Some(Key::Tab), None, Some(Key::Tab), None, Some(Key::Enter)] {
        frame(key);
    }
    assert_eq!(chosen.as_deref(), Some(Path::new("place-60")));
}

#[test]
fn offscreen_history_links_describe_the_time_as_well_as_the_place() {
    use egui_kittest::kittest::{NodeT as _, Queryable as _};
    for authors in [false, true] {
        let (_large, mut app) = large("history-heard");
        app.dialog = Some(if authors {
            Dialog::FindByAuthor { found: Some(pagelists::ByAuthor::read(app.session.tree())), chosen: Some(None) }
        } else {
            Dialog::RecentEdits {
                items: pagelists::edited(app.session.tree(), None, false),
                range: RecentRange::All,
                this_notebook: false,
                filter: String::new(),
            }
        });
        let mut h = egui_kittest::Harness::builder()
            .with_size(vec2(1400.0, 800.0))
            .with_accessibility_check(false)
            .build_ui_state(|ui, app: &mut NoteCraftApp| app.show(ui), app);
        for _ in 0..5 {
            h.step();
        }
        let link = h.get_by_role_and_label(egui::accesskit::Role::Link, "Page 250");
        let description = link.accesskit_node().data().description().expect("history details").to_string();
        let when = notecraft_model::time::long_from_iso("2026-01-01T00:00:00Z").expect("page date");
        assert!(description.contains("Many") && description.contains(&when), "authors={authors}: {description}");
    }
}

#[test]
fn next_unread_follows_a_folder_refresh_even_when_sync_keeps_the_file_time() {
    let (large, mut app) = large("large-synced-unread");
    app.open_path(&large.page(0).to_string_lossy());
    let mut w = Bare::new(app);
    let page = large.page(7);
    let file = page.join("index.md");
    let old = std::time::SystemTime::now() - Duration::from_secs(60);
    let restore_time = || std::fs::File::options().write(true).open(&file).and_then(|f| f.set_modified(old)).expect("time");
    restore_time();
    w.app.next_unread();
    w.app.finish_lookups();
    assert!(w.app.unread.is_empty());

    let text = std::fs::read_to_string(&file).expect("read").replace("2026-01-01", "2099-01-01");
    std::fs::write(&file, text).expect("write");
    restore_time();
    w.app.watcher = Default::default();
    w.app.tree_changes.note(std::slice::from_ref(&large.section));
    w.frame(Vec::new());
    assert!(w.app.unread.is_empty(), "rows are not named anew before the half-minute check");
    w.app.unread_checked = Instant::now().checked_sub(Duration::from_secs(31));
    w.frame(Vec::new());
    assert!(w.app.unread.contains(&page));
    w.app.next_unread();
    w.app.finish_lookups();
    assert_eq!(w.app.current_page(), Some(page.as_path()));
}

#[test]
fn a_check_started_before_a_refresh_cannot_hide_a_new_unread_page() {
    let (large, mut app) = large("large-late-unread");
    app.open_path(&large.page(0).to_string_lossy());
    let mut w = Bare::new(app);
    let page = large.page(7);
    let mut pages: Vec<_> = w.app.pages_with_stamps().into_iter().map(|(dir, id, _)| (dir.to_owned(), id.to_owned())).collect();
    let mut stamps = pagelists::Stamps::default();
    let mut updated = stamps.of(&pages);
    // Another page was in the place of page 4 when it was looked at.
    let replaced = pages.iter().position(|(dir, _)| *dir == large.page(4)).expect("page 4");
    pages[replaced].1 = "another-page".into();
    updated[replaced] = Some("2099-01-01T00:00:00Z".into());
    // Changed on disk, and the watcher has not come to it yet.
    let seen_first = large.page(3);
    updated[pages.iter().position(|(dir, _)| *dir == seen_first).expect("page 3")] = Some("2099-01-01T00:00:00Z".into());
    // A sync put an earlier version back after it was looked at.
    let restored = large.page(5);
    updated[pages.iter().position(|(dir, _)| *dir == restored).expect("page 5")] = Some("2099-01-01T00:00:00Z".into());
    let (tx, rx) = std::sync::mpsc::channel();
    w.app.unread_coming = Some(rx);
    tx.send(UnreadCheck { pages, stamps, updated }).expect("old check");

    let file = page.join("index.md");
    let text = std::fs::read_to_string(&file).expect("read").replace("2026-01-01", "2099-01-01");
    std::fs::write(&file, text).expect("write");
    w.app.watcher = Default::default();
    w.app.tree_changes.note(&[page.clone(), restored.clone()]);
    w.frame(Vec::new());
    assert!(!w.app.unread.contains(&restored), "the version there now was read");
    assert!(w.app.unread.contains(&page) || w.app.current_page() == Some(page.as_path()), "still unread unless opened");
    assert!(w.app.unread.contains(&seen_first), "what only the check has seen counts too");
    assert!(!w.app.unread.contains(&large.page(4)), "but not what it saw of another page");

    // The section was read again, and with it all of its pages.
    let pages: Vec<_> = w.app.pages_with_stamps().into_iter().map(|(dir, id, _)| (dir.to_owned(), id.to_owned())).collect();
    let mut stamps = pagelists::Stamps::default();
    let mut updated = stamps.of(&pages);
    let restored = large.page(8);
    updated[pages.iter().position(|(dir, _)| *dir == restored).expect("page 8")] = Some("2099-01-01T00:00:00Z".into());
    let (tx, rx) = std::sync::mpsc::channel();
    w.app.unread_coming = Some(rx);
    tx.send(UnreadCheck { pages, stamps, updated }).expect("old check");
    w.app.tree_changes.note(&[restored.parent().expect("section").to_owned()]);
    w.frame(Vec::new());
    assert!(w.app.unread_coming.is_none() && !w.app.unread.contains(&restored), "the version there now was read");
}

#[test]
fn a_second_look_for_unread_pages_drops_the_first() {
    // With no pages the second is done at once.
    let t = TempDir::new("unread-twice");
    let session = Session::new(&t.path().join("notebooks"), notecraft_store::Settings::at(t.path().join("settings.toml"))).expect("session");
    let mut app = NoteCraftApp::new(session);
    let (tx, rx) = std::sync::mpsc::channel();
    app.unread_coming = Some(rx);
    app.next_unread();
    let late = UnreadCheck { pages: Vec::new(), stamps: Default::default(), updated: Vec::new() };
    assert!(tx.send(late).is_err(), "nobody waits for what it saw");
}

#[test]
fn a_page_loaded_again_is_also_read_again_for_the_tree_and_search() {
    let (large, mut app) = large("large-reloaded");
    let page = large.page(0);
    app.open_path(&page.to_string_lossy());
    let _ = (app.tree_changes.take(), app.search_feed.noted());
    let file = page.join("index.md");
    let text = std::fs::read_to_string(&file).expect("read");
    std::fs::write(&file, format!("{text}\nMore words.\n")).expect("write");
    app.check_page_changes();
    assert!(app.editor.as_ref().is_some_and(|ed| ed.body.contains("More words.")));
    assert_eq!(app.tree_changes.take(), Some(vec![page.clone()]));
    // None named means that every page is looked at.
    assert!(app.search_feed.noted().is_some_and(|folders| folders.is_empty() || folders.contains(&page)));
}

#[cfg(target_os = "linux")]
#[test]
fn opening_the_prepared_checker_does_not_reread_its_dictionary() {
    let t = TempDir::new("dictionary-read");
    std::fs::write(t.path().join("en_US.aff"), "SET UTF-8\n").expect("affixes");
    let dic = t.path().join("en_US.dic");
    let words = format!("1\ncat\n{}", "\n".repeat(128 * 1024));
    std::fs::write(&dic, &words).expect("dictionary");
    let mut proofing = crate::spelling::Proofing::new(&t.path().join("settings.toml"), "en-US".into()).with_folders(vec![t.path().to_owned()], None);
    while !proofing.prepare(Duration::from_secs(1)) {}
    let before = bytes_read();
    assert!(proofing.proofer().is_correct("cat"));
    assert!(!proofing.proofer().is_correct("dog"));
    let read = bytes_read() - before;
    eprintln!("Opening the checker read {read} bytes");
    assert!(read < words.len() as u64, "read {read} bytes after preparing the dictionary");
}

#[test]
fn a_dictionary_replaced_after_preparation_is_checked_again() {
    let t = TempDir::new("dictionary-replaced");
    std::fs::write(t.path().join("en_US.aff"), "SET UTF-8\n").expect("affixes");
    let dic = t.path().join("en_US.dic");
    std::fs::write(&dic, "1\ncat\n").expect("dictionary");
    let time = dic.metadata().expect("file").modified().expect("time");
    let mut proofing = crate::spelling::Proofing::new(&t.path().join("settings.toml"), "en-US".into()).with_folders(vec![t.path().to_owned()], None);
    while !proofing.prepare(Duration::from_secs(1)) {}
    let replacement = t.path().join("replacement");
    std::fs::write(&replacement, "1\ndog\n").expect("replacement");
    std::fs::File::options().write(true).open(&replacement).and_then(|f| f.set_modified(time)).expect("time");
    std::fs::rename(replacement, dic).expect("replace");
    assert!(proofing.proofer().is_correct("dog"));
    assert!(!proofing.proofer().is_correct("cat"));
}

#[test]
fn a_page_without_an_id_does_not_save_into_one_put_in_its_place() {
    let (large, mut app) = large("large-no-id");
    let page = large.page(0);
    let file = page.join("index.md");
    std::fs::write(&file, "---\ntitle: \"Page 0\"\n---\n").expect("write");
    app.open_path(&page.to_string_lossy());
    assert!(app.editor.as_ref().is_some_and(|ed| ed.page_id.is_none()));
    let as_opened = app.editor.as_ref().expect("page").expected().is(&page).expect("read");
    std::fs::write(&file, "---\nid: another\ntitle: \"Page 0\"\n---\n").expect("write");
    let as_replaced = app.editor.as_ref().expect("page").expected().is(&page).expect("read");
    assert_eq!((as_opened, as_replaced), (true, false));
}

#[test]
fn the_page_shown_read_again_does_not_stop_another_from_opening() {
    let (large, mut app) = large("large-reload-coming");
    let page = large.page(0);
    app.open_path(&page.to_string_lossy());
    let (_tx, done) = std::sync::mpsc::channel();
    app.opening = Some(PendingOpen { dir: large.page(5), done, keep_list: false, retry_at: None, refresh_ocr: false });
    app.reload_clean_view(&page);
    assert_eq!(app.opening.as_ref().map(|coming| coming.dir.clone()), Some(large.page(5)));
}

#[test]
fn locking_a_section_puts_its_page_in_the_reader_away() {
    let (large, mut app) = large("large-reader-lock");
    for (page, stays) in [(large.page(0), false), (large.other.join("few-0"), true)] {
        app.open_path(&page.to_string_lossy());
        app.ribbon_act(ribbon::Act::ImmersiveReader);
        assert!(app.reader.is_some());
        app.forget_words(&large.section);
        assert_eq!(app.reader.is_some(), stays);
    }
}

#[test]
fn the_page_open_renamed_by_a_command_is_not_taken_for_changed_elsewhere() {
    let (large, mut app) = large("large-renamed");
    let page = large.page(0);
    app.open_path(&page.to_string_lossy());
    app.run("node.title", &params(&[("path", &path_str(&page)), ("title", "Another name")])).expect("renamed");
    assert!(app.editor.as_ref().is_some_and(|ed| ed.title == "Another name" && ed.title_buf == "Another name"));
    app.page_touched = true;
    app.check_page_changes();
    assert!(!app.page_conflict && app.editor.as_ref().is_some_and(|ed| ed.dir == page));
    // Without a title its box is empty, and shows the next one it is given.
    for title in ["", "Named again"] {
        app.run("node.title", &params(&[("path", &path_str(&page)), ("title", title)])).expect("renamed");
        assert!(app.editor.as_ref().is_some_and(|ed| ed.title_buf == title && ed.titled != title.is_empty()));
        assert!(!app.is_dirty());
    }
}

#[test]
fn a_page_put_in_place_of_one_that_differs_only_by_its_id_is_noticed() {
    let (large, mut app) = large("large-other-id");
    let page = large.page(0);
    let file = page.join("index.md");
    app.open_path(&page.to_string_lossy());
    let id = app.editor.as_ref().and_then(|ed| ed.page_id.clone()).expect("an id");
    let other: String = id.chars().rev().collect();
    let time = std::fs::metadata(&file).and_then(|m| m.modified()).expect("time");
    let text = std::fs::read_to_string(&file).expect("read").replace(&id, &other);
    std::fs::write(&file, text).expect("write");
    std::fs::File::options().write(true).open(&file).and_then(|f| f.set_modified(time)).expect("time");
    app.editor.as_mut().expect("page").title_buf = "Being typed".into();
    assert!(app.is_dirty());
    app.page_touched = true;
    app.check_page_changes();
    assert!(app.page_conflict, "what was typed cannot be saved here, so it is asked about");
}

#[test]
fn locking_a_section_puts_away_what_is_printed_and_read_from_its_pages() {
    let (large, mut app) = large("large-dialogs-lock");
    for (page, stays) in [(large.page(0), false), (large.other.join("few-0"), true)] {
        app.open_path(&page.to_string_lossy());
        app.print = Some(crate::print::Dialog::new(&page, None, None));
        app.picture_text = Some(crate::picture_text::Dialog::start(crate::picture_text::Scope::Picture, vec![page.join("assets/a.png")], None));
        app.forget_words(&large.section);
        assert_eq!((app.print.is_some(), app.picture_text.is_some()), (stays, stays));
        (app.print, app.picture_text) = (None, None);
    }
}

#[test]
fn a_search_made_as_a_section_is_locked_does_not_show_a_page_just_moved_into_it() {
    let (large, mut app) = large("large-moved-locked");
    let (was, now) = (large.other.join("few-0"), large.section.join("moved"));
    let file = was.join("index.md");
    let text = std::fs::read_to_string(&file).expect("read") + "\n\nxylophone\n";
    std::fs::write(&file, text).expect("write");
    let found = |app: &mut NoteCraftApp| {
        app.search = "xylophone".into();
        app.refresh_search();
        app.finish_search();
        app.hits.len()
    };
    assert_eq!(found(&mut app), 1);
    std::fs::rename(&was, &now).expect("moved by another program");
    app.protect_section(&large.section, "a password").expect("locked");
    app.finish_search();
    assert!(app.hits.is_empty(), "{:?}", app.hits);
}

/// Issue #1101, with a page read away from the window: the one being left is still shown, and
/// scrolled, until the other is in.
#[test]
fn coming_back_to_a_page_finds_it_scrolled_as_it_was_left() {
    let (large, mut app) = large("large-scrolled");
    let lines: String = (1..=80).map(|n| format!("line {n}\n\n")).collect();
    for n in [0, 1] {
        let file = large.page(n).join("index.md");
        let text = std::fs::read_to_string(&file).expect("read");
        std::fs::write(&file, format!("{text}\n{lines}")).expect("write");
    }
    app.open_path(&large.page(0).to_string_lossy());
    let mut w = Bare::new(app);
    w.until_opened();
    w.app.scroll_to = Some(300.0);
    let open = |w: &mut Bare, n: usize| {
        w.app.open_path(&large.page(n).to_string_lossy());
        w.until_opened();
        for _ in 0..6 {
            w.frame(Vec::new());
        }
        assert_eq!(w.app.current_page(), Some(large.page(n).as_path()));
        w.app.page_offset_y
    };
    w.frame(Vec::new());
    w.frame(Vec::new());
    assert_eq!(w.app.page_offset_y, 300.0);
    assert_eq!(open(&mut w, 1), 0.0, "a page not seen before opens at its top");
    assert_eq!(open(&mut w, 0), 300.0, "and the first is where it was");
    assert_eq!(open(&mut w, 1), 0.0);

    // One whose files are still on their way: the page shown is scrolled meanwhile.
    let (tx, done) = std::sync::mpsc::channel();
    w.app.opening = Some(PendingOpen { dir: large.page(0), done, keep_list: false, retry_at: None, refresh_ocr: false });
    w.app.scroll_to = Some(200.0);
    for _ in 0..4 {
        w.frame(Vec::new());
    }
    assert_eq!((w.app.current_page(), w.app.page_offset_y), (Some(large.page(1).as_path()), 200.0));
    tx.send(notecraft_store::page::open_page(&large.page(0))).expect("still wanted");
    w.until_opened();
    for _ in 0..6 {
        w.frame(Vec::new());
    }
    assert_eq!((w.app.current_page(), w.app.page_offset_y), (Some(large.page(0).as_path()), 300.0));
    assert_eq!(open(&mut w, 1), 200.0, "as it was left, not as it was when the other was asked for");
}

/// A sync can bring in an attachment while a page's files are read.
#[test]
fn an_attachment_that_came_in_while_a_page_was_read_is_listed() {
    let (large, _) = large("large-attachment");
    let page = large.page(0);
    let read = notecraft_store::page::open_page(&page);
    std::fs::create_dir_all(page.join("assets")).expect("folder");
    std::fs::write(page.join("assets/late.pdf"), "late").expect("write");
    let opened = page_as_on_disk(&page, Some(read)).expect("page");
    assert_eq!(opened.attachments, [("late.pdf".to_string(), 4)]);
}

/// A sync tool can put another page there with the length and time of the first.
#[test]
fn a_page_replaced_by_one_as_long_and_as_old_is_not_taken_for_the_first() {
    let (large, _) = large("large-same-length");
    let page = large.page(3);
    let file = page.join("index.md");
    let time = std::fs::metadata(&file).and_then(|m| m.modified()).expect("time");
    let read = notecraft_store::page::open_page(&page);
    let revision = crate::windows::Revision::read(&page).expect("revision");
    std::fs::copy(large.page(4).join("index.md"), &file).expect("replace");
    std::fs::File::options().write(true).open(&file).and_then(|f| f.set_modified(time)).expect("time");
    assert_eq!(crate::windows::Revision::read(&page).expect("revision"), revision, "it looks the same from outside");
    let now = notecraft_store::page::open_page(&page).expect("page").id;
    assert_ne!(read.as_ref().expect("page").id, now);
    assert_eq!(page_as_on_disk(&page, Some(read)).expect("page").id, now);
}

#[test]
fn a_dictionary_read_ahead_is_used_unless_a_later_look_found_more() {
    let t = TempDir::new("read-ahead");
    let add = |tag: &str| {
        std::fs::write(t.path().join(format!("{tag}.aff")), "SET UTF-8\n").expect("affixes");
        std::fs::write(t.path().join(format!("{tag}.dic")), "1\ncat\n").expect("dictionary");
    };
    add("en_US");
    let proofing =
        || crate::spelling::Proofing::new(&t.path().join("settings.toml"), String::new()).with_folders(vec![t.path().to_owned()], Some("de-DE"));
    let until_read = |p: &mut crate::spelling::Proofing| {
        let end = Instant::now() + Duration::from_secs(20);
        while !p.is_prepared() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
            p.take_prepared();
        }
    };
    let mut idle = proofing();
    idle.take_prepared();
    assert!(!idle.scanned() && !idle.is_prepared(), "nothing was asked for");
    idle.prepare(Duration::ZERO);
    until_read(&mut idle);
    assert!(idle.scanned(), "taken, so that the Language menu does not look again");

    let mut p = proofing();
    if !p.prepare(Duration::ZERO) {
        // Long enough for the folder to be looked at.
        std::thread::sleep(Duration::from_millis(200));
        add("de_DE");
        assert_eq!(p.automatic().as_deref(), Some("de-DE"), "the Language menu looked again");
        until_read(&mut p);
        assert_eq!(p.automatic().as_deref(), Some("de-DE"), "and what it found stays");
    }
}

/// What was found in one language is not shown under the name of another.
#[test]
fn a_spelling_language_still_being_read_shows_nothing_of_the_last_one() {
    let (large, mut app) = large("large-language");
    let folder = large.page(0).join("dictionaries");
    std::fs::create_dir_all(&folder).expect("folder");
    for tag in ["en_US", "de_DE"] {
        std::fs::write(folder.join(format!("{tag}.aff")), "SET UTF-8\n").expect("affixes");
        std::fs::write(folder.join(format!("{tag}.dic")), "1\ncat\n").expect("dictionary");
    }
    app.proofing = crate::spelling::Proofing::new(&folder.join("settings.toml"), "en-US".into()).with_folders(vec![folder.clone()], None);
    let mut w = Bare::new(app);
    for _ in 0..10 {
        w.frame(Vec::new());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!w.app.proofing.scanned(), "no dictionary is read before one is wanted");
    w.app.open_path(&large.page(0).to_string_lossy());
    w.until_opened();
    w.app.toggle_spelling();
    let until_checked = |w: &mut Bare, language: &str| {
        let end = Instant::now() + Duration::from_secs(20);
        while !w.app.spelling.as_ref().is_some_and(|pane| pane.checked && pane.seen.1 == language) {
            assert!(Instant::now() < end, "{language} was not checked");
            std::thread::sleep(Duration::from_millis(5));
            w.frame(Vec::new());
        }
    };
    until_checked(&mut w, "en-US");
    assert!(!w.app.spelling.as_ref().expect("pane").found.places.is_empty());
    w.app.proofing.choose("de-DE");
    w.frame(Vec::new());
    let pane = w.app.spelling.as_ref().expect("pane");
    assert!(pane.seen.1 == "de-DE" || !pane.checked && pane.found.places.is_empty(), "still shows what was found in {}", pane.seen.1);
    until_checked(&mut w, "de-DE");
}
