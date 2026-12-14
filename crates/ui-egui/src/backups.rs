//! File > Info > Backups (issue #552): where backups go, how often and how many, Back Up Now,
//! and a look inside each backup to copy back what was lost.
//!
//! The copying is `notecraft_store::backup`. This file draws the page and runs a backup off the
//! window's thread, so a large notebook does not hold up typing. One backup runs at a time for
//! the whole app, however many note windows are open.

use crate::settings_ui;
use crate::theme::Tokens;
use egui::{Ui, vec2};
use notecraft_model::{NodeKind, time};
use notecraft_store::backup::{self, Config, Outcome, Snapshot};
use notecraft_store::tree::Node;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// The Backups page as it is being filled in, kept by the window between frames.
#[derive(Clone, Debug, Default)]
pub struct Choice {
    /// The folder as typed or picked, before it is saved.
    pub folder: String,
    pub automatic: bool,
    pub every_hours: u32,
    pub keep: usize,
    /// The settings have been read into the fields above.
    pub loaded: bool,
    /// Every backup in the saved folder, newest first, and the folder they were listed from.
    pub list: Vec<Snapshot>,
    pub listed: Option<PathBuf>,
    /// The backup being looked into, with its notebook as it was.
    pub inspecting: Option<(Snapshot, Node)>,
    /// What the last action did, or why it failed.
    pub message: Option<Result<String, String>>,
}

impl Choice {
    /// Fills the fields from the saved settings, once.
    pub fn load(&mut self, config: &Config) {
        if self.loaded {
            return;
        }
        self.folder = config.folder.as_deref().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        self.automatic = config.automatic;
        self.every_hours = config.every_hours;
        self.keep = config.keep;
        self.loaded = true;
    }

    /// The fields as settings to save.
    pub fn config(&self) -> Config {
        let folder = self.folder.trim();
        Config {
            folder: (!folder.is_empty()).then(|| PathBuf::from(folder)),
            // Nothing is backed up on its own without a folder to put it in.
            automatic: self.automatic && !folder.is_empty(),
            every_hours: self.every_hours.clamp(1, backup::MAX_EVERY_HOURS),
            keep: self.keep.clamp(1, backup::MAX_KEEP),
        }
    }
}

/// What the Backups page asks the window to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Ask the system for the backup folder.
    ChooseFolder,
    /// Save the choices now shown.
    Save,
    BackUpNow,
    /// List the backups in the saved folder again.
    Refresh,
    Inspect(PathBuf),
    CloseInspect,
    /// Copy something out of a backup: a page, section or group (`Some`), or the whole backup
    /// as a new notebook (`None`).
    Restore {
        backup: PathBuf,
        node: Option<PathBuf>,
    },
    Reveal(PathBuf),
    /// Leave for File > Info.
    Back,
}

/// A size for people: "512 bytes", "3.4 KB", "12.0 MB".
pub fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} bytes");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// When a backup was made, in the person's own time.
fn when(created: &str) -> String {
    time::long_from_iso(created).unwrap_or_else(|| created.to_string())
}

pub fn show(ui: &mut Ui, choice: &mut Choice, show_path: &dyn Fn(&Path) -> String, t: &Tokens) -> Vec<Act> {
    let mut acts = Vec::new();
    ui.label(egui::RichText::new(crate::tl_id!("ui.backups")).size(22.0).color(t.strong));
    ui.add_space(4.0);
    if ui.link(crate::tl_id!("ui.backups_back_to_info")).clicked() {
        acts.push(Act::Back);
    }
    ui.add_space(8.0);
    if cfg!(target_arch = "wasm32") {
        ui.label(egui::RichText::new(crate::tl_id!("ui.backups_not_in_the_browser")).color(t.muted));
        return acts;
    }
    ui.add(egui::Label::new(egui::RichText::new(crate::tl_id!("ui.backups_explainer")).size(13.5).color(t.text)).wrap());
    ui.add_space(12.0);
    settings(ui, choice, t, &mut acts);
    // The page's one main action (the File tab redesign). It waits for a folder, and for a
    // backup that is already running.
    let running = running();
    ui.horizontal_wrapped(|ui| {
        let ready = !running && !choice.folder.trim().is_empty();
        if ui.add_enabled_ui(ready, |ui| settings_ui::primary_button(ui, crate::tl_id!("ui.back_up_now"), t)).inner.clicked() {
            acts.push(Act::BackUpNow);
        }
        if running {
            ui.spinner();
            ui.label(egui::RichText::new(crate::tl_id!("ui.backing_up")).color(t.muted));
        }
    });
    match &choice.message {
        Some(Ok(done)) => {
            ui.label(egui::RichText::new(done).color(t.text));
        }
        Some(Err(why)) => {
            ui.colored_label(t.warn, why);
        }
        None => {}
    }
    ui.add_space(16.0);
    settings_ui::card(ui, crate::tl_id!("ui.backups_in_this_folder"), t, |rows| match choice.inspecting.clone() {
        Some((snapshot, node)) => rows.full(|ui| inspect(ui, &snapshot, &node, show_path, t, &mut acts)),
        None => listing(rows, choice, show_path, t, &mut acts),
    });
    acts
}

