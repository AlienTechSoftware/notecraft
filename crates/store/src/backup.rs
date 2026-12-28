//! Versioned local backups of whole notebooks (issue #552), as OneNote's File > Info > Open
//! Backups keeps them.
//!
//! A backup is a copy of one notebook folder, with its pages in whichever format each is in,
//! their files, ink and saved versions, and the notebook's recycle bin. Backups go into a
//! folder the person chooses, one folder per notebook, one folder per backup:
//!
//! ```text
//! <backup folder>/<notebook folder>-<its id>/<when>-<id>/
//!     backup.toml       what was copied, from where and when
//!     notebook/         the copy of the notebook folder
//! ```
//!
//! A backup is written into a hidden `.partial-*` folder first and renamed into place once it is
//! whole, so a backup cut short is never listed and never pruned in place of a good one. Before
//! that, the copy is checked against the notebook: a page moved, or a file saved, while the copy
//! was being made is caught, and the copy is taken again. Nothing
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

/// The backup folder as [`back_up`] writes into it, or `None` when it is not there yet. Every
/// path handed out is under this spelling, so the same backup reads the same from every call
/// (on Windows a resolved path starts with `\\?\`, and one not resolved does not).
fn backup_folder(folder: &Path) -> Result<Option<PathBuf>> {
    match fs::canonicalize(folder) {
        Ok(real) => Ok(Some(real)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(StoreError::io("open", folder, e)),
    }
}

/// The notebook's folder in the backup folder: its folder name and its whole id, so two
/// notebooks of the same name in different places do not share one. Each backup's manifest
/// names its notebook too, and only a notebook's own backups are listed, kept or removed.
fn bucket_name(notebook: &Path, id: &str) -> String {
    let id: String = id.chars().filter(char::is_ascii_alphanumeric).collect();
    let id = if id.is_empty() { "noid".to_string() } else { id };
    format!("{}-{id}", tree::folder_name(notebook))
}

/// A real folder, not a link to one: nothing is listed or removed through a link.
fn plain_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// The ids of every page under `dir`, and the relative path of each.
fn page_ids(dir: &Path) -> std::collections::HashMap<String, PathBuf> {
    fn walk(node: &tree::Node, root: &Path, out: &mut std::collections::HashMap<String, PathBuf>) {
        if node.info.kind == NodeKind::Page {
            out.insert(node.info.id.clone(), node.path.strip_prefix(root).map(Path::to_path_buf).unwrap_or_default());
        }
        // An unlocked protected section's pages are not in its backup: it is copied sealed.
        if crate::protect::is_protected(&node.path) {
            return;
        }
        for child in &node.children {
            walk(child, root, out);
        }
    }
    let mut out = std::collections::HashMap::new();
    if let Some(node) = tree::load_tree(dir) {
        walk(&node, dir, &mut out);
    }
    out
}

/// Why a copy taken while the notebook was changing does not hold what it should, if it does
/// not. Every page there both before and after the copy is in it, and every file a copied page
/// points at is in it whenever the notebook has that file now. A page moved, or saved with a
/// new picture, while its folder was being copied is caught here.
fn incomplete(live: &Path, before: &std::collections::HashMap<String, PathBuf>, copy: &Path) -> Option<String> {
    let after = page_ids(live);
    let copied = page_ids(copy);
    if let Some(id) = before.keys().find(|id| after.contains_key(*id) && !copied.contains_key(*id)) {
        return Some(format!("a page ({}) moved while it was being copied", after[id].display()));
    }
    for relative in copied.values() {
        let page = copy.join(relative);
        let Some((format, file)) = tree::page_file(&page) else { continue };
        let Ok(text) = fs::read_to_string(&file) else { continue };
        for reference in notecraft_formats::references::in_text(format, &text) {
            if reference.target.is_empty() || reference.target.starts_with('#') {
                continue;
            }
            if let crate::links::Link::Missing(missing) = crate::links::resolve(copy, &page, &reference.target)
                && let Ok(inside) = missing.strip_prefix(copy)
                && live.join(inside).exists()
            {
                return Some(format!("{} changed while it was being copied", inside.display()));
            }
        }
    }
    None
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

/// Copies a folder and everything in it except version-control folders and unpublished ink. Links are not
/// followed, so a backup holds only what is in the notebook. Returns the bytes copied.
fn copy_folder(from: &Path, to: &Path) -> std::io::Result<u64> {
    copy_folder_inner(from, to, false)
}

fn copy_folder_inner(from: &Path, to: &Path, in_assets: bool) -> std::io::Result<u64> {
    fs::create_dir(to)?;
    let mut bytes = 0;
    // A password-protected section is backed up sealed, as it is when locked, even while it is
    // unlocked: its plain files are never copied (issue #523).
    let sealed_only = crate::protect::is_protected(from);
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let name = entry.file_name();
        if [".git", ".hg", ".svn"].iter().any(|vcs| name == *vcs) || crate::page::is_ink_staging_dir(from, &name, kind.is_dir(), in_assets) {
            continue;
        }
        if sealed_only && name != "_node.toml" && name != crate::protect::SEALED {
            continue;
        }
        let target = to.join(&name);
        if kind.is_dir() {
            bytes += copy_folder_inner(&entry.path(), &target, in_assets || crate::page::is_page_assets(from, &name))?;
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
    // A copy that caught the notebook mid-change is taken again, a few times.
    let mut why = String::new();
    for _ in 0..3 {
        match copy_once(&notebook, &info, &bucket) {
            Ok(Ok(done)) => return Ok(done),
            Ok(Err(changed)) => why = changed,
            Err(e) => return Err(e),
        }
    }
    Err(StoreError::invalid(format!("the notebook kept changing while it was being backed up: {why}")))
}

/// One try at a backup: the backup made, or why the copy did not hold the notebook whole.
fn copy_once(notebook: &Path, info: &tree::NodeInfo, bucket: &Path) -> Result<std::result::Result<Snapshot, String>> {
    let created = time::iso_now();
    let partial = bucket.join(format!("{PARTIAL}{}", new_id()));
    fs::create_dir(&partial).map_err(|e| StoreError::io("create", &partial, e))?;
    let before = page_ids(notebook);
    let written = (|| {
        let bytes = copy_folder(notebook, &partial.join(CONTENT)).map_err(|e| StoreError::io("copy", notebook, e))?;
        if let Some(changed) = incomplete(notebook, &before, &partial.join(CONTENT)) {
            return Ok(Err(changed));
        }
        let pages = tree::load_tree(&partial.join(CONTENT)).map_or(0, |n| count_pages(&n));
        let manifest = format!(
            "title = {}\nnotebook_id = {}\nsource = {}\ncreated = {}\npages = {}\nbytes = {}\n",
            kv::quote(&info.title),
            kv::quote(&info.id),
            kv::quote(&tree::display_path(notebook)),
            kv::quote(&created),
            kv::quote(&pages.to_string()),
            kv::quote(&bytes.to_string()),
        );
        let file = partial.join(MANIFEST);
        fs::write(&file, manifest).map_err(|e| StoreError::io("write", &file, e))?;
        let done = bucket.join(snapshot_name(&created));
        crate::ops::rename_folder(&partial, &done).map_err(|e| StoreError::io("finish", &done, e))?;
        Ok(Ok(done))
    })();
    match written {
        Ok(Ok(done)) => read_snapshot(&done).map(Ok).ok_or_else(|| StoreError::invalid("the backup was written but cannot be read back")),
        Ok(Err(changed)) => {
            let _ = crate::ops::remove_tree(&partial);
            Ok(Err(changed))
        }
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
    let Some(folder) = backup_folder(folder)? else { return Ok(Vec::new()) };
    let buckets = fs::read_dir(&folder).map_err(|e| StoreError::io("read", &folder, e))?;
    let mut found = Vec::new();
    for bucket in buckets.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| plain_dir(p)) {
        found.extend(bucket_snapshots(&bucket, None));
    }
    sort_newest_first(&mut found);
    Ok(found)
}

/// The backups in one notebook's folder, newest first; with `id`, only that notebook's.
fn bucket_snapshots(bucket: &Path, id: Option<&str>) -> Vec<Snapshot> {
    if !plain_dir(bucket) {
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(bucket) else { return Vec::new() };
    let mut found: Vec<Snapshot> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| plain_dir(p))
        .filter_map(|p| read_snapshot(&p))
        .filter(|s| id.is_none_or(|id| s.notebook_id == id))
        .collect();
    sort_newest_first(&mut found);
    found
}

/// This notebook's backups in `folder`, newest first.
pub fn list(notebook: &Path, folder: &Path) -> Result<Vec<Snapshot>> {
    let notebook = canonical(notebook)?;
    let info = tree::read_node(&notebook).filter(|i| i.kind == NodeKind::Notebook).ok_or_else(|| StoreError::invalid("that is not a notebook"))?;
    let Some(folder) = backup_folder(folder)? else { return Ok(Vec::new()) };
    Ok(bucket_snapshots(&folder.join(bucket_name(&notebook, &info.id)), Some(&info.id)))
}

/// Removes this notebook's oldest backups beyond the newest `keep` (at least one is always
/// kept), and any of its backups left half written. `protect` is never removed, whatever its
/// date says: the backup just made stays even when the clock was set back. Only real folders
/// inside the backup folder are removed, never through a link. Returns how many were removed.
pub fn prune(notebook: &Path, folder: &Path, keep: usize, protect: Option<&Path>) -> Result<usize> {
    let notebook = canonical(notebook)?;
    let info = tree::read_node(&notebook).filter(|i| i.kind == NodeKind::Notebook).ok_or_else(|| StoreError::invalid("that is not a notebook"))?;
    let Some(folder) = backup_folder(folder)? else { return Ok(0) };
    let bucket = folder.join(bucket_name(&notebook, &info.id));
    if !plain_dir(&bucket) {
        return Ok(0);
    }
    if let Ok(entries) = fs::read_dir(&bucket) {
        for partial in entries.filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().starts_with(PARTIAL)) {
            // A backup still being written by another window is younger than an hour.
            let old = partial.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).is_some_and(|age| age.as_secs() > 3_600);
            if old && plain_dir(&partial.path()) {
                let _ = crate::ops::remove_tree(&partial.path());
            }
        }
    }
    let mut removed = 0;
    let all = bucket_snapshots(&bucket, Some(&info.id));
    let keep = keep.max(1);
    // The one to protect counts among those kept, so the newest `keep - 1` others stay beside it.
    let kept: Vec<&Snapshot> = match protect.and_then(|p| all.iter().find(|s| s.path == p)) {
        Some(protected) => std::iter::once(protected).chain(all.iter().filter(|s| s.path != protected.path).take(keep - 1)).collect(),
        None => all.iter().take(keep).collect(),
    };
    for old in all.iter().filter(|s| !kept.iter().any(|k| k.path == s.path)) {
        if !old.path.starts_with(&folder) || !plain_dir(&old.path) {
            continue;
        }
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
    /// How many old backups were removed, or why they could not be. The backup made stands
    /// either way.
    pub pruned: std::result::Result<usize, String>,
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
                return Outcome { notebook: notebook.clone(), title, result: Ok(None), pruned: Ok(0) };
            }
            let result = back_up(notebook, folder).map(Some).map_err(|e| e.to_string());
            let pruned = match &result {
                Ok(Some(made)) => prune(notebook, folder, keep, Some(&made.path)).map_err(|e| e.to_string()),
                _ => Ok(0),
            };
            if let Err(why) = &result {
                log::warn!("backup of {} failed: {why}", notebook.display());
            }
            if let Err(why) = &pruned {
                log::warn!("old backups of {} could not be removed: {why}", notebook.display());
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

/// `title` with the backup's date after it, shortened so the whole fits in a title. The date
/// is kept whole: it is what tells the copy from the original.
fn restored_title(title: &str, created: &str) -> String {
    let suffix = restored_suffix(created);
    let room = crate::ops::MAX_TITLE.saturating_sub(suffix.chars().count());
    let short: String = title.trim().chars().take(room).collect();
    format!("{}{suffix}", short.trim_end())
}

/// Gives a copy just made its title, or takes the copy away again: a restore that fails
/// leaves nothing half done behind it to be found twice on the next try.
fn finish_copy(copy: PathBuf, title: &str) -> Result<PathBuf> {
    match crate::ops::set_title(&copy, title) {
        Ok(()) => Ok(copy),
        Err(e) => {
            let _ = crate::ops::remove_tree(&copy);
            Err(e)
        }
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
    let title = tree::read_node(&node).map(|i| restored_title(&i.title, &snap.created)).unwrap_or_default();
    let copy = crate::ops::copy_node(&node, &parent)?;
    if kind == NodeKind::Page { Ok(copy) } else { finish_copy(copy, &title) }
}

/// Restores a whole backup as a new notebook in `root`, beside the one it came from, with ids
/// of its own and the backup's date in its title. The notebook it came from is not touched.
pub fn restore_notebook(snapshot: &Path, root: &Path) -> Result<PathBuf> {
    let snap = open(snapshot)?;
    let title = restored_title(&snap.title, &snap.created);
    let copy = crate::ops::save_copy(&snap.notebook, root)?;
    finish_copy(copy, &title)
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
        fixture_at(label, false)
    }

    fn fixture_at(label: &str, nested_in_site: bool) -> Fixture {
        let temp = TempDir::new(label);
        let root = if nested_in_site {
            let site = temp.path().join("site");
            fs::create_dir(&site).expect("unrelated site");
            fs::write(site.join("index.html"), b"<p>site</p>").expect("unrelated page");
            site.join("assets/notebooks")
        } else {
            temp.path().join("notebooks")
        };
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
        let f = fixture_at("backup-copy", true);
        let prefix = crate::page::INK_STAGING_PREFIX;
        let stage = format!("{prefix}in-flight");
        let attachment = format!("{prefix}ordinary.svg");
        let pending = f.page.join(crate::page::INK_STAGING_HOME).join(&stage);
        fs::create_dir_all(&pending).expect("stage");
        fs::write(pending.join("ink.svg"), b"unpublished").expect("staged ink");
        fs::create_dir(f.page.join(&stage)).expect("ordinary folder with the same name");
        fs::write(f.page.join(&stage).join("asset"), b"ordinary folder").expect("file in ordinary folder");
        fs::write(f.page.join("assets").join(&attachment), b"keep").expect("ordinary attachment");
        let browser_asset = f.page.join("assets/site-export");
        let nested = browser_asset.join(crate::page::INK_STAGING_HOME).join(&stage);
        fs::create_dir_all(&nested).expect("nested attachment folder");
        fs::write(browser_asset.join("index.html"), b"<p>an attachment</p>").expect("page-like attachment");
        fs::write(nested.join("contents"), b"nested file").expect("attachment must not be classified as staging");
        let snap = back_up(&f.notebook, &f.backups).expect("back up");
        assert_eq!(snap.title, "Work");
        assert_eq!(snap.pages, 2);
        assert!(snap.bytes > 0);
        let copied = snap.notebook.join(f.section.file_name().expect("name")).join(f.page.file_name().expect("name"));
        assert_eq!(fs::read(copied.join("assets").join("receipt.pdf")).expect("attachment"), b"%PDF-1.4 receipt");
        assert_eq!(fs::read_to_string(copied.join("ink.svg")).expect("ink"), "<svg/>");
        assert!(!copied.join(crate::page::INK_STAGING_HOME).join(&stage).exists(), "never back up unfinished writes");
        assert_eq!(fs::read(copied.join(stage).join("asset")).expect("ordinary folder"), b"ordinary folder");
        let relative = nested.strip_prefix(&f.page).expect("attachment tree");
        assert_eq!(fs::read(copied.join(relative).join("contents")).expect("nested ordinary files"), b"nested file");
        assert_eq!(fs::read(copied.join("assets").join(attachment)).expect("ordinary attachment"), b"keep");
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
        assert_eq!(prune(&f.notebook, &f.backups, 2, None).expect("prune"), 1);
        let kept = list(&f.notebook, &f.backups).expect("list");
        assert_eq!(kept.len(), 2);
        assert_eq!(kept, listed[..2].to_vec(), "the oldest went");
        assert_eq!(prune(&f.notebook, &f.backups, 0, None).expect("prune"), 1, "one is always kept");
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
    fn notebooks_with_the_same_folder_name_keep_their_backups_apart() {
        let f = fixture("backup-same-name");
        let elsewhere = f._temp.path().join("elsewhere");
        fs::create_dir_all(&elsewhere).expect("elsewhere");
        let twin = crate::ops::create_notebook(&elsewhere, "Work", None, &f.settings).expect("twin");
        assert_eq!(tree::folder_name(&twin), tree::folder_name(&f.notebook), "the same folder name");
        back_up(&f.notebook, &f.backups).expect("first");
        back_up(&f.notebook, &f.backups).expect("second");
        let theirs = back_up(&twin, &f.backups).expect("twin");
        assert_eq!(list(&f.notebook, &f.backups).expect("list").len(), 2);
        assert_eq!(list(&twin, &f.backups).expect("list"), vec![theirs.clone()]);
        assert!(!due(&twin, &f.backups, 24, time::now_secs()), "the twin's own backup counts for it");
        assert_eq!(prune(&f.notebook, &f.backups, 1, None).expect("prune"), 1);
        assert_eq!(list(&twin, &f.backups).expect("list"), vec![theirs], "pruning one never removes the other's");
    }

    #[test]
    fn the_backup_just_made_is_kept_even_when_it_sorts_oldest() {
        let f = fixture("backup-protect");
        let oldest = back_up(&f.notebook, &f.backups).expect("first");
        back_up(&f.notebook, &f.backups).expect("second");
        back_up(&f.notebook, &f.backups).expect("third");
        // As if the clock had been set back before the first one was made.
        assert_eq!(prune(&f.notebook, &f.backups, 2, Some(&oldest.path)).expect("prune"), 1);
        let kept = list(&f.notebook, &f.backups).expect("list");
        assert_eq!(kept.len(), 2);
        assert!(kept.iter().any(|s| s.path == oldest.path), "the protected one stays");
    }

    #[test]
    fn a_long_title_still_fits_with_the_backup_date() {
        let f = fixture("backup-long-title");
        let long = "L".repeat(crate::ops::MAX_TITLE);
        crate::ops::set_title(&f.section, &long).expect("long title");
        let snap = back_up(&f.notebook, &f.backups).expect("back up");
        let copy = restore_copy(&snap.path, &snap.notebook.join(f.section.file_name().expect("name")), &f.notebook).expect("restore");
        let title = tree::read_node(&copy).expect("copy").title;
        assert!(title.chars().count() <= crate::ops::MAX_TITLE, "{}", title.len());
        assert!(title.ends_with(&restored_suffix(&snap.created)), "the date is kept whole: {title}");
    }

    #[test]
    fn a_copy_missing_a_page_or_a_picture_the_notebook_has_is_caught() {
        let f = fixture("backup-incomplete");
        crate::page::save_body(&f.page, "<p><img src=\"assets/receipt.pdf\"></p>").expect("body");
        let before = page_ids(&f.notebook);
        let copy = f._temp.path().join("copy");
        copy_folder(&f.notebook, &copy).expect("copy");
        assert_eq!(incomplete(&f.notebook, &before, &copy), None, "a whole copy is whole");
        let page = copy.join(f.section.file_name().expect("name")).join(f.page.file_name().expect("name"));
        fs::remove_file(page.join("assets").join("receipt.pdf")).expect("drop the file");
        assert!(incomplete(&f.notebook, &before, &copy).is_some(), "a picture saved while copying");
        fs::write(page.join("assets").join("receipt.pdf"), b"back").expect("put it back");
        crate::ops::remove_tree(&page).expect("drop the page");
        assert!(incomplete(&f.notebook, &before, &copy).is_some(), "a page moved while copying");
    }

    #[test]
    fn a_whole_backup_restores_as_a_new_notebook_beside_the_current_one() {
        let f = fixture("backup-restore-notebook");
        let snap = back_up(&f.notebook, &f.backups).expect("back up");
        let copy = restore_notebook(&snap.path, &f.root).expect("restore notebook");
        assert_ne!(copy, fs::canonicalize(&f.notebook).expect("canon"));
        let notebooks = tree::load_notebooks(&f.root);
        assert_eq!(notebooks.len(), 2, "the current notebook is still there, and the copy beside it");
        let restored = notebooks.iter().find(|n| fs::canonicalize(&n.path).ok().as_ref() == Some(&copy)).expect("copy listed");
        assert!(restored.info.title.starts_with("Work (backup "));
        assert_ne!(restored.info.id, tree::read_node(&f.notebook).expect("nb").id);
        assert_eq!(count_pages(restored), 2);
    }
}
