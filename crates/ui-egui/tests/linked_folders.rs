//! Issue #862: File > Open lists the folders other apps share that are linked to copies on this
//! device, says how each stands, and has Link a folder, Open, Sync now and Unlink; File > Info
//! names the copy as a copy, never as an ordinary local notebook. The links here are real: a
//! shared folder laid out in a temporary folder, synced into a copy with the real sync, and the
//! buttons pressed the way a person presses them.

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use notecraft_store::mirror::FolderRemote;
use notecraft_store::testing::TempDir;
use notecraft_ui_egui::backstage::{self, AccountChoice, Act, CopyChoice, PagePrefs, QuickNotes};
use notecraft_ui_egui::linked::{self, Linked, View};
use std::path::Path;
use std::time::SystemTime;

/// A shared folder holding one notebook, linked and synced into `NoteCraft/travel`.
fn linked_and_synced(t: &TempDir) -> (Linked, String) {
    let there = t.path().join("Drive").join("Travel");
    std::fs::create_dir_all(there.join("flights").join("monday")).expect("shared folder");
    std::fs::write(there.join("_node.toml"), "kind = \"notebook\"\ntitle = \"Travel\"\n").expect("notebook");
    std::fs::write(there.join("flights").join("_node.toml"), "kind = \"section\"\ntitle = \"Flights\"\n").expect("section");
    std::fs::write(there.join("flights").join("monday").join("index.html"), "<p>Leave at nine.</p>").expect("page");
    let dir = t.path().join("linked-folders");
    let mut linked = Linked::load(&dir);
    let id = linked.add("Travel", &there.to_string_lossy(), &t.path().join("NoteCraft")).expect("link");
    let (link, _) = linked::run(linked.get(&id).cloned().expect("link"), &mut FolderRemote::new(&there), &dir, SystemTime::now());
    link.save(&dir).expect("save");
    (Linked::load(&dir), id)
}

fn file_screen(page: &'static str, notebooks: Vec<notecraft_store::Node>, view: View) -> Harness<'static, Vec<Act>> {
    Harness::builder().with_size(vec2(1100.0, 1400.0)).build_ui_state(
        move |ui, acts: &mut Vec<Act>| {
            let t = notecraft_ui_egui::theme::Theme::DEFAULT.tokens();
            let found = backstage::show(
                ui,
                &notebooks,
                &[],
                "/notebooks",
                &[],
                &view,
                page,
                &|p: &Path| p.to_string_lossy().into_owned(),
                Path::new("/telemetry"),
                "none",
                None,
                notecraft_ui_egui::i18n::AUTO,
                &[],
                100,
                true,
                false,
                PagePrefs::default(),
                &QuickNotes::default(),
                false,
                &notecraft_ui_egui::update::Status::Idle,
                &mut CopyChoice::default(),
                &mut AccountChoice::default(),
                &mut notecraft_ui_egui::portable::Choice::default(),
                None,
                &mut Vec::new(),
                &mut notecraft_ui_egui::backups::Choice::default(),
                &mut Vec::new(),
                &t,
            );
            acts.extend(found);
        },
        Vec::new(),
    )
}

#[test]
fn file_open_lists_a_linked_folder_with_its_status_and_buttons() {
    let t = TempDir::new("ui-linked-open");
    let (linked, id) = linked_and_synced(&t);
    let view = linked.view(true, &|p: &Path| p.to_string_lossy().into_owned());
    let mut h = file_screen("Open", Vec::new(), view);
    h.run();
    assert!(h.query_by_label("Folders from other apps").is_some());
    assert!(h.query_by_label("Travel").is_some());
    assert!(h.query_by_label_contains("3 received").is_some(), "the last sync is shown");
    assert!(h.query_by_label_contains("Copy on this device:").is_some());

    h.get_by_label("Sync now").click();
    h.run();
    assert_eq!(h.state().as_slice(), [Act::SyncLinked(id.clone())]);
    h.state_mut().clear();
    h.get_by_label("Unlink").click();
    h.run();
    assert_eq!(h.state().as_slice(), [Act::UnlinkFolder(id.clone())]);
    h.state_mut().clear();
    h.get_by_label("Link a folder").click();
    h.run();
    assert_eq!(h.state().as_slice(), [Act::LinkFolder]);
}

#[test]
fn where_folders_cannot_be_linked_file_open_does_not_offer_it() {
    let t = TempDir::new("ui-linked-off");
    let (linked, _) = linked_and_synced(&t);
    let mut h = file_screen("Open", Vec::new(), linked.view(false, &|p: &Path| p.to_string_lossy().into_owned()));
    h.run();
    assert!(h.query_by_label("Folders from other apps").is_none());
    assert!(h.query_by_label("Link a folder").is_none());
}

#[test]
fn file_info_names_the_copy_of_a_linked_folder() {
    let t = TempDir::new("ui-linked-info");
    let (linked, id) = linked_and_synced(&t);
    let here = linked.get(&id).expect("link").here.clone();
    let copy = notecraft_store::tree::load_tree(&std::fs::canonicalize(&here).expect("canonical")).expect("a notebook");
    let mut h = file_screen("Info", vec![copy], linked.view(true, &|p: &Path| p.to_string_lossy().into_owned()));
    h.run();
    assert!(h.query_by_label_contains("Copy of the shared folder Travel").is_some());
    assert!(h.query_by_label("Local notebook").is_none());
}
