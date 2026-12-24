//! What File > About and File > Options show about updates (issue #253), and the version
//! comparison the Welcome notebook check uses.
//!
//! Checking for, downloading and installing an update is the shared `craft-update` prompt's
//! work (`crate::update_prompt`, opened from `Act::CheckForUpdates` in `app.rs`): there is
//! one updater, and it re-checks a download against its published SHA-256 at install time.
//! The second updater that used to live here — its own download, and wait-scripts that put
//! the file in place after the window closed without checking it again — is gone. What is
//! left is the status line the File screen draws and two version helpers other code uses.

use std::path::PathBuf;

/// What the File screen shows about updates. The shared prompt reports its own progress in
/// its card; this stays for the line under the button, and for `--new-version`, which shows
/// a newer version there without downloading anything.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Status {
    /// The button has not been pressed.
    #[default]
    Idle,
    Checking,
    /// This copy is the newest release (or newer).
    UpToDate {
        latest: String,
    },
    Downloading {
        version: String,
        done: u64,
        total: Option<u64>,
    },
    Verifying {
        version: String,
    },
    /// The new version is ready; the window closes so it can be put in place.
    Restart {
        version: String,
    },
    /// The file was handed to the system (a package installer, a disk image); nothing more to do here.
    Handed {
        version: String,
        file: PathBuf,
    },
    /// A newer release exists but has no file for this computer, or this build cannot install one.
    Manual {
        version: String,
    },
    Failed(String),
}

impl Status {
    /// True while a check or download is running, so the button is not pressed twice.
    pub fn busy(&self) -> bool {
        matches!(self, Status::Checking | Status::Downloading { .. } | Status::Verifying { .. } | Status::Restart { .. })
    }
}

/// A release tag as a version: `v0.0.12` and `0.0.12` are both 0.0.12.
pub fn parse_version(tag: &str) -> Option<semver::Version> {
    semver::Version::parse(tag.trim().trim_start_matches('v')).ok()
}

/// Whether `latest` is newer than the running version. A running version that does not parse
/// is treated as older, so the user is not left on it.
pub fn is_newer(latest: &semver::Version, running: &str) -> bool {
    parse_version(running).is_none_or(|r| *latest > r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_higher_version_is_newer() {
        let v = semver::Version::new(0, 0, 12);
        assert!(is_newer(&v, "0.0.11"));
        assert!(!is_newer(&v, "0.0.12"));
        assert!(!is_newer(&v, "0.0.13"));
        assert!(is_newer(&v, "not a version"));
        assert_eq!(parse_version("v1.2.3"), Some(semver::Version::new(1, 2, 3)));
    }
}
