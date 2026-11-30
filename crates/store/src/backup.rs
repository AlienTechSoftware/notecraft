//! Versioned local backups of whole notebooks (issue #552), as OneNote's File > Info > Open
//! Backups keeps them.
//!
//! A backup is a copy of one notebook folder, with its pages in whichever format each is in,
//! their files, ink and saved versions, and the notebook's recycle bin. Backups go into a
//! folder the person chooses, one folder per notebook, one folder per backup:
//!
//! ```text
//! <backup folder>/<notebook folder>-<first 8 of its id>/<when>-<id>/
//!     backup.toml       what was copied, from where and when
//!     notebook/         the copy of the notebook folder
//! ```
//!
//! A backup is written into a hidden `.partial-*` folder first and renamed into place once it is
//! whole, so a backup cut short is never listed and never pruned in place of a good one. Nothing
//! here writes into a notebook except [`restore_copy`] and [`restore_notebook`], and both make a
//! copy with ids of its own beside what is there: a backup never overwrites the current notes.

use crate::error::{Result, StoreError};
use crate::settings::Settings;
use crate::tree;
use notecraft_model::{NodeKind, id::new_id, kv, time};
use std::fs;
use std::path::{Component, Path, PathBuf};

/// The settings keys. `backup_folder` empty or missing means no folder was chosen yet.
pub const FOLDER_KEY: &str = "backup_folder";
pub const AUTOMATIC_KEY: &str = "backup_automatic";
pub const EVERY_HOURS_KEY: &str = "backup_every_hours";
pub const KEEP_KEY: &str = "backup_keep";

/// How often an automatic backup is made when nothing was chosen: once a day.
pub const DEFAULT_EVERY_HOURS: u32 = 24;
/// How many backups of each notebook are kept when nothing was chosen.
pub const DEFAULT_KEEP: usize = 10;
/// The longest interval and the most backups that can be asked for.
pub const MAX_EVERY_HOURS: u32 = 24 * 30;
pub const MAX_KEEP: usize = 365;

const MANIFEST: &str = "backup.toml";
const CONTENT: &str = "notebook";
const PARTIAL: &str = ".partial-";

/// The backup choices kept in the settings file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    /// Where backups go. `None` until the person chooses a folder: nothing is backed up
    /// automatically without one.
    pub folder: Option<PathBuf>,
    /// Back up on a schedule, every `every_hours` hours.
    pub automatic: bool,
    pub every_hours: u32,
    /// How many backups of each notebook to keep. The oldest go first.
    pub keep: usize,
}

impl Default for Config {
    fn default() -> Self {
        Config { folder: None, automatic: false, every_hours: DEFAULT_EVERY_HOURS, keep: DEFAULT_KEEP }
    }
}

impl Config {
    /// The saved choices, with the defaults for any not saved or not readable.
    pub fn read(settings: &Settings) -> Config {
        let folder = settings.get(FOLDER_KEY).map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).map(PathBuf::from);
        let automatic = settings.get(AUTOMATIC_KEY).is_some_and(|v| v.trim() == "true");
        let every_hours =
            settings.get(EVERY_HOURS_KEY).and_then(|v| v.trim().parse::<u32>().ok()).map_or(DEFAULT_EVERY_HOURS, |h| h.clamp(1, MAX_EVERY_HOURS));
        let keep = settings.get(KEEP_KEY).and_then(|v| v.trim().parse::<usize>().ok()).map_or(DEFAULT_KEEP, |k| k.clamp(1, MAX_KEEP));
        Config { folder, automatic, every_hours, keep }
    }

    /// Saves every choice. The interval and the count are kept within their limits.
    pub fn save(&self, settings: &Settings) -> Result<()> {
        settings.set(FOLDER_KEY, &self.folder.as_deref().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default())?;
        settings.set(AUTOMATIC_KEY, if self.automatic { "true" } else { "false" })?;
        settings.set(EVERY_HOURS_KEY, &self.every_hours.clamp(1, MAX_EVERY_HOURS).to_string())?;
        settings.set(KEEP_KEY, &self.keep.clamp(1, MAX_KEEP).to_string())
    }

    /// Whether an automatic backup can run: it is turned on and has a folder.
    pub fn scheduled(&self) -> Option<&Path> {
        if self.automatic { self.folder.as_deref() } else { None }
    }
}

