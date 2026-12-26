//! Cloud storage folders (issue #730): where the desktop apps of OneDrive, Google Drive,
//! Dropbox, kDrive (Infomaniak), Nextcloud, ownCloud, pCloud and iCloud Drive keep the files
//! they sync.
//!
//! NoteCraft does not talk to any cloud service. A notebook is a plain folder, so a notebook
//! kept inside one of these folders is stored in that cloud, synced by the provider's own app,
//! and can be opened from every device that has the same folder. This module only finds the
//! folders, so the window can offer "Open from Google Drive" or "New notebook in Dropbox"
//! without the person having to know where the provider put its folder.
//!
//! Detection is a pure function of an [`Env`]: the platform, the home folder, a few
//! environment variables and the drive roots. [`Env::current`] reads them from this machine;
//! tests build an `Env` over a real temporary folder laid out the way each app lays it out.
//! Only folders that exist are reported. Nothing is created, and nothing is written.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A cloud storage service whose desktop app keeps a local folder in step with the cloud.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Provider {
    OneDrive,
    GoogleDrive,
    Dropbox,
    KDrive,
    Nextcloud,
    OwnCloud,
    PCloud,
    ICloudDrive,
}

impl Provider {
    /// Every provider, in the order the window lists them.
    pub const ALL: [Provider; 8] = [
        Provider::OneDrive,
        Provider::GoogleDrive,
        Provider::Dropbox,
        Provider::KDrive,
        Provider::Nextcloud,
        Provider::OwnCloud,
        Provider::PCloud,
        Provider::ICloudDrive,
    ];

    /// The stable id used by commands and settings.
    pub fn id(self) -> &'static str {
        match self {
            Provider::OneDrive => "onedrive",
            Provider::GoogleDrive => "google-drive",
            Provider::Dropbox => "dropbox",
            Provider::KDrive => "kdrive",
            Provider::Nextcloud => "nextcloud",
            Provider::OwnCloud => "owncloud",
            Provider::PCloud => "pcloud",
            Provider::ICloudDrive => "icloud-drive",
        }
    }

    /// The product's own name. Product names are not translated.
    pub fn name(self) -> &'static str {
        match self {
            Provider::OneDrive => "OneDrive",
            Provider::GoogleDrive => "Google Drive",
            Provider::Dropbox => "Dropbox",
            Provider::KDrive => "kDrive",
            Provider::Nextcloud => "Nextcloud",
            Provider::OwnCloud => "ownCloud",
            Provider::PCloud => "pCloud",
            Provider::ICloudDrive => "iCloud Drive",
        }
    }

    pub fn parse(id: &str) -> Option<Provider> {
        Provider::ALL.into_iter().find(|p| p.id() == id.trim())
    }
}

/// The operating system whose folder layout is looked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Windows,
    MacOs,
    Linux,
    /// Android, iOS and the web: no provider keeps a plain folder there that this module can find.
    Other,
}

impl Platform {
    pub fn current() -> Platform {
        if cfg!(target_os = "windows") {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else if cfg!(all(target_os = "linux", not(target_os = "android"))) {
            Platform::Linux
        } else {
            Platform::Other
        }
    }
}

/// What detection looks at. Built from this machine by [`Env::current`], or by hand in tests.
#[derive(Clone, Debug)]
pub struct Env {
    pub platform: Platform,
    /// The user's home folder (`USERPROFILE` on Windows, `HOME` elsewhere).
    pub home: PathBuf,
    /// The environment variables that matter: `OneDrive`, `OneDriveConsumer`,
    /// `OneDriveCommercial`, `APPDATA`, `LOCALAPPDATA` and `XDG_CONFIG_HOME`.
    pub vars: BTreeMap<String, String>,
    /// Drive roots to look on for the virtual drives of Google Drive and pCloud (Windows only),
    /// such as `G:\`.
    pub drives: Vec<PathBuf>,
}

const VARS: [&str; 6] = ["OneDrive", "OneDriveConsumer", "OneDriveCommercial", "APPDATA", "LOCALAPPDATA", "XDG_CONFIG_HOME"];

impl Env {
    /// This machine's platform, home folder, variables and drives.
    pub fn current() -> Env {
        let platform = Platform::current();
        let home_var = if platform == Platform::Windows { "USERPROFILE" } else { "HOME" };
        let home = std::env::var_os(home_var).or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_default();
        let vars = VARS.iter().filter_map(|k| std::env::var(k).ok().filter(|v| !v.trim().is_empty()).map(|v| ((*k).to_string(), v))).collect();
        let drives = if platform == Platform::Windows { ('D'..='Z').map(|d| PathBuf::from(format!("{d}:\\"))).collect() } else { Vec::new() };
        Env { platform, home, vars, drives }
    }

