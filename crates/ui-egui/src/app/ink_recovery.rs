//! A drawing too large to save (issue #1259). The page's file cannot take the new ink, so it would
//! be only in memory: a copy is kept outside the notebook without being asked for, brought up to
//! date as the drawing changes, and a dialog says so instead of a line in the status bar.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

use egui::Context;

use super::{Dialog, NoteCraftApp};

/// The least time between two copies: each holds the whole drawing, which is large.
const COPY_EVERY: Duration = Duration::from_secs(3);
/// How long after a copy that could not be written the next try is made.
const RETRY_AFTER: Duration = Duration::from_secs(30);

/// What a copy holds: the page, and which state of its ink.
type Held = (PathBuf, u64, u64);

/// The copy kept of a drawing that cannot be saved.
#[derive(Default)]
pub(super) struct InkRecovery {
    /// The archive this window writes, replaced by each newer copy.
    copy: Option<PathBuf>,
    /// What was last written, or tried.
    tried: Option<Held>,
    tried_at: Option<Instant>,
    writing: Option<Receiver<std::io::Result<PathBuf>>>,
    /// The page is in a protected section, so nothing is copied out of it.
    protected: bool,
    /// Why the last copy could not be written.
    problem: Option<String>,
    /// Whether the user was told about this drawing.
    told: bool,
}

/// The question asked about ink that cannot be saved. Discarding is for the ink shown when it was
/// asked, and no other.
pub(super) struct InkTooLarge {
    held: Held,
    closing: bool,
}

impl NoteCraftApp {
    fn ink_cannot_be_saved(&self) -> bool {
        self.pad.as_ref().is_some_and(crate::inkpad::Pad::needs_recovery_archive)
    }

    fn ink_held(&self) -> Option<Held> {
        Some((self.editor.as_ref()?.dir.clone(), self.ink_changes, self.pad.as_ref()?.edits))
    }

    fn recovery_folder(&self) -> PathBuf {
        self.session.settings.path().with_file_name("ink-recovery")
    }

    /// Each frame: keeps the copy up to date while the drawing cannot be saved, and says so once.
    pub(super) fn poll_ink_recovery(&mut self, ctx: &Context) {
        if !self.ink_cannot_be_saved() {
            // Saved, or gone. The copy stays; a later drawing that is too large gets its own.
            if self.ink_recovery.told || self.ink_recovery.tried.is_some() {
                self.ink_recovery = InkRecovery::default();
            }
            return;
        }
        // Refusing to lock the section has said it already.
        self.ink_recovery.told |= matches!(self.dialog, Some(Dialog::LockSavedSection(_)));
        self.take_ink_copy();
        let held = self.ink_held();
        let drawing = ctx.input(|i| i.pointer.any_down()) || self.pad.as_ref().is_some_and(crate::inkpad::Pad::stroke_in_progress);
        let asking = matches!(self.dialog, Some(Dialog::InkTooLarge(_)));
        let wait = if held != self.ink_recovery.tried {
            // While the question is open its Discard waits for the copy.
            Some(if asking { Duration::ZERO } else { COPY_EVERY })
        } else {
            (self.ink_recovery.problem.is_some() && !self.ink_recovery.protected).then_some(RETRY_AFTER)
        };
        if let Some(wait) = wait.filter(|_| self.ink_recovery.writing.is_none() && (asking || !drawing)) {
            match self.ink_recovery.tried_at.map(|at| at.elapsed()).filter(|passed| *passed < wait) {
                Some(passed) => ctx.request_repaint_after(wait - passed),
                None => self.start_ink_copy(),
            }
        }
        if self.ink_recovery.writing.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if !self.ink_recovery.told && !drawing {
            self.ask_about_large_ink(false);
            if self.ink_recovery.told {
                // This frame has drawn its dialogs already.
                ctx.request_repaint();
            }
        }
    }