/// One backup of one notebook.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    /// The backup's own folder.
    pub path: PathBuf,
    /// The copy of the notebook inside it, which can be read like any notebook.
    pub notebook: PathBuf,
    /// The notebook's title and id when it was backed up.
    pub title: String,
    pub notebook_id: String,
    /// Where the notebook was, as it was written then. Only for showing.
    pub source: String,
    /// When, in UTC (`2026-11-30T16:25:03Z`).
    pub created: String,
    pub pages: usize,
    pub bytes: u64,
}

impl Snapshot {
    /// The notebook as it was, read from the backup.
    pub fn tree(&self) -> Option<tree::Node> {
        tree::load_tree(&self.notebook)
    }
}

fn canonical(path: &Path) -> Result<PathBuf> {
    fs::canonicalize(path).map_err(|e| StoreError::io("open", path, e))
}

/// The notebook's folder in the backup folder: its folder name and the start of its id, so two
/// notebooks of the same name in different places do not share one.
fn bucket_name(notebook: &Path, id: &str) -> String {
    let short: String = id.chars().filter(char::is_ascii_alphanumeric).take(8).collect();
    let short = if short.is_empty() { "noid".to_string() } else { short };
    format!("{}-{short}", tree::folder_name(notebook))
}

/// A backup's folder name: when, without the colons Windows refuses, then a new id. Ids grow
/// with the clock, so two backups made in the same second still sort in the order they were made.
fn snapshot_name(created: &str) -> String {
    format!("{}-{}", created.replace(':', "-"), new_id())
}

/// Refuses a backup folder inside the notebook (the backup would copy itself) and a notebook
/// inside the backup folder's own backups.
fn check_folder(notebook: &Path, folder: &Path) -> Result<()> {
    if folder.starts_with(notebook) {
        return Err(StoreError::invalid("the backup folder cannot be inside the notebook it backs up"));
    }
    if notebook.ancestors().any(|a| a.join(MANIFEST).is_file()) {
        return Err(StoreError::invalid("this notebook is itself a backup; restore it before backing it up"));
    }
    Ok(())
}

/// Copies a folder and everything in it except version-control folders. Links are not
/// followed, so a backup holds only what is in the notebook. Returns the bytes copied.
fn copy_folder(from: &Path, to: &Path) -> std::io::Result<u64> {
    fs::create_dir(to)?;
    let mut bytes = 0;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let name = entry.file_name();
        if [".git", ".hg", ".svn"].iter().any(|vcs| name == *vcs) {
            continue;
        }
        let target = to.join(&name);
        if kind.is_dir() {
            bytes += copy_folder(&entry.path(), &target)?;
        } else if kind.is_file() {
            bytes += fs::copy(entry.path(), &target)?;
        }
    }
    Ok(bytes)
}

fn count_pages(node: &tree::Node) -> usize {
    usize::from(node.info.kind == NodeKind::Page) + node.children.iter().map(count_pages).sum::<usize>()
}

/// Backs up one notebook into `folder` now. The folder is made if it is not there.
pub fn back_up(notebook: &Path, folder: &Path) -> Result<Snapshot> {
    let notebook = canonical(notebook)?;
    let info =
        tree::read_node(&notebook).filter(|i| i.kind == NodeKind::Notebook).ok_or_else(|| StoreError::invalid("only a notebook can be backed up"))?;
    fs::create_dir_all(folder).map_err(|e| StoreError::io("create", folder, e))?;
    let folder = canonical(folder)?;
    check_folder(&notebook, &folder)?;
    let bucket = folder.join(bucket_name(&notebook, &info.id));
    fs::create_dir_all(&bucket).map_err(|e| StoreError::io("create", &bucket, e))?;
    let created = time::iso_now();
    let partial = bucket.join(format!("{PARTIAL}{}", new_id()));
    fs::create_dir(&partial).map_err(|e| StoreError::io("create", &partial, e))?;
    let written = (|| {
        let bytes = copy_folder(&notebook, &partial.join(CONTENT)).map_err(|e| StoreError::io("copy", &notebook, e))?;
        let pages = tree::load_tree(&partial.join(CONTENT)).map_or(0, |n| count_pages(&n));
        let manifest = format!(
            "title = {}\nnotebook_id = {}\nsource = {}\ncreated = {}\npages = {}\nbytes = {}\n",
            kv::quote(&info.title),
            kv::quote(&info.id),
            kv::quote(&tree::display_path(&notebook)),
            kv::quote(&created),
            kv::quote(&pages.to_string()),
            kv::quote(&bytes.to_string()),
        );
        let file = partial.join(MANIFEST);
        fs::write(&file, manifest).map_err(|e| StoreError::io("write", &file, e))?;
        let done = bucket.join(snapshot_name(&created));
        fs::rename(&partial, &done).map_err(|e| StoreError::io("finish", &done, e))?;
        Ok(done)
    })();
    match written {
        Ok(done) => read_snapshot(&done).ok_or_else(|| StoreError::invalid("the backup was written but cannot be read back")),
        Err(e) => {
            let _ = crate::ops::remove_tree(&partial);
            Err(e)
        }
    }
}

