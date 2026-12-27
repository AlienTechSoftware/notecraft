//! Password-protected sections in the window (issue #523).
//!
//! A section's menu protects it with a password, unlocks, locks, changes the password or takes it
//! away; Review > Password does the same for the open section and Review > Lock All locks every
//! section this window unlocked. A locked section shows a box for its password where its pages
//! would be. The store seals the section's content (see `notecraft_store::protect`); the window
//! holds the key of each section it unlocked, in memory only, and locks them all again after a
//! while with no input, and when it closes. A section the program left unlocked when it last
//! stopped is found when the window starts, and its password asked for to lock it again.

use super::{Dialog, NoteCraftApp};
use crate::floating::{self, Glyph};
use crate::icons::Icon;
use crate::offthread;
use egui::{Context, Ui};
use notecraft_model::NodeKind;
use notecraft_store::protect::{self, Key, State};
use notecraft_store::tree::Node;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;
use zeroize::Zeroize;

/// The setting for how many minutes without input lock the window's unlocked sections again.
pub(super) const IDLE_KEY: &str = "section_lock_idle_minutes";
const IDLE_DEFAULT: u32 = 10;

/// What a section's password is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Give a section a password (and lock it).
    Protect,
    /// Change it: the old one, then the new one twice.
    Change,
    /// Take it away: the section is kept unlocked, as an ordinary section.
    Remove,
    /// Lock a section left unlocked when the program last stopped.
    LockLeftOpen,
}

/// The password window open for a section.
pub(super) struct Asking {
    section: PathBuf,
    ask: Ask,
    password: String,
    new_password: String,
    confirm: String,
    problem: Option<String>,
    focus: bool,
}

impl SectionLocks {
    /// Whether the section password window is open.
    pub(super) fn window_open(&self) -> bool {
        self.asking.is_some()
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        self.password.zeroize();
        self.new_password.zeroize();
        self.confirm.zeroize();
    }
}

/// Bind an explicit discard to the exact page and edits shown in the confirmation.
pub(super) struct LockSaved {
    section: PathBuf,
    page: PathBuf,
    page_id: Option<String>,
    generation: u64,
    ink_changes: u64,
    title: String,
}

/// The window's protected sections.
#[derive(Default)]
pub(super) struct SectionLocks {
    /// The key of each section this window unlocked.
    keys: HashMap<PathBuf, Key>,
    asking: Option<Asking>,
    /// Sections found unlocked when the window started, still to be asked about.
    left_open: Vec<PathBuf>,
    /// Whether the notebooks were looked at for sections left unlocked.
    recovered: bool,
    /// When input was last seen, in egui's seconds.
    last_input: f64,
    /// What is typed in the locked section's password box, and why the last try failed.
    typed: String,
    problem: Option<(PathBuf, String)>,
    /// The sections that were locked when the tree was last looked at.
    locked: HashSet<PathBuf>,
    /// Pictures drawn from a section just locked are still in egui's memory: forgotten next frame.
    forget_pictures: bool,
    /// Minutes without input before unlocked sections lock again; read again after each unlock.
    idle_minutes: Option<u32>,
}

/// The locked sections among `nodes`, at any depth. Pages are not looked at.
fn locked_in(nodes: &[Node]) -> HashSet<PathBuf> {
    fn walk(nodes: &[Node], out: &mut HashSet<PathBuf>) {
        for node in nodes {
            match node.info.kind {
                NodeKind::Notebook | NodeKind::SectionGroup => walk(&node.children, out),
                NodeKind::Section if node.info.protected == Some(State::Locked) => {
                    out.insert(node.path.clone());
                }
                NodeKind::Section | NodeKind::Page => {}
            }
        }
    }
    let mut out = HashSet::new();
    walk(nodes, &mut out);
    out
}

impl NoteCraftApp {
    /// The section the open page is in, or the one selected in the navigator.
    pub(super) fn section_of_open_page(&self) -> Option<PathBuf> {
        let at = self.editor.as_ref().map(|ed| ed.dir.clone()).or_else(|| self.selected.clone())?;
        at.ancestors().find(|dir| self.kind_in_tree(dir) == Some(NodeKind::Section)).map(Path::to_path_buf)
    }

    /// Whether the open page is in `section`; it is saved first, and `false` with an error when it
    /// cannot be, so nothing unsaved is sealed away or lost.
    fn leave_section(&mut self, section: &Path) -> Result<(), String> {
        // A search still being made reads this section's pages: it is done before they go.
        self.finish_lookups();
        if self.editor.as_ref().is_none_or(|ed| !ed.dir.starts_with(section)) {
            return Ok(());
        }
        self.save_now();
        if self.is_dirty() || self.page_conflict {
            return Err(crate::tl_id!("ui.section_lock_save_first").to_string());
        }
        if let Some(left) = self.editor.as_ref().map(|e| e.dir.clone()) {
            self.note_read(&left, false);
        }
        self.editor = None;
        self.pad = None;
        self.opening = None;
        self.page_revision = None;
        self.selected = Some(section.to_path_buf());
        Ok(())
    }

    /// After a section was locked or unlocked: only it is read again.
    fn section_changed(&mut self, section: &Path) {
        let section = [section.to_path_buf()];
        self.session.refresh_folders(&section);
        self.search_feed.note(&section);
    }

