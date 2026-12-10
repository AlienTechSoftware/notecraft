//! Issue #862: a notebook kept in a folder another app shares (Google Drive through Android's
//! system folder picker) is worked on as a copy on the device, and `mirror::sync` copies changes
//! both ways. These tests run the real sync against two real folders: the copy here, and a
//! `FolderRemote` standing for the shared folder. No page is ever lost: an edit on both sides keeps
//! both versions, an edit beats a deletion, and a file removed here because it went away there is
//! kept in a folder of its own.

use notecraft_store::mirror::{self, FolderRemote, Link, Manifest, Report};
use notecraft_store::testing::TempDir;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

struct World {
    _dir: TempDir,
    here: std::path::PathBuf,
    there: std::path::PathBuf,
    kept: std::path::PathBuf,
    manifest: Manifest,
}

impl World {
    fn new(label: &str) -> World {
        let dir = TempDir::new(label);
        let here = dir.path().join("here");
        let there = dir.path().join("there");
        let kept = dir.path().join("kept");
        fs::create_dir_all(&here).expect("here");
        fs::create_dir_all(&there).expect("there");
        World { _dir: dir, here, there, kept, manifest: Manifest::default() }
    }

    fn sync(&mut self) -> Report {
        let mut remote = FolderRemote::new(&self.there);
        mirror::sync(&self.here, &mut remote, &mut self.manifest, &self.kept, now()).expect("sync")
    }
}

fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(1_796_000_000)
}

fn put(root: &Path, relative: &str, text: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().expect("parent")).expect("folders");
    fs::write(path, text).expect("write");
}

fn text(root: &Path, relative: &str) -> String {
    fs::read_to_string(root.join(relative)).unwrap_or_else(|e| panic!("{relative}: {e}"))
}

/// A small notebook: one section, one page with a picture.
fn notebook(root: &Path) {
    put(root, "Travel/_node.toml", "kind = \"notebook\"\ntitle = \"Travel\"\n");
    put(root, "Travel/flights/_node.toml", "kind = \"section\"\ntitle = \"Flights\"\n");
    put(root, "Travel/flights/monday/index.html", "<h1>Monday</h1><p>Leave at nine.</p>");
    put(root, "Travel/flights/monday/assets/ticket.png", "PNG bytes");
}

#[test]
fn the_first_sync_brings_the_shared_notebook_here() {
    let mut w = World::new("mirror-first");
    notebook(&w.there);
    let report = w.sync();
    assert_eq!(report.received.len(), 4, "{report:?}");
    assert!(report.sent.is_empty() && report.conflicts.is_empty() && report.failed.is_empty(), "{report:?}");
    assert_eq!(text(&w.here, "Travel/flights/monday/index.html"), "<h1>Monday</h1><p>Leave at nine.</p>");
    assert_eq!(text(&w.here, "Travel/flights/monday/assets/ticket.png"), "PNG bytes");
    let info = notecraft_store::tree::read_node(&w.here.join("Travel")).expect("a notebook here");
    assert_eq!(info.kind, notecraft_store::NodeKind::Notebook);
    let again = w.sync();
    assert_eq!(again, Report::default(), "a second sync with nothing changed does nothing");
}

#[test]
fn an_edit_here_is_sent_and_an_edit_there_is_received() {
    let mut w = World::new("mirror-edits");
    notebook(&w.there);
    w.sync();
    put(&w.here, "Travel/flights/monday/index.html", "<h1>Monday</h1><p>Leave at ten.</p>");
    let report = w.sync();
    assert_eq!(report.sent, vec!["Travel/flights/monday/index.html".to_string()], "{report:?}");
    assert_eq!(text(&w.there, "Travel/flights/monday/index.html"), "<h1>Monday</h1><p>Leave at ten.</p>");

    put(&w.there, "Travel/flights/monday/index.html", "<h1>Monday</h1><p>Leave at eleven.</p>");
    put(&w.there, "Travel/flights/tuesday/index.html", "<h1>Tuesday</h1>");
    let report = w.sync();
    assert_eq!(report.received.len(), 2, "{report:?}");
    assert!(report.sent.is_empty(), "{report:?}");
    assert_eq!(text(&w.here, "Travel/flights/monday/index.html"), "<h1>Monday</h1><p>Leave at eleven.</p>");
    assert_eq!(text(&w.here, "Travel/flights/tuesday/index.html"), "<h1>Tuesday</h1>");
}