/// Reads one backup folder, or `None` if it is not a whole backup.
fn read_snapshot(dir: &Path) -> Option<Snapshot> {
    let name = dir.file_name()?.to_string_lossy();
    if name.starts_with('.') {
        return None;
    }
    let fields = kv::parse(&fs::read_to_string(dir.join(MANIFEST)).ok()?);
    let notebook = dir.join(CONTENT);
    let info = tree::read_node(&notebook).filter(|i| i.kind == NodeKind::Notebook)?;
    let field = |key: &str| fields.get(key).cloned().unwrap_or_default();
    Some(Snapshot {
        path: dir.to_path_buf(),
        notebook,
        title: fields.get("title").cloned().unwrap_or(info.title),
        notebook_id: fields.get("notebook_id").cloned().unwrap_or(info.id),
        source: field("source"),
        created: field("created"),
        pages: field("pages").parse().unwrap_or(0),
        bytes: field("bytes").parse().unwrap_or(0),
    })
}

fn sort_newest_first(list: &mut [Snapshot]) {
    list.sort_by(|a, b| (&b.created, &b.path).cmp(&(&a.created, &a.path)));
}

/// Every backup in `folder`, of every notebook, newest first. A folder that is not there has
/// none. Backups of notebooks that are gone are listed too, so a deleted notebook can come back.
pub fn list_all(folder: &Path) -> Result<Vec<Snapshot>> {
    let buckets = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(StoreError::io("read", folder, e)),
    };
    let mut found = Vec::new();
    for bucket in buckets.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()) {
        found.extend(bucket_snapshots(&bucket));
    }
    sort_newest_first(&mut found);
    Ok(found)
}

fn bucket_snapshots(bucket: &Path) -> Vec<Snapshot> {
    let Ok(entries) = fs::read_dir(bucket) else { return Vec::new() };
    let mut found: Vec<Snapshot> =
        entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).filter_map(|p| read_snapshot(&p)).collect();
    sort_newest_first(&mut found);
    found
}

/// This notebook's backups in `folder`, newest first.
pub fn list(notebook: &Path, folder: &Path) -> Result<Vec<Snapshot>> {
    let notebook = canonical(notebook)?;
    let info = tree::read_node(&notebook).filter(|i| i.kind == NodeKind::Notebook).ok_or_else(|| StoreError::invalid("that is not a notebook"))?;
    Ok(bucket_snapshots(&folder.join(bucket_name(&notebook, &info.id))))
}

/// Removes this notebook's oldest backups beyond the newest `keep` (at least one is always
/// kept), and any of its backups left half written. Returns how many backups were removed.
pub fn prune(notebook: &Path, folder: &Path, keep: usize) -> Result<usize> {
    let notebook = canonical(notebook)?;
    let info = tree::read_node(&notebook).filter(|i| i.kind == NodeKind::Notebook).ok_or_else(|| StoreError::invalid("that is not a notebook"))?;
    let bucket = folder.join(bucket_name(&notebook, &info.id));
    if let Ok(entries) = fs::read_dir(&bucket) {
        for partial in entries.filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().starts_with(PARTIAL)) {
            // A backup still being written by another window is younger than an hour.
            let old = partial.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).is_some_and(|age| age.as_secs() > 3_600);
            if old {
                let _ = crate::ops::remove_tree(&partial.path());
            }
        }
    }
    let mut removed = 0;
    for old in bucket_snapshots(&bucket).into_iter().skip(keep.max(1)) {
        crate::ops::remove_tree(&old.path).map_err(|e| StoreError::io("remove", &old.path, e))?;
        removed += 1;
    }
    Ok(removed)
}

