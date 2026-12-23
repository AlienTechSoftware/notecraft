//! Draw > Pencil Case in the window: the case floating over the page, its + panel, the kind,
//! thickness and colour of a pen in it, Customize Pencil Case, and what each of its acts does.
//!
//! The case is an area in front of the page, so a press on it is never ink: the page lays ink
//! down only where nothing is in front of it. It is drawn with the ribbon, so it is there when
//! the ribbon is folded away in Full Page View, and its tools ask for the same acts as the
//! ribbon's.

use super::{NoteCraftApp, modal_backdrop, modal_button, modal_frame, modal_title, stay_above};
use crate::icons::{self, Icon};
use crate::inkpad::Eraser;
use crate::pencil_case::{self, Added, Item};
use crate::ribbon::{self, Act, CaseEdit, Pointer};
use crate::ribbon_custom::Command;
use crate::theme::Tokens;
use egui::accesskit::Role;
use egui::{Context, Id, Rect, Sense, Ui, Vec2, pos2, vec2};
use notecraft_ink::rack::{self, Nib};
use notecraft_ink::shapes::Shape;
use notecraft_ink::{LineType, Tool};

/// One tool's place in the case.
const SLOT: f32 = 38.0;
/// How thick the grip the case is moved by is.
const GRIP: f32 = 16.0;
/// The folded case: one button.
const FOLDED: f32 = 40.0;
/// How much of the window's edge the case's grip and buttons take, beyond its tools: what is
/// left is how long the tools may run before they scroll.
const ENDS: f32 = 150.0;
/// The + panel and the tabs of Customize Pencil Case are this wide.
const PANEL: f32 = 276.0;

/// The Draw tab's commands, which the + panel offers. Customize Pencil Case offers every command.
const DRAW_COMMANDS: [Command; 7] =
    [Command::Lasso, Command::PanningHand, Command::UndoStroke, Command::RedoStroke, Command::Ruler, Command::InkToText, Command::InkToMath];

fn case_id() -> Id {
    Id::new("pencil-case")
}

/// A tab of the + panel and of Customize Pencil Case: what kind of thing goes in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Pens,
    Shapes,
    Erasers,
    Commands,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Pens, Tab::Shapes, Tab::Erasers, Tab::Commands];

    fn label(self) -> &'static str {
        match self {
            Tab::Pens => crate::tl_id!("ui.pencil_case_pens"),
            Tab::Shapes => crate::tl_id!("ui.shapes"),
            Tab::Erasers => crate::tl_id!("ui.pencil_case_erasers"),
            Tab::Commands => crate::tl_id!("ui.pencil_case_commands"),
        }
    }
}

/// A pen's thickness in millimetres, as the case writes it under the pen.
fn millimetres(nib: Nib) -> String {
    format!("{:.2}", nib.width() * 25.4 / 72.0)
}

/// The pen as another kind: the same colour, and the same thickness unless it changes between
/// a highlighter and a pen, which are drawn at such different widths that the new kind's own is
/// taken.
fn of_kind(nib: Nib, tool: Tool) -> Nib {
    let tenths = if (nib.tool == Tool::Highlighter) == (tool == Tool::Highlighter) { nib.tenths } else { rack::new_nib(tool).tenths };
    Nib::new(tool, nib.colour, tenths).with_line(nib.line)
}

/// A row of tabs; returns the one clicked, if any.
fn tab_row(ui: &mut Ui, now: Tab, t: &Tokens) -> Option<Tab> {
    let mut chosen = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for tab in Tab::ALL {
            let here = tab == now;
            let colour = if here { t.accent } else { t.text };
            let galley = ui.painter().layout_no_wrap(tab.label().to_string(), egui::FontId::proportional(12.5), colour);
            let (rect, resp) = ui.allocate_exact_size(vec2(galley.size().x + 18.0, 28.0), Sense::click());
            if resp.hovered() || resp.has_focus() {
                ui.painter().rect_filled(rect, 4.0, t.row_hover);
            }
            ui.painter().galley(rect.center() - galley.size() / 2.0, galley, colour);
            if here {
                ui.painter()
                    .line_segment([rect.left_bottom() + vec2(6.0, -1.0), rect.right_bottom() + vec2(-6.0, -1.0)], egui::Stroke::new(2.0, t.accent));
            }
            let label = tab.label();
            resp.widget_info(move || egui::WidgetInfo::selected(Role::Tab, true, here, label));
            if resp.clicked() {
                chosen = Some(tab);
            }
        }
    });
    chosen
}

/// A small heading over a part of a panel.
fn heading(ui: &mut Ui, text: &str, t: &Tokens) -> egui::Response {
    ui.label(egui::RichText::new(text).size(11.5).color(t.muted))
}

