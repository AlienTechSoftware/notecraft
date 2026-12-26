use notecraft_store::tree_manifest;
use std::io;
use std::path::{Path, PathBuf};

pub mod demo_download;

pub const NOTEBOOK_NAME: &str = "welcome-to-notecraft";

/// Finds the separate notebook folder beside the setup app on a mounted macOS DMG.
pub fn macos_dmg_payload(executable: &Path) -> Option<PathBuf> {
    let dmg_root = executable.parent()?.ancestors().nth(3)?;
    let payload = dmg_root.join("Welcome Notebook");
    payload.is_dir().then_some(payload)
}

/// Installs one generated edition (`html` or `cmgfm`) of the release Welcome notebook as the
/// app-managed notebook folder. The edition's own `_node.toml` ends up directly under the
/// notebook folder, so the notebook list finds it. Other notebooks in `notebooks_root` are never
/// visited or changed. Returns the installed notebook folder.
pub fn install_edition(payload: &Path, notebooks_root: &Path, format: &str) -> io::Result<PathBuf> {
    install_edition_named(payload, notebooks_root, format, NOTEBOOK_NAME)
}

/// Installs one generated edition as the notebook folder `name` under `notebooks_root`. Use this
/// for the full demo (`demo-notebook`), so it never replaces the Welcome notebook by accident.
pub fn install_edition_named(payload: &Path, notebooks_root: &Path, format: &str, name: &str) -> io::Result<PathBuf> {
    match install_guarded(payload, notebooks_root, format, name, None)? {
        Some(installed) => Ok(installed),
        None => Err(io::Error::other("the install reported no replacement")),
    }
}

/// Installs one generated edition, but only when the installed tree still matches
/// `expected_manifest`, the manifest recorded when it was installed. A note that landed
/// in the tree while the new edition was staged is never silently replaced: the install
/// reports no replacement and the installed tree is left as it was, so the caller can
/// ask the person instead. Returns the installed notebook folder, or `None` when the
/// tree changed.
pub fn install_edition_if_unchanged(payload: &Path, notebooks_root: &Path, format: &str, expected_manifest: &str) -> io::Result<Option<PathBuf>> {
    install_guarded(payload, notebooks_root, format, NOTEBOOK_NAME, Some(expected_manifest))
}

/// The shared install: stages the new edition, then swaps it in for the installed
/// tree. With an expected manifest, the installed tree must still match it when the
/// swap happens. The tree is checked once the staging copy is done, and the displaced
/// tree is checked again after the swap, before its backup is deleted: a write that
/// landed between the first check and the swap is caught by the second check, and the
/// previous tree is restored. A tree that cannot be read counts as changed.
fn install_guarded(payload: &Path, notebooks_root: &Path, format: &str, name: &str, expected_manifest: Option<&str>) -> io::Result<Option<PathBuf>> {
    validate_edition(payload, format)?;
    let destination = notebooks_root.join(name);
    if std::fs::symlink_metadata(&destination).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "refusing to replace a symbolic link at the notebook path"));
    }
    fs_create_dir_all(notebooks_root)?;
    let staging = notebooks_root.join(format!(".{name}-installing-{}", unique_suffix()));
    let backup = notebooks_root.join(format!(".{name}-backup-{}", unique_suffix()));
    fs_create_dir(&staging)?;
    if let Err(error) = copy_tree(&payload.join(format), &staging) {
        remove_tree_if_present(&staging);
        return Err(error);
    }
    let had_previous = destination.exists();
    if had_previous && let Some(expected) = expected_manifest {
        let unchanged = tree_manifest(&destination).is_ok_and(|current| current == expected);
        if !unchanged {
            remove_tree_if_present(&staging);
            return Ok(None);
        }
    }
    if had_previous && let Err(error) = rename_with_retry(&destination, &backup) {
        return finish_when_displace_fails(&staging, &destination, expected_manifest.is_some(), error);
    }
    if let Err(error) = rename_with_retry(&staging, &destination) {
        if had_previous {
            let _ = rename_with_retry(&backup, &destination);
        }
        remove_tree_if_present(&staging);
        return Err(error);
    }
    if had_previous {
        match expected_manifest {
            Some(expected) => {
                let unchanged = tree_manifest(&backup).is_ok_and(|current| current == expected);
                if unchanged {
                    remove_tree_if_present(&backup);
                } else {
                    restore_displaced(&destination, &backup, notebooks_root, name)?;
                    return Ok(None);
                }
            }
            None => remove_tree_if_present(&backup),
        }
    }
    Ok(Some(destination))
}

