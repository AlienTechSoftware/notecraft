//! The global settings file. It lives in the user's config folder, outside any
//! notebook, so notebooks carry no personal settings.

use crate::coordination::{FileStamp, SharedFiles};
use crate::error::{Result, StoreError};
use notecraft_model::{PageFormat, kv};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[cfg(any(target_os = "linux", test))]
#[path = "settings.lnx.rs"]
mod linux;
#[cfg(any(target_os = "windows", test))]
#[path = "settings.win.rs"]
mod windows;

/// Where the format for a new page came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatSource {
    /// Chosen explicitly for this page.
    Explicit,
    /// A `_node.toml` in the notebook tree (notebook, section group or section).
    Tree,
    /// The global setting.
    Global,
    /// The built-in default.
    BuiltIn,
}

impl FormatSource {
    pub fn label(self) -> &'static str {
        match self {
            FormatSource::Explicit => "chosen for this page",
            FormatSource::Tree => "the notebook or section setting",
            FormatSource::Global => "the global setting",
            FormatSource::BuiltIn => "the built-in default",
        }
    }
}

/// The default notebooks folder: `NOTECRAFT_NOTEBOOKS`, or `NoteCraft` in the user's Documents folder.
pub fn default_notebooks_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("NOTECRAFT_NOTEBOOKS") {
        return PathBuf::from(p);
    }
    #[cfg(target_os = "linux")]
    {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
        linux::notebooks_dir(&home, config.as_deref())
    }
    #[cfg(not(target_os = "linux"))]
    {
        let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        #[cfg(target_os = "windows")]
        return windows::notebooks_dir(&home, windows::documents_dir());
        #[cfg(not(target_os = "windows"))]
        default_notebooks_dir_for_home(home)
    }
}

/// The notebooks folder this build starts with: the development folder in a debug build, and the
/// per-user folder in a production build. "Use the default folder" goes back to this.
pub fn build_default_notebooks_dir() -> PathBuf {
    if cfg!(debug_assertions) { PathBuf::from("my-notebooks") } else { default_notebooks_dir() }
}

/// The per-user notebook folder, kept separate so every platform can test the same contract.
pub fn default_notebooks_dir_for_home(home: impl AsRef<Path>) -> PathBuf {
    home.as_ref().join("Documents").join("NoteCraft")
}

/// The notebook root the app should use when no explicit command-line root is supplied.
pub fn configured_notebooks_dir(settings: &Settings) -> Option<PathBuf> {
    let saved = settings.get("last_notebooks_root")?;
    // An empty value is what "Use the default folder" saves.
    if saved.trim().is_empty() {
        return None;
    }
    #[cfg(not(target_os = "windows"))]
    if saved.starts_with("\\\\?\\") || saved.contains(":\\") {
        return None;
    }
    let path = PathBuf::from(saved);
    let temp = std::fs::canonicalize(std::env::temp_dir()).unwrap_or_else(|_| std::env::temp_dir());
    let canonical = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
    (!canonical.starts_with(temp)).then_some(path)
}

/// Preserve an existing local settings file, including all saved preferences. A local
/// directory alone (for example `/usr/local`) is not a request to create one there.
pub fn development_settings(cwd: &Path) -> Option<PathBuf> {
    let local = cwd.join("local").join("settings.toml");
    (local.is_file() || cwd.join("Cargo.toml").is_file()).then_some(local)
}

#[cfg(not(target_arch = "wasm32"))]
fn stable_stamp(path: &Path) -> Option<FileStamp> {
    let stamp = FileStamp::of(&std::fs::metadata(path).ok()?);
    // Two writes can share a two-second tick. A sync can also restore the old mtime.
    (stamp.modified?.elapsed().ok()? >= crate::search::SETTLE).then_some(stamp)
}

#[cfg(target_arch = "wasm32")]
fn stable_stamp(_: &Path) -> Option<FileStamp> {
    None
}

#[derive(Default)]
struct Preferences {
    stamp: Option<FileStamp>,
    text: String,
    values: HashMap<String, String>,
}

#[derive(Clone)]
pub struct Settings {
    path: PathBuf,
}

// Keep the values out of diagnostic output.
impl std::fmt::Debug for Settings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Settings").field("path", &self.path).finish()
    }
}

impl Settings {
    /// Settings stored in `path` (used by tests and by `NOTECRAFT_SETTINGS`).
    pub fn at(path: impl Into<PathBuf>) -> Settings {
        Settings { path: path.into() }
    }

