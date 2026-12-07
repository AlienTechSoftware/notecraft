//! Pictures > From Online and From Camera in the window (issue #307): the picture is fetched or
//! taken on a thread of its own, and goes in the page the menu was used on when it arrives, the
//! same way a picture chosen from a file does.
//!
//! The fetching and the camera are in [`crate::picturesource`].

use super::{Dialog, FileChoice, NoteCraftApp};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// Where the picture comes from.
pub(super) enum Source {
    /// A web address, already checked.
    Online(String),
    Camera,
}

/// A picture on its way into a page.
pub(super) struct PictureJob {
    page: PathBuf,
    answer: Receiver<Result<PathBuf, String>>,
}

impl NoteCraftApp {
    /// The open page, when a picture can go in it; otherwise says why not.
    fn picture_page(&mut self) -> Option<PathBuf> {
        let Some(ed) = self.editor.as_ref() else {
            self.say(crate::tl_id!("ui.open_a_page_first"));
            return None;
        };
        if !ed.writable {
            self.say(crate::tl_id!("ui.page_is_read_only"));
            return None;
        }
        Some(ed.dir.clone())
    }

    /// Pictures > From Online: asks for the address.
    pub(super) fn open_online_picture(&mut self) {
        if let Some(page) = self.picture_page() {
            self.dialog = Some(Dialog::OnlinePicture { page, address: String::new(), first: true });
        }
    }

    /// Pictures > From Camera: takes one still.
    pub(super) fn picture_from_camera(&mut self) {
        if let Some(page) = self.picture_page() {
            self.start_picture_job(page, Source::Camera);
        }
    }

    pub(super) fn start_picture_job(&mut self, page: PathBuf, source: Source) {
        if self.picture_job.is_some() {
            self.say(crate::tl_id!("ui.picture_on_its_way"));
            return;
        }
        let (send, answer) = mpsc::channel();
        self.say(match source {
            Source::Online(_) => crate::tl_id!("ui.online_picture_fetching"),
            Source::Camera => crate::tl_id!("ui.camera_picture_taking"),
        });
        std::thread::spawn(move || {
            let result = match source {
                Source::Online(address) => crate::picturesource::fetch(&address),
                Source::Camera => crate::picturesource::snap(),
            };
            let _ = send.send(result);
        });
        self.picture_job = Some(PictureJob { page, answer });
    }

    /// Puts the picture in once it has arrived.
    pub(super) fn poll_picture_job(&mut self, ctx: &egui::Context) {
        let Some(job) = self.picture_job.as_ref() else { return };
        let result = match job.answer.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(150));
                return;
            }
            Err(TryRecvError::Disconnected) => Err(crate::tl_id!("ui.picture_not_inserted").to_string()),
        };
        let Some(job) = self.picture_job.take() else { return };
        match result {
            Ok(file) => {
                self.add_file(&job.page, &file, FileChoice::Copy);
                if let Some(dir) = file.parent() {
                    let _ = std::fs::remove_dir_all(dir);
                }
            }
            Err(why) => self.alert("picture-source", crate::tl_id!("ui.pictures"), &why),
        }
    }
}
