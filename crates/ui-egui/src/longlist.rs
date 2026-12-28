//! A long list in a dialog, of which only the rows in view are drawn.
//!
//! Every section of a large notebook, or every page somebody changed, is thousands of rows: each
//! was laid out in every frame the dialog was open. Rows out of view leave the room they take.

use crate::navrows::to_draw;
use egui::{Id, Response, Sense, Ui, WidgetInfo, WidgetType, vec2};
use std::sync::Arc;

#[derive(Clone, Default)]
struct Known {
    /// How much room each row took when it was last drawn, with the space after it; zero before.
    rooms: Vec<f32>,
    /// The controls that were drawn, each with its row, to find the one with the keyboard.
    drawn: Vec<(Id, usize)>,
}

/// Draws the rows of a list of `count` in `ui`, inside its scroll area. `draw` draws one row, as
/// one item of `ui`, and gives its control; `heard` is what a screen reader is told of a row that
/// is not drawn, and the words that describe it. Gives the row a screen reader chose without it being in view.
pub fn show(
    ui: &mut Ui,
    count: usize,
    focusable: impl Fn(usize) -> bool,
    heard: impl Fn(usize) -> (WidgetInfo, Option<String>),
    mut draw: impl FnMut(&mut Ui, usize) -> Option<Response>,
) -> Option<usize> {
    let ctx = ui.ctx().clone();
    let id = ui.id().with(("long-list", ctx.viewport_id()));
    let quiet_id = |row: usize| id.with(("row", row));
    let known = ctx.data(|d| d.get_temp::<Arc<Known>>(id)).unwrap_or_default();
    let mut rooms = known.rooms.clone();
    rooms.resize(count, 0.0);
    // A row not drawn yet is taken to be as tall as one that was.
    let typical = rooms.iter().copied().find(|room| *room > 0.0).unwrap_or(ui.spacing().interact_size.y + ui.spacing().item_spacing.y);
    let mut starts = Vec::with_capacity(count + 1);
    let mut at = 0.0;
    starts.push(at);
    for room in &rooms {
        at += if *room > 0.0 { *room } else { typical };
        starts.push(at);
    }
    let focused = ctx.memory(|m| m.focused());
    let quiet = focused.filter(|_| ctx.accesskit_on()).and_then(|focused| (0..count).find(|row| quiet_id(*row) == focused));
    let current = known.drawn.iter().find(|(id, _)| Some(*id) == focused).map(|(_, row)| *row).or(quiet);
    // Tab and Shift+Tab skip headings. Keep the stops on both sides and at both ends,
    // however many headings lie between them.
    let stop = |row: &usize| focusable(*row);
    let mut keep = Vec::new();
    keep.extend((0..count).find(stop));
    keep.extend((0..count).rfind(stop));
    if let Some(row) = current.filter(|row| *row < count) {
        keep.push(row);
        keep.extend((0..row).rfind(stop));
        keep.extend((row + 1..count).find(stop));
    }
    let (top, view) = (ui.cursor().min.y, ui.clip_rect().y_range());
    let read_out = ctx.accesskit_on();
    let (mut next, mut chosen, mut drawn) = (0, None, Vec::new());
    for run in to_draw(&starts, view.min - top, view.max - top, &keep).into_iter().chain(std::iter::once(count..count)) {
        let spacing = ui.spacing().item_spacing.y;
        if read_out {
            for row in next..run.start {
                let (_, rect) = ui.allocate_space(vec2(ui.available_width(), starts[row + 1] - starts[row] - spacing));
                let (info, about) = heard(row);
                // A heading is read, not gone to.
                let sense = if info.role == WidgetType::Label { Sense::hover() } else { Sense::click() };
                let resp = ui.interact(rect, quiet_id(row), sense);
                resp.widget_info(|| info.clone());
                if let Some(about) = about {
                    ctx.accesskit_node_builder(resp.id, |node| node.set_description(about));
                }
                if resp.clicked() {
                    chosen = Some(row);
                }
            }
        } else if run.start > next {
            ui.allocate_space(vec2(ui.available_width(), starts[run.start] - starts[next] - spacing));
            // Each row counts one in egui's own numbering, which names the controls in it.
            ui.skip_ahead_auto_ids(run.start - next - 1);
        }
        for row in run.clone() {
            let before = ui.cursor().min.y;
            let resp = draw(ui, row);
            rooms[row] = ui.cursor().min.y - before;
            if let Some(resp) = resp {
                // The keyboard came to the row before it was drawn: it is brought into view.
                if quiet == Some(row) {
                    resp.request_focus();
                    resp.scroll_to_me(None);
                }
                drawn.push((resp.id, row));
            }
        }
        next = run.end;
    }
    ctx.data_mut(|d| d.insert_temp(id, Arc::new(Known { rooms, drawn })));
    chosen
}

