//! A working copy of a folder another app shares, kept in step both ways (issue #862).
//!
//! On Android, a cloud app such as Google Drive can share a folder through the system's folder
//! picker (the Storage Access Framework). What it shares is an address (`content://...`), not a
//! path, and NoteCraft reads notebooks as plain folders. So the folder is copied to the device, the
//! copy is opened as any notebook, and [`sync`] copies the changes made on either side to the
//! other. NoteCraft does not sign in to anything and does not talk to the cloud service: the app
//! that shares the folder does the uploading, as a desktop sync client does.
//!
//! [`Remote`] is the shared folder. [`FolderRemote`] is a folder with a path, which is what the
//! tests sync against; the Android build adds one over the shared address.
//!
//! The rules, which never lose a page:
//!
//! - A file changed on one side only is copied to the other.
//! - A file changed on both sides since the last sync keeps both versions. The version here stays
//!   under its own name and is sent there; the other version is kept beside it on both sides as
//!   `<name>-conflict-<when>.<ext>`, a name `notecraft-cli check` reports as a conflict copy.
//! - A file removed on one side is removed on the other only when the other side did not change
//!   it; an edit beats a deletion. A file removed here because it went away there is moved into
//!   the `kept` folder, not deleted.
//! - A file that cannot be read or written is reported and left for the next sync. A folder that
//!   cannot be listed is left alone: nothing in it is taken for deleted. A side that comes back
//!   empty, when the last sync saw files there, stops the sync instead of emptying the other.
//!
//! What was seen at the last sync is the [`Manifest`]: for each file, the hash of the contents
//! both sides last agreed on and a stamp (size and time) for each side.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Files up to this size are hashed at every sync, so an edit that keeps the size and lands in
/// the same tick of a coarse file clock is still seen. Larger files are hashed when their stamp
/// changes.
const ALWAYS_HASHED: u64 = 4 * 1024 * 1024;

/// One entry of a listing of the shared folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteEntry {
    pub name: String,
    pub folder: bool,
    /// Changes whenever the file's contents change, as far as the folder can tell (its size
    /// and modification time). Empty for a folder.
    pub stamp: String,
}

/// The shared folder. Paths are relative to it, with `/` between names; `""` is the folder
/// itself.
pub trait Remote {
    fn list(&mut self, dir: &str) -> io::Result<Vec<RemoteEntry>>;
    fn read(&mut self, path: &str) -> io::Result<Vec<u8>>;
    /// Writes a file, making it when it is not there; its folder is there. Answers its new stamp.
    fn write(&mut self, path: &str, bytes: &[u8]) -> io::Result<String>;
    /// Makes a folder; the folder it goes in is there.
    fn make_folder(&mut self, path: &str) -> io::Result<()>;
    /// Removes a file, or an empty folder.
    fn remove(&mut self, path: &str, folder: bool) -> io::Result<()>;
}

/// A shared folder that has a path: a mounted drive, a USB stick, or another folder.
pub struct FolderRemote {
    root: PathBuf,
}

impl FolderRemote {
    pub fn new(root: impl Into<PathBuf>) -> FolderRemote {
        FolderRemote { root: root.into() }
    }

    fn at(&self, path: &str) -> PathBuf {
        let mut out = self.root.clone();
        for part in path.split('/').filter(|p| !p.is_empty()) {
            out.push(part);
        }
        out
    }
}

impl Remote for FolderRemote {
    fn list(&mut self, dir: &str) -> io::Result<Vec<RemoteEntry>> {
        let mut out = Vec::new();
        for entry in fs::read_dir(self.at(dir))? {
            let entry = entry?;
            let meta = entry.metadata()?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let stamp = if meta.is_dir() { String::new() } else { stamp_of(&meta) };
            out.push(RemoteEntry { name, folder: meta.is_dir(), stamp });
        }
        Ok(out)
    }