/// Moves the displaced tree back over a replacement that must not stand: the new
/// tree goes aside first, the displaced tree moves back, then the new tree is
/// dropped. When a move fails the displaced tree is left in place for recovery
/// and the failure is reported instead of deleting anything.
fn restore_displaced(destination: &Path, backup: &Path, notebooks_root: &Path, name: &str) -> io::Result<()> {
    let discarded = notebooks_root.join(format!(".{name}-discarded-{}", unique_suffix()));
    if rename_with_retry(destination, &discarded).is_err() || rename_with_retry(backup, destination).is_err() {
        let _ = rename_with_retry(&discarded, destination);
        return Err(io::Error::other(
            "the Welcome notebook changed while the update was prepared and the previous copy could not be restored; the previous copy is kept beside the notebooks folder",
        ));
    }
    remove_tree_if_present(&discarded);
    Ok(())
}

/// Renames, trying again for a few seconds while the system refuses with "Access is denied".
/// On Windows that refusal is often brief: a scanner or indexer that opened a file a moment
/// ago lets go of it again.
fn rename_with_retry(from: &Path, to: &Path) -> io::Result<()> {
    const ATTEMPTS: u32 = 6;
    let mut wait = std::time::Duration::from_millis(50);
    let mut attempt = 1;
    loop {
        match fs_rename(from, to) {
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied && attempt < ATTEMPTS => {
                std::thread::sleep(wait);
                wait = (wait * 2).min(std::time::Duration::from_millis(800));
                attempt += 1;
            }
            result => return result,
        }
    }
}

/// The legacy Windows fallback can write through open handles, but it cannot
/// replace a reviewed tree as a unit. Leave guarded installs untouched on failure.
fn finish_when_displace_fails(staging: &Path, destination: &Path, guarded: bool, error: io::Error) -> io::Result<Option<PathBuf>> {
    let result = if error.kind() != io::ErrorKind::PermissionDenied {
        Err(error)
    } else if guarded {
        Err(io::Error::new(
            error.kind(),
            format!("could not move the Welcome notebook; close files using it and try again. No files were replaced: {error}"),
        ))
    } else {
        replace_in_place(staging, destination).map(|()| Some(destination.to_owned()))
    };
    remove_tree_if_present(staging);
    result
}

/// Makes `destination` hold what `staging` holds without moving the directory.
/// Used only by unguarded installs when Windows refuses to move an open tree.
fn replace_in_place(staging: &Path, destination: &Path) -> io::Result<()> {
    let mut wanted = std::collections::HashSet::new();
    for entry in std::fs::read_dir(staging)? {
        let entry = entry?;
        let name = entry.file_name();
        let target = destination.join(&name);
        wanted.insert(name);
        if entry.file_type()?.is_dir() {
            if target.is_file() {
                std::fs::remove_file(&target)?;
            }
            if !target.is_dir() {
                std::fs::create_dir(&target)?;
            }
            replace_in_place(&entry.path(), &target)?;
        } else {
            if target.is_dir() {
                std::fs::remove_dir_all(&target)?;
            }
            make_writable(&target);
            write_over(&entry.path(), &target)?;
        }
    }
    for entry in std::fs::read_dir(destination)? {
        let entry = entry?;
        if wanted.contains(&entry.file_name()) {
            continue;
        }
        let path = entry.path();
        let _ = if entry.file_type().is_ok_and(|kind| kind.is_dir()) { std::fs::remove_dir_all(&path) } else { std::fs::remove_file(&path) };
    }
    Ok(())
}

/// Writes `source` over `target` through the file's own contents, never by deleting or replacing
/// the file: a file another program holds open for reading and writing can still be written.
fn write_over(source: &Path, target: &Path) -> io::Result<()> {
    let mut out =
        if target.exists() { std::fs::OpenOptions::new().write(true).truncate(true).open(target)? } else { std::fs::File::create_new(target)? };
    std::io::copy(&mut std::fs::File::open(source)?, &mut out)?;
    Ok(())
}

/// Clears the read-only mark so a file can be written over. A file that is not there is fine.
fn make_writable(path: &Path) {
    if let Ok(metadata) = std::fs::metadata(path) {
        let mut permissions = metadata.permissions();
        if permissions.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            permissions.set_readonly(false);
            let _ = std::fs::set_permissions(path, permissions);
        }
    }
}