/// A pen's kind, thickness, line type and colour, under a stroke drawn as the pen draws it. Returns the pen
/// as it was changed this frame, if it was.
fn pen_maker(ui: &mut Ui, nib: Nib, t: &Tokens) -> Option<Nib> {
    let mut chosen = None;
    // The stroke this pen makes, drawn by the code that draws the page's ink, so the sample
    // cannot say one thing and the page another.
    let (sample, _) = ui.allocate_exact_size(vec2(PANEL - 16.0, 34.0), Sense::hover());
    let mut stroke = notecraft_ink::Stroke { line: nib.line, ..notecraft_ink::Stroke::new(nib.tool, nib.colour, nib.width()) };
    for (at, press) in [(0.04, 0.12), (0.3, 0.55), (0.62, 1.0), (0.96, 0.3)] {
        stroke.dabs.push(notecraft_ink::Dab::new(sample.width() * at, 17.0 + (at * 9.0).sin() * 4.0, press));
    }
    crate::inkpad::paint_stroke(&ui.painter_at(sample), sample.min, &stroke);

    heading(ui, crate::tl_id!("ui.pen_kind"), t);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for tool in Tool::ALL {
            let here = nib.tool == tool;
            let (cell, resp) = ui.allocate_exact_size(vec2(46.0, 50.0), Sense::click());
            let painter = ui.painter_at(cell);
            if here {
                painter.rect_filled(cell, 6.0, crate::theme::mix(t.panel, t.accent, 0.12));
                painter.rect_stroke(cell, 6.0, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
            } else if resp.hovered() || resp.has_focus() {
                painter.rect_filled(cell, 6.0, t.row_hover);
            }
            ribbon::paint_tool(&painter, cell.shrink2(vec2(12.0, 4.0)), tool, nib.colour, 0.0);
            let name = crate::tl!(tool.label());
            resp.widget_info(move || egui::WidgetInfo::selected(Role::RadioButton, true, here, name));
            if resp.on_hover_text(name).clicked() && !here {
                chosen = Some(of_kind(nib, tool));
            }
        }
    });

    ui.add_space(4.0);
    let label = ui
        .horizontal(|ui| {
            let label = heading(ui, crate::tl_id!("ui.thickness"), t);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                heading(ui, &crate::i18n::format_message_id("ui.size_mm", &[("size", &millimetres(nib))]), t);
            });
            label
        })
        .inner;
    let mut tenths = f32::from(nib.tenths);
    ui.spacing_mut().slider_width = PANEL - 24.0;
    let slider =
        ui.add(egui::Slider::new(&mut tenths, f32::from(rack::MIN_TENTHS)..=200.0).logarithmic(true).show_value(false)).labelled_by(label.id);
    if slider.changed() {
        chosen = Some(Nib::new(nib.tool, chosen.unwrap_or(nib).colour, tenths.round() as u16).with_line(nib.line));
    }

    ui.add_space(4.0);
    if let Some(line) = ribbon::line_row(ui, nib, t) {
        chosen = Some(nib.with_line(line));
    }

    ui.add_space(4.0);
    heading(ui, crate::tl_id!("ui.colour"), t);
    if let Some(colour) = ribbon::palette(ui, nib.colour, t) {
        chosen = Some(Nib { colour, ..nib });
    }
    chosen
}

/// Every shape, flat ones and then solids, each ticked when it is in the case. A click puts one
/// in or takes it out.
fn shape_grid(ui: &mut Ui, items: &[Item], t: &Tokens, edits: &mut Vec<CaseEdit>) {
    for (title, solid) in [(crate::tl_id!("ui.flat_shapes"), false), (crate::tl_id!("ui.solid_shapes"), true)] {
        heading(ui, title, t);
        let shapes: Vec<Shape> = Shape::ALL.into_iter().filter(|s| s.solid() == solid).collect();
        for row in shapes.chunks(6) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for shape in row.iter().copied() {
                    let at = items.iter().position(|i| *i == Item::Shape(shape));
                    let here = at.is_some();
                    let (cell, resp) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
                    let painter = ui.painter_at(cell);
                    if here {
                        painter.rect_filled(cell, 6.0, crate::theme::mix(t.panel, t.accent, 0.12));
                        painter.rect_stroke(cell, 6.0, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
                    } else if resp.hovered() || resp.has_focus() {
                        painter.rect_filled(cell, 6.0, t.row_hover);
                    }
                    ribbon::paint_shape_glyph(&painter, cell.shrink(9.0), shape, if here { t.accent } else { t.text });
                    let name = crate::tl!(shape.label());
                    resp.widget_info(move || egui::WidgetInfo::selected(Role::CheckBox, true, here, name));
                    if resp.on_hover_text(name).clicked() {
                        edits.push(match at {
                            Some(i) => CaseEdit::Remove(i),
                            None => CaseEdit::Add(Item::Shape(shape)),
                        });
                    }
                }
            });
        }
        ui.add_space(4.0);
    }
}

