//! Password-protected sections in the window (issue #523).
//!
//! A section's menu protects it with a password, unlocks, locks, changes the password or takes it
//! away; Review > Password does the same for the open section and Review > Lock All locks every
//! section this window unlocked. A locked section shows a box for its password where its pages
//! would be. The store seals the section's content (see `notecraft_store::protect`); the window
//! holds the key of each section it unlocked, in memory only, and locks them all again after a
//! while with no input, and when it closes. A section the program left unlocked when it last
//! stopped is found when the window starts, and its password asked for to lock it again.

use super::NoteCraftApp;
use crate::floating::{self, Glyph};
use crate::icons::Icon;
use egui::{Context, Ui};
use notecraft_model::NodeKind;
use notecraft_store::protect::{self, Key, State};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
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
    /// Pictures drawn from a section just locked are still in egui's memory: forgotten next frame.
    forget_pictures: bool,
    /// Minutes without input before unlocked sections lock again; read again after each unlock.
    idle_minutes: Option<u32>,
}

/// The sections with a password, locked or not, at any depth.
fn protected_in(nodes: &[notecraft_store::Node]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for node in nodes {
        if node.info.protected.is_some() {
            out.push(node.path.clone());
        }
        out.extend(protected_in(&node.children));
    }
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

    /// After a section is sealed: nothing read from it stays in the window's memory.
    fn sealed(&mut self, section: &Path) {
        self.section_locks.keys.remove(section);
        if self.crop.as_ref().is_some_and(|crop| crop.dir.starts_with(section)) {
            self.crop = None;
        }
        self.section_locks.forget_pictures = true;
        notecraft_store::search::forget_under(section);
        if self.selected.as_ref().is_some_and(|s| s.starts_with(section)) {
            self.selected = Some(section.to_path_buf());
        }
        self.session.refresh();
        // Neither do its words, in the results of a search or the tagged notes listed.
        if !self.search.trim().is_empty() {
            self.refresh_search();
        }
        self.refresh_tags();
    }

    /// Gives a section a password and locks it.
    pub fn protect_section(&mut self, section: &Path, password: &str) -> Result<(), String> {
        self.leave_section(section)?;
        protect::protect(section, password).map_err(|e| e.to_string())?;
        self.sealed(section);
        self.say(crate::tl_id!("ui.section_protected"));
        Ok(())
    }

    /// Unlocks a locked section with its password and opens it.
    pub fn unlock_section(&mut self, section: &Path, password: &str) -> Result<(), String> {
        let key = protect::unlock(section, password)
            .map_err(|e| if protect::is_wrong_password(&e) { crate::tl_id!("ui.section_wrong_password").to_string() } else { e.to_string() })?;
        self.section_locks.keys.insert(section.to_path_buf(), key);
        self.section_locks.problem = None;
        self.section_locks.idle_minutes = None;
        self.session.refresh();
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
        self.session.refresh();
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
        if std::mem::take(&mut self.section_locks.forget_pictures) {
            ctx.forget_all_images();
        }
        if !self.section_locks.recovered && !self.secondary_window {
            self.section_locks.recovered = true;
            // The tree has just been read and says which sections have a password: only those are
            // looked at, and with none, as in most notebooks, nothing is read again.
            let protected = protected_in(self.session.tree());
            for section in &protected {
                self.section_locks.left_open.extend(protect::recover(section));
            }
            if !protected.is_empty() {
                self.session.refresh();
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
