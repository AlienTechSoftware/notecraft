//! Live file watcher for external folder sync (e.g. Syncthing, OneDrive, Dropbox).
//!
//! NoteCraft writes pages atomically through temporary files and renames. External sync
//! tools also create temporary staging files (`.syncthing.*.tmp`, `.stfolder`, `*.tmp`) and
//! update page directories outside the window's own thread. This watcher filters out sync
//! artifacts and the view's own known page revisions, debounces bursts over [`DEBOUNCE`],
//! and wakes the UI only when external changes settle on disk.

use notecraft_store::coordination::Revision;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// How long an external change must remain settled before notifying the view.
pub const DEBOUNCE: Duration = Duration::from_millis(150);

/// Which parts of the open workspace changed on disk outside this view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WatchChanges {
    pub page: bool,
    pub tree: bool,
}

/// Whether `path` belongs to a sync temporary file, backup folder, or internal metadata dir
/// that should never trigger a reload. Callers pass an entry name, or a path below the
/// watched root: the ancestors above the root are the person's own folder names, and a
/// notebooks folder under a `.stash` or `.stack` directory is not a sync temporary.
pub fn is_sync_temp(path: &Path) -> bool {
    for comp in path.components() {
        let name = comp.as_os_str().to_string_lossy();
        if name == ".git" || name == ".notecraft" {
            return true;
        }
        if name.starts_with(".st") || name.starts_with(".syncthing.") || name.starts_with("~syncthing~") || name.starts_with(".notecraft-tmp") {
            return true;
        }
    }
    let Some(file_name) = path.file_name().map(|n| n.to_string_lossy()) else {
        return false;
    };
    file_name.starts_with(".~")
        || file_name.starts_with("~$")
        || file_name.ends_with(".tmp")
        || file_name.ends_with(".part")
        || file_name.ends_with(".crdownload")
        || file_name.ends_with(".swp")
        || file_name.ends_with('~')
}

