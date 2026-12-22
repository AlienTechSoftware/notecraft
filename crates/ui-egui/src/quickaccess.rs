//! The Quick Access Toolbar: Back, Forward, Undo and Redo in a strip of their own, the way
//! OneNote keeps them beside its title, and a small menu to choose which are shown, to put the
//! strip under the ribbon, or to hide it. Print preview can be added from the menu
//! (issue #538); like OneNote's, it is not shown until chosen.
//!
//! Only what NoteCraft can do is offered. OneNote's menu also lists Touch/Mouse Mode and More
//! Commands; neither exists here, so they are not listed.
//!
//! This module draws the strip and says which command was pressed; the window carries it out.
//! The choices (which buttons, above or below, hidden) are plain data in [`Config`] and are kept
//! in the settings file.

use crate::floating::{self, Glyph};
use crate::icons::Icon;
use crate::ribbon_icons::Mark;
use crate::theme::Tokens;
use egui::{Sense, Ui, vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Back,
    Forward,
    Undo,
    Redo,
    /// The Print dialog, which shows the open page as it will print.
    PrintPreview,
}

/// How many commands the strip can hold.
const COUNT: usize = 5;

impl Command {
    pub const ALL: [Command; COUNT] = [Command::Back, Command::Forward, Command::Undo, Command::Redo, Command::PrintPreview];

    pub fn label(self) -> &'static str {
        match self {
            Command::Back => "Back",
            Command::Forward => "Forward",
            Command::Undo => "Undo",
            Command::Redo => "Redo",
            Command::PrintPreview => "Print preview",
        }
    }

    pub fn tip(self) -> &'static str {
        match self {
            Command::Back => "Back to the page before (Alt+Left)",
            Command::Forward => "Forward to the page after (Alt+Right)",
            Command::Undo => "Undo (Ctrl+Z)",
            Command::Redo => "Redo (Ctrl+Y)",
            Command::PrintPreview => "See the page as it will print",
        }
    }

    fn glyph(self) -> Glyph {
        match self {
            Command::Back => Glyph::Mark(Mark::Back),
            Command::Forward => Glyph::Mark(Mark::Forward),
            Command::Undo => Glyph::Icon(Icon::Undo),
            Command::Redo => Glyph::Icon(Icon::Redo),
            Command::PrintPreview => Glyph::Icon(Icon::PrintPreview),
        }
    }

    fn index(self) -> usize {
        self as usize
    }

    fn key(self) -> &'static str {
        match self {
            Command::Back => "qat_back",
            Command::Forward => "qat_forward",
            Command::Undo => "qat_undo",
            Command::Redo => "qat_redo",
            Command::PrintPreview => "qat_print_preview",
        }
    }

    /// Shown before anyone chooses: the four OneNote shows, and not the one it leaves in the
    /// menu.
    fn shown_at_first(self) -> bool {
        !matches!(self, Command::PrintPreview)
    }
}

const BELOW_KEY: &str = "qat_below";
const HIDDEN_KEY: &str = "qat_hidden";

/// What the person chose: which buttons, where the strip sits, whether it shows at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub show: [bool; COUNT],
    /// Under the ribbon instead of beside the title.
    pub below: bool,
    pub hidden: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config { show: Command::ALL.map(Command::shown_at_first), below: false, hidden: false }
    }
}

fn flag(value: Option<String>, default: bool) -> bool {
    match value.as_deref().map(str::trim) {
        Some("true") => true,
        Some("false") => false,
        _ => default,
    }
}

impl Config {
    /// Reads the choices from the settings, with `get` giving a setting's text. Anything not
    /// there, or not readable, is the default.
    pub fn load(get: impl Fn(&str) -> Option<String>) -> Config {
        let mut c = Config::default();
        for cmd in Command::ALL {
            c.show[cmd.index()] = flag(get(cmd.key()), cmd.shown_at_first());
        }
        c.show[Command::PrintPreview.index()] |= flag(get("qat_print"), false);
        c.below = flag(get(BELOW_KEY), false);
        c.hidden = flag(get(HIDDEN_KEY), false);
        c
    }

