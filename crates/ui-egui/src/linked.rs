//! Folders other apps share, linked to copies on this device (issue #862).
//!
//! On Android, File > Open > "Link a folder" opens the system's folder picker. A cloud app such
//! as Google Drive can share one of its folders there. NoteCraft does not sign in to anything:
//! the app that shares the folder does the uploading. The folder is copied into the notebooks
//! folder, the copy is opened as any notebook, and a sync copies changes both ways with
//! `notecraft_store::mirror`, which keeps both versions of a page changed on both sides.
//!
//! This module holds the links, runs one sync at a time on a worker thread, and says how each
//! link stands. Reaching the shared folder is the platform's (`shared_folder.android.rs`); the
//! rules are the same for any [`Remote`], and the tests here use a [`FolderRemote`].
//!
//! [`FolderRemote`]: notecraft_store::mirror::FolderRemote

use notecraft_store::mirror::{self, Link, Remote, Report};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime};

/// How often the links sync by themselves while NoteCraft is open.
pub const EVERY: Duration = Duration::from_secs(5 * 60);

/// What `LastSync::error` holds when Android took the folder's access back.
const NO_ACCESS: &str = "no-access";

/// One linked folder as File > Open shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub name: String,
    /// The copy on this device, as the window shows paths.
    pub here: String,
    /// How the last sync went, or that one is running.
    pub status: String,
    /// Conflicts and files left for the next sync, one line each.
    pub details: Vec<String>,
    pub syncing: bool,
}

/// The linked folders, for File > Open and File > Info.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    /// Whether this build can link a folder at all (Android only, today).
    pub offered: bool,
    pub rows: Vec<Row>,
    /// For File > Info: each copy on this device and the line that names its shared folder.
    pub copies: Vec<(PathBuf, String)>,
}

/// A sync finished.
#[derive(Clone, Debug)]
pub struct Done {
    pub id: String,
    pub here: PathBuf,
    /// Whether anything here changed, so the window reads the tree again.
    pub changed_here: bool,
    /// The line for the status bar.
    pub status: String,
}

/// The links, and the sync running for one of them.
pub struct Linked {
    dir: PathBuf,
    links: Vec<Link>,
    job: Option<(String, Receiver<(Link, bool)>)>,
    queue: Vec<String>,
    last_round: Option<Instant>,
}

impl Linked {
    /// The links saved in `dir` (a folder beside the settings file).
    pub fn load(dir: &Path) -> Linked {
        Linked { dir: dir.to_path_buf(), links: Link::load_all(dir), job: None, queue: Vec::new(), last_round: None }
    }

    pub fn links(&self) -> &[Link] {
        &self.links
    }

    pub fn get(&self, id: &str) -> Option<&Link> {
        self.links.iter().find(|l| l.id == id)
    }

    /// Links a shared folder, called `name`, to a new copy in `notebooks`. A folder linked
    /// already keeps its link. Answers the link's id.
    pub fn add(&mut self, name: &str, address: &str, notebooks: &Path) -> io::Result<String> {
        if let Some(link) = self.links.iter().find(|l| l.address == address) {
            return Ok(link.id.clone());
        }
        let base = notecraft_model::names::slug(name);
        let mut here = notebooks.join(&base);
        let mut n = 2;
        while here.exists() {
            here = notebooks.join(format!("{base}-{n}"));
            n += 1;
        }
        std::fs::create_dir_all(&here)?;
        let link = Link::new(name, address, &here);
        link.save(&self.dir)?;
        let id = link.id.clone();
        self.links.push(link);
        Ok(id)
    }

    /// Unlinks a folder. The copy on this device and the files in the shared folder both stay.
    pub fn forget(&mut self, id: &str) -> io::Result<Option<Link>> {
        Link::forget(&self.dir, id)?;
        self.queue.retain(|q| q != id);
        let at = self.links.iter().position(|l| l.id == id);
        Ok(at.map(|at| self.links.remove(at)))
    }

    pub fn syncing(&self) -> Option<&str> {
        self.job.as_ref().map(|(id, _)| id.as_str())
    }