/// Whether this notebook's newest backup in `folder` is at least `every_hours` old at `now`
/// (seconds since 1970), or it has none.
pub fn due(notebook: &Path, folder: &Path, every_hours: u32, now: i64) -> bool {
    let newest = list(notebook, folder).ok().and_then(|l| l.into_iter().next());
    let Some(created) = newest.and_then(|s| time::secs_from_iso(&s.created)) else { return true };
    // A backup dated ahead of the clock (the clock was moved back) counts as due.
    created > now || now - created >= i64::from(every_hours.max(1)) * 3_600
}

/// What happened to one notebook in a backup run.
#[derive(Debug)]
pub struct Outcome {
    pub notebook: PathBuf,
    pub title: String,
    /// The backup made, or why none could be. `Ok(None)` when it was not due.
    pub result: std::result::Result<Option<Snapshot>, String>,
    pub pruned: usize,
}

/// Backs up the notebooks given, each into `folder`, keeping `keep` of each. With
/// `only_due`, a notebook whose newest backup is younger than `every_hours` is left alone.
pub fn run(notebooks: &[PathBuf], folder: &Path, keep: usize, every_hours: u32, only_due: bool) -> Vec<Outcome> {
    let now = time::now_secs();
    notebooks
        .iter()
        .map(|notebook| {
            let title = tree::read_node(notebook).map(|i| i.title).unwrap_or_else(|| tree::folder_name(notebook));
            if only_due && !due(notebook, folder, every_hours, now) {
                return Outcome { notebook: notebook.clone(), title, result: Ok(None), pruned: 0 };
            }
            let result = back_up(notebook, folder).map(Some).map_err(|e| e.to_string());
            let pruned = if result.is_ok() { prune(notebook, folder, keep).unwrap_or(0) } else { 0 };
            if let Err(why) = &result {
                log::warn!("backup of {} failed: {why}", notebook.display());
            }
            Outcome { notebook: notebook.clone(), title, result, pruned }
        })
        .collect()
}

/// The backup in the folder `snapshot`, checked to be a whole one.
pub fn open(snapshot: &Path) -> Result<Snapshot> {
    let snapshot = canonical(snapshot)?;
    read_snapshot(&snapshot).ok_or_else(|| StoreError::invalid("that folder is not a NoteCraft backup"))
}

/// " (backup Monday, 30 November 2026)", for the title of what comes back.
fn restored_suffix(created: &str) -> String {
    match time::date_from_iso(created) {
        Some(day) => format!(" (backup {day})"),
        None => " (backup)".to_string(),
    }
}