    /// Writes the choices, with `set` keeping one setting.
    pub fn save(&self, mut set: impl FnMut(&str, &str)) {
        let text = |b: bool| if b { "true" } else { "false" };
        for cmd in Command::ALL {
            set(cmd.key(), text(self.show[cmd.index()]));
        }
        set("qat_print", text(self.shows(Command::PrintPreview)));
        set(BELOW_KEY, text(self.below));
        set(HIDDEN_KEY, text(self.hidden));
    }

    pub fn shows(&self, cmd: Command) -> bool {
        self.show[cmd.index()]
    }
}

/// Which commands can be used right now. A button that cannot is drawn faint and does nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Enabled {
    pub back: bool,
    pub forward: bool,
    pub undo: bool,
    pub redo: bool,
    /// A page is open to print, as File > Print needs.
    pub print: bool,
}

impl Enabled {
    pub fn of(self, cmd: Command) -> bool {
        match cmd {
            Command::Back => self.back,
            Command::Forward => self.forward,
            Command::Undo => self.undo,
            Command::Redo => self.redo,
            Command::PrintPreview => self.print,
        }
    }
}

pub(crate) fn button_size(ui: &Ui, arrow: bool) -> egui::Vec2 {
    if cfg!(target_os = "android") || crate::ribbon::finger_in_hand(ui.ctx()) {
        vec2(36.0, 36.0)
    } else {
        vec2(if arrow { 18.0 } else { 26.0 }, 26.0)
    }
}

/// Draws the strip in the layout it is given: the buttons that are shown, then the small arrow
/// that opens the menu. Returns the command that was pressed, if one was, and whether the menu
/// changed the [`Config`] (so the caller can keep it).
pub fn show(ui: &mut Ui, config: &mut Config, enabled: Enabled, t: &Tokens, panel: &Tokens) -> (Option<Command>, bool) {
    let mut pressed = None;
    let mut changed = false;
    ui.spacing_mut().item_spacing.x = 1.0;
    if !config.hidden {
        for cmd in Command::ALL {
            if config.shows(cmd) && button(ui, cmd, enabled.of(cmd), t).clicked() && enabled.of(cmd) {
                pressed = Some(cmd);
            }
        }
    }
    // The arrow stays even when the strip is hidden, so it can be brought back.
    let arrow = customize_button(ui, t);
    // Issue #1049: the menu's background and its text both come from the panel tokens, so they
    // always belong to the same theme; the rows were once white on a white menu in light mode.
    let frame = egui::Frame::popup(ui.style()).fill(panel.panel).stroke(egui::Stroke::new(1.0, panel.faint));
    egui::Popup::menu(&arrow).frame(frame).show(|ui| {
        let t = panel;
        ui.visuals_mut().override_text_color = Some(t.text);
        ui.set_width(floating::MENU_W + 20.0);
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        ui.label(egui::RichText::new(crate::tl_id!("ui.customize_quick_access_toolbar")).strong());
        ui.add_space(4.0);
        for cmd in Command::ALL {
            if floating::menu_check_row(ui, config.shows(cmd), cmd.label(), t).clicked() {
                config.show[cmd.index()] = !config.shows(cmd);
                changed = true;
            }
        }
        floating::menu_separator(ui, t);
        let place = if config.below { crate::tl_id!("ui.show_above_the_ribbon") } else { crate::tl_id!("ui.show_below_the_ribbon") };
        if floating::menu_row(ui, None, place, t).clicked() {
            config.below = !config.below;
            changed = true;
        }
        let hide = if config.hidden { crate::tl_id!("ui.show_quick_access_toolbar") } else { crate::tl_id!("ui.hide_quick_access_toolbar") };
        if floating::menu_row(ui, None, hide, t).clicked() {
            config.hidden = !config.hidden;
            changed = true;
        }
    });
    (pressed, changed)
}