    fn var(&self, key: &str) -> Option<PathBuf> {
        self.vars.get(key).map(|v| v.trim()).filter(|v| !v.is_empty()).map(PathBuf::from)
    }

    /// `%APPDATA%`, or the usual place under the home folder when it is not set.
    fn appdata(&self) -> PathBuf {
        self.var("APPDATA").unwrap_or_else(|| self.home.join("AppData").join("Roaming"))
    }

    fn local_appdata(&self) -> PathBuf {
        self.var("LOCALAPPDATA").unwrap_or_else(|| self.home.join("AppData").join("Local"))
    }

    fn xdg_config(&self) -> PathBuf {
        self.var("XDG_CONFIG_HOME").unwrap_or_else(|| self.home.join(".config"))
    }

    /// macOS File Provider folders: `~/Library/CloudStorage/<prefix>*`.
    fn cloud_storage(&self, prefix: &str) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(self.home.join("Library").join("CloudStorage"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
            .map(|e| e.path())
            .collect();
        found.sort();
        found
    }
}

/// One cloud folder found on this machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudFolder {
    pub provider: Provider,
    /// What tells two folders of one provider apart: the account folder's own name, such as
    /// `OneDrive - Contoso` or `GoogleDrive-name@example.com`.
    pub label: String,
    pub path: PathBuf,
    /// The folder's real path, with links followed, as found when it was detected: a notebook
    /// opened from a linked cloud folder is known by this path. `None` when it could not be read.
    pub real: Option<PathBuf>,
}

/// Every cloud folder that exists on this machine, in [`Provider::ALL`] order, each once.
pub fn detect(env: &Env) -> Vec<CloudFolder> {
    let mut out: Vec<CloudFolder> = Vec::new();
    for provider in Provider::ALL {
        for path in candidates(provider, env) {
            if !path.is_dir() {
                continue;
            }
            let real = std::fs::canonicalize(&path).ok();
            if out.iter().any(|f| f.path == path || (real.is_some() && f.real == real)) {
                continue;
            }
            let label =
                path.file_name().map(|n| n.to_string_lossy().into_owned()).filter(|n| !n.is_empty()).unwrap_or_else(|| path.display().to_string());
            let label = match provider {
                // `My Drive` says nothing; the account folder above it names the account. So
                // does Insync's, above its `Google Drive`.
                Provider::GoogleDrive
                    if label == "My Drive" || path.parent().and_then(Path::parent).and_then(Path::file_name).is_some_and(|n| n == "Insync") =>
                {
                    match path.parent() {
                        Some(parent) => parent.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| parent.display().to_string()),
                        None => label,
                    }
                }
                _ => label,
            };
            out.push(CloudFolder { provider, label, path, real });
        }
    }
    // Two folders of one provider with the same name (a second account kept elsewhere) would
    // be two buttons that read the same: they go by their whole path instead.
    let shared: Vec<bool> = out.iter().map(|f| out.iter().filter(|g| g.provider == f.provider && g.label == f.label).count() > 1).collect();
    for (folder, shared) in out.iter_mut().zip(shared) {
        if shared {
            folder.label = folder.path.display().to_string();
        }
    }
    out
}