    fn read(&mut self, path: &str) -> io::Result<Vec<u8>> {
        fs::read(self.at(path))
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> io::Result<String> {
        let target = self.at(path);
        fs::write(&target, bytes)?;
        Ok(stamp_of(&fs::metadata(&target)?))
    }

    fn make_folder(&mut self, path: &str) -> io::Result<()> {
        fs::create_dir(self.at(path))
    }

    fn remove(&mut self, path: &str, folder: bool) -> io::Result<()> {
        if folder { fs::remove_dir(self.at(path)) } else { fs::remove_file(self.at(path)) }
    }
}

fn stamp_of(meta: &fs::Metadata) -> String {
    let nanos = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    format!("{}:{nanos}", meta.len())
}

/// What one file was at the last sync.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    /// SHA-256 of the contents both sides had.
    pub hash: String,
    /// The stamp of the copy here.
    pub here: String,
    /// The stamp of the file in the shared folder.
    pub there: String,
}

/// What both sides held at the last sync.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    pub files: BTreeMap<String, Seen>,
    pub folders: BTreeSet<String>,
}

/// A file with a version on each side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    /// The file, which keeps the version from here.
    pub path: String,
    /// The copy holding the version from the shared folder, beside it on both sides.
    pub copy: String,
}

/// A file left for the next sync, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub path: String,
    pub reason: String,
}

/// What one sync did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Files copied from here to the shared folder.
    pub sent: Vec<String>,
    /// Files copied from the shared folder to here.
    pub received: Vec<String>,
    /// Files removed here, because they were removed there; each is in the `kept` folder.
    pub removed_here: Vec<String>,
    /// Files removed from the shared folder, because they were removed here.
    pub removed_there: Vec<String>,
    pub conflicts: Vec<Conflict>,
    pub failed: Vec<Failure>,
}

impl Report {
    fn fail(&mut self, path: &str, error: impl std::fmt::Display) {
        log::warn!("sync: {path}: {error}");
        self.failed.push(Failure { path: path.to_string(), reason: error.to_string() });
    }
}

/// Files no sync should copy: half-written files and the scratch files of sync clients and
/// file managers.
fn passed_over(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".tmp")
        || lower.contains(".tmp-")
        || lower.starts_with(".tmp.")
        || lower.starts_with("~$")
        || matches!(lower.as_str(), ".ds_store" | "thumbs.db" | "desktop.ini" | ".sync-copy")
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct FileInfo {
    stamp: String,
    size: u64,
}

/// One side, listed.
#[derive(Debug, Default)]
struct Side {
    files: BTreeMap<String, FileInfo>,
    folders: BTreeSet<String>,
    /// Folders that could not be listed: nothing under them is touched.
    unreadable: Vec<String>,
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") }
}

fn under(path: &str, dir: &str) -> bool {
    path == dir || path.strip_prefix(dir).is_some_and(|rest| rest.starts_with('/'))
}

fn local_path(root: &Path, path: &str) -> PathBuf {
    let mut out = root.to_path_buf();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        out.push(part);
    }
    out
}

