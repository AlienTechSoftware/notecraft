//! Window requests, independent views, and recovery of concurrent page edits.

use super::*;

/// A change made elsewhere to the page that is open here: the page as both last knew it, and as
/// it is now on disk.
struct OutsideEdit {
    format: notecraft_model::PageFormat,
    base: Vec<String>,
    theirs: Vec<notecraft_formats::Block>,
    their_keys: Vec<String>,
    /// Every numbered list counts from one, so a number says only where its line stands.
    counted: bool,
}

impl OutsideEdit {
    fn new(format: notecraft_model::PageFormat, base: &[notecraft_formats::Block], theirs: Vec<notecraft_formats::Block>) -> Self {
        let counted = [base, theirs.as_slice()].into_iter().all(|blocks| {
            let mut again = blocks.to_vec();
            pageedit::renumber(&mut again);
            again == blocks
        });
        Self { format, base: Self::keys(format, base, counted), their_keys: Self::keys(format, &theirs, counted), theirs, counted }
    }

    /// Blocks are the same when they are written the same. The editor's own blocks can hold
    /// words in other spans than the ones read back from the file.
    fn keys(format: notecraft_model::PageFormat, blocks: &[notecraft_formats::Block], counted: bool) -> Vec<String> {
        let key = |block: &notecraft_formats::Block| {
            let mut block = block.clone();
            let mut level = 0;
            if let notecraft_formats::Block::Item { depth, number, .. } = &mut block {
                // HTML says how deep an item is by the lists around it, which one block does not have.
                level = *depth;
                if counted {
                    *number = 1;
                }
            }
            format!("{level} {}", notecraft_formats::boxes::write(format, std::slice::from_ref(&block), None))
        };
        blocks.iter().map(key).collect()
    }

    /// `ours` with the change in it, and the caret where it was in the words.
    fn merged_with(
        &self,
        ours: &[notecraft_formats::Block],
        caret: Option<&pageedit::Caret>,
    ) -> Option<(Vec<notecraft_formats::Block>, Option<pageedit::Caret>)> {
        use notecraft_formats::merge::Side;
        let picks = notecraft_formats::merge::merge(&self.base, &Self::keys(self.format, ours, self.counted), &self.their_keys)?;
        let mut blocks: Vec<_> = picks
            .iter()
            .map(|pick| match pick.from {
                Side::Ours(at) => ours[at].clone(),
                Side::Theirs(at) => self.theirs[at].clone(),
            })
            .collect();
        if self.counted {
            pageedit::renumber(&mut blocks);
        }
        let caret = caret.and_then(|caret| {
            let at = picks.iter().position(|pick| pick.ours == Some(caret.block))?;
            let mut caret = caret.clone();
            caret.block = at;
            if matches!(picks[at].from, Side::Theirs(_)) {
                // Only the caret was in this line, and its words changed.
                if caret.cell.is_some() || !pageedit::is_writable(&blocks[at]) {
                    return None;
                }
                caret.text = pageedit::caret_text(&blocks[at]);
                caret.inline = None;
                let count = caret.text.chars().count();
                caret.selection = (caret.selection.0.min(count), caret.selection.1.min(count));
                caret.place = caret.place.map(|place| place.min(count));
            }
            Some(caret)
        });
        Some((blocks, caret))
    }
}

impl NoteCraftApp {
    /// Native viewports share one egui context; each view must restore its own widget theme.
    pub(crate) fn prepare_native_view(&mut self) {
        self.applied_theme = None;
        self.native_hosted = true;
    }

    pub(crate) fn take_native_close(&self) -> bool {
        self.native_close.replace(false)
    }