/// Checks that one edition is complete before anything in the notebooks folder is replaced.
fn validate_edition(payload: &Path, format: &str) -> io::Result<()> {
    let page = match format {
        "html" => "00-start/welcome/index.html",
        "cmgfm" => "00-start/welcome/index.md",
        other => {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("unknown page format {other:?}")));
        }
    };
    let format_root = payload.join(format);
    for relative in [Path::new("_node.toml").to_path_buf(), PathBuf::from(page)] {
        if !format_root.join(&relative).is_file() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the User Assistance payload is incomplete: missing {format}/{}", relative.display()),
            ));
        }
    }
    let language_count = std::fs::read_dir(&format_root)?
        .filter_map(Result::ok)
        .filter(|entry| {
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                return false;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else { return false };
            let Some((number, language)) = name.split_once('-') else { return false };
            matches!(number.parse::<u8>(), Ok(10..=27)) && language.len() == 2 && language.bytes().all(|byte| byte.is_ascii_lowercase())
        })
        .count();
    if language_count != 18 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the {format} User Assistance notebook has {language_count} language folders; expected 18"),
        ));
    }
    Ok(())
}

fn copy_tree(source: &Path, destination: &Path) -> io::Result<()> {
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let target = destination.join(entry.file_name());
        if file_type.is_dir() {
            std::fs::create_dir(&target)?;
            copy_tree(&entry.path(), &target)?;
        } else if file_type.is_file() {
            std::fs::copy(entry.path(), target)?;
        } else {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "the User Assistance payload contains a non-file entry"));
        }
    }
    Ok(())
}

fn unique_suffix() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|duration| duration.as_nanos()).unwrap_or_default();
    format!("{}-{nanos}", std::process::id())
}

fn fs_create_dir_all(path: &Path) -> io::Result<()> {
    std::fs::create_dir_all(path)
}

fn fs_create_dir(path: &Path) -> io::Result<()> {
    std::fs::create_dir(path)
}

fn fs_rename(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::rename(from, to)
}