    // Resolve on use. A link may have been made or redirected since
    // the window opened. Atomic replacement changes a single file's inode.
    fn preferences(&self) -> Arc<Mutex<Preferences>> {
        static FILES: SharedFiles<Preferences> = SharedFiles::new();
        let path = self.path.canonicalize().or_else(|_| {
            let parent = self.path.parent().unwrap_or(Path::new("."));
            Ok::<_, std::io::Error>(parent.canonicalize()?.join(self.path.file_name().unwrap_or_default()))
        });
        FILES.get(path.as_deref().unwrap_or(&self.path))
    }

    /// The usual place: `NOTECRAFT_SETTINGS`, else `%APPDATA%\NoteCraft\settings.toml`,
    /// else `$XDG_CONFIG_HOME/notecraft/settings.toml`, else `$HOME/.config/notecraft/settings.toml`.
    pub fn default_location() -> Settings {
        if let Some(p) = std::env::var_os("NOTECRAFT_SETTINGS") {
            return Settings::at(p);
        }
        // Keep a previously selected local file, or choose it for a development checkout.
        if let Some(local) = std::env::current_dir().ok().and_then(|cwd| development_settings(&cwd)) {
            return Settings::at(local);
        }
        // Production: use platform-specific locations
        let path = if let Some(appdata) = std::env::var_os("APPDATA") {
            PathBuf::from(appdata).join("NoteCraft").join("settings.toml")
        } else if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            PathBuf::from(xdg).join("notecraft").join("settings.toml")
        } else if let Some(home) = std::env::var_os("HOME") {
            PathBuf::from(home).join(".config").join("notecraft").join("settings.toml")
        } else {
            PathBuf::from("notecraft-settings.toml")
        };
        Settings::at(path)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The global default format, if one was saved and is valid.
    pub fn default_format(&self) -> Option<PageFormat> {
        self.get("default_format").and_then(|v| PageFormat::parse(&v).ok())
    }

    /// Saves the global default format. Like every settings write, this goes through
    /// [`Settings::update_settings_atomically`], so an unreadable, read-only or hard-linked
    /// settings file is an error and is left unchanged, never replaced with one key.
    pub fn set_default_format(&self, format: PageFormat) -> Result<()> {
        self.set("default_format", format.id())
    }

    /// Any saved setting by key (for example `theme_mode`). Unknown keys are kept by every write.
    pub fn get(&self, key: &str) -> Option<String> {
        let preferences = self.preferences();
        let mut cached = preferences.lock().unwrap_or_else(|e| e.into_inner());
        let stamp = stable_stamp(&self.path);
        if stamp.is_none() || stamp != cached.stamp {
            cached.stamp = None;
            let text = std::fs::read_to_string(&self.path).ok()?;
            if text != cached.text {
                cached.values = kv::parse(&text);
                cached.text = text;
            }
            // A replacement during the read must not bless old bytes with the new stamp.
            if stamp.is_some() && stable_stamp(&self.path) == stamp {
                cached.stamp = stamp;
            }
        }
        cached.values.get(key).cloned()
    }

