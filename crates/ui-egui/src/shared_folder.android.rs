//! A folder another app shares through Android's folder picker (issue #862): the [`Remote`] that
//! `notecraft_store::mirror::sync` keeps the copy on the device in step with.
//!
//! The folder is a tree of documents, each named by an id the providing app chooses, so paths are
//! turned into ids as they are listed: a sync lists every folder before it reads or writes in it.
//! The calls go through `java.android.rs` from the sync's own thread.

use crate::java;
use jni::objects::JClass;
use jni::refs::Global;
use notecraft_store::mirror::{Remote, RemoteEntry};
use std::collections::HashMap;
use std::io;

/// One shared folder, by its tree address.
pub struct SharedFolder {
    class: Global<JClass<'static>>,
    tree: String,
    /// Every path listed so far and the id of its document; `""` is the tree itself.
    ids: HashMap<String, String>,
}

impl SharedFolder {
    /// Made on the app's thread, which can find the activity's class. `None` when the activity
    /// is not there.
    pub fn new(tree: &str) -> Option<SharedFolder> {
        let class = java::activity_class()?;
        Some(SharedFolder { class, tree: tree.to_string(), ids: HashMap::from([(String::new(), String::new())]) })
    }

    fn id(&self, path: &str) -> io::Result<String> {
        self.ids.get(path).cloned().ok_or_else(|| io::Error::other(format!("{path} was not listed in the shared folder")))
    }

    fn split(path: &str) -> (&str, &str) {
        path.rsplit_once('/').unwrap_or(("", path))
    }

    /// Makes `path` in its folder and remembers its id.
    fn create(&mut self, path: &str, folder: bool) -> io::Result<String> {
        let (dir, name) = SharedFolder::split(path);
        let parent = self.id(dir)?;
        let id = java::create_shared_item(&self.class, &self.tree, &parent, name, folder)
            .ok_or_else(|| io::Error::other("the shared folder did not make it under this name"))?;
        self.ids.insert(path.to_string(), id.clone());
        Ok(id)
    }
}

impl Remote for SharedFolder {
    fn list(&mut self, dir: &str) -> io::Result<Vec<RemoteEntry>> {
        if dir.is_empty() && !java::can_use_shared_folder(&self.class, &self.tree) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "NoteCraft no longer has access to the shared folder"));
        }
        let id = self.id(dir)?;
        let listing =
            java::list_shared_folder(&self.class, &self.tree, &id).ok_or_else(|| io::Error::other("the shared folder could not be listed"))?;
        let mut out = Vec::new();
        for line in listing.lines() {
            let mut parts = line.split('\t');
            let (Some(id), Some(name), Some(folder), Some(stamp)) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
                continue;
            };
            let path = if dir.is_empty() { name.to_string() } else { format!("{dir}/{name}") };
            self.ids.insert(path, id.to_string());
            out.push(RemoteEntry { name: name.to_string(), folder: folder == "1", stamp: stamp.to_string() });
        }
        Ok(out)
    }

    fn read(&mut self, path: &str) -> io::Result<Vec<u8>> {
        let id = self.id(path)?;
        java::read_shared_file(&self.class, &self.tree, &id).ok_or_else(|| io::Error::other("the shared folder did not give the file"))
    }

    fn write(&mut self, path: &str, bytes: &[u8]) -> io::Result<String> {
        let id = match self.ids.get(path) {
            Some(id) => id.clone(),
            None => self.create(path, false)?,
        };
        java::write_shared_file(&self.class, &self.tree, &id, bytes).ok_or_else(|| io::Error::other("the shared folder did not take the file"))
    }

    fn make_folder(&mut self, path: &str) -> io::Result<()> {
        self.create(path, true).map(|_| ())
    }

    fn remove(&mut self, path: &str, _folder: bool) -> io::Result<()> {
        let id = self.id(path)?;
        if java::delete_shared_item(&self.class, &self.tree, &id) {
            self.ids.remove(path);
            Ok(())
        } else {
            Err(io::Error::other("the shared folder did not remove it"))
        }
    }
}