    /// After a section is sealed: nothing read from it stays in the window's memory.
    fn sealed(&mut self, section: &Path) {
        self.section_locks.keys.remove(section);
        if self.crop.as_ref().is_some_and(|crop| crop.dir.starts_with(section)) {
            self.crop = None;
        }
        self.section_locks.forget_pictures = true;
        crate::pageedit::forget_copied();
        notecraft_store::search::forget_under(section);
        if self.selected.as_ref().is_some_and(|s| s.starts_with(section)) {
            self.selected = Some(section.to_path_buf());
        }
        self.section_changed(section);
        // A page moved into it may still be known by where it was: the next search looks at all.
        self.search_feed.note(&[]);
        self.forget_words(section);
        // Of what was moved into it, only where it was is known: every page is looked for.
        offthread::ask("notecraft-forget", Duration::ZERO, notecraft_store::search::forget_missing);
        self.section_locks.locked.insert(section.to_path_buf());
    }

    /// Lets go of every word of the pages in `section` that the window kept, and of what is still
    /// being found: it may have been read before the section was locked.
    pub(super) fn forget_words(&mut self, section: &Path) {
        let outside = |page: &Path| !page.starts_with(section);
        let reading = self.recent_coming.is_some() || self.authors_coming.is_some();
        self.forget_spelling();
        (self.search_coming, self.search_next, self.tags_coming) = (None, None, None);
        (self.recent_coming, self.authors_coming, self.unread_coming) = (None, None, None);
        self.clear_hits();
        if let Some(pinned) = self.pinned_search.as_mut() {
            let chosen = pinned.chosen.and_then(|at| pinned.hits.get(at)).map(|hit| hit.path.clone());
            let kept = std::mem::take(&mut pinned.hits).into_iter().zip(std::mem::take(&mut pinned.trails));
            (pinned.hits, pinned.trails) = kept.filter(|(hit, _)| outside(&hit.path)).unzip();
            pinned.chosen = chosen.and_then(|page| pinned.hits.iter().position(|hit| hit.path == page));
        }
        self.take_tags(Vec::new());
        self.unread.retain(|page| outside(page));
        self.page_stamps = Default::default();
        self.page_find.take_if(|find| !outside(&find.page));
        self.reader.take_if(|reader| reader.page.as_ref().is_some_and(|page| !outside(page)));
        self.thesaurus.take_if(|pane| !outside(&pane.page));
        self.print.take_if(|dialog| !outside(dialog.page()));
        // What is read from ink is of the page open, and is not in its folder.
        let ink = self.ink_text.is_some() && self.editor.as_ref().is_none_or(|ed| !outside(&ed.dir));
        if ink || self.picture_text.as_ref().is_some_and(|dialog| dialog.pictures().iter().any(|picture| !outside(picture))) {
            (self.picture_text, self.ink_text) = (None, None);
        }
        if self.code.dir.as_ref().is_some_and(|dir| !outside(dir)) {
            self.code = Default::default();
        }
        self.linked_notes.forget_in(section);
        // A page of it read already, or still being read, to be opened.
        self.opening.take_if(|pending| !outside(&pending.dir));
        self.fetched.take_if(|(page, _)| !outside(page));
        let mut close = false;
        match self.dialog.as_mut() {
            // What was still being read for it is not waited for any more.
            Some(Dialog::RecentEdits { .. } | Dialog::FindByAuthor { .. }) if reading => close = true,
            Some(Dialog::RecentEdits { items, .. }) => items.retain(|item| outside(&item.page)),
            Some(Dialog::FindByAuthor { found: Some(found), .. }) => found.leave_out(section),
            Some(Dialog::PageVersions { page, .. } | Dialog::Link { page, .. }) => close = !outside(page),
            Some(Dialog::Translate(dialog)) => close = !outside(dialog.page()),
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            Some(Dialog::Transcribe(dialog)) => close = !outside(dialog.page()),
            _ => {}
        }
        if close {
            self.dialog = None;
        }
        if !self.search.trim().is_empty() {
            self.refresh_search();
        }
        self.refresh_tags();
    }

    /// The words of each section that is locked in the tree now and was not before are let go of,
    /// whoever locked it and whatever read the tree again. Only sections are looked at, not pages.
    pub(super) fn notice_protection(&mut self) {
        let locked = locked_in(self.session.tree());
        if locked == self.section_locks.locked {
            return;
        }
        let known = std::mem::replace(&mut self.section_locks.locked, locked.clone());
        for section in locked.difference(&known) {
            self.section_locks.forget_pictures = true;
            if self.editor.as_ref().is_some_and(|ed| ed.dir.starts_with(section)) {
                // Its file is gone: the page is closed, or asked about if it has unsaved edits.
                self.check_page_changes();
            }
            // A page moved into it may still be known by where it was: the next search looks at all.
            self.search_feed.note(&[]);
            self.forget_words(section);
            // A search under way holds what it goes by: that is not waited for here.
            let section = section.clone();
            offthread::ask("notecraft-forget", Duration::ZERO, move || {
                notecraft_store::search::forget_under(&section);
                notecraft_store::search::forget_missing();
            });
        }
    }