fn list_here(root: &Path) -> io::Result<Side> {
    let mut side = Side::default();
    fs::read_dir(root)?;
    let mut pending = vec![String::new()];
    while let Some(dir) = pending.pop() {
        let entries = match fs::read_dir(local_path(root, &dir)) {
            Ok(entries) => entries,
            Err(error) => {
                log::warn!("sync: cannot list {dir} here: {error}");
                side.unreadable.push(dir);
                continue;
            }
        };
        for entry in entries {
            let Ok(entry) = entry else {
                side.unreadable.push(dir.clone());
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if passed_over(&name) {
                continue;
            }
            let path = join(&dir, &name);
            match entry.metadata() {
                Ok(meta) if meta.is_dir() => {
                    side.folders.insert(path.clone());
                    pending.push(path);
                }
                Ok(meta) if meta.is_file() => {
                    side.files.insert(path, FileInfo { stamp: stamp_of(&meta), size: meta.len() });
                }
                Ok(_) => {}
                Err(_) => side.unreadable.push(path),
            }
        }
    }
    Ok(side)
}

fn list_there(remote: &mut dyn Remote, report: &mut Report) -> io::Result<Side> {
    let mut side = Side::default();
    let mut pending = vec![String::new()];
    let mut first = true;
    while let Some(dir) = pending.pop() {
        let entries = match remote.list(&dir) {
            Ok(entries) => entries,
            Err(error) if first => return Err(error),
            Err(error) => {
                log::warn!("sync: cannot list {dir} in the shared folder: {error}");
                side.unreadable.push(dir);
                continue;
            }
        };
        first = false;
        take_listing(&dir, entries, &mut side, &mut pending, report);
    }
    Ok(side)
}

/// Adds one folder's listing from the shared folder to `side`.
fn take_listing(dir: &str, entries: Vec<RemoteEntry>, side: &mut Side, pending: &mut Vec<String>, report: &mut Report) {
    let mut names: BTreeMap<String, usize> = BTreeMap::new();
    for entry in &entries {
        *names.entry(entry.name.to_lowercase()).or_default() += 1;
    }
    for entry in entries {
        if passed_over(&entry.name) {
            continue;
        }
        let path = join(dir, &entry.name);
        // Some cloud folders allow two files of one name, and some names cannot be a file on
        // the device. Neither is touched; the person is told.
        if names.get(&entry.name.to_lowercase()).is_some_and(|n| *n > 1) {
            side.unreadable.push(path.clone());
            report.fail(&path, "the shared folder holds more than one item with this name");
            continue;
        }
        if let Err(error) = notecraft_model::names::validate_component(&entry.name) {
            side.unreadable.push(path.clone());
            report.fail(&path, error);
            continue;
        }
        if entry.folder {
            side.folders.insert(path.clone());
            pending.push(path);
        } else {
            side.files.insert(path, FileInfo { stamp: entry.stamp, size: 0 });
        }
    }
}

fn sha(bytes: &[u8]) -> String {
    use sha2::Digest;
    format!("{:x}", sha2::Sha256::digest(bytes))
}

/// Writes a file here so that the app never sees it half written.
fn write_here(root: &Path, path: &str, bytes: &[u8]) -> io::Result<String> {
    let target = local_path(root, path);
    let dir = target.parent().ok_or_else(|| io::Error::other("no folder"))?;
    fs::create_dir_all(dir)?;
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.sync.tmp", std::process::id()));
    fs::write(&tmp, bytes)?;
    if let Err(error) = fs::rename(&tmp, &target) {
        let _ = fs::remove_file(&tmp);
        return Err(error);
    }
    Ok(stamp_of(&fs::metadata(&target)?))
}

/// Moves a file removed there out of the copy here, into `kept`, so it can be got back.
fn keep(root: &Path, kept: &Path, path: &str, when: &str) -> io::Result<()> {
    let from = local_path(root, path);
    let to = local_path(&kept.join(when), path);
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir)?;
    }
    if fs::rename(&from, &to).is_err() {
        fs::copy(&from, &to)?;
        fs::remove_file(&from)?;
    }
    Ok(())
}

/// The name of the copy that holds the other side's version of `path`.
fn copy_name(path: &str, when: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let (dir, name) = path.rsplit_once('/').map_or(("", path), |(d, n)| (d, n));
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, format!(".{ext}")),
        _ => (name, String::new()),
    };
    let mut n = 1;
    loop {
        let suffix = if n == 1 { String::new() } else { format!("-{n}") };
        let candidate = join(dir, &format!("{stem}-conflict-{when}{suffix}{ext}"));
        if !taken(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// `20261210-140501`, in UTC, for the names of conflict copies and kept folders.
fn when_text(now: SystemTime) -> String {
    let secs = now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, rest) = (secs / 86_400, secs % 86_400);
    let (y, m, d) = civil_from_days(days as i64);
    format!("{y:04}{m:02}{d:02}-{:02}{:02}{:02}", rest / 3600, rest % 3600 / 60, rest % 60)
}

/// Days since 1970-01-01 to a date (Howard Hinnant's algorithm).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

struct Run<'a> {
    root: &'a Path,
    kept: &'a Path,
    when: String,
    remote: &'a mut dyn Remote,
    here: Side,
    there: Side,
    manifest: &'a mut Manifest,
    report: Report,
}