/// Tick boxes for `things`, two to a row, each ticked when it is in the case.
fn tick_grid<T: Copy>(
    ui: &mut Ui,
    id: &str,
    things: &[T],
    name: impl Fn(T) -> &'static str,
    item: impl Fn(T) -> Item,
    items: &[Item],
    edits: &mut Vec<CaseEdit>,
) {
    egui::Grid::new(id).num_columns(2).show(ui, |ui| {
        for (n, thing) in things.iter().copied().enumerate() {
            let at = items.iter().position(|i| *i == item(thing));
            let mut on = at.is_some();
            if ui.checkbox(&mut on, name(thing)).changed() {
                edits.push(match at {
                    Some(i) => CaseEdit::Remove(i),
                    None => CaseEdit::Add(item(thing)),
                });
            }
            if n % 2 == 1 {
                ui.end_row();
            }
        }
    });
}

/// What the + panel and Customize Pencil Case both offer, in tabs: pens of any kind, thickness
/// and colour, shapes, erasers and commands. `every_command` offers every command a case can
/// hold rather than only the Draw tab's. Returns what the person asked for this frame.
fn tools_panel(ui: &mut Ui, items: &[Item], every_command: bool, t: &Tokens) -> Vec<CaseEdit> {
    let mut edits = Vec::new();
    let ctx = ui.ctx().clone();
    let tab_id = case_id().with("tab");
    let draft_id = case_id().with("draft");
    let tab = ctx.data(|d| d.get_temp::<Tab>(tab_id)).unwrap_or_default();
    let tab = tab_row(ui, tab, t).unwrap_or(tab);
    ctx.data_mut(|d| d.insert_temp(tab_id, tab));
    ui.separator();
    match tab {
        Tab::Pens => {
            let draft = ctx.data(|d| d.get_temp::<Nib>(draft_id)).unwrap_or_else(|| rack::new_nib(Tool::Pen));
            if let Some(changed) = pen_maker(ui, draft, t) {
                ctx.data_mut(|d| d.insert_temp(draft_id, changed));
            }
            ui.add_space(6.0);
            let add = ui.add_sized(vec2(PANEL - 16.0, 28.0), egui::Button::new(crate::tl_id!("ui.add_pen_to_pencil_case")));
            if add.clicked() {
                edits.push(CaseEdit::Add(Item::Pen(draft)));
            }
        }
        Tab::Shapes => shape_grid(ui, items, t, &mut edits),
        Tab::Erasers => tick_grid(ui, "pencil-case-erasers", &Eraser::ALL, Eraser::label, Item::Eraser, items, &mut edits),
        Tab::Commands => {
            let commands: &[Command] = if every_command { &Command::ALL } else { &DRAW_COMMANDS };
            tick_grid(ui, "pencil-case-commands", commands, Command::label, Item::Command, items, &mut edits);
            if !every_command && ui.button(crate::tl_id!("ui.more_commands_in_customize")).clicked() {
                edits.push(CaseEdit::Customize);
            }
        }
    }
    edits
}

/// What a thing in the case is called: its own name, and that it is the case's, so it is told
/// apart from the same tool on the ribbon.
fn item_name(item: Item) -> String {
    let name = match item {
        Item::Pen(nib) => {
            let pen = crate::i18n::format_message_id(
                "ui.tool_colour",
                &[("tool", crate::tl!(nib.tool.label())), ("colour", crate::tl!(ribbon::swatch_name(nib.colour)))],
            );
            // Two pens of one colour may differ only in how they draw.
            match nib.line {
                LineType::Solid => pen,
                line => crate::i18n::format_message_id("ui.pen_line", &[("pen", &pen), ("line", ribbon::line_name(line))]),
            }
        }
        Item::Shape(shape) => crate::tl!(shape.label()).to_string(),
        Item::Eraser(eraser) => crate::tl!(eraser.label()).to_string(),
        Item::Command(command) => command.label().to_string(),
    };
    crate::i18n::format_message_id("ui.pencil_case_item", &[("item", &name)])
}

/// Draws a thing in the case: a pen as the rack draws it with its thickness beside it, a shape
/// as it is drawn on the page, an eraser or a command as its icon.
fn paint_item(painter: &egui::Painter, rect: Rect, item: Item, t: &Tokens) {
    match item {
        Item::Pen(nib) => paint_pen(painter, rect, nib, t, true),
        Item::Shape(shape) => ribbon::paint_shape_glyph(painter, rect.shrink(9.0), shape, t.text),
        Item::Eraser(eraser) => ribbon::paint_eraser(painter, rect.center().x, rect.min.y + 4.0, rect.height() - 8.0, eraser),
        Item::Command(command) => icons::paint(painter, rect.shrink(9.0), command.icon(), t.text),
    }
}