    /// Starts syncing `id` with `remote` on a worker thread; `wake` asks for a frame when it is
    /// done. A sync already running makes this one wait its turn.
    pub fn start(&mut self, id: &str, remote: Box<dyn Remote + Send>, wake: impl Fn() + Send + 'static) {
        if self.job.is_some() {
            if self.syncing() != Some(id) && !self.queue.iter().any(|q| q == id) {
                self.queue.push(id.to_string());
            }
            return;
        }
        let Some(link) = self.get(id).cloned() else { return };
        let dir = self.dir.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut remote = remote;
        let spawned = std::thread::Builder::new().name("linked-folder-sync".into()).spawn(move || {
            let done = run(link, remote.as_mut(), &dir, SystemTime::now());
            let _ = tx.send(done);
            wake();
        });
        match spawned {
            Ok(_) => self.job = Some((id.to_string(), rx)),
            Err(error) => log::warn!("linked folder sync: no thread: {error}"),
        }
    }

    /// The next link waiting for its sync, once the running one is done.
    pub fn next_waiting(&mut self) -> Option<String> {
        if self.job.is_some() || self.queue.is_empty() {
            return None;
        }
        Some(self.queue.remove(0))
    }

    /// Whether every link is due for its sync: at start, and every [`EVERY`] after.
    pub fn round_due(&mut self, now: Instant) -> bool {
        if self.links.is_empty() || self.last_round.is_some_and(|at| now.duration_since(at) < EVERY) {
            return false;
        }
        self.last_round = Some(now);
        true
    }

    /// The sync that finished, if one did: its link is saved with what it saw.
    pub fn poll(&mut self) -> Option<Done> {
        let (id, rx) = self.job.as_ref()?;
        let (link, changed_here) = match rx.try_recv() {
            Ok(done) => done,
            Err(std::sync::mpsc::TryRecvError::Empty) => return None,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                log::warn!("linked folder sync {id} stopped without an answer");
                self.job = None;
                return None;
            }
        };
        self.job = None;
        if let Err(error) = link.save(&self.dir) {
            log::warn!("linked folder {}: could not save the link: {error}", link.id);
        }
        let status = format!("{}: {}", link.name, status(&link, false));
        let done = Done { id: link.id.clone(), here: link.here.clone(), changed_here, status };
        // A link unlinked while it synced stays unlinked.
        if let Some(slot) = self.links.iter_mut().find(|l| l.id == link.id) {
            *slot = link;
        } else {
            let _ = Link::forget(&self.dir, &done.id);
        }
        Some(done)
    }

    /// The link whose copy holds `path`.
    pub fn containing(&self, path: &Path) -> Option<&Link> {
        self.links.iter().find(|l| notecraft_store::cloud::is_within(path, &l.here))
    }

    /// The rows File > Open shows, and the lines File > Info shows.
    pub fn view(&self, offered: bool, show_path: &dyn Fn(&Path) -> String) -> View {
        let rows = self
            .links
            .iter()
            .map(|link| {
                let syncing = self.syncing() == Some(link.id.as_str());
                Row {
                    id: link.id.clone(),
                    name: link.name.clone(),
                    here: crate::i18n::format_message_id("ui.linked_copy_here", &[("path", &show_path(&link.here))]),
                    status: status(link, syncing),
                    details: details(link),
                    syncing,
                }
            })
            .collect();
        let copies =
            self.links.iter().map(|link| (link.here.clone(), crate::i18n::format_message_id("ui.linked_copy_of", &[("name", &link.name)]))).collect();
        View { offered, rows, copies }
    }
}

