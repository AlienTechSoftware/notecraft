//! Draw > Pencil Case in the window: the case floating over the page, the colours and thicknesses
//! of a pen in it, Customize Pencil Case, and what each of its acts does.
//!
//! The case is an area in front of the page, so a press on it is never ink: the page lays ink
//! down only where nothing is in front of it. It is drawn with the ribbon, so it is there when
//! the ribbon is folded away in Full Page View, and its tools ask for the same acts as the
//! ribbon's.

use super::{NoteCraftApp, modal_backdrop, modal_button, modal_frame, modal_title, stay_above};
use crate::icons::{self, Icon};
use crate::pencil_case::{self, Added, Item};
use crate::ribbon::{self, Act, CaseEdit, Pointer};
use crate::ribbon_custom::Command;
use crate::theme::Tokens;
use egui::{Context, Id, Rect, Sense, Vec2, pos2, vec2};
use notecraft_ink::rack::Nib;

/// One tool's place in the case.
const SLOT: f32 = 38.0;
/// How thick the grip the case is moved by is.
const GRIP: f32 = 16.0;
/// The folded case: one button.
const FOLDED: f32 = 40.0;

fn case_id() -> Id {
    Id::new("pencil-case")
}

/// What a thing in the case is called: its own name, and that it is the case's, so it is told
/// apart from the same tool on the ribbon.
fn item_name(item: Item) -> String {
    let name = match item {
        Item::Pen(nib) => crate::i18n::format_message_id(
            "ui.tool_colour",
            &[("tool", crate::tl!(nib.tool.label())), ("colour", crate::tl!(ribbon::swatch_name(nib.colour)))],
        ),
        Item::Eraser(eraser) => crate::tl!(eraser.label()).to_string(),
        Item::Command(command) => command.label().to_string(),
    };
    crate::i18n::format_message_id("ui.pencil_case_item", &[("item", &name)])
}

/// Draws a thing in the case: a pen as the rack draws it, an eraser or a command as its icon.
fn paint_item(painter: &egui::Painter, rect: Rect, item: Item, t: &Tokens) {
    match item {
        Item::Pen(nib) => paint_pen(painter, rect, nib, t),
        Item::Eraser(_) => icons::paint(painter, rect.shrink(9.0), Icon::Eraser, t.text),
        Item::Command(command) => icons::paint(painter, rect.shrink(9.0), command.icon(), t.text),
    }
}

/// A pen as the rack draws it, and under it a short stroke in its ink, so its colour reads at this
/// size as it does on the rack. On a dark panel black ink is shown light, as a dark page shows it.
fn paint_pen(painter: &egui::Painter, rect: Rect, nib: Nib, t: &Tokens) {
    let stand = Rect::from_min_max(rect.min + vec2(4.0, -6.0), rect.max - vec2(4.0, 6.0));
    ribbon::paint_tool(painter, stand, nib.tool, nib.colour, 0.0);
    let dark = crate::theme::luminance(t.panel) < crate::inkpad::DARK_PAGE;
    let ink = crate::inkpad::shown_colour(nib.colour, dark);
    let y = rect.max.y - 4.0;
    let width = nib.width().clamp(2.0, 4.0);
    painter.line_segment(
        [egui::pos2(rect.min.x + 7.0, y), egui::pos2(rect.max.x - 7.0, y)],
        egui::Stroke::new(width, egui::Color32::from_rgb(ink.0, ink.1, ink.2)),
    );
}

/// A small square button drawn with one of NoteCraft's icons, named `name`.
fn icon_button(ui: &mut egui::Ui, size: Vec2, icon: Icon, name: &str, t: &Tokens) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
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
            CaseEdit::Fold(folded) => self.pencil.open = !folded,
            CaseEdit::AutoFold(on) => self.pencil.auto_fold = on,
            CaseEdit::Customize => self.pencil_customizing = true,
        }
        self.remember_pencil_case();
    }

    /// Picks up the pen or eraser at `i`, or does the command, as its ribbon button does.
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
                            Pointer::Draw => paint_pen(ui.painter(), rect, in_hand, &t),
                            Pointer::Erase => icons::paint(ui.painter(), rect.shrink(8.0), Icon::Eraser, t.text),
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
                        for (i, item) in items.iter().copied().enumerate() {
                            let (rect, resp) = ui.allocate_exact_size(vec2(SLOT, SLOT), Sense::click_and_drag());
                            slots.push(rect);
                            let chosen = match item {
                                Item::Pen(_) => pointer == Pointer::Draw && case_pen == Some(i),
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
                                if chosen && matches!(item, Item::Pen(_)) {
                                    // The pen in hand, tapped again: its colours and thicknesses.
                                    editing = if editing == Some(i) { None } else { Some(i) };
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

        // The case's pen being changed: its colours and thicknesses beside it.
        if let Some((i, under)) = picked
            && let Some(Item::Pen(nib)) = items.get(i).copied()
        {
            let spot = if vertical { under.right_top() + vec2(6.0, 0.0) } else { under.left_bottom() + vec2(0.0, 6.0) };
            let popup = egui::Area::new(id.with("pen")).order(egui::Order::Foreground).fixed_pos(spot).constrain(true).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(196.0);
                    if let Some(look) = ribbon::nib_look(ui, nib, &t) {
                        acts.push(Act::PencilCase(CaseEdit::SetPen(i, look)));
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

    /// Customize Pencil Case: every command a case can hold, ticked when it is in it. A tick puts
    /// one in at once and taking it off takes it out, so there is nothing to save or cancel.
    pub(super) fn customize_pencil_case_window(&mut self, ctx: &Context) {
        if !self.pencil_customizing {
            return;
        }
        let tokens = self.tokens;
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
                modal_title(ui, &tokens, crate::tl_id!("ui.customize_pencil_case_title"));
                ui.label(egui::RichText::new(crate::tl_id!("ui.customize_pencil_case_about")).size(11.5).color(tokens.muted));
                ui.add_space(6.0);
                // Two columns, so every command shows at once in a usual window; a short screen
                // scrolls.
                let tall = (ctx.content_rect().height() * 0.6).max(160.0);
                egui::ScrollArea::vertical().id_salt("pencil-case-commands").min_scrolled_height(tall.min(420.0)).max_height(tall).show(ui, |ui| {
                    egui::Grid::new("pencil-case-command-grid").num_columns(2).show(ui, |ui| {
                        for (n, command) in Command::ALL.into_iter().enumerate() {
                            let at = self.pencil.items.iter().position(|i| *i == Item::Command(command));
                            let mut on = at.is_some();
                            if ui.checkbox(&mut on, command.label()).changed() {
                                edits.push(match at {
                                    Some(i) => CaseEdit::Remove(i),
                                    None => CaseEdit::Add(Item::Command(command)),
                                });
                            }
                            if n % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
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
