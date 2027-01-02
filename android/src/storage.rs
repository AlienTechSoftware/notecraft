//! Where NoteCraft keeps its files on Android.
//!
//! Android gives every app two folders of its own and no others without a permission:
//! internal storage (`Context.getFilesDir()`), private to the app, and app-specific external
//! storage (`Context.getExternalFilesDir(null)`), which the user can reach over USB and from
//! file managers. Both are removed when the app is uninstalled, as the installation contract
//! (`packaging/installation artifacts.md`) records.
//!
//! - Settings, logs and the unpacked Welcome payload are application files: internal storage.
//! - Notebooks are the user's: `NoteCraft` in external storage, so they can be copied off the
//!   device. When the device has no external storage, internal storage is used instead.

use std::path::{Path, PathBuf};

/// The folder name the notebooks live in, as on the desktop (`Documents/NoteCraft`).
pub const NOTEBOOKS_FOLDER: &str = "NoteCraft";

/// The app's folders on one device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// `settings.toml`, the same file the desktop keeps in its config folder.
    pub settings: PathBuf,
    /// The folder the log and telemetry live in.
    pub app_data: PathBuf,
    /// The unpacked Welcome notebook payload, `html/` and `cmgfm/` inside.
    pub payload: PathBuf,
    /// The notebooks root.
    pub notebooks: PathBuf,
}

/// The notebooks folder to open at start, and the saved folder when it cannot be opened.
///
/// A saved folder that is not there (a removed card, a sync folder not mounted yet, a
/// permission taken away) is never replaced silently: the default folder opens for this
/// run so the app still starts, the saved choice is left in the settings untouched, and
/// the caller tells the person, so pages written meanwhile are known to be in the app
/// folder and not in the folder they chose. Opening the saved path itself is not an
/// option: the session creates a missing root, which would either fail with no window
/// to explain why, or make an empty folder where the card used to be.
pub fn startup_root(saved: Option<PathBuf>, default: &Path) -> (PathBuf, Option<PathBuf>) {
    match saved {
        Some(chosen) if chosen.is_dir() => (chosen, None),
        Some(chosen) => (default.to_path_buf(), Some(chosen)),
        None => (default.to_path_buf(), None),
    }
}

/// The layout for the folders Android reported. `None` when it reported no internal storage,
/// which a running app always has; there is then nowhere to keep the settings.
pub fn layout(internal: Option<&Path>, external: Option<&Path>) -> Option<Layout> {
    let internal = internal?;
    let notebooks = external.unwrap_or(internal).join(NOTEBOOKS_FOLDER);
    Some(Layout {
        settings: internal.join("settings.toml"),
        app_data: internal.to_path_buf(),
        payload: internal.join("demo").join(crate::welcome::NOTEBOOK_NAME),
        notebooks,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notebooks_go_to_external_storage_and_settings_stay_private() {
        let internal = Path::new("/data/user/0/com.alientechsoftware.notecraft/files");
        let external = Path::new("/storage/emulated/0/Android/data/com.alientechsoftware.notecraft/files");
        let layout = layout(Some(internal), Some(external)).expect("layout");
        assert_eq!(layout.notebooks, external.join("NoteCraft"));
        assert_eq!(layout.settings, internal.join("settings.toml"));
        assert_eq!(layout.payload, internal.join("demo").join("welcome-to-notecraft"));
        assert!(layout.app_data.starts_with(internal));
    }

    #[test]
    fn without_external_storage_the_notebooks_stay_internal() {
        let internal = Path::new("/data/user/0/app/files");
        let layout = layout(Some(internal), None).expect("layout");
        assert_eq!(layout.notebooks, internal.join("NoteCraft"));
    }

    #[test]
    fn without_internal_storage_there_is_no_layout() {
        assert_eq!(layout(None, Some(Path::new("/storage/x"))), None);
    }

    #[test]
    fn a_saved_folder_that_is_there_opens_and_no_saved_folder_means_the_default() {
        let default = Path::new("/storage/emulated/0/Android/data/app/files/NoteCraft");
        let chosen = std::env::temp_dir();
        assert_eq!(startup_root(Some(chosen.clone()), default), (chosen, None));
        assert_eq!(startup_root(None, default), (default.to_path_buf(), None));
    }

    #[test]
    fn a_saved_folder_that_is_missing_is_reported_not_silently_replaced() {
        let default = Path::new("/storage/emulated/0/Android/data/app/files/NoteCraft");
        // A real folder made for the test, then removed: the card that is not there any more.
        let gone = std::env::temp_dir().join(format!("notecraft-gone-root-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&gone);
        std::fs::create_dir_all(&gone).expect("make the saved folder");
        std::fs::remove_dir_all(&gone).expect("remove the saved folder");
        let (root, unavailable) = startup_root(Some(gone.clone()), default);
        assert_eq!(root, default, "the app folder opens for this run");
        assert_eq!(unavailable, Some(gone), "and the chosen folder is reported, not forgotten");
    }

    #[test]
    fn a_saved_path_that_is_a_file_is_reported_too() {
        let default = Path::new("/storage/emulated/0/Android/data/app/files/NoteCraft");
        let file = std::env::temp_dir().join(format!("notecraft-root-file-{}", std::process::id()));
        std::fs::write(&file, "not a folder").expect("make the file");
        let (root, unavailable) = startup_root(Some(file.clone()), default);
        let _ = std::fs::remove_file(&file);
        assert_eq!(root, default);
        assert_eq!(unavailable, Some(file));
    }
}
