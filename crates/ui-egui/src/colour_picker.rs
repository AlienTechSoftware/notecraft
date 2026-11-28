//! A reusable colour picker: a movable window with two tabs, Standard (the palette grid) and Custom
//! (the picker), with OK and Cancel. Any control that needs a colour uses this window.

use crate::textcolour;
use crate::theme::Tokens;
use egui::color_picker::{Alpha, color_picker_color32};
use egui::{Color32, Context, Id, Sense, Ui, vec2};

/// What the picker window did this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Still open; the colour may have changed.
    Pending,
    /// OK was pressed with this colour.
    Apply(Color32),
    /// Cancel was pressed, or the window was closed.
    Cancel,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Standard,
    Custom,
}

/// The custom picker: a saturation and brightness square, a hue bar and the value fields. Returns
/// true when the colour changed.
pub fn show(ui: &mut Ui, colour: &mut Color32) -> bool {
    color_picker_color32(ui, colour, Alpha::Opaque)
}

/// A swatch that opens the picker in a popup: the one control every colour button uses, the OCR
/// lab's line colours too. Returns the swatch's response; `changed()` is true when the colour changed.
pub fn edit_button(ui: &mut Ui, colour: &mut Color32) -> egui::Response {
    egui::color_picker::color_edit_button_srgba(ui, colour, Alpha::Opaque)
}

/// The hex text of a colour, as `#rrggbb`.
pub fn hex(colour: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", colour.r(), colour.g(), colour.b())
}

/// The Standard tab: the theme grid, then the standard row, as in OneNote. Clicking a swatch takes
/// its colour into `colour`.
fn standard_grid(ui: &mut Ui, colour: &mut Color32, t: &Tokens) {
    let mut rows = textcolour::theme_colour_grid();
    rows.push(textcolour::font_colours().iter().skip(1).map(|(_, hex)| (*hex).to_owned()).collect());
    egui::Grid::new("colour-picker-standard").spacing(vec2(3.0, 3.0)).min_col_width(16.0).min_row_height(16.0).show(ui, |ui| {
        for row in rows {
            for hex in row {
                let (r, swatch) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
                let fill = textcolour::parse(&hex).unwrap_or(t.text);
                ui.painter().rect_filled(r, 2.0, fill);
                if swatch.hovered() {
                    ui.painter().rect_stroke(r, 2.0, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
                }
                if swatch.clicked()
                    && let Some(c) = textcolour::parse(&hex)
                {
                    *colour = c;
                }
            }
            ui.end_row();
        }
    });
}

/// A movable window holding the picker with Standard and Custom tabs, and OK and Cancel. `colour`
/// is edited in place. The window keeps its place, so it can be moved out of the way.
pub fn window(ctx: &Context, title: &str, colour: &mut Color32, tokens: &Tokens) -> Outcome {
    let mut outcome = Outcome::Pending;
    let mut open = true;
    let tab_id = Id::new("colour-picker-tab");
    let mut tab = ctx.data(|d| d.get_temp::<Tab>(tab_id)).unwrap_or(Tab::Standard);
    egui::Window::new(egui::RichText::new(title).size(12.0).strong())
        .id(Id::new("colour-picker-window"))
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .default_pos(ctx.content_rect().center() - vec2(160.0, 180.0))
        .frame(crate::app::modal_frame(tokens))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.selectable_label(tab == Tab::Standard, crate::tl_id!("ui.colour_standard_tab")).clicked() {
                    tab = Tab::Standard;
                }
                if ui.selectable_label(tab == Tab::Custom, crate::tl_id!("ui.colour_custom_tab")).clicked() {
                    tab = Tab::Custom;
                }
            });
            ui.add_space(4.0);
            match tab {
                Tab::Standard => standard_grid(ui, colour, tokens),
                Tab::Custom => {
                    show(ui, colour);
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(crate::tl_id!("ui.ok")).clicked() {
                    outcome = Outcome::Apply(*colour);
                }
                if ui.button(crate::tl_id!("ui.cancel")).clicked() {
                    outcome = Outcome::Cancel;
                }
            });
        });
    ctx.data_mut(|d| d.insert_temp(tab_id, tab));
    if !open && outcome == Outcome::Pending {
        outcome = Outcome::Cancel;
    }
    outcome
}
