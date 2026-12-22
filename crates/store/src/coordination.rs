//! Serializes one notebooks root's controller commands with its background saves.
//!
//! Metadata edits read and replace the page too. They must not race a body save that read
//! an earlier header. Unrelated notebooks roots never share a write lock.

use crate::error::{Result, StoreError};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};

// Windows can drop and reopen their settings and read-state handles between
// calls. Keep a few recent files, evicting only those with no live handles.
pub(crate) struct SharedFiles<T>(Mutex<Vec<(PathBuf, Arc<Mutex<T>>)>>);

impl<T: Default> SharedFiles<T> {
    pub const fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }

    pub fn get(&self, path: &Path) -> Arc<Mutex<T>> {
        let mut files = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let entry = if let Some(at) = files.iter().rposition(|(key, _)| key == path) {
            files.remove(at)
        } else {
            while files.len() >= 16
                && let Some(at) = files.iter().position(|(_, handle)| Arc::strong_count(handle) == 1)
            {
                files.remove(at);
            }
            (path.to_owned(), Arc::default())
        };
        let handle = entry.1.clone();
        files.push(entry);
        handle
    }
}

// Sync tools may keep both the file's length and its old modification time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FileStamp {
    pub len: u64,
    #[cfg(not(target_arch = "wasm32"))]
    pub modified: Option<std::time::SystemTime>,
    #[cfg(unix)]
    identity: (u64, u64),
    #[cfg(unix)]
    changed: (i64, i64),
    #[cfg(windows)]
    created: Option<std::time::SystemTime>,
}

impl FileStamp {
    pub fn of(meta: &std::fs::Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt as _;
        Self {
            len: meta.len(),
            #[cfg(not(target_arch = "wasm32"))]
            modified: meta.modified().ok(),
            #[cfg(unix)]
            identity: (meta.dev(), meta.ino()),
            #[cfg(unix)]
            changed: (meta.ctime(), meta.ctime_nsec()),
            #[cfg(windows)]
            created: meta.created().ok(),
        }
    }

    pub fn grew_from(&self, old: &Self) -> bool {
        #[cfg(unix)]
        if self.identity != old.identity {
            return false;
        }
        #[cfg(windows)]
        if self.created != old.created {
            return false;
        }
        self.len > old.len
    }
}

type Writers = BTreeMap<(bool, PathBuf), Weak<Mutex<()>>>;
static WRITERS: Mutex<Writers> = Mutex::new(BTreeMap::new());

pub fn writer(root: &Path) -> Result<Arc<Mutex<()>>> {
    writer_for(root, false)
}

/// Body saves use a separate namespace even when a caller chose a page as its session root.
pub fn page_writer(page: &Path) -> Result<Arc<Mutex<()>>> {
    writer_for(page, true)
}

fn writer_for(root: &Path, page: bool) -> Result<Arc<Mutex<()>>> {
    // The browser build has no file system to canonicalize against; its notebook paths are
    // already the keys the writers map needs.
    let root =
        if cfg!(target_arch = "wasm32") { root.to_path_buf() } else { std::fs::canonicalize(root).map_err(|e| StoreError::io("open", root, e))? };
    let mut writers = WRITERS.lock().map_err(|_| StoreError::invalid("the notebook writers are unavailable"))?;
    writers.retain(|_, writer| writer.strong_count() > 0);
    if let Some(writer) = writers.get(&(page, root.clone())).and_then(Weak::upgrade) {
        return Ok(writer);
    }
    let writer = Arc::new(Mutex::new(()));
    writers.insert((page, root), Arc::downgrade(&writer));
    Ok(writer)
}

/// A cheap native page and ink revision, independent of any window framework.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision {
    page: FileStamp,
    ink: Option<FileStamp>,
}

impl Revision {
    pub fn same_page(&self, other: &Self) -> bool {
        self.page == other.page
    }

    fn check_platform() -> std::io::Result<()> {
        if cfg!(any(target_arch = "wasm32", target_os = "android", target_os = "ios")) {
            return Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "native window change detection is unavailable"));
        }
        Ok(())
    }

    pub fn read(dir: &Path) -> std::io::Result<Self> {
        Self::check_platform()?;
        let (_, file) =
            crate::tree::page_file(dir).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "the page is no longer available"))?;
        Self::from_metadata(dir, &std::fs::metadata(file)?)
    }

    pub(crate) fn from_metadata(dir: &Path, page: &std::fs::Metadata) -> std::io::Result<Self> {
        Self::check_platform()?;
        let stamp = |meta: &std::fs::Metadata| -> std::io::Result<FileStamp> {
            meta.modified()?;
            Ok(FileStamp::of(meta))
        };
        let ink = match std::fs::metadata(dir.join("ink.svg")) {
            Ok(meta) => Some(stamp(&meta)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        Ok(Self { page: stamp(page)?, ink })
    }
}

/// Captured while the root's writer is held, so a view never adopts an unrelated later save.
pub struct Snapshot {
    pub body: String,
    pub revision: Option<Revision>,
}

impl Snapshot {
    pub fn read(dir: &Path) -> Result<Self> {
        let source = crate::page::read_page_file(dir)?;
        Ok(Self { body: source.body(), revision: source.revision(dir) })
    }
}

#[cfg(test)]
#[cfg(target_os = "linux")]
pub(crate) mod tests {
    #[test]
    fn a_synced_page_can_keep_its_size_and_time() {
        use super::Revision;
        use std::fs;
        let t = crate::testing::TempDir::new("synced-revision");
        let page = t.path().join("index.md");
        let incoming = t.path().join("incoming");
        fs::write(&page, "before").unwrap();
        let modified = fs::metadata(&page).unwrap().modified().unwrap();
        let before = crate::page::open_page(t.path()).unwrap().revision.unwrap();
        fs::write(&incoming, "after!").unwrap();
        fs::File::open(&incoming).unwrap().set_modified(modified).unwrap();
        fs::rename(incoming, page).unwrap();
        let after = Revision::read(t.path()).unwrap();
        assert!(!before.same_page(&after));
    }

    // Count bytes transferred by just this test thread, even on a warm file system cache.
    fn counter(name: &str) -> u64 {
        let counts = std::fs::read_to_string("/proc/thread-self/io").unwrap();
        counts.lines().find_map(|line| line.strip_prefix(name)).unwrap().parse().unwrap()
    }

    pub fn bytes_read() -> u64 {
        counter("rchar: ")
    }

    pub fn bytes_written() -> u64 {
        counter("wchar: ")
    }
}
