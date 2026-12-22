//! The inline calculator's keys (issue #1077): `2+3=` and a space or Enter gives `2+3=5`.
//! The arithmetic is `notecraft_math::calc`; where the answer goes is `pageedit::calculator`.
//! This is the window's part: it watches the keys before the page takes them, and keeps the
//! answer a step of its own in the page's history, so one Undo takes it back.
use super::NoteCraftApp;
use crate::pageedit::{self, calculator};
use egui::Context;
use std::path::{Path, PathBuf};

impl NoteCraftApp {
    /// Called once a frame, before the page is drawn. First an answer the last frame's key
    /// asked for goes in; then this frame's keys are read for a new one.
    pub(super) fn calculator_keys(&mut self, ctx: &Context) {
        let id = egui::Id::new("inline-calculator");
        if let Some((page, pending)) = ctx.data_mut(|d| d.remove_temp::<(PathBuf, calculator::Pending)>(id)) {
            self.put_calculation(ctx, &page, &pending);
        }
        if self.dialog.is_some() || self.own_modal_open() || self.show_source {
            return;
        }
        let Some(enter) = ctx.input(|i| calculator::asking_key(&i.events)) else { return };
        let Some(ed) = self.editor.as_ref().filter(|ed| ed.writable && !ed.locked) else { return };
        let Some(caret) = ed.caret.as_ref() else { return };
        // The page's own words have the keyboard, not a title, the search box or a dialog.
        let focused = ctx.memory(|m| m.focused());
        if focused.is_none() || focused != pageedit::caret_widget(ctx) {
            return;
        }
        if let Some(pending) = calculator::ahead(&ed.blocks, caret, enter) {
            let page = ed.dir.clone();
            ctx.data_mut(|d| d.insert_temp(id, (page, pending)));
            ctx.request_repaint();
        }
    }

    /// Writes an answer the last frame's key asked for, as a step of its own.
    fn put_calculation(&mut self, ctx: &Context, page: &Path, pending: &calculator::Pending) {
        let Some(ed) = self.editor.as_mut().filter(|ed| ed.writable && !ed.locked && ed.dir == *page) else { return };
        // The line as it was typed, the space or the new line included, is the step Undo goes
        // back to. The page usually noted it at the end of the last frame already.
        Self::remember_step(ed);
        let Some(caret) = ed.caret.as_mut() else { return };
        let Some(moved) = calculator::put(&mut ed.blocks, caret, pending) else { return };
        if let Some(at) = moved {
            // The text field keeps its own cursor: put it after the space, so the next letter
            // goes there and not between the answer and the space.
            if let Some(field) = pageedit::caret_widget(ctx)
                && let Some(mut state) = egui::TextEdit::load_state(ctx, field)
            {
                state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at))));
                state.store(ctx, field);
            }
        }
        ed.rebuild_body();
        Self::mark_dirty_from_blocks(ed);
        Self::remember_edit(ed);
        ctx.request_repaint();
    }
}
