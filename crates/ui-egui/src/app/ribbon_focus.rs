//! A click on the ribbon borrows the keyboard from the page (issue #1000). egui takes the keyboard
//! from a text box on any click outside it, so every click on the ribbon hid the caret. The page has
//! it back as soon as nothing the click opened needs it: at once after a plain command or a click on
//! empty ribbon, and otherwise once the menu or window is closed or the ribbon's text box is left.
//! After Tab the keyboard is on its way through the ribbon, so a button that has it then keeps it.

use std::path::PathBuf;

use egui::Context;

use super::{NoteCraftApp, pageedit, ribbon};

/// Where the ribbon is, and whether a click on it has the page's keyboard.
pub(super) struct RibbonFocus {
    /// From the top of the tab names to the bottom of the commands, as last drawn.
    pub(super) drawn: egui::Rangef,
    borrowed: Option<Borrowed>,
    /// Whether the caret had the keyboard when the last frame ended.
    caret_had_it: bool,
}

/// The keyboard as the page's caret had it when the ribbon was pressed.
struct Borrowed {
    page: PathBuf,
    /// The ribbon as it was pressed. Folded away since, it is no longer where its text box was.
    ribbon: egui::Rangef,
    /// The windows that were already open over the page.
    windows: Vec<egui::LayerId>,
    /// Tab was pressed since, so a button of the ribbon has the keyboard because it was asked to.
    tabbed: bool,
}

impl RibbonFocus {
    /// Whether the ribbon still has the page's keyboard, to give back later.
    pub(super) fn has_borrowed(&self) -> bool {
        self.borrowed.is_some()
    }
}

impl Default for RibbonFocus {
    fn default() -> Self {
        Self { drawn: egui::Rangef::NOTHING, borrowed: None, caret_had_it: false }
    }
}

fn open_windows(ctx: &Context) -> Vec<egui::LayerId> {
    ctx.memory(|m| m.areas().visible_layer_ids().into_iter().filter(|layer| layer.order == egui::Order::Middle).collect())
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
                self.borrow_keyboard(ctx);
            } else if let Some(borrowed) = self.ribbon_focus.borrowed.as_mut() {
                borrowed.ribbon = self.ribbon_focus.drawn;
                borrowed.tabbed = false;
            }
        } else if over.is_none_or(|order| order == egui::Order::Background) {
            // Somewhere else in the window was clicked: the keyboard is no longer the ribbon's to return.
            self.ribbon_focus.borrowed = None;
        }
    }

    fn borrow_keyboard(&mut self, ctx: &Context) {
        let page = self.editor.as_ref().filter(|ed| ed.caret.is_some()).map(|ed| ed.dir.clone());
        self.ribbon_focus.borrowed = page.map(|page| Borrowed { page, ribbon: self.ribbon_focus.drawn, windows: open_windows(ctx), tabbed: false });
    }

    /// Escape puts the format painter down before the page can take the key for leaving its words: the
    /// painter was taken from the ribbon, and the caret is where it was. While a menu is open this
    /// leaves the key alone, and `paint_formatting` puts the painter down.
    pub(super) fn put_painter_down(&mut self, ctx: &Context) {
        if self.painter.is_none()
            || !self.ribbon_focus.caret_had_it
            || self.page_covered(ctx)
            || crate::floating::list_open(ctx)
            || egui::Popup::is_any_open(ctx)
            || !ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            return;
        }
        self.painter = None;
        self.say(crate::tl_id!("ui.format_painter_put_down"));
        // egui has already taken the keyboard from the caret for the same Escape.
        self.borrow_keyboard(ctx);
    }

    /// Gives the keyboard back to the caret once nothing the ribbon opened is using it. This runs after
    /// the whole window is drawn, so what the click opened is known.
    pub(super) fn return_keyboard_from_ribbon(&mut self, ctx: &Context) {
        let focused = ctx.memory(|m| m.focused());
        self.ribbon_focus.caret_had_it = focused.is_some() && focused == pageedit::caret_widget(ctx);
        let Some(mut borrowed) = self.ribbon_focus.borrowed.take() else { return };
        // Another page, the source, a tool that draws, or a thing picked on the page has the keys now.
        if self.show_source
            || self.keyboard_put_away()
            || !matches!(self.pointer, ribbon::Pointer::Write | ribbon::Pointer::Pick)
            || self.editor.as_ref().is_none_or(|ed| ed.dir != borrowed.page || ed.caret.is_none() || ed.spanning())
            || crate::containers::selected(ctx, &borrowed.page).is_some()
            || crate::containers::selected_object(ctx, &borrowed.page).is_some()
        {
            return;
        }
        borrowed.tabbed |= ctx.input(|i| i.key_pressed(egui::Key::Tab));
        let (held, released) = ctx.input(|i| (i.pointer.any_down(), i.pointer.any_released()));
        if released {
            // What the click opens may first be drawn in the next frame.
            ctx.request_repaint();
        }
        if held
            || released
            || self.page_covered(ctx)
            || open_windows(ctx).iter().any(|window| !borrowed.windows.contains(window))
            || crate::floating::list_open(ctx)
            || egui::Popup::is_any_open(ctx)
            || crate::keytips::level(ctx) != crate::keytips::Level::Off
        {
            self.ribbon_focus.borrowed = Some(borrowed);
            return;
        }
        if let Some(focused) = focused {
            if ctx.read_response(focused).is_some_and(|r| !borrowed.ribbon.contains(r.rect.center().y)) {
                return;
            }
            // A text box of the ribbon is in use. egui lets go of one that is no longer drawn.
            if ctx.text_edit_focused() {
                self.ribbon_focus.borrowed = Some(borrowed);
                return;
            }
            // A button a closed menu gave the keyboard to does not need it; one reached with Tab does.
            if borrowed.tabbed {
                return;
            }
        }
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