impl Run<'_> {
    fn blocked(&self, path: &str) -> bool {
        self.here.unreadable.iter().chain(&self.there.unreadable).any(|dir| under(path, dir))
    }

    /// Makes the folders `path` goes in, in the shared folder.
    fn folders_there(&mut self, path: &str) -> io::Result<()> {
        let mut dir = String::new();
        let parts: Vec<&str> = path.split('/').collect();
        for part in &parts[..parts.len().saturating_sub(1)] {
            dir = join(&dir, part);
            if !self.there.folders.contains(&dir) {
                self.remote.make_folder(&dir)?;
                self.there.folders.insert(dir.clone());
            }
            self.manifest.folders.insert(dir.clone());
        }
        Ok(())
    }

    fn note_folders(&mut self, path: &str) {
        let mut dir = String::new();
        let parts: Vec<&str> = path.split('/').collect();
        for part in &parts[..parts.len().saturating_sub(1)] {
            dir = join(&dir, part);
            self.here.folders.insert(dir.clone());
            self.manifest.folders.insert(dir.clone());
        }
    }

    /// The file here, its hash and the stamp it had before it was read; refused when it changes
    /// while being read (the app is saving it), to be taken at the next sync.
    fn read_here(&self, path: &str) -> io::Result<(Vec<u8>, String, String)> {
        let at = local_path(self.root, path);
        let before = stamp_of(&fs::metadata(&at)?);
        let bytes = fs::read(&at)?;
        let after = stamp_of(&fs::metadata(&at)?);
        if before != after {
            return Err(io::Error::other("the file changed while it was read"));
        }
        let hash = sha(&bytes);
        Ok((bytes, hash, before))
    }

    fn send(&mut self, path: &str) {
        let result = self.read_here(path).and_then(|(bytes, hash, here)| {
            self.folders_there(path)?;
            let there = self.remote.write(path, &bytes)?;
            Ok(Seen { hash, here, there })
        });
        match result {
            Ok(seen) => {
                self.manifest.files.insert(path.to_string(), seen);
                self.report.sent.push(path.to_string());
            }
            Err(error) => self.report.fail(path, error),
        }
    }

    fn receive(&mut self, path: &str, bytes: Option<Vec<u8>>) {
        let stamp = self.there.files.get(path).map(|f| f.stamp.clone()).unwrap_or_default();
        let result = match bytes {
            Some(bytes) => Ok(bytes),
            None => self.remote.read(path),
        }
        .and_then(|bytes| {
            let here = write_here(self.root, path, &bytes)?;
            Ok(Seen { hash: sha(&bytes), here, there: stamp })
        });
        match result {
            Ok(seen) => {
                self.note_folders(path);
                self.manifest.files.insert(path.to_string(), seen);
                self.report.received.push(path.to_string());
            }
            Err(error) => self.report.fail(path, error),
        }
    }

    /// Both sides changed `path`: the other side's version goes into a copy beside it on both
    /// sides, and the version here is sent under the file's own name.
    fn both(&mut self, path: &str, theirs: Vec<u8>) {
        let taken = |candidate: &str| {
            self.here.files.contains_key(candidate) || self.there.files.contains_key(candidate) || local_path(self.root, candidate).exists()
        };
        let copy = copy_name(path, &self.when, &taken);
        let result = (|| -> io::Result<Seen> {
            let here = write_here(self.root, &copy, &theirs)?;
            self.folders_there(&copy)?;
            let there = self.remote.write(&copy, &theirs)?;
            Ok(Seen { hash: sha(&theirs), here, there })
        })();
        match result {
            Ok(seen) => {
                self.manifest.files.insert(copy.clone(), seen);
                self.report.conflicts.push(Conflict { path: path.to_string(), copy });
            }
            Err(error) => {
                // The other version could not be put aside, so the file is not overwritten there.
                self.report.fail(path, error);
                return;
            }
        }
        let sent_before = self.report.sent.len();
        self.send(path);
        self.report.sent.truncate(sent_before);
    }

    /// Whether the file here differs from what both sides last agreed on.
    fn changed_here(&mut self, path: &str, seen: &Seen) -> io::Result<bool> {
        let Some(info) = self.here.files.get(path) else { return Ok(true) };
        if info.stamp == seen.here && info.size > ALWAYS_HASHED {
            return Ok(false);
        }
        let hash = crate::tree_hash::file_hash(&local_path(self.root, path))?;
        if hash == seen.hash {
            let stamp = info.stamp.clone();
            if let Some(entry) = self.manifest.files.get_mut(path) {
                entry.here = stamp;
            }
            return Ok(false);
        }
        Ok(true)
    }

    fn file(&mut self, path: &str) {
        if self.blocked(path) {
            return;
        }
        let here = self.here.files.contains_key(path);
        let there = self.there.files.contains_key(path);
        if (here && self.there.folders.contains(path)) || (there && self.here.folders.contains(path)) {
            self.report.fail(path, "a file on one side is a folder on the other");
            return;
        }
        let seen = self.manifest.files.get(path).cloned();
        match (here, there, seen) {
            (true, true, Some(seen)) => {
                let changed_here = match self.changed_here(path, &seen) {
                    Ok(changed) => changed,
                    Err(error) => return self.report.fail(path, error),
                };
                let stamp_there = self.there.files.get(path).map(|f| f.stamp.clone()).unwrap_or_default();
                let changed_there = stamp_there != seen.there;
                match (changed_here, changed_there) {
                    (false, false) => {}
                    (true, false) => self.send(path),
                    (false, true) => match self.remote.read(path) {
                        Ok(bytes) if sha(&bytes) == seen.hash => {
                            if let Some(entry) = self.manifest.files.get_mut(path) {
                                entry.there = stamp_there;
                            }
                        }
                        Ok(bytes) => self.receive(path, Some(bytes)),
                        Err(error) => self.report.fail(path, error),
                    },
                    (true, true) => self.settle(path, Some(&seen.hash)),
                }
            }
            (true, true, None) => self.settle(path, None),
            (true, false, Some(seen)) => match self.changed_here(path, &seen) {
                Ok(true) => self.send(path),
                Ok(false) => match keep(self.root, self.kept, path, &self.when) {
                    Ok(()) => {
                        self.manifest.files.remove(path);
                        self.report.removed_here.push(path.to_string());
                    }
                    Err(error) => self.report.fail(path, error),
                },
                Err(error) => self.report.fail(path, error),
            },
            (true, false, None) => self.send(path),
            (false, true, Some(seen)) => {
                let stamp_there = self.there.files.get(path).map(|f| f.stamp.clone()).unwrap_or_default();
                if stamp_there == seen.there {
                    self.remove_there(path);
                } else {
                    match self.remote.read(path) {
                        Ok(bytes) if sha(&bytes) == seen.hash => self.remove_there(path),
                        Ok(bytes) => self.receive(path, Some(bytes)),
                        Err(error) => self.report.fail(path, error),
                    }
                }
            }
            (false, true, None) => self.receive(path, None),
            (false, false, _) => {
                self.manifest.files.remove(path);
            }
        }
    }

    fn remove_there(&mut self, path: &str) {
        match self.remote.remove(path, false) {
            Ok(()) => {
                self.manifest.files.remove(path);
                self.there.files.remove(path);
                self.report.removed_there.push(path.to_string());
            }
            Err(error) => self.report.fail(path, error),
        }
    }

    /// Both sides hold `path` and at least the other side changed it: read it, and keep both
    /// versions unless they turn out to be the same, or the other side is what was agreed on.
    fn settle(&mut self, path: &str, agreed: Option<&str>) {
        let theirs = match self.remote.read(path) {
            Ok(bytes) => bytes,
            Err(error) => return self.report.fail(path, error),
        };
        let ours = match self.read_here(path) {
            Ok((_, hash, here)) => (hash, here),
            Err(error) => return self.report.fail(path, error),
        };
        let theirs_hash = sha(&theirs);
        let stamp_there = self.there.files.get(path).map(|f| f.stamp.clone()).unwrap_or_default();
        if theirs_hash == ours.0 {
            self.manifest.files.insert(path.to_string(), Seen { hash: ours.0, here: ours.1, there: stamp_there });
        } else if agreed == Some(theirs_hash.as_str()) {
            self.send(path);
        } else {
            self.both(path, theirs);
        }
    }

    fn folders(&mut self) {
        let all: BTreeSet<String> = self.here.folders.iter().chain(&self.there.folders).chain(&self.manifest.folders).cloned().collect();
        // Made shallow first.
        for dir in &all {
            if self.blocked(dir) {
                continue;
            }
            let (here, there, seen) = (self.here.folders.contains(dir), self.there.folders.contains(dir), self.manifest.folders.contains(dir));
            match (here, there, seen) {
                (true, true, _) => {
                    self.manifest.folders.insert(dir.clone());
                }
                (true, false, false) => match self.remote.make_folder(dir) {
                    Ok(()) => {
                        self.there.folders.insert(dir.clone());
                        self.manifest.folders.insert(dir.clone());
                    }
                    Err(error) => self.report.fail(dir, error),
                },
                (false, true, false) => match fs::create_dir_all(local_path(self.root, dir)) {
                    Ok(()) => {
                        self.here.folders.insert(dir.clone());
                        self.manifest.folders.insert(dir.clone());
                    }
                    Err(error) => self.report.fail(dir, error),
                },
                (false, false, _) => {
                    self.manifest.folders.remove(dir);
                }
                _ => {}
            }
        }
        // Removed deepest first, and only when empty: what is left in them was kept.
        for dir in all.iter().rev() {
            if self.blocked(dir) || !self.manifest.folders.contains(dir) {
                continue;
            }
            let (here, there) = (self.here.folders.contains(dir), self.there.folders.contains(dir));
            if here && !there {
                let at = local_path(self.root, dir);
                if fs::read_dir(&at).is_ok_and(|mut e| e.next().is_none()) && fs::remove_dir(&at).is_ok() {
                    self.here.folders.remove(dir);
                    self.manifest.folders.remove(dir);
                }
            } else if there && !here {
                let empty = self.remote.list(dir).is_ok_and(|entries| entries.iter().all(|e| passed_over(&e.name)));
                if empty && self.remote.remove(dir, true).is_ok() {
                    self.there.folders.remove(dir);
                    self.manifest.folders.remove(dir);
                }
            }
        }
    }
}

