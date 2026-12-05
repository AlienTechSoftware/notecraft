//! Folders and files, browsed in the window (issues #636, #657).
//!
//! Android's own pickers (the Storage Access Framework) answer an activity through
//! `onActivityResult` with a `content://` address, and NoteCraft reads notebooks as plain folders
//! with ordinary paths. Once Android allows NoteCraft into shared storage ("All files access"),
//! those folders can be read directly, so the window lists them itself: the phone's storage, an
//! SD card, a folder Syncthing or a cloud app keeps in step.
//!
//! The browser also creates folders when choosing the notebooks location. What happens with the choice is the caller's
//! (`app.rs`, `Picked`). It is drawn the same everywhere; only Android opens it, where the
//! desktop has its system dialogs.

use crate::theme::Tokens;
use egui::{RichText, Ui};
use std::path::{Path, PathBuf};

/// What the browser is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Want {
    /// A folder: the one being shown is chosen with "Use this folder".
    Folder,
    /// Choose a notebooks folder, with the option to create a subfolder first.
    NotebooksRoot,
    /// A file with one of these extensions (any file when empty): tapping it chooses it.
    File(Vec<String>),
    /// Only to look at a folder's contents, as "Show notebooks folder" does on the desktop.
    Show,
}

/// A place the browser offers as a starting point.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub label: String,
    pub path: PathBuf,
}

/// What the person did with the browser this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Chosen(PathBuf),
    Cancelled,
    /// They asked to let NoteCraft into shared storage.
    AskAccess,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Entry {
    name: String,
    path: PathBuf,
    folder: bool,
}

#[derive(Clone, Debug, Default)]
struct NewFolder {
    name: String,
    error: Option<String>,
}

/// One browser, open on one folder.
#[derive(Clone, Debug)]
pub struct Browser {
    pub title: String,
    pub want: Want,
    pub places: Vec<Place>,
    dir: PathBuf,
    entries: Vec<Entry>,
    error: Option<String>,
    new_folder: Option<NewFolder>,
}

impl Browser {
    pub fn new(title: impl Into<String>, want: Want, start: &Path, places: Vec<Place>) -> Browser {
        let mut browser = Browser { title: title.into(), want, places, dir: PathBuf::new(), entries: Vec::new(), error: None, new_folder: None };
        browser.open(start);
        browser
    }

    /// The folder shown.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Why the folder shown could not be listed, if it could not.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The names listed, folders first, each folder ending in `/`.
    pub fn listing(&self) -> Vec<String> {
        self.entries.iter().map(|e| if e.folder { format!("{}/", e.name) } else { e.name.clone() }).collect()
    }

    /// Shows another folder.
    pub fn open(&mut self, dir: &Path) {
        self.new_folder = None;
        self.dir = dir.to_path_buf();
        self.reload();
    }

    /// Shows the folder above, when there is one.
    pub fn up(&mut self) {
        if let Some(parent) = self.dir.parent().map(Path::to_path_buf) {
            self.open(&parent);
        }
    }

