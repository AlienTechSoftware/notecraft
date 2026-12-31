//! Windows' per-user notebook default (issue #1321).

use std::path::{Path, PathBuf};

/// The known folder Documents, which the user, OneDrive or a group policy can move.
#[cfg(target_os = "windows")]
pub(super) fn documents_dir() -> Option<PathBuf> {
    use winsafe::{SHGetKnownFolderPath, co};
    SHGetKnownFolderPath(&co::KNOWNFOLDERID::Documents, co::KF::DEFAULT, None).ok().map(PathBuf::from).filter(|path| path.is_absolute())
}

/// `NoteCraft` in `documents`. The folder under `home` stays the default where it already exists,
/// as earlier versions put the notebooks there also when Documents had moved.
pub(super) fn notebooks_dir(home: &Path, documents: Option<PathBuf>) -> PathBuf {
    let under_home = super::default_notebooks_dir_for_home(home);
    match documents {
        Some(documents) if !under_home.is_dir() => documents.join("NoteCraft"),
        _ => under_home,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_notebook_default_follows_a_moved_documents_folder() {
        let tmp = crate::testing::TempDir::new("win-documents");
        let home = tmp.path().join("home");
        let moved = tmp.path().join("moved");
        assert_eq!(notebooks_dir(&home, Some(moved.clone())), moved.join("NoteCraft"));
        assert_eq!(notebooks_dir(&home, None), home.join("Documents").join("NoteCraft"));
    }

    #[test]
    fn windows_notebook_default_stays_where_notebooks_already_are() {
        let tmp = crate::testing::TempDir::new("win-old-default");
        let old = tmp.path().join("Documents").join("NoteCraft");
        std::fs::create_dir_all(&old).expect("old default folder");
        assert_eq!(notebooks_dir(tmp.path(), Some(tmp.path().join("moved"))), old);
    }
}
