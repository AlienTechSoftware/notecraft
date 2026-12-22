//! Which pages the user has read since they last changed, for History > Next Unread and Mark as
//! Read (issue #291).
//!
//! The state is the user's own, not the notebook's: it lives beside their settings, keyed by
//! each page's id (so moving or renaming a page keeps it), with the page's `updated` stamp as
//! it was when they last had it open. A page is unread when its stamp is later than that,
//! that is when it changed after they last saw it, or when they marked it unread. Pages they
//! have never opened count from when the state was started, so a first run does not make every
//! old page unread. Their own edits do not make a page unread: the window records the page as
//! read whenever it saves it or leaves it.
//!
//! Stamps are compared as NoteCraft writes them, `YYYY-MM-DDTHH:MM:SSZ` in UTC, which sort in
//! time order as text.

use crate::coordination::{FileStamp, SharedFiles};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Marks a page the user asked to see as unread, whatever its stamp.
const FORCED: &str = "unread";

#[derive(Debug)]
pub struct ReadState {
    file: PathBuf,
    since: String,
    original_since: String,
    history: Arc<Mutex<History>>,
    // Unsaved marks belong only to this window.
    pending: Mutex<BTreeMap<String, String>>,
}

impl Clone for ReadState {
    fn clone(&self) -> Self {
        Self {
            file: self.file.clone(),
            since: self.since.clone(),
            original_since: self.original_since.clone(),
            history: self.history.clone(),
            pending: Mutex::new(self.pending.lock().unwrap_or_else(|e| e.into_inner()).clone()),
        }
    }
}

#[derive(Default, Debug)]
struct History {
    since: String,
    seen: BTreeMap<String, String>,
    stamp: Option<FileStamp>,
    tail: Vec<u8>,
}

const TAIL_BYTES: usize = 128;

impl History {
    // The caller holds the file lock. Another process may have appended rows,
    // or an older version may have replaced the file with a fresh snapshot.
    fn refresh(&mut self, file: &mut File) -> io::Result<()> {
        let stamp = FileStamp::of(&file.metadata()?);
        if self.stamp.as_ref() == Some(&stamp) {
            return Ok(());
        }
        let mut text = String::new();
        // A longer file can also be an in-place rewrite. Verify the end of
        // the previous batch before treating the rest as new rows.
        let appended = if let Some(old) = &self.stamp
            && stamp.grew_from(old)
            && self.tail.ends_with(b"\n")
        {
            let mut boundary = [0; TAIL_BYTES];
            file.seek(SeekFrom::Start(old.len.saturating_sub(self.tail.len() as u64)))?;
            file.read_exact(&mut boundary[..self.tail.len()])?;
            boundary[..self.tail.len()] == self.tail
        } else {
            false
        };
        if !appended {
            if self.stamp.is_some() {
                file.rewind()?;
            }
            *self = Self::default();
        }
        file.read_to_string(&mut text)?;
        self.apply(&text);
        self.stamp = Some(stamp);
        Ok(())
    }

    fn apply(&mut self, text: &str) {
        for line in text.lines() {
            let Some((key, value)) = line.split_once('\t') else { continue };
            if key == "since" {
                self.since = value.to_string();
            } else if !key.is_empty() {
                self.seen.insert(key.to_string(), value.to_string());
            }
        }
        let bytes = text.as_bytes();
        self.tail.extend_from_slice(&bytes[bytes.len().saturating_sub(TAIL_BYTES)..]);
        self.tail.drain(..self.tail.len().saturating_sub(TAIL_BYTES));
    }
}

/// The `updated` stamp a page keeps in its own file, as written.
pub fn page_stamp(dir: &Path) -> Option<String> {
    crate::tree::read_node(dir)?.updated
}

impl ReadState {
    /// The state kept in `file`, or a new one starting now when there is none yet (it is
    /// written straight away, so "now" stays the start).
    pub fn load(file: &Path) -> Self {
        static FILES: SharedFiles<History> = SharedFiles::new();
        let history = FILES.get(file);
        let since = {
            let mut index = history.lock().unwrap_or_else(|e| e.into_inner());
            let read = File::open(file).and_then(|mut f| {
                #[cfg(not(target_arch = "wasm32"))]
                f.lock_shared()?;
                index.refresh(&mut f)
            });
            if read.is_err() {
                *index = History::default();
            }
            index.since.clone()
        };
        let mut state = Self { file: file.to_owned(), since: since.clone(), original_since: since, history, pending: Default::default() };
        if state.since.is_empty() {
            state.since = notecraft_model::time::iso_now();
            let _ = state.save();
            let index = state.history.lock().unwrap_or_else(|e| e.into_inner());
            if !index.since.is_empty() {
                state.since.clone_from(&index.since);
                state.original_since.clone_from(&index.since);
            }
        }
        state
    }