/// A pen as the rack draws it, and under it a short stroke in its ink, so its colour reads at this
/// size as it does on the rack. On a dark panel black ink is shown light, as a dark page shows it.
/// With `sized`, its thickness in millimetres is written beside the stroke.
fn paint_pen(painter: &egui::Painter, rect: Rect, nib: Nib, t: &Tokens, sized: bool) {
    let stand = Rect::from_min_max(rect.min + vec2(4.0, -6.0), rect.max - vec2(4.0, 6.0));
    ribbon::paint_tool(painter, stand, nib.tool, nib.colour, 0.0);
    let dark = crate::theme::luminance(t.panel) < crate::inkpad::DARK_PAGE;
    let ink = crate::inkpad::shown_colour(nib.colour, dark);
    let y = rect.max.y - 4.0;
    let width = nib.width().clamp(2.0, 4.0);
    let end = if sized { rect.min.x + 13.0 } else { rect.max.x - 7.0 };
    let ends = [egui::pos2(rect.min.x + 5.0, y), egui::pos2(end, y)];
    let colour = egui::Color32::from_rgb(ink.0, ink.1, ink.2);
    // The short stroke is drawn the way the pen draws, so a dashed pen reads as one at a glance.
    match nib.line {
        LineType::Solid => {
            painter.line_segment(ends, egui::Stroke::new(width, colour));
        }
        LineType::Dashed => painter.extend(egui::Shape::dashed_line(&ends, egui::Stroke::new(width, colour), 3.0, 2.0)),
        LineType::Dotted => painter.extend(egui::Shape::dotted_line(&ends, colour, width + 1.5, width / 2.0)),
    }
    if sized {
        painter.text(egui::pos2(rect.max.x - 2.0, y + 1.5), egui::Align2::RIGHT_BOTTOM, millimetres(nib), egui::FontId::proportional(8.5), t.muted);
    }
}

/// What is in the case, in order and wrapped to the width given: a thing dragged onto another
/// takes its place, and its menu takes it out. Each is named by its place and its name. Returns
/// what the person asked for this frame.
fn case_strip(ui: &mut Ui, items: &[Item], t: &Tokens) -> Option<CaseEdit> {
    let mut edit = None;
    let mut slots = Vec::with_capacity(items.len());
    let mut dropped = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        for (i, item) in items.iter().copied().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(vec2(SLOT, SLOT), Sense::click_and_drag());
            slots.push(rect);
            let painter = ui.painter_at(rect);
            if resp.dragged() {
                painter.rect_stroke(rect, 5.0, egui::Stroke::new(1.5, t.accent), egui::StrokeKind::Inside);
            } else if resp.hovered() {
                painter.rect_filled(rect, 5.0, t.row_hover);
            }
            paint_item(&painter, rect, item, t);
            let name = format!("{}. {}", i + 1, item_name(item));
            let label = name.clone();
            resp.widget_info(move || egui::WidgetInfo::labeled(Role::Button, true, label.clone()));
            let resp = resp.on_hover_text(name);
            if resp.drag_stopped() {
                dropped = ui.ctx().pointer_latest_pos().map(|at| (i, at));
            }
            crate::floating::row_menu(&resp, |ui| {
                if ui.button(crate::tl_id!("ui.remove_from_pencil_case")).clicked() {
                    edit = Some(CaseEdit::Remove(i));
                    ui.close();
                }
            });
        }
    });
    if let Some((from, at)) = dropped {
        let nearest = slots.iter().enumerate().min_by(|a, b| a.1.center().distance(at).total_cmp(&b.1.center().distance(at))).map(|(j, _)| j);
        if let Some(to) = nearest.filter(|to| *to != from) {
            edit = Some(CaseEdit::Move(from, to));
        }
    }
    edit
}

/// A small square button drawn with one of NoteCraft's icons, named `name`. Its id is the case's
/// own and the name's, not its place, so a menu it opens stays open as tools go in and out.
fn icon_button(ui: &mut egui::Ui, size: Vec2, icon: Icon, name: &str, t: &Tokens) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let resp = ui.interact(rect, case_id().with(name), Sense::click());
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(rect, 4.0, t.row_hover);
    }
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), vec2(14.0, 14.0)), icon, t.muted);
    let label = name.to_string();
    resp.widget_info(move || egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
    resp.on_hover_text(name)
}

impl NoteCraftApp {
    /// The pen in hand: the case's, if one of its pens was picked up last, else the rack's.
    pub(super) fn nib_in_hand(&self) -> Nib {
        self.pencil
            .pen_in_hand()
            .or_else(|| self.rack.get(self.nib).or_else(|| self.rack.first()).copied())
            .unwrap_or_else(|| notecraft_ink::rack::new_nib(notecraft_ink::Tool::Pen))
    }

    /// Keeps the case through `ink.pencil_case`, so it is there the next time and in every
    /// notebook. A refusal is said on the status line by `run`.
    fn remember_pencil_case(&mut self) {
        let kept = self.pencil.params();
        let p: Vec<(&str, &str)> = kept.iter().map(|(name, value)| (*name, value.as_str())).collect();
        let _ = self.run("ink.pencil_case", &super::params(&p));
    }

