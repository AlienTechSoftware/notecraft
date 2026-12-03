//! Insert > Screen Clipping in the window (issue #172): the window steps aside, the capture tool
//! runs, and the picture goes in the page where the caret was when Screen Clipping was pressed.
//!
//! The capture itself is in [`crate::screenclip`]. Here the window is hidden while the person
//! picks an area, and comes back when the picture is in, when the tool ends without one, when two
//! minutes pass, or when the person brings the window back, which cancels the clipping. The
//! insert is one step that Undo takes back, and the picture is a file beside the page like any
//! other, so it can be resized and moved.

use super::NoteCraftApp;
use crate::screenclip::{self, Capture, Outcome, Tool};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// How long the window is given to get out of the way before the tool starts.
const STEP_ASIDE: Duration = Duration::from_millis(400);
/// How often the clipboard is looked at for a new picture.
const LOOK_EVERY: Duration = Duration::from_millis(300);

/// A screen clipping in progress.
pub(super) struct ScreenClip {
    tool: Tool,
    capture: Option<Capture>,
    /// The page the picture goes in, and the paragraph it goes after.
    page: PathBuf,
    at: usize,
    /// When the tool may start, once the window has stepped aside.
    begin: Instant,
    started: Instant,
    /// The picture on the clipboard before, which is not the clipping.
    before: Option<[u8; 32]>,
    before_generation: Option<u64>,
    /// Waiting for the tool's picture on the clipboard, and when it was last looked at.
    watching: Option<Instant>,
    /// Whether the window was hidden for the clipping: `None` until the first frame decides.
    hidden: Option<bool>,
    /// The window, to bring back when the clipping ends.
    ctx: Option<egui::Context>,
}

impl NoteCraftApp {
    /// Insert > Screen Clipping: hides the window and starts the capture tool.
    pub fn start_screen_clip(&mut self) {
        if self.screen_clip.is_some() {
            return;
        }
        let Some(ed) = self.editor.as_ref() else {
            self.say(crate::tl_id!("ui.open_a_page_first"));
            return;
        };
        if !ed.writable {
            self.say(crate::tl_id!("ui.page_is_read_only"));
            return;
        }
        let (page, at) = (ed.dir.clone(), ed.caret.as_ref().map_or(ed.blocks.len(), |c| c.block + 1));
        let chosen = self.session.settings.get(screenclip::SETTING);
        let tool = match screenclip::tool(chosen.as_deref()) {
            Ok(tool) => tool,
            Err(why) => {
                self.open_screen_clip_tool(Some(why));
                return;
            }
        };
        let before = if !tool.saves_a_file() && self.clipboard.has_picture() {
            self.clipboard.picture().map(|p| screenclip::fingerprint(&p.png))
        } else {
            None
        };
        // Read the change counter after the original picture, so delayed rendering
        // of that picture does not look like a new capture.
        let before_generation = if tool.saves_a_file() { None } else { self.clipboard.generation() };
        let now = Instant::now();
        self.screen_clip = Some(ScreenClip {
            tool,
            capture: None,
            page,
            at,
            begin: now,
            started: now,
            before,
            before_generation,
            watching: None,
            hidden: None,
            ctx: None,
        });
        self.say(crate::tl_id!("ui.screen_clip_pick_an_area"));
    }

    /// Stops a screen clipping; the page is left as it was.
    pub fn cancel_screen_clip(&mut self) {
        if self.screen_clip.is_some() {
            self.end_screen_clip();
            self.say(crate::tl_id!("ui.screen_clip_cancelled"));
        }
    }

    /// Whether a screen clipping is in progress.
    pub fn screen_clipping(&self) -> bool {
        self.screen_clip.is_some()
    }

