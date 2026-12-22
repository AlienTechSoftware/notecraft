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

/// The picker's own header: the title in small type on the theme's band, with a close mark. Its
/// clicks close the picker; the area takes a drag on it, so the picker moves.
fn header(ui: &mut Ui, title: &str, t: &Tokens, close: &mut bool) {
    egui::Frame::NONE.fill(t.band).inner_margin(egui::Margin::symmetric(10, 4)).show(ui, |ui| {
        ui.set_width(WINDOW_SIZE.0 - 20.0);
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(title).size(12.0).strong().color(t.band_text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (rect, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
                let ink = if resp.hovered() { t.accent } else { t.band_text };
                let r = rect.shrink(5.0);
                ui.painter().line_segment([r.left_top(), r.right_bottom()], Stroke::new(1.5, ink));
                ui.painter().line_segment([r.right_top(), r.left_bottom()], Stroke::new(1.5, ink));
                if resp.clicked() {
                    *close = true;
                }
            });
        });
    });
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
fn hex_wheel(ui: &mut Ui, colour: &mut Color32, t: &Tokens) {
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
        let fill = if q == 0 && r == 0 { Color32::WHITE } else { cell_colour(q, r) };
        // The colour in use is outlined in the accent colour, so it can be found in the wheel.
        let edge = if fill == *colour { Stroke::new(2.0, t.accent) } else { Stroke::NONE };
        painter.add(Shape::convex_polygon(points, fill, edge));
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
    ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, t.container_border), egui::StrokeKind::Inside);
}

/// Saturation and value square and the hue bar, sized as Word's Custom tab.
const SV_SIZE: (f32, f32) = (280.0, 170.0);
const HUE_WIDTH: f32 = 16.0;

/// A colour from hue (degrees), saturation and value, each in 0 to 1.
fn hsv(hue: f32, sat: f32, val: f32) -> Color32 {
    let chroma = val * sat;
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
    let m = val - chroma;
    let channel = |v: f32| ((v + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(channel(r), channel(g), channel(b))
}

/// Hue (degrees), saturation and value of a colour.
fn to_hsv(colour: Color32) -> (f32, f32, f32) {
    let (r, g, b) = (colour.r() as f32 / 255.0, colour.g() as f32 / 255.0, colour.b() as f32 / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let delta = max - min;
    let hue = if delta == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / delta).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / delta + 2.0)
    } else {
        60.0 * ((r - g) / delta + 4.0)
    };
    let sat = if max == 0.0 { 0.0 } else { delta / max };
    (hue, sat, max)
}