    /// The old TSV reader keeps the last row for each key. Append only changes
    /// so a stale window cannot put back another window's earlier marks.
    pub fn save(&self) -> io::Result<()> {
        if let Some(parent) = self.file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut index = self.history.lock().unwrap_or_else(|e| e.into_inner());
        let mut file = File::options().read(true).append(true).create(true).open(&self.file)?;
        #[cfg(not(target_arch = "wasm32"))]
        file.lock()?;
        index.refresh(&mut file)?;
        let mut changes = String::new();
        if index.since.is_empty() || (!self.original_since.is_empty() && self.since != self.original_since && self.since != index.since) {
            changes.push_str(&format!("since\t{}\n", self.since));
        }
        let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        for (id, stamp) in pending.iter() {
            if index.seen.get(id) != Some(stamp) {
                changes.push_str(&format!("{id}\t{stamp}\n"));
            }
        }
        if !changes.is_empty() {
            if !index.tail.is_empty() && !index.tail.ends_with(b"\n") {
                changes.insert(0, '\n');
            }
            file.write_all(changes.as_bytes())?;
            index.apply(&changes);
            index.stamp = file.metadata().ok().map(|meta| FileStamp::of(&meta));
        }
        pending.clear();
        Ok(())
    }

    fn with_mark(&self, id: &str, check: impl FnOnce(Option<&str>) -> bool) -> bool {
        if let Some(mark) = self.pending.lock().unwrap_or_else(|e| e.into_inner()).get(id) {
            return check(Some(mark));
        }
        let index = self.history.lock().unwrap_or_else(|e| e.into_inner());
        check(index.seen.get(id).map(String::as_str))
    }

    /// True when the page with `id` and stamp `stamp` changed after the user last read it, or
    /// they marked it unread.
    pub fn is_unread(&self, id: &str, stamp: Option<&str>) -> bool {
        self.with_mark(id, |mark| match mark {
            Some(FORCED) => true,
            Some(read) => stamp.is_some_and(|s| s > read),
            None => stamp.is_some_and(|s| s > self.since.as_str()),
        })
    }

    /// Whether the page was marked unread by hand.
    pub fn is_marked_unread(&self, id: &str) -> bool {
        self.with_mark(id, |mark| mark == Some(FORCED))
    }

    /// Records the page as read as it stands, at stamp `stamp`.
    pub fn mark_read(&mut self, id: &str, stamp: Option<&str>) {
        if id.is_empty() {
            return;
        }
        let stamp = stamp.map_or_else(notecraft_model::time::iso_now, str::to_string);
        self.pending.get_mut().unwrap_or_else(|e| e.into_inner()).insert(id.to_string(), stamp);
    }