/// A number set with a drag value in a setting row, named by the row, so a screen reader hears
/// "Every this many hours, 24" and not a number on its own.
fn number(ui: &mut Ui, value: &mut u32, range: std::ops::RangeInclusive<u32>, name: &str) -> egui::Response {
    let response = ui.add(egui::DragValue::new(value).range(range));
    settings_ui::name_number(&response, name, f64::from(*value));
    response
}

/// A catalog's words for a setting that had a colon after it, as a row's label, which has none.
fn without_colon(words: &str) -> &str {
    words.trim_end_matches([':', '\u{ff1a}', '\u{061b}', ' ', '\u{a0}'])
}

/// Backup settings (the File tab redesign): where backups go, whether they are made on their
/// own, how often, and how many are kept. Only the folder can be set until there is one.
fn settings(ui: &mut Ui, choice: &mut Choice, t: &Tokens, acts: &mut Vec<Act>) {
    settings_ui::card(ui, crate::tl_id!("ui.backup_settings"), t, |rows| {
        rows.full(|ui| {
            ui.label(egui::RichText::new(crate::tl_id!("ui.backup_folder")).size(13.5).color(t.text));
            ui.add_space(4.0);
            // The box as tall as Choose beside it, the two centred on one line.
            ui.allocate_ui_with_layout(vec2(ui.available_width(), 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let name = ui.label(egui::RichText::new(crate::tl_id!("ui.folder")).size(12.0).color(t.muted));
                let width = (ui.available_width() - 110.0).clamp(40.0, 420.0);
                let field = egui::TextEdit::singleline(&mut choice.folder)
                    .desired_width(width)
                    .min_size(vec2(width, 30.0))
                    .vertical_align(egui::Align::Center);
                if ui.add(field).labelled_by(name.id).lost_focus() {
                    acts.push(Act::Save);
                }
                if crate::backstage::destination_button(ui, crate::tl_id!("ui.choose"), t).clicked() {
                    acts.push(Act::ChooseFolder);
                }
            });
            crate::backstage::destination_notice(ui);
            if choice.folder.trim().is_empty() {
                ui.label(egui::RichText::new(crate::tl_id!("ui.backup_choose_a_folder_first")).size(12.0).color(t.muted));
            }
        });
        let has_folder = !choice.folder.trim().is_empty();
        rows.enabled_if(has_folder, |rows| {
            if rows.switch(&mut choice.automatic, crate::tl_id!("ui.back_up_automatically"), None, false).changed() {
                acts.push(Act::Save);
            }
            let every = without_colon(crate::tl_id!("ui.backup_every_hours"));
            if rows.named_row(every, None, |ui| number(ui, &mut choice.every_hours, 1..=backup::MAX_EVERY_HOURS, every)).changed() {
                acts.push(Act::Save);
            }
            let keep = without_colon(crate::tl_id!("ui.backup_keep"));
            let mut kept = u32::try_from(choice.keep).unwrap_or(u32::MAX);
            let most = u32::try_from(backup::MAX_KEEP).unwrap_or(u32::MAX);
            if rows.named_row(keep, None, |ui| number(ui, &mut kept, 1..=most, keep)).changed() {
                choice.keep = usize::try_from(kept).unwrap_or(choice.keep);
                acts.push(Act::Save);
            }
        });
    });
}