    pub(super) fn pencil_case_edit(&mut self, edit: CaseEdit) {
        match edit {
            CaseEdit::Show(shown) => self.pencil.shown = shown,
            CaseEdit::Add(item) => match self.pencil.add(item) {
                Added::Added => {
                    // Put in, it is shown, so the person sees where it went.
                    self.pencil.shown = true;
                    self.say(crate::tl_id!("ui.pencil_case_added"));
                }
                Added::AlreadyIn => self.say(crate::tl_id!("ui.pencil_case_has_it")),
                Added::Full => self.complain(crate::tl_id!("ui.pencil_case_full")),
            },
            CaseEdit::Remove(i) => self.pencil.remove(i),
            CaseEdit::Move(from, to) => self.pencil.shift(from, to),
            CaseEdit::Use(i) => self.use_from_case(i),
            CaseEdit::SetPen(i, nib) => {
                if let Some(slot @ Item::Pen(_)) = self.pencil.items.get_mut(i) {
                    *slot = Item::Pen(nib);
                }
                // With ink picked up, the pen in hand restyles it, as a rack pen's change does.
                if self.pencil.in_hand == Some(i) && self.pad.as_ref().is_some_and(|pad| pad.holding() > 0) {
                    self.restyle_held_ink();
                }
            }
            CaseEdit::SaveAsNew(i, original) => self.save_as_new_pen(i, original),
            CaseEdit::Fold(folded) => self.pencil.open = !folded,
            CaseEdit::AutoFold(on) => self.pencil.auto_fold = on,
            CaseEdit::Customize => self.pencil_customizing = true,
        }
        self.remember_pencil_case();
    }

    /// Save as New Pen: the case's pen at `i`, changed since its editor opened as `original`,
    /// goes back to how it was, and the pen as it is now goes in at the end and into the hand.
    /// A pen the case already has, or a full case, leaves the case as it is.
    fn save_as_new_pen(&mut self, i: usize, original: Nib) {
        let Some(Item::Pen(now)) = self.pencil.items.get(i).copied() else { return };
        if now == original {
            self.say(crate::tl_id!("ui.pencil_case_has_it"));
            return;
        }
        self.pencil.items[i] = Item::Pen(original);
        match self.pencil.add(Item::Pen(now)) {
            Added::Added => {
                self.pencil.in_hand = Some(self.pencil.items.len() - 1);
                self.say(crate::tl_id!("ui.pencil_case_added"));
            }
            Added::AlreadyIn => {
                self.pencil.in_hand = self.pencil.items.iter().position(|item| *item == Item::Pen(now));
                self.say(crate::tl_id!("ui.pencil_case_has_it"));
            }
            Added::Full => {
                self.pencil.items[i] = Item::Pen(now);
                self.complain(crate::tl_id!("ui.pencil_case_full"));
            }
        }
    }

    /// Picks up the pen or eraser at `i`, takes the shape in hand, or does the command, as its
    /// ribbon button does.
    fn use_from_case(&mut self, i: usize) {
        let Some(item) = self.pencil.items.get(i).copied() else { return };
        match item {
            Item::Pen(_) => {
                self.pencil.in_hand = Some(i);
                if self.pad.as_ref().is_some_and(|pad| pad.holding() > 0) {
                    self.restyle_held_ink();
                } else {
                    self.pointer = Pointer::Draw;
                }
            }
            Item::Shape(shape) => self.ribbon_act(Act::InkPointer(Pointer::Shape(shape))),
            Item::Eraser(eraser) => self.ribbon_act(Act::InkEraser(eraser)),
            Item::Command(command) => self.ribbon_act(command.act()),
        }
        if self.pencil.auto_fold {
            self.pencil.open = false;
        }
    }

    /// The case for `ui.inspect`.
    pub(super) fn pencil_case_state(&self, ctx: &Context) -> serde_json::Value {
        let rect = ctx.data(|d| d.get_temp::<Rect>(case_id().with("rect")));
        serde_json::json!({
            "shown": self.pencil.shown,
            "open": self.pencil.open,
            "vertical": self.pencil.vertical,
            "autoFold": self.pencil.auto_fold,
            "items": pencil_case::write(&self.pencil.items),
            "inHand": self.pencil.in_hand,
            "at": rect.map(|r| [r.min.x, r.min.y]),
            "size": rect.map(|r| [r.width(), r.height()]),
        })
    }