    /// Lists the folder again: after Android granted access, the same folder now reads.
    pub fn reload(&mut self) {
        self.entries.clear();
        self.error = None;
        let read = match std::fs::read_dir(&self.dir) {
            Ok(read) => read,
            Err(error) => {
                self.error = Some(error.to_string());
                return;
            }
        };
        for entry in read.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            // Hidden files and folders: NoteCraft's own (.notecraft) and the system's.
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let folder = path.is_dir();
            if !folder && !self.shows_file(&path) {
                continue;
            }
            self.entries.push(Entry { name, path, folder });
        }
        self.entries.sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    }

    fn shows_file(&self, path: &Path) -> bool {
        match &self.want {
            Want::Folder | Want::NotebooksRoot => false,
            Want::Show => true,
            Want::File(extensions) => {
                extensions.is_empty()
                    || path.extension().and_then(|e| e.to_str()).is_some_and(|e| extensions.iter().any(|wanted| wanted.eq_ignore_ascii_case(e)))
            }
        }
    }

    /// Draws the browser's contents in a dialog's `ui`. `needs_access` says Android has not yet
    /// let NoteCraft into shared storage, which the browser then offers to ask for.
    pub fn ui(&mut self, ui: &mut Ui, tokens: &Tokens, needs_access: bool) -> Option<Outcome> {
        let mut outcome = None;
        if needs_access {
            ui.label(RichText::new(crate::tl_id!("ui.browse_access_note")).color(tokens.muted));
            if crate::app::modal_button(ui, tokens, crate::tl_id!("ui.browse_allow_access"), true).clicked() {
                outcome = Some(Outcome::AskAccess);
            }
            ui.add_space(8.0);
        }
        let mut go: Option<PathBuf> = None;
        ui.horizontal_wrapped(|ui| {
            for place in &self.places {
                if ui.selectable_label(self.dir == place.path, place.label.as_str()).clicked() {
                    go = Some(place.path.clone());
                }
            }
        });
        ui.add_space(4.0);
        let mut up = false;
        ui.horizontal(|ui| {
            if ui.add_enabled(self.dir.parent().is_some(), egui::Button::new(crate::tl_id!("ui.browse_up"))).clicked() {
                up = true;
            }
            ui.add(egui::Label::new(RichText::new(self.dir.display().to_string()).color(tokens.muted).size(12.0)).wrap());
        });
        ui.separator();
        let height = (ui.ctx().content_rect().height() * 0.45).max(140.0);
        egui::ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            if let Some(error) = &self.error {
                let message = crate::i18n::format_message_id("ui.browse_unreadable", &[("error", error)]);
                ui.add(egui::Label::new(RichText::new(message).color(tokens.warn)).wrap());
            } else if self.entries.is_empty() {
                ui.label(RichText::new(crate::tl_id!("ui.browse_empty")).color(tokens.muted));
            }
            for entry in &self.entries {
                let label = if entry.folder { format!("{}/", entry.name) } else { entry.name.clone() };
                let text = RichText::new(label).size(15.0).color(if entry.folder { tokens.strong } else { tokens.text });
                let row = ui.add_sized([ui.available_width(), 34.0], egui::Button::new(text).frame(false));
                if row.clicked() {
                    if entry.folder {
                        go = Some(entry.path.clone());
                    } else if matches!(self.want, Want::File(_)) {
                        outcome = Some(Outcome::Chosen(entry.path.clone()));
                    }
                }
            }
        });
        if up {
            self.up();
        } else if let Some(dir) = go {
            self.open(&dir);
        }
        ui.add_space(10.0);
        let mut focus_name = false;
        if self.new_folder.is_none() {
            ui.horizontal_wrapped(|ui| {
                let close = if self.want == Want::Show { crate::tl_id!("ui.close") } else { crate::tl_id!("ui.cancel") };
                if crate::app::modal_button(ui, tokens, close, false).clicked() {
                    outcome = Some(Outcome::Cancelled);
                }
                if self.want == Want::NotebooksRoot
                    && crate::app::modal_button_enabled(ui, tokens, crate::tl_id!("ui.browse_new_folder"), false, self.error.is_none()).clicked()
                {
                    self.new_folder = Some(NewFolder::default());
                    focus_name = true;
                }
                if matches!(self.want, Want::Folder | Want::NotebooksRoot)
                    && crate::app::modal_button_enabled(ui, tokens, crate::tl_id!("ui.browse_use_this_folder"), true, self.error.is_none()).clicked()
                {
                    outcome = Some(Outcome::Chosen(self.dir.clone()));
                }
            });
        }
        self.new_folder_ui(ui, tokens, focus_name);
        outcome
    }

    fn new_folder_ui(&mut self, ui: &mut Ui, tokens: &Tokens, focus_name: bool) {
        let Some(form) = self.new_folder.as_mut() else { return };
        let label = ui.label(crate::tl_id!("ui.name_2"));
        let field_id = ui.make_persistent_id("new-notebooks-folder-name");
        let field = ui.add(egui::TextEdit::singleline(&mut form.name).id(field_id)).labelled_by(label.id);
        if focus_name {
            field.request_focus();
        }
        if field.changed() {
            form.error = None;
        }
        if let Some(error) = &form.error {
            let message = crate::i18n::format_message_id("ui.could_not_complete_the_action_error", &[("error", error)]);
            ui.label(RichText::new(message).color(tokens.warn));
        }
        let name = form.name.trim();
        let mut create = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let mut cancel = false;
        ui.horizontal_wrapped(|ui| {
            cancel = crate::app::modal_button(ui, tokens, crate::tl_id!("ui.cancel"), false).clicked();
            create |= crate::app::modal_button_enabled(ui, tokens, crate::tl_id!("ui.create"), true, !name.is_empty()).clicked();
        });
        if cancel {
            self.new_folder = None;
        } else if create && !name.is_empty() {
            match create_child_folder(&self.dir, name) {
                Ok(folder) => self.open(&folder),
                Err(error) => form.error = Some(error),
            }
        }
    }
}