/// Brings the copy at `root` and the shared folder in step, as the module describes. Fails only
/// when either side cannot be listed at all; a file that fails is in the report and is tried
/// again next time. `manifest` is updated as files are copied, so a sync cut short keeps what it
/// did.
pub fn sync(root: &Path, remote: &mut dyn Remote, manifest: &mut Manifest, kept: &Path, now: SystemTime) -> io::Result<Report> {
    let mut report = Report::default();
    let here = list_here(root)?;
    let there = list_there(remote, &mut report)?;
    // A side that comes back empty while the last sync saw files is another account, a folder
    // emptied by mistake or a provider that has not loaded yet, far more often than a wish to
    // delete everything on the other side. The sync stops; unlinking is the way to start over.
    let empty = |side: &Side| side.files.is_empty() && side.folders.is_empty() && side.unreadable.is_empty();
    if !manifest.files.is_empty() && empty(&there) {
        return Err(io::Error::other("the shared folder is empty, though it held files at the last sync; nothing was changed"));
    }
    if !manifest.files.is_empty() && empty(&here) {
        return Err(io::Error::other("the copy on this device is empty, though it held files at the last sync; nothing was changed"));
    }
    let mut run = Run { root, kept, when: when_text(now), remote, here, there, manifest, report };
    let paths: BTreeSet<String> = run.here.files.keys().chain(run.there.files.keys()).chain(run.manifest.files.keys()).cloned().collect();
    for path in &paths {
        run.file(path);
    }
    run.folders();
    Ok(run.report)
}

