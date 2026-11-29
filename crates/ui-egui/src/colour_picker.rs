//! A reusable colour picker, styled after Word's Colors dialog: a movable window with a Standard tab
//! (a hexagon colour wheel and a grey strip, with New and Current previews) and a Custom tab (the
//! picker), with OK and Cancel. Any control that needs a colour uses this window.

use crate::theme::Tokens;
use egui::color_picker::{Alpha, color_picker_color32};
use egui::{Color32, Context, Id, Pos2, Sense, Shape, Stroke, Ui, vec2};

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

/// Rings of hexagons around the white centre of the wheel (Word's Colors dialog: 6 rings).
const WHEEL_RINGS: i32 = 6;
/// The distance from a hexagon's centre to its corners, in points, sized to the Colors dialog.
const HEX: f32 = 11.0;
/// The window's size, as the Colors dialog in Word.
const WINDOW_SIZE: (f32, f32) = (445.0, 385.0);
/// A grey strip cell, and the gap between cells.
const GREY_CELL: f32 = 20.0;
const GREY_GAP: f32 = 4.0;
/// The New and Current preview boxes.
const PREVIEW_SIZE: (f32, f32) = (62.0, 72.0);
/// OK and Cancel.
const BUTTON_SIZE: (f32, f32) = (62.0, 24.0);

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

/// A colour from hue (degrees), saturation and lightness, each in 0 to 1 (hue in degrees).
fn hsl(hue: f32, saturation: f32, lightness: f32) -> Color32 {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let sector = hue.rem_euclid(360.0) / 60.0;
    let x = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (r, g, b) = match sector as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let m = lightness - chroma / 2.0;
    let channel = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(channel(r), channel(g), channel(b))
}

/// The hexagon cells of the wheel, in axial coordinates (q, r), within `WHEEL_RINGS` of the centre.
fn wheel_cells() -> Vec<(i32, i32)> {
    let mut cells = Vec::new();
    for q in -WHEEL_RINGS..=WHEEL_RINGS {
        for r in -WHEEL_RINGS..=WHEEL_RINGS {
            if (q + r).abs() <= WHEEL_RINGS {
                cells.push((q, r));
            }
        }
    }
    cells
}

/// Where a wheel cell's centre is, for a pointy-top honeycomb around `origin`.
fn cell_centre(origin: Pos2, q: i32, r: i32) -> Pos2 {
    let x = HEX * 3f32.sqrt() * (q as f32 + r as f32 / 2.0);
    let y = HEX * 1.5 * r as f32;
    origin + vec2(x, y)
}

/// The colour of a wheel cell: the hue by its angle from the centre, the saturation by its ring.
fn cell_colour(q: i32, r: i32) -> Color32 {
    let ring = q.abs().max(r.abs()).max((q + r).abs());
    if ring == 0 {
        return Color32::WHITE;
    }
    let dist = ring as f32 / WHEEL_RINGS as f32;
    let x = q as f32 + r as f32 / 2.0;
    let y = r as f32 * 3f32.sqrt() / 2.0;
    hsl(y.atan2(x).to_degrees(), dist, 0.5 + 0.35 * (1.0 - dist))
}

/// The hexagon colour wheel: a click takes the clicked cell's colour into `colour`.
fn hex_wheel(ui: &mut Ui, colour: &mut Color32) {
    let (rect, resp) = ui.allocate_exact_size(vec2(260.0, 250.0), Sense::click());
    let origin = rect.center();
    let painter = ui.painter_at(rect);
    let cells = wheel_cells();
    for &(q, r) in &cells {
        let centre = cell_centre(origin, q, r);
        let points: Vec<Pos2> = (0..6)
            .map(|k| {
                let angle = (90.0 + 60.0 * k as f32).to_radians();
                centre + vec2(angle.cos(), angle.sin()) * (HEX * 0.94)
            })
            .collect();
        painter.add(Shape::convex_polygon(points, cell_colour(q, r), Stroke::NONE));
    }
    if resp.clicked()
        && let Some(pointer) = resp.interact_pointer_pos()
    {
        let nearest = cells.iter().map(|&(q, r)| (cell_colour(q, r), cell_centre(origin, q, r).distance(pointer))).min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((picked, dist)) = nearest
            && dist < HEX
        {
            *colour = picked;
        }
    }
}