    fn end_screen_clip(&mut self) {
        if let Some(job) = self.screen_clip.take() {
            if let Some(capture) = &job.capture {
                capture.cancel();
            }
            if let (Some(true), Some(ctx)) = (job.hidden, &job.ctx) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                ctx.request_repaint();
            }
        }
    }

    /// Moves a screen clipping on: starts the tool, reads what it did, and looks at the clipboard.
    /// Called every frame, and while the window is hidden.
    pub(super) fn poll_screen_clip(&mut self, ctx: &egui::Context) {
        let Some(job) = self.screen_clip.as_mut() else { return };
        let now = Instant::now();
        if job.hidden.is_none() {
            // A window that cannot say whether it is minimised (a test harness, some Linux desktops)
            // is left where it is: it could not be told apart from the person bringing it back.
            let hide = ctx.input(|i| i.viewport().minimized).is_some();
            if hide {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                job.begin = now + STEP_ASIDE;
            }
            job.hidden = Some(hide);
            job.ctx = Some(ctx.clone());
        }
        if job.hidden == Some(true) {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        // The person brought the window back before there was a picture: they changed their mind.
        if job.hidden == Some(true) && now > job.begin + STEP_ASIDE && ctx.input(|i| i.viewport().minimized) == Some(false) {
            self.cancel_screen_clip();
            return;
        }
        if now.duration_since(job.started) > screenclip::TIMEOUT {
            self.end_screen_clip();
            self.complain(crate::tl_id!("ui.screen_clip_timed_out"));
            return;
        }
        if job.capture.is_none() && job.watching.is_none() && now >= job.begin {
            job.capture = Some(Capture::start(&job.tool, &screenclip::scratch_folder()));
        }
        if let Some(outcome) = job.capture.as_ref().and_then(Capture::poll) {
            job.capture = None;
            match outcome {
                Outcome::Picture { png, width, height } => return self.finish_screen_clip(png, width, height),
                Outcome::OnTheClipboard => job.watching = Some(now - LOOK_EVERY),
                Outcome::Nothing => {
                    self.end_screen_clip();
                    self.say(crate::tl_id!("ui.screen_clip_nothing"));
                    return;
                }
                Outcome::Failed(why) => {
                    self.end_screen_clip();
                    self.open_screen_clip_tool(Some(why));
                    return;
                }
            }
        }
        let Some(job) = self.screen_clip.as_mut() else { return };
        if !job.watching.is_some_and(|looked| now.duration_since(looked) >= LOOK_EVERY) {
            return;
        }
        job.watching = Some(now);
        let (before, before_generation) = (job.before, job.before_generation);
        if !self.clipboard.has_picture() {
            return;
        }
        let Some(picture) = self.clipboard.picture() else { return };
        let changed = match (before_generation, self.clipboard.generation()) {
            (Some(before), Some(now)) => now != before,
            _ => Some(screenclip::fingerprint(&picture.png)) != before,
        };
        if changed {
            self.finish_screen_clip(picture.png, picture.width, picture.height);
        }
    }

    /// Puts the clipping in the page it was taken for, after the paragraph the caret was in.
    fn finish_screen_clip(&mut self, png: Vec<u8>, width: u32, height: u32) {
        let Some(job) = self.screen_clip.as_ref() else { return };
        let (page, at) = (job.page.clone(), job.at);
        self.end_screen_clip();
        let Some(ed) = self.editor.as_ref().filter(|ed| ed.dir == page) else {
            self.complain(crate::tl_id!("ui.screen_clip_page_changed"));
            return;
        };
        if !ed.writable {
            self.say(crate::tl_id!("ui.page_is_read_only"));
            return;
        }
        let stamp: String = notecraft_model::time::iso_now().chars().filter(char::is_ascii_alphanumeric).collect();
        let link = match notecraft_store::assets::attach_bytes(&page, &format!("screen-clipping-{stamp}.png"), &png) {
            Ok(link) => link,
            Err(e) => {
                self.complain(&crate::i18n::format_message_id("ui.cannot_save_the_pasted_picture_error", &[("error", &e.to_string())]));
                return;
            }
        };
        self.read_pictures(&page);
        let Some(ed) = self.editor.as_mut() else { return };
        Self::remember_step(ed);
        let at = at.min(ed.blocks.len());
        ed.blocks.insert(
            at,
            notecraft_formats::markdown::Block::Image {
                alt: crate::tl_id!("ui.screen_clip_alt").to_string(),
                src: link,
                width: None,
                height: None,
                emoji: Vec::new(),
            },
        );
        let marks = ed.blocks_inserted(at, 1);
        ed.rebuild_body();
        Self::mark_dirty_from_blocks(ed);
        ed.attachments = notecraft_store::assets::list(&page);
        Self::remember_edit(ed);
        self.save_block_marks(marks);
        self.say(crate::i18n::format_message_id("ui.screen_clip_inserted", &[("width", &width.to_string()), ("height", &height.to_string())]));
    }

    /// Opens the Screen Clipping capture command, saying first what went wrong, if anything did.
    pub fn open_screen_clip_tool(&mut self, problem: Option<String>) {
        let command = self.session.settings.get(screenclip::SETTING).unwrap_or_default();
        self.dialog = Some(super::Dialog::ScreenClipTool { command, problem, first: true });
    }

    /// The line along the bottom while a clipping is in progress and the window is in view.
    pub(super) fn screen_clip_bar(&mut self, ui: &mut egui::Ui) {
        let Some(job) = self.screen_clip.as_ref() else { return };
        let watching = job.watching.is_some();
        let mut cancel = false;
        egui::Panel::bottom("screen-clip").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(if watching { crate::tl_id!("ui.screen_clip_waiting_for_clipboard") } else { crate::tl_id!("ui.screen_clip_pick_an_area") });
                if ui.button(crate::tl_id!("ui.cancel")).clicked() {
                    cancel = true;
                }
            });
        });
        if cancel {
            self.cancel_screen_clip();
        }
    }

    /// The screen clipping for `ui.inspect`.
    pub(super) fn screen_clip_state(&self) -> Value {
        match &self.screen_clip {
            None => json!({ "active": false }),
            Some(job) => json!({
                "active": true,
                "tool": job.tool.line(),
                "running": job.capture.is_some(),
                "watchingClipboard": job.watching.is_some(),
                "hidden": job.hidden == Some(true),
            }),
        }
    }
}