/// The cloud folder of this machine that a path is inside, if any: a notebook kept in Dropbox
/// says so in File > Info.
pub fn containing<'a>(folders: &'a [CloudFolder], path: &Path) -> Option<&'a CloudFolder> {
    let path = comparable(path);
    let inside = |folder: &Path| {
        let folder = comparable(folder);
        (path == folder || path.strip_prefix(&folder).is_some_and(|rest| rest.starts_with('/'))).then(|| folder.matches('/').count())
    };
    // As written or by its real path (a linked folder); the deepest folder holding it wins.
    folders
        .iter()
        .filter_map(|f| inside(&f.path).max(f.real.as_deref().and_then(inside)).map(|depth| (f, depth)))
        .max_by_key(|(_, depth)| *depth)
        .map(|(f, _)| f)
}

/// A path as text that two spellings of one folder share, without touching the disk (File >
/// Info draws every frame). The engine opens notebooks by their canonical path, which Windows
/// writes as `\\?\C:\...` or `\\?\UNC\server\...`, while the cloud folders come from variables
/// and config files as `C:\...`; and Windows paths ignore letter case.
fn comparable(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = if let Some(rest) = text.strip_prefix("//?/UNC/") {
        format!("//{rest}")
    } else if let Some(rest) = text.strip_prefix("//?/") {
        rest.to_string()
    } else {
        text
    };
    let text = text.trim_end_matches('/').to_string();
    let windows = text.starts_with("//") || text.as_bytes().get(1) == Some(&b':');
    if windows { text.to_lowercase() } else { text }
}

