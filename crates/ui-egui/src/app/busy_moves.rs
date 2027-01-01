//! Moves of pages that Windows refuses for a moment, because something has a file in their folder
//! open. The window does not stand still for them: each is tried once, and again a little later.
use super::deletion::Deletion;
use super::*;
use notecraft_store::ops::BUSY_WAITS;

pub(super) enum Move {
    Delete(Deletion),
    Reparent(Reparent),
    Restore { notebook: PathBuf, id: String },
}

/// A page to make a subpage, or to promote.
pub(super) struct Reparent {
    path: PathBuf,
    command: &'static str,
    /// Once it was tried: the ids of the page and of the one it goes below or after, which are to be
    /// the same when it is tried again.
    pages: Option<[Option<String>; 2]>,
}

/// A move to try again.
pub(super) struct Waiting {
    what: Move,
    /// How often it was busy.
    tries: usize,
    at: Instant,
}

impl Waiting {
    pub(super) fn is_delete(&self) -> bool {
        matches!(self.what, Move::Delete(_))
    }
}

impl NoteCraftApp {
    /// Runs a command that moves a folder, without waiting for it. `None` when the folder is busy
    /// and there is another try to come, else what [`Self::run`] says.
    pub(super) fn try_move(&mut self, id: &str, p: &Params, last: bool) -> Option<Option<Output>> {
        let result = notecraft_store::ops::trying_once(|| self.run_command(id, p));
        if !last && matches!(&result, Err(EngineError::Store(e)) if e.is_busy()) {
            log::info!("{id}: the folder is busy, it is tried again");
            return None;
        }
        let told = result.as_ref().err().map(failure);
        let done = self.report(id, result);
        if let Some(told) = told {
            self.move_failed = true;
            // The page may have been read again since, which says so in its place.
            if !self.status_is_error {
                self.complain(&told);
            }
        }
        Some(done)
    }

    /// Makes a move, after the one that still waits: what is asked for next can depend on it.
    pub(super) fn start_move(&mut self, what: Move) {
        if let (Move::Restore { id, .. }, Some(Waiting { what: Move::Restore { id: waiting, .. }, .. })) = (&what, &self.busy_move)
            && id == waiting
        {
            return;
        }
        self.finish_moves();
        self.make_move(what, 0);
    }

    fn make_move(&mut self, what: Move, tries: usize) {
        let wait = BUSY_WAITS.get(tries);
        let last = wait.is_none();
        let busy = match what {
            Move::Delete(deletion) => self.delete_items(deletion, last).map(Move::Delete),
            Move::Reparent(reparent) => self.reparent(reparent, last).map(Move::Reparent),
            Move::Restore { notebook, id } => self.restore_recycled(notebook, id, last),
        };
        self.busy_move = busy.zip(wait).map(|(what, wait)| Waiting { what, tries: tries + 1, at: Instant::now() + Duration::from_millis(*wait) });
    }

    /// Tries a move again when its time has come. Not under a dialog, or while a picture is
    /// cropped: those act on what is shown now. The recycle bin's own dialog waits for its restore.
    pub(super) fn poll_moves(&mut self, ctx: &Context) {
        let Some(waiting) = &self.busy_move else { return };
        let own_dialog = matches!((&waiting.what, &self.dialog), (Move::Restore { .. }, Some(Dialog::RecycleBin { .. })));
        if self.crop.is_some() || self.own_modal_open() || (self.dialog.is_some() && !own_dialog) {
            return;
        }
        // A page is opened again where it went: not in the middle of a pen stroke or a drag.
        let held = if ctx.input(|i| i.pointer.any_down()) { Duration::from_millis(30) } else { Duration::ZERO };
        let left = waiting.at.saturating_duration_since(Instant::now()).max(held);
        if left.is_zero()
            && let Some(waiting) = self.busy_move.take()
        {
            self.make_move(waiting.what, waiting.tries);
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(left);
        }
    }

    /// Waits for the move still to be made, as when the window closes. Whether none failed in this
    /// frame: two places ask that when a window closes, and both are to keep it open.
    pub(super) fn finish_moves(&mut self) -> bool {
        while let Some(waiting) = self.busy_move.take() {
            std::thread::sleep(waiting.at.saturating_duration_since(Instant::now()));
            self.make_move(waiting.what, waiting.tries);
        }
        !self.move_failed
    }