    /// Starts a copy off the window's thread. A protected section gets none: the archive has no
    /// password.
    fn start_ink_copy(&mut self) {
        self.ink_recovery.tried = self.ink_held();
        self.ink_recovery.tried_at = Some(Instant::now());
        self.ink_recovery.protected = false;
        let page = match self.recovery_archive_page() {
            Ok(page) => page,
            Err(reason) => {
                let protected = reason == crate::tl_id!("ui.this_section_is_password_protected");
                let why = if protected { crate::tl_id!("ui.ink_too_large_protected") } else { reason };
                self.ink_recovery.protected = protected;
                self.ink_recovery.problem = Some(why.to_string());
                return;
            }
        };
        let (Some(pad), Some(ed)) = (self.pad.as_ref(), self.editor.as_ref()) else { return };
        let id = ed.page_id.clone().unwrap_or_default();
        let (drawing, title, body) = (pad.drawing().clone(), ed.title_buf.clone(), ed.body_to_save());
        let (folder, copy) = (self.recovery_folder(), self.ink_recovery.copy.clone());
        let (tx, rx) = std::sync::mpsc::channel();
        let write = move || {
            let written = crate::inkpad::write_recovery_archive(&drawing, &folder, &title, &body, copy.as_deref(), || still_public(&page, &id));
            let _ = tx.send(written.and_then(|path| keep_if_public(&page, &id, path)));
        };
        match std::thread::Builder::new().name("notecraft-ink-copy".into()).spawn(write) {
            Ok(_) => self.ink_recovery.writing = Some(rx),
            Err(e) => self.ink_recovery.problem = Some(crate::i18n::format_message_id("ui.could_not_save_the_copy_why", &[("why", &e.to_string())])),
        }
    }

    /// Takes in the copy under way once it is done.
    fn take_ink_copy(&mut self) {
        let Some(rx) = self.ink_recovery.writing.take() else { return };
        let told = self.ink_recovery.told;
        let why = match rx.try_recv() {
            Ok(Ok(path)) => {
                self.ink_recovery.copy = Some(path);
                self.ink_recovery.problem = None;
                self.ink_recovery.tried_at = Some(Instant::now());
                return;
            }
            Err(TryRecvError::Empty) => {
                self.ink_recovery.writing = Some(rx);
                return;
            }
            Ok(Err(e)) => e.to_string(),
            Err(TryRecvError::Disconnected) => "the write stopped".to_string(),
        };
        self.ink_recovery.tried_at = Some(Instant::now());
        let problem = crate::i18n::format_message_id("ui.could_not_save_the_copy_why", &[("why", &why)]);
        if told {
            self.complain(&problem);
        }
        self.ink_recovery.problem = Some(problem);
    }

    /// Asks what to do about ink that cannot be saved, unless something else is being asked.
    pub(super) fn ask_about_large_ink(&mut self, closing: bool) {
        // Asked already, and now the window is to close: the same question, about closing.
        if closing && let Some(Dialog::InkTooLarge(asked)) = &mut self.dialog {
            asked.closing = true;
            return;
        }
        if !self.ink_cannot_be_saved() || self.page_conflict || self.dialog.is_some() || self.own_modal_open() {
            return;
        }
        let Some(held) = self.ink_held() else { return };
        self.ink_recovery.told = true;
        self.dialog = Some(Dialog::InkTooLarge(InkTooLarge { held, closing }));
    }