#[test]
fn a_page_edited_on_both_sides_keeps_both_versions_everywhere() {
    let mut w = World::new("mirror-conflict");
    notebook(&w.there);
    w.sync();
    put(&w.here, "Travel/flights/monday/index.html", "<p>written on the phone</p>");
    put(&w.there, "Travel/flights/monday/index.html", "<p>written on the desktop</p>");
    let report = w.sync();
    assert_eq!(report.conflicts.len(), 1, "{report:?}");
    let conflict = &report.conflicts[0];
    assert_eq!(conflict.path, "Travel/flights/monday/index.html");
    let copy_name = conflict.copy.rsplit('/').next().expect("name");
    assert!(notecraft_model::names::looks_like_conflict(copy_name), "the checker reports the copy: {copy_name}");
    // The page here keeps what was written here; the other version sits beside it, on both sides.
    assert_eq!(text(&w.here, "Travel/flights/monday/index.html"), "<p>written on the phone</p>");
    assert_eq!(text(&w.here, &conflict.copy), "<p>written on the desktop</p>");
    assert_eq!(text(&w.there, "Travel/flights/monday/index.html"), "<p>written on the phone</p>");
    assert_eq!(text(&w.there, &conflict.copy), "<p>written on the desktop</p>");
    assert_eq!(w.sync(), Report::default(), "the conflict is settled once");
}

#[test]
fn the_same_new_file_on_both_sides_is_a_conflict_only_when_it_differs() {
    let mut w = World::new("mirror-new-both");
    put(&w.here, "Notes/_node.toml", "kind = \"notebook\"\n");
    put(&w.there, "Notes/_node.toml", "kind = \"notebook\"\n");
    put(&w.here, "Notes/a/index.md", "here");
    put(&w.there, "Notes/a/index.md", "there");
    let report = w.sync();
    assert!(report.sent.is_empty() && report.received.is_empty(), "the same file is not copied: {report:?}");
    assert_eq!(report.conflicts.len(), 1, "{report:?}");
    assert_eq!(text(&w.here, "Notes/a/index.md"), "here");
    assert_eq!(text(&w.here, &report.conflicts[0].copy), "there");
}

#[test]
fn a_deletion_is_copied_across_and_what_it_removes_here_is_kept() {
    let mut w = World::new("mirror-delete");
    notebook(&w.there);
    put(&w.there, "Travel/flights/tuesday/index.html", "<h1>Tuesday</h1>");
    w.sync();

    fs::remove_dir_all(w.here.join("Travel/flights/monday")).expect("delete here");
    let report = w.sync();
    assert_eq!(report.removed_there.len(), 2, "{report:?}");
    assert!(!w.there.join("Travel/flights/monday").exists(), "the empty page folder goes too");

    fs::remove_dir_all(w.there.join("Travel/flights/tuesday")).expect("delete there");
    let report = w.sync();
    assert_eq!(report.removed_here, vec!["Travel/flights/tuesday/index.html".to_string()], "{report:?}");
    assert!(!w.here.join("Travel/flights/tuesday").exists());
    let kept: Vec<_> = walk(&w.kept).into_iter().filter(|p| p.ends_with("index.html")).collect();
    assert_eq!(kept.len(), 1, "the page removed here is kept: {kept:?}");
    assert_eq!(fs::read_to_string(&kept[0]).expect("kept page"), "<h1>Tuesday</h1>");
}

#[test]
fn an_edit_beats_a_deletion_on_the_other_side() {
    let mut w = World::new("mirror-edit-wins");
    notebook(&w.there);
    put(&w.there, "Travel/flights/tuesday/index.html", "<h1>Tuesday</h1>");
    w.sync();

    fs::remove_file(w.there.join("Travel/flights/monday/index.html")).expect("delete there");
    put(&w.here, "Travel/flights/monday/index.html", "<p>edited here</p>");
    fs::remove_file(w.here.join("Travel/flights/tuesday/index.html")).expect("delete here");
    put(&w.there, "Travel/flights/tuesday/index.html", "<p>edited there</p>");
    let report = w.sync();
    assert!(report.removed_here.is_empty() && report.removed_there.is_empty(), "{report:?}");
    assert_eq!(text(&w.there, "Travel/flights/monday/index.html"), "<p>edited here</p>");
    assert_eq!(text(&w.here, "Travel/flights/tuesday/index.html"), "<p>edited there</p>");
}