    /// Something changed on disk in `folders`, none named for anywhere. A section locked there may
    /// have been open for a moment, and looked through, since the tree was last read.
    pub(super) fn protection_changed_in(&mut self, folders: &[PathBuf]) {
        let named = |section: &Path| folders.is_empty() || folders.iter().any(|f| section.starts_with(f) || f.starts_with(section));
        let mut locked = std::mem::take(&mut self.section_locks.locked);
        locked.retain(|section| !(named(section) && self.keeps_words_of(section)));
        self.section_locks.locked = locked;
        self.notice_protection();
    }

    /// Whether a list in the window shows something of a page in `section`.
    fn keeps_words_of(&self, section: &Path) -> bool {
        let inside = |page: &Path| page.starts_with(section);
        let busy = self.search_coming.is_some() || self.tags_coming.is_some() || self.recent_coming.is_some() || self.authors_coming.is_some();
        busy || self.hits.iter().any(|hit| inside(&hit.path))
            || self.spoken.clips.iter().any(|clip| inside(&clip.page))
            || self.pinned_search.as_ref().is_some_and(|pinned| pinned.hits.iter().any(|hit| inside(&hit.path)))
            || self.tags_pane.as_ref().is_some_and(|pane| pane.found.iter().any(|tagged| inside(&tagged.path)))
            || match &self.dialog {
                Some(Dialog::RecentEdits { items, .. }) => items.iter().any(|item| inside(&item.page)),
                Some(Dialog::FindByAuthor { found: Some(found), .. }) => found.pages.iter().any(|page| inside(&page.page)),
                _ => false,
            }
    }

    /// [`Self::notice_protection`], and what egui keeps of a section just locked is let go of.
    pub(super) fn protection_tick(&mut self, ctx: &Context) {
        self.notice_protection();
        if std::mem::take(&mut self.section_locks.forget_pictures) {
            ctx.forget_all_images();
            // The undo steps of the text boxes hold the lines as they were.
            ctx.data_mut(|d| d.remove_by_type::<egui::text_edit::TextEditState>());
            // The places a dialog offers have the names of the section's pages.
            floating::forget_openings(ctx);
            ctx.request_repaint();
        }
    }

    /// Gives a section a password and locks it.
    pub fn protect_section(&mut self, section: &Path, password: &str) -> Result<(), String> {
        self.leave_section(section)?;
        protect::protect(section, password).map_err(|e| e.to_string())?;
        self.sealed(section);
        self.say(crate::tl_id!("ui.section_protected"));
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        self.warn_of_open_ink_copies();
        Ok(())
    }

    /// Unlocks a locked section with its password and opens it.
    pub fn unlock_section(&mut self, section: &Path, password: &str) -> Result<(), String> {
        let key = protect::unlock(section, password)
            .map_err(|e| if protect::is_wrong_password(&e) { crate::tl_id!("ui.section_wrong_password").to_string() } else { e.to_string() })?;
        self.section_locks.keys.insert(section.to_path_buf(), key);
        self.section_locks.problem = None;
        self.section_locks.idle_minutes = None;
        self.section_changed(section);
        self.say(crate::tl_id!("ui.section_unlocked"));
        self.open_section(section);
        Ok(())
    }

    /// Locks a section this window unlocked.
    pub fn lock_section(&mut self, section: &Path) -> Result<(), String> {
        if !self.section_locks.keys.contains_key(section) {
            // Unlocked elsewhere, or before the window started: its password is asked for.
            self.ask_section_password(section, Ask::LockLeftOpen);
            return Ok(());
        }
        if let Err(error) = self.leave_section(section) {
            if !self.page_conflict
                && self.dialog.is_none()
                && !self.own_modal_open()
                && let Some(ed) = self.editor.as_ref().filter(|ed| ed.dir.starts_with(section))
                && self.pad.as_ref().is_some_and(|pad| pad.dirty && pad.prepare_copy().is_err())
            {
                self.dialog = Some(super::Dialog::LockSavedSection(LockSaved {
                    section: section.to_owned(),
                    page: ed.dir.clone(),
                    page_id: ed.page_id.clone(),
                    generation: ed.generation,
                    ink_changes: self.ink_changes,
                    title: ed.title_buf.clone(),
                }));
            }
            return Err(error);
        }
        let key = self.section_locks.keys.get(section).ok_or_else(|| crate::tl_id!("ui.section_lock_failed").to_string())?;
        protect::lock(section, key).map_err(|e| e.to_string())?;
        self.sealed(section);
        Ok(())
    }

