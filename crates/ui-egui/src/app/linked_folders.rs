//! Folders other apps share, in the window (issue #862).
//!
//! File > Open > "Link a folder" opens Android's folder picker. The folder picked is copied into
//! the notebooks folder and opened once its first sync is done; File > Open then shows how each
//! link stands, with Open, Sync now and Unlink. Every link syncs when the window starts and every
//! few minutes after, one at a time, on a worker thread (`crate::linked`). A page the sync brings
//! in while it is open is noticed the way any change on disk is: an unsaved page goes into the
//! window's page conflict, so neither version is lost.
//!
//! Only Android can link a folder today; elsewhere the provider's own app keeps a folder on the
//! computer, which File > Open > Cloud storage finds (issue #730).

use super::NoteCraftApp;
use egui::Context;
use notecraft_store::mirror::Remote;
use std::time::Instant;

/// The shared folder a link names, reached on this platform.
fn remote_for(address: &str) -> Option<Box<dyn Remote + Send>> {
    #[cfg(target_os = "android")]
    {
        crate::shared_folder::SharedFolder::new(address).map(|folder| Box::new(folder) as Box<dyn Remote + Send>)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = address;
        None
    }
}

impl NoteCraftApp {
    /// File > Open > Link a folder.
    pub(super) fn link_folder(&mut self) {
        #[cfg(target_os = "android")]
        if crate::java::pick_shared_folder() {
            self.picking_folder = true;
            return;
        }
        self.say(crate::tl_id!("ui.linked_no_picker"));
    }

    /// The picker's answer: a folder to link, or nothing.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    fn folder_picked(&mut self, answer: &str, ctx: &Context) {
        match answer {
            "" => {}
            "!" => self.say(crate::tl_id!("ui.linked_no_picker")),
            address => {
                #[cfg(target_os = "android")]
                let name = crate::java::shared_folder_name(address);
                #[cfg(not(target_os = "android"))]
                let name: Option<String> = None;
                let name = name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| crate::tl_id!("ui.linked_default_name").to_string());
                let root = self.session.root().to_path_buf();
                match self.linked.add(&name, address, &root) {
                    Ok(id) => {
                        self.open_after_sync = Some(id.clone());
                        self.sync_linked(&id, ctx);
                    }
                    Err(error) => {
                        self.status = crate::i18n::format_message_id("ui.linked_sync_failed", &[("reason", &error.to_string())]);
                        self.status_is_error = true;
                    }
                }
            }
        }
    }

    /// Starts a sync of one link; it waits its turn when another is running.
    pub(super) fn sync_linked(&mut self, id: &str, ctx: &Context) {
        let Some(link) = self.linked.get(id) else { return };
        let Some(remote) = remote_for(&link.address) else {
            self.say(crate::tl_id!("ui.linked_no_picker"));
            return;
        };
        let ctx = ctx.clone();
        self.linked.start(id, remote, move || ctx.request_repaint());
    }

    /// Opens the copy of a linked folder: the notebook it is, or the notebooks in it.
    pub(super) fn open_linked(&mut self, id: &str) {
        if let Some(here) = self.linked.get(id).map(|l| l.here.clone()) {
            self.open_notebooks_from_folder(here);
        }
    }

    /// Unlinks a folder and gives its access back. Nothing is deleted on either side.
    pub(super) fn unlink_folder(&mut self, id: &str) {
        match self.linked.forget(id) {
            Ok(Some(link)) => {
                #[cfg(target_os = "android")]
                crate::java::forget_shared_folder(&link.address);
                if self.open_after_sync.as_deref() == Some(id) {
                    self.open_after_sync = None;
                }
                self.say(crate::i18n::format_message_id("ui.linked_unlinked", &[("name", &link.name)]));
            }
            Ok(None) => {}
            Err(error) => {
                self.status = error.to_string();
                self.status_is_error = true;
            }
        }
    }

    /// Each frame: the picker's answer, a finished sync, the next one waiting, and the round of
    /// syncs at start and every few minutes after.
    pub(super) fn poll_linked(&mut self, ctx: &Context) {
        #[cfg(target_os = "android")]
        if self.picking_folder {
            match crate::java::take_picked_folder() {
                Some(answer) => {
                    self.picking_folder = false;
                    self.folder_picked(&answer, ctx);
                }
                None => ctx.request_repaint_after(std::time::Duration::from_millis(300)),
            }
        }
        if let Some(done) = self.linked.poll() {
            if done.changed_here {
                self.session.refresh();
            }
            let failed = self.linked.get(&done.id).and_then(|l| l.last.as_ref()).is_some_and(|l| l.error.is_some());
            self.status = done.status;
            self.status_is_error = failed;
            if self.open_after_sync.as_deref() == Some(done.id.as_str()) {
                self.open_after_sync = None;
                if !failed {
                    self.open_notebooks_from_folder(done.here);
                }
            }
        }
        if let Some(id) = self.linked.next_waiting() {
            self.sync_linked(&id, ctx);
        }
        if self.linked.round_due(Instant::now()) {
            let ids: Vec<String> = self.linked.links().iter().map(|l| l.id.clone()).collect();
            for id in ids {
                self.sync_linked(&id, ctx);
            }
        }
        if !self.linked.links().is_empty() {
            ctx.request_repaint_after(crate::linked::EVERY);
        }
    }
}
