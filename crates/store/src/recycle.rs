//! A notebook-local recycle bin for pages, sections and section groups.

use crate::error::{Result, StoreError};
use crate::tree;
use notecraft_model::{NodeKind, id::new_id, kv, time::iso_now};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recycled {
    pub id: String,
    pub title: String,
    pub deleted: String,
    pub count: usize,
    /// What was recycled: a page, a section or a section group.
    pub kind: NodeKind,
    /// Where it came from, relative to the notebook, with `/` between the parts. Empty when
    /// the entry does not say.
    pub original: String,
}

fn canonical(path: &Path) -> Result<PathBuf> {
    fs::canonicalize(path).map_err(|e| StoreError::io("open", path, e))
}

fn bin(notebook: &Path) -> PathBuf {
    notebook.join(".notecraft").join("recycle-bin")
}

fn checked_bin(notebook: &Path, create: bool) -> Result<PathBuf> {
    let meta = notebook.join(".notecraft");
    if create && !meta.exists() {
        fs::create_dir(&meta).map_err(|e| StoreError::io("create", &meta, e))?;
    }
    if !meta.exists() {
        return Ok(bin(notebook));
    }
    let meta_real = canonical(&meta)?;
    if !meta_real.starts_with(notebook) {
        return Err(StoreError::invalid("the notebook metadata folder points outside this notebook"));
    }
    let dir = meta.join("recycle-bin");
    if create && !dir.exists() {
        fs::create_dir(&dir).map_err(|e| StoreError::io("create", &dir, e))?;
    }
    if !dir.exists() {
        return Ok(dir);
    }
    let real = canonical(&dir)?;
    if !real.starts_with(notebook) {
        return Err(StoreError::invalid("the recycle bin points outside this notebook"));
    }
    Ok(real)
}

/// Descendants of an unlocked protected section must never leave plaintext in the bin.
/// A sealed section itself can still be recycled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Disposition {
    Recycle,
    Permanent,
}

fn disposition_of(path: &Path) -> Disposition {
    if crate::protect::section_of(path).is_some_and(|section| section != path) { Disposition::Permanent } else { Disposition::Recycle }
}

/// Classify the same resolved path that deletion will use.
pub fn disposition(path: &Path) -> Result<Disposition> {
    Ok(disposition_of(&canonical(path)?))
}

/// Delete a node below a notebook under the current protection policy.
pub fn delete(notebook: &Path, path: &Path) -> Result<usize> {
    delete_reviewed(notebook, path, None)
}

/// When a caller reviewed a specific outcome, reject a change in either direction.
pub fn delete_reviewed(notebook: &Path, path: &Path, reviewed: Option<Disposition>) -> Result<usize> {
    let notebook = canonical(notebook)?;
    let path = canonical(path)?;
    let info = tree::read_node(&notebook).ok_or_else(|| StoreError::invalid("that is not a notebook"))?;
    if info.kind != NodeKind::Notebook {
        return Err(StoreError::invalid("the recycle bin belongs to a notebook"));
    }
    if path == notebook || !path.starts_with(&notebook) {
        return Err(StoreError::invalid("only a page, section or group inside this notebook can be recycled"));
    }
    let node = tree::load_tree(&path).ok_or_else(|| StoreError::invalid(format!("{} is not a NoteCraft node", path.display())))?;
    let count = node.count();
    // A password-protected section keeps no plain copy of what is in it outside its own folder
    // (issue #523): a page deleted from it while it is unlocked is deleted, not kept in the bin,
    // and the section itself goes to the bin only sealed.
    let actual = disposition_of(&path);
    if reviewed.is_some_and(|expected| expected != actual) {
        return Err(StoreError::invalid("section protection changed, review the deletion again"));
    }
    if actual == Disposition::Permanent {
        crate::protect::refuse_if_locked(&path)?;
        crate::ops::remove_tree(&path).map_err(|e| StoreError::io("delete", &path, e))?;
        return Ok(count);
    }
    if crate::protect::may_be_open_in(&path) {
        return Err(StoreError::invalid("lock its password-protected sections before deleting it"));
    }
    let id = new_id();
    let bin = checked_bin(&notebook, true)?;
    let entry = bin.join(&id);
    let item = entry.join("item");
    fs::create_dir_all(&bin).map_err(|e| StoreError::io("create", &bin, e))?;
    fs::create_dir(&entry).map_err(|e| StoreError::io("create", &entry, e))?;
    let relative = path.strip_prefix(&notebook).map_err(|_| StoreError::invalid("the item is outside its notebook"))?;
    let relative = relative.to_string_lossy().replace('\\', "/");
    let manifest = format!(
        "id = {}\ntitle = {}\ndeleted = {}\noriginal = {}\n",
        kv::quote(&id),
        kv::quote(&node.info.title),
        kv::quote(&iso_now()),
        kv::quote(&relative),
    );
    if let Err(e) = fs::write(entry.join("recycled.toml"), manifest) {
        let _ = fs::remove_dir_all(&entry);
        return Err(StoreError::io("write", &entry.join("recycled.toml"), e));
    }
    // Asked again after each wait: it must still be the item that was to go, and nothing readable
    // of a protected section may get into the bin.
    let still_allowed = || crate::ops::still_there(&path, &node.info.id) && disposition_of(&path) == actual && !crate::protect::may_be_open_in(&path);
    if let Err(e) = crate::ops::rename_folder_while(&path, &item, still_allowed) {
        let _ = fs::remove_dir_all(&entry);
        return Err(StoreError::io("move", &path, e));
    }
    Ok(count)
}

