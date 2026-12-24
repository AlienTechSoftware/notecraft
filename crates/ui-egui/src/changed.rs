//! Folders that changed on disk since they were last looked at, gathered until there is time to.

use std::collections::BTreeSet;
use std::path::PathBuf;

/// Whether this build is told of changes by other programs. On the web and on iOS nothing
/// watches the notebooks: there, what is on disk is looked at afresh.
pub const WATCHED: bool = !cfg!(any(target_arch = "wasm32", target_os = "ios"));

#[derive(Default)]
pub struct Changed {
    /// Anything may have changed.
    all: bool,
    folders: BTreeSet<PathBuf>,
}

impl Changed {
    /// Notes `folders`, as the watcher and `Session::refresh_folders` have them: none named
    /// means that anything may have changed.
    pub fn note(&mut self, folders: &[PathBuf]) {
        if folders.is_empty() {
            self.all = true;
            self.folders.clear();
        } else if !self.all {
            self.folders.extend(folders.iter().cloned());
        }
    }

    pub fn note_all(&mut self) {
        self.note(&[]);
    }

    /// The folders noted since the last call, none named for anything; `None` when nothing
    /// changed.
    pub fn take(&mut self) -> Option<Vec<PathBuf>> {
        let Changed { all, folders } = std::mem::take(self);
        (all || !folders.is_empty()).then(|| folders.into_iter().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_gathered_until_taken_and_an_unknown_change_covers_them_all() {
        let (a, b) = (PathBuf::from("a"), PathBuf::from("b"));
        let mut changed = Changed::default();
        assert_eq!(changed.take(), None);
        changed.note(&[b.clone(), a.clone()]);
        changed.note(std::slice::from_ref(&a));
        assert_eq!(changed.take(), Some(vec![a.clone(), b.clone()]));
        assert_eq!(changed.take(), None);
        changed.note(std::slice::from_ref(&a));
        changed.note_all();
        changed.note(&[b]);
        assert_eq!(changed.take(), Some(Vec::new()));
    }
}
