//! Issue #730: File > New and File > Open offer the cloud folders found on this computer, and
//! File > Info says which cloud a notebook is kept in. The File screen is drawn with real cloud
//! folders laid out in a temporary folder, the way each provider's app lays them out, and the
//! buttons are pressed the way a person presses them.

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use notecraft_store::cloud::{CloudFolder, Env, Platform, Provider, detect};
use notecraft_store::testing::TempDir;
use notecraft_ui_egui::backstage::{self, AccountChoice, Act, CopyChoice, PagePrefs, QuickNotes};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A home folder with a Dropbox folder and two Nextcloud folders named in the app's .cfg file.
fn home_with_clouds(t: &TempDir) -> Vec<CloudFolder> {
    let home = t.path().join("home");
    std::fs::create_dir_all(home.join("Dropbox")).expect("Dropbox");
    let docs = t.path().join("Team docs");
    std::fs::create_dir_all(&docs).expect("Nextcloud folder");
    std::fs::create_dir_all(home.join(".config").join("Nextcloud")).expect("config");
    std::fs::write(
        home.join(".config").join("Nextcloud").join("nextcloud.cfg"),
        format!("[Accounts]\n0\\Folders\\1\\localPath={}\n", docs.display()),
    )
    .expect("nextcloud.cfg");
    std::fs::create_dir_all(home.join("Nextcloud")).expect("default Nextcloud folder");
    detect(&Env { platform: Platform::Linux, home, vars: BTreeMap::new(), drives: Vec::new() })
}