/// Copies a page, section or section group out of a backup into `live`, the notebook it was
/// backed up from, as a copy with ids of its own: it goes last into the place it was in when
/// that is still there, and nothing there is overwritten. A section or group whose place is
/// gone comes back at the top of the notebook; a page whose section is gone is refused (bring
/// back its section instead). A section or group's title says which backup it came from; a
/// page keeps its own title and content exactly. Returns where the copy is.
pub fn restore_copy(snapshot: &Path, node: &Path, live: &Path) -> Result<PathBuf> {
    let snap = open(snapshot)?;
    let content = canonical(&snap.notebook)?;
    let node = canonical(node)?;
    if node == content || !node.starts_with(&content) {
        return Err(StoreError::invalid("only a page, section or section group inside the backup can be restored this way"));
    }
    let kind = tree::read_node(&node).map(|i| i.kind).ok_or_else(|| StoreError::invalid("that is not a page, section or section group"))?;
    let live = canonical(live)?;
    let live_info = tree::read_node(&live).filter(|i| i.kind == NodeKind::Notebook).ok_or_else(|| StoreError::invalid("restore into a notebook"))?;
    if !snap.notebook_id.is_empty() && live_info.id != snap.notebook_id {
        return Err(StoreError::invalid("this backup is of another notebook; restore the whole backup as a notebook instead"));
    }
    let relative = node.parent().and_then(|p| p.strip_prefix(&content).ok()).map(Path::to_path_buf).unwrap_or_default();
    if relative.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(StoreError::invalid("that place in the backup is not valid"));
    }
    let wanted = live.join(&relative);
    let fits = tree::read_node(&wanted).is_some_and(|i| i.kind.may_contain().contains(&kind)) && canonical(&wanted)?.starts_with(&live);
    let parent = if fits {
        wanted
    } else if kind == NodeKind::Page {
        return Err(StoreError::NotFound("the section this page was in; restore the section instead".into()));
    } else {
        live.clone()
    };
    let copy = crate::ops::copy_node(&node, &parent)?;
    if kind != NodeKind::Page {
        let title = tree::read_node(&copy).map(|i| i.title).unwrap_or_default();
        crate::ops::set_title(&copy, &format!("{title}{}", restored_suffix(&snap.created)))?;
    }
    Ok(copy)
}