#[test]
fn a_file_that_cannot_be_written_is_tried_again_next_time() {
    let mut w = World::new("mirror-retry");
    notebook(&w.there);
    w.sync();
    let target = w.there.join("Travel/flights/monday/index.html");
    let mut permissions = fs::metadata(&target).expect("meta").permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&target, permissions.clone()).expect("read only");
    put(&w.here, "Travel/flights/monday/index.html", "<p>offline edit</p>");

    let report = w.sync();
    assert_eq!(report.failed.len(), 1, "{report:?}");
    assert_eq!(report.failed[0].path, "Travel/flights/monday/index.html");
    assert_eq!(text(&w.here, "Travel/flights/monday/index.html"), "<p>offline edit</p>", "nothing here is lost");

    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(false);
    fs::set_permissions(&target, permissions).expect("writable");
    let report = w.sync();
    assert_eq!(report.sent, vec!["Travel/flights/monday/index.html".to_string()], "{report:?}");
    assert_eq!(text(&w.there, "Travel/flights/monday/index.html"), "<p>offline edit</p>");
}

#[test]
fn temporary_files_and_empty_folders_are_handled() {
    let mut w = World::new("mirror-temp");
    put(&w.here, "Notes/_node.toml", "kind = \"notebook\"\n");
    put(&w.here, "Notes/page/.index.html.4f2a.tmp", "half written");
    put(&w.there, "Notes/.tmp.drivedownload/part", "provider scratch");
    fs::create_dir_all(w.here.join("Notes/empty-section")).expect("folder");
    let report = w.sync();
    assert_eq!(report.sent, vec!["Notes/_node.toml".to_string()], "{report:?}");
    assert!(!w.there.join("Notes/page/.index.html.4f2a.tmp").exists());
    assert!(!w.here.join("Notes/.tmp.drivedownload").exists());
    assert!(w.there.join("Notes/empty-section").is_dir(), "a folder made here is made there");
}

#[test]
fn a_link_is_saved_and_read_back_with_what_it_has_seen() {
    let mut w = World::new("mirror-link");
    notebook(&w.there);
    let report = w.sync();
    let dir = w._dir.path().join("links");
    let mut link = Link::new("Travel", "content://com.google.android.apps.docs.storage/tree/abc", &w.here);
    link.manifest = w.manifest.clone();
    link.record(&report, None, now());
    link.save(&dir).expect("save");
    let all = Link::load_all(&dir);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0], link);
    assert_eq!(all[0].last.as_ref().map(|l| l.received), Some(4));
    Link::forget(&dir, &link.id).expect("forget");
    assert!(Link::load_all(&dir).is_empty());
    assert!(w.here.join("Travel").is_dir(), "forgetting a link keeps the copy here");
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(walk(&path));
            } else {
                out.push(path);
            }
        }
    }
    out
}

/// A shared folder that comes back empty (another account, a folder emptied by mistake) or a copy
/// here that was emptied is not taken as "delete everything on the other side": the sync stops
/// and says why, and nothing is removed.
#[test]
fn a_side_that_comes_back_empty_removes_nothing() {
    let mut w = World::new("mirror-empty-side");
    notebook(&w.there);
    w.sync();

    let elsewhere = w._dir.path().join("elsewhere");
    fs::create_dir_all(&elsewhere).expect("empty folder");
    let mut empty = FolderRemote::new(&elsewhere);
    let error = mirror::sync(&w.here, &mut empty, &mut w.manifest, &w.kept, now()).expect_err("an empty shared folder is refused");
    assert_eq!(error.kind(), std::io::ErrorKind::Other, "{error}");
    assert_eq!(text(&w.here, "Travel/flights/monday/index.html"), "<h1>Monday</h1><p>Leave at nine.</p>");
    assert!(!w.kept.exists(), "nothing was moved out of the copy");

    fs::remove_dir_all(w.here.join("Travel")).expect("empty the copy");
    let mut remote = FolderRemote::new(&w.there);
    mirror::sync(&w.here, &mut remote, &mut w.manifest, &w.kept, now()).expect_err("an emptied copy is refused");
    assert_eq!(text(&w.there, "Travel/flights/monday/index.html"), "<h1>Monday</h1><p>Leave at nine.</p>");
}