/// Items in the notebook's bin, newest first.
pub fn list(notebook: &Path) -> Result<Vec<Recycled>> {
    let notebook = canonical(notebook)?;
    let dir = checked_bin(&notebook, false)?;
    let entries = match fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(StoreError::io("read", &dir, e)),
    };
    let mut result = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| StoreError::io("read", &dir, e))?.path();
        if !entry.is_dir() {
            continue;
        }
        let manifest = entry.join("recycled.toml");
        let text = match fs::read_to_string(&manifest) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(StoreError::io("read", &manifest, e)),
        };
        let fields = kv::parse(&text);
        let id = fields.get("id").cloned().unwrap_or_default();
        if id.len() != 20 || !id.bytes().all(|b| b.is_ascii_hexdigit()) || entry.file_name().and_then(|n| n.to_str()) != Some(id.as_str()) {
            continue;
        }
        let Some(node) = tree::load_tree(&entry.join("item")) else { continue };
        result.push(Recycled {
            id,
            title: fields.get("title").cloned().unwrap_or_else(|| node.info.title.clone()),
            deleted: fields.get("deleted").cloned().unwrap_or_default(),
            count: node.count(),
            kind: node.info.kind,
            original: fields.get("original").cloned().unwrap_or_default(),
        });
    }
    result.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(result)
}

/// Restore an item to its original location. It refuses to overwrite anything that has
/// since been created at that path. Returns where the item is. Once the item is back, a
/// failure to clean up the bin entry is logged and the restore still reports success: the
/// item is restored, and an error would only invite a second attempt that cannot work.
pub fn restore(notebook: &Path, id: &str) -> Result<PathBuf> {
    if id.len() != 20 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(StoreError::invalid("that recycle-bin id is not valid"));
    }
    let notebook = canonical(notebook)?;
    let entry = checked_bin(&notebook, false)?.join(id);
    let manifest = entry.join("recycled.toml");
    let text = fs::read_to_string(&manifest).map_err(|e| StoreError::io("read", &manifest, e))?;
    let fields = kv::parse(&text);
    if fields.get("id").map(String::as_str) != Some(id) {
        return Err(StoreError::invalid("that recycle-bin entry is invalid"));
    }
    let relative = fields.get("original").ok_or_else(|| StoreError::invalid("that recycle-bin entry has no original location"))?;
    let relative = Path::new(relative);
    if relative.components().any(|part| !matches!(part, Component::Normal(_))) {
        return Err(StoreError::invalid("that recycle-bin location is not valid"));
    }
    let destination = notebook.join(relative);
    if !destination.starts_with(&notebook) || fs::symlink_metadata(&destination).is_ok() {
        return Err(StoreError::invalid("the original location is occupied or outside the notebook"));
    }
    let Some(parent) = destination.parent() else {
        return Err(StoreError::invalid("the original section no longer exists"));
    };
    if !parent.is_dir() || !canonical(parent)?.starts_with(&notebook) {
        return Err(StoreError::invalid("the original section no longer exists"));
    }
    // Unlocking a section first clears out what is not in its sealed file, so a page put into a
    // locked one would be gone.
    crate::protect::refuse_if_locked(parent)?;
    let still_free = || {
        canonical(parent).is_ok_and(|p| p.starts_with(&notebook))
            && fs::symlink_metadata(&destination).is_err()
            && !crate::protect::is_locked_inside(parent)
    };
    crate::ops::rename_folder_while(&entry.join("item"), &destination, still_free).map_err(|e| StoreError::io("restore", &destination, e))?;
    if let Err(e) = crate::ops::remove_tree(&entry) {
        log::warn!("restored {} but could not clean up the recycle-bin entry {}: {e}", destination.display(), entry.display());
    }
    Ok(destination)
}