/// Where each provider's app keeps its folder, most specific first. Paths may not exist.
fn candidates(provider: Provider, env: &Env) -> Vec<PathBuf> {
    let home = &env.home;
    let mut c = Vec::new();
    match (provider, env.platform) {
        (_, Platform::Other) => {}
        // The OneDrive app sets these variables for the personal and the work or school account.
        (Provider::OneDrive, Platform::Windows) => {
            c.extend(["OneDriveConsumer", "OneDriveCommercial", "OneDrive"].iter().filter_map(|k| env.var(k)));
            c.push(home.join("OneDrive"));
        }
        (Provider::OneDrive, Platform::MacOs) => {
            c.extend(env.cloud_storage("OneDrive"));
            c.push(home.join("OneDrive"));
        }
        // The open source `onedrive` client (abraunegg) names its folder in its config file.
        (Provider::OneDrive, Platform::Linux) => {
            c.extend(config_value(&env.xdg_config().join("onedrive").join("config"), "sync_dir").map(|p| expand_home(&p, home)));
            c.push(home.join("OneDrive"));
        }
        // Google Drive for desktop streams to a virtual drive (G: by default) with `My Drive` in
        // it, or mirrors into `My Drive` in the home folder. The old Backup and Sync used
        // `Google Drive`.
        (Provider::GoogleDrive, Platform::Windows) => {
            c.extend(env.drives.iter().map(|d| d.join("My Drive")));
            c.push(home.join("My Drive"));
            c.push(home.join("Google Drive"));
        }
        (Provider::GoogleDrive, Platform::MacOs) => {
            c.extend(env.cloud_storage("GoogleDrive").into_iter().map(|d| d.join("My Drive")));
            c.push(home.join("My Drive"));
            c.push(home.join("Google Drive"));
        }
        // No official client on Linux. Insync keeps each account in `~/Insync/<account>`;
        // `Google Drive` is the usual name for an rclone folder.
        (Provider::GoogleDrive, Platform::Linux) => {
            let mut accounts: Vec<PathBuf> = std::fs::read_dir(home.join("Insync")).into_iter().flatten().flatten().map(|e| e.path()).collect();
            accounts.sort();
            for account in accounts {
                c.push(account.join("Google Drive"));
                c.push(account.join("My Drive"));
            }
            c.push(home.join("GoogleDrive"));
            c.push(home.join("Google Drive"));
        }
        // Dropbox records its folders in info.json.
        (Provider::Dropbox, platform) => {
            let infos = match platform {
                Platform::Windows => vec![env.appdata().join("Dropbox").join("info.json"), env.local_appdata().join("Dropbox").join("info.json")],
                _ => vec![home.join(".dropbox").join("info.json")],
            };
            for info in infos {
                c.extend(dropbox_paths(&info));
            }
            if platform == Platform::MacOs {
                c.extend(env.cloud_storage("Dropbox"));
            }
            c.push(home.join("Dropbox"));
        }
        // kDrive's app (Infomaniak) keeps its folder in the home folder by default.
        (Provider::KDrive, platform) => {
            if platform == Platform::MacOs {
                c.extend(env.cloud_storage("kDrive"));
            }
            c.push(home.join("kDrive"));
        }
        // The Nextcloud and ownCloud apps list every synced folder in their .cfg file.
        (Provider::Nextcloud | Provider::OwnCloud, platform) => {
            let (dir, file, default) =
                if provider == Provider::Nextcloud { ("Nextcloud", "nextcloud.cfg", "Nextcloud") } else { ("ownCloud", "owncloud.cfg", "ownCloud") };
            let configs = match platform {
                Platform::Windows => vec![env.appdata().join(dir).join(file), env.local_appdata().join(dir).join(file)],
                Platform::MacOs => vec![home.join("Library").join("Preferences").join(dir).join(file)],
                _ => vec![env.xdg_config().join(dir).join(file)],
            };
            for cfg in configs {
                c.extend(qt_cfg_local_paths(&cfg));
            }
            if platform == Platform::MacOs {
                c.extend(env.cloud_storage(dir));
            }
            c.push(home.join(default));
        }
        // pCloud Drive is a virtual drive, `P:` unless changed. Other things use that letter
        // too, such as a network share, so it counts only where pCloud keeps its own folder.
        (Provider::PCloud, Platform::Windows) => {
            let installed = env.local_appdata().join("pCloud").is_dir();
            c.extend(env.drives.iter().filter(|d| installed && d.to_string_lossy().starts_with("P:")).cloned());
        }
        (Provider::PCloud, Platform::MacOs) => c.push(home.join("pCloud Drive")),
        (Provider::PCloud, Platform::Linux) => c.push(home.join("pCloudDrive")),
        (Provider::ICloudDrive, Platform::MacOs) => c.push(home.join("Library").join("Mobile Documents").join("com~apple~CloudDocs")),
        (Provider::ICloudDrive, Platform::Windows) => c.push(home.join("iCloudDrive")),
        (Provider::ICloudDrive, Platform::Linux) => {}
    }
    c
}

/// `personal.path` and `business.path` from Dropbox's info.json.
fn dropbox_paths(info: &Path) -> Vec<PathBuf> {
    let Ok(text) = std::fs::read_to_string(info) else { return Vec::new() };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else { return Vec::new() };
    ["personal", "business"].iter().filter_map(|k| json.get(k)?.get("path")?.as_str()).filter(|p| !p.trim().is_empty()).map(PathBuf::from).collect()
}

/// Every `...\localPath=` value in a Qt settings file, as the Nextcloud and ownCloud apps write
/// them (`0\Folders\1\localPath=/home/me/Nextcloud/`).
fn qt_cfg_local_paths(cfg: &Path) -> Vec<PathBuf> {
    let Ok(text) = std::fs::read_to_string(cfg) else { return Vec::new() };
    text.lines()
        .filter_map(|line| {
            let (key, value) = line.split_once('=')?;
            let value = value.trim().trim_matches('"');
            (key.trim().ends_with("\\localPath") && !value.is_empty()).then(|| PathBuf::from(value))
        })
        .collect()
}