    pub(super) fn confirm_lock_saved_section(&mut self, ctx: &Context, pending: &LockSaved) -> bool {
        let mut cancel = false;
        let mut lock = false;
        let title = crate::tl_id!("ui.section_lock_save_first");
        let backdrop = super::modal_backdrop(ctx, "lock-saved-section-backdrop");
        egui::Window::new(title)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .frame(super::modal_frame(&self.tokens))
            .show(ctx, |ui| {
                super::stay_above(ui, backdrop);
                ui.set_width((ctx.content_rect().width() - 40.0).clamp(80.0, 420.0));
                super::modal_title(ui, &self.tokens, title);
                ui.label(crate::tl_id!("ui.section_lock_discard_about"));
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    let no = super::modal_button(ui, &self.tokens, crate::tl_id!("ui.cancel"), false);
                    let yes = super::modal_button_destructive(ui, &self.tokens, crate::tl_id!("ui.section_lock_discard"));
                    super::hold_modal_focus(&no, &[&no, &yes]);
                    cancel = no.clicked();
                    lock = yes.clicked();
                });
            });
        cancel |= ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if lock
            && !cancel
            && let Err(error) = self.lock_saved_section(pending)
        {
            self.complain(&error);
        }
        !cancel && !lock
    }

    fn lock_saved_section(&mut self, pending: &LockSaved) -> Result<(), String> {
        // Finish already-started writes; do not attempt to write the rejected live ink
        // again. Keep the editor alive until the normal section lock actually succeeds.
        self.finish_lookups();
        self.take_saves(true);
        self.take_ink_save(true);
        self.check_page_changes();
        let changed = || crate::tl_id!("ui.the_page_changed_try_again").to_string();
        if self.page_conflict
            || self.ink_changes != pending.ink_changes
            || !self.editor.as_ref().is_some_and(|ed| {
                ed.dir == pending.page
                    && ed.dir.starts_with(&pending.section)
                    && ed.page_id == pending.page_id
                    && ed.generation == pending.generation
                    && ed.title_buf == pending.title
            })
        {
            return Err(changed());
        }
        let key = self.section_locks.keys.get(&pending.section).ok_or_else(changed)?;
        protect::lock(&pending.section, key).map_err(|error| error.to_string())?;
        self.editor = None;
        self.pad = None;
        self.opening = None;
        self.ink_save_at = None;
        self.page_revision = None;
        self.selected = Some(pending.section.clone());
        self.sealed(&pending.section);
        self.say(crate::tl_id!("ui.section_protected"));
        Ok(())
    }

    /// Review > Lock All, the idle timer and closing: every section this window unlocked is
    /// locked. Returns how many were; one that cannot be (its page will not save) stays open.
    pub fn lock_all_sections(&mut self) -> usize {
        let open: Vec<PathBuf> = self.section_locks.keys.keys().cloned().collect();
        let mut locked = 0;
        for section in open {
            match self.lock_section(&section) {
                Ok(()) => locked += 1,
                Err(e) => log::warn!("could not lock {}: {e}", section.display()),
            }
        }
        locked
    }

    /// Changes a section's password.
    pub fn change_section_password(&mut self, section: &Path, old: &str, new: &str) -> Result<(), String> {
        let key = protect::change_password(section, old, new)
            .map_err(|e| if protect::is_wrong_password(&e) { crate::tl_id!("ui.section_wrong_password").to_string() } else { e.to_string() })?;
        if let Some(key) = key {
            self.section_locks.keys.insert(section.to_path_buf(), key);
        }
        self.say(crate::tl_id!("ui.section_password_changed"));
        Ok(())
    }

    /// Takes a section's password away; it is kept as an ordinary section, unlocked.
    pub fn remove_section_password(&mut self, section: &Path, password: &str) -> Result<(), String> {
        protect::unprotect(section, password)
            .map_err(|e| if protect::is_wrong_password(&e) { crate::tl_id!("ui.section_wrong_password").to_string() } else { e.to_string() })?;
        self.section_locks.keys.remove(section);
        self.section_changed(section);
        self.say(crate::tl_id!("ui.section_password_removed"));
        Ok(())
    }

    /// Locks a section left unlocked when the program last stopped, with its password.
    pub fn lock_left_open_section(&mut self, section: &Path, password: &str) -> Result<(), String> {
        self.leave_section(section)?;
        protect::lock_with_password(section, password)
            .map_err(|e| if protect::is_wrong_password(&e) { crate::tl_id!("ui.section_wrong_password").to_string() } else { e.to_string() })?;
        self.sealed(section);
        Ok(())
    }

    pub(super) fn ask_section_password(&mut self, section: &Path, ask: Ask) {
        self.section_locks.asking = Some(Asking {
            section: section.to_path_buf(),
            ask,
            password: String::new(),
            new_password: String::new(),
            confirm: String::new(),
            problem: None,
            focus: true,
        });
    }

    /// Review > Password: the open section's password, to give, or to change.
    pub(super) fn section_password_for_current(&mut self) {
        match self.section_of_open_page() {
            Some(section) if protect::is_protected(&section) => self.ask_section_password(&section, Ask::Change),
            Some(section) => self.ask_section_password(&section, Ask::Protect),
            None => self.say(crate::tl_id!("ui.section_password_no_section")),
        }
    }

    /// Every frame: the sections left unlocked when the program last stopped are looked for once,
    /// the unlocked ones locked after the idle time, and the password window drawn.
    pub(super) fn section_locks_tick(&mut self, ctx: &Context) {
        self.protection_tick(ctx);
        if !self.section_locks.recovered && !self.secondary_window {
            self.section_locks.recovered = true;
            // The tree has just been read and says which sections have a password: only those are
            // looked at, and read again only where something was put right.
            let found = protect::recover_in(self.session.tree());
            self.section_locks.left_open.extend(found.open);
            if !found.changed.is_empty() {
                self.session.refresh_folders(&found.changed);
            }
        }
        if self.section_locks.asking.is_none()
            && let Some(section) = self.section_locks.left_open.pop()
            && protect::state(&section) == Some(State::Unlocked)
        {
            self.ask_section_password(&section, Ask::LockLeftOpen);
        }
        let (now, busy) = ctx.input(|i| (i.time, !i.events.is_empty() || i.pointer.is_moving()));
        if busy || self.section_locks.last_input == 0.0 {
            self.section_locks.last_input = now;
        }
        if !self.section_locks.keys.is_empty() {
            let settings = &self.session.settings;
            let minutes = *self
                .section_locks
                .idle_minutes
                .get_or_insert_with(|| settings.get(IDLE_KEY).and_then(|m| m.trim().parse::<u32>().ok()).unwrap_or(IDLE_DEFAULT));
            if minutes > 0 {
                let idle = f64::from(minutes) * 60.0;
                let waited = now - self.section_locks.last_input;
                if waited >= idle {
                    // One try per idle time: a page that will not save is not saved again every frame.
                    self.section_locks.last_input = now;
                    if self.lock_all_sections() > 0 {
                        self.say(crate::tl_id!("ui.sections_locked_after_idle"));
                    }
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64((idle - waited).max(1.0)));
                }
            }
        }
        self.section_password_window(ctx);
    }

    fn section_password_window(&mut self, ctx: &Context) {
        let Some(mut asking) = self.section_locks.asking.take() else { return };
        let tokens = self.tokens;
        let title = self.title_in_tree(&asking.section).unwrap_or_else(|| notecraft_store::tree::folder_name(&asking.section));
        let (heading, about) = match asking.ask {
            Ask::Protect => (crate::tl_id!("ui.password_protect_section"), crate::tl_id!("ui.password_protect_about")),
            Ask::Change => (crate::tl_id!("ui.change_section_password"), crate::tl_id!("ui.change_section_password_about")),
            Ask::Remove => (crate::tl_id!("ui.remove_section_password"), crate::tl_id!("ui.remove_section_password_about")),
            Ask::LockLeftOpen => (crate::tl_id!("ui.lock_section_left_open"), crate::tl_id!("ui.lock_section_left_open_about")),
        };
        let (mut keep, mut go) = (true, false);
        let backdrop = super::modal_backdrop(ctx, "section-password-backdrop");
        egui::Window::new(heading)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .fixed_size(egui::vec2(420.0, 0.0))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(super::modal_frame(&tokens))
            .show(ctx, |ui| {
                super::stay_above(ui, backdrop);
                super::modal_title(ui, &tokens, heading);
                ui.label(egui::RichText::new(&title).strong());
                ui.label(egui::RichText::new(about).size(11.5).color(tokens.muted));
                ui.add_space(6.0);
                let mut enter = false;
                let mut field = |ui: &mut Ui, label: &str, text: &mut String, focus: bool| {
                    let name = ui.label(label);
                    let r = ui.add(egui::TextEdit::singleline(text).password(true).desired_width(400.0)).labelled_by(name.id);
                    if focus {
                        r.request_focus();
                    }
                    enter |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                };
                let first = std::mem::take(&mut asking.focus);
                match asking.ask {
                    Ask::Protect => {
                        field(ui, crate::tl_id!("ui.section_password"), &mut asking.new_password, first);
                        field(ui, crate::tl_id!("ui.confirm_section_password"), &mut asking.confirm, false);
                    }
                    Ask::Change => {
                        field(ui, crate::tl_id!("ui.old_section_password"), &mut asking.password, first);
                        field(ui, crate::tl_id!("ui.new_section_password"), &mut asking.new_password, false);
                        field(ui, crate::tl_id!("ui.confirm_section_password"), &mut asking.confirm, false);
                    }
                    Ask::Remove | Ask::LockLeftOpen => field(ui, crate::tl_id!("ui.section_password"), &mut asking.password, first),
                }
                if matches!(asking.ask, Ask::Protect | Ask::Change) {
                    ui.label(egui::RichText::new(crate::tl_id!("ui.section_password_cannot_be_recovered")).size(11.5).color(tokens.warn));
                }
                if let Some(problem) = &asking.problem {
                    ui.colored_label(tokens.warn, problem);
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if super::modal_button(ui, &tokens, crate::tl_id!("ui.cancel"), false).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape))
                    {
                        keep = false;
                    }
                    if super::modal_button(ui, &tokens, crate::tl_id!("ui.ok"), true).clicked() || enter {
                        go = true;
                    }
                });
            });
        if go {
            let section = asking.section.clone();
            let new_twice = asking.new_password == asking.confirm;
            let done = match asking.ask {
                Ask::Protect | Ask::Change if asking.new_password.is_empty() => Err(crate::tl_id!("ui.section_password_empty").to_string()),
                Ask::Protect | Ask::Change if !new_twice => Err(crate::tl_id!("ui.section_passwords_differ").to_string()),
                Ask::Protect => {
                    let password = asking.new_password.clone();
                    self.protect_section(&section, &password)
                }
                Ask::Change => {
                    let (old, new) = (asking.password.clone(), asking.new_password.clone());
                    self.change_section_password(&section, &old, &new)
                }
                Ask::Remove => {
                    let password = asking.password.clone();
                    self.remove_section_password(&section, &password)
                }
                Ask::LockLeftOpen => {
                    let password = asking.password.clone();
                    self.lock_left_open_section(&section, &password)
                }
            };
            match done {
                Ok(()) => keep = false,
                Err(problem) => {
                    asking.problem = Some(problem);
                    asking.password.zeroize();
                    asking.focus = true;
                }
            }
        }
        if keep {
            self.section_locks.asking = Some(asking);
        }
    }

    /// Where a locked section's pages would be: its name and a box for its password.
    pub(super) fn locked_section_panel(&mut self, ui: &mut Ui, section: &Path, title: &str) {
        let tokens = self.tokens;
        let mut typed = std::mem::take(&mut self.section_locks.typed);
        let problem = self.section_locks.problem.as_ref().filter(|(at, _)| at == section).map(|(_, p)| p.clone());
        let mut go = false;
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.2);
            let (rect, _) = ui.allocate_exact_size(egui::vec2(40.0, 40.0), egui::Sense::hover());
            crate::icons::paint_ribbon(ui, rect, Icon::Lock, tokens.text);
            ui.add_space(6.0);
            ui.label(egui::RichText::new(title).size(20.0).strong().color(tokens.text));
            ui.add_space(6.0);
            ui.label(egui::RichText::new(crate::tl_id!("ui.this_section_is_password_protected")).color(tokens.text));
            ui.add_space(8.0);
            let r =
                ui.add(egui::TextEdit::singleline(&mut typed).password(true).desired_width(260.0).hint_text(crate::tl_id!("ui.section_password")));
            ui.ctx().accesskit_node_builder(r.id, |node| {
                node.set_label(format!("{}: {}", crate::tl_id!("ui.unlock_section"), crate::tl_id!("ui.section_password")))
            });
            go |= r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if let Some(problem) = &problem {
                ui.colored_label(tokens.warn, problem);
            }
            ui.add_space(8.0);
            go |= super::modal_button(ui, &tokens, crate::tl_id!("ui.unlock_section"), true).clicked();
        });
        if go && !typed.is_empty() {
            let tried = std::mem::take(&mut typed);
            if let Err(problem) = self.unlock_section(section, &tried) {
                self.section_locks.problem = Some((section.to_path_buf(), problem));
            }
            let mut tried = tried;
            tried.zeroize();
        }
        self.section_locks.typed = typed;
    }

    /// The section's own rows in its menu in the navigator.
    pub(super) fn section_menu_rows(&self, ui: &mut Ui, section: &Path, acts: &mut Vec<super::Act>) {
        let t = &self.tokens;
        // Asked of the disk once, as the menu opens.
        let state = floating::on_opening(ui.ctx(), egui::Id::new(("section-lock", section)), || protect::state(section));
        let mut row = |ui: &mut Ui, icon: Icon, label: &str, act: super::Act| {
            if floating::menu_row(ui, Some(Glyph::Icon(icon)), label, t).clicked() {
                acts.push(act);
                ui.close();
            }
        };
        match state {
            None => row(
                ui,
                Icon::Lock,
                crate::tl_id!("ui.password_protect_this_section_ellipsis"),
                super::Act::SectionPassword(section.to_path_buf(), Ask::Protect),
            ),
            Some(state) => {
                if state == State::Unlocked {
                    row(ui, Icon::Lock, crate::tl_id!("ui.lock_section"), super::Act::LockSection(section.to_path_buf()));
                }
                row(ui, Icon::Lock, crate::tl_id!("ui.change_password_ellipsis"), super::Act::SectionPassword(section.to_path_buf(), Ask::Change));
                row(ui, Icon::Unlock, crate::tl_id!("ui.remove_password_ellipsis"), super::Act::SectionPassword(section.to_path_buf(), Ask::Remove));
            }
        }
    }

    /// For `ui.inspect`: the protected sections in the open notebooks, by title, and whether each
    /// is locked, and whether a password is being asked for.
    pub(super) fn section_locks_state(&self) -> Value {
        fn walk(nodes: &[notecraft_store::Node], out: &mut Vec<Value>) {
            for n in nodes {
                if let Some(state) = n.info.protected {
                    out.push(json!({"title": n.info.title, "locked": state == State::Locked}));
                }
                walk(&n.children, out);
            }
        }
        let mut sections = Vec::new();
        walk(self.session.tree(), &mut sections);
        let asking = self.section_locks.asking.as_ref().map(|a| json!({"ask": format!("{:?}", a.ask), "problem": a.problem}));
        json!({"sections": sections, "unlockedHere": self.section_locks.keys.len(), "asking": asking})
    }
}