    /// Saves one setting. This goes through [`Settings::update_settings_atomically`], so an
    /// unreadable, read-only or hard-linked settings file is an error and is left unchanged,
    /// never replaced with just this key. Callers that show the result to the person must
    /// surface that error instead of reporting the setting as saved.
    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        self.update_settings_atomically([(key, value.to_string())])
    }

    /// Presentation preferences for dates and times. Older settings use the built-in defaults.
    pub fn date_time_formats(&self) -> notecraft_model::time::StampFormats {
        // `[date, time]`, and from issue #1047 `[date, time, between]`.
        let saved = self.get("date_time_formats").and_then(|value| serde_json::from_str::<Vec<String>>(&value).ok()).unwrap_or_default();
        let mut saved = saved.into_iter();
        match (saved.next(), saved.next()) {
            (Some(date), Some(time)) => notecraft_model::time::StampFormats { date, time, between: saved.next().unwrap_or_default() },
            _ => notecraft_model::time::StampFormats::default(),
        }
    }

    /// Store the preferences in one settings update.
    pub fn set_date_time_formats(&self, formats: &notecraft_model::time::StampFormats) -> Result<()> {
        let saved = if formats.between.is_empty() {
            serde_json::json!([formats.date, formats.time])
        } else {
            serde_json::json!([formats.date, formats.time, formats.between])
        };
        self.set("date_time_formats", &saved.to_string())
    }

    /// Whether first-use setup is unfinished or was explicitly requested again.
    pub fn first_use_pending(&self) -> bool {
        self.get("privacy_welcome_seen").is_none_or(|value| value.trim().is_empty())
    }

    /// Removes all saved application preferences. Missing settings are already at defaults.
    pub fn reset(&self) -> Result<()> {
        let preferences = self.preferences();
        let mut cached = preferences.lock().unwrap_or_else(|e| e.into_inner());
        *cached = Preferences::default();
        match std::fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(StoreError::io("remove", &self.path, e)),
        }
    }

    /// The tags the person defined (issue #259), in their order. `None` when none were ever
    /// saved, so a caller can tell "never set" from "all removed".
    pub fn custom_tags(&self) -> Option<Vec<notecraft_model::CustomTag>> {
        self.get("custom_tags").map(|v| notecraft_model::CustomTag::decode_list(&v))
    }

    /// Saves the person's tags and makes them the ones every page is read with.
    pub fn set_custom_tags(&self, list: &[notecraft_model::CustomTag]) -> Result<()> {
        notecraft_model::tag::set_custom(list);
        self.set("custom_tags", &notecraft_model::CustomTag::encode_list(list))
    }

    /// User-defined style presets (issue #1027).
    pub fn style_presets(&self) -> Vec<notecraft_model::StylePreset> {
        self.get("style_presets").map(|v| notecraft_model::StylePreset::decode_list(&v)).unwrap_or_default()
    }

    /// Saves the user-defined style presets.
    pub fn set_style_presets(&self, list: &[notecraft_model::StylePreset]) -> Result<()> {
        self.update_settings_atomically([("style_presets", notecraft_model::StylePreset::encode_list(list))])
    }

    /// The global active style configuration `(preset_id, styles)` if configured.
    pub fn active_styles(&self) -> Option<(Option<String>, notecraft_model::StyleSet)> {
        let preset_id = self.get("style_preset").map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let encoded = self.get("style_overrides");
        if preset_id.is_none() && encoded.as_deref().is_none_or(|s| s.trim().is_empty()) {
            return None;
        }
        let styles = match encoded.as_deref().filter(|s| !s.trim().is_empty()) {
            Some(raw) => notecraft_model::StyleSet::decode(raw),
            None => match preset_id.as_deref() {
                Some(notecraft_model::StylePreset::ONENOTE_ID) => notecraft_model::StyleSet::onenote(),
                Some(id) => self.style_presets().into_iter().find(|p| p.id == id).map(|p| p.styles).unwrap_or_default(),
                None => notecraft_model::StyleSet::default(),
            },
        };
        Some((preset_id, styles))
    }

    /// Saves the global active style preset and style definitions.
    pub fn set_active_styles(&self, preset_id: Option<&str>, styles: &notecraft_model::StyleSet) -> Result<()> {
        self.update_settings_atomically([("style_preset", preset_id.unwrap_or("").to_string()), ("style_overrides", styles.encode())])
    }

    /// Save a startup preference without replacing an unreadable settings file or truncating it.
    pub fn set_atomically(&self, key: &str, value: &str) -> Result<()> {
        self.update_settings_atomically([(key, value.to_string())])
    }

    /// Writes several settings in one atomic update, so a failure leaves every key at its old
    /// value instead of half of them new. The whole read-modify-write runs under an advisory
    /// lock on a sidecar file, so two instances (or two threads) writing at once take turns
    /// instead of losing each other's keys. Only a missing settings file counts as empty: a
    /// file that cannot be read, a read-only file, or a file with more than one hard link is
    /// an error and is left unchanged. A symlinked settings file is written through its link.
    pub fn update_settings_atomically<const N: usize>(&self, entries: [(&str, String); N]) -> Result<()> {
        let preferences = self.preferences();
        let mut cached = preferences.lock().unwrap_or_else(|e| e.into_inner());
        cached.stamp = None;
        // Atomic replacement must target the settings file, not replace a configured link.
        let resolved;
        let path = match std::fs::symlink_metadata(&self.path) {
            Ok(metadata) if metadata.file_type().is_symlink() => {
                resolved = self.path.canonicalize().map_err(|e| StoreError::io("resolve", &self.path, e))?;
                resolved.as_path()
            }
            Ok(_) => &self.path,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => &self.path,
            Err(e) => return Err(StoreError::io("inspect", &self.path, e)),
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| StoreError::io("create", dir, e))?;
        }
        // Held until the rename below, so the read and the write are one step for every
        // writer that comes through here. Nothing inside this function writes settings
        // again, so the lock is never taken twice by one call.
        let _lock = SettingsLock::acquire(path)?;
        let (mut map, permissions) = match std::fs::metadata(path) {
            Ok(metadata) => {
                if !metadata.is_file() {
                    return Err(StoreError::invalid("settings must be a writable regular file"));
                }
                #[cfg(not(target_arch = "wasm32"))]
                if metadata.permissions().readonly() {
                    return Err(StoreError::invalid("settings must be a writable regular file"));
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt as _;
                    if metadata.nlink() > 1 {
                        return Err(StoreError::invalid("cannot replace a settings file with multiple hard links"));
                    }
                }
                // Do not let directory replacement rights bypass the existing file's write permissions.
                let mut file = std::fs::OpenOptions::new().read(true).write(true).open(path).map_err(|e| StoreError::io("open", path, e))?;
                let mut text = String::new();
                std::io::Read::read_to_string(&mut file, &mut text).map_err(|e| StoreError::io("read", path, e))?;
                let saved = kv::parse(&text);
                if entries.iter().all(|(key, value)| saved.get(*key) == Some(value)) {
                    return Ok(());
                }
                #[cfg(not(target_arch = "wasm32"))]
                let permissions = Some(metadata.permissions());
                #[cfg(target_arch = "wasm32")]
                let permissions: Option<()> = None;
                (saved, permissions)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Default::default(), None),
            Err(e) => return Err(StoreError::io("inspect", path, e)),
        };
        map.extend(entries.map(|(key, value)| (key.to_string(), value)));
        let staging = path.with_file_name(format!(".notecraft-settings-{}.tmp", notecraft_model::id::new_id()));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let mut file = options.open(&staging).map_err(|e| StoreError::io("create", &staging, e))?;
        let written = (|| {
            std::io::Write::write_all(&mut file, kv::render(&map).as_bytes())?;
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(permissions) = permissions {
                file.set_permissions(permissions)?;
            }
            #[cfg(target_arch = "wasm32")]
            let _ = permissions;
            file.sync_all()
        })();
        drop(file);
        written
            .map_err(|e| StoreError::io("write", &staging, e))
            .and_then(|()| std::fs::rename(&staging, path).map_err(|e| StoreError::io("replace", path, e)))
            .inspect_err(|_| {
                let _ = std::fs::remove_file(&staging);
            })
    }

    /// The format used for new pages when nothing nearer says otherwise.
    pub fn global_format(&self) -> (PageFormat, FormatSource) {
        match self.default_format() {
            Some(f) => (f, FormatSource::Global),
            None => (PageFormat::DEFAULT, FormatSource::BuiltIn),
        }
    }
}