/// Backups in this folder: one row for each, its name and when it was made on the leading side,
/// a look inside and a way back on the trailing side.
fn listing(rows: &mut settings_ui::Rows<'_>, choice: &Choice, show_path: &dyn Fn(&Path) -> String, t: &Tokens, acts: &mut Vec<Act>) {
    if let Some(folder) = &choice.listed {
        let path = show_path(folder);
        rows.row(None, Some(&path), |ui| {
            // Laid out from the trailing edge, so the last one added is the first read.
            if ui.link(crate::tl_id!("ui.open_folder")).on_hover_text(&path).clicked() {
                acts.push(Act::Reveal(folder.clone()));
            }
            ui.add_space(12.0);
            if ui.link(crate::tl_id!("ui.refresh")).clicked() {
                acts.push(Act::Refresh);
            }
        });
    }
    if choice.list.is_empty() {
        rows.full(|ui| ui.label(egui::RichText::new(crate::tl_id!("ui.there_are_no_backups_yet")).size(13.5).color(t.text)));
        return;
    }
    for snapshot in &choice.list {
        let pages = snapshot.pages.to_string();
        let detail = crate::i18n::format_message_id(
            "ui.backup_detail",
            &[("when", &when(&snapshot.created)), ("pages", &pages), ("size", &size(snapshot.bytes))],
        );
        // "Look inside" holds the notebook's title, which can be long: the two actions go under
        // the title and details, wrapped, when they do not fit beside them.
        let restore = crate::tl_id!("ui.restore_as_a_new_notebook");
        let look = crate::i18n::format_message_id("ui.look_inside_title", &[("title", &snapshot.title)]);
        let need = settings_ui::button_width(rows.ui, restore) + rows.ui.spacing().item_spacing.x + settings_ui::button_width(rows.ui, &look);
        rows.row_fitting(Some(&snapshot.title), Some(&detail), need, |ui| {
            ui.push_id(&snapshot.path, |ui| {
                // Beside the title they are laid out from the trailing edge, so the last one
                // added is the first read.
                if settings_ui::secondary_button(ui, restore, t).clicked() {
                    acts.push(Act::Restore { backup: snapshot.path.clone(), node: None });
                }
                let button = settings_ui::secondary(&look, t).wrap();
                if ui.add(button).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    acts.push(Act::Inspect(snapshot.path.clone()));
                }
            });
        });
    }
}

/// One backup, as the notebook was: every section, group and page, each with a way back.
fn inspect(ui: &mut Ui, snapshot: &Snapshot, node: &Node, show_path: &dyn Fn(&Path) -> String, t: &Tokens, acts: &mut Vec<Act>) {
    ui.horizontal_wrapped(|ui| {
        if settings_ui::secondary_button(ui, crate::tl_id!("ui.all_backups"), t).clicked() {
            acts.push(Act::CloseInspect);
        }
        if settings_ui::secondary_button(ui, crate::tl_id!("ui.restore_as_a_new_notebook"), t).clicked() {
            acts.push(Act::Restore { backup: snapshot.path.clone(), node: None });
        }
        if ui.link(crate::tl_id!("ui.open_folder")).on_hover_text(show_path(&snapshot.notebook)).clicked() {
            acts.push(Act::Reveal(snapshot.notebook.clone()));
        }
    });
    ui.add_space(8.0);
    let heading = crate::i18n::format_message_id("ui.title_as_it_was_on_when", &[("title", &snapshot.title), ("when", &when(&snapshot.created))]);
    ui.label(egui::RichText::new(heading).size(14.0).color(t.strong));
    ui.add(egui::Label::new(egui::RichText::new(crate::tl_id!("ui.restore_a_copy_explainer")).size(12.0).color(t.muted)).wrap());
    ui.add_space(6.0);
    if node.children.is_empty() {
        ui.label(egui::RichText::new(crate::tl_id!("ui.this_backup_has_no_sections_or_pages")).color(t.muted));
    }
    for child in &node.children {
        row(ui, snapshot, child, 0, t, acts);
    }
}