/// Whether what is drawn is told to a screen reader too.
pub trait AccessKitOn {
    fn accesskit_on(&self) -> bool;
}

impl AccessKitOn for egui::Context {
    fn accesskit_on(&self) -> bool {
        // The window's own node, which there always is when there are any.
        self.accesskit_node_builder(egui::accesskit_root_id(), |_| ()).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const VIEW: f32 = 200.0;

    /// One frame of a list of a thousand buttons in a scroll area. Gives the rows drawn.
    fn frame(ctx: &egui::Context, events: Vec<egui::Event>, tall: bool) -> Vec<usize> {
        let drawn = RefCell::new(Vec::new());
        let input =
            egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(300.0, 400.0))), events, ..Default::default() };
        ctx.run_ui(input, |ui| {
            drawn.borrow_mut().clear();
            egui::ScrollArea::vertical().max_height(VIEW).show(ui, |ui| {
                let heard = |row: usize| (WidgetInfo::labeled(WidgetType::Button, true, format!("Row {row}")), None);
                let focusable = |_| true;
                let chosen = show(ui, 1000, focusable, heard, |ui, row| {
                    drawn.borrow_mut().push(row);
                    let height = if tall && row % 2 == 0 { 40.0 } else { 20.0 };
                    Some(ui.add_sized(vec2(100.0, height), egui::Button::new(format!("Row {row}"))))
                });
                assert_eq!(chosen, None);
                ui.data_mut(|d| d.insert_temp(Id::new("height"), ui.min_rect().height()));
            });
        })
        .drop_without_applying_deltas();
        drawn.into_inner()
    }

    fn tab() -> Vec<egui::Event> {
        let event = |pressed| egui::Event::Key { key: egui::Key::Tab, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE };
        vec![event(true), event(false)]
    }

    #[test]
    fn only_the_rows_in_view_are_drawn_and_the_others_keep_their_room() {
        let ctx = egui::Context::default();
        let mut drawn = Vec::new();
        for _ in 0..4 {
            drawn = frame(&ctx, Vec::new(), false);
        }
        assert!(drawn.len() < 40, "{} rows drawn", drawn.len());
        assert!(drawn.contains(&0) && drawn.contains(&5) && !drawn.contains(&500));
        let spacing = ctx.global_style().spacing.item_spacing.y;
        let height: f32 = ctx.data(|d| d.get_temp(Id::new("height"))).expect("height");
        assert!((height - (1000.0 * (20.0 + spacing) - spacing)).abs() < 1.0, "{height}");
    }

    #[test]
    fn the_keyboard_goes_on_to_rows_that_were_out_of_view() {
        for tall in [false, true] {
            let ctx = egui::Context::default();
            for _ in 0..3 {
                frame(&ctx, Vec::new(), tall);
            }
            let mut focused = std::collections::HashSet::new();
            for _ in 0..60 {
                frame(&ctx, tab(), tall);
                for _ in 0..2 {
                    frame(&ctx, Vec::new(), tall);
                }
                focused.insert(ctx.memory(|m| m.focused()).expect("a row has the keyboard"));
            }
            assert_eq!(focused.len(), 60, "each Tab came to a row of its own");
        }
    }
}