#[cfg(test)]
mod tests {
    use super::super::{NoteCraftApp, pagelists, path_str, ribbon};
    use super::*;
    use crate::searching::SearchFound;
    use notecraft_store::ops;
    use notecraft_store::testing::TempDir;

    const SECRET: &str = "quokkaword";

    struct Books {
        t: TempDir,
        private: PathBuf,
        page: PathBuf,
        plain: PathBuf,
    }

    /// A section to lock, with a page that has the secret in its title, words and tagged line, and
    /// one beside it with the same tag.
    fn window(name: &str) -> (Books, NoteCraftApp) {
        let t = TempDir::new(name);
        let settings = notecraft_store::Settings::at(t.path().join("settings.toml"));
        settings.set("privacy_welcome_seen", "true").expect("settings");
        let root = t.path().join("notebooks");
        let notebook = ops::create_notebook(&root, "Book", None, &settings).expect("notebook");
        let make = |parent: &Path, title: &str, kind| {
            ops::create_node(parent, title, kind, Some(notecraft_model::PageFormat::Cmgfm), &settings).expect("made")
        };
        let private = make(&notebook, "Private", NodeKind::Section);
        let open = make(&notebook, "Open", NodeKind::Section);
        let page = make(&private, &format!("Page {SECRET}"), NodeKind::Page);
        let plain = make(&open, "Plain", NodeKind::Page);
        notecraft_store::page::save_body(&page, &format!("The {SECRET} is here.\n\n- [ ] {SECRET} call\n")).expect("body");
        notecraft_store::page::save_body(&plain, "The cat is here.\n\n- [ ] plain call\n").expect("body");
        let session = notecraft_engine::Session::new(&root, settings).expect("session");
        let inside = |p: &Path| session.root().join(p.strip_prefix(&root).expect("inside"));
        let (private, page, plain) = (inside(&private), inside(&page), inside(&plain));
        let dicts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../proofing/tests/fixtures/dicts");
        (Books { t, private, page, plain }, NoteCraftApp::new(session).with_dictionary_folders(vec![dicts], Some("en-US")))
    }