fn remove_tree_if_present(path: &Path) {
    if path.exists() {
        let _ = std::fs::remove_dir_all(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_store::testing::TempDir;
    use std::fs;

    fn payload(root: &Path) -> PathBuf {
        let source = root.join("payload");
        for (format, filename, content) in [("html", "index.html", "HTML format"), ("cmgfm", "index.md", "CMGFM format")] {
            let variant = source.join(format);
            fs::create_dir_all(variant.join("00-start/welcome")).expect("create format payload");
            fs::write(variant.join("_node.toml"), format!("kind = \"notebook\"\nformat = \"{format}\"\n")).expect("notebook metadata");
            fs::write(variant.join("00-start/welcome").join(filename), content).expect("welcome page");
            for (number, language) in [
                (10, "en"),
                (11, "es"),
                (12, "fr"),
                (13, "de"),
                (14, "hi"),
                (15, "ru"),
                (16, "zh"),
                (17, "ja"),
                (18, "ko"),
                (19, "tr"),
                (20, "ar"),
                (21, "fa"),
                (22, "ur"),
                (23, "he"),
                (24, "pl"),
                (25, "pt"),
                (26, "uk"),
                (27, "hu"),
            ] {
                fs::create_dir_all(variant.join(format!("{number}-{language}"))).expect("create language folder");
            }
        }
        source
    }

    fn fixture() -> (TempDir, PathBuf, PathBuf) {
        let temp = TempDir::new("notecraft-setup");
        let source = payload(temp.path());
        let notebooks = temp.path().join("Documents/NoteCraft");
        (temp, source, notebooks)
    }

    #[test]
    fn macos_setup_app_finds_the_sibling_dmg_notebook_payload() {
        let temp = TempDir::new("notecraft-dmg-payload");
        let executable = temp.path().join("Install NoteCraft Welcome Notebook.app/Contents/MacOS/notecraft-setup");
        fs::create_dir_all(executable.parent().expect("setup executable parent")).expect("create setup bundle");
        fs::write(&executable, b"setup helper").expect("write setup helper fixture");
        let payload = temp.path().join("Welcome Notebook");
        fs::create_dir_all(&payload).expect("create DMG sibling payload");

        assert_eq!(macos_dmg_payload(&executable), Some(payload));
    }

    #[test]
    fn macos_setup_app_treats_an_omitted_dmg_payload_as_absent() {
        let temp = TempDir::new("notecraft-dmg-no-payload");
        let executable = temp.path().join("Install NoteCraft Welcome Notebook.app/Contents/MacOS/notecraft-setup");
        fs::create_dir_all(executable.parent().expect("setup executable parent")).expect("create setup bundle");
        fs::write(&executable, b"setup helper").expect("write setup helper fixture");

        assert_eq!(macos_dmg_payload(&executable), None);
    }

    #[test]
    fn official_generated_demo_is_a_valid_payload_for_both_editions() {
        let payload = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/demo/DemoNotebook");
        validate_edition(&payload, "html").expect("official HTML edition is valid");
        validate_edition(&payload, "cmgfm").expect("official CMGFM edition is valid");
    }

    #[test]
    fn installs_only_the_chosen_edition_at_the_notebook_root() {
        let (_temp, source, notebooks) = fixture();
        let other = notebooks.join("My notebook");
        fs::create_dir_all(&other).expect("create user notebook");
        fs::write(other.join("notes.txt"), "user content").expect("write user content");
        let destination = install_edition(&source, &notebooks, "cmgfm").expect("install CMGFM edition");

        assert_eq!(destination, notebooks.join(NOTEBOOK_NAME));
        assert!(destination.join("_node.toml").is_file(), "the edition's notebook metadata is directly under the notebook folder");
        assert_eq!(fs::read(destination.join("00-start/welcome/index.md")).expect("CMGFM format"), b"CMGFM format");
        assert!(!destination.join("html").exists(), "the other edition is not installed");
        assert_eq!(fs::read(other.join("notes.txt")).expect("user content"), b"user content");
    }

    #[test]
    fn an_existing_demo_is_replaced_but_sibling_notebooks_are_untouched() {
        let (_temp, source, notebooks) = fixture();
        let destination = notebooks.join(NOTEBOOK_NAME);
        fs::create_dir_all(destination.join("00-start/welcome")).expect("create existing demo");
        fs::write(destination.join("old-page.txt"), "old version").expect("write old demo");
        let other = notebooks.join("Work");
        fs::create_dir_all(&other).expect("create user notebook");
        fs::write(other.join("notes.txt"), "keep my notes").expect("write user notes");

        fs::write(source.join("html/00-start/welcome/index.html"), "updated HTML").expect("update payload");
        assert_eq!(install_edition(&source, &notebooks, "html").expect("replace existing demo"), destination);
        assert!(!destination.join("old-page.txt").exists(), "stale demo data is removed");
        assert_eq!(fs::read(destination.join("00-start/welcome/index.html")).expect("new demo"), b"updated HTML");
        assert_eq!(fs::read(other.join("notes.txt")).expect("user notes"), b"keep my notes");
    }

    #[test]
    fn replacing_in_place_writes_every_file_and_removes_what_the_new_edition_dropped() {
        let (_temp, source, notebooks) = fixture();
        let destination = install_edition(&source, &notebooks, "html").expect("initial install");
        fs::write(destination.join("old-page.txt"), "old version").expect("a page the new edition dropped");
        fs::create_dir_all(destination.join("retired-section/page")).expect("a section the new edition dropped");
        fs::write(destination.join("00-start/welcome/index.html"), "old welcome").expect("the old welcome page");
        let staging = notebooks.join("staged");
        fs::create_dir_all(&staging).expect("staging folder");
        copy_tree(&source.join("html"), &staging).expect("stage the new edition");
        fs::write(staging.join("00-start/welcome/index.html"), "new welcome").expect("the new welcome page");

        replace_in_place(&staging, &destination).expect("an unguarded replacement replaces the tree");

        assert_eq!(fs::read(destination.join("00-start/welcome/index.html")).expect("welcome page"), b"new welcome");
        assert!(destination.join("_node.toml").is_file());
        assert!(destination.join("23-he").is_dir());
        assert!(!destination.join("old-page.txt").exists(), "a dropped page is removed");
        assert!(!destination.join("retired-section").exists(), "a dropped section is removed");
    }

    #[test]
    fn a_read_only_file_in_the_old_demo_is_written_over_in_place() {
        let (_temp, source, notebooks) = fixture();
        let destination = install_edition(&source, &notebooks, "html").expect("initial install");
        let page = destination.join("00-start/welcome/index.html");
        let mut permissions = fs::metadata(&page).expect("page metadata").permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&page, permissions).expect("mark the old page read-only");
        let staging = notebooks.join("staged");
        fs::create_dir_all(&staging).expect("staging folder");
        copy_tree(&source.join("html"), &staging).expect("stage the new edition");
        fs::write(staging.join("00-start/welcome/index.html"), "new welcome").expect("the new welcome page");

        replace_in_place(&staging, &destination).expect("an unguarded replacement replaces the tree");

        assert_eq!(fs::read(&page).expect("welcome page"), b"new welcome");
    }

    /// Issue #486: with a file of the old Welcome notebook held open, Windows refuses to move the
    /// notebook folder ("Access is denied", os error 5). The update still goes in, file by file.
    #[cfg(windows)]
    #[test]
    fn an_update_goes_in_while_a_file_of_the_old_demo_is_open() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        const FILE_SHARE_WRITE: u32 = 2;
        let (_temp, source, notebooks) = fixture();
        let destination = install_edition(&source, &notebooks, "html").expect("initial install");
        let held = destination.join("00-start/welcome/index.html");
        let _open = fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE).open(&held).expect("hold the page open");
        assert_eq!(
            fs::rename(&destination, notebooks.join("moved")).expect_err("Windows refuses to move the folder").kind(),
            io::ErrorKind::PermissionDenied
        );
        fs::write(source.join("html/00-start/welcome/index.html"), "updated HTML").expect("update payload");

        assert_eq!(install_edition(&source, &notebooks, "html").expect("update in place"), destination);

        assert_eq!(fs::read(&held).expect("updated page"), b"updated HTML");
        let leftovers: Vec<_> = fs::read_dir(&notebooks)
            .expect("notebooks folder")
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with('.'))
            .collect();
        assert!(leftovers.is_empty(), "no staging or backup folder is left behind");
    }

    #[test]
    fn a_missing_demo_is_recreated_on_next_install() {
        let (_temp, source, notebooks) = fixture();
        let destination = install_edition(&source, &notebooks, "html").expect("initial install");
        fs::remove_dir_all(&destination).expect("user deletes the notebook");
        assert_eq!(install_edition(&source, &notebooks, "html").expect("reinstall deleted demo"), destination);
        assert!(destination.join("00-start/welcome/index.html").is_file(), "the app recreates its managed demo");
    }

    #[test]
    fn an_incomplete_edition_fails_without_replacing_the_existing_demo() {
        let (_temp, source, notebooks) = fixture();
        fs::create_dir_all(notebooks.join(NOTEBOOK_NAME)).expect("create current demo");
        fs::write(notebooks.join(NOTEBOOK_NAME).join("keep.txt"), "current").expect("write current demo");
        fs::remove_file(source.join("html/00-start/welcome/index.html")).expect("remove required HTML page");
        assert_eq!(install_edition(&source, &notebooks, "html").expect_err("reject incomplete payload").kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read(notebooks.join(NOTEBOOK_NAME).join("keep.txt")).expect("current demo"), b"current");
    }

    #[test]
    fn an_edition_missing_a_language_is_rejected_before_replacing_the_current_demo() {
        let (_temp, source, notebooks) = fixture();
        let destination = notebooks.join(NOTEBOOK_NAME);
        fs::create_dir_all(&destination).expect("create current demo");
        fs::write(destination.join("keep.txt"), "current").expect("write current demo");
        fs::remove_dir_all(source.join("html/23-he")).expect("remove one generated language");

        assert_eq!(install_edition(&source, &notebooks, "html").expect_err("reject incomplete languages").kind(), io::ErrorKind::InvalidData);
        assert_eq!(fs::read(destination.join("keep.txt")).expect("current demo"), b"current");
    }

    #[test]
    fn an_unknown_format_is_rejected_before_anything_is_written() {
        let (_temp, source, notebooks) = fixture();
        assert_eq!(install_edition(&source, &notebooks, "docx").expect_err("reject unknown format").kind(), io::ErrorKind::InvalidInput);
        assert!(!notebooks.join(NOTEBOOK_NAME).exists());
    }

    fn assert_no_leftovers(notebooks: &Path) {
        let leftovers: Vec<_> = fs::read_dir(notebooks)
            .expect("notebooks folder")
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with('.'))
            .collect();
        assert!(leftovers.is_empty(), "no staging or backup folder is left behind: {leftovers:?}");
    }

    #[test]
    fn guarded_install_replaces_a_matching_tree() {
        let (_temp, source, notebooks) = fixture();
        let destination = install_edition(&source, &notebooks, "html").expect("initial install");
        fs::write(source.join("html/00-start/welcome/index.html"), "updated HTML").expect("update payload");
        let manifest = notecraft_store::tree_manifest(&destination).expect("manifest");

        assert_eq!(
            install_edition_if_unchanged(&source, &notebooks, "html", &manifest).expect("guarded install"),
            Some(destination.clone()),
            "a tree that still matches its manifest is replaced"
        );
        assert_eq!(fs::read(destination.join("00-start/welcome/index.html")).expect("new page"), b"updated HTML");
        assert_no_leftovers(&notebooks);
    }

    #[test]
    fn guarded_install_refuses_a_changed_tree_and_keeps_it() {
        let (_temp, source, notebooks) = fixture();
        let destination = install_edition(&source, &notebooks, "html").expect("initial install");
        let manifest = notecraft_store::tree_manifest(&destination).expect("manifest");
        fs::write(destination.join("00-start/welcome/index.html"), "my notes").expect("edit");
        fs::write(source.join("html/00-start/welcome/index.html"), "updated HTML").expect("update payload");

        assert_eq!(
            install_edition_if_unchanged(&source, &notebooks, "html", &manifest).expect("guarded install"),
            None,
            "a tree that changed since its manifest was recorded is not replaced"
        );
        assert_eq!(fs::read(destination.join("00-start/welcome/index.html")).expect("kept page"), b"my notes");
        assert_no_leftovers(&notebooks);
    }

    #[test]
    fn guarded_install_refuses_a_tree_with_an_added_file() {
        let (_temp, source, notebooks) = fixture();
        let destination = install_edition(&source, &notebooks, "html").expect("initial install");
        let manifest = notecraft_store::tree_manifest(&destination).expect("manifest");
        fs::write(destination.join("my-note.txt"), "my note").expect("added file");

        assert_eq!(
            install_edition_if_unchanged(&source, &notebooks, "html", &manifest).expect("guarded install"),
            None,
            "an added file changes the tree, so it is not replaced"
        );
        assert_eq!(fs::read(destination.join("my-note.txt")).expect("kept note"), b"my note");
        assert_no_leftovers(&notebooks);
    }

    #[test]
    fn denied_guarded_displace_preserves_the_entire_notebook() {
        let (_temp, source, notebooks) = fixture();
        let destination = install_edition(&source, &notebooks, "html").expect("initial install");
        fs::write(destination.join("my-note.txt"), "my notes").expect("local note");
        let before = tree_manifest(&destination).expect("reviewed tree");
        let staging = notebooks.join("staged");
        fs::create_dir_all(&staging).expect("staging folder");
        copy_tree(&source.join("html"), &staging).expect("stage the new edition");
        fs::write(staging.join("00-start/welcome/index.html"), "new welcome").expect("new page");

        let denied = io::Error::new(io::ErrorKind::PermissionDenied, "simulated open file");
        let err = finish_when_displace_fails(&staging, &destination, true, denied).expect_err("guarded install must be retryable");
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(tree_manifest(&destination).expect("notebook is unchanged"), before);
        assert!(!staging.exists(), "staging was cleaned up");
    }

    #[test]
    fn denied_unguarded_displace_still_allows_the_legacy_update() {
        let (_temp, source, notebooks) = fixture();
        let destination = install_edition(&source, &notebooks, "html").expect("initial install");
        let staging = notebooks.join("staged");
        fs::create_dir_all(&staging).expect("staging folder");
        copy_tree(&source.join("html"), &staging).expect("stage the new edition");
        fs::write(staging.join("00-start/welcome/index.html"), "new welcome").expect("new page");

        let denied = io::Error::new(io::ErrorKind::PermissionDenied, "simulated open file");
        assert_eq!(finish_when_displace_fails(&staging, &destination, false, denied).expect("legacy replacement"), Some(destination.clone()));
        assert_eq!(fs::read(destination.join("00-start/welcome/index.html")).expect("new page"), b"new welcome");
        assert!(!staging.exists(), "staging was cleaned up");
    }
}