fn row(ui: &mut Ui, snapshot: &Snapshot, node: &Node, depth: usize, t: &Tokens, acts: &mut Vec<Act>) {
    ui.push_id(&node.path, |ui| {
        ui.horizontal(|ui| {
            ui.add_space(depth as f32 * 18.0);
            let kind = match node.info.kind {
                NodeKind::Page => crate::tl_id!("ui.page"),
                NodeKind::Section => crate::tl_id!("ui.section"),
                NodeKind::SectionGroup => crate::tl_id!("ui.section_group"),
                NodeKind::Notebook => crate::tl_id!("ui.notebook"),
            };
            let title = if node.info.title.trim().is_empty() { crate::tl_id!("ui.untitled_page").to_string() } else { node.info.title.clone() };
            ui.label(egui::RichText::new(kind).size(11.0).color(t.muted));
            ui.label(egui::RichText::new(&title).color(t.text));
            let restore = crate::i18n::format_message_id("ui.restore_a_copy_of_title", &[("title", &title)]);
            if ui.small_button(crate::tl_id!("ui.restore_a_copy")).on_hover_text(&restore).clicked() {
                acts.push(Act::Restore { backup: snapshot.path.clone(), node: Some(node.path.clone()) });
            }
        });
    });
    for child in &node.children {
        row(ui, snapshot, child, depth + 1, t, acts);
    }
}

/// A backup running, or done and not yet reported.
enum Job {
    Running { manual: bool, handle: std::thread::JoinHandle<Vec<Outcome>> },
    Done { manual: bool, outcomes: Vec<Outcome> },
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);
/// When the schedule was last looked at.
static CHECKED: Mutex<Option<Instant>> = Mutex::new(None);
/// How often the schedule is looked at. Each look reads the backup folder.
const CHECK_EVERY: Duration = Duration::from_secs(300);
/// The first look comes this long after the app starts, out of the way of opening.
const FIRST_CHECK: Duration = Duration::from_secs(60);

/// Whether a backup is being made now.
pub fn running() -> bool {
    matches!(*JOB.lock().unwrap_or_else(std::sync::PoisonError::into_inner), Some(Job::Running { .. }))
}

/// Starts backing up `notebooks` off the window's thread. `manual` is Back Up Now: every
/// notebook is backed up whether due or not. False when one is already running.
pub fn start(notebooks: Vec<PathBuf>, config: &Config, manual: bool) -> bool {
    let Some(folder) = config.folder.clone() else { return false };
    let mut job = JOB.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if matches!(*job, Some(Job::Running { .. })) {
        return false;
    }
    let (keep, every) = (config.keep, config.every_hours);
    let work = move || backup::run(&notebooks, &folder, keep, every, !manual);
    if cfg!(target_arch = "wasm32") {
        // No threads in the browser; nothing schedules a backup there either.
        *job = Some(Job::Done { manual, outcomes: work() });
        return true;
    }
    match std::thread::Builder::new().name("notecraft-backup".into()).spawn(work) {
        Ok(handle) => {
            *job = Some(Job::Running { manual, handle });
            true
        }
        Err(e) => {
            log::warn!("could not start a backup: {e}");
            false
        }
    }
}

/// A finished backup, once: whether it was Back Up Now, and what happened to each notebook.
pub fn take_finished() -> Option<(bool, Vec<Outcome>)> {
    let mut job = JOB.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match job.take() {
        Some(Job::Running { manual, handle }) if handle.is_finished() => match handle.join() {
            Ok(outcomes) => Some((manual, outcomes)),
            Err(_) => {
                log::warn!("the backup stopped unexpectedly");
                Some((manual, Vec::new()))
            }
        },
        Some(Job::Done { manual, outcomes }) => Some((manual, outcomes)),
        other => {
            *job = other;
            None
        }
    }
}

/// Whether automatic backups are on, as last read. The window is only woken up to look at the
/// schedule while they are.
static SCHEDULED: AtomicBool = AtomicBool::new(false);

/// Tells the schedule about choices just saved, so turning automatic backups on takes effect
/// without waiting for the next look.
pub fn note_config(config: &Config) {
    SCHEDULED.store(config.scheduled().is_some(), Ordering::Relaxed);
}