    /// Draws the case over the page, if it is out and a page is open, and returns what its
    /// controls asked for. Moving it is handled here; everything else is an act.
    pub(super) fn pencil_case_float(&mut self, ctx: &Context) -> Vec<Act> {
        let mut acts = Vec::new();
        if !self.pencil.shown || self.editor.is_none() {
            return acts;
        }
        let t = self.tokens;
        let screen = ctx.content_rect();
        let id = case_id();
        let last = ctx.data(|d| d.get_temp::<Rect>(id.with("rect")));
        let size = last.map_or(vec2(FOLDED, FOLDED), |r| r.size());
        // Placed for the first time: over the right of the page, below the ribbon.
        let at = self.pencil.at.unwrap_or_else(|| pos2(screen.max.x - 380.0, screen.min.y + 200.0));
        let at = pencil_case::fit(at, size, screen, self.pencil.edge);

        let (items, open, vertical) = (self.pencil.items.clone(), self.pencil.open, self.pencil.vertical);
        let in_hand = self.nib_in_hand();
        let (pointer, eraser, case_pen) = (self.pointer, self.eraser, self.pencil.in_hand);
        let auto_fold = self.pencil.auto_fold;
        let editing_id = id.with("editing");
        let mut editing = ctx.data(|d| d.get_temp::<usize>(editing_id));
        let mut moved = Vec2::ZERO;
        let mut dropped = false;
        let mut picked: Option<(usize, Rect)> = None;
        let mut reorder: Option<(usize, egui::Pos2)> = None;
        let mut slots: Vec<Rect> = Vec::new();
        // The case's own menus, to be kept above it: pressing on the case raises it, and a menu
        // under it would take no clicks.
        let mut menus: Vec<Id> = Vec::new();

        let area = egui::Area::new(id).order(egui::Order::Foreground).fixed_pos(at).constrain(false).movable(false).show(ctx, |ui| {
            egui::Frame::new()
                .fill(t.panel)
                .stroke(egui::Stroke::new(1.0, t.container_border))
                .corner_radius(8.0)
                .inner_margin(egui::Margin::same(3))
                .shadow(ui.style().visuals.popup_shadow)
                .show(ui, |ui| {
                    if !open {
                        // Folded: one button showing the tool in hand. A tap opens it, a drag moves it.
                        let (rect, resp) = ui.allocate_exact_size(vec2(FOLDED - 6.0, FOLDED - 6.0), Sense::click_and_drag());
                        if resp.hovered() {
                            ui.painter().rect_filled(rect, 6.0, t.row_hover);
                        }
                        match pointer {
                            Pointer::Draw => paint_pen(ui.painter(), rect, in_hand, &t, false),
                            Pointer::Shape(shape) => ribbon::paint_shape_glyph(ui.painter(), rect.shrink(9.0), shape, t.text),
                            Pointer::Erase => ribbon::paint_eraser(ui.painter(), rect.center().x, rect.min.y + 4.0, rect.height() - 8.0, eraser),
                            _ => icons::paint(ui.painter(), rect.shrink(8.0), Icon::Pen, t.muted),
                        }
                        let name = crate::tl_id!("ui.open_pencil_case");
                        resp.widget_info(move || egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
                        let resp = resp.on_hover_text(name);
                        if resp.dragged() {
                            moved += resp.drag_delta();
                        }
                        if resp.drag_stopped() {
                            dropped = true;
                        } else if resp.clicked() {
                            acts.push(Act::PencilCase(CaseEdit::Fold(false)));
                        }
                        return;
                    }
                    // Laid out from the start, so the case is only as wide (or tall) as one tool.
                    let layout = if vertical { egui::Layout::top_down(egui::Align::Min) } else { egui::Layout::left_to_right(egui::Align::Min) };
                    ui.with_layout(layout, |ui| {
                        if vertical {
                            ui.set_max_width(SLOT);
                        } else {
                            ui.set_max_height(SLOT);
                        }
                        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                        // The grip: six dots across the case's end.
                        let grip_size = if vertical { vec2(SLOT, GRIP) } else { vec2(GRIP, SLOT) };
                        let (grip, resp) = ui.allocate_exact_size(grip_size, Sense::drag());
                        let dot = if resp.hovered() || resp.dragged() { t.accent } else { t.muted };
                        for k in 0..6 {
                            let (a, b) = ((k % 2) as f32 - 0.5, (k / 2) as f32 - 1.0);
                            let offset = if vertical { vec2(b * 5.0, a * 5.0) } else { vec2(a * 5.0, b * 5.0) };
                            ui.painter().circle_filled(grip.center() + offset, 1.4, dot);
                        }
                        let name = crate::tl_id!("ui.move_pencil_case");
                        resp.widget_info(move || egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
                        let resp = resp.on_hover_cursor(egui::CursorIcon::Grab).on_hover_text(name);
                        if resp.dragged() {
                            moved += resp.drag_delta();
                        }
                        if resp.drag_stopped() {
                            dropped = true;
                        }

                        if items.is_empty() {
                            ui.add(egui::Label::new(egui::RichText::new(crate::tl_id!("ui.pencil_case_empty")).size(11.0).color(t.muted)).wrap())
                                .on_hover_text(crate::tl_id!("ui.pencil_case_empty"));
                        }
                        // A case longer than the window's edge scrolls, so its grip and buttons stay
                        // on the screen.
                        let room = (if vertical { screen.height() } else { screen.width() } - ENDS).max(SLOT);
                        let scroll =
                            if vertical { egui::ScrollArea::vertical().max_height(room) } else { egui::ScrollArea::horizontal().max_width(room) };
                        scroll.id_salt(id.with("tools")).show(ui, |ui| {
                            ui.with_layout(layout, |ui| {
                                ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
                                for (i, item) in items.iter().copied().enumerate() {
                                    let (rect, resp) = ui.allocate_exact_size(vec2(SLOT, SLOT), Sense::click_and_drag());
                                    slots.push(rect);
                                    let chosen = match item {
                                        Item::Pen(_) => pointer == Pointer::Draw && case_pen == Some(i),
                                        Item::Shape(s) => pointer == Pointer::Shape(s),
                                        Item::Eraser(e) => pointer == Pointer::Erase && eraser == e,
                                        Item::Command(Command::Lasso) => pointer == Pointer::Lasso,
                                        Item::Command(Command::PanningHand) => pointer == Pointer::Pan,
                                        Item::Command(_) => false,
                                    };
                                    let painter = ui.painter_at(rect);
                                    if resp.dragged() {
                                        painter.rect_stroke(rect, 5.0, egui::Stroke::new(1.5, t.accent), egui::StrokeKind::Inside);
                                    } else if chosen {
                                        painter.rect_filled(rect, 5.0, crate::theme::mix(t.panel, t.accent, 0.12));
                                        painter.rect_stroke(rect, 5.0, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
                                    } else if resp.hovered() {
                                        painter.rect_filled(rect, 5.0, t.row_hover);
                                    }
                                    paint_item(&painter, rect, item, &t);
                                    let name = item_name(item);
                                    let label = name.clone();
                                    resp.widget_info(move || egui::WidgetInfo::selected(egui::WidgetType::Button, true, chosen, label.clone()));
                                    let resp = resp.on_hover_text(name);
                                    if resp.drag_stopped() {
                                        if let Some(at) = ui.ctx().pointer_latest_pos().or_else(|| ui.ctx().pointer_interact_pos()) {
                                            reorder = Some((i, at));
                                        }
                                    } else if resp.clicked() {
                                        if let (true, Item::Pen(nib)) = (chosen, item) {
                                            // The pen in hand, tapped again: its kind, thickness and
                                            // colour, and the pen as it was then, for Save as New Pen.
                                            editing = if editing == Some(i) { None } else { Some(i) };
                                            ui.ctx().data_mut(|d| d.insert_temp(id.with("original"), nib));
                                        } else {
                                            editing = None;
                                            acts.push(Act::PencilCase(CaseEdit::Use(i)));
                                        }
                                    }
                                    if editing == Some(i) {
                                        picked = Some((i, rect));
                                    }
                                    menus.push(egui::Popup::default_response_id(&resp));
                                    crate::floating::row_menu(&resp, |ui| {
                                        if ui.button(crate::tl_id!("ui.remove_from_pencil_case")).clicked() {
                                            acts.push(Act::PencilCase(CaseEdit::Remove(i)));
                                            ui.close();
                                        }
                                    });
                                }
                            });
                        });

                        // The +: pens of any kind and colour, shapes, erasers and commands, put
                        // in without leaving the page. It opens beside a standing case and under a
                        // lying one.
                        let plus = if vertical { vec2(SLOT, 30.0) } else { vec2(30.0, SLOT) };
                        let add = icon_button(ui, plus, Icon::Plus, crate::tl_id!("ui.pencil_case_add_tools"), &t);
                        menus.push(egui::Popup::default_response_id(&add));
                        let beside = if vertical {
                            [egui::RectAlign::RIGHT_START, egui::RectAlign::LEFT_START]
                        } else {
                            [egui::RectAlign::BOTTOM_START, egui::RectAlign::TOP_START]
                        };
                        egui::Popup::from_toggle_button_response(&add)
                            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                            .align(beside[0])
                            .align_alternatives(&beside)
                            .width(PANEL)
                            .show(|ui| {
                                ui.set_width(PANEL);
                                for edit in tools_panel(ui, &items, false, &t) {
                                    if edit == CaseEdit::Customize {
                                        ui.close();
                                    }
                                    acts.push(Act::PencilCase(edit));
                                }
                            });

                        let small = if vertical { vec2(SLOT, 24.0) } else { vec2(24.0, SLOT) };
                        let options = icon_button(ui, small, Icon::Bars, crate::tl_id!("ui.pencil_case_options"), &t);
                        menus.push(egui::Popup::default_response_id(&options));
                        egui::Popup::menu(&options).show(|ui| {
                            let mut fold = auto_fold;
                            if ui.checkbox(&mut fold, crate::tl_id!("ui.pencil_case_fold_after_use")).changed() {
                                acts.push(Act::PencilCase(CaseEdit::AutoFold(fold)));
                            }
                            if ui.button(crate::tl_id!("ui.customize_pencil_case")).clicked() {
                                acts.push(Act::PencilCase(CaseEdit::Customize));
                                ui.close();
                            }
                            if ui.button(crate::tl_id!("ui.hide_pencil_case")).clicked() {
                                acts.push(Act::PencilCase(CaseEdit::Show(false)));
                                ui.close();
                            }
                        });
                        if icon_button(ui, small, Icon::Minus, crate::tl_id!("ui.fold_pencil_case"), &t).clicked() {
                            acts.push(Act::PencilCase(CaseEdit::Fold(true)));
                        }
                    });
                });
        });
        let rect = area.response.rect;
        for menu in menus.into_iter().filter(|m| egui::Popup::is_id_open(ctx, *m)) {
            ctx.memory_mut(|m| m.areas_mut().move_to_top(egui::LayerId::new(egui::Order::Foreground, menu)));
        }
        ctx.data_mut(|d| d.insert_temp(id.with("rect"), rect));

        // A tool dragged along the case goes where it was let go, among the others.
        if let Some((from, to)) = reorder {
            let along = |p: egui::Pos2| if vertical { p.y } else { p.x };
            let place = slots.iter().enumerate().filter(|(j, slot)| *j != from && along(slot.center()) < along(to)).count();
            if place != from {
                acts.push(Act::PencilCase(CaseEdit::Move(from, place)));
            }
        }

        // The case's pen being changed: its kind, thickness and colour beside it, each change made
        // at once, and Save as New Pen to keep the change as a pen of its own instead.
        if let Some((i, under)) = picked
            && let Some(Item::Pen(nib)) = items.get(i).copied()
        {
            let original = ctx.data(|d| d.get_temp::<Nib>(id.with("original"))).unwrap_or(nib);
            let spot = if vertical { under.right_top() + vec2(6.0, 0.0) } else { under.left_bottom() + vec2(0.0, 6.0) };
            crate::floating::note_list_open(ctx);
            let popup = egui::Area::new(id.with("pen")).order(egui::Order::Foreground).fixed_pos(spot).constrain(true).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(PANEL);
                    if let Some(look) = pen_maker(ui, nib, &t) {
                        acts.push(Act::PencilCase(CaseEdit::SetPen(i, look)));
                    }
                    ui.add_space(6.0);
                    let save =
                        ui.add_enabled(nib != original, egui::Button::new(crate::tl_id!("ui.save_as_new_pen")).min_size(vec2(PANEL - 16.0, 28.0)));
                    if save.clicked() {
                        acts.push(Act::PencilCase(CaseEdit::SaveAsNew(i, original)));
                        editing = None;
                    }
                });
            });
            // A tap anywhere but the popup or the pen puts it away, and so does Escape. The tap is
            // read from the release, as the ribbon's popups read it (issue #666).
            let tapped = ctx.input(|i| {
                i.pointer.any_click().then(|| {
                    i.events.iter().rev().find_map(|e| match e {
                        egui::Event::PointerButton { pos, pressed: false, .. } => Some(*pos),
                        _ => None,
                    })
                })
            });
            ctx.memory_mut(|m| m.areas_mut().move_to_top(popup.response.layer_id));
            let away = tapped.flatten().is_some_and(|p| !popup.response.rect.contains(p) && !under.contains(p));
            if away || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                editing = None;
            }
        }

        ctx.data_mut(|d| {
            if let Some(i) = editing {
                d.insert_temp(editing_id, i);
            } else {
                d.remove::<usize>(editing_id);
            }
        });

        // Moved, it follows the pointer; let go, it settles against an edge it is near.
        self.pencil.at = Some(at + moved);
        if moved != Vec2::ZERO {
            self.pencil.edge = None;
        }
        if dropped {
            let (placed, upright, edge) = pencil_case::settle(at + moved, rect.size(), screen, self.pencil.vertical);
            self.pencil.at = Some(placed);
            self.pencil.vertical = upright;
            self.pencil.edge = edge;
            self.remember_pencil_case();
        }
        acts
    }

    /// Customize Pencil Case: what is in the case, in order, dragged into another order or taken
    /// out from its own menu; and under it the same tabs as the + panel, with every command a
    /// case can hold. Every change is made at once, so there is nothing to save or cancel.
    pub(super) fn customize_pencil_case_window(&mut self, ctx: &Context) {
        if !self.pencil_customizing {
            return;
        }
        let tokens = self.tokens;
        let items = self.pencil.items.clone();
        let mut edits = Vec::new();
        let mut close = false;
        let backdrop = modal_backdrop(ctx, "customize-pencil-case-backdrop");
        egui::Window::new(crate::tl_id!("ui.customize_pencil_case_title"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .default_width(480.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(modal_frame(&tokens))
            .show(ctx, |ui| {
                stay_above(ui, backdrop);
                ui.set_width(480.0);
                modal_title(ui, &tokens, crate::tl_id!("ui.customize_pencil_case_title"));
                ui.label(egui::RichText::new(crate::tl_id!("ui.customize_pencil_case_about")).size(11.5).color(tokens.muted));
                ui.add_space(6.0);
                heading(ui, crate::tl_id!("ui.in_the_pencil_case"), &tokens);
                if let Some(edit) = case_strip(ui, &items, &tokens) {
                    edits.push(edit);
                }
                ui.add_space(6.0);
                // A short screen scrolls.
                let tall = (ctx.content_rect().height() * 0.55).max(160.0);
                egui::ScrollArea::vertical().id_salt("pencil-case-tools").min_scrolled_height(tall.min(420.0)).max_height(tall).show(ui, |ui| {
                    edits.extend(tools_panel(ui, &items, true, &tokens));
                });
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if modal_button(ui, &tokens, crate::tl_id!("ui.close"), true).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        close = true;
                    }
                });
            });
        for edit in edits {
            self.pencil_case_edit(edit);
        }
        if close {
            self.pencil_customizing = false;
        }
    }
}