/// The grey strip under the wheel: white through black in 11 steps, a click takes the grey into `colour`.
fn grey_strip(ui: &mut Ui, colour: &mut Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(GREY_GAP, 0.0);
        for step in 0..11 {
            let lightness = 1.0 - step as f32 / 10.0;
            let grey = Color32::from_gray((lightness * 255.0).round() as u8);
            let (rect, resp) = ui.allocate_exact_size(vec2(GREY_CELL, GREY_CELL), Sense::click());
            ui.painter().rect_filled(rect, 0.0, grey);
            if resp.clicked() {
                *colour = grey;
            }
        }
    });
}

/// A box that shows a colour, with its caption above. The lower half of the box is white, as in
/// Word's Current preview, so an unchanged colour is easy to see against the new one.
fn preview(ui: &mut Ui, caption: &str, colour: Color32, t: &Tokens) {
    ui.label(caption);
    let (rect, _) = ui.allocate_exact_size(vec2(PREVIEW_SIZE.0, PREVIEW_SIZE.1), Sense::hover());
    let mid = rect.center().y;
    let top = egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x, mid));
    ui.painter().rect_filled(top, 0.0, colour);
    ui.painter().rect_filled(egui::Rect::from_min_max(egui::pos2(rect.min.x, mid), rect.max), 0.0, Color32::WHITE);
    ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, t.text), egui::StrokeKind::Inside);
}

/// A movable window holding the picker with Standard and Custom tabs, and OK and Cancel. `colour`
/// is edited in place. The window keeps its place, so it can be moved out of the way.
pub fn window(ctx: &Context, title: &str, colour: &mut Color32, tokens: &Tokens) -> Outcome {
    let mut outcome = Outcome::Pending;
    let mut open = true;
    let tab_id = Id::new("colour-picker-tab");
    let original_id = Id::new("colour-picker-original");
    let mut tab = ctx.data(|d| d.get_temp::<Tab>(tab_id)).unwrap_or(Tab::Standard);
    // The colour the picker opened with: the "Current" preview.
    let original = match ctx.data(|d| d.get_temp::<Color32>(original_id)) {
        Some(original) => original,
        None => {
            ctx.data_mut(|d| d.insert_temp(original_id, *colour));
            *colour
        }
    };
    egui::Window::new(egui::RichText::new(title).size(12.0).strong())
        .id(Id::new("colour-picker-window"))
        // Above the page and the ribbon, like the app's other dialogs, so no content can cover it.
        .order(egui::Order::Foreground)
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .default_pos(ctx.content_rect().center() - vec2(WINDOW_SIZE.0 / 2.0, WINDOW_SIZE.1 / 2.0))
        .fixed_size(vec2(WINDOW_SIZE.0, WINDOW_SIZE.1))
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
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| match tab {
                    Tab::Standard => {
                        hex_wheel(ui, colour);
                        ui.add_space(4.0);
                        grey_strip(ui, colour);
                    }
                    Tab::Custom => {
                        show(ui, colour);
                    }
                });
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    preview(ui, crate::tl_id!("ui.colour_new"), *colour, tokens);
                    ui.add_space(8.0);
                    preview(ui, crate::tl_id!("ui.colour_current"), original, tokens);
                });
            });
            ui.add_space(6.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let size = vec2(BUTTON_SIZE.0, BUTTON_SIZE.1);
                if ui.add_sized(size, egui::Button::new(crate::tl_id!("ui.cancel"))).clicked() {
                    outcome = Outcome::Cancel;
                }
                if ui.add_sized(size, egui::Button::new(crate::tl_id!("ui.ok"))).clicked() {
                    outcome = Outcome::Apply(*colour);
                }
            });
        });
    ctx.data_mut(|d| d.insert_temp(tab_id, tab));
    if !open && outcome == Outcome::Pending {
        outcome = Outcome::Cancel;
    }
    if outcome != Outcome::Pending {
        ctx.data_mut(|d| d.remove::<Color32>(original_id));
    }
    outcome
}