/// Starts a scheduled backup when one is due, at most every few minutes. `notebooks` and
/// `config` are only asked for when it is time to look. With automatic backups off nothing
/// wakes the window, so an idle window stays idle.
pub fn tick(ctx: &egui::Context, notebooks: impl FnOnce() -> Vec<PathBuf>, config: impl FnOnce() -> Config) {
    if cfg!(target_arch = "wasm32") {
        return;
    }
    if running() {
        ctx.request_repaint_after(Duration::from_millis(500));
        return;
    }
    let now = Instant::now();
    let mut checked = CHECKED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let wait = match *checked {
        None => {
            // The first look comes a minute after start, out of the way of opening.
            *checked = Some(now.checked_sub(CHECK_EVERY.saturating_sub(FIRST_CHECK)).unwrap_or(now));
            note_config(&config());
            FIRST_CHECK
        }
        Some(at) if now.duration_since(at) < CHECK_EVERY => CHECK_EVERY - now.duration_since(at),
        Some(_) => {
            *checked = Some(now);
            drop(checked);
            let config = config();
            note_config(&config);
            if config.scheduled().is_some() {
                start(notebooks(), &config, false);
                ctx.request_repaint_after(CHECK_EVERY);
            }
            return;
        }
    };
    if SCHEDULED.load(Ordering::Relaxed) {
        ctx.request_repaint_after(wait);
    }
}

/// One line for what a backup run did, for the status bar and the Backups page. A backup that
/// was made but whose old backups could not be removed is said separately: the new one stands.
pub fn summary(outcomes: &[Outcome]) -> Result<String, String> {
    let made = outcomes.iter().filter(|o| matches!(o.result, Ok(Some(_)))).count().to_string();
    let failed: Vec<String> = outcomes.iter().filter_map(|o| o.result.as_ref().err().map(|why| format!("{}: {why}", o.title))).collect();
    let kept: Vec<String> = outcomes.iter().filter_map(|o| o.pruned.as_ref().err().map(|why| format!("{}: {why}", o.title))).collect();
    if !failed.is_empty() {
        Err(crate::i18n::format_message_id("ui.backed_up_n_notebooks_failed", &[("n", &made), ("why", &failed.join("; "))]))
    } else if !kept.is_empty() {
        Err(crate::i18n::format_message_id("ui.backed_up_old_ones_not_removed", &[("n", &made), ("why", &kept.join("; "))]))
    } else {
        Ok(crate::i18n::format_message_id("ui.backed_up_n_notebooks", &[("n", &made)]))
    }
}

/// Lists the backups in the saved folder into `choice`.
pub fn refresh(choice: &mut Choice, config: &Config) {
    choice.listed = config.folder.clone();
    choice.list = match &config.folder {
        Some(folder) => match backup::list_all(folder) {
            Ok(list) => list,
            Err(e) => {
                choice.message = Some(Err(e.to_string()));
                Vec::new()
            }
        },
        None => Vec::new(),
    };
    if let Some((open, _)) = &choice.inspecting
        && !choice.list.iter().any(|s| s.path == open.path)
    {
        choice.inspecting = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(result: Result<Option<Snapshot>, String>, pruned: Result<usize, String>) -> Outcome {
        Outcome { notebook: PathBuf::from("/nb"), title: "Work".into(), result, pruned }
    }

    #[test]
    fn a_retention_failure_is_said_apart_from_the_backup() {
        assert_eq!(summary(&[outcome(Ok(None), Ok(0))]), Ok("Backed up 0 notebook(s).".into()));
        let kept = summary(&[outcome(Ok(None), Err("locked".into()))]).expect_err("retention failed");
        assert!(kept.contains("old backups could not be removed") && kept.contains("Work: locked"), "{kept}");
        let failed = summary(&[outcome(Err("disk full".into()), Ok(0))]).expect_err("backup failed");
        assert!(failed.contains("Work: disk full"), "{failed}");
    }

    #[test]
    fn sizes_read_as_people_say_them() {
        assert_eq!(size(512), "512 bytes");
        assert_eq!(size(3 * 1024 + 400), "3.4 KB");
        assert_eq!(size(12 * 1024 * 1024), "12.0 MB");
    }

    #[test]
    fn automatic_backups_need_a_folder_and_stay_in_range() {
        let choice = Choice { folder: "  ".into(), automatic: true, every_hours: 0, keep: 0, ..Choice::default() };
        let config = choice.config();
        assert_eq!(config.folder, None);
        assert!(!config.automatic, "no folder, no schedule");
        assert_eq!((config.every_hours, config.keep), (1, 1));
        let choice = Choice { folder: "/backups".into(), automatic: true, every_hours: 6, keep: 4, ..Choice::default() };
        assert_eq!(choice.config(), Config { folder: Some(PathBuf::from("/backups")), automatic: true, every_hours: 6, keep: 4 });
    }
}
