//! A click on the ribbon borrows the keyboard from the page (issue #1000). egui takes the keyboard
//! from a text box on any click outside it, so every click on the ribbon hid the caret. The page has
//! it back as soon as nothing the click opened needs it: at once after a plain command or a click on
//! empty ribbon, and when it closes after a menu, a dialog or a text box of the ribbon.

use std::path::PathBuf;

use egui::Context;

use super::{NoteCraftApp, pageedit, ribbon};

/// Where the ribbon is, and whether a press on it has the page's keyboard.
pub(super) struct RibbonFocus {
    /// From the top of the tab names to the bottom of the commands, as last drawn.
    pub(super) drawn: egui::Rangef,
    /// The page whose caret had the keyboard when the ribbon was pressed.
    page: Option<PathBuf>,
}

impl Default for RibbonFocus {
    fn default() -> Self {
        Self { drawn: egui::Rangef::NOTHING, page: None }
    }
}

impl NoteCraftApp {
    /// Notes a press on the ribbon while the page's caret has the keyboard. This runs before the page
    /// is drawn: egui takes the keyboard from it there, when the press turns out to be a click.
    pub(super) fn note_ribbon_press(&mut self, ctx: &Context) {
        let pressed = ctx.input(|i| if i.pointer.any_pressed() { i.pointer.press_origin() } else { None });
        let Some(at) = pressed else { return };
        let over = ctx.layer_id_at(at).map(|layer| layer.order);
        let on_ribbon = self.ribbon_focus.drawn.contains(at.y) && (over.is_none_or(|order| order == egui::Order::Background) || self.ribbon_peek);
        if on_ribbon {
            let caret = pageedit::caret_widget(ctx);
            if caret.is_some() && ctx.memory(|m| m.focused()) == caret && !self.page_covered(ctx) {
                self.ribbon_focus.page = self.editor.as_ref().filter(|ed| ed.caret.is_some()).map(|ed| ed.dir.clone());
            }
        } else if over.is_none_or(|order| order == egui::Order::Background) {
            // Somewhere else in the window was clicked: the keyboard is no longer the ribbon's to return.
            self.ribbon_focus.page = None;
        }
    }

    /// Gives the keyboard back to the caret once nothing the ribbon opened is using it. This runs after
    /// the whole window is drawn, so what the click opened is known.
    pub(super) fn return_keyboard_from_ribbon(&mut self, ctx: &Context) {
        let Some(page) = self.ribbon_focus.page.as_ref() else { return };
        // Another page, the source, a tool that draws, or a thing picked on the page has the keys now.
        let gone = self.show_source
            || self.keyboard_put_away()
            || !matches!(self.pointer, ribbon::Pointer::Write | ribbon::Pointer::Pick)
            || self.editor.as_ref().is_none_or(|ed| ed.dir != *page || ed.caret.is_none() || ed.spanning())
            || crate::containers::selected(ctx, page).is_some()
            || crate::containers::selected_object(ctx, page).is_some();
        if gone {
            self.ribbon_focus.page = None;
            return;
        }
        // A click is over a frame after the release: what it opens may first be drawn then.
        if ctx.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
            ctx.request_repaint();
            return;
        }
        if self.page_covered(ctx)
            || crate::floating::list_open(ctx)
            || egui::Popup::is_any_open(ctx)
            || crate::keytips::level(ctx) != crate::keytips::Level::Off
        {
            return;
        }
        if let Some(focused) = ctx.memory(|m| m.focused()) {
            let on_ribbon = ctx.read_response(focused).is_none_or(|r| self.ribbon_focus.drawn.contains(r.rect.center().y));
            if !on_ribbon {
                self.ribbon_focus.page = None;
                return;
            }
            // A text box of the ribbon is in use. A button that a closed menu gave the keyboard to is not.
            if ctx.text_edit_focused() {
                return;
            }
        }
        self.ribbon_focus.page = None;
        let Some(ed) = self.editor.as_mut() else { return };
        let Some(caret) = ed.caret.as_mut() else { return };
        caret.focus = true;
        caret.place = Some(caret.selection.0);
        if caret.cell.is_none() && caret.selection.0 != caret.selection.1 {
            ed.restore_format_selection = Some((caret.block, caret.selection.0, caret.selection.1));
        }
        ctx.request_repaint();
    }
}
