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

/// The styles the notebook at `notebook` has of its own, if any. Its file can be in a synced
/// folder, so it is asked about as `fscache` asks, not every frame.
pub fn of_notebook(notebook: &Path) -> Option<StyleSet> {
    let now = crate::fscache::seen(&notebook.join("_node.toml"));
    if let Some(kept) = STYLES.with(|s| s.borrow().get(notebook).filter(|(then, _)| *then == now).map(|(_, styles)| styles.clone())) {
        return kept;
    }
    #[cfg(test)]
    READS.with(|n| n.set(n.get() + 1));
    let styles = notecraft_store::ops::notebook_styles(notebook).map(|(_, styles)| styles);
    STYLES.with(|s| {
        let mut s = s.borrow_mut();
        match now.modified {
            Some(at) if at.elapsed().is_ok_and(|age| age > SETTLED) => s.insert(notebook.to_path_buf(), (now, styles.clone())),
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