/// A `key = "value"` line from a plain config file, as the Linux `onedrive` client writes it.
fn config_value(file: &Path, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(file).ok()?;
    text.lines().filter(|l| !l.trim_start().starts_with('#')).find_map(|line| {
        let (k, v) = line.split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches('"').to_string()).filter(|v| !v.is_empty())
    })
}

fn expand_home(path: &str, home: &Path) -> PathBuf {
    match path.strip_prefix("~/").or_else(|| path.strip_prefix("$HOME/")) {
        Some(rest) => home.join(rest),
        None if path == "~" => home.to_path_buf(),
        None => PathBuf::from(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;
    use std::fs;

    fn env(platform: Platform, home: &Path) -> Env {
        Env { platform, home: home.to_path_buf(), vars: BTreeMap::new(), drives: Vec::new() }
    }

    fn mkdir(path: &Path) -> PathBuf {
        fs::create_dir_all(path).expect("folder");
        path.to_path_buf()
    }

    fn found(env: &Env) -> Vec<(Provider, PathBuf)> {
        detect(env).into_iter().map(|f| (f.provider, f.path)).collect()
    }

    #[test]
    fn nothing_is_found_in_an_empty_home() {
        let temp = TempDir::new("cloud-empty");
        for platform in [Platform::Windows, Platform::MacOs, Platform::Linux, Platform::Other] {
            assert!(detect(&env(platform, temp.path())).is_empty(), "{platform:?}");
        }
    }

    #[test]
    fn default_folders_in_the_home_folder_are_found_on_linux() {
        let temp = TempDir::new("cloud-linux-defaults");
        let home = temp.path();
        let names = ["OneDrive", "Dropbox", "kDrive", "Nextcloud", "ownCloud", "Google Drive"];
        for n in names {
            mkdir(&home.join(n));
        }
        let got = found(&env(Platform::Linux, home));
        assert_eq!(
            got,
            vec![
                (Provider::OneDrive, home.join("OneDrive")),
                (Provider::GoogleDrive, home.join("Google Drive")),
                (Provider::Dropbox, home.join("Dropbox")),
                (Provider::KDrive, home.join("kDrive")),
                (Provider::Nextcloud, home.join("Nextcloud")),
                (Provider::OwnCloud, home.join("ownCloud")),
            ]
        );
    }

    /// Issue #1223: pCloud Drive is the `P:` drive on Windows and a folder in the home folder
    /// on macOS and Linux.
    #[test]
    fn pcloud_drive_is_found_where_its_app_mounts_it() {
        let temp = TempDir::new("cloud-pcloud");
        let home = temp.path();
        let mut windows = env(Platform::Windows, home);
        windows.drives = vec![PathBuf::from(r"G:\"), PathBuf::from(r"P:\")];
        // Without pCloud on this computer, `P:` is something else.
        assert!(candidates(Provider::PCloud, &windows).is_empty());
        mkdir(&home.join("AppData").join("Local").join("pCloud"));
        assert_eq!(candidates(Provider::PCloud, &windows), vec![PathBuf::from(r"P:\")]);

        let mac = mkdir(&home.join("pCloud Drive"));
        assert_eq!(found(&env(Platform::MacOs, home)), vec![(Provider::PCloud, mac)]);
        let linux = mkdir(&home.join("pCloudDrive"));
        assert_eq!(found(&env(Platform::Linux, home)), vec![(Provider::PCloud, linux)]);
    }

    #[test]
    fn other_platforms_find_nothing_even_with_folders() {
        let temp = TempDir::new("cloud-other");
        mkdir(&temp.path().join("Dropbox"));
        assert!(detect(&env(Platform::Other, temp.path())).is_empty());
    }

    #[test]
    fn windows_onedrive_comes_from_its_variables_and_google_drive_from_its_drive() {
        let temp = TempDir::new("cloud-windows");
        let home = mkdir(&temp.path().join("home"));
        let personal = mkdir(&temp.path().join("OneDrive"));
        let work = mkdir(&temp.path().join("OneDrive - Contoso"));
        let drive = mkdir(&temp.path().join("G"));
        let my_drive = mkdir(&drive.join("My Drive"));
        let mut e = env(Platform::Windows, &home);
        e.vars.insert("OneDriveConsumer".into(), personal.display().to_string());
        e.vars.insert("OneDriveCommercial".into(), work.display().to_string());
        // The app sets `OneDrive` to one of the two as well; it is listed once.
        e.vars.insert("OneDrive".into(), personal.display().to_string());
        e.drives = vec![temp.path().join("F"), drive];
        let folders = detect(&e);
        assert_eq!(
            folders.iter().map(|f| (f.provider, f.path.clone())).collect::<Vec<_>>(),
            vec![(Provider::OneDrive, personal), (Provider::OneDrive, work), (Provider::GoogleDrive, my_drive)]
        );
        assert_eq!(folders[1].label, "OneDrive - Contoso");
        assert_eq!(folders[2].label, "G", "My Drive is named after its drive");
    }

    #[test]
    fn dropbox_folders_come_from_info_json() {
        let temp = TempDir::new("cloud-dropbox");
        let home = mkdir(&temp.path().join("home"));
        let personal = mkdir(&temp.path().join("Dropbox (Personal)"));
        let business = mkdir(&temp.path().join("Dropbox (Contoso)"));
        let appdata = mkdir(&temp.path().join("Roaming"));
        let info = serde_json::json!({
            "personal": {"path": personal.display().to_string(), "host": 1, "is_team": false},
            "business": {"path": business.display().to_string(), "host": 2, "is_team": true},
        });
        mkdir(&appdata.join("Dropbox"));
        fs::write(appdata.join("Dropbox").join("info.json"), info.to_string()).expect("info.json");
        mkdir(&home.join(".dropbox"));
        fs::write(home.join(".dropbox").join("info.json"), info.to_string()).expect("info.json");

        let mut win = env(Platform::Windows, &home);
        win.vars.insert("APPDATA".into(), appdata.display().to_string());
        let want = vec![(Provider::Dropbox, personal.clone()), (Provider::Dropbox, business.clone())];
        assert_eq!(found(&win), want);
        assert_eq!(found(&env(Platform::Linux, &home)), want);
        assert_eq!(found(&env(Platform::MacOs, &home)), want);
    }

    #[test]
    fn a_broken_info_json_falls_back_to_the_default_folder() {
        let temp = TempDir::new("cloud-dropbox-broken");
        let home = temp.path();
        mkdir(&home.join(".dropbox"));
        fs::write(home.join(".dropbox").join("info.json"), "{not json").expect("info.json");
        let dropbox = mkdir(&home.join("Dropbox"));
        assert_eq!(found(&env(Platform::Linux, home)), vec![(Provider::Dropbox, dropbox)]);
    }

    #[test]
    fn nextcloud_and_owncloud_folders_come_from_their_cfg_files() {
        let temp = TempDir::new("cloud-nextcloud");
        let home = mkdir(&temp.path().join("home"));
        let docs = mkdir(&temp.path().join("cloud docs"));
        let photos = mkdir(&temp.path().join("cloud photos"));
        let own = mkdir(&temp.path().join("work cloud"));
        let config = mkdir(&home.join(".config").join("Nextcloud"));
        fs::write(
            config.join("nextcloud.cfg"),
            format!(
                "[General]\nclientVersion=3.14.0\n\n[Accounts]\n0\\Folders\\1\\localPath={}/\n0\\Folders\\1\\targetPath=/\n0\\FoldersWithPlaceholders\\2\\localPath={}/\n0\\url=https://cloud.example.org\n",
                docs.display(),
                photos.display()
            ),
        )
        .expect("nextcloud.cfg");
        let config = mkdir(&home.join(".config").join("ownCloud"));
        fs::write(config.join("owncloud.cfg"), format!("[Accounts]\n0\\Folders\\1\\localPath={}\n", own.display())).expect("owncloud.cfg");
        let got = detect(&env(Platform::Linux, &home));
        let paths: Vec<_> = got.iter().map(|f| (f.provider, f.path.components().collect::<PathBuf>())).collect();
        assert_eq!(paths, vec![(Provider::Nextcloud, docs), (Provider::Nextcloud, photos), (Provider::OwnCloud, own)]);
    }

    #[test]
    fn linux_onedrive_client_names_its_folder_in_its_config() {
        let temp = TempDir::new("cloud-onedrive-linux");
        let home = temp.path();
        let synced = mkdir(&home.join("Cloud").join("OneDrive Personal"));
        let config = mkdir(&home.join(".config").join("onedrive"));
        fs::write(config.join("config"), "# sync_dir = \"~/Elsewhere\"\nsync_dir = \"~/Cloud/OneDrive Personal\"\nmonitor_interval = \"300\"\n")
            .expect("config");
        assert_eq!(found(&env(Platform::Linux, home)), vec![(Provider::OneDrive, synced)]);
    }

    #[test]
    fn macos_cloud_storage_folders_are_found_with_their_account_names() {
        let temp = TempDir::new("cloud-macos");
        let home = temp.path();
        let storage = home.join("Library").join("CloudStorage");
        let onedrive = mkdir(&storage.join("OneDrive-Personal"));
        let google = mkdir(&storage.join("GoogleDrive-someone@example.com").join("My Drive"));
        let dropbox = mkdir(&storage.join("Dropbox"));
        let icloud = mkdir(&home.join("Library").join("Mobile Documents").join("com~apple~CloudDocs"));
        let folders = detect(&env(Platform::MacOs, home));
        assert_eq!(
            folders.iter().map(|f| (f.provider, f.path.clone())).collect::<Vec<_>>(),
            vec![(Provider::OneDrive, onedrive), (Provider::GoogleDrive, google), (Provider::Dropbox, dropbox), (Provider::ICloudDrive, icloud)]
        );
        assert_eq!(folders[1].label, "GoogleDrive-someone@example.com");
    }

    #[test]
    fn a_path_is_placed_in_the_deepest_cloud_folder_holding_it() {
        let outer = CloudFolder { provider: Provider::Nextcloud, label: "Nextcloud".into(), path: PathBuf::from("/c"), real: None };
        let inner = CloudFolder { provider: Provider::Dropbox, label: "Dropbox".into(), path: PathBuf::from("/c/Dropbox"), real: None };
        let folders = [outer, inner];
        assert_eq!(containing(&folders, Path::new("/c/Dropbox/Notes")).map(|f| f.provider), Some(Provider::Dropbox));
        assert_eq!(containing(&folders, Path::new("/c/Notes")).map(|f| f.provider), Some(Provider::Nextcloud));
        assert_eq!(containing(&folders, Path::new("/elsewhere")), None);
    }

    /// A cloud folder reached through a link (`~/Dropbox` pointing at `/data/Dropbox`) holds a
    /// notebook the engine knows by its real path; the folder's real path places it.
    #[test]
    fn a_notebook_under_a_linked_cloud_folder_is_placed_by_the_real_path() {
        let dropbox = CloudFolder {
            provider: Provider::Dropbox,
            label: "Dropbox".into(),
            path: PathBuf::from("/home/me/Dropbox"),
            real: Some(PathBuf::from("/data/Dropbox")),
        };
        let folders = [dropbox];
        assert_eq!(containing(&folders, Path::new("/data/Dropbox/Notes")).map(|f| f.provider), Some(Provider::Dropbox));
        assert_eq!(containing(&folders, Path::new("/home/me/Dropbox/Notes")).map(|f| f.provider), Some(Provider::Dropbox));
        assert_eq!(containing(&folders, Path::new("/data/Other")), None);
    }

    /// Detection records each folder's real path, so the window need not ask the disk again.
    #[test]
    fn detection_records_the_real_path_of_each_folder() {
        let temp = TempDir::new("cloud-real");
        let home = temp.path();
        let dropbox = mkdir(&home.join("Dropbox"));
        let found = detect(&env(Platform::Linux, home));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].real.as_deref(), Some(fs::canonicalize(&dropbox).expect("canonical").as_path()));
    }

    /// A notebook opened by the engine has a canonical path, which Windows writes as `\\?\C:\...`;
    /// it is still in the OneDrive folder its variable names as `C:\...`, whatever the letter case.
    #[test]
    fn a_canonical_windows_path_is_placed_in_its_cloud_folder() {
        let onedrive =
            CloudFolder { provider: Provider::OneDrive, label: "OneDrive".into(), path: PathBuf::from(r"C:\Users\me\OneDrive"), real: None };
        let share = CloudFolder { provider: Provider::Nextcloud, label: "Team".into(), path: PathBuf::from(r"\\server\team"), real: None };
        let folders = [onedrive, share];
        let placed = |p: &str| containing(&folders, Path::new(p)).map(|f| f.provider);
        assert_eq!(placed(r"\\?\C:\Users\me\OneDrive\Notes"), Some(Provider::OneDrive));
        assert_eq!(placed(r"\\?\c:\users\ME\onedrive\Notes"), Some(Provider::OneDrive));
        assert_eq!(placed(r"C:\Users\me\OneDrive"), Some(Provider::OneDrive));
        assert_eq!(placed(r"\\?\UNC\server\team\Notes"), Some(Provider::Nextcloud));
        assert_eq!(placed(r"\\?\C:\Users\me\OneDriveOld\Notes"), None);
        assert_eq!(placed(r"\\?\D:\Users\me\OneDrive\Notes"), None);
    }

    /// Insync, the usual Google Drive app on Linux, keeps each account under `~/Insync/<account>`.
    #[test]
    fn insync_google_drive_folders_are_found_on_linux() {
        let temp = TempDir::new("cloud-insync");
        let home = temp.path();
        let mine = mkdir(&home.join("Insync").join("me@example.com").join("Google Drive"));
        let work = mkdir(&home.join("Insync").join("work@example.com").join("My Drive"));
        let folders = detect(&env(Platform::Linux, home));
        let got: Vec<(Provider, PathBuf, String)> = folders.into_iter().map(|f| (f.provider, f.path, f.label)).collect();
        assert_eq!(
            got,
            vec![(Provider::GoogleDrive, mine, "me@example.com".to_string()), (Provider::GoogleDrive, work, "work@example.com".to_string()),]
        );
    }

    /// Two OneDrive folders both named `OneDrive` (the variable names one, the home folder has
    /// another) are told apart by their paths; a provider's only folder keeps its short name.
    #[test]
    fn folders_of_one_provider_with_the_same_name_go_by_their_paths() {
        let temp = TempDir::new("cloud-same-name");
        let home = mkdir(&temp.path().join("home"));
        let own = mkdir(&home.join("OneDrive"));
        let other = mkdir(&temp.path().join("elsewhere").join("OneDrive"));
        mkdir(&home.join("Dropbox"));
        let mut e = env(Platform::Windows, &home);
        e.vars.insert("OneDrive".into(), other.display().to_string());
        let labels: Vec<(Provider, String)> = detect(&e).into_iter().map(|f| (f.provider, f.label)).collect();
        assert_eq!(
            labels,
            vec![
                (Provider::OneDrive, other.display().to_string()),
                (Provider::OneDrive, own.display().to_string()),
                (Provider::Dropbox, "Dropbox".to_string()),
            ]
        );
    }

    #[test]
    fn provider_ids_round_trip() {
        for p in Provider::ALL {
            assert_eq!(Provider::parse(p.id()), Some(p));
        }
        assert_eq!(Provider::parse("box"), None);
    }
}