fn create_child_folder(parent: &Path, name: &str) -> Result<PathBuf, String> {
    notecraft_model::names::validate_component(name)?;
    // The browser omits hidden folders, so do not create one that cannot be picked again.
    if name.starts_with('.') {
        return Err(std::io::Error::from(std::io::ErrorKind::InvalidInput).to_string());
    }
    let folder = parent.join(name);
    std::fs::create_dir(&folder).map_err(|error| error.to_string())?;
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> tempfile::TempDir {
        let root = tempfile::tempdir().expect("temp dir");
        for dir in ["Notebook B", "notebook a", ".hidden", "Notebook B/Section"] {
            std::fs::create_dir_all(root.path().join(dir)).expect("dir");
        }
        for file in ["Photo.JPG", "notes.txt", ".nomedia", "Notebook B/page.html"] {
            std::fs::write(root.path().join(file), b"x").expect("file");
        }
        root
    }

    #[test]
    fn notebooks_folder_picker_creates_and_selects_a_new_folder() {
        use egui_kittest::kittest::Queryable as _;

        let root = tree();
        let browser = Browser::new("Notebooks", Want::NotebooksRoot, root.path(), Vec::new());
        let tokens = crate::theme::Theme::DEFAULT.tokens();
        let mut harness = egui_kittest::Harness::builder().with_accessibility_check(false).build_ui_state(
            |ui, (browser, outcome): &mut (Browser, Option<Outcome>)| {
                if let Some(picked) = browser.ui(ui, &tokens, false) {
                    *outcome = Some(picked);
                }
            },
            (browser, None),
        );
        harness.get_by_label("New Folder").click();
        harness.run();

        harness.input_mut().events.push(egui::Event::Text("My notes".to_owned()));
        harness.run();
        assert_eq!(harness.state().0.new_folder.as_ref().expect("new-folder form").name, "My notes");
        harness.get_by_label("Create").click();
        harness.run();
        let created = root.path().join("My notes");
        assert!(created.is_dir());
        assert_eq!(harness.state().0.dir(), created);
        assert!(harness.state().1.is_none(), "creation opens the new folder without choosing it");
        harness.get_by_label("Use this folder").click();
        harness.run();
        assert_eq!(harness.state().1, Some(Outcome::Chosen(created)));
    }

    #[test]
    fn folder_creation_rejects_paths_and_existing_folders() {
        let root = tree();
        for name in ["../outside", "work/nested", ".private", "Notebook B"] {
            assert!(create_child_folder(root.path(), name).is_err(), "{name}");
        }
        assert_eq!(std::fs::read_dir(root.path()).expect("read parent").count(), 6);
    }

    #[test]
    fn a_folder_browser_lists_folders_only_sorted_and_without_hidden_ones() {
        let root = tree();
        let browser = Browser::new("t", Want::Folder, root.path(), Vec::new());
        assert_eq!(browser.listing(), vec!["notebook a/", "Notebook B/"]);
        assert_eq!(browser.error(), None);
    }

    #[test]
    fn a_file_browser_lists_matching_files_under_the_folders() {
        let root = tree();
        let browser = Browser::new("t", Want::File(vec!["jpg".into(), "png".into()]), root.path(), Vec::new());
        assert_eq!(browser.listing(), vec!["notebook a/", "Notebook B/", "Photo.JPG"]);
        let any = Browser::new("t", Want::File(Vec::new()), root.path(), Vec::new());
        assert_eq!(any.listing(), vec!["notebook a/", "Notebook B/", "notes.txt", "Photo.JPG"]);
    }

    #[test]
    fn opening_and_going_up_moves_between_folders() {
        let root = tree();
        let mut browser = Browser::new("t", Want::Show, root.path(), Vec::new());
        browser.open(&root.path().join("Notebook B"));
        assert_eq!(browser.listing(), vec!["Section/", "page.html"]);
        browser.up();
        assert_eq!(browser.dir(), root.path());
    }

    #[test]
    fn a_folder_that_cannot_be_read_says_why() {
        let root = tree();
        let browser = Browser::new("t", Want::Folder, &root.path().join("missing"), Vec::new());
        assert!(browser.error().is_some());
        assert!(browser.listing().is_empty());
    }
}