/// Restores a whole backup as a new notebook in `root`, beside the one it came from, with ids
/// of its own and the backup's date in its title. The notebook it came from is not touched.
pub fn restore_notebook(snapshot: &Path, root: &Path) -> Result<PathBuf> {
    let snap = open(snapshot)?;
    let copy = crate::ops::save_copy(&snap.notebook, root)?;
    crate::ops::set_title(&copy, &format!("{}{}", snap.title, restored_suffix(&snap.created)))?;
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;

    struct Fixture {
        _temp: TempDir,
        root: PathBuf,
        backups: PathBuf,
        settings: Settings,
        notebook: PathBuf,
        section: PathBuf,
        page: PathBuf,
    }

    fn fixture(label: &str) -> Fixture {
        let temp = TempDir::new(label);
        let root = temp.path().join("notebooks");
        fs::create_dir_all(&root).expect("root");
        let backups = temp.path().join("backups");
        let settings = Settings::at(temp.path().join("settings.toml"));
        let notebook = crate::ops::create_notebook(&root, "Work", None, &settings).expect("notebook");
        let section = crate::ops::create_node(&notebook, "Plans", NodeKind::Section, None, &settings).expect("section");
        let page = crate::ops::create_node(&section, "Budget", NodeKind::Page, None, &settings).expect("page");
        crate::ops::create_node(&section, "Notes", NodeKind::Page, Some(notecraft_model::PageFormat::Cmgfm), &settings).expect("markdown page");
        fs::create_dir_all(page.join("assets")).expect("assets");
        fs::write(page.join("assets").join("receipt.pdf"), b"%PDF-1.4 receipt").expect("attachment");
        fs::write(page.join("ink.svg"), "<svg/>").expect("ink");
        Fixture { _temp: temp, root, backups, settings, notebook, section, page }
    }

    fn page_text(page: &Path) -> String {
        let (_, file) = tree::page_file(page).expect("page file");
        fs::read_to_string(file).expect("read page")
    }

    #[test]
    fn settings_start_off_without_a_folder_and_round_trip() {
        let f = fixture("backup-config");
        let config = Config::read(&f.settings);
        assert_eq!(config, Config::default());
        assert_eq!(config.scheduled(), None, "nothing runs on its own until it is turned on with a folder");
        let chosen = Config { folder: Some(f.backups.clone()), automatic: true, every_hours: 6, keep: 3 };
        chosen.save(&f.settings).expect("save");
        assert_eq!(Config::read(&f.settings), chosen);
        assert_eq!(Config::read(&f.settings).scheduled(), Some(f.backups.as_path()));
        f.settings.set(KEEP_KEY, "0").expect("set");
        f.settings.set(EVERY_HOURS_KEY, "nonsense").expect("set");
        let read = Config::read(&f.settings);
        assert_eq!((read.keep, read.every_hours), (1, DEFAULT_EVERY_HOURS), "at least one backup is kept, and a bad interval is the default");
    }

    #[test]
    fn a_backup_copies_both_page_formats_with_their_files_ink_and_history() {
        let f = fixture("backup-copy");
        let snap = back_up(&f.notebook, &f.backups).expect("back up");
        assert_eq!(snap.title, "Work");
        assert_eq!(snap.pages, 2);
        assert!(snap.bytes > 0);
        let copied = snap.notebook.join(f.section.file_name().expect("name")).join(f.page.file_name().expect("name"));
        assert_eq!(fs::read(copied.join("assets").join("receipt.pdf")).expect("attachment"), b"%PDF-1.4 receipt");
        assert_eq!(fs::read_to_string(copied.join("ink.svg")).expect("ink"), "<svg/>");
        assert_eq!(page_text(&copied), page_text(&f.page), "the page is copied byte for byte");
        let tree = snap.tree().expect("the backup reads as a notebook");
        let formats: Vec<_> = tree.children[0].children.iter().map(|p| p.info.format).collect();
        assert!(formats.contains(&Some(notecraft_model::PageFormat::Html)) && formats.contains(&Some(notecraft_model::PageFormat::Cmgfm)));
        assert!(
            !f.backups.read_dir().expect("bucket").flatten().any(|b| b
                .path()
                .read_dir()
                .expect("snapshots")
                .flatten()
                .any(|s| s.file_name().to_string_lossy().starts_with(PARTIAL)))
        );
    }

    #[test]
    fn backups_are_listed_newest_first_and_pruned_to_the_number_kept() {
        let f = fixture("backup-prune");
        let first = back_up(&f.notebook, &f.backups).expect("first");
        let second = back_up(&f.notebook, &f.backups).expect("second");
        let third = back_up(&f.notebook, &f.backups).expect("third");
        let listed = list(&f.notebook, &f.backups).expect("list");
        assert_eq!(listed.len(), 3);
        assert!(listed.iter().all(|s| [&first.path, &second.path, &third.path].contains(&&s.path)));
        assert!(listed.windows(2).all(|w| w[0].created >= w[1].created), "newest first");
        assert_eq!(prune(&f.notebook, &f.backups, 2).expect("prune"), 1);
        let kept = list(&f.notebook, &f.backups).expect("list");
        assert_eq!(kept.len(), 2);
        assert_eq!(kept, listed[..2].to_vec(), "the oldest went");
        assert_eq!(prune(&f.notebook, &f.backups, 0).expect("prune"), 1, "one is always kept");
        assert_eq!(list_all(&f.backups).expect("all").len(), 1);
    }

    #[test]
    fn a_half_written_backup_is_never_listed() {
        let f = fixture("backup-partial");
        back_up(&f.notebook, &f.backups).expect("back up");
        let bucket = list(&f.notebook, &f.backups).expect("list")[0].path.parent().expect("bucket").to_path_buf();
        let partial = bucket.join(format!("{PARTIAL}cut-short"));
        fs::create_dir_all(partial.join(CONTENT)).expect("partial");
        fs::write(partial.join(MANIFEST), "title = \"Work\"\n").expect("manifest");
        assert_eq!(list(&f.notebook, &f.backups).expect("list").len(), 1);
        assert_eq!(list_all(&f.backups).expect("all").len(), 1);
    }

    #[test]
    fn a_backup_is_due_when_there_is_none_or_the_newest_is_old_enough() {
        let f = fixture("backup-due");
        let now = time::now_secs();
        assert!(due(&f.notebook, &f.backups, 24, now));
        let snap = back_up(&f.notebook, &f.backups).expect("back up");
        let made = time::secs_from_iso(&snap.created).expect("created");
        assert!(!due(&f.notebook, &f.backups, 24, made + 3_600));
        assert!(due(&f.notebook, &f.backups, 24, made + 24 * 3_600));
        assert!(due(&f.notebook, &f.backups, 24, made - 60), "a backup dated in the future does not stop the next one");
        let outcomes = run(std::slice::from_ref(&f.notebook), &f.backups, 5, 24, true);
        assert!(matches!(outcomes[0].result, Ok(None)), "not due, nothing made");
        let outcomes = run(std::slice::from_ref(&f.notebook), &f.backups, 5, 24, false);
        assert!(matches!(outcomes[0].result, Ok(Some(_))), "Back Up Now runs whether due or not");
    }

    #[test]
    fn the_backup_folder_cannot_be_inside_the_notebook() {
        let f = fixture("backup-inside");
        assert!(back_up(&f.notebook, &f.notebook.join("backups")).is_err());
        assert!(back_up(&f.section, &f.backups).is_err(), "only a notebook is backed up");
    }

    #[test]
    fn a_page_restores_as_a_copy_beside_the_current_one_without_overwriting_it() {
        let f = fixture("backup-restore-page");
        let before = page_text(&f.page);
        let snap = back_up(&f.notebook, &f.backups).expect("back up");
        // The page changes after the backup.
        let (_, file) = tree::page_file(&f.page).expect("file");
        fs::write(&file, before.replace("Budget", "Budget changed")).expect("edit");
        let in_backup = snap.notebook.join(f.section.file_name().expect("name")).join(f.page.file_name().expect("name"));
        let copy = restore_copy(&snap.path, &in_backup, &f.notebook).expect("restore");
        assert_ne!(copy, f.page);
        assert_eq!(copy.parent(), fs::canonicalize(&f.section).ok().as_deref(), "back in its own section");
        assert!(page_text(&f.page).contains("Budget changed"), "the current page is untouched");
        let restored = tree::read_node(&copy).expect("copy");
        assert_eq!(restored.title, "Budget");
        assert_ne!(restored.id, tree::read_node(&f.page).expect("page").id, "the copy has an id of its own");
        assert_eq!(fs::read(copy.join("assets").join("receipt.pdf")).expect("attachment"), b"%PDF-1.4 receipt");
    }

    #[test]
    fn a_deleted_section_comes_back_with_the_backup_date_in_its_title() {
        let f = fixture("backup-restore-section");
        let snap = back_up(&f.notebook, &f.backups).expect("back up");
        crate::ops::remove_tree(&f.section).expect("delete section");
        let in_backup = snap.notebook.join(f.section.file_name().expect("name"));
        // A page whose section is gone is refused: the section comes back instead.
        assert!(restore_copy(&snap.path, &in_backup.join(f.page.file_name().expect("name")), &f.notebook).is_err());
        let copy = restore_copy(&snap.path, &in_backup, &f.notebook).expect("restore section");
        let node = tree::load_tree(&copy).expect("section");
        assert!(node.info.title.starts_with("Plans (backup "), "{}", node.info.title);
        assert_eq!(node.children.len(), 2, "with its pages");
    }

    #[test]
    fn restore_refuses_anything_outside_the_backup_and_another_notebook() {
        let f = fixture("backup-restore-refused");
        let snap = back_up(&f.notebook, &f.backups).expect("back up");
        assert!(restore_copy(&snap.path, &f.page, &f.notebook).is_err(), "a live page is not in the backup");
        assert!(restore_copy(&snap.path, &snap.notebook, &f.notebook).is_err(), "the whole notebook restores as a notebook");
        assert!(restore_copy(&f.notebook, &f.page, &f.notebook).is_err(), "a notebook is not a backup");
        let other = crate::ops::create_notebook(&f.root, "Home", None, &f.settings).expect("other");
        let in_backup = snap.notebook.join(f.section.file_name().expect("name"));
        assert!(restore_copy(&snap.path, &in_backup, &other).is_err(), "a backup goes back into its own notebook");
    }

    #[test]
    fn a_whole_backup_restores_as_a_new_notebook_beside_the_current_one() {
        let f = fixture("backup-restore-notebook");
        let snap = back_up(&f.notebook, &f.backups).expect("back up");
        let copy = restore_notebook(&snap.path, &f.root).expect("restore notebook");
        assert_ne!(copy, fs::canonicalize(&f.notebook).expect("canon"));
        let notebooks = tree::load_notebooks(&f.root);
        assert_eq!(notebooks.len(), 2, "the current notebook is still there, and the copy beside it");
        let restored = notebooks.iter().find(|n| n.path == copy).expect("copy listed");
        assert!(restored.info.title.starts_with("Work (backup "));
        assert_ne!(restored.info.id, tree::read_node(&f.notebook).expect("nb").id);
        assert_eq!(count_pages(restored), 2);
    }
}