/// Syncs one link and keeps how it went. Answers the link and whether anything here changed.
pub fn run(mut link: Link, remote: &mut dyn Remote, dir: &Path, now: SystemTime) -> (Link, bool) {
    let kept = link.kept(dir);
    let result = std::fs::create_dir_all(&link.here).and_then(|()| mirror::sync(&link.here, remote, &mut link.manifest, &kept, now));
    match result {
        Ok(report) => {
            let changed = !report.received.is_empty() || !report.removed_here.is_empty() || !report.conflicts.is_empty();
            log::info!(
                "linked folder {}: {} sent, {} received, {} removed, {} conflicts, {} failed",
                link.id,
                report.sent.len(),
                report.received.len(),
                report.removed_here.len() + report.removed_there.len(),
                report.conflicts.len(),
                report.failed.len()
            );
            link.record(&report, None, now);
            (link, changed)
        }
        Err(error) => {
            log::warn!("linked folder {}: sync failed: {error}", link.id);
            let reason = if error.kind() == io::ErrorKind::PermissionDenied { NO_ACCESS.to_string() } else { error.to_string() };
            link.record(&Report::default(), Some(reason), now);
            (link, false)
        }
    }
}

/// How a link stands, in one line.
pub fn status(link: &Link, syncing: bool) -> String {
    if syncing {
        return crate::tl_id!("ui.linked_syncing").to_string();
    }
    let Some(last) = &link.last else { return crate::tl_id!("ui.linked_not_synced_yet").to_string() };
    match last.error.as_deref() {
        Some(NO_ACCESS) => crate::tl_id!("ui.linked_no_access").to_string(),
        Some(reason) => crate::i18n::format_message_id("ui.linked_sync_failed", &[("reason", reason)]),
        None => {
            let iso = notecraft_model::time::iso_from_secs(i64::try_from(last.at).unwrap_or(0));
            let time = notecraft_model::time::long_from_iso(&iso).unwrap_or(iso);
            crate::i18n::format_message_id(
                "ui.linked_synced_at",
                &[
                    ("time", &time),
                    ("sent", &last.sent.to_string()),
                    ("received", &last.received.to_string()),
                    ("removed", &last.removed.to_string()),
                ],
            )
        }
    }
}