    /// Draws the question. Whether it stays open.
    pub(super) fn confirm_large_ink(&mut self, ctx: &Context, asked: &InkTooLarge) -> bool {
        if !self.ink_cannot_be_saved() {
            return false;
        }
        let protected = self.ink_recovery.protected;
        // Discarding waits until what is given up is in the copy, or it is shown why it is not.
        let copying = self.ink_recovery.writing.is_some() || self.ink_held() != self.ink_recovery.tried;
        let no_copy = self.ink_recovery.problem.is_some();
        let kept = match (&self.ink_recovery.problem, &self.ink_recovery.copy) {
            (Some(problem), _) => problem.clone(),
            (None, Some(copy)) => crate::i18n::format_message_id("ui.ink_too_large_copy_in_path", &[("path", &self.shown(copy))]),
            (None, None) => crate::tl_id!("ui.saving").to_string(),
        };
        let (mut back, mut save, mut discard) = (false, false, false);
        let title = crate::tl_id!("ui.ink_too_large_title");
        let backdrop = super::modal_backdrop(ctx, "ink-too-large-backdrop");
        egui::Window::new(title)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .frame(super::modal_frame(&self.tokens))
            .show(ctx, |ui| {
                super::stay_above(ui, backdrop);
                ui.set_width((ctx.content_rect().width() - 40.0).clamp(80.0, 460.0));
                super::modal_title(ui, &self.tokens, title);
                if asked.closing {
                    ui.label(crate::tl_id!("ui.ink_too_large_closing"));
                }
                ui.label(crate::tl_id!("ui.ink_too_large_about"));
                if !kept.is_empty() {
                    ui.add_space(8.0);
                    ui.label(&kept);
                }
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    let no = super::modal_button(ui, &self.tokens, crate::tl_id!("ui.ink_too_large_back"), true);
                    let copy = super::modal_button_enabled(ui, &self.tokens, crate::tl_id!("ui.save_a_copy"), false, !protected);
                    let label =
                        if asked.closing { crate::tl_id!("ui.ink_too_large_discard_close") } else { crate::tl_id!("ui.ink_too_large_discard") };
                    let yes = ui.add_enabled_ui(!copying, |ui| super::modal_button_destructive(ui, &self.tokens, label)).inner;
                    if protected {
                        super::hold_modal_focus(&no, &[&no, &yes]);
                    } else {
                        super::hold_modal_focus(&no, &[&no, &copy, &yes]);
                    }
                    (back, save, discard) = (no.clicked(), copy.clicked(), yes.clicked());
                });
            });
        back |= ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if back {
            return false;
        }
        if save {
            // The status bar says where it went, or why it did not.
            self.export_ink_recovery();
            return false;
        }
        if discard {
            if !no_copy && !self.ink_recovery.copy.as_deref().is_some_and(Path::is_file) {
                // It was deleted meanwhile: another is written before anything is given up.
                self.ink_recovery.tried = None;
                return true;
            }
            if !self.discard_large_ink(asked) {
                self.complain(crate::tl_id!("ui.the_page_changed_try_again"));
            } else if asked.closing {
                self.request_window_close(ctx);
            }
            return false;
        }
        true
    }

    /// Puts the page back to its last saved ink. The words are saved first, and the ink given up is
    /// in the copy, unless the section is protected or the copy cannot be written.
    fn discard_large_ink(&mut self, asked: &InkTooLarge) -> bool {
        let same = |app: &Self| app.ink_held().as_ref() == Some(&asked.held) && !app.page_conflict;
        if !same(self) {
            return false;
        }
        if !self.save_page_here((false, false)) || !same(self) {
            return false;
        }
        self.save_pending_title();
        self.reload_without_ink(&asked.held.0)
    }

    fn reload_without_ink(&mut self, page: &Path) -> bool {
        let Some(pad) = self.pad.as_mut() else { return false };
        pad.dirty = false;
        if self.is_dirty() {
            // The title could not be saved: nothing is given up yet.
            if let Some(pad) = self.pad.as_mut() {
                pad.dirty = true;
            }
            return false;
        }
        self.ink_save_at = None;
        let revision = self.page_revision.take();
        self.open_page_inner(page);
        if self.page_revision.is_none() {
            // It could not be read again: the ink shown is still the unsaved one.
            self.page_revision = revision;
            if let Some(pad) = self.pad.as_mut() {
                pad.dirty = true;
            }
            return false;
        }
        true
    }

    /// A section was just protected. Copies made before are not, and may be of its pages.
    pub(super) fn warn_of_open_ink_copies(&mut self) {
        let folder = self.recovery_folder();
        // Also one still being written, or left half written, which has another name.
        let any = std::fs::read_dir(&folder).is_ok_and(|mut all| all.next().is_some());
        if any {
            let message = crate::i18n::format_message_id("ui.ink_copies_not_protected_in_path", &[("path", &self.shown(&folder))]);
            self.alert("ink-copies-not-protected", "NoteCraft", &message);
        }
    }
}