fn file_screen(page: &'static str, notebooks: Vec<notecraft_store::Node>, cloud: Vec<CloudFolder>) -> Harness<'static, Vec<Act>> {
    Harness::builder().with_size(vec2(1100.0, 900.0)).build_ui_state(
        move |ui, acts: &mut Vec<Act>| {
            let t = notecraft_ui_egui::theme::Theme::DEFAULT.tokens();
            let found = backstage::show(
                ui,
                &notebooks,
                &[],
                "/notebooks",
                &cloud,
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
                false,
                PagePrefs::default(),
                &QuickNotes::default(),
                &notecraft_ui_egui::backstage::SendTo::default(),
                false,
                &notecraft_ui_egui::update::Status::Idle,
                (notecraft_ui_egui::theme::ModePref::Light, notecraft_ui_egui::theme::Accent::Default),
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
fn file_new_makes_a_notebook_in_the_cloud_folder_pressed() {
    let t = TempDir::new("ui-cloud-new");
    let cloud = home_with_clouds(&t);
    assert_eq!(cloud.iter().map(|c| c.provider).collect::<Vec<_>>(), vec![Provider::Dropbox, Provider::Nextcloud, Provider::Nextcloud]);
    let mut h = file_screen("New", Vec::new(), cloud.clone());
    h.run();
    h.get_by_label("New notebook in Nextcloud (Team docs)").click();
    h.run();
    assert_eq!(h.state().as_slice(), [Act::NewNotebookIn(cloud[1].path.clone())]);
    h.state_mut().clear();
    h.get_by_label("New notebook in Dropbox").click();
    h.run();
    assert_eq!(h.state().as_slice(), [Act::NewNotebookIn(cloud[0].path.clone())]);
}

#[test]
fn file_open_starts_the_chooser_in_the_cloud_folder_pressed() {
    let t = TempDir::new("ui-cloud-open");
    let cloud = home_with_clouds(&t);
    let mut h = file_screen("Open", Vec::new(), cloud.clone());
    h.run();
    h.get_by_label("Open from Nextcloud").click();
    h.run();
    assert_eq!(h.state().as_slice(), [Act::OpenFromCloud(cloud[2].path.clone())]);
}

#[test]
fn with_no_cloud_folder_the_file_screen_says_so() {
    for page in ["New", "Open"] {
        let mut h = file_screen(page, Vec::new(), Vec::new());
        h.run();
        assert!(h.query_by_label_contains("No cloud folder was found on this computer").is_some(), "{page}");
        assert!(h.query_by_label_contains("New notebook in").is_none() && h.query_by_label_contains("Open from").is_none(), "{page}");
    }
}

#[test]
fn file_info_says_which_cloud_a_notebook_is_stored_in() {
    let t = TempDir::new("ui-cloud-info");
    let cloud = home_with_clouds(&t);
    let in_dropbox = notebook(&cloud[0].path.join("recipes"), "Recipes");
    // A notebook opened from a cloud folder is known by its canonical path, which on Windows
    // starts `\\?\`, while the cloud folder came from a variable or config file without it.
    let mut opened = notebook(&cloud[1].path.join("minutes"), "Minutes");
    opened.path = std::fs::canonicalize(&opened.path).expect("canonical path");
    let local = notebook(&t.path().join("local").join("diary"), "Diary");
    let mut h = file_screen("Info", vec![in_dropbox, opened, local], cloud);
    h.run();
    assert!(h.query_by_label("Stored in Dropbox").is_some());
    assert!(h.query_by_label("Stored in Nextcloud (Team docs)").is_some());
    assert!(h.query_by_label("Local notebook").is_some());
}

fn notebook(dir: &Path, title: &str) -> notecraft_store::Node {
    let parent = dir.parent().map(PathBuf::from).unwrap_or_default();
    let settings = notecraft_store::Settings::at(parent.join("settings.toml"));
    let made = notecraft_store::ops::create_notebook(&parent, title, None, &settings).expect("notebook");
    notecraft_store::tree::load_tree(&made).expect("tree")
}

/// A cloud account folder can have a long name. On Info, where a notebook is kept stays inside
/// the column: beside its path when both fit, else under the path and wrapped, never past the
/// edge where the page could not be scrolled to see it.
#[test]
fn file_info_keeps_a_long_cloud_account_name_inside_a_narrow_window() {
    let t = TempDir::new("ui-cloud-long-name");
    let folder = t.path().join("OneDrive");
    std::fs::create_dir_all(&folder).expect("cloud folder");
    let label = "OneDrive - Contoso Research and Development Laboratories International".to_string();
    let cloud = vec![CloudFolder { provider: Provider::OneDrive, label: label.clone(), path: folder.clone(), real: None }];
    let kept = format!("Stored in OneDrive ({label})");
    let mut h = file_screen("Info", vec![notebook(&folder.join("plans"), "Plans")], cloud);
    h.set_size(vec2(460.0, 900.0));
    h.run();
    let at = h.get_by_label(&kept).rect();
    assert!(at.right() <= 460.0 + 0.5, "where it is kept stays in the window: {at:?}");
    let path = h.get_all_by_label_contains("plans").next().expect("the path").rect();
    assert!(at.top() >= path.bottom() - 1.0, "and goes under the path when the two do not fit: {path:?} {at:?}");

    // With room for both, they share a line.
    h.set_size(vec2(1600.0, 900.0));
    h.run();
    let at = h.get_by_label(&kept).rect();
    let path = h.get_all_by_label_contains("plans").next().expect("the path").rect();
    assert!((at.center().y - path.center().y).abs() < 4.0 && path.right() < at.left(), "one line when both fit: {path:?} {at:?}");
}

/// A cloud folder's button sits beside its name only when it fits in the row's control column.
/// A long account folder name makes "New notebook in {name}" wider than that column, so the button
/// goes under the name and path and wraps there: never over the name, never past the window's edge.
#[test]
fn file_new_keeps_a_long_cloud_buttons_label_off_its_name_and_inside_the_window() {
    use egui::accesskit::Role;
    let t = TempDir::new("ui-cloud-long-button");
    let folder = t.path().join("OneDrive");
    std::fs::create_dir_all(&folder).expect("cloud folder");
    let label = "OneDrive - Contoso Research and Development Laboratories International".to_string();
    let cloud = vec![CloudFolder { provider: Provider::OneDrive, label: label.clone(), path: folder.clone(), real: None }];
    let name = format!("OneDrive ({label})");
    let button = format!("New notebook in {name}");
    let mut h = file_screen("New", Vec::new(), cloud);
    for width in [460.0, 1100.0, 1600.0] {
        h.set_size(vec2(width, 900.0));
        h.run();
        let named = h.get_by_role_and_label(Role::Label, &name).rect();
        let at = h.get_by_role_and_label(Role::Button, &button).rect();
        assert!(at.right() <= width + 0.5, "the button stays inside a {width} window: {at:?}");
        assert!(!at.intersects(named), "and is not drawn over the folder's name at {width}: {at:?} {named:?}");
    }
    h.get_by_role_and_label(Role::Button, &button).click();
    h.run();
    assert_eq!(h.state().as_slice(), [Act::NewNotebookIn(folder)], "a wrapped button still does its work");
}