    /// Marks the page unread until it is next opened or marked read.
    pub fn mark_unread(&mut self, id: &str) {
        if !id.is_empty() {
            self.pending.get_mut().unwrap_or_else(|e| e.into_inner()).insert(id.to_string(), FORCED.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TempDir;
    use notecraft_model::PageFormat;

    #[cfg(target_os = "linux")]
    #[test]
    fn checking_unread_only_reads_the_header() {
        let t = TempDir::new("read-state-header");
        let text = format!("---\nupdated: yesterday\n---\n{}", "body".repeat(16384));
        std::fs::write(t.path().join("index.md"), text).unwrap();
        let before = crate::coordination::tests::bytes_read();
        assert_eq!(page_stamp(t.path()).as_deref(), Some("yesterday"));
        assert!(crate::coordination::tests::bytes_read() - before < 8192);
    }

    #[test]
    fn replacing_history_with_longer_contents_drops_removed_marks() {
        let t = TempDir::new("read-state-replace");
        let file = t.path().join("read-state.tsv");
        std::fs::write(&file, "since\t2020-01-01T00:00:00Z\na\tunread\n").unwrap();
        let state = ReadState::load(&file);
        assert!(state.is_marked_unread("a"));
        std::fs::write(&file, "since\t2020-01-01T00:00:00Z\nother\tunread\n").unwrap();
        let state = ReadState::load(&file);
        assert!(!state.is_marked_unread("a"));
        assert!(state.is_marked_unread("other"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn two_processes_keep_each_others_marks() {
        const CHILD: &str = "NOTECRAFT_TEST_MARK_CHILD";
        if let Some(name) = std::env::var_os(CHILD) {
            let file = Path::new("read-state.tsv");
            let mut state = ReadState::load(file);
            for n in 0..32 {
                state.mark_unread(&format!("{}-{n}", name.to_string_lossy()));
                state.save().unwrap();
            }
            return;
        }
        let t = TempDir::new("read-state-processes");
        let file = t.path().join("read-state.tsv");
        let _before = ReadState::load(&file);
        let mut children = ["one", "two"].map(|name| {
            std::process::Command::new(std::env::current_exe().unwrap())
                .arg("--exact")
                .arg("read_state::tests::two_processes_keep_each_others_marks")
                .env(CHILD, name)
                .current_dir(t.path())
                .spawn()
                .unwrap()
        });
        for child in &mut children {
            assert!(child.wait().unwrap().success());
        }
        let after = ReadState::load(&file);
        for n in 0..32 {
            for name in ["one", "two"] {
                assert!(after.is_marked_unread(&format!("{name}-{n}")));
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_mark_does_not_transfer_the_whole_history() {
        use crate::coordination::tests::{bytes_read, bytes_written};
        let t = TempDir::new("read-state-large");
        let file = t.path().join("read-state.tsv");
        let mut old = String::from("since\t2026-01-01T00:00:00Z\n");
        for id in 0..100_000 {
            old.push_str(&format!("p{id}\tunread\n"));
        }
        std::fs::write(&file, &old).unwrap();
        let mut state = ReadState::load(&file);
        assert!(state.is_marked_unread("p99999"));
        let before = bytes_read();
        let written = bytes_written();
        state.mark_read("p2", Some("2026-12-01T00:00:00Z"));
        state.save().unwrap();
        drop(state);
        let mut again = ReadState::load(&file);
        assert!(!again.is_marked_unread("p2"));
        again.mark_unread("extra");
        again.save().unwrap();
        assert!(bytes_read() - before < 4096, "reread the history");
        let saved = std::fs::read_to_string(&file).unwrap();
        assert_eq!(bytes_written() - written, (saved.len() - old.len()) as u64);
        assert!(saved.starts_with(&old));
        assert_eq!(&saved[old.len()..], "p2\t2026-12-01T00:00:00Z\nextra\tunread\n");
    }

    #[test]
    fn stale_windows_save_only_their_own_changes() {
        let t = TempDir::new("read-state-windows");
        let file = t.path().join("read-state.tsv");
        std::fs::write(&file, "since\t2020-01-01T00:00:00Z\na\tunread").unwrap();
        let mut first = ReadState::load(&file);
        let mut second = ReadState::load(&file);
        first.mark_read("a", Some("2026-01-01T00:00:00Z"));
        assert!(second.is_marked_unread("a"), "unsaved edits are private");
        first.save().unwrap();
        second.mark_unread("b");
        second.save().unwrap();
        first.save().unwrap();
        let again = ReadState::load(&file);
        assert!(!again.is_marked_unread("a"));
        assert!(again.is_marked_unread("b"));
        assert!(again.is_unread("c", Some("2021-01-01T00:00:00Z")));
        let text = std::fs::read_to_string(&file).unwrap();
        let legacy: BTreeMap<_, _> = text.lines().filter_map(|line| line.split_once('\t')).collect();
        assert_eq!(legacy["a"], "2026-01-01T00:00:00Z");
        assert_eq!(legacy["b"], "unread");
    }

    #[test]
    fn a_page_is_unread_when_it_changed_after_it_was_read() {
        let t = TempDir::new("read-state");
        let file = t.path().join("read-state.tsv");
        let mut s = ReadState::load(&file);
        s.since = "2026-11-01T00:00:00Z".into();
        // Never opened: unread only if changed after the state began.
        assert!(!s.is_unread("a", Some("2026-10-01T00:00:00Z")));
        assert!(s.is_unread("a", Some("2026-11-02T00:00:00Z")));
        assert!(!s.is_unread("a", None), "a page with no stamp is not called unread");
        s.mark_read("a", Some("2026-11-02T00:00:00Z"));
        assert!(!s.is_unread("a", Some("2026-11-02T00:00:00Z")), "read as it stands");
        assert!(s.is_unread("a", Some("2026-11-03T08:00:00Z")), "changed since");
        s.mark_unread("a");
        assert!(s.is_unread("a", Some("2026-11-02T00:00:00Z")) && s.is_marked_unread("a"), "marked by hand");
        s.mark_read("a", Some("2026-11-03T08:00:00Z"));
        assert!(!s.is_marked_unread("a"));
        s.save().expect("save");

        let again = ReadState::load(&file);
        assert_eq!(again.since, "2026-11-01T00:00:00Z");
        assert!(!again.is_unread("a", Some("2026-11-03T08:00:00Z")), "kept across runs");
        assert!(again.is_unread("a", Some("2026-11-04T00:00:00Z")));
    }

    #[test]
    fn a_new_state_starts_now_and_is_written_at_once() {
        let t = TempDir::new("read-state-new");
        let file = t.path().join("deep").join("read-state.tsv");
        let s = ReadState::load(&file);
        assert!(file.is_file());
        assert!(!s.is_unread("old", Some("2020-01-01T00:00:00Z")));
        assert!(s.is_unread("new", Some("2999-01-01T00:00:00Z")));
    }

    #[test]
    fn a_page_keeps_its_own_stamp() {
        let t = TempDir::new("read-state-stamp");
        let settings = crate::settings::Settings::at(t.path().join("s.toml"));
        let nb = crate::ops::create_notebook(t.path(), "NB", None, &settings).expect("nb");
        let section = crate::ops::create_node(&nb, "S", notecraft_model::NodeKind::Section, None, &settings).expect("section");
        for format in [PageFormat::Html, PageFormat::Cmgfm] {
            let page = crate::ops::create_node(&section, "P", notecraft_model::NodeKind::Page, Some(format), &settings).expect("page");
            let saved = crate::page::save_body(&page, "words").expect("save");
            assert_eq!(page_stamp(&page), Some(saved), "{format:?}");
        }
    }
}