/// Word's Custom tab: the saturation and value square with the hue bar beside it, then the RGB and
/// hex fields. The hue is kept while the colour is grey or black, as the square keeps its place.
fn custom_tab(ui: &mut Ui, colour: &mut Color32) {
    let hue_id = Id::new("colour-picker-hue");
    let (computed_hue, mut sat, mut val) = to_hsv(*colour);
    let mut hue = if sat > 0.001 && val > 0.001 { computed_hue } else { ui.ctx().data(|d| d.get_temp::<f32>(hue_id)).unwrap_or(0.0) };
    ui.label(crate::tl_id!("ui.colours_label"));
    ui.horizontal_top(|ui| {
        let (sv, sv_resp) = ui.allocate_exact_size(vec2(SV_SIZE.0, SV_SIZE.1), Sense::click_and_drag());
        let (bar, bar_resp) = ui.allocate_exact_size(vec2(HUE_WIDTH, SV_SIZE.1), Sense::click_and_drag());
        // The square is drawn cell by cell, each in the colour a click on it picks, so the shade
        // under the pointer is the colour that is chosen.
        const COLS: usize = 40;
        const ROWS: usize = 24;
        let cell = vec2(sv.width() / COLS as f32, sv.height() / ROWS as f32);
        for row in 0..ROWS {
            for col in 0..COLS {
                let sat = (col as f32 + 0.5) / COLS as f32;
                let val = 1.0 - (row as f32 + 0.5) / ROWS as f32;
                let rect = egui::Rect::from_min_size(sv.min + vec2(col as f32 * cell.x, row as f32 * cell.y), cell);
                ui.painter().rect_filled(rect, 0.0, hsv(hue, sat, val));
            }
        }
        // The hue bar: the six hues from top to bottom.
        let mut strip = egui::Mesh::default();
        for step in 0..=6 {
            let y = bar.top() + bar.height() * step as f32 / 6.0;
            let c = hsv(step as f32 * 60.0, 1.0, 1.0);
            strip.colored_vertex(egui::pos2(bar.left(), y), c);
            strip.colored_vertex(egui::pos2(bar.right(), y), c);
        }
        for step in 0..6u32 {
            let base = step * 2;
            strip.add_triangle(base, base + 1, base + 2);
            strip.add_triangle(base + 1, base + 2, base + 3);
        }
        ui.painter().add(egui::Shape::mesh(strip));
        ui.painter().rect_stroke(sv, 0.0, egui::Stroke::new(1.0, egui::Color32::GRAY), egui::StrokeKind::Inside);
        if (sv_resp.dragged() || sv_resp.clicked())
            && let Some(p) = sv_resp.interact_pointer_pos()
        {
            sat = ((p.x - sv.left()) / sv.width()).clamp(0.0, 1.0);
            val = 1.0 - ((p.y - sv.top()) / sv.height()).clamp(0.0, 1.0);
            *colour = hsv(hue, sat, val);
        }
        if (bar_resp.dragged() || bar_resp.clicked())
            && let Some(p) = bar_resp.interact_pointer_pos()
        {
            hue = ((p.y - bar.top()) / bar.height()).clamp(0.0, 1.0) * 360.0;
            ui.ctx().data_mut(|d| d.insert_temp(hue_id, hue));
            *colour = hsv(hue, sat, val);
        }
        // Where the colour sits on the square, and where the hue is on the bar.
        let marker = egui::pos2(sv.left() + sat * sv.width(), sv.top() + (1.0 - val) * sv.height());
        ui.painter().circle_stroke(marker, 5.0, egui::Stroke::new(1.5, egui::Color32::WHITE));
        let hue_y = bar.top() + hue / 360.0 * bar.height();
        ui.painter().rect_stroke(
            egui::Rect::from_min_max(egui::pos2(bar.left() - 2.0, hue_y - 2.0), egui::pos2(bar.right() + 2.0, hue_y + 2.0)),
            0.0,
            egui::Stroke::new(1.0, egui::Color32::BLACK),
            egui::StrokeKind::Inside,
        );
    });
    ui.ctx().data_mut(|d| d.insert_temp(hue_id, hue));
    ui.add_space(6.0);
    // The RGB fields. A change to one of them sets the colour.
    let mut channels = [colour.r() as i32, colour.g() as i32, colour.b() as i32];
    let mut changed = false;
    egui::Grid::new("colour-picker-rgb").spacing(vec2(6.0, 4.0)).show(ui, |ui| {
        ui.label(crate::tl_id!("ui.colour_model"));
        ui.label(crate::tl_id!("ui.colour_rgb"));
        ui.end_row();
        let [red, green, blue] = &mut channels;
        for (label, value) in [
            (crate::tl_id!("ui.colour_red_field"), red),
            (crate::tl_id!("ui.colour_green_field"), green),
            (crate::tl_id!("ui.colour_blue_field"), blue),
        ] {
            ui.label(label);
            changed |= ui.add(egui::DragValue::new(value).range(0..=255).speed(1.0)).changed();
            ui.end_row();
        }
    });
    if changed {
        *colour = Color32::from_rgb(channels[0] as u8, channels[1] as u8, channels[2] as u8);
    }
    // The hex field: six digits, applied when they form a colour.
    let hex_id = Id::new("colour-picker-hex");
    let mut buffer = ui
        .ctx()
        .data(|d| d.get_temp::<(Color32, String)>(hex_id))
        .filter(|(seen, _)| *seen == *colour)
        .map_or_else(|| hex(*colour)[1..].to_string(), |(_, text)| text);
    ui.horizontal(|ui| {
        ui.label(crate::tl_id!("ui.colour_hex_field"));
        if ui.add(egui::TextEdit::singleline(&mut buffer).char_limit(6).desired_width(70.0)).changed()
            && let Some(parsed) = crate::textcolour::parse(&format!("#{buffer}"))
            && buffer.len() == 6
        {
            *colour = parsed;
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(hex_id, (*colour, buffer)));
}

/// A tab control: a row of tabs with the chosen one underlined in the accent colour, over a theme
/// baseline, as Word's dialogs have. Returns the index of the tab clicked this frame, if any.
pub fn tab_strip(ui: &mut Ui, labels: &[&str], selected: usize, t: &Tokens) -> Option<usize> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        for (i, label) in labels.iter().enumerate() {
            let on = i == selected;
            let font = egui::FontId::proportional(13.0);
            let width = ui.painter().layout_no_wrap(label.to_string(), font.clone(), t.text).size().x + 24.0;
            let (rect, resp) = ui.allocate_exact_size(vec2(width.max(72.0), 30.0), Sense::click());
            if resp.hovered() && !on {
                ui.painter().rect_filled(rect, 0.0, t.row_hover);
            }
            let ink = if on { t.text } else { t.muted };
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, *label, font, ink);
            // The underline: accent under the chosen tab, the theme's baseline under the others.
            let line = if on { Stroke::new(2.0, t.accent) } else { Stroke::new(1.0, t.container_border) };
            ui.painter().hline(rect.x_range(), rect.bottom() - 1.0, line);
            // The tab is a named button that says whether it is chosen, for screen readers and tests.
            let name = (*label).to_string();
            resp.widget_info(move || egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, name.clone()));
            if resp.clicked() {
                picked = Some(i);
            }
        }
    });
    picked
}