    /// Gives up a restore of `id` that still waits: the item is deleted for good now, and what may
    /// be left of it is not to come back.
    pub(super) fn forget_restore(&mut self, id: &str) {
        if matches!(&self.busy_move, Some(Waiting { what: Move::Restore { id: waiting, .. }, .. }) if waiting == id) {
            self.busy_move = None;
        }
    }

    /// Finishes and saves what the window has open. Whether it may close: not when something is
    /// left that the user would not get to know about.
    pub(crate) fn save_to_close(&mut self) -> bool {
        let moved = self.finish_moves();
        self.save();
        let can_close = moved && !self.is_dirty() && !self.page_conflict;
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        if !can_close {
            self.ask_about_large_ink(true);
        }
        can_close
    }

    pub(super) fn reparent_page(&mut self, path: &Path, command: &'static str) {
        let waited = self.busy_move.is_some();
        self.finish_moves();
        // The one before may have moved this very page already.
        if waited && !(if command == "node.promote" { self.can_promote_subpage(path) } else { self.can_make_subpage(path) }) {
            return;
        }
        self.start_move(Move::Reparent(Reparent { path: path.to_path_buf(), command, pages: None }));
    }

    /// Returns the move when the folder is busy.
    fn reparent(&mut self, mut reparent: Reparent, last: bool) -> Option<Reparent> {
        self.save_now();
        if self.is_dirty() {
            self.move_failed = true;
            return None;
        }
        let (path, command) = (reparent.path.as_path(), reparent.command);
        let now = pages_of(path, command);
        if reparent.pages.as_ref().is_some_and(|then| *then != now) {
            // One that cannot be read just now may be there all the same.
            if !last && now.contains(&None) {
                return Some(reparent);
            }
            self.complain(crate::tl_id!("ui.the_page_changed_try_again"));
            self.move_failed = true;
            return None;
        }
        if reparent.pages.is_none() {
            let [page, other] = now;
            let [page_shown, other_shown] = pages_shown(self.session.tree(), path, command);
            reparent.pages = Some([page.or(page_shown), other.or(other_shown)]);
        }
        // A page without an id could be another one the next time.
        let last = last || reparent.pages.as_ref().is_some_and(|pages| pages.contains(&None));
        let editor_path = self.editor.as_ref().map(|editor| editor.dir.clone());
        let Some(moved) = self.try_move(command, &params(&[("path", &path_str(path))]), last) else { return Some(reparent) };
        let Some(Output::Path(new_path)) = moved else { return None };
        self.nav.relocate(path, &new_path);
        let remap = |candidate: &Path| candidate.strip_prefix(path).map_or_else(|_| candidate.to_path_buf(), |suffix| new_path.join(suffix));
        self.open = self.open.iter().map(|branch| remap(branch)).collect();
        self.selected = self.selected.as_deref().map(remap);
        if let Some(editor_path) = editor_path.filter(|editor_path| editor_path.starts_with(path)) {
            let relocated = remap(&editor_path);
            self.open_page_inner(&relocated);
        }
        None
    }

    /// Puts an item of the recycle bin back. Returns the move when its folder is busy.
    fn restore_recycled(&mut self, notebook: PathBuf, id: String, last: bool) -> Option<Move> {
        let args = params(&[("notebook", &path_str(&notebook)), ("id", &id)]);
        let Some(restored) = self.try_move("recycle.restore", &args, last) else {
            return Some(Move::Restore { notebook, id });
        };
        if restored.is_some() {
            self.say(crate::tl_id!("ui.restored_to_the_original_location"));
            // The list is refreshed in place: whatever else is in the bin stays in view.
            if matches!(&self.dialog, Some(Dialog::RecycleBin { notebook: shown, .. }) if *shown == notebook) {
                self.open_recycle_bin(notebook, None);
            }
        }
        None
    }
}

/// The ids of the page at `path` and of the one `command` puts it below or after. `None` for one
/// whose file cannot be read just now.
fn pages_of(path: &Path, command: &str) -> [Option<String>; 2] {
    let Some(parent) = path.parent() else { return [None, None] };
    let id = |page: &Path| notecraft_store::tree::read_node(page).map(|node| node.id);
    let other = if command == "node.promote" {
        id(parent)
    } else {
        // In the order in which the store looks for the page before it.
        let beside = notecraft_store::tree::children(parent);
        let at = beside.iter().position(|(page, _)| page == path);
        at.and_then(|at| at.checked_sub(1)).map(|before| beside[before].1.id.clone())
    };
    [id(path), other].map(|id| id.filter(|id| !id.is_empty()))
}