#[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
mod imp {
    use super::*;
    use notecraft_store::PageFormat;
    use std::collections::{BTreeMap, BTreeSet};
    use std::ffi::OsString;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Condvar, Mutex};
    use std::time::{Instant, SystemTime};

    const POLL_STEP: Duration = Duration::from_millis(50);
    #[cfg(target_os = "android")]
    const TREE_SCAN_STEP: Duration = Duration::from_millis(750);
    #[cfg(not(target_os = "android"))]
    const TREE_SCAN_STEP: Duration = Duration::from_millis(500);

    const RECHECK: Duration = Duration::from_secs(2);

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Stamp {
        size: u64,
        modified: Option<SystemTime>,
        // A sync tool can restore mtime after replacing a file.
        #[cfg(unix)]
        change: (u64, u64, i64, i64),
        #[cfg(not(unix))]
        created: Option<SystemTime>,
    }

    impl Stamp {
        fn of(meta: &std::fs::Metadata) -> Self {
            #[cfg(unix)]
            use std::os::unix::fs::MetadataExt;
            Self {
                size: meta.len(),
                modified: meta.modified().ok(),
                #[cfg(unix)]
                change: (meta.ino(), meta.nlink(), meta.ctime(), meta.ctime_nsec()),
                #[cfg(not(unix))]
                created: meta.created().ok(),
            }
        }

        fn read(path: &Path) -> Option<Self> {
            path.metadata().ok().map(|m| Self::of(&m))
        }

        /// When the file came to be as it is by the disk's own clock, whatever time a sync tool
        /// gave it.
        fn put_there(self) -> Option<SystemTime> {
            #[cfg(unix)]
            let at = u64::try_from(self.change.2).ok().map(|secs| SystemTime::UNIX_EPOCH + Duration::new(secs, self.change.3 as u32));
            #[cfg(not(unix))]
            let at = self.created;
            at
        }
    }

    #[derive(Default, PartialEq, Eq)]
    struct PageStamp {
        revision: Option<Revision>,
        index: Option<(PageFormat, Stamp)>,
        ink: Option<Stamp>,
        contents: [Option<u64>; 2],
        assets: Vec<(OsString, Stamp)>,
    }

    #[derive(Default)]
    struct OpenPage {
        base: Option<PageStamp>,
        pending: Option<(PageStamp, Instant)>,
        assets_dir: Option<Stamp>,
        checked: Option<Instant>,
    }

    impl OpenPage {
        fn poll(&mut self, dir: &Path, own: Option<&Revision>, stop: &AtomicBool, now: Instant) -> WatchChanges {
            let index = PageFormat::ALL.into_iter().find_map(|f| {
                let meta = dir.join(f.file_name()).metadata().ok()?;
                meta.is_file().then(|| (f, Stamp::of(&meta)))
            });
            let ink = Stamp::read(&dir.join("ink.svg"));
            let assets_dir = Stamp::read(&dir.join("assets"));
            let last = self.pending.as_ref().map(|(candidate, _)| candidate).or(self.base.as_ref());
            // Avoid spending most of the poll budget re-reading a large page.
            // A size or time change still gets checked on the very next poll.
            let bytes = index.map_or(0, |(_, s)| s.size).saturating_add(ink.map_or(0, |s| s.size));
            let interval = RECHECK.max(Duration::from_secs(bytes / (1024 * 1024)));
            let due = self.checked.is_none_or(|at| now.duration_since(at) >= interval);
            let files_changed = last.is_none_or(|s| s.index != index || s.ink != ink);
            if due || files_changed || self.assets_dir != assets_dir {
                let (revision, contents) = if !due
                    && !files_changed
                    && let Some(last) = last
                {
                    (last.revision.clone(), last.contents)
                } else {
                    self.checked = Some(now);
                    // Revision itself is only size and time. Check bytes too, but only for
                    // the open page. A sync can preserve both parts of the revision.
                    (
                        Revision::read(dir).ok(),
                        [
                            index.and_then(|(format, _)| fingerprint(&dir.join(format.file_name()), stop)),
                            ink.and_then(|_| fingerprint(&dir.join("ink.svg"), stop)),
                        ],
                    )
                };
                self.assets_dir = assets_dir;
                let assets = read_assets(dir, stop);
                let current = PageStamp { revision, index, ink, contents, assets };
                if self.base.is_none() {
                    self.base = Some(current);
                } else if self.base.as_ref() == Some(&current) {
                    self.pending = None;
                } else if self.pending.as_ref().is_none_or(|(s, _)| *s != current) {
                    self.pending = Some((current, now));
                }
            }
            if let Some((candidate, since)) = &self.pending
                && let Some(base) = &self.base
            {
                // A matching *old* revision cannot vouch for a same-size external edit.
                let saved =
                    own.is_some() && candidate.revision.as_ref() == own && candidate.revision != base.revision && candidate.assets == base.assets;
                if saved || now.duration_since(*since) >= DEBOUNCE {
                    let tree = candidate.index != base.index || candidate.contents[0] != base.contents[0];
                    self.base = self.pending.take().map(|(s, _)| s);
                    if !saved {
                        return WatchChanges { page: true, tree };
                    }
                }
            }
            WatchChanges::default()
        }
    }

    fn fingerprint(path: &Path, stop: &AtomicBool) -> Option<u64> {
        use std::hash::{DefaultHasher, Hasher};
        use std::io::Read;
        let mut file = std::fs::File::open(path).ok()?;
        let mut hash = DefaultHasher::new();
        let mut buffer = [0; 16384];
        while !stop.load(Ordering::Relaxed) {
            let n = file.read(&mut buffer).ok()?;
            if n == 0 {
                return Some(hash.finish());
            }
            hash.write(&buffer[..n]);
        }
        None
    }

    const PRIORITY: Duration = Duration::from_millis(400);
    const SAFETY: Duration = Duration::from_secs(30);
    /// The time spent looking, of each `POLL_STEP`.
    const BUDGET: Duration = Duration::from_millis(2);
    /// How many folders that seem unchanged are listed again in each `POLL_STEP`. Listing takes far
    /// longer than looking at the times: all at once, it kept real changes waiting.
    const RELISTS: usize = 4;

    #[derive(Default)]
    struct Work {
        folders: usize,
        listings: usize,
        relists: usize,
    }

    struct Folder {
        stamp: Option<Stamp>,
        file: Option<(&'static str, Stamp)>,
        children: BTreeSet<OsString>,
        protection: Option<notecraft_store::protect::State>,
        listed: Instant,
    }

    impl Folder {
        fn read(dir: &Path, stamp: Option<Stamp>, now: Instant, stop: &AtomicBool) -> Option<Self> {
            use notecraft_store::protect;
            let mut folder = Self { stamp, file: None, children: BTreeSet::new(), protection: None, listed: now };
            if stamp.is_none() {
                return Some(folder);
            }
            // As in store::tree::whole_listing, a duplicate can mean a missing
            // neighbour. Keep the previous snapshot if the retry also fails.
            for _ in 0..5 {
                let mut names = std::collections::HashSet::new();
                let mut torn = false;
                folder.children.clear();
                for entry in std::fs::read_dir(dir).ok()? {
                    if stop.load(Ordering::Relaxed) {
                        return None;
                    }
                    let entry = entry.ok()?;
                    let name = entry.file_name();
                    if !names.insert(name.clone()) {
                        torn = true;
                        break;
                    }
                    if name == "assets" || is_sync_temp(Path::new(&name)) {
                        continue;
                    }
                    let kind = entry.file_type().ok()?;
                    if kind.is_dir() || (kind.is_symlink() && linked_folder(&entry.path())) {
                        folder.children.insert(name);
                    }
                }
                if torn {
                    continue;
                }
                let node = dir.join("_node.toml").is_file();
                let name = notecraft_store::tree::page_file(dir).map(|(format, _)| format.file_name()).or_else(|| node.then_some("_node.toml"));
                folder.file = name.and_then(|name| Stamp::read(&dir.join(name)).map(|stamp| (name, stamp)));
                if node {
                    folder.protection = protect::state(dir);
                    if folder.protection == Some(protect::State::Locked) {
                        folder.children.clear();
                    }
                }
                return Some(folder);
            }
            None
        }
    }

    // Follow a notebook link by its visible name, but never walk back up the tree.
    fn linked_folder(path: &Path) -> bool {
        let Ok(target) = path.canonicalize() else { return false };
        target.is_dir() && !path.ancestors().skip(1).any(|p| p.canonicalize().is_ok_and(|a| a == target))
    }

    #[derive(Default)]
    struct Tree {
        // Path order puts parents before children. Insertions need no new walk
        // or copy of the tree. None means a folder has not yet been visited.
        // The keys come from read_dir. Comparing their native strings avoids
        // splitting both paths into components at every step in the map.
        nodes: BTreeMap<OsString, Option<Folder>>,
        cursor: Option<OsString>,
        pending: BTreeMap<PathBuf, Instant>,
        // When a folder was last reported, by the clock here, and when it last changed, by the
        // disk's own. New ones in it were read with it.
        named: BTreeMap<PathBuf, (SystemTime, SystemTime)>,
        walk_began: Option<SystemTime>,
        locked: BTreeSet<PathBuf>,
        nearby: BTreeSet<PathBuf>,
        started: Option<SystemTime>,
        initial: BTreeMap<PathBuf, Option<Stamp>>,
        refresh: bool,
        legacy: bool,
        reported: bool,
        priority_at: Option<Instant>,
        scan_at: Option<Instant>,
        walk_start: Option<Instant>,
        last_walk: Duration,
        debt: Duration,
    }

    impl Tree {
        fn is_locked(&self, path: &Path) -> bool {
            !self.locked.is_empty() && path.ancestors().any(|p| self.locked.contains(p))
        }

        fn forget(&mut self, path: &Path, stop: &AtomicBool) {
            let mut removed = vec![path.to_owned()];
            while let Some(dir) = removed.pop() {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                if let Some(Some(folder)) = self.nodes.remove(dir.as_os_str()) {
                    removed.extend(folder.children.into_iter().map(|name| dir.join(name)));
                }
            }
            self.pending.retain(|p, _| !p.starts_with(path));
            self.named.retain(|p, _| !p.starts_with(path));
            self.nearby.retain(|p| !p.starts_with(path));
            self.locked.retain(|p| !p.starts_with(path));
            self.initial.retain(|p, _| !p.starts_with(path));
            if self.cursor.as_deref().is_some_and(|p| Path::new(p).starts_with(path)) {
                self.cursor = path.parent().map(|p| p.as_os_str().to_owned());
            }
        }

        /// How long a folder that seems unchanged goes without being listed again. Every folder has
        /// to have its turn before the first one has its next, or the last ones never would: a step
        /// looks at up to 200 folders and lists `RELISTS` of them, so that takes 50 walks.
        fn relist_after(&self) -> Duration {
            SAFETY.max((self.last_walk + TREE_SCAN_STEP).saturating_mul(64))
        }

        fn visit(&mut self, dir: &Path, page: Option<&Path>, now: Instant, stop: &AtomicBool, work: &mut Work) {
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let relist_after = self.relist_after();
            let Some(node) = self.nodes.get_mut(dir.as_os_str()) else { return };
            work.folders += 1;
            let stamp = match dir.metadata() {
                Ok(meta) => Some(Stamp::of(&meta)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(_) => return,
            };
            if let Some(old) = node
                && old.stamp == stamp
                && (work.relists >= RELISTS || now.duration_since(old.listed) < relist_after)
            {
                // In-place edits do not change the containing directory. One
                // more stat covers the page head or the node metadata.
                let file = old.file.and_then(|(name, _)| Stamp::read(&dir.join(name)).map(|s| (name, s)));
                if file == old.file && (old.protection.is_none() || old.protection == notecraft_store::protect::state(dir)) {
                    return;
                }
                if let Some((name, _)) = file
                    && name != "_node.toml"
                {
                    old.file = file;
                    if page != Some(dir) {
                        self.pending.insert(dir.to_owned(), now);
                    }
                    return;
                }
            }

            work.listings += 1;
            work.relists += usize::from(node.as_ref().is_some_and(|old| old.stamp == stamp));
            let Some(current) = Folder::read(dir, stamp, now, stop) else { return };
            let old = node.take();
            if current.protection == Some(notecraft_store::protect::State::Locked) {
                self.locked.insert(dir.to_owned());
            } else {
                self.locked.remove(dir);
            }
            if let Some(old) = &old {
                let file_changed = old.file != current.file && page != Some(dir);
                if old.children != current.children || old.protection != current.protection || file_changed || old.stamp.is_some() != stamp.is_some()
                {
                    self.pending.insert(dir.to_owned(), now);
                }
                for name in old.children.difference(&current.children) {
                    self.forget(&dir.join(name), stop);
                }
            } else {
                // The first look is taken some time after the tree was read. Only a folder changed
                // since is read again: opening a large notebook must not read all of it twice, and
                // nor must the first page made in it.
                let since = |started: SystemTime| {
                    // A disk's clock may be a tick behind the one read here.
                    let (started, end) = (started - Duration::from_millis(10), SystemTime::now());
                    let since = |s: Stamp| s.modified.is_some_and(|t| t >= started && t <= end) || s.put_there().is_some_and(|t| t >= started);
                    [stamp, current.file.map(|(_, s)| s)].into_iter().flatten().any(since)
                };
                let changed = match (self.initial.remove(dir), self.started) {
                    (Some(before), _) => before != stamp,
                    (None, Some(started)) => since(started),
                    // Not there on the first walk. It is read with the folder it is in, unless that
                    // was read before this one had its page. The clock of a server can be well
                    // behind the one here, so only times of the disk itself are compared: at worst
                    // a page copied in is read twice.
                    (None, None) => {
                        let mut above = dir.ancestors().skip(1);
                        above
                            .find_map(|dir| {
                                if self.pending.contains_key(dir) { Some(false) } else { self.named.get(dir).map(|(_, changed)| since(*changed)) }
                            })
                            .unwrap_or(true)
                    }
                };
                if changed {
                    self.pending.insert(dir.to_owned(), now);
                }
            }
            for name in &current.children {
                if stop.load(Ordering::Relaxed) {
                    return;
                }
                if old.as_ref().is_none_or(|f| !f.children.contains(name)) {
                    self.nodes.entry(dir.join(name).into_os_string()).or_default();
                }
            }
            self.nodes.insert(dir.as_os_str().to_owned(), Some(current));
        }

        fn next(&mut self, page: Option<&Path>, now: Instant, stop: &AtomicBool, work: &mut Work) -> bool {
            use std::ops::Bound::{Excluded, Unbounded};
            if stop.load(Ordering::Relaxed) {
                return false;
            }
            let started = *self.walk_start.get_or_insert(now);
            let next = match &self.cursor {
                None => self.nodes.first_key_value(),
                Some(path) => self.nodes.range::<OsString, _>((Excluded(path), Unbounded)).next(),
            };
            let Some((path, _)) = next else {
                // If a walk itself takes longer than the safety interval,
                // leave room for several metadata-only walks between listings.
                self.last_walk = now.duration_since(started);
                // The new folders in one reported before this walk have been looked at by now.
                let began = self.walk_began.replace(SystemTime::now());
                self.named.retain(|_, (at, _)| began.is_none_or(|began| *at >= began));
                self.walk_start = None;
                self.cursor = None;
                self.started = None;
                self.initial.clear();
                return false;
            };
            let dir = path.clone();
            self.visit(Path::new(&dir), page, now, stop, work);
            self.cursor = Some(dir);
            true
        }

        // Check notebook metadata and the open page's siblings ahead of the
        // cold walk. A very wide folder still gets its own priority stat.
        fn queue_children(&mut self, dir: &Path) {
            if let Some(Some(folder)) = self.nodes.get(dir.as_os_str())
                && folder.children.len() <= 256
            {
                self.nearby.extend(folder.children.iter().map(|name| dir.join(name)));
            }
        }

        fn poll(&mut self, roots: &[PathBuf], page: Option<&Path>, stop: &AtomicBool, start: Instant) -> (bool, BTreeSet<PathBuf>) {
            let now = Instant::now();
            let mut work = Work::default();
            if self.priority_at.is_none_or(|at| now >= at) {
                self.priority_at = Some(now + PRIORITY);
                let queue = self.nearby.is_empty();
                for root in roots {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    self.visit(root, page, now, stop, &mut work);
                    if queue {
                        self.queue_children(root);
                    }
                }
                // A subpage can be several levels below its section.
                if let Some(parent) = page.and_then(Path::parent) {
                    let ancestors: Vec<_> = parent.ancestors().take_while(|p| !roots.iter().any(|r| r == p)).collect();
                    for dir in ancestors.into_iter().rev() {
                        self.visit(dir, page, now, stop, &mut work);
                    }
                    if queue {
                        self.queue_children(parent);
                    }
                }
            }

            while self.debt + start.elapsed() < BUDGET / 2 && work.folders < 100 && !stop.load(Ordering::Relaxed) {
                let Some(dir) = self.nearby.pop_first() else { break };
                self.visit(&dir, page, now, stop, &mut work);
            }

            // Charge a slow listing to subsequent slices. Never delay the open
            // page or the roots behind the rest of the notebook.
            if self.scan_at.is_none_or(|at| now >= at) {
                while work.folders + work.listings < 200 && self.debt + start.elapsed() < BUDGET {
                    if !self.next(page, now, stop, &mut work) {
                        self.scan_at = Some(now + TREE_SCAN_STEP);
                        break;
                    }
                }
            }
            let due: Vec<_> =
                self.pending.iter().filter(|(_, since)| now.duration_since(**since) >= DEBOUNCE).take(64).map(|(dir, _)| dir.clone()).collect();
            let mut folders = BTreeSet::new();
            for dir in due {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                // Confirm the folder is quiet even if the next walk is minutes away.
                self.visit(&dir, page, now, stop, &mut work);
                if self.pending.get(&dir).is_some_and(|since| *since < now) {
                    self.pending.remove(&dir);
                    folders.insert(dir);
                }
            }
            let at = SystemTime::now();
            for dir in &folders {
                let known = self.nodes.get(dir.as_os_str()).and_then(Option::as_ref);
                // A folder moved in has the time of its last page, and that of the move beside it.
                let changed =
                    known.and_then(|folder| folder.stamp.map(|s| s.modified.max(s.put_there()))).flatten().map_or(at, |changed| changed.min(at));
                self.named.insert(dir.clone(), (at, changed));
            }
            // A blocked mount or a descheduled thread can use a whole poll
            // without using the CPU. Bound the debt so the walk still advances.
            self.debt = (self.debt + start.elapsed()).saturating_sub(BUDGET).min(BUDGET * 4);
            let unknown = !self.reported && self.refresh && (!self.legacy || self.started.is_none());
            if unknown {
                self.reported = true;
                folders.clear();
            }
            (unknown || !folders.is_empty(), folders)
        }
    }

    #[derive(Default)]
    struct Target {
        roots: Vec<PathBuf>,
        roots_gen: u64,
        reconcile: bool,
        initial_refresh: bool,
        initial: BTreeMap<PathBuf, Option<Stamp>>,
        started: Option<SystemTime>,
        page: Option<PathBuf>,
        page_gen: u64,
        own_revision: Option<Revision>,
    }

    #[derive(Default)]
    struct WorkerSignal {
        stopped: bool,
        has_target: bool,
        generation: u64,
    }

    #[derive(Default)]
    struct Notifications {
        flags: WatchChanges,
        folders: BTreeSet<PathBuf>,
        delivered: BTreeSet<PathBuf>,
    }

    impl Notifications {
        fn publish(&mut self, hit: WatchChanges, folders: BTreeSet<PathBuf>) {
            self.flags.page |= hit.page;
            if hit.tree {
                // An unknown change wins over any specific folders in the same batch.
                if folders.is_empty() {
                    self.folders.clear();
                } else if !self.flags.tree || !self.folders.is_empty() {
                    self.folders.extend(folders);
                }
                self.flags.tree = true;
            }
        }
    }

    struct Shared {
        stop: AtomicBool,
        wake: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
        target: Mutex<Target>,
        changes: Mutex<Notifications>,
        signal: Mutex<WorkerSignal>,
        cv: Condvar,
    }

    /// Background watcher that debounces external disk changes under the open notebook root
    /// and active page folder.
    pub struct FileWatcher {
        shared: Arc<Shared>,
        worker: Option<std::thread::JoinHandle<()>>,
    }

    impl Default for FileWatcher {
        fn default() -> Self {
            Self::new()
        }
    }

    impl FileWatcher {
        pub fn new() -> Self {
            let shared = Arc::new(Shared {
                stop: AtomicBool::new(false),
                wake: Mutex::new(None),
                target: Mutex::new(Target::default()),
                changes: Mutex::default(),
                signal: Mutex::new(WorkerSignal::default()),
                cv: Condvar::new(),
            });
            let bg = Arc::clone(&shared);
            let worker = std::thread::Builder::new().name("notecraft-file-watcher".into()).spawn(move || run_loop(&bg)).ok();
            Self { shared, worker }
        }

        pub fn set_wake(&self, wake: Arc<dyn Fn() + Send + Sync>) {
            if let Ok(mut guard) = self.shared.wake.lock() {
                *guard = Some(wake);
            }
        }

        /// The single-root API also signals when its initial snapshot is ready.
        pub fn watch(&self, root: &Path, page: Option<&Path>, own_revision: Option<Revision>) {
            self.set_target(&[root.to_path_buf()], page, own_revision, true, None);
        }

        pub fn watch_roots(&self, roots: &[PathBuf], page: Option<&Path>, own_revision: Option<Revision>) {
            self.set_target(roots, page, own_revision, false, None);
        }

        /// [`Self::watch_roots`] for a tree that was read at `read_at`: what changed since is
        /// reported too, though the watching begins only now.
        pub fn watch_tree(&self, roots: &[PathBuf], page: Option<&Path>, own_revision: Option<Revision>, read_at: SystemTime) {
            self.set_target(roots, page, own_revision, false, Some(read_at));
        }

        fn set_target(
            &self,
            roots: &[PathBuf],
            page: Option<&Path>,
            own_revision: Option<Revision>,
            initial_refresh: bool,
            read_at: Option<SystemTime>,
        ) {
            let page_buf = page.map(Path::to_path_buf);
            if let Ok(mut target) = self.shared.target.lock() {
                let roots_changed = target.roots.as_slice() != roots;
                let page_changed = target.page.as_ref() != page_buf.as_ref();
                if roots_changed {
                    target.started = Some(read_at.unwrap_or_else(SystemTime::now));
                    target.initial_refresh = initial_refresh;
                    // Capture the priority folders once. Even a new directory can
                    // have an mtime just before now on a coarse clock.
                    // With the time of reading, what changed since says so by itself.
                    target.initial = if read_at.is_some() {
                        BTreeMap::new()
                    } else {
                        roots.iter().map(PathBuf::as_path).chain(page.and_then(Path::parent)).map(|dir| (dir.to_owned(), Stamp::read(dir))).collect()
                    };
                    if let Ok(mut changes) = self.shared.changes.lock() {
                        // When a root survives, its old observations and any
                        // pending edits are about to lose their baseline.
                        target.reconcile |= target.roots.iter().any(|root| roots.contains(root)) || changes.flags.tree;
                        changes.folders.clear();
                    }
                    target.roots = roots.to_vec();
                    target.roots_gen = target.roots_gen.wrapping_add(1);
                }
                if page_changed {
                    target.page = page_buf;
                    target.page_gen = target.page_gen.wrapping_add(1);
                }
                if roots_changed || page_changed || target.own_revision != own_revision {
                    target.own_revision = own_revision;
                }
                if roots_changed || page_changed {
                    // Share the wait mutex so a target update cannot lose its wake.
                    if let Ok(mut signal) = self.shared.signal.lock() {
                        signal.has_target = true;
                        signal.generation = signal.generation.wrapping_add(1);
                        self.shared.cv.notify_all();
                    }
                }
            }
        }

        pub fn note_own_revision(&self, page: &Path, revision: Option<Revision>) {
            if let Ok(mut target) = self.shared.target.lock()
                && target.page.as_deref() == Some(page)
            {
                target.own_revision = revision;
            }
        }

        pub fn take_changes(&self) -> WatchChanges {
            let Ok(mut changes) = self.shared.changes.lock() else { return WatchChanges::default() };
            let flags = std::mem::take(&mut changes.flags);
            if flags.tree {
                changes.delivered = std::mem::take(&mut changes.folders);
            }
            flags
        }

        /// Drain the folders for the last tree change returned by `take_changes`.
        /// An empty list for a tree change means the entire tree needs refreshing.
        pub fn take_changed_folders(&self) -> Vec<PathBuf> {
            let Ok(mut changes) = self.shared.changes.lock() else { return Vec::new() };
            std::mem::take(&mut changes.delivered).into_iter().collect()
        }
    }

    impl Drop for FileWatcher {
        fn drop(&mut self) {
            self.shared.stop.store(true, Ordering::Relaxed);
            if let Ok(mut signal) = self.shared.signal.lock() {
                signal.stopped = true;
                signal.generation = signal.generation.wrapping_add(1);
                self.shared.cv.notify_all();
            }
            if let Some(handle) = self.worker.take() {
                let _ = handle.join();
            }
        }
    }

    fn run_loop(shared: &Shared) {
        let mut tracked_roots_gen: u64 = 0;
        let mut tracked_page_gen: u64 = 0;
        let mut open = OpenPage::default();
        let mut open_dir: Option<PathBuf> = None;
        let mut tree = Tree::default();

        loop {
            {
                let Ok(signal) = shared.signal.lock() else { return };
                if signal.stopped {
                    return;
                }
                let generation = signal.generation;
                let wait_for = if signal.has_target { POLL_STEP } else { DEBOUNCE };
                let Ok((signal, _)) = shared.cv.wait_timeout_while(signal, wait_for, |signal| !signal.stopped && signal.generation == generation)
                else {
                    return;
                };
                if signal.stopped {
                    return;
                }
            }

            let (roots_gen, page_gen, roots, page, own_rev, initial_refresh, started, initial, reconcile) = {
                let Ok(mut target) = shared.target.lock() else { continue };
                (
                    target.roots_gen,
                    target.page_gen,
                    target.roots.clone(),
                    target.page.clone(),
                    target.own_revision.clone(),
                    target.initial_refresh,
                    target.started,
                    std::mem::take(&mut target.initial),
                    std::mem::take(&mut target.reconcile),
                )
            };

            let start = Instant::now();
            // Compare the new page with the tree's last observation before
            // the tree starts leaving that file to the open-page watcher.
            let switching = page_gen != tracked_page_gen && tracked_roots_gen != 0;
            // Pages whose change would fall between the two watches: they alone are read again.
            let mut between = BTreeSet::new();
            let before = if switching {
                if open.pending.is_some() {
                    between.extend(open_dir.take());
                }
                page.as_ref().and_then(|dir| tree.nodes.get(dir.as_os_str())).and_then(Option::as_ref).and_then(|f| f.file)
            } else {
                None
            };
            if page_gen != tracked_page_gen {
                tracked_page_gen = page_gen;
                open_dir.clone_from(&page);
                open = OpenPage::default();
                tree.priority_at = None;
                tree.nearby.clear();
            }
            if roots_gen != tracked_roots_gen {
                tracked_roots_gen = roots_gen;
                tree = Tree {
                    nodes: roots.iter().map(|path| (path.as_os_str().to_owned(), None)).collect(),
                    started,
                    initial,
                    refresh: initial_refresh && !roots.is_empty(),
                    legacy: initial_refresh,
                    ..Tree::default()
                };
            }

            let (tree_hit, mut folders) = tree.poll(&roots, page.as_deref(), &shared.stop, start);
            let unknown = tree_hit && folders.is_empty();
            if shared.stop.load(Ordering::Relaxed) {
                return;
            }
            let hit = if let Some(dir) = page.as_deref()
                && !tree.is_locked(dir)
            {
                open.poll(dir, own_rev.as_ref(), &shared.stop, Instant::now())
            } else {
                open = OpenPage::default();
                WatchChanges::default()
            };
            if switching && let Some(dir) = &page {
                let after = open.base.as_ref().and_then(|s| s.index).map(|(format, stamp)| (format.file_name(), stamp));
                if before.is_none() || before != after {
                    between.insert(dir.clone());
                }
            }
            if hit.tree {
                between.extend(page);
            }
            let tree_hit = tree_hit || reconcile || !between.is_empty();
            // No folders at all says that anything may have changed, and stays so.
            if reconcile {
                folders.clear();
            } else if !unknown {
                folders.append(&mut between);
            }
            if hit.page || tree_hit {
                {
                    let Ok(target) = shared.target.lock() else { return };
                    if target.roots_gen != roots_gen || shared.stop.load(Ordering::Relaxed) {
                        continue;
                    }
                    if let Ok(mut c) = shared.changes.lock() {
                        if !tree.locked.is_empty() {
                            let outside = |p: &PathBuf| p.parent().is_none_or(|dir| !tree.is_locked(dir));
                            c.delivered.retain(outside);
                            c.folders.retain(outside);
                        }
                        c.publish(WatchChanges { page: hit.page && target.page_gen == page_gen, tree: tree_hit }, folders);
                    }
                }
                if let Some(wake) = shared.wake.lock().ok().and_then(|g| g.clone()) {
                    wake();
                }
            }
        }
    }

    fn read_assets(dir: &Path, stop: &AtomicBool) -> Vec<(OsString, Stamp)> {
        let mut assets = Vec::new();
        let assets_dir = dir.join("assets");
        if let Ok(entries) = std::fs::read_dir(&assets_dir) {
            for entry in entries.flatten() {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                // Judged by name alone: the folders above the page are the person's
                // own, and one of them starting with `.st` must not hide every asset.
                if is_sync_temp(Path::new(&entry.file_name())) {
                    continue;
                }
                if let Ok(meta) = entry.metadata()
                    && meta.is_file()
                {
                    assets.push((entry.file_name(), Stamp::of(&meta)));
                }
            }
        }
        assets.sort_by(|a, b| a.0.cmp(&b.0));
        assets
    }

    #[cfg(test)]
    mod scans {
        use super::*;
        use notecraft_store::testing::TempDir;

        #[test]
        fn watched_page_name_agrees_with_the_store() {
            let dir = notecraft_store::testing::TempDir::new("watch-case");
            std::fs::write(dir.path().join("INDEX.MD"), "# One").unwrap();
            let folder = Folder::read(dir.path(), Stamp::read(dir.path()), Instant::now(), &AtomicBool::new(false)).unwrap();
            let page = notecraft_store::tree::page_file(dir.path());
            assert_eq!(folder.file.map(|(name, _)| name), page.map(|(format, _)| format.file_name()));
        }

        /// The clock of a server can be behind: what comes after a folder was reported can then seem
        /// to have been there before.
        #[test]
        fn a_page_whose_file_comes_late_is_reported_when_the_disks_clock_is_behind() {
            let dir = notecraft_store::testing::TempDir::new("watch-slow-clock");
            let (section, page) = (dir.path().join("section"), dir.path().join("section/page"));
            std::fs::create_dir(&section).unwrap();
            let (stop, roots) = (AtomicBool::new(false), [dir.path().to_path_buf()]);
            let mut tree = Tree { nodes: [(dir.path().as_os_str().to_owned(), None)].into(), ..Tree::default() };
            let reported = |tree: &mut Tree, folder: &Path| {
                let end = Instant::now() + Duration::from_secs(10);
                while Instant::now() < end {
                    if tree.poll(&roots, None, &stop, Instant::now()).1.contains(folder) {
                        return true;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                false
            };
            assert!(reported(&mut tree, dir.path()));
            std::fs::create_dir(&page).unwrap();
            assert!(reported(&mut tree, &section));
            // As it is with the clock here five minutes ahead of the disk's, and with so many other
            // folders that the page's own has not been looked at yet.
            for (at, _) in tree.named.values_mut() {
                *at += Duration::from_secs(300);
            }
            tree.nodes.insert(page.clone().into_os_string(), None);
            std::thread::sleep(Duration::from_millis(20));
            std::fs::write(page.join("index.md"), "# Late").unwrap();
            assert!(reported(&mut tree, &page));
        }

        /// A section with its pages can be told of before the walk has come to all of them.
        #[test]
        fn the_pages_of_a_section_moved_in_are_not_told_of_one_by_one() {
            let dir = TempDir::new("watch-moved-section");
            let (root, elsewhere) = (dir.path().join("root"), dir.path().join("elsewhere"));
            std::fs::create_dir(&root).unwrap();
            for n in 0..50 {
                let page = elsewhere.join(format!("page-{n}"));
                std::fs::create_dir_all(&page).unwrap();
                std::fs::write(page.join("index.md"), "# One").unwrap();
            }
            std::thread::sleep(Duration::from_millis(50));
            let (stop, roots) = (AtomicBool::new(false), [root.clone()]);
            let mut tree = Tree { nodes: [(root.as_os_str().to_owned(), None)].into(), ..Tree::default() };
            // On a busy computer the watcher is behind: it looks at the roots and tells what is due,
            // and comes to the folders in them later.
            let told = |tree: &mut Tree, folder: &Path| {
                let end = Instant::now() + Duration::from_secs(10);
                while Instant::now() < end {
                    tree.debt = BUDGET;
                    if tree.poll(&roots, None, &stop, Instant::now()).1.contains(folder) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                panic!("{folder:?} was not told of");
            };
            told(&mut tree, &root);
            let section = root.join("section");
            std::fs::rename(&elsewhere, &section).unwrap();
            told(&mut tree, &root);
            let mut work = Work::default();
            tree.visit(&section, None, Instant::now(), &stop, &mut work);
            #[cfg(target_os = "linux")]
            assert!(tree.pending.contains_key(&section), "it was put there after the folder it is in was told of");
            if tree.pending.contains_key(&section) {
                told(&mut tree, &section);
            }
            while tree.next(None, Instant::now(), &stop, &mut work) {}
            assert!(work.folders > 50);
            assert_eq!(tree.pending.keys().collect::<Vec<_>>(), Vec::<&PathBuf>::new());
        }

        #[test]
        fn idle_polls_reuse_the_open_revision_until_recheck() {
            let dir = TempDir::new("watch-revision-work");
            std::fs::write(dir.path().join("index.md"), "# One").expect("page");
            let stop = AtomicBool::new(false);
            let now = Instant::now();
            let mut open = OpenPage::default();
            let mut reads = 0;
            for step in 0..=40 {
                let last = open.checked;
                assert_eq!(open.poll(dir.path(), None, &stop, now + POLL_STEP * step), WatchChanges::default());
                reads += usize::from(last != open.checked);
            }
            assert_eq!(reads, 2);
        }

        #[test]
        fn locking_a_section_forgets_descendants_and_queued_changes() {
            let dir = TempDir::new("watch-section-locked");
            let section = dir.path();
            let page = section.join("inside");
            std::fs::create_dir(&page).expect("page");
            std::fs::write(section.join("_node.toml"), "protected = true\n").expect("section metadata");
            let mark = section.join(notecraft_store::protect::OPEN_MARK);
            std::fs::write(&mark, "open").expect("unlocked");
            let mut tree = Tree::default();
            tree.nodes.insert(section.as_os_str().to_owned(), None);
            let stop = AtomicBool::new(false);
            let now = Instant::now();
            let mut work = Work::default();
            while tree.next(None, now, &stop, &mut work) {}
            assert!(tree.nodes.contains_key(page.as_os_str()));
            tree.pending.insert(page.clone(), now);
            tree.cursor = Some(page.clone().into_os_string());
            std::fs::write(mark, "sealed").expect("locking");
            tree.visit(section, None, now, &stop, &mut work);
            assert!(!tree.nodes.contains_key(page.as_os_str()));
            assert!(!tree.pending.contains_key(&page));
            assert_ne!(tree.cursor.as_deref(), Some(page.as_os_str()));
        }

        #[test]
        fn a_long_walk_does_not_turn_every_visit_into_a_listing() {
            let dir = TempDir::new("watch-slow-walk");
            let stop = AtomicBool::new(false);
            let mut tree = Tree::default();
            tree.nodes.insert(dir.path().as_os_str().to_owned(), None);
            let now = Instant::now();
            let mut work = Work::default();
            assert!(tree.next(None, now, &stop, &mut work));
            assert!(!tree.next(None, now + SAFETY, &stop, &mut work));
            assert!(tree.next(None, now + SAFETY + POLL_STEP, &stop, &mut work));
            assert_eq!((work.folders, work.listings), (2, 1));
        }

        /// With this many, a walk ends long before every folder that is due could be listed.
        #[test]
        fn every_folder_is_listed_again_in_its_turn() {
            let dir = TempDir::new("watch-turns");
            for n in 0..1_000 {
                std::fs::create_dir(dir.path().join(n.to_string())).expect("page");
            }
            let stop = AtomicBool::new(false);
            let mut tree = Tree::default();
            tree.nodes.insert(dir.path().as_os_str().to_owned(), None);
            let began = Instant::now();
            let mut now = began;
            // The steps `poll` takes, on a clock of their own.
            while now < began + Duration::from_secs(150) {
                let mut work = Work::default();
                let mut walking = true;
                while walking && work.folders + work.listings < 200 {
                    walking = tree.next(None, now, &stop, &mut work);
                }
                now += if walking { POLL_STEP } else { TREE_SCAN_STEP };
            }
            let missed = tree.nodes.values().flatten().filter(|folder| folder.listed < began + SAFETY).count();
            assert_eq!(missed, 0, "folders never listed again");
        }

        #[test]
        fn unchanged_folders_need_no_listings_until_the_safety_pass() {
            let dir = TempDir::new("watch-count-work");
            for n in 0..16 {
                let page = dir.path().join(n.to_string());
                std::fs::create_dir(&page).expect("page");
                std::fs::write(page.join("index.md"), "# Page").expect("index");
            }
            let stop = AtomicBool::new(false);
            let root = dir.path().to_owned();
            let mut tree = Tree::default();
            tree.nodes.insert(root.clone().into_os_string(), None);
            let now = Instant::now();
            let mut work = Work::default();
            while tree.next(None, now, &stop, &mut work) {}
            assert_eq!((work.folders, work.listings), (17, 17));
            let mut work = Work::default();
            while tree.next(None, now, &stop, &mut work) {}
            assert_eq!((work.folders, work.listings), (17, 0));

            let page = root.join("15");
            std::fs::create_dir(page.join("child")).expect("subpage");
            let later = now + tree.relist_after();
            let mut work = Work::default();
            while tree.next(None, later, &stop, &mut work) {}
            assert_eq!((work.folders, work.listings), (18, RELISTS + 2), "the changed folder, its new one and a few of the others");
            assert!(tree.pending.contains_key(&page));
            // The others have their turn in the walks that follow, and then none is due.
            let mut listed = Vec::new();
            for _ in 0..5 {
                let mut work = Work::default();
                while tree.next(None, later, &stop, &mut work) {}
                listed.push(work.listings);
            }
            assert_eq!(listed, [RELISTS, RELISTS, RELISTS, 0, 0]);
            stop.store(true, Ordering::Relaxed);
            let mut work = Work::default();
            assert!(!tree.next(None, now, &stop, &mut work));
            assert_eq!(work.folders, 0);
        }
    }
}

#[cfg(any(target_arch = "wasm32", target_os = "ios"))]
mod imp {
    use super::*;

    pub struct FileWatcher;

    impl Default for FileWatcher {
        fn default() -> Self {
            Self::new()
        }
    }

    impl FileWatcher {
        pub fn new() -> Self {
            Self
        }

        pub fn set_wake(&self, _wake: Arc<dyn Fn() + Send + Sync>) {}

        pub fn watch(&self, _root: &Path, _page: Option<&Path>, _own_revision: Option<Revision>) {}

        pub fn watch_roots(&self, _roots: &[PathBuf], _page: Option<&Path>, _own_revision: Option<Revision>) {}

        /// The time is of any clock: the browser build has one of its own.
        pub fn watch_tree(&self, _roots: &[PathBuf], _page: Option<&Path>, _own_revision: Option<Revision>, _read_at: impl Sized) {}

        pub fn note_own_revision(&self, _page: &Path, _revision: Option<Revision>) {}

        pub fn take_changed_folders(&self) -> Vec<PathBuf> {
            Vec::new()
        }

        pub fn take_changes(&self) -> WatchChanges {
            WatchChanges::default()
        }
    }
}

pub use imp::FileWatcher;

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn a_change_during_the_initial_scan_is_reported_once() {
        let dir = notecraft_store::testing::TempDir::new("watch-race");
        let root = dir.path().join("notebooks");
        std::fs::create_dir(&root).expect("root");
        let watcher = FileWatcher::new();
        let (tx, rx) = std::sync::mpsc::channel();
        // Hold the real worker in its first callback until the change is on disk.
        let resume = Arc::new(std::sync::Barrier::new(2));
        let barrier = Arc::clone(&resume);
        watcher.set_wake(Arc::new(move || {
            let _ = tx.send(());
            barrier.wait();
        }));
        watcher.watch(dir.path(), None, None);
        rx.recv_timeout(Duration::from_secs(5)).expect("first baseline");
        assert!(watcher.take_changes().tree);
        let (tx, rx) = std::sync::mpsc::channel();
        watcher.set_wake(Arc::new(move || {
            let _ = tx.send(());
        }));
        watcher.watch_roots(std::slice::from_ref(&root), None, None);
        let result = std::fs::create_dir(root.join("new-notebook"));
        resume.wait();
        result.expect("create notebook");
        rx.recv_timeout(Duration::from_secs(5)).expect("initial change");
        assert!(watcher.take_changes().tree);
        // Every folder that changed since is named, so that only those are read again.
        assert!(watcher.take_changed_folders().iter().any(|folder| root.join("new-notebook").starts_with(folder)));
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn external_page_metadata_edits_identify_the_changed_folders_once() {
        let dir = notecraft_store::testing::TempDir::new("watch-page-metadata");
        let md = dir.path().join("book/section/first");
        let html = dir.path().join("book/section/second");
        std::fs::create_dir_all(&md).expect("markdown");
        std::fs::create_dir_all(&html).expect("html");
        std::fs::write(md.join("index.md"), "---\norder: 1\n---\n").expect("order");
        std::fs::write(html.join("index.html"), "<title>A</title>").expect("title");
        let (watcher, rx) = listening();
        watcher.watch(dir.path(), None, None);
        rx.recv_timeout(Duration::from_secs(5)).expect("baseline");
        assert!(watcher.take_changes().tree);
        assert!(watcher.take_changed_folders().is_empty());
        std::fs::write(md.join("index.md"), "---\norder: 20\n---\n").expect("new order");
        std::fs::write(html.join("index.html"), "<title>Updated</title>").expect("new title");
        let mut changed = Vec::new();
        while changed.len() < 2 {
            rx.recv_timeout(Duration::from_secs(5)).expect("tree change");
            assert!(watcher.take_changes().tree);
            changed.extend(watcher.take_changed_folders());
        }
        changed.sort();
        assert_eq!(changed, [md, html]);
        assert!(watcher.take_changed_folders().is_empty());
        assert_eq!(watcher.take_changes(), WatchChanges::default());
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn changes_after_ten_thousand_folders_are_still_reported() {
        let dir = notecraft_store::testing::TempDir::new("watch-many");
        let section = dir.path().join("section");
        std::fs::create_dir(&section).expect("section");
        for i in 0..10_001 {
            std::fs::create_dir(section.join(i.to_string())).expect("page");
        }
        let (watcher, rx) = listening();
        watcher.watch(dir.path(), None, None);
        rx.recv_timeout(Duration::from_secs(180)).expect("baseline");
        assert!(watcher.take_changes().tree);
        // Pick the last directory in the listing, regardless of the mount's order.
        let last = std::fs::read_dir(&section).expect("pages").last().expect("last").expect("entry").path();
        std::fs::create_dir(last.join("new-child")).expect("new child");
        rx.recv_timeout(Duration::from_secs(180)).expect("change beyond the old cutoff");
        assert!(watcher.take_changes().tree);
        assert!(watcher.take_changed_folders().contains(&last));
    }

    #[cfg(all(unix, not(target_os = "ios")))]
    #[test]
    fn linked_notebook_changes_keep_the_link_path_and_skip_cycles() {
        let dir = notecraft_store::testing::TempDir::new("watch-link");
        let root = dir.path().join("root");
        let target = dir.path().join("elsewhere");
        std::fs::create_dir_all(&root).expect("root");
        std::fs::create_dir_all(target.join("section")).expect("section");
        std::os::unix::fs::symlink(&target, root.join("book")).expect("link");
        std::os::unix::fs::symlink(&root, target.join("loop")).expect("cycle");
        let (watcher, rx) = listening();
        watcher.watch(&root, None, None);
        rx.recv_timeout(Duration::from_secs(5)).expect("baseline");
        assert!(watcher.take_changes().tree);
        std::fs::create_dir(target.join("section/added")).expect("new page");
        rx.recv_timeout(Duration::from_secs(5)).expect("change under link");
        assert!(watcher.take_changes().tree);
        assert_eq!(watcher.take_changed_folders(), [root.join("book/section")]);
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    fn listening() -> (FileWatcher, std::sync::mpsc::Receiver<()>) {
        // What a test has only just made would count as made since the watching began.
        std::thread::sleep(Duration::from_millis(30));
        let watcher = FileWatcher::new();
        let (tx, rx) = std::sync::mpsc::channel();
        watcher.set_wake(Arc::new(move || {
            let _ = tx.send(());
        }));
        (watcher, rx)
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn watch_roots_does_not_refresh_an_unchanged_tree() {
        let dir = notecraft_store::testing::TempDir::new("watch-quiet-root");
        let page = dir.path().join("page");
        std::fs::create_dir_all(&page).expect("page");
        std::fs::write(page.join("index.md"), "# One").expect("initial page");
        std::fs::write(page.join("ink.svg"), "").expect("initial ink");
        let (watcher, rx) = listening();
        watcher.watch(&page, Some(&page), None);
        rx.recv_timeout(Duration::from_secs(5)).expect("page baseline");
        assert!(watcher.take_changes().tree);

        // An ink change gives us a wake after the switch without changing the tree.
        watcher.watch_roots(&[dir.path().to_owned()], Some(&page), None);
        std::fs::write(page.join("ink.svg"), "<svg/>").expect("ink");
        rx.recv_timeout(Duration::from_secs(5)).expect("ink change");
        assert_eq!(watcher.take_changes(), WatchChanges { page: true, tree: false });
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn open_page_reports_rewrite_with_restored_time_and_size() {
        let dir = notecraft_store::testing::TempDir::new("watch-restored-page");
        let page = dir.path().join("page");
        std::fs::create_dir_all(&page).expect("create page");
        let index = page.join("index.md");
        std::fs::write(&index, "# One").expect("initial page");
        let modified = index.metadata().expect("stat").modified().expect("time");
        let (watcher, rx) = listening();
        watcher.watch(dir.path(), Some(&page), Revision::read(&page).ok());
        rx.recv_timeout(Duration::from_secs(5)).expect("baseline");
        assert!(watcher.take_changes().tree);
        std::fs::write(&index, "# Two").expect("external edit");
        std::fs::File::options().write(true).open(index).expect("open").set_modified(modified).expect("restore time");
        loop {
            rx.recv_timeout(Duration::from_secs(5)).expect("external change");
            if watcher.take_changes().page {
                break;
            }
        }
    }

    #[test]
    fn sync_temp_files_are_filtered_out() {
        for ignored in [
            Path::new(".stfolder"),
            Path::new(".stversions/page/index.md"),
            Path::new("notebook/.stignore"),
            Path::new("page/.syncthing.index.md.tmp"),
            Path::new("page/~syncthing~ink.svg.tmp"),
            Path::new("page/index.md.tmp"),
            Path::new("page/index.html~"),
            Path::new("page/.~lock.index.md#"),
            Path::new("page/assets/pic.png.part"),
            Path::new(".git/HEAD"),
            Path::new("page/.notecraft/versions/123"),
        ] {
            assert!(is_sync_temp(ignored), "expected sync temp to be ignored: {}", ignored.display());
        }

        for real in [
            Path::new("page/index.md"),
            Path::new("page/index.html"),
            Path::new("page/ink.svg"),
            Path::new("section/_node.toml"),
            Path::new("page/assets/diagram.png"),
        ] {
            assert!(!is_sync_temp(real), "expected real notebook file to pass: {}", real.display());
        }
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn watcher_ignores_own_revision_and_wakes_on_debounced_external_write() {
        let dir = notecraft_store::testing::TempDir::new("engine-file-watcher");
        let root = dir.path().join("notebooks");
        let page = root.join("work").join("notes").join("page-one");
        std::fs::create_dir_all(page.join("assets")).expect("create page dirs");
        let index = page.join("index.md");
        std::fs::write(&index, "# Initial\n\nhello\n").expect("write initial");

        let rev = Revision::read(&page).expect("initial revision");
        // What was only just made would count as made since the watching began.
        std::thread::sleep(Duration::from_millis(30));
        let watcher = FileWatcher::new();
        let wakes = Arc::new(AtomicUsize::new(0));
        let wakes_bg = Arc::clone(&wakes);
        watcher.set_wake(Arc::new(move || {
            wakes_bg.fetch_add(1, Ordering::SeqCst);
        }));
        watcher.watch(&root, Some(&page), Some(rev.clone()));

        let baseline_deadline = std::time::Instant::now() + Duration::from_secs(2);
        let mut baseline_refreshed = false;
        // The worker publishes changes before calling wake. Wait for both parts of the
        // initial refresh before resetting the counter used to detect unexpected wakes.
        while std::time::Instant::now() < baseline_deadline {
            baseline_refreshed |= watcher.take_changes().tree;
            if baseline_refreshed && wakes.load(Ordering::SeqCst) > 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(baseline_refreshed, "initial tree baseline must request a refresh");
        assert!(wakes.swap(0, Ordering::SeqCst) > 0, "initial tree baseline must wake the UI");

        // Wait longer than DEBOUNCE while nothing external changes; sync temp files must not wake.
        std::fs::write(page.join(".syncthing.index.md.tmp"), "staging").expect("write sync tmp");
        std::fs::write(page.join("assets").join("photo.png.tmp"), "partial").expect("write asset tmp");
        std::thread::sleep(Duration::from_millis(260));
        assert_eq!(watcher.take_changes(), WatchChanges::default());
        assert_eq!(wakes.load(Ordering::SeqCst), 0);

        // Simulate our own save followed by note_own_revision: must not emit external change.
        std::fs::write(&index, "# Initial\n\nown save update\n").expect("write own save");
        let own_rev = Revision::read(&page).expect("own revision");
        watcher.note_own_revision(&page, Some(own_rev));
        std::thread::sleep(Duration::from_millis(260));
        assert_eq!(watcher.take_changes(), WatchChanges::default());
        assert_eq!(wakes.load(Ordering::SeqCst), 0);

        // External write (e.g. Syncthing replacing index.md): must debounce and wake.
        std::fs::write(&index, "# Initial\n\nexternal synced words from another device\n").expect("external write");
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        let mut got = WatchChanges::default();
        while std::time::Instant::now() < deadline {
            if watcher.take_changes().page {
                got.page = true;
            }
            if got.page && wakes.load(Ordering::SeqCst) >= 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(got.page, "expected debounced external page change");
        assert!(wakes.load(Ordering::SeqCst) >= 1, "expected wake callback to fire");
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn external_notebook_tree_changes_report_tree_changed() {
        let dir = notecraft_store::testing::TempDir::new("engine-tree-watcher");
        let root = dir.path().join("notebooks");
        let section = root.join("work").join("notes");
        std::fs::create_dir_all(&section).expect("create root");

        let watcher = FileWatcher::new();
        let wakes = Arc::new(AtomicUsize::new(0));
        let wakes_bg = Arc::clone(&wakes);
        watcher.set_wake(Arc::new(move || {
            wakes_bg.fetch_add(1, Ordering::SeqCst);
        }));
        watcher.watch(&root, None, None);
        std::thread::sleep(Duration::from_millis(120));
        let _ = watcher.take_changes();

        let new_page = section.join("synced-page");
        std::fs::create_dir_all(&new_page).expect("create synced page dir");
        std::fs::write(new_page.join("index.md"), "# Synced\n").expect("write synced page");

        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        let mut saw_tree = false;
        while std::time::Instant::now() < deadline {
            if watcher.take_changes().tree {
                saw_tree = true;
            }
            if saw_tree && wakes.load(Ordering::SeqCst) >= 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(saw_tree, "expected external directory creation to report tree change");
        assert!(wakes.load(Ordering::SeqCst) >= 1);
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn initial_tree_baseline_requests_refresh() {
        let dir = notecraft_store::testing::TempDir::new("engine-tree-initial-baseline");
        let root = dir.path().join("notebooks");
        std::fs::create_dir_all(&root).expect("create root");

        let watcher = FileWatcher::new();
        watcher.watch(&root, None, None);

        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        let mut saw_tree = false;
        while std::time::Instant::now() < deadline {
            if watcher.take_changes().tree {
                saw_tree = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(saw_tree, "initial baseline must request a tree refresh");

        std::thread::sleep(Duration::from_millis(1_100));
        assert_eq!(watcher.take_changes(), WatchChanges::default(), "initial refresh must not repeat");
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn a_section_moved_in_is_reported_without_each_of_its_pages() {
        let dir = notecraft_store::testing::TempDir::new("watch-moved-in");
        let (root, elsewhere) = (dir.path().join("root"), dir.path().join("elsewhere"));
        std::fs::create_dir(&root).unwrap();
        for n in 0..500 {
            let page = elsewhere.join(format!("page-{n}"));
            std::fs::create_dir_all(&page).unwrap();
            std::fs::write(page.join("index.md"), "# One").unwrap();
        }
        // What is written just before the watching begins counts as changed since.
        std::thread::sleep(Duration::from_millis(50));
        let (watcher, rx) = listening();
        watcher.watch(&root, None, None);
        rx.recv_timeout(Duration::from_secs(5)).expect("baseline");
        assert!(watcher.take_changes().tree);
        std::fs::rename(&elsewhere, root.join("section")).unwrap();
        let mut named = Vec::new();
        while let Ok(()) = rx.recv_timeout(Duration::from_secs(3)) {
            watcher.take_changes();
            named.extend(watcher.take_changed_folders());
        }
        assert!(named.contains(&root), "{named:?}");
        assert!(named.len() < 5, "{} folders were named", named.len());
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn a_page_changed_after_the_tree_was_read_is_reported() {
        let dir = notecraft_store::testing::TempDir::new("watch-before-start");
        let page = dir.path().join("section/page");
        let other = dir.path().join("section/other");
        for page in [&page, &other] {
            std::fs::create_dir_all(page).unwrap();
            std::fs::write(page.join("index.md"), "# One").unwrap();
        }
        std::thread::sleep(Duration::from_millis(30));
        let read_at = std::time::SystemTime::now();
        std::fs::write(page.join("index.md"), "# Two").unwrap();
        // The first frame can come long after.
        std::thread::sleep(Duration::from_millis(30));
        let (watcher, rx) = listening();
        watcher.watch_tree(&[dir.path().to_owned()], None, None, read_at);
        rx.recv_timeout(Duration::from_secs(5)).expect("the change before the watching began");
        assert!(watcher.take_changes().tree);
        assert_eq!(watcher.take_changed_folders(), [page]);
    }

    /// A sync tool makes a page's folder first and brings its file later, even much later.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn a_page_whose_file_comes_after_its_folder_is_reported() {
        let dir = notecraft_store::testing::TempDir::new("watch-late-file");
        let section = dir.path().join("section");
        std::fs::create_dir(&section).unwrap();
        for n in 0..2_000 {
            std::fs::create_dir(section.join(format!("page-{n:04}"))).unwrap();
        }
        let watcher = FileWatcher::new();
        watcher.watch_roots(&[dir.path().to_path_buf()], None, None);
        let reported = |folder: &Path| {
            let end = std::time::Instant::now() + Duration::from_secs(30);
            while std::time::Instant::now() < end {
                let (changes, folders) = (watcher.take_changes(), watcher.take_changed_folders());
                if changes.tree && folders.iter().any(|f| f == folder) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            false
        };
        // The last in the list, so that the watcher comes to it as late as it can.
        let page = section.join("zz-synced");
        std::fs::create_dir(&page).unwrap();
        assert!(reported(&section), "the folder it is in");
        std::fs::write(page.join("index.md"), "# Synced").unwrap();
        assert!(reported(&page), "the page itself, once its file is there");
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    fn edit_before_switch(add_root: bool) {
        let dir = notecraft_store::testing::TempDir::new("watch-before-switch");
        let root = dir.path().join("book");
        let other = dir.path().join("other");
        let page = root.join("page");
        std::fs::create_dir_all(&page).unwrap();
        std::fs::create_dir(&other).unwrap();
        std::fs::write(page.join("index.md"), "# One").unwrap();
        let watcher = FileWatcher::new();
        let (tx, rx) = std::sync::mpsc::channel();
        let resume = Arc::new(std::sync::Barrier::new(2));
        let barrier = resume.clone();
        watcher.set_wake(Arc::new(move || {
            tx.send(()).unwrap();
            barrier.wait();
        }));
        watcher.watch(&root, None, None);
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(watcher.take_changes().tree);
        let (tx, rx) = std::sync::mpsc::channel();
        watcher.set_wake(Arc::new(move || {
            let _ = tx.send(());
        }));
        std::fs::write(page.join("index.md"), "# Renamed").unwrap();
        if add_root {
            watcher.watch_roots(&[root, other], None, None);
        } else {
            watcher.watch_roots(&[root], Some(&page), None);
        }
        resume.wait();
        rx.recv_timeout(Duration::from_secs(5)).expect("the edit should wake the window");
        assert!(watcher.take_changes().tree);
        let folders = watcher.take_changed_folders();
        assert!(folders.is_empty() || (!add_root && folders == [page]), "{folders:?}");
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn edit_before_switching_page() {
        edit_before_switch(false);
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn edit_before_adding_root() {
        edit_before_switch(true);
    }

    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn page_switch_preserves_pending_tree_change() {
        let dir = notecraft_store::testing::TempDir::new("engine-tree-page-switch");
        let root = dir.path().join("notebooks");
        let section = root.join("work").join("notes");
        let page1 = section.join("page-one");
        let page2 = section.join("page-two");
        std::fs::create_dir_all(&page1).expect("create page1");
        std::fs::create_dir_all(&page2).expect("create page2");
        std::fs::write(page1.join("index.md"), "# One\n").expect("write page1");
        std::fs::write(page2.join("index.md"), "# Two\n").expect("write page2");
        let watcher = FileWatcher::new();
        watcher.watch(&root, Some(&page1), None);
        std::thread::sleep(Duration::from_millis(120));
        let _ = watcher.take_changes();
        let new_page = section.join("synced-page");
        std::fs::create_dir_all(&new_page).expect("create synced page");
        std::fs::write(new_page.join("index.md"), "# Synced\n").expect("write synced page");
        std::thread::sleep(Duration::from_millis(60));
        watcher.watch(&root, Some(&page2), None);
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        let mut saw_tree = false;
        while std::time::Instant::now() < deadline {
            if watcher.take_changes().tree {
                saw_tree = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(saw_tree, "expected page switch to preserve pending tree change");
    }

    /// A notebooks folder under a `.st` parent is the person's own folder name, not
    /// a sync temporary: external changes below it must still be reported, while a
    /// sync temporary inside the tree is still ignored.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn notebooks_under_a_dot_st_parent_are_still_watched() {
        let dir = notecraft_store::testing::TempDir::new("engine-tree-watcher-dot-st");
        let root = dir.path().join(".stash").join("notebooks");
        let section = root.join("work").join("notes");
        std::fs::create_dir_all(&section).expect("create root");
        // Folders made just before watching would count as changed since the watching began.
        std::thread::sleep(Duration::from_millis(30));

        let watcher = FileWatcher::new();
        watcher.watch(&root, None, None);
        let baseline_deadline = std::time::Instant::now() + Duration::from_secs(2);
        let mut baseline_refreshed = false;
        while std::time::Instant::now() < baseline_deadline {
            if watcher.take_changes().tree {
                baseline_refreshed = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(baseline_refreshed, "initial tree baseline must request a refresh");

        // The baseline flag does not mean the initial walk has reached every folder. Wait
        // until the watcher is quiet, so a first look at `work/` or `notes/` cannot read the
        // `.stfolder` directory-mtime bump below as a change. The quiet window covers the
        // debounce plus two tree-scan steps, so any leftover first-look reporting has had
        // its chance to arrive and be drained here.
        let drain_deadline = std::time::Instant::now() + Duration::from_secs(10);
        let mut quiet_since = std::time::Instant::now();
        loop {
            if watcher.take_changes() != WatchChanges::default() {
                quiet_since = std::time::Instant::now();
            } else if quiet_since.elapsed() >= Duration::from_millis(1_800) {
                break;
            }
            assert!(std::time::Instant::now() < drain_deadline, "watcher did not go quiet after the initial baseline");
            std::thread::sleep(Duration::from_millis(25));
        }

        std::fs::create_dir_all(root.join("work").join(".stfolder")).expect("create sync temp");
        std::thread::sleep(Duration::from_millis(1_100));
        assert_eq!(watcher.take_changes(), WatchChanges::default(), "a sync temporary inside the tree is ignored");

        let new_page = section.join("synced-page");
        std::fs::create_dir_all(&new_page).expect("create synced page dir");
        std::fs::write(new_page.join("index.md"), "# Synced\n").expect("write synced page");

        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        let mut saw_tree = false;
        while std::time::Instant::now() < deadline {
            if watcher.take_changes().tree {
                saw_tree = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(saw_tree, "expected external directory creation under a .stash parent to report tree change");
    }
}