/// The advisory lock that serializes settings writes. It sits on a sidecar file next to the
/// settings file, because the settings file itself is replaced by rename and a lock on the
/// old file would not cover the new one. The sidecar is left in place, empty; the operating
/// system releases the lock when the holder exits, so a crashed instance cannot wedge it.
/// The browser build has one instance and no file locking, so it takes no lock.
struct SettingsLock {
    #[cfg(not(target_arch = "wasm32"))]
    file: std::fs::File,
}

impl SettingsLock {
    fn acquire(settings_path: &Path) -> Result<SettingsLock> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = settings_path;
            Ok(SettingsLock {})
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let name = settings_path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "settings.toml".to_string());
            let lock_path = settings_path.with_file_name(format!("{name}.lock"));
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create(true).truncate(false);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt as _;
                options.mode(0o600);
            }
            let file = options.open(&lock_path).map_err(|e| StoreError::io("open", &lock_path, e))?;
            file.lock().map_err(|e| StoreError::io("lock", &lock_path, e))?;
            Ok(SettingsLock { file })
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for SettingsLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[cfg(target_os = "linux")]
    #[test]
    fn reopening_stable_settings_reuses_the_file() {
        let t = TempDir::new("settings-reopen");
        let path = t.path().join("settings.toml");
        let text = format!("theme = \"dark\"\n#{}\n", "x".repeat(8192));
        std::fs::write(&path, &text).unwrap();
        std::fs::File::open(&path).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
        let before = crate::coordination::tests::bytes_read();
        for _ in 0..40 {
            assert_eq!(Settings::at(&path).get("theme").as_deref(), Some("dark"));
        }
        assert!(crate::coordination::tests::bytes_read() - before < 2 * text.len() as u64);
    }

    #[cfg(unix)]
    #[test]
    fn a_setting_saved_as_it_was_leaves_the_file_alone() {
        use std::os::unix::fs::MetadataExt as _;
        let t = TempDir::new("settings-same");
        let settings = Settings::at(t.path().join("settings.toml"));
        let file = || std::fs::metadata(t.path().join("settings.toml")).unwrap().ino();
        settings.set("theme", "dark").unwrap();
        let before = file();
        settings.set("theme", "dark").unwrap();
        assert_eq!(file(), before);
        settings.set("theme", "blue").unwrap();
        assert_ne!(file(), before, "a new value is a new file");
    }

    #[cfg(unix)]
    #[test]
    fn concurrent_settings_through_a_link_keep_both_keys() {
        let t = TempDir::new("settings-alias");
        let file = t.path().join("settings.toml");
        let link = t.path().join("alias");
        let first = Settings::at(&file);
        first.set("initial", "saved").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        let second = Settings::at(&link);
        let start = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            for (writer, key) in [(&first, "one"), (&second, "two")] {
                let start = &start;
                scope.spawn(move || {
                    for n in 0..8 {
                        start.wait();
                        writer.set(&format!("{key}{n}"), "saved").unwrap();
                    }
                });
            }
        });
        for n in 0..8 {
            for key in ["one", "two"] {
                assert_eq!(first.get(&format!("{key}{n}")).as_deref(), Some("saved"));
            }
        }
    }

    // Windows keeps no time of the last change that a program cannot set.
    #[cfg(unix)]
    #[test]
    fn restored_times_do_not_hide_updated_preferences() {
        let t = TempDir::new("settings-same-time");
        let path = t.path().join("settings.toml");
        let settings = Settings::at(&path);
        for theme in ["dark", "blue"] {
            std::fs::write(&path, format!("theme = \"{theme}\"\n")).unwrap();
            std::fs::File::options().write(true).open(&path).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
            assert_eq!(settings.get("theme").as_deref(), Some(theme));
        }
    }

    #[test]
    fn ordinary_writes_replace_the_file_and_refresh_all_handles() {
        use std::io::Read as _;
        let t = TempDir::new("settings-replace");
        let path = t.path().join("settings.toml");
        let s = Settings::at(&path);
        let other = Settings::at(&path);
        s.set("theme", "dark").unwrap();
        assert_eq!(other.get("theme").as_deref(), Some("dark"));
        let mut old = std::fs::File::open(&path).unwrap();
        s.clone().set("theme", "blue").unwrap();
        let mut text = String::new();
        old.read_to_string(&mut text).unwrap();
        assert!(text.contains("dark"), "the open file was overwritten in place");
        assert_eq!(other.get("theme").as_deref(), Some("blue"));
        let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::fs::write(&path, text).unwrap();
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(modified).unwrap();
        assert_eq!(s.get("theme").as_deref(), Some("dark"));
        other.set_default_format(PageFormat::Cmgfm).unwrap();
        assert_eq!(s.default_format(), Some(PageFormat::Cmgfm));
        other.reset().unwrap();
        assert_eq!(s.get("theme"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn repeated_lookups_share_one_read_of_stable_settings() {
        let t = TempDir::new("stable-settings");
        let path = t.path().join("settings.toml");
        let text = format!("theme = \"dark\"\ndefault_format = \"html\"\n#{}\n", "x".repeat(8192));
        std::fs::write(&path, &text).unwrap();
        std::fs::File::open(&path).unwrap().set_modified(std::time::UNIX_EPOCH).unwrap();
        let s = Settings::at(&path);
        let before = crate::coordination::tests::bytes_read();
        for _ in 0..20 {
            assert_eq!(s.clone().get("theme").as_deref(), Some("dark"));
            assert_eq!(Settings::at(&path).default_format(), Some(PageFormat::Html));
        }
        assert!(crate::coordination::tests::bytes_read() - before < 2 * text.len() as u64);
    }

    #[test]
    fn the_date_time_separator_is_kept_and_older_settings_still_read() {
        let t = TempDir::new("settings-stamp-between");
        let s = Settings::at(t.path().join("settings.toml"));
        s.set("date_time_formats", r#"["%d.%m.%Y","%H.%M"]"#).unwrap();
        let older = s.date_time_formats();
        assert_eq!((older.date.as_str(), older.time.as_str(), older.between.as_str()), ("%d.%m.%Y", "%H.%M", ""));
        let finnish = notecraft_model::time::StampFormats { date: "%-d.%-m.%Y".into(), time: "%-H.%M".into(), between: " ".into() };
        s.set_date_time_formats(&finnish).unwrap();
        assert_eq!(s.date_time_formats(), finnish, "issue #1047: a single space survives");
        s.set_date_time_formats(&older).unwrap();
        assert_eq!(s.get("date_time_formats").as_deref(), Some(r#"["%d.%m.%Y","%H.%M"]"#), "no separator, the older shape");
    }

    #[test]
    fn built_in_default_is_html() {
        let t = TempDir::new("settings1");
        let s = Settings::at(t.path().join("settings.toml"));
        assert_eq!(s.global_format(), (PageFormat::Html, FormatSource::BuiltIn));
    }

    #[test]
    fn notebooks_default_is_under_the_current_users_documents_folder() {
        assert_eq!(default_notebooks_dir_for_home(r"C:\Users\Ada"), PathBuf::from(r"C:\Users\Ada").join("Documents").join("NoteCraft"));
        assert_eq!(default_notebooks_dir_for_home("/home/ada"), PathBuf::from("/home/ada/Documents/NoteCraft"));
    }

    #[test]
    fn configured_notebooks_root_uses_the_saved_user_location() {
        let t = TempDir::new("settings-notebook-root");
        let s = Settings::at(t.path().join("settings.toml"));
        s.set("last_notebooks_root", "Notes/Research").expect("save notebooks root");
        assert_eq!(configured_notebooks_dir(&s), Some(PathBuf::from("Notes/Research")));
    }

    #[test]
    fn local_settings_require_an_existing_file_or_a_cargo_manifest() {
        let t = TempDir::new("settings-dev-cwd");
        let local = t.path().join("local/settings.toml");
        std::fs::create_dir_all(local.parent().unwrap()).unwrap();
        assert_eq!(development_settings(t.path()), None, "a local folder alone selects nothing");
        let existing = Settings::at(&local);
        existing.set("update_check_off_at_start", "true").unwrap();
        existing.set("telemetry_level", "none").unwrap();
        existing.set("last_notebooks_root", "Notes/Research").unwrap();
        let chosen = Settings::at(development_settings(t.path()).expect("the existing file"));
        assert_eq!(chosen.get("update_check_off_at_start").as_deref(), Some("true"));
        assert_eq!(chosen.get("telemetry_level").as_deref(), Some("none"));
        assert_eq!(configured_notebooks_dir(&chosen), Some(PathBuf::from("Notes/Research")));
        std::fs::remove_file(&local).unwrap();
        std::fs::write(t.path().join("Cargo.toml"), "[workspace]").unwrap();
        assert_eq!(development_settings(t.path()), Some(local));
    }

    #[test]
    fn an_atomic_startup_setting_does_not_replace_unreadable_preferences() {
        let t = TempDir::new("settings-startup-invalid-text");
        let path = t.path().join("settings.toml");
        let original = b"theme_mode = \"dark\"\n\xff";
        std::fs::write(&path, original).unwrap();
        let settings = Settings::at(&path);
        assert!(settings.set_atomically("last_notebooks_root", "Notes/Alternate").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), original);
    }

    #[test]
    fn a_debug_build_defaults_to_the_development_folder() {
        let expected = if cfg!(debug_assertions) { PathBuf::from("my-notebooks") } else { default_notebooks_dir() };
        assert_eq!(build_default_notebooks_dir(), expected);
    }

    #[test]
    fn a_debug_build_never_resets_to_the_production_folder() {
        if cfg!(debug_assertions) {
            assert_ne!(build_default_notebooks_dir(), default_notebooks_dir(), "a dev build resets to my-notebooks, not Documents");
        }
    }

    #[test]
    fn a_cleared_notebooks_root_means_the_default_folder() {
        let t = TempDir::new("settings-notebook-root-cleared");
        let s = Settings::at(t.path().join("settings.toml"));
        s.set("last_notebooks_root", "Notes/Research").expect("save notebooks root");
        s.set("last_notebooks_root", "").expect("clear notebooks root");
        assert_eq!(configured_notebooks_dir(&s), None, "an empty value is not a folder");
    }

    #[test]
    fn configured_notebooks_root_ignores_a_saved_temporary_test_location() {
        let t = TempDir::new("settings-notebook-root-temp");
        let s = Settings::at(t.path().join("settings.toml"));
        s.set("last_notebooks_root", &t.path().to_string_lossy()).expect("save temporary root");
        assert_eq!(configured_notebooks_dir(&s), None);
    }

    #[test]
    fn saves_and_reads_the_global_format() {
        let t = TempDir::new("settings2");
        let s = Settings::at(t.path().join("sub").join("settings.toml"));
        s.set_default_format(PageFormat::Cmgfm).expect("save");
        assert_eq!(s.global_format(), (PageFormat::Cmgfm, FormatSource::Global));
        s.set_default_format(PageFormat::Html).expect("save");
        assert_eq!(s.default_format(), Some(PageFormat::Html));
    }

    #[test]
    fn generic_keys_round_trip_and_do_not_disturb_the_format() {
        let t = TempDir::new("settings4");
        let s = Settings::at(t.path().join("settings.toml"));
        assert_eq!(s.get("theme_mode"), None);
        s.set("theme_mode", "dark").expect("set");
        s.set_default_format(PageFormat::Cmgfm).expect("set");
        s.set("theme_accent", "red").expect("set");
        assert_eq!(s.get("theme_mode").as_deref(), Some("dark"));
        assert_eq!(s.get("theme_accent").as_deref(), Some("red"));
        assert_eq!(s.default_format(), Some(PageFormat::Cmgfm));
    }

    #[test]
    fn keeps_unknown_keys_and_ignores_bad_values() {
        let t = TempDir::new("settings3");
        let p = t.path().join("settings.toml");
        std::fs::write(&p, "other = \"keep\"\ndefault_format = \"docx\"\n").expect("write");
        let s = Settings::at(&p);
        assert_eq!(s.default_format(), None);
        s.set_default_format(PageFormat::Cmgfm).expect("save");
        let text = std::fs::read_to_string(&p).expect("read");
        assert!(text.contains("other = \"keep\""));
        assert!(text.contains("default_format = \"cmgfm\""));
    }

    #[test]
    fn reset_removes_saved_preferences() {
        let t = TempDir::new("settings-reset");
        let s = Settings::at(t.path().join("settings.toml"));
        s.set("theme_mode", "dark").expect("set");
        s.reset().expect("reset");
        assert_eq!(s.get("theme_mode"), None);
        s.reset().expect("reset missing settings");
    }

    #[cfg(unix)]
    #[test]
    fn active_styles_preserve_settings_symlink() {
        let t = TempDir::new("settings-styles-symlink");
        let path = t.path().join("settings.toml");
        let target = t.path().join("other.toml");
        std::fs::write(&target, "theme_mode = \"dark\"\n").expect("write target");
        std::os::unix::fs::symlink("other.toml", &path).expect("make link");

        let styles = notecraft_model::StyleSet::onenote();
        Settings::at(&path).set_active_styles(Some("custom"), &styles).expect("save through link");

        assert_eq!(std::fs::read_link(&path).expect("settings still a link"), PathBuf::from("other.toml"));
        let saved = Settings::at(&target);
        assert_eq!(saved.get("theme_mode").as_deref(), Some("dark"));
        assert_eq!(saved.active_styles(), Some((Some("custom".into()), styles)));
    }

    #[test]
    fn active_styles_create_missing_settings() {
        let t = TempDir::new("settings-styles-missing");
        let s = Settings::at(t.path().join("new").join("settings.toml"));
        let styles = notecraft_model::StyleSet::onenote();
        s.set_active_styles(None, &styles).expect("create settings");
        assert_eq!(s.active_styles(), Some((None, styles)));
    }

    #[test]
    fn saving_or_removing_presets_does_not_overwrite_unreadable_settings() {
        let t = TempDir::new("settings-presets-invalid-text");
        let path = t.path().join("settings.toml");
        let original = b"theme_mode = \"dark\"\n\xff";
        std::fs::write(&path, original).expect("write invalid UTF-8");
        let settings = Settings::at(&path);
        let preset =
            notecraft_model::StylePreset { id: "custom".into(), name: "Custom".into(), builtin: false, styles: notecraft_model::StyleSet::onenote() };
        assert!(settings.set_style_presets(&[preset]).is_err());
        assert!(settings.set_style_presets(&[]).is_err());
        assert_eq!(std::fs::read(&path).expect("read original bytes"), original);
    }

    #[cfg(unix)]
    #[test]
    fn saving_style_preferences_respects_existing_file_permissions() {
        use std::os::unix::fs::PermissionsExt as _;
        let t = TempDir::new("settings-styles-permissions");
        let path = t.path().join("settings.toml");
        let original = b"theme_mode = \"dark\"\n";
        std::fs::write(&path, original).expect("write settings");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o400)).expect("make read-only");
        let settings = Settings::at(&path);
        assert!(settings.set_style_presets(&[]).is_err());
        assert_eq!(std::fs::read(&path).expect("read unchanged settings"), original);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o640)).expect("set private write permissions");
        settings.set_style_presets(&[]).expect("save presets");
        assert_eq!(std::fs::metadata(&path).expect("inspect settings").permissions().mode() & 0o777, 0o640);
        assert_eq!(settings.get("theme_mode").as_deref(), Some("dark"));
    }

    #[test]
    fn style_presets_and_active_styles_round_trip() {
        let t = TempDir::new("settings-styles");
        let s = Settings::at(t.path().join("settings.toml"));
        assert!(s.style_presets().is_empty());
        assert!(s.active_styles().is_none());

        let mut custom = notecraft_model::StyleSet::onenote();
        custom.heading1.size = 24.0;
        let presets = vec![notecraft_model::StylePreset { id: "user_preset_1".into(), name: "Study".into(), builtin: false, styles: custom.clone() }];
        s.set_style_presets(&presets).expect("save presets");
        s.set_active_styles(Some("user_preset_1"), &custom).expect("save active");

        assert_eq!(s.style_presets(), presets);
        let (preset_id, loaded) = s.active_styles().expect("active styles");
        assert_eq!(preset_id.as_deref(), Some("user_preset_1"));
        assert_eq!(loaded, custom);
    }

    #[test]
    fn a_write_after_an_unreadable_settings_file_keeps_every_saved_setting() {
        let t = TempDir::new("settings-unreadable-write");
        let path = t.path().join("settings.toml");
        let original = b"custom_tags = \"kept\"\ntheme_mode = \"dark\"\n\xff";
        std::fs::write(&path, original).expect("write invalid UTF-8");
        let s = Settings::at(&path);
        assert!(s.set("theme_mode", "light").is_err(), "set must not erase the other keys");
        assert!(s.set_default_format(PageFormat::Cmgfm).is_err(), "set_default_format must not erase the other keys");
        assert_eq!(std::fs::read(&path).expect("read original bytes"), original);
    }

    #[test]
    fn a_batch_update_writes_every_key_or_none() {
        let t = TempDir::new("settings-batch");
        let path = t.path().join("new").join("settings.toml");
        let s = Settings::at(&path);
        s.update_settings_atomically([("centre_page", "true".to_string()), ("body_size", "12".to_string())]).expect("create settings in one batch");
        assert_eq!(s.get("centre_page").as_deref(), Some("true"));
        assert_eq!(s.get("body_size").as_deref(), Some("12"));

        let original = b"centre_page = \"true\"\n\xff";
        std::fs::write(&path, original).expect("write invalid UTF-8");
        assert!(s.update_settings_atomically([("centre_page", "false".to_string()), ("body_size", "14".to_string())]).is_err());
        assert_eq!(std::fs::read(&path).expect("read original bytes"), original, "no key of the batch was applied");
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_or_hard_linked_settings_file_fails_instead_of_being_replaced() {
        use std::os::unix::fs::PermissionsExt as _;
        let t = TempDir::new("settings-read-only-write");
        let path = t.path().join("settings.toml");
        let original = b"theme_mode = \"dark\"\n";
        std::fs::write(&path, original).expect("write settings");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o400)).expect("make read-only");
        let s = Settings::at(&path);
        assert!(s.set("theme_mode", "light").is_err());
        assert_eq!(std::fs::read(&path).expect("read unchanged settings"), original);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("make writable again");

        let linked = t.path().join("linked.toml");
        std::fs::hard_link(&path, &linked).expect("make a hard link");
        assert!(s.set("theme_mode", "light").is_err(), "replacing one name would leave the other stale");
        assert_eq!(std::fs::read(&path).expect("read unchanged settings"), original);
        assert_eq!(std::fs::read(&linked).expect("read unchanged link"), original);
    }

    /// Two writers in one process already take turns without the lock on the file.
    #[test]
    fn a_write_waits_for_another_process_that_holds_the_lock() {
        let t = TempDir::new("settings-held");
        let path = t.path().join("settings.toml");
        let held = std::fs::File::create(t.path().join("settings.toml.lock")).expect("lock file");
        held.lock().expect("hold the lock");
        let (settings, (done, saved)) = (Settings::at(&path), std::sync::mpsc::channel());
        let writer = std::thread::spawn(move || {
            settings.set("theme", "dark").expect("save setting");
            done.send(()).expect("say so");
        });
        assert!(saved.recv_timeout(std::time::Duration::from_millis(200)).is_err(), "written while another process was writing");
        held.unlock().expect("let go");
        saved.recv_timeout(std::time::Duration::from_secs(30)).expect("written once the lock is free");
        writer.join().expect("writer thread");
        assert_eq!(Settings::at(&path).get("theme").as_deref(), Some("dark"));
    }

    #[test]
    fn two_writers_at_once_keep_each_others_keys() {
        let t = TempDir::new("settings-two-writers");
        let path = t.path().join("settings.toml");
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let writers: Vec<_> = ["first", "second"]
            .into_iter()
            .map(|name| {
                let settings = Settings::at(&path);
                let barrier = std::sync::Arc::clone(&barrier);
                std::thread::spawn(move || {
                    barrier.wait();
                    for round in 0..10 {
                        settings.set(&format!("{name}_{round}"), "saved").expect("save setting");
                    }
                })
            })
            .collect();
        for writer in writers {
            writer.join().expect("writer thread");
        }
        let s = Settings::at(&path);
        for name in ["first", "second"] {
            for round in 0..10 {
                assert_eq!(s.get(&format!("{name}_{round}")).as_deref(), Some("saved"), "{name}_{round} was lost");
            }
        }
    }
}