/// The same, as the window shows them.
fn pages_shown(tree: &[Node], path: &Path, command: &str) -> [Option<String>; 2] {
    let parent = path.parent().and_then(|parent| node_at(tree, parent));
    let other = if command == "node.promote" {
        parent
    } else {
        parent.and_then(|parent| {
            let at = parent.children.iter().position(|page| page.path == path)?;
            parent.children.get(at.checked_sub(1)?)
        })
    };
    [node_at(tree, path), other].map(|node| node.map(|node| node.info.id.clone()).filter(|id| !id.is_empty()))
}

#[cfg(test)]
mod tests {
    //! Each holds a file in the page's folder open. Windows refuses to move the folder then, for
    //! real; elsewhere it moves at once, and the outcome is the same.
    use super::super::deletion::Target;
    use super::*;
    use notecraft_store::testing::move_folder;
    use notecraft_store::tree::{page_file, read_node};
    use std::fs::File;

    type H = egui_kittest::Harness<'static, NoteCraftApp>;

    fn window(label: &str) -> (notecraft_store::testing::TempDir, notecraft_engine::sample::Sample, H) {
        let t = notecraft_store::testing::TempDir::new(label);
        let settings = notecraft_store::Settings::at(t.path().join("settings.toml"));
        settings.set("privacy_welcome_seen", "true").expect("settings");
        let mut session = Session::new(&t.path().join("notebooks"), settings).expect("session");
        let sample = notecraft_engine::sample::create_sample(&mut session, None).expect("sample");
        let app = NoteCraftApp::new(session);
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1200.0, 800.0)).build_ui_state(|ui, app: &mut NoteCraftApp| app.show(ui), app);
        h.step();
        (t, sample, h)
    }

    fn hold(page: &Path) -> File {
        File::open(page_file(page).expect("page").1).expect("open")
    }

    /// Two new pages, one after the other, and the tree with them.
    fn two_pages(h: &mut H, sample: &notecraft_engine::sample::Sample) -> (PathBuf, PathBuf) {
        let section = sample.md_page.parent().expect("section").to_path_buf();
        let app = h.state_mut();
        let mut new = |title: &str| match app.run("node.create", &params(&[("parent", &path_str(&section)), ("kind", "page"), ("title", title)])) {
            Some(Output::Path(page)) => page,
            _ => panic!("new page"),
        };
        (new("First"), new("Second"))
    }

    fn delete(h: &mut H, page: &Path) {
        h.state_mut().review_delete(page.to_path_buf(), "a page".into(), 1);
        let Some(Dialog::Delete { targets, .. }) = h.state_mut().dialog.take() else { panic!("asked") };
        h.state_mut().delete_reviewed(&targets, false);
        assert_eq!(h.state().busy_move.is_some(), cfg!(windows), "only Windows refuses it");
    }

    fn until_moved(h: &mut H) {
        let start = Instant::now();
        while h.state().busy_move.is_some() {
            assert!(start.elapsed() < Duration::from_secs(20), "still waiting");
            h.step();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_busy_page_is_deleted_a_little_later_without_holding_the_window() {
        let (_t, sample, mut h) = window("busy-delete");
        let held = hold(&sample.deep_page);
        delete(&mut h, &sample.deep_page);
        h.step();
        drop(held);
        until_moved(&mut h);
        assert!(!sample.deep_page.exists());
        assert!(h.state().dialog.is_none() && !h.state().status_is_error, "{}", h.state().status);
    }

    #[test]
    fn a_page_that_stays_busy_is_said_not_to_be_deleted() {
        let (_t, sample, mut h) = window("busy-delete-fails");
        let held = hold(&sample.deep_page);
        delete(&mut h, &sample.deep_page);
        until_moved(&mut h);
        drop(held);
        assert_eq!(sample.deep_page.exists(), cfg!(windows));
        assert_eq!(matches!(&h.state().dialog, Some(Dialog::Alert { key, .. }) if key == "delete-failed"), cfg!(windows));
    }

    #[test]
    fn what_is_typed_while_a_page_waits_goes_with_it() {
        let (_t, sample, mut h) = window("busy-delete-typed");
        h.state_mut().open_path(&path_str(&sample.md_page));
        let held = hold(&sample.md_page);
        delete(&mut h, &sample.md_page);
        if let Some(ed) = &mut h.state_mut().editor {
            ed.body.push_str("\n\ntyped while it waited\n");
            ed.dirty_since = Some(Instant::now());
        }
        drop(held);
        until_moved(&mut h);
        let bin = notecraft_store::recycle::list(&sample.notebook).expect("bin");
        assert_eq!(bin.len(), 1);
        if cfg!(windows) {
            notecraft_store::recycle::restore(&sample.notebook, &bin[0].id).expect("restored");
            let body = notecraft_store::page::load_page(&sample.md_page).expect("page").body;
            assert!(body.contains("typed while it waited"));
        }
    }

    #[test]
    fn what_was_typed_just_before_a_page_is_deleted_is_in_the_bin() {
        let (_t, sample, mut h) = window("delete-typed");
        h.state_mut().open_path(&path_str(&sample.md_page));
        let type_in = |h: &mut H, words: &str, title: Option<&str>| {
            let ed = h.state_mut().editor.as_mut().expect("open");
            ed.body.push_str(&format!("\n\n{words}\n"));
            ed.dirty_since = Some(Instant::now());
            if let Some(title) = title {
                ed.title_buf = title.into();
            }
        };
        type_in(&mut h, "typed before the question", Some("A new title"));
        h.state_mut().review_delete(sample.md_page.clone(), "a page".into(), 1);
        let Some(Dialog::Delete { targets, .. }) = h.state_mut().dialog.take() else { panic!("asked") };
        type_in(&mut h, "typed after it", None);
        h.state_mut().delete_reviewed(&targets, false);
        until_moved(&mut h);
        assert!(!h.state().status_is_error, "{}", h.state().status);
        let bin = notecraft_store::recycle::list(&sample.notebook).expect("bin");
        assert_eq!(bin[0].title, "A new title");
        let back = notecraft_store::recycle::restore(&sample.notebook, &bin[0].id).expect("restored");
        let body = notecraft_store::page::load_page(&back).expect("page").body;
        assert!(body.contains("typed before the question") && body.contains("typed after it"), "{body}");
    }

    #[test]
    fn a_failed_move_is_told_and_keeps_the_window_open_when_the_page_is_read_again_too() {
        let (_t, sample, mut h) = window("failed-and-read-again");
        h.state_mut().open_path(&path_str(&sample.md_page));
        h.step();
        let file = page_file(&sample.md_page).expect("page").1;
        let words = std::fs::read_to_string(&file).expect("page");
        std::fs::write(&file, format!("{words}\n\nwritten by another program\n")).expect("page");
        h.state_mut().start_move(Move::Restore { notebook: sample.notebook.clone(), id: "no such item".into() });
        assert!(h.state().editor.as_ref().is_some_and(|ed| ed.body.contains("written by another program")), "read again");
        assert!(h.state().status_is_error, "{}", h.state().status);
        assert!(!h.state_mut().save_to_close());
    }

    #[test]
    fn a_page_that_took_its_place_meanwhile_is_not_deleted() {
        if !cfg!(windows) {
            return; // Nothing waits elsewhere.
        }
        let (t, sample, mut h) = window("busy-delete-replaced");
        let (page, other) = two_pages(&mut h, &sample);
        let held = hold(&page);
        delete(&mut h, &page);
        drop(held);
        move_folder(&page, &t.path().join("aside")).expect("first away");
        move_folder(&other, &page).expect("another in its place");
        until_moved(&mut h);
        assert_eq!(read_node(&page).expect("still there").title, "Second");
        assert!(matches!(&h.state().dialog, Some(Dialog::Alert { .. })));
    }

    #[test]
    fn what_is_asked_for_next_comes_after_the_move_that_waits() {
        if !cfg!(windows) {
            return; // Nothing waits elsewhere.
        }
        let (_t, sample, mut h) = window("busy-next");
        let (first, second) = two_pages(&mut h, &sample);
        let held = hold(&second);
        h.state_mut().reparent_page(&second, "node.demote");
        drop(held);
        // Asked twice, as with a key held down: there is no page before it any more.
        h.state_mut().reparent_page(&second, "node.demote");
        let below = first.join(second.file_name().expect("name"));
        assert!(below.is_dir() && !h.state().status_is_error, "{}", h.state().status);

        // A page goes with the one it is in.
        let held = hold(&below);
        let inner = [&first, &below].map(|page| Target::read(page).expect("page"));
        h.state_mut().delete_reviewed(&inner[..1], false);
        drop(held);
        h.state_mut().delete_reviewed(&inner[1..], false);
        assert!(!first.exists() && h.state().dialog.is_none() && !h.state().status_is_error, "{}", h.state().status);
    }

    #[test]
    fn a_page_is_not_put_below_another_one_than_was_before_it() {
        if !cfg!(windows) {
            return; // Nothing waits elsewhere.
        }
        let (t, sample, mut h) = window("busy-subpage");
        let (first, second) = two_pages(&mut h, &sample);
        let held = hold(&second);
        h.state_mut().reparent_page(&second, "node.demote");
        drop(held);
        move_folder(&first, &t.path().join("aside")).expect("first away");
        until_moved(&mut h);
        assert!(second.exists() && h.state().status_is_error);
    }

    #[test]
    fn a_busy_item_is_restored_a_little_later_and_the_list_follows() {
        let (_t, sample, mut h) = window("busy-restore");
        notecraft_store::recycle::delete(&sample.notebook, &sample.deep_page).expect("deleted");
        h.state_mut().open_recycle_bin(sample.notebook.clone(), None);
        let id = notecraft_store::recycle::list(&sample.notebook).expect("bin")[0].id.clone();
        let held = hold(&sample.notebook.join(".notecraft/recycle-bin").join(&id).join("item"));
        for _ in 0..if cfg!(windows) { 2 } else { 1 } {
            h.state_mut().start_move(Move::Restore { notebook: sample.notebook.clone(), id: id.clone() });
        }
        drop(held);
        until_moved(&mut h);
        assert!(sample.deep_page.exists() && !h.state().status_is_error, "{}", h.state().status);
        assert!(matches!(&h.state().dialog, Some(Dialog::RecycleBin { items, .. }) if items.is_empty()));
    }

    #[test]
    fn an_item_deleted_for_good_while_its_restore_waits_does_not_come_back() {
        use egui_kittest::kittest::Queryable as _;
        if !cfg!(windows) {
            return; // Nothing waits elsewhere.
        }
        let (_t, sample, mut h) = window("busy-restore-purge");
        notecraft_store::recycle::delete(&sample.notebook, &sample.deep_page).expect("deleted");
        h.state_mut().open_recycle_bin(sample.notebook.clone(), None);
        let id = notecraft_store::recycle::list(&sample.notebook).expect("bin")[0].id.clone();
        let held = hold(&sample.notebook.join(".notecraft/recycle-bin").join(&id).join("item"));
        h.state_mut().start_move(Move::Restore { notebook: sample.notebook.clone(), id: id.clone() });
        h.state_mut().dialog = Some(Dialog::PurgeRecycleItem { notebook: sample.notebook.clone(), id, title: "a page".into() });
        for _ in 0..3 {
            h.step();
        }
        assert!(h.state().busy_move.is_some(), "it waits under the question");
        drop(held);
        h.get_by_label(crate::tl_id!("ui.delete_permanently")).click();
        h.step();
        h.step();
        assert!(h.state().busy_move.is_none() && !sample.deep_page.exists());
        assert!(notecraft_store::recycle::list(&sample.notebook).expect("bin").is_empty());
    }

    #[test]
    fn closing_the_window_makes_the_move_that_waits_or_stays_open_to_say_it_failed() {
        let (_t, sample, mut h) = window("busy-close");
        let held = hold(&sample.deep_page);
        delete(&mut h, &sample.deep_page);
        assert_eq!(h.state_mut().save_to_close(), !cfg!(windows), "it stayed busy");
        assert_eq!(h.state_mut().save_to_close(), !cfg!(windows), "also when asked again in the same frame");
        h.step();
        delete_again(&mut h, &sample.deep_page);
        drop(held);
        assert!(h.state_mut().save_to_close() && !sample.deep_page.exists());
    }

    fn delete_again(h: &mut H, page: &Path) {
        if page.exists() {
            h.state_mut().dialog = None;
            delete(h, page);
        }
    }
}