    pub(crate) fn request_window_close(&self, ctx: &Context) {
        if self.native_hosted {
            self.native_close.set(true);
            ctx.request_repaint();
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Requests are consumed by the native host, which owns window lifetime.
    pub(crate) fn control_enabled(&self) -> bool {
        self.control.is_some()
    }

    pub(crate) fn start_window_control(&mut self, ctx: Context) -> Result<(), String> {
        let key_dir = self.session.settings.path().parent().ok_or(crate::tl_id!("ui.window_control_no_settings_folder"))?;
        let (server, receiver) = crate::control::start(0, key_dir, ctx)?;
        self.control_server = Some(server);
        self.control = Some(receiver);
        Ok(())
    }

    pub(crate) fn has_window_requests(&self) -> bool {
        !self.window_requests.is_empty()
    }

    pub fn take_window_requests(&mut self) -> Vec<crate::windows::Request> {
        std::mem::take(&mut self.window_requests)
    }

    pub fn current_page(&self) -> Option<&Path> {
        self.editor.as_ref().map(|ed| ed.dir.as_path())
    }
    pub fn has_page_conflict(&self) -> bool {
        self.page_conflict
    }

    pub(super) fn request_window(&mut self, quick: bool) {
        self.request_window_with(quick, false);
    }

    /// Another window on the open page; `docked` asks it to dock itself to the side of the
    /// screen as it opens, leaving this one where it is (View > New Docked Window, issue #554).
    pub(super) fn request_window_with(&mut self, quick: bool, docked: bool) {
        if cfg!(any(target_arch = "wasm32", target_os = "android", target_os = "ios")) {
            self.say(crate::tl_id!("ui.window_native_only"));
            return;
        }
        self.save_now();
        if self.is_dirty() || self.page_conflict {
            return;
        }
        let p = self.current_page().map(|p| params(&[("path", &path_str(p))])).unwrap_or_default();
        let id = if quick { "window.quick-note" } else { "window.new" };
        match self.session.run(id, &if quick { Params::new() } else { p }) {
            Ok(Output::Path(path)) => self.window_requests.push(crate::windows::Request { path, quick, docked }),
            Ok(_) => {}
            Err(e) => self.fail(&e),
        }
    }

    /// Build another independent view using the same notebook and settings boundaries.
    pub fn child_window(&self, request: &crate::windows::Request) -> Result<Self, String> {
        let session = Session::new(self.session.root(), self.session.settings.clone()).map_err(|e| e.to_string())?;
        let mut child = Self::new(session);
        child.secondary_window = true;
        child.restored = true;
        child.frameless = self.frameless;
        child.ui_scale_pending = false;
        if request.quick {
            child.full_page = true;
            child.ribbon_collapsed = true;
        }
        child.dock_when_shown = request.docked.then_some(0);
        if notecraft_store::tree::page_file(&request.path).is_some() {
            child.open_path(&path_str(&request.path));
            if child.status_is_error {
                return Err(child.status.clone());
            }
        }
        Ok(child)
    }

    /// Finish the title after the body, since a matching first heading is also renamed.
    pub(super) fn save_pending_title(&mut self) {
        let Some((dir, title, body, id)) = self
            .editor
            .as_ref()
            .filter(|ed| ed.title_buf.trim() != if ed.titled { ed.title.as_str() } else { "" })
            .map(|ed| (ed.dir.clone(), ed.title_buf.trim().to_string(), ed.saved_body.clone(), ed.page_id.clone()))
        else {
            return;
        };
        match self.session.run_with_page(
            "node.title",
            &params(&[("path", &path_str(&dir)), ("title", &title)]),
            &dir,
            Expected { body: &body, id: Some(id.as_deref().unwrap_or_default()) },
        ) {
            Ok((_, snapshot)) => {
                if let Some(ed) = &mut self.editor {
                    ed.titled = !title.is_empty();
                    ed.title = if title.is_empty() { notecraft_store::tree::UNTITLED_PAGE.to_string() } else { title };
                    if let Some(page) = &snapshot {
                        // A title-only write leaves the live blocks and caret intact. Reading
                        // the saved body back can discard the empty line the user just clicked.
                        if page.body != ed.saved_body {
                            ed.body = page.body.clone();
                            // The lines with nothing on them go, and the numbers after them follow.
                            (ed.columns, ed.justified) = ed.as_read_back(&ed.columns, &ed.justified);
                            ed.blocks = notecraft_formats::boxes::read(ed.format, &ed.body).0;
                            if let Some(caret) = &mut ed.caret
                                && caret.cell.is_none()
                                && let Some(block) = ed.blocks.get(caret.block)
                            {
                                caret.text = pageedit::caret_text(block);
                                caret.inline = None;
                            }
                        }
                        ed.saved_body = page.body.clone();
                    }
                }
                self.page_revision = snapshot.and_then(|s| s.revision);
                // The watcher does not tell of this window's own writes.
                self.search_feed.note(std::slice::from_ref(&dir));
            }
            Err(e) => self.fail(&e),
        }
    }

    /// Detect another view's writes before dispatching any input to this view.
    pub fn check_page_changes(&mut self) {
        if cfg!(any(target_arch = "wasm32", target_os = "ios")) {
            return;
        }
        // This window's own writes under way are not another's: looked at once they are done,
        // and external reloads wait until any in-progress stroke finishes.
        if self.page_conflict
            || self.saver.busy()
            || self.ink_saving.is_some()
            || self.page_revision.is_none()
            || self.pad.as_ref().is_some_and(crate::inkpad::Pad::stroke_in_progress)
        {
            return;
        }
        if self.pad.as_ref().is_some_and(|pad| pad.dirty && !pad.matches_disk()) {
            self.page_conflict = true;
            return;
        }
        let Some(ed) = &self.editor else {
            return;
        };
        let dir = ed.dir.clone();
        let revision = crate::windows::Revision::read(&dir);
        let as_read = revision.as_ref().is_ok_and(|now| self.page_revision.as_ref() == Some(now));
        if as_read && !(std::mem::take(&mut self.page_touched) && Self::other_words_on_disk(ed)) {
            return;
        }
        let unavailable = match &revision {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
            Err(_) => {
                self.page_conflict = true;
                return;
            }
            Ok(_) => !Self::editor_matches_location(ed),
        };
        if unavailable {
            if self.is_dirty() {
                self.page_conflict = true;
                return;
            }
            if let Some(moved) = self.live_page_location() {
                self.nav.relocate(&dir, &moved);
                self.expand_to(&moved);
                self.reload_clean_view(&moved);
            } else {
                // A clean view has no edits to recover. A deleted page must not trap
                // its window in a dialog that requires a file that no longer exists.
                self.selected = notebook_for(&dir);
                self.editor = None;
                self.pad = None;
                self.page_revision = None;
                self.forget_spelling();
            }
            return;
        }
        if let Ok(now) = revision
            && !as_read
            && self.page_revision.as_ref().is_some_and(|old| old.same_page(&now))
            && self.pad.as_ref().is_some_and(crate::inkpad::Pad::matches_disk)
        {
            // This view just saved its ink, including Undo/Redo before a body save.
            self.page_revision = Some(now);
            return;
        }
        if self.is_dirty() {
            if self.merge_outside_edit() {
                self.search_feed.note(std::slice::from_ref(&dir));
                self.tree_changes.note(std::slice::from_ref(&dir));
            } else {
                self.page_conflict = true;
            }
        } else {
            // Once this view has the new revision, the watcher takes the change for its own.
            self.search_feed.note(std::slice::from_ref(&dir));
            self.tree_changes.note(std::slice::from_ref(&dir));
            self.reload_clean_view(&dir);
        }
    }

    /// Takes a change made elsewhere into the page being written in, when the two changed
    /// different blocks. What was typed here stays unsaved, the caret stays in its block and Undo
    /// still takes back only what was written here. Returns false, with nothing changed, when it
    /// cannot tell what the page should be: the same block changed twice, or anything but the
    /// words changed. The person is then asked, as before.
    fn merge_outside_edit(&mut self) -> bool {
        let Some(ed) = self.editor.as_ref() else { return false };
        // Only the words of a page in one column are merged. A drawing, a title being typed, boxes
        // and what is kept by a block's number (table widths, justified lines) are not yet.
        let title = if ed.titled { ed.title.as_str() } else { "" };
        if !ed.writable
            || ed.saving.is_some()
            || ed.pending_layout != (false, false)
            || ed.arranged
            || ed.boxes.len() > 1
            || ed.across.is_some_and(|a| !a.inside_one_block())
            || ed.title_buf.trim() != title
            || self.show_source
            || self.pad.as_ref().is_some_and(|pad| pad.dirty)
        {
            return false;
        }
        let Ok(disk) = notecraft_store::page::open_page(&ed.dir) else { return false };
        let same_ink = disk.revision.as_ref().zip(self.page_revision.as_ref()).is_some_and(|(now, then)| now.same_ink(then));
        let plain = |columns: &notecraft_model::tablecols::Widths, justified: &notecraft_model::justify::Justified| {
            *columns == Default::default() && *justified == Default::default()
        };
        if !same_ink
            || disk.arranged
            || disk.page.read_only
            || disk.page.format != ed.format
            || disk.id != ed.page_id.as_deref().unwrap_or_default()
            || (disk.page.has_title, &disk.page.title) != (ed.titled, &ed.title)
            || disk.page.dir != ed.page_dir
            || !plain(&disk.columns, &disk.justified)
            || !plain(&ed.columns, &ed.justified)
            || !pageedit::round_trips(ed.format, &disk.page.body)
        {
            return false;
        }
        let (base, None) = notecraft_formats::boxes::read(ed.format, &ed.saved_body) else { return false };
        let merge = OutsideEdit::new(ed.format, &base, disk.blocks);
        let Some(now) = merge.merged_with(&ed.blocks, ed.caret.as_ref()) else { return false };
        let Some(ed) = self.editor.as_mut() else { return false };
        // Formatting chosen for the next letter waits with the caret, as long as its line is the same.
        ed.pending_format = ed.pending_format.take().and_then(|pending| {
            if pending.at == UNPLACED {
                return Some(pending);
            }
            let (before, after) = (ed.caret.as_ref()?, now.1.as_ref()?);
            (pending.block == before.block && before.text == after.text).then_some(PendingFormat { block: after.block, ..pending })
        });
        ed.caret_line_moved |= now.1.as_ref().map(|c| c.block) != ed.caret.as_ref().map(|c| c.block);
        (ed.blocks, ed.caret) = now;
        if let Some(only) = ed.boxes.first_mut() {
            only.blocks = ed.blocks.len();
        }
        ed.saved_body = disk.page.body;
        ed.authors = disk.authors;
        ed.attachments = disk.attachments;
        ed.across = None;
        ed.rebuild_body();
        Self::mark_dirty_from_blocks(ed);
        let (format, body, blocks, boxes, caret) = (ed.format, &ed.body, &ed.blocks, &ed.boxes, &ed.caret);
        if let Some(here) = ed.history.here_mut() {
            (here.body, here.blocks, here.boxes, here.caret) = (body.clone(), blocks.clone(), boxes.clone(), caret.clone());
        }
        ed.history.rebase(|step| {
            let noted =
                step.columns.as_ref().is_none_or(|c| *c == Default::default()) && step.justified.as_ref().is_none_or(|j| *j == Default::default());
            if !noted || step.boxes.len() > 1 || notecraft_formats::boxes::has_boxes(format, &step.body) {
                return false;
            }
            let Some((blocks, caret)) = merge.merged_with(&step.blocks, step.caret.as_ref()) else { return false };
            step.body = notecraft_formats::boxes::write(format, &blocks, None);
            if let Some(only) = step.boxes.first_mut() {
                only.blocks = blocks.len();
            }
            (step.blocks, step.caret) = (blocks, caret);
            true
        });
        // Only now is the newer file the one this page was read from.
        self.page_revision = disk.revision;
        true
    }

    /// Whether the page's file holds another page than the one read, though its size and time are
    /// the same: a sync tool can put a file there with the time it had elsewhere.
    pub(super) fn other_words_on_disk(ed: &Editor) -> bool {
        notecraft_store::page::open_page(&ed.dir)
            .is_ok_and(|now| now.page.body != ed.saved_body || now.page.title != ed.title || now.id != ed.page_id.as_deref().unwrap_or_default())
    }

    fn editor_matches_location(ed: &Editor) -> bool {
        notecraft_store::tree::read_node(&ed.dir)
            .is_some_and(|node| node.kind == NodeKind::Page && ed.page_id.as_ref().is_none_or(|id| id == &node.id))
    }

    fn live_page_location(&mut self) -> Option<PathBuf> {
        let editor = self.editor.as_ref()?;
        if Self::editor_matches_location(editor) {
            return Some(editor.dir.clone());
        }
        let id = editor.page_id.clone()?;
        self.session.refresh();
        let mut remaining: Vec<_> = self.session.tree().iter().collect();
        let mut found = None;
        while let Some(node) = remaining.pop() {
            if node.info.kind == NodeKind::Page && node.info.id == id {
                if found.is_some() {
                    // Do not pick between two copies with an ambiguous identity.
                    return None;
                }
                found = Some(node.path.clone());
            }
            remaining.extend(&node.children);
        }
        found
    }

    pub(super) fn reload_clean_view(&mut self, dir: &Path) {
        let zoom = self.zoom_percent;
        let pan = self.canvas_pan;
        let caret = self.editor.as_ref().and_then(|e| e.caret.clone());
        self.page_revision = None;
        // Another page asked for meanwhile is still the one wanted.
        let coming = self.opening.take();
        self.open_page_inner(dir);
        self.opening = self.opening.take().or(coming);
        self.zoom_percent = zoom;
        self.canvas_pan = pan;
        if let Some(ed) = &mut self.editor {
            ed.caret = caret.and_then(|mut c| {
                let block = ed.blocks.get(c.block)?;
                if c.cell.is_some() || !pageedit::is_writable(block) {
                    return None;
                }
                c.text = pageedit::caret_text(block);
                // The refreshed spans own formatting and literal identity too.
                c.inline = None;
                let count = c.text.chars().count();
                c.selection = (c.selection.0.min(count), c.selection.1.min(count));
                c.place = c.place.map(|p| p.min(count));
                Some(c)
            });
        }
    }

    /// Explicitly discard local unsaved changes and show the latest disk version.
    pub fn reload_conflicted_page(&mut self) -> bool {
        let Some(dir) = self.live_page_location() else {
            return false;
        };
        if notecraft_store::page::load_page(&dir).is_err() {
            return false;
        }
        #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
        self.cancel_screen_clip();
        self.drop_unsaved_edits();
        if let Some(old) = self.current_page().map(Path::to_path_buf) {
            self.nav.relocate(&old, &dir);
        }
        self.expand_to(&dir);
        self.page_conflict = false;
        self.page_revision = None;
        self.open_page_inner(&dir);
        !self.status_is_error
    }

    /// Preserve this editor and its ink as an ordinary sibling page without replacing the newer page.
    pub fn keep_conflicted_copy(&mut self) -> Result<PathBuf, String> {
        let dir = self.live_page_location().ok_or(crate::tl_id!("ui.window_copy_original_unavailable"))?;
        let parent = dir.parent().ok_or(crate::tl_id!("ui.window_copy_page_has_no_section"))?;
        let ink = self.pad.as_ref().map(crate::inkpad::Pad::prepare_copy).transpose().map_err(|e| e.to_string())?;
        let Output::Path(copy) =
            self.session.run("node.copy", &params(&[("path", &path_str(&dir)), ("to", &path_str(parent))])).map_err(|e| e.to_string())?
        else {
            return Err(crate::tl_id!("ui.window_copy_not_created").into());
        };
        let Some(ed) = &mut self.editor else {
            return Err(crate::tl_id!("ui.window_copy_no_page_open").into());
        };
        // `step` is a catalog ID, so the whole status line is in the interface language.
        let partial = |step: &str, error: &dyn std::fmt::Display| {
            crate::i18n::format_message_id(
                "ui.window_copy_unfinished",
                &[("path", &copy.display().to_string()), ("step", step), ("error", &error.to_string())],
            )
        };
        // The copied source can contain someone else's newer words. Commit this editor's
        // body, layout and title before putting its live drawing into the sibling. A refused
        // body write must not mix this drawing with the source's words.
        let body = ed.body_to_save();
        let (columns, justified) = ed.as_read_back(&ed.columns, &ed.justified);
        notecraft_store::page::save_body_with_layout(&copy, &body, None, None, Some(&columns), Some(&justified))
            .map_err(|e| partial(crate::tl_id!("ui.window_copy_step_text_layout"), &e))?;
        let before_title = match ed.format {
            PageFormat::Html => body.trim_matches('\n'),
            PageFormat::Cmgfm => body.trim_start_matches('\n'),
        };
        // Guard the title command against a competing body save. Its receipt includes
        // the intended heading rewrite, unlike this editor's pre-title body.
        let (_, saved) = self
            .session
            .run_with_page("node.title", &params(&[("path", &path_str(&copy)), ("title", ed.title_buf.trim())]), &copy, before_title)
            .map_err(|e| partial(crate::tl_id!("ui.window_copy_step_title"), &e))?;
        let saved = saved.ok_or_else(|| partial(crate::tl_id!("ui.window_copy_step_checking"), &crate::tl_id!("ui.window_copy_title_unverified")))?;
        let stored_body = saved.body.as_str();
        if notecraft_store::page::load_page(&copy).map_err(|e| partial(crate::tl_id!("ui.window_copy_step_checking"), &e))?.body != stored_body {
            return Err(partial(crate::tl_id!("ui.window_copy_step_checking"), &crate::tl_id!("ui.window_copy_text_changed")));
        }
        if let Some(ink) = ink {
            ink.save_to(&copy).map_err(|e| partial(crate::tl_id!("ui.window_copy_step_drawing"), &e))?;
        }
        // The first drawing is deliberately unnamed in the live body until it reaches disk.
        // Reconcile against the sibling's files without changing the conflicted editor.
        let ink_files = std::mem::replace(&mut ed.ink_files, notecraft_store::page::ink_files(&copy));
        let original = (ed.body.clone(), ed.blocks.clone(), ed.boxes.clone(), ed.columns.clone(), ed.justified.clone(), ed.arranged);
        if stored_body != before_title {
            // Use the receipt as the source for reconciliation, or rebuilding from
            // the live editor's blocks would silently undo the heading rename.
            let (blocks, boxes) = notecraft_formats::boxes::read(ed.format, stored_body);
            ed.body = saved.body.clone();
            ed.blocks = blocks;
            ed.arranged = boxes.is_some();
            ed.boxes = boxes.unwrap_or_default();
            // These blocks came from the file, so what is kept for them is by its numbers.
            (ed.columns, ed.justified) = (columns, justified);
        }
        let (changed, (cols, justified)) = Self::name_ink(ed);
        let reconciled = changed.then(|| ed.body_to_save());
        let kept = ed.as_read_back(&ed.columns, &ed.justified);
        let (cols, justified) = (cols.then_some(kept.0), justified.then_some(kept.1));
        (ed.body, ed.blocks, ed.boxes, ed.columns, ed.justified, ed.arranged) = original;
        ed.ink_files = ink_files;
        if let Some(body) = reconciled {
            notecraft_store::page::save_body_with_layout(&copy, &body, Some(stored_body), None, cols.as_ref(), justified.as_ref())
                .map_err(|e| partial(crate::tl_id!("ui.window_copy_step_drawing_references"), &e))?;
        }
        // The edits are in the copy now. Left marked unsaved here, they kept the copy from opening
        // (a page with unsaved edits is not left), and a later save of the ink would have written
        // it into the old page's folder again (issue #497).
        let kept = self.unsaved_edits();
        let revision = self.page_revision.take();
        self.drop_unsaved_edits();
        self.page_conflict = false;
        self.open_page(&copy);
        if self.current_page() != Some(copy.as_path()) {
            // The page shown is still the original, with these edits not on its disk: it stays
            // unsaved and in conflict, so the window and the folder keep agreeing.
            self.opening = None;
            self.restore_unsaved_edits(kept);
            self.page_revision = revision;
            self.page_conflict = true;
            return Err(crate::i18n::format_message_id("ui.window_copy_kept_not_opened", &[("path", &copy.display().to_string())]));
        }
        Ok(copy)
    }

    /// What `drop_unsaved_edits` forgets: when the words were changed, the title as typed, and
    /// whether the ink has changes.
    fn unsaved_edits(&self) -> (Option<Instant>, Option<String>, bool) {
        let editor = self.editor.as_ref();
        (editor.and_then(|ed| ed.dirty_since), editor.map(|ed| ed.title_buf.clone()), self.pad.as_ref().is_some_and(|pad| pad.dirty))
    }

    fn restore_unsaved_edits(&mut self, (dirty_since, title, ink): (Option<Instant>, Option<String>, bool)) {
        if let Some(ed) = &mut self.editor {
            ed.dirty_since = dirty_since;
            if let Some(title) = title {
                ed.title_buf = title;
            }
        }
        if let Some(pad) = &mut self.pad {
            pad.dirty = ink;
        }
    }

    /// Forgets this view's unsaved words, title and ink, once they are in a copy or have been
    /// replaced by the page on disk. The title counts: it is saved apart from the words, and an
    /// edited one kept the page from being left (issue #496).
    fn drop_unsaved_edits(&mut self) {
        if let Some(ed) = &mut self.editor {
            ed.dirty_since = None;
            ed.title_buf = if ed.titled { ed.title.clone() } else { String::new() };
        }
        if let Some(pad) = &mut self.pad {
            pad.dirty = false;
        }
    }

    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    pub(super) fn recovery_archive_page(&mut self) -> Result<PathBuf, &'static str> {
        let changed = crate::tl_id!("ui.the_page_changed_try_again");
        let protected = crate::tl_id!("ui.this_section_is_password_protected");
        let ed = self.editor.as_ref().ok_or(changed)?;
        // Missing ancestry is not evidence the old content was public: another view may
        // have locked and moved the section. Never export content opened under protection.
        if ed.opened_in_protected_section || notecraft_store::protect::section_of(&ed.dir).is_some() {
            return Err(protected);
        }
        let id = ed.page_id.clone().ok_or(changed)?;
        // Resolve a moved page by its unique ID, as with a sibling copy, and then
        // check the new location independently. This ZIP is not password-protected.
        let location = self.live_page_location().ok_or(changed)?;
        let real_location = std::fs::canonicalize(&location).map_err(|_| changed)?;
        if notecraft_store::protect::section_of(&location).is_some() || notecraft_store::protect::section_of(&real_location).is_some() {
            return Err(protected);
        }
        if !notecraft_store::tree::read_node(&real_location).is_some_and(|node| node.kind == NodeKind::Page && id == node.id) {
            return Err(changed);
        }
        Ok(real_location)
    }

    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    pub(super) fn export_ink_recovery(&mut self) {
        // Check again on activation, since the source can move after the button is rendered.
        if let Err(reason) = self.recovery_archive_page() {
            self.complain(reason);
            return;
        }
        let (Some(pad), Some(ed)) = (self.pad.as_ref(), self.editor.as_ref()) else { return };
        let folder = self.session.settings.path().with_file_name("ink-recovery");
        match pad.export_recovery(&folder, &ed.title_buf, &ed.body_to_save()) {
            Ok(path) => self.say(crate::i18n::format_message_id("ui.saved_a_copy_in_path", &[("path", &self.shown(&path))])),
            Err(e) => self.complain(&crate::i18n::format_message_id("ui.could_not_save_the_copy_why", &[("why", &e.to_string())])),
        }
    }

    pub(super) fn conflict_screen(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.poll_control(&ctx);
        self.apply_theme(&ctx);
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        // A window that draws its own frame keeps its title band, with its window controls, so it
        // can still be moved, minimized and closed on this screen (review of #599).
        if self.frameless {
            self.close_allowed = false;
            self.title_band(ui, false);
            self.close_allowed = true;
        }
        ui.vertical_centered(|ui| {
            if self.soft_keyboard || crate::ribbon::finger_in_hand(&ctx) {
                // One of these throws words away, so a finger gets room to hit the right one.
                ui.spacing_mut().interact_size.y = 44.0;
                ui.spacing_mut().item_spacing.y = 12.0;
            }
            ui.add_space(24.0);
            ui.heading(crate::tl_id!("ui.window_conflict_title"));
            ui.label(crate::tl_id!("ui.window_conflict_detail"));
            if ui.button(crate::tl_id!("ui.window_keep_copy")).clicked()
                && let Err(e) = self.keep_conflicted_copy()
            {
                self.status = e;
                self.status_is_error = true;
            }
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            if self.pad.as_ref().is_some_and(|pad| pad.dirty && pad.strokes() > 0) {
                let unavailable = self.recovery_archive_page().err();
                let can_export = unavailable.is_none();
                let help = unavailable.unwrap_or_else(|| crate::tl_id!("ui.window_export_ink_recovery"));
                if ui
                    .add_enabled(can_export, egui::Button::new(crate::tl_id!("ui.save_a_copy")))
                    .on_disabled_hover_text(help)
                    .on_hover_text(help)
                    .clicked()
                {
                    self.export_ink_recovery();
                }
            }
            if ui.button(crate::tl_id!("ui.window_reload")).clicked() {
                self.reload_conflicted_page();
            }
            if self.status_is_error {
                ui.label(egui::RichText::new(&self.status).color(self.tokens.warn));
            } else if !self.status.is_empty() {
                ui.label(&self.status);
            }
        });
    }
}