/// The conflicts and failures of the last sync, a line each: a count, then the files.
pub fn details(link: &Link) -> Vec<String> {
    let Some(last) = &link.last else { return Vec::new() };
    let mut out = Vec::new();
    if !last.conflicts.is_empty() {
        out.push(crate::i18n::format_message_id("ui.linked_conflicts", &[("n", &last.conflicts.len().to_string())]));
        out.extend(last.conflicts.iter().take(5).map(|c| format!("  {}", c.copy)));
    }
    if !last.failed.is_empty() {
        out.push(crate::i18n::format_message_id("ui.linked_failed", &[("n", &last.failed.len().to_string())]));
        out.extend(last.failed.iter().take(5).map(|f| format!("  {}: {}", f.path, f.reason)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_store::mirror::FolderRemote;
    use notecraft_store::testing::TempDir;
    use std::fs;

    fn shared(t: &TempDir) -> PathBuf {
        let there = t.path().join("Drive").join("Travel");
        fs::create_dir_all(there.join("flights").join("monday")).expect("shared folder");
        fs::write(there.join("_node.toml"), "kind = \"notebook\"\ntitle = \"Travel\"\n").expect("notebook");
        fs::write(there.join("flights").join("_node.toml"), "kind = \"section\"\ntitle = \"Flights\"\n").expect("section");
        fs::write(there.join("flights").join("monday").join("index.html"), "<p>Leave at nine.</p>").expect("page");
        there
    }

    /// Link a folder, sync it, see how it stands, edit on both sides, unlink: the copy and the
    /// shared folder both outlive the link.
    #[test]
    fn a_linked_folder_is_copied_synced_and_unlinked_without_losing_anything() {
        let t = TempDir::new("linked-flow");
        let there = shared(&t);
        let notebooks = t.path().join("NoteCraft");
        let links = t.path().join("linked-folders");
        let mut linked = Linked::load(&links);
        let id = linked.add("Travel", &there.to_string_lossy(), &notebooks).expect("link");
        assert_eq!(linked.add("Travel", &there.to_string_lossy(), &notebooks).expect("again"), id, "one link per folder");
        let here = linked.get(&id).expect("link").here.clone();
        assert_eq!(here, notebooks.join("travel"));
        assert_eq!(status(linked.get(&id).expect("link"), false), crate::tl_id!("ui.linked_not_synced_yet"));

        let (link, changed) = run(linked.get(&id).cloned().expect("link"), &mut FolderRemote::new(&there), &links, SystemTime::now());
        assert!(changed);
        assert_eq!(link.last.as_ref().map(|l| l.received), Some(3));
        let line = status(&link, false);
        assert!(line.contains('3') && line.contains('0'), "{line}");
        assert_eq!(fs::read_to_string(here.join("flights/monday/index.html")).expect("copied"), "<p>Leave at nine.</p>");
        assert!(notecraft_store::tree::read_node(&here).is_some_and(|n| n.kind == notecraft_store::NodeKind::Notebook));

        fs::write(here.join("flights/monday/index.html"), "<p>phone</p>").expect("edit here");
        fs::write(there.join("flights/monday/index.html"), "<p>desktop</p>").expect("edit there");
        let (link, _) = run(link, &mut FolderRemote::new(&there), &links, SystemTime::now());
        let lines = details(&link);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(lines[1].contains("index-conflict-"), "{lines:?}");

        let shown = |p: &Path| p.to_string_lossy().into_owned();
        linked.links[0] = link;
        let view = linked.view(true, &shown);
        assert_eq!(view.rows.len(), 1);
        assert!(view.rows[0].here.contains(&here.to_string_lossy().into_owned()), "{:?}", view.rows[0]);
        assert_eq!(linked.containing(&here.join("flights")).map(|l| l.id.as_str()), Some(id.as_str()));

        let gone = linked.forget(&id).expect("forget").expect("was linked");
        assert_eq!(gone.id, id);
        assert!(Linked::load(&links).links().is_empty(), "the link is gone after a restart too");
        assert_eq!(fs::read_to_string(here.join("flights/monday/index.html")).expect("copy kept"), "<p>phone</p>");
        assert_eq!(fs::read_to_string(there.join("flights/monday/index.html")).expect("shared kept"), "<p>phone</p>");
    }

    /// A sync on the worker thread reports back through `poll`, and a second asked for while it
    /// runs waits its turn.
    #[test]
    fn syncs_run_one_at_a_time_on_a_worker() {
        let t = TempDir::new("linked-worker");
        let there = shared(&t);
        let other = t.path().join("Drive").join("Other");
        fs::create_dir_all(&other).expect("other");
        let notebooks = t.path().join("NoteCraft");
        let links = t.path().join("linked-folders");
        let mut linked = Linked::load(&links);
        let first = linked.add("Travel", &there.to_string_lossy(), &notebooks).expect("first");
        let second = linked.add("Other", &other.to_string_lossy(), &notebooks).expect("second");
        assert!(linked.round_due(Instant::now()));
        assert!(!linked.round_due(Instant::now()), "not again until the next round");

        linked.start(&first, Box::new(FolderRemote::new(&there)), || {});
        linked.start(&second, Box::new(FolderRemote::new(&other)), || {});
        assert_eq!(linked.syncing(), Some(first.as_str()));
        assert_eq!(linked.next_waiting(), None, "the second waits for the first");
        let done = loop {
            if let Some(done) = linked.poll() {
                break done;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(done.id, first);
        assert!(done.changed_here);
        assert!(done.status.starts_with("Travel: "), "{}", done.status);
        assert_eq!(linked.next_waiting(), Some(second));
        let reloaded = Linked::load(&links);
        assert!(reloaded.get(&first).is_some_and(|l| l.last.is_some()), "the result is saved");
    }

    #[test]
    fn a_folder_whose_access_was_taken_back_says_so() {
        let t = TempDir::new("linked-access");
        let mut link = Link::new("Travel", "content://x", t.path());
        link.record(&Report::default(), Some(NO_ACCESS.to_string()), SystemTime::now());
        assert_eq!(status(&link, false), crate::tl_id!("ui.linked_no_access"));
        link.record(&Report::default(), Some("gone".to_string()), SystemTime::now());
        assert_eq!(status(&link, false), crate::i18n::format_message_id("ui.linked_sync_failed", &[("reason", "gone")]));
        assert_eq!(status(&link, true), crate::tl_id!("ui.linked_syncing"));
    }
}