/// Permanently remove one recycled item.
pub fn purge(notebook: &Path, id: &str) -> Result<()> {
    if id.len() != 20 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(StoreError::invalid("that recycle-bin id is not valid"));
    }
    let notebook = canonical(notebook)?;
    let entry = checked_bin(&notebook, false)?.join(id);
    if !entry.join("recycled.toml").is_file() {
        return Err(StoreError::NotFound(format!("recycle-bin item {id}")));
    }
    crate::ops::remove_tree(&entry).map_err(|e| StoreError::io("purge", &entry, e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn a_section_part_way_through_its_lock_does_not_go_into_the_bin() {
        let temp = crate::testing::TempDir::new("recycle-half-locked");
        let settings = Settings::at(temp.path().join("settings.toml"));
        let notebook = crate::ops::create_notebook(temp.path(), "Notebook", None, &settings).expect("notebook");
        let group = crate::ops::create_node(&notebook, "Group", NodeKind::SectionGroup, None, &settings).expect("group");
        let section = crate::ops::create_node(&group, "Section", NodeKind::Section, None, &settings).expect("section");
        crate::ops::create_node(&section, "Private", NodeKind::Page, None, &settings).expect("page");
        crate::protect::protect(&section, "secret").expect("protected");
        let mark = section.join(crate::protect::OPEN_MARK);
        for half in ["opening", "sealed", "open"] {
            fs::write(&mark, half).expect("mark");
            for path in [&group, &section] {
                assert!(delete(&notebook, path).is_err(), "readable pages may be in it: {half}");
                assert!(path.is_dir() && list(&notebook).expect("bin").is_empty(), "left as it was");
            }
        }
        // The same when what holds it says that it is a notebook, or does not say what it is.
        let node = fs::read_to_string(group.join("_node.toml")).expect("group");
        for kind in ["kind = \"notebook\"", "note = \"none\""] {
            let changed: String = node.lines().map(|l| if l.starts_with("kind") { format!("{kind}\n") } else { format!("{l}\n") }).collect();
            assert_ne!(changed, node);
            fs::write(group.join("_node.toml"), changed).expect("group");
            assert!(delete(&notebook, &group).is_err(), "readable pages may be below {kind}");
        }
        fs::write(group.join("_node.toml"), &node).expect("group");
        // Or when it is further down, in a group in that one, or put in a page by hand.
        let inner = crate::ops::create_node(&group, "Inner", NodeKind::SectionGroup, None, &settings).expect("inner group");
        let page = crate::ops::create_node(&notebook, "Page", NodeKind::Page, None, &settings).expect("page");
        for (holder, item) in [(&inner, &group), (&page, &page)] {
            let below = holder.join("section");
            fs::rename(&section, &below).expect("section moved by hand");
            if item == &group {
                fs::write(group.join("_node.toml"), "title = \"Group\"\n").expect("group");
            }
            assert!(delete(&notebook, item).is_err(), "readable pages are below {}", item.display());
            fs::write(group.join("_node.toml"), &node).expect("group");
            fs::rename(&below, &section).expect("section moved back");
        }
        // Or in a group called Assets that lost its node file: only a page has attachments there.
        let assets = group.join("assets");
        fs::create_dir(&assets).expect("folder");
        fs::rename(&section, assets.join("section")).expect("section moved by hand");
        assert!(delete(&notebook, &group).is_err(), "readable pages are in the assets folder of a group");
        fs::rename(assets.join("section"), &section).expect("section moved back");
        fs::remove_dir(&assets).expect("folder away");
        // And when the section cannot say what it is.
        fs::rename(section.join("_node.toml"), temp.path().join("aside")).expect("node file away");
        assert!(delete(&notebook, &group).is_err(), "it may be a protected one");
        fs::rename(temp.path().join("aside"), section.join("_node.toml")).expect("node file back");
        fs::remove_file(&mark).expect("locked");
        delete(&notebook, &group).expect("a locked section goes to the bin");
        assert_eq!(list(&notebook).expect("bin").len(), 1);
    }

    #[test]
    fn a_page_is_not_restored_into_a_locked_section() {
        let temp = crate::testing::TempDir::new("recycle-into-locked");
        let settings = Settings::at(temp.path().join("settings.toml"));
        let notebook = crate::ops::create_notebook(temp.path(), "Notebook", None, &settings).expect("notebook");
        let section = crate::ops::create_node(&notebook, "Section", NodeKind::Section, None, &settings).expect("section");
        let page = crate::ops::create_node(&section, "Page", NodeKind::Page, None, &settings).expect("page");
        delete(&notebook, &page).expect("recycle");
        let id = list(&notebook).expect("bin")[0].id.clone();
        crate::protect::protect(&section, "secret").expect("protected");
        assert_eq!(crate::protect::state(&section), Some(crate::protect::State::Locked));
        // Unlocking clears what is not sealed out of the section first: the page would be gone.
        assert!(restore(&notebook, &id).is_err());
        assert!(!page.exists());
        assert_eq!(list(&notebook).expect("bin").len(), 1, "it is still in the bin");
        let _key = crate::protect::unlock(&section, "secret").expect("unlocked");
        restore(&notebook, &id).expect("restored once the section is unlocked");
        assert!(page.is_dir());
    }

    #[test]
    fn a_mark_left_in_a_section_with_no_password_does_not_keep_it_from_the_bin() {
        let temp = crate::testing::TempDir::new("recycle-stray-mark");
        let settings = Settings::at(temp.path().join("settings.toml"));
        let notebook = crate::ops::create_notebook(temp.path(), "Notebook", None, &settings).expect("notebook");
        let section = crate::ops::create_node(&notebook, "Section", NodeKind::Section, None, &settings).expect("section");
        fs::write(section.join(crate::protect::OPEN_MARK), "open").expect("mark");
        delete(&notebook, &section).expect("nothing in it is protected");
        assert_eq!(list(&notebook).expect("bin").len(), 1);
    }

    #[test]
    fn a_recycled_page_can_be_restored_and_purged() {
        let temp = crate::testing::TempDir::new("recycle-bin");
        let settings = Settings::at(temp.path().join("settings.toml"));
        let notebook = crate::ops::create_notebook(temp.path(), "Notebook", None, &settings).expect("notebook");
        let section = crate::ops::create_node(&notebook, "Section", NodeKind::Section, None, &settings).expect("section");
        let page = crate::ops::create_node(&section, "Page", NodeKind::Page, None, &settings).expect("page");

        assert_eq!(delete(&notebook, &page).expect("recycle"), 1);
        let items = list(&notebook).expect("list");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Page");
        assert!(!page.exists());
        restore(&notebook, &items[0].id).expect("restore");
        assert!(page.is_dir());
        let items = list(&notebook).expect("empty bin");
        assert!(items.is_empty());
        let bin = notebook.join(".notecraft").join("recycle-bin");
        assert_eq!(fs::read_dir(&bin).expect("bin folder").count(), 0, "the bin entry folder is cleaned up");

        delete(&notebook, &page).expect("recycle again");
        let id = list(&notebook).expect("list")[0].id.clone();
        purge(&notebook, &id).expect("purge");
        assert!(list(&notebook).expect("empty bin").is_empty());
    }

    #[test]
    fn recycle_restore_refuses_to_overwrite_the_original_location() {
        let temp = crate::testing::TempDir::new("recycle-collision");
        let settings = Settings::at(temp.path().join("settings.toml"));
        let notebook = crate::ops::create_notebook(temp.path(), "Notebook", None, &settings).expect("notebook");
        let section = crate::ops::create_node(&notebook, "Section", NodeKind::Section, None, &settings).expect("section");
        let page = crate::ops::create_node(&section, "Page", NodeKind::Page, None, &settings).expect("page");
        delete(&notebook, &page).expect("recycle");
        let id = list(&notebook).expect("list")[0].id.clone();
        crate::ops::create_node(&section, "Page", NodeKind::Page, None, &settings).expect("replacement");
        assert!(restore(&notebook, &id).is_err());
        assert_eq!(list(&notebook).expect("still in bin").len(), 1);
    }
}