    fn frame(ctx: &Context, app: &mut NoteCraftApp) {
        let input =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 800.0))), ..Default::default() };
        ctx.run_ui(input, |ui| app.show(ui)).drop_without_applying_deltas();
    }

    /// Everything the window's lists show or hold of the pages, as text.
    fn kept(app: &NoteCraftApp) -> String {
        let mut out = format!("{:?} {:?} {:?}", app.hits, app.hit_trails, app.spoken.clips);
        if let Some(pane) = &app.spelling {
            out += &format!("{:?}", pane.found);
        }
        if let Some(pinned) = &app.pinned_search {
            out += &format!("{:?} {:?}", pinned.hits, pinned.trails);
        }
        if let Some(pane) = &app.tags_pane {
            out += &format!("{:?} {}", pane.found, pane.groups.is_some());
        }
        match &app.dialog {
            Some(Dialog::RecentEdits { items, .. }) => out += &format!("{items:?}"),
            Some(Dialog::FindByAuthor { found: Some(found), .. }) => out += &format!("{:?}", found.pages),
            _ => {}
        }
        out + &app.code.text
    }

    /// The lists are filled from the open section, each checked to show the secret first.
    fn fill(ctx: &Context, app: &mut NoteCraftApp, books: &Books) {
        app.open_path(&path_str(&books.page));
        // Each of these closes a pane that is open.
        if app.spelling.is_none() {
            app.ribbon_act(ribbon::Act::Spelling);
        }
        if app.tags_pane.is_none() {
            app.ribbon_act(ribbon::Act::FindTags);
        }
        app.search = "call".into();
        app.refresh_search();
        frame(ctx, app);
        app.finish_lookups();
        app.pinned_search = Some(super::super::PinnedSearch {
            query: "call".into(),
            scope: String::new(),
            hits: app.hits.clone(),
            trails: app.hit_trails.clone(),
            chosen: None,
        });
        assert!(app.spelling.as_ref().is_some_and(|pane| format!("{:?}", pane.found).contains(SECRET)), "the word is spelt wrong");
        assert!(app.tags_pane.as_ref().is_some_and(|pane| pane.found.iter().any(|tagged| tagged.text.contains(SECRET))));
        assert_eq!(app.hits.len(), 2);
    }

    #[test]
    fn locking_a_section_leaves_none_of_its_text_in_the_window() {
        let (books, mut app) = window("lock-forgets");
        let ctx = Context::default();
        app.protect_section(&books.private, "pass").expect("protect");
        app.unlock_section(&books.private, "pass").expect("unlock");
        for dialog in [ribbon::Act::RecentEdits, ribbon::Act::FindByAuthor] {
            fill(&ctx, &mut app, &books);
            app.ribbon_act(dialog);
            // Whatever the ribbon does to the search, its results are there as the section is locked.
            app.search = "call".into();
            app.refresh_search();
            app.finish_lookups();
            assert_eq!(app.hits.len(), 2);
            assert!(kept(&app).contains(SECRET));
            app.lock_section(&books.private).expect("lock");
            assert!(app.editor.is_none(), "its page is not open any more");
            assert!(!kept(&app).contains(SECRET), "{}", kept(&app));
            app.finish_lookups();
            assert_eq!(
                app.hits.iter().map(|hit| hit.path.clone()).collect::<Vec<_>>(),
                std::slice::from_ref(&books.plain),
                "the search is made again"
            );
            for _ in 0..3 {
                assert!(!kept(&app).contains(SECRET), "{}", kept(&app));
                frame(&ctx, &mut app);
                app.finish_lookups();
            }
            assert!(!app.inspect(&ctx).to_string().contains("quokkaword call"), "nor in what is told of the window");
            // What is not locked is still there.
            assert!(app.dialog.is_some());
            assert_eq!(app.pinned_search.as_ref().map(|pinned| (pinned.hits.len(), pinned.trails.len())), Some((1, 1)));
            app.dialog = None;
            app.unlock_section(&books.private, "pass").expect("unlock");
        }
    }

    #[test]
    fn answers_found_before_a_section_was_locked_elsewhere_are_not_taken_after() {
        let (books, mut app) = window("lock-late-answers");
        let ctx = Context::default();
        app.protect_section(&books.private, "pass").expect("protect");
        app.unlock_section(&books.private, "pass").expect("unlock");
        fill(&ctx, &mut app, &books);
        app.open_path(&path_str(&books.plain));
        app.search = "call".into();
        app.refresh_search();
        app.finish_search();
        let old = app.hits.clone();
        assert_eq!(old.len(), 2);
        // Another window locks it while an older answer is on its way here.
        let (tx, rx) = std::sync::mpsc::channel();
        app.search_coming = Some(rx);
        let key = app.section_locks.keys.remove(&books.private).expect("unlocked");
        protect::lock(&books.private, &key).expect("lock");
        app.session.refresh_folders(std::slice::from_ref(&books.private));
        let _ = tx.send(SearchFound { hits: old, ..Default::default() });
        for _ in 0..3 {
            frame(&ctx, &mut app);
            assert!(!kept(&app).contains(SECRET), "{}", kept(&app));
        }
        drop(books.t);
    }

    /// The section locked by another window, and the tree here read again.
    fn locked_elsewhere(app: &mut NoteCraftApp, books: &Books, seen: bool) {
        let key = app.section_locks.keys.remove(&books.private).expect("unlocked");
        protect::lock(&books.private, &key).expect("lock");
        if seen {
            app.session.refresh_folders(std::slice::from_ref(&books.private));
        }
    }

    #[test]
    fn a_summary_page_has_nothing_of_a_section_locked_since_its_lines_were_found() {
        for seen in [true, false] {
            let (books, mut app) = window("lock-summary");
            let ctx = Context::default();
            app.protect_section(&books.private, "pass").expect("protect");
            app.unlock_section(&books.private, "pass").expect("unlock");
            fill(&ctx, &mut app, &books);
            app.open_path(&path_str(&books.plain));
            if let Some(pane) = app.tags_pane.as_mut() {
                pane.scope = super::super::TagScope::All;
            }
            app.refresh_tags();
            app.finish_lookups();
            let lines = app.tags_pane.as_ref().map(|pane| pane.found.clone()).expect("pane");
            assert!(lines.iter().any(|tagged| tagged.text.contains(SECRET)), "they were found");
            let (tx, rx) = std::sync::mpsc::channel();
            tx.send(lines).expect("an answer on its way");
            app.tags_coming = Some(rx);
            locked_elsewhere(&mut app, &books, seen);
            app.create_tags_summary_page();
            let page = app.editor.as_ref().expect("the summary").dir.clone();
            assert_ne!(page, books.plain, "a page was made of what is left");
            let text = std::fs::read_to_string(page.join("index.md")).expect("the summary");
            assert!(text.contains("plain call") && !text.contains(SECRET), "{text}");
        }
    }

    #[test]
    fn nothing_of_a_section_locked_elsewhere_stays_on_screen() {
        for open in ["pane", "link"] {
            let (books, mut app) = window("lock-screen");
            let ctx = Context::default();
            ctx.enable_accesskit();
            app.protect_section(&books.private, "pass").expect("protect");
            app.unlock_section(&books.private, "pass").expect("unlock");
            fill(&ctx, &mut app, &books);
            if open == "link" {
                app.open_path(&path_str(&books.plain));
                app.dialog = Some(Dialog::Link {
                    page: books.plain.clone(),
                    block: None,
                    cell: None,
                    range: (0, 0),
                    text: String::new(),
                    address: String::new(),
                    editing: false,
                    first: true,
                    find: String::new(),
                });
            }
            let told = |app: &mut NoteCraftApp| {
                let mut told = String::new();
                for _ in 0..3 {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 800.0))),
                        ..Default::default()
                    };
                    let mut out = ctx.run_ui(input, |ui| app.show(ui));
                    told = format!("{:?}", out.platform_output.accesskit_update.take());
                    out.drop_without_applying_deltas();
                }
                told
            };
            assert!(told(&mut app).contains(SECRET), "{open}: it is shown first");
            locked_elsewhere(&mut app, &books, true);
            let left = told(&mut app);
            let at = left.find(SECRET).map(|at| left[..at].chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect::<String>());
            assert_eq!(at, None, "{open}: what comes before it");
            assert!(!kept(&app).contains(SECRET), "{open}: {}", kept(&app));
        }
    }

    #[test]
    fn the_authors_left_after_a_section_is_locked_are_counted_again() {
        let (books, app) = window("lock-authors");
        let mut found = pagelists::ByAuthor::read(app.session.tree());
        assert_eq!((found.pages.len(), found.when.len()), (2, 2));
        found.leave_out(&books.private);
        assert_eq!((found.pages.len(), found.when.len()), (1, 1));
        assert_eq!(found.unknown + found.names.iter().map(|(_, count)| count).sum::<usize>(), 1);
    }
}
