//! The styles a notebook has of its own, kept once read: the page asks for them in every frame.

use notecraft_model::StyleSet;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A file written this lately may be written again without its time or its length changing: some
/// disks keep times to two seconds. It is not kept until it is older than that.
const SETTLED: Duration = Duration::from_secs(2);

thread_local! {
    static STYLES: std::cell::RefCell<HashMap<PathBuf, (crate::fscache::Seen, Option<StyleSet>)>> = std::cell::RefCell::new(HashMap::new());
}

#[cfg(test)]
thread_local! {
    static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many times styles were read on this thread, for tests.
#[cfg(test)]
pub(crate) fn reads() -> usize {
    READS.with(std::cell::Cell::get)
}

/// A sync can replace notebook metadata without changing its length or time.
/// No folders named means the whole tree was refreshed.
pub(crate) fn forget_in(folders: &[PathBuf]) {
    STYLES.with(|s| {
        s.borrow_mut().retain(|book, _| !folders.is_empty() && !folders.iter().any(|dir| book.starts_with(dir)));
    });
}

/// The styles the notebook at `notebook` has of its own, if any. Its file can be in a synced
/// folder, so it is asked about as `fscache` asks, not every frame.
pub fn of_notebook(notebook: &Path) -> Option<StyleSet> {
    let file = notebook.join("_node.toml");
    let now = crate::fscache::seen(&file);
    if let Some(kept) = STYLES.with(|s| s.borrow().get(notebook).filter(|(then, _)| *then == now).map(|(_, styles)| styles.clone())) {
        return kept;
    }
    #[cfg(test)]
    READS.with(|n| n.set(n.get() + 1));
    let styles = notecraft_store::ops::notebook_styles(notebook).map(|(_, styles)| styles);
    STYLES.with(|s| {
        let mut s = s.borrow_mut();
        match now.modified {
            // None can also say that the file could not be read just now.
            Some(at) if at.elapsed().is_ok_and(|age| age > SETTLED) && (styles.is_some() || std::fs::read(&file).is_ok()) => {
                s.insert(notebook.to_path_buf(), (now, styles.clone()))
            }
            _ => s.remove(notebook),
        };
    });
    styles
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_model::NodeKind;
    use notecraft_store::testing::TempDir;
    use notecraft_store::{Settings, ops};
    use std::time::SystemTime;

    #[test]
    fn a_sync_that_preserves_the_file_time_refreshes_only_the_changed_notebooks_styles() {
        let t = TempDir::new("synced-styles");
        let s = Settings::at(t.path().join("s.toml"));
        let root = t.path().join("nb");
        let book = ops::create_notebook(&root, "Work", None, &s).expect("notebook");
        let other = ops::create_notebook(&root, "Home", None, &s).expect("notebook");
        let old = SystemTime::now() - Duration::from_secs(60);
        let write = |dir: &Path, size| {
            let mut styles = StyleSet::onenote();
            styles.heading1.size = size;
            ops::set_notebook_styles(dir, Some("onenote"), Some(&styles)).expect("write styles");
            let file = std::fs::File::options().write(true).open(dir.join("_node.toml")).expect("file");
            file.set_modified(old).expect("time");
            file.metadata().expect("metadata").len()
        };
        let size = |dir: &Path| of_notebook(dir).expect("styles").heading1.size;
        let len = write(&book, 21.0);
        write(&other, 22.0);
        assert_eq!((size(&book), size(&other)), (21.0, 22.0));
        assert_eq!(write(&book, 25.0), len);
        let before = reads();
        crate::fscache::forget_in(std::slice::from_ref(&book));
        assert_eq!((size(&book), size(&other)), (25.0, 22.0));
        assert_eq!(reads() - before, 1);
        assert_eq!(write(&book, 23.0), len);
        crate::fscache::forget_all();
        assert_eq!(size(&book), 23.0);
    }

    #[test]
    fn styles_are_read_once_until_the_notebook_changes() {
        let t = TempDir::new("own-styles");
        let s = Settings::at(t.path().join("s.toml"));
        let notebook = ops::create_notebook(&t.path().join("nb"), "Work", None, &s).expect("notebook");
        let file = notebook.join("_node.toml");
        let age = |seconds| {
            let at = SystemTime::now() - Duration::from_secs(seconds);
            std::fs::File::options().write(true).open(&file).and_then(|f| f.set_modified(at)).expect("time");
            crate::fscache::forget_all();
        };
        age(60);
        let before = reads();
        for _ in 0..5 {
            assert_eq!(of_notebook(&notebook), ops::notebook_styles(&notebook).map(|(_, styles)| styles));
        }
        assert_eq!(reads() - before, 1);
        ops::create_node(&notebook, "Plans", NodeKind::Section, None, &s).expect("section");
        age(30);
        of_notebook(&notebook);
        assert_eq!(reads() - before, 2, "read again once its file changed");
    }
}
