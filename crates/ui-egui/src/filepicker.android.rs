//! File and folder dialogs on Android, under the name `rfd` that `app.rs` calls.
//!
//! `rfd` has no Android backend. The ArtCraft Android shell installs a hook here that drives
//! Android's Storage Access Framework pickers through `android/src/saf.rs` and stages the
//! chosen document inside app-private storage, so Save a Picture As, print PDFs, exports and
//! the other `rfd` dialogs return a real path. When no hook is installed (e.g. host tests or a
//! build without the shell bridge), the previous notice behaviour remains and the window says
//! why nothing happened.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

thread_local! {
    static NOTICE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The note left by the last dialog that could not open, taken once.
pub fn take_notice() -> Option<String> {
    NOTICE.with(|notice| notice.borrow_mut().take())
}

fn unavailable() {
    let note = crate::tl_id!("ui.android_no_file_picker").to_string();
    log::info!("file dialog requested on Android: {note}");
    NOTICE.with(|notice| *notice.borrow_mut() = Some(note));
}

/// What kind of Android picker was asked for.
pub enum PickKind {
    /// Open one or several existing documents.
    Open { multiple: bool },
    /// Create a document with the suggested file name.
    Save(String),
    /// Choose a folder.
    Folder,
}

type Hook = Box<dyn Fn(PickKind) -> Option<Vec<PathBuf>> + Send + Sync>;

static HOOK: OnceLock<Hook> = OnceLock::new();

/// Whether a picker hook is installed, so dialogs can be shown instead of disabled with a notice.
pub fn available() -> bool {
    HOOK.get().is_some()
}

/// Registers the Android shell's SAF picker. Returns `false` if one is already registered.
pub fn set_picker_hook(hook: impl Fn(PickKind) -> Option<Vec<PathBuf>> + Send + Sync + 'static) -> bool {
    HOOK.set(Box::new(hook)).is_ok()
}

/// Shows the localized explanation for a folder picker that needs shared-storage access.
pub fn storage_access_needed() {
    let message = crate::tl_id!("ui.android_storage_access_needed").to_string();
    NOTICE.with(|notice| *notice.borrow_mut() = Some(message));
}

/// Shows a message from a file dialog that could not open, over the window.
pub fn show_notice(message: impl Into<String>) {
    NOTICE.with(|notice| *notice.borrow_mut() = Some(message.into()));
}

fn pick(kind: PickKind) -> Option<Vec<PathBuf>> {
    match HOOK.get() {
        Some(hook) => hook(kind),
        None => {
            unavailable();
            None
        }
    }
}

/// The subset of `rfd::FileDialog` that NoteCraft uses.
#[derive(Default)]
pub struct FileDialog {
    name: Option<String>,
}

impl FileDialog {
    pub fn new() -> FileDialog {
        FileDialog::default()
    }
    pub fn set_title(self, _title: impl Into<String>) -> FileDialog {
        self
    }
    pub fn set_directory(self, _path: impl AsRef<Path>) -> FileDialog {
        self
    }
    pub fn set_file_name(mut self, name: impl Into<String>) -> FileDialog {
        self.name = Some(name.into());
        self
    }
    pub fn add_filter(self, _name: impl Into<String>, _extensions: &[impl ToString]) -> FileDialog {
        self
    }
    pub fn pick_file(self) -> Option<PathBuf> {
        pick(PickKind::Open { multiple: false }).and_then(|paths| paths.into_iter().next())
    }
    pub fn pick_files(self) -> Option<Vec<PathBuf>> {
        pick(PickKind::Open { multiple: true }).filter(|paths| !paths.is_empty())
    }
    pub fn pick_folder(self) -> Option<PathBuf> {
        pick(PickKind::Folder).and_then(|paths| paths.into_iter().next())
    }
    pub fn save_file(self) -> Option<PathBuf> {
        pick(PickKind::Save(self.name.unwrap_or_default())).and_then(|paths| paths.into_iter().next())
    }
}