fn button(ui: &mut Ui, cmd: Command, enabled: bool, t: &Tokens) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(button_size(ui, false), Sense::click());
    let painter = ui.painter_at(rect);
    if enabled && resp.hovered() {
        painter.rect_filled(rect, 3.0, t.row_hover);
    }
    // A faint button: the same picture in the muted text colour.
    let mut faint = *t;
    faint.text = t.muted;
    cmd.glyph().paint(&painter, egui::Rect::from_center_size(rect.center(), vec2(16.0, 16.0)), if enabled { t } else { &faint });
    let name = crate::tl!(cmd.label()).to_string();
    resp.widget_info(move || egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, name.clone()));
    if resp.has_focus() {
        painter.rect_stroke(rect.shrink(1.0), 3.0, egui::Stroke::new(2.0, t.text), egui::StrokeKind::Inside);
    }
    let tip = crate::tl!(cmd.tip());
    // Only the platform's modifier key names change in the localized tip.
    if cfg!(target_os = "macos") {
        let native = tip.replace("Ctrl+", "Cmd+").replace("Alt+", "Option+");
        resp.on_hover_text(native)
    } else {
        resp.on_hover_text(tip)
    }
}

/// The small arrow at the end of the strip, drawn as a triangle pointing down.
fn customize_button(ui: &mut Ui, t: &Tokens) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(button_size(ui, true), Sense::click());
    let painter = ui.painter_at(rect);
    if resp.hovered() {
        painter.rect_filled(rect, 3.0, t.row_hover);
    }
    if resp.has_focus() {
        painter.rect_stroke(rect.shrink(1.0), 3.0, egui::Stroke::new(2.0, t.text), egui::StrokeKind::Inside);
    }
    let c = rect.center();
    painter.add(egui::Shape::convex_polygon(
        vec![egui::pos2(c.x - 4.0, c.y - 2.0), egui::pos2(c.x + 4.0, c.y - 2.0), egui::pos2(c.x, c.y + 2.5)],
        t.text,
        egui::Stroke::NONE,
    ));
    let label = crate::tl_id!("ui.customize_quick_access_toolbar");
    let said = label.to_string();
    resp.widget_info(move || egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &said));
    resp.on_hover_text(crate::tl_id!("ui.customize_quick_access_toolbar"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[test]
    fn one_preview_for_both_legacy_print_choices() {
        for selected in ["qat_print", "qat_print_preview"] {
            let c = Config::load(|key| Some((key == selected).to_string()));
            assert!(c.shows(Command::PrintPreview));
            assert_eq!(Command::ALL.into_iter().filter(|cmd| c.shows(*cmd)).count(), 1);
        }
        let c = Config::load(|_| Some("true".to_string()));
        assert_eq!(Command::ALL.into_iter().filter(|cmd| c.shows(*cmd)).count(), 5);
    }

    #[test]
    fn nothing_saved_means_every_button_in_its_usual_place() {
        let c = Config::load(|_| None);
        assert_eq!(c, Config::default());
        assert!(c.show[..4].iter().all(|s| *s) && !c.below && !c.hidden);
        assert!(!c.shows(Command::PrintPreview), "Print waits to be chosen, as in OneNote");
    }

    #[test]
    fn the_choices_are_kept_and_read_back() {
        let store = RefCell::new(HashMap::new());
        let chosen = Config { show: [true, true, false, true, true], below: true, hidden: false };
        chosen.save(|k, v| {
            store.borrow_mut().insert(k.to_string(), v.to_string());
        });
        let back = Config::load(|k| store.borrow().get(k).cloned());
        assert_eq!(back, chosen);
        assert_eq!(store.borrow().get("qat_undo").map(String::as_str), Some("false"));
        assert_eq!(store.borrow().get("qat_print").map(String::as_str), Some("true"));
    }

    #[test]
    fn a_setting_that_makes_no_sense_is_the_default() {
        let c = Config::load(|k| (k == "qat_back").then(|| "maybe".to_string()));
        assert!(c.shows(Command::Back), "unreadable means the default, which is shown");
    }

    #[test]
    fn every_command_has_a_name_a_tip_and_its_own_setting() {
        let labels: std::collections::HashSet<&str> = Command::ALL.iter().map(|c| c.label()).collect();
        let keys: std::collections::HashSet<&str> = Command::ALL.iter().map(|c| c.key()).collect();
        assert_eq!((labels.len(), keys.len()), (COUNT, COUNT));
        assert!(Command::ALL.iter().all(|c| !c.tip().is_empty()));
        let on = Enabled { back: true, forward: false, undo: true, redo: false, print: true };
        assert!(on.of(Command::Back) && !on.of(Command::Forward) && on.of(Command::Undo) && !on.of(Command::Redo));
        assert!(on.of(Command::PrintPreview));
    }
}