/// A movable window holding the picker with Standard and Custom tabs, and OK and Cancel. `colour`
/// is edited in place. The window keeps its place, so it can be moved out of the way.
pub fn window(ctx: &Context, title: &str, colour: &mut Color32, tokens: &Tokens) -> Outcome {
    let mut outcome = Outcome::Pending;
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
    // Escape closes the picker as Cancel does, keeping the colour the document had.
    let mut close = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    // An area, not a window: it has no egui title bar, so its own small header is the only header.
    // It is above the page and the ribbon, like the app's other dialogs, and moves when its header
    // is dragged.
    crate::floating::note_list_open(ctx);
    egui::Area::new(Id::new("colour-picker-window"))
        .order(egui::Order::Foreground)
        .movable(true)
        .constrain(true)
        .default_pos(ctx.content_rect().center() - vec2(WINDOW_SIZE.0 / 2.0, WINDOW_SIZE.1 / 2.0))
        .show(ctx, |ui| {
            crate::app::modal_frame(tokens).show(ui, |ui| {
                ui.set_width(WINDOW_SIZE.0);
                header(ui, title, tokens, &mut close);
                ui.add_space(4.0);
                let labels = [crate::tl_id!("ui.colour_standard_tab"), crate::tl_id!("ui.colour_custom_tab")];
                let index = if tab == Tab::Standard { 0 } else { 1 };
                if let Some(i) = tab_strip(ui, &labels, index, tokens) {
                    tab = if i == 0 { Tab::Standard } else { Tab::Custom };
                }
                ui.add_space(4.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| match tab {
                        Tab::Standard => {
                            hex_wheel(ui, colour, tokens);
                            ui.add_space(4.0);
                            grey_strip(ui, colour);
                        }
                        Tab::Custom => custom_tab(ui, colour),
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
                    // OK is the accent button, as the app's other primary buttons are.
                    let ok = egui::Button::new(egui::RichText::new(crate::tl_id!("ui.ok")).color(tokens.band_text)).fill(tokens.accent);
                    if ui.add_sized(size, ok).clicked() {
                        outcome = Outcome::Apply(*colour);
                    }
                });
            });
        });
    ctx.data_mut(|d| d.insert_temp(tab_id, tab));
    if close && outcome == Outcome::Pending {
        outcome = Outcome::Cancel;
    }
    if outcome != Outcome::Pending {
        ctx.data_mut(|d| d.remove::<Color32>(original_id));
    }
    outcome
}