/// How the last sync of a link went, as the window shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LastSync {
    /// Seconds since 1970, UTC.
    pub at: u64,
    pub sent: usize,
    pub received: usize,
    pub removed: usize,
    pub conflicts: Vec<Conflict>,
    pub failed: Vec<Failure>,
    /// Why the sync could not run at all (the folder is gone, or access to it was taken back).
    pub error: Option<String>,
}

/// A shared folder linked to a copy on this device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub id: String,
    /// The shared folder's name, as the app that shares it gives it.
    pub name: String,
    /// The shared folder's address (on Android, its `content://` tree address).
    pub address: String,
    /// The copy on this device.
    pub here: PathBuf,
    pub manifest: Manifest,
    pub last: Option<LastSync>,
}

impl Link {
    pub fn new(name: &str, address: &str, here: &Path) -> Link {
        let id = sha(address.as_bytes())[..16].to_string();
        Link { id, name: name.to_string(), address: address.to_string(), here: here.to_path_buf(), manifest: Manifest::default(), last: None }
    }

    /// Keeps how a sync went: `report` when it ran, `error` when it could not.
    pub fn record(&mut self, report: &Report, error: Option<String>, now: SystemTime) {
        self.last = Some(LastSync {
            at: now.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()),
            sent: report.sent.len(),
            received: report.received.len(),
            removed: report.removed_here.len() + report.removed_there.len(),
            conflicts: report.conflicts.clone(),
            failed: report.failed.clone(),
            error,
        });
    }

    /// Where removed files of this link are kept, under the links folder.
    pub fn kept(&self, dir: &Path) -> PathBuf {
        dir.join(format!("{}-kept", self.id))
    }

    fn file(dir: &Path, id: &str) -> PathBuf {
        dir.join(format!("{id}.json"))
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let json = serde_json::to_string_pretty(&self.to_json()).map_err(io::Error::other)?;
        let target = Link::file(dir, &self.id);
        let tmp = dir.join(format!(".{}.json.tmp", self.id));
        fs::write(&tmp, json)?;
        fs::rename(&tmp, target)
    }

    /// Every link saved in `dir`; a file that cannot be read is skipped and logged.
    pub fn load_all(dir: &Path) -> Vec<Link> {
        let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
        let mut out: Vec<Link> = entries
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| {
                let text = fs::read_to_string(e.path()).ok()?;
                let link = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|v| Link::from_json(&v));
                if link.is_none() {
                    log::warn!("sync: could not read the link {}", e.path().display());
                }
                link
            })
            .collect();
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
        out
    }

    /// Forgets a link. The copy on this device and the shared folder are both left as they are.
    pub fn forget(dir: &Path, id: &str) -> io::Result<()> {
        match fs::remove_file(Link::file(dir, id)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    fn to_json(&self) -> serde_json::Value {
        use serde_json::json;
        let files: serde_json::Map<String, serde_json::Value> = self
            .manifest
            .files
            .iter()
            .map(|(path, seen)| (path.clone(), json!({"hash": seen.hash, "here": seen.here, "there": seen.there})))
            .collect();
        let last = self.last.as_ref().map(|l| {
            json!({
                "at": l.at,
                "sent": l.sent,
                "received": l.received,
                "removed": l.removed,
                "conflicts": l.conflicts.iter().map(|c| json!({"path": c.path, "copy": c.copy})).collect::<Vec<_>>(),
                "failed": l.failed.iter().map(|f| json!({"path": f.path, "reason": f.reason})).collect::<Vec<_>>(),
                "error": l.error,
            })
        });
        json!({
            "version": 1,
            "id": self.id,
            "name": self.name,
            "address": self.address,
            "here": self.here.to_string_lossy(),
            "files": files,
            "folders": self.manifest.folders.iter().collect::<Vec<_>>(),
            "last": last,
        })
    }

    fn from_json(v: &serde_json::Value) -> Option<Link> {
        let text = |v: &serde_json::Value, key: &str| v.get(key).and_then(|x| x.as_str()).map(str::to_string);
        let mut manifest = Manifest::default();
        for (path, seen) in v.get("files")?.as_object()? {
            manifest.files.insert(path.clone(), Seen { hash: text(seen, "hash")?, here: text(seen, "here")?, there: text(seen, "there")? });
        }
        for dir in v.get("folders")?.as_array()? {
            manifest.folders.insert(dir.as_str()?.to_string());
        }
        let last = match v.get("last") {
            Some(l) if l.is_object() => {
                let count = |key: &str| l.get(key).and_then(|x| x.as_u64()).map_or(0, |n| n as usize);
                let conflicts = l
                    .get("conflicts")
                    .and_then(|c| c.as_array())
                    .map(|c| c.iter().filter_map(|c| Some(Conflict { path: text(c, "path")?, copy: text(c, "copy")? })).collect())
                    .unwrap_or_default();
                let failed = l
                    .get("failed")
                    .and_then(|c| c.as_array())
                    .map(|c| c.iter().filter_map(|f| Some(Failure { path: text(f, "path")?, reason: text(f, "reason")? })).collect())
                    .unwrap_or_default();
                Some(LastSync {
                    at: l.get("at").and_then(|x| x.as_u64()).unwrap_or(0),
                    sent: count("sent"),
                    received: count("received"),
                    removed: count("removed"),
                    conflicts,
                    failed,
                    error: text(l, "error"),
                })
            }
            _ => None,
        };
        Some(Link { id: text(v, "id")?, name: text(v, "name")?, address: text(v, "address")?, here: PathBuf::from(text(v, "here")?), manifest, last })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conflict_copies_get_a_name_the_checker_knows_and_never_one_in_use() {
        let taken = |c: &str| c == "a/index-conflict-20261210-140501.html";
        assert_eq!(copy_name("a/index.html", "20261210-140501", &taken), "a/index-conflict-20261210-140501-2.html");
        assert_eq!(copy_name("_node.toml", "20261210-140501", &|_| false), "_node-conflict-20261210-140501.toml");
        assert_eq!(copy_name("a/README", "w", &|_| false), "a/README-conflict-w");
        assert!(notecraft_model::names::looks_like_conflict("index-conflict-20261210-140501.html"));
        assert!(notecraft_model::names::looks_like_conflict("_node-conflict-20261210-140501.toml"));
    }

    #[test]
    fn times_are_written_as_dates() {
        assert_eq!(when_text(UNIX_EPOCH), "19700101-000000");
        assert_eq!(when_text(UNIX_EPOCH + std::time::Duration::from_secs(1_796_911_501)), "20261210-140501");
        assert_eq!(&when_text(UNIX_EPOCH + std::time::Duration::from_secs(951_782_400))[..8], "20000229");
    }

    #[test]
    fn scratch_files_are_passed_over() {
        for name in [".index.html.12.sync.tmp", "x.tmp", ".tmp.drivedownload", "Thumbs.db", ".DS_Store", "~$draft.docx", "s.tmp-write"] {
            assert!(passed_over(name), "{name}");
        }
        for name in ["index.html", "_node.toml", "ticket.png", "temp-notes.md"] {
            assert!(!passed_over(name), "{name}");
        }
    }

    /// A shared folder whose listing names one file twice, or a name the device cannot hold,
    /// leaves those alone: nothing is copied or removed for them.
    #[test]
    fn duplicate_and_impossible_names_there_are_left_alone() {
        let entry = |name: &str| RemoteEntry { name: name.into(), folder: false, stamp: "1:1".into() };
        let mut side = Side::default();
        let mut report = Report::default();
        let mut pending = Vec::new();
        take_listing("", vec![entry("a.md"), entry("A.md"), entry("con"), entry("ok.md")], &mut side, &mut pending, &mut report);
        assert_eq!(side.files.keys().collect::<Vec<_>>(), vec!["ok.md"]);
        assert_eq!(report.failed.len(), 3, "{report:?}");
        assert!(side.unreadable.contains(&"a.md".to_string()));
    }
}