/// Takes a copy just written away again when its page was protected, or went, while it was made.
fn keep_if_public(page: &Path, id: &str, copy: PathBuf) -> std::io::Result<PathBuf> {
    match still_public(page, id) {
        Ok(()) => Ok(copy),
        Err(changed) => std::fs::remove_file(&copy).and(Err(changed)),
    }
}

/// Whether the page with this id is still in this folder, outside any protected section.
fn still_public(page: &Path, id: &str) -> std::io::Result<()> {
    if notecraft_store::protect::section_of(page).is_none() && notecraft_store::tree::read_node(page).is_some_and(|node| node.id == id) {
        return Ok(());
    }
    Err(std::io::Error::other(crate::tl_id!("ui.the_page_changed_try_again")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable as _;

    /// A fresh passphrase for each call. Tests must not repeat one literal secret:
    /// CodeQL flags it as `rust/hard-coded-cryptographic-value`.
    fn test_passphrase() -> String {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        format!("test-{}-{n}-{nanos}", std::process::id())
    }

    #[test]
    fn test_passphrases_differ_between_calls() {
        let first = test_passphrase();
        let second = test_passphrase();
        assert!(!first.is_empty());
        assert_ne!(first, second);
    }

    type H = egui_kittest::Harness<'static, NoteCraftApp>;

    fn window(name: &str) -> (notecraft_store::testing::TempDir, PathBuf, H) {
        let t = notecraft_store::testing::TempDir::new(name);
        let settings = notecraft_store::Settings::at(t.path().join("settings.toml"));
        settings.set("privacy_welcome_seen", "true").expect("settings");
        let mut session = notecraft_engine::Session::new(&t.path().join("notebooks"), settings).expect("session");
        let page = notecraft_engine::sample::create_sample(&mut session, None).expect("sample").html_page;
        let mut app = NoteCraftApp::new(session);
        app.open_path(&page.to_string_lossy());
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1400.0, 800.0))
            .with_accessibility_check(false)
            .build_ui_state(|ui, app: &mut NoteCraftApp| app.show(ui), app);
        h.run_steps(5);
        (t, page, h)
    }

    /// Ink over the limit, and a save of it that was refused.
    fn too_much_ink(h: &mut H) {
        let app = h.state_mut();
        app.pad.as_mut().expect("open ink").fixture_make_ink_over_limit();
        app.ink_changes += 1;
        app.save_ink_here();
        assert!(app.is_dirty() && !app.page_conflict);
    }

    fn copies(t: &notecraft_store::testing::TempDir) -> Vec<PathBuf> {
        std::fs::read_dir(t.path().join("ink-recovery")).map(|all| all.flatten().map(|e| e.path()).collect()).unwrap_or_default()
    }

    fn strokes_in(copy: &Path) -> usize {
        let mut archive = zip::ZipArchive::new(std::fs::File::open(copy).expect("copy")).expect("zip");
        let mut text = String::new();
        std::io::Read::read_to_string(&mut archive.by_name("drawing.svg").expect("drawing"), &mut text).expect("svg");
        text.matches("nc:dabs").count()
    }

    /// Steps until the copy holds the ink as it is.
    fn until_copied(h: &mut H) {
        for _ in 0..600 {
            h.step();
            if h.state().ink_recovery.writing.is_none() && h.state().ink_held() == h.state().ink_recovery.tried {
                h.run_steps(3);
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the copy was never finished");
    }

    /// Steps until the copy has been written and the question is asked.
    fn until_asked(h: &mut H) {
        for _ in 0..600 {
            h.step();
            if matches!(h.state().dialog, Some(Dialog::InkTooLarge(_))) {
                h.run_steps(3);
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("nothing was said about the ink: {}", h.state().status);
    }

    #[test]
    fn ink_that_cannot_be_saved_is_copied_without_being_asked_for() {
        let (t, page, mut h) = window("ink-copied-unasked");
        too_much_ink(&mut h);
        until_asked(&mut h);
        let kept = copies(&t);
        assert_eq!(kept.len(), 1, "{}", h.state().status);
        assert_eq!(strokes_in(&kept[0]), h.state().pad.as_ref().expect("ink").strokes(), "all of the ink is in it");
        assert!(!page.join(crate::inkpad::FILE).exists());
        h.get_by_label("Go Back").click();
        h.run_steps(4);
        assert!(h.state().dialog.is_none() && h.state().is_dirty(), "going back gives nothing up");
    }

    #[test]
    fn waiting_behind_another_dialog_does_not_keep_the_window_redrawing() {
        let (_t, _, mut h) = window("ink-behind-dialog");
        h.state_mut().alert("in-the-way", "NoteCraft", "Something else.");
        too_much_ink(&mut h);
        until_copied(&mut h);
        h.run_steps(10);
        assert!(!h.state().ink_recovery.told, "it still waits to be asked");
        let causes = h.ctx.repaint_causes();
        assert!(!causes.iter().any(|cause| cause.file.ends_with("ink_recovery.rs")), "{causes:?}");
    }

    #[test]
    fn closing_from_the_file_screen_copies_the_ink_so_it_can_be_discarded() {
        let (t, _, mut h) = window("ink-close-from-file");
        h.state_mut().backstage = Some("Info");
        too_much_ink(&mut h);
        assert!(!h.state_mut().save_to_close(), "unsaved ink keeps the window open");
        until_copied(&mut h);
        h.get_by_label("Discard New Ink and Close").click();
        h.run_steps(4);
        assert_eq!(copies(&t).len(), 1, "what was given up is in the copy");
        assert!(!h.state().is_dirty(), "{}", h.state().status);
    }

    #[test]
    fn a_later_stroke_replaces_the_copy_and_is_not_asked_about_again() {
        let (t, _, mut h) = window("ink-copy-kept-current");
        too_much_ink(&mut h);
        until_asked(&mut h);
        h.get_by_label("Go Back").click();
        h.run_steps(4);
        let app = h.state_mut();
        let pad = app.pad.as_mut().expect("ink");
        let before = pad.strokes();
        pad.fixture_add_stroke_over_limit();
        app.ink_changes += 1;
        app.save_ink_here();
        app.ink_recovery.tried_at = None;
        for _ in 0..600 {
            h.step();
            if h.state().ink_recovery.writing.is_none() && h.state().ink_held() == h.state().ink_recovery.tried {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let kept = copies(&t);
        assert_eq!(kept.len(), 1, "the copy is brought up to date, not added to");
        assert_eq!(strokes_in(&kept[0]), before + 1);
        assert!(h.state().dialog.is_none(), "said once");
    }

    #[test]
    fn closing_asks_and_discarding_keeps_the_copy_and_the_saved_ink() {
        let (t, page, mut h) = window("ink-close-discard");
        let app = h.state_mut();
        let mut stroke = notecraft_ink::Stroke::new(notecraft_ink::Tool::Pen, notecraft_ink::Rgb::BLACK, 2.0);
        stroke.dabs = vec![notecraft_ink::Dab::new(10.0, 20.0, 1.0), notecraft_ink::Dab::new(60.0, 20.0, 1.0)];
        app.pad.as_mut().expect("ink").fixture_draw(stroke);
        app.save_now();
        let saved = std::fs::read(page.join(crate::inkpad::FILE)).expect("saved ink");
        too_much_ink(&mut h);
        assert!(!h.state_mut().before_close(), "unsaved ink keeps the window open");
        assert!(matches!(&h.state().dialog, Some(Dialog::InkTooLarge(asked)) if asked.closing));
        until_copied(&mut h);
        h.get_by_label("Discard New Ink and Close").click();
        h.run_steps(4);
        assert_eq!(copies(&t).len(), 1, "what was given up is in the copy");
        assert!(!h.state().is_dirty(), "{}", h.state().status);
        assert_eq!(h.state().pad.as_ref().expect("ink").strokes(), 1);
        assert_eq!(std::fs::read(page.join(crate::inkpad::FILE)).expect("ink"), saved);
        assert!(h.state_mut().before_close(), "now it closes");
    }

    #[test]
    fn closing_while_the_warning_is_open_asks_about_closing() {
        let (_t, _, mut h) = window("ink-warned-then-closed");
        too_much_ink(&mut h);
        until_asked(&mut h);
        assert!(matches!(&h.state().dialog, Some(Dialog::InkTooLarge(asked)) if !asked.closing));
        assert!(!h.state_mut().before_close());
        assert!(matches!(&h.state().dialog, Some(Dialog::InkTooLarge(asked)) if asked.closing));
    }

    #[test]
    fn a_discard_for_other_ink_than_was_shown_is_refused() {
        let (_t, _, mut h) = window("ink-discard-stale");
        too_much_ink(&mut h);
        let app = h.state_mut();
        let asked = InkTooLarge { held: app.ink_held().expect("ink"), closing: false };
        // Undone, turned or recoloured: as many strokes as before, but not the same ones.
        app.pad.as_mut().expect("ink").hold_all();
        assert!(app.pad.as_mut().expect("ink").turn_held(notecraft_ink::pick::Turn::Right));
        assert!(!app.discard_large_ink(&asked));
        assert!(app.is_dirty());
    }

    #[test]
    fn ink_in_a_protected_section_is_never_copied_out_but_is_warned_about() {
        let (t, page, mut h) = window("ink-protected-no-copy");
        let section = page.parent().expect("section").to_path_buf();
        let app = h.state_mut();
        let passphrase = test_passphrase();
        app.protect_section(&section, &passphrase).expect("protect");
        app.unlock_section(&section, &passphrase).expect("unlock");
        app.open_page_inner(&page);
        assert_eq!(app.current_page(), Some(page.as_path()));
        too_much_ink(&mut h);
        until_asked(&mut h);
        assert!(copies(&t).is_empty());
        assert!(h.query_by_label(crate::tl_id!("ui.ink_too_large_protected")).is_some(), "it says why there is no copy");
        h.get_by_label("Discard New Ink").click();
        h.run_steps(4);
        assert!(!h.state().is_dirty(), "{}", h.state().status);
        assert!(copies(&t).is_empty());
    }

    #[test]
    fn a_stroke_past_the_stroke_limit_is_kept_and_warned_about() {
        let mut drawing = notecraft_ink::Drawing::new(600.0, 800.0);
        let mut mark = notecraft_ink::Stroke::new(notecraft_ink::Tool::Pen, notecraft_ink::Rgb::BLACK, 2.0);
        mark.dabs = vec![notecraft_ink::Dab::new(10.0, 10.0, 1.0), notecraft_ink::Dab::new(20.0, 20.0, 1.0)];
        drawing.strokes = vec![mark.clone(); notecraft_ink::MAX_STROKES];
        assert!(!drawing.add(mark.clone()), "a file is still read up to the limit only");
        assert!(drawing.add_past_limit(mark));
        assert!(notecraft_ink::svg::write_editable(&drawing).is_err(), "so the save fails, and that is what warns");
    }

    #[test]
    fn a_notebook_with_ink_that_cannot_be_saved_is_not_closed() {
        let (_t, page, mut h) = window("ink-close-notebook");
        too_much_ink(&mut h);
        let notebook = h.state().session.tree().iter().find(|n| page.starts_with(&n.path)).expect("notebook").path.clone();
        h.state_mut().apply(super::super::Act::CloseNotebook(notebook));
        assert!(h.state().is_dirty() && h.state().pad.is_some(), "the ink is still there");
        assert!(matches!(h.state().dialog, Some(Dialog::InkTooLarge(_))));
    }

    #[test]
    fn discarding_ink_keeps_the_words_and_title_typed_since() {
        let (_t, page, mut h) = window("ink-discard-words");
        too_much_ink(&mut h);
        until_asked(&mut h);
        let ed = h.state_mut().editor.as_mut().expect("page");
        ed.title_buf = "A new title".into();
        let words = notecraft_formats::markdown::Span { text: "Typed after the limit".into(), ..Default::default() };
        ed.blocks.push(notecraft_formats::Block::Paragraph(vec![words], Vec::new()));
        ed.count_inserted_in_boxes(ed.blocks.len() - 1, 1);
        ed.rebuild_body();
        NoteCraftApp::mark_dirty_from_blocks(ed);
        until_copied(&mut h);
        h.get_by_label("Discard New Ink").click();
        h.run_steps(4);
        assert!(!h.state().is_dirty(), "{}", h.state().status);
        let saved = notecraft_store::page::load_page(&page).expect("page");
        assert_eq!(saved.title, "A new title");
        assert!(saved.body.contains("Typed after the limit"), "{}", saved.body);
    }

    #[test]
    fn a_copy_that_cannot_be_written_is_said_and_does_not_trap_the_page() {
        let (t, _, mut h) = window("ink-copy-fails");
        std::fs::write(t.path().join("ink-recovery"), "in the way").expect("a file where the folder goes");
        too_much_ink(&mut h);
        until_asked(&mut h);
        assert!(h.state().ink_recovery.problem.is_some());
        h.get_by_label("Discard New Ink").click();
        h.run_steps(4);
        assert!(!h.state().is_dirty(), "{}", h.state().status);
    }

    #[test]
    fn a_copy_finished_after_its_section_was_protected_is_taken_away() {
        let (t, page, _h) = window("ink-copy-race");
        let copy = t.path().join("copy.zip");
        std::fs::write(&copy, "ink").expect("copy");
        let id = notecraft_store::tree::read_node(&page).expect("page").id;
        assert_eq!(keep_if_public(&page, &id, copy.clone()).expect("public page"), copy);
        notecraft_store::protect::protect(page.parent().expect("section"), &test_passphrase()).expect("protect");
        assert!(keep_if_public(&page, &id, copy.clone()).is_err());
        assert!(!copy.exists());
    }

    #[test]
    fn a_copy_is_taken_away_when_another_page_has_its_folder() {
        let (t, page, _h) = window("ink-copy-page-replaced");
        let copy = t.path().join("copy.zip");
        std::fs::write(&copy, "ink").expect("copy");
        assert!(keep_if_public(&page, "the page that was here", copy.clone()).is_err());
        assert!(!copy.exists());
    }

    #[test]
    fn protecting_a_section_tells_of_a_copy_still_being_written() {
        let (t, page, mut h) = window("ink-copy-unfinished");
        std::fs::create_dir(t.path().join("ink-recovery")).expect("folder");
        std::fs::write(t.path().join("ink-recovery/.tmpAbC123"), "ink").expect("unfinished copy");
        h.state_mut().protect_section(page.parent().expect("section"), &test_passphrase()).expect("protect");
        assert!(matches!(&h.state().dialog, Some(Dialog::Alert { key, .. }) if key == "ink-copies-not-protected"));
    }

    #[test]
    fn the_name_of_a_deleted_copy_is_not_used_again() {
        let t = notecraft_store::testing::TempDir::new("ink-copy-names");
        let drawing = notecraft_ink::Drawing::new(600.0, 800.0);
        let write = || crate::inkpad::write_recovery_archive(&drawing, t.path(), "", "", None, || Ok(())).expect("copy");
        let mut names = std::collections::HashSet::new();
        for _ in 0..20 {
            let copy = write();
            std::fs::remove_file(&copy).expect("delete");
            assert!(names.insert(copy), "a name came back");
        }
    }

    #[test]
    fn protecting_a_section_tells_of_copies_that_have_no_password() {
        let (t, page, mut h) = window("ink-copies-told");
        std::fs::create_dir(t.path().join("ink-recovery")).expect("folder");
        std::fs::write(t.path().join("ink-recovery/page-recovery-1.zip"), "ink").expect("copy");
        h.state_mut().protect_section(page.parent().expect("section"), &test_passphrase()).expect("protect");
        assert!(matches!(&h.state().dialog, Some(Dialog::Alert { key, .. }) if key == "ink-copies-not-protected"));
    }
}
