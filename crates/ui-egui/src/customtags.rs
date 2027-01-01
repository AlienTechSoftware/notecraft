//! Home > More tags > Customize Tags (issue #259): the dialog where a person makes tags of their
//! own, each with a name, a symbol and a colour, puts them in order and removes them.
//!
//! Includes three modal dialogs:
//! - **Customize Tags**: selectable tag list, Up/Down/Delete, New Tag..., Modify Tag..., OK/Cancel.
//! - **New Tag**: Display name, Symbol popup, Font Color popup, Highlight Color popup, Preview, OK/Cancel.
//! - **Modify Tag**: same fields pre-populated for the selected tag.

use crate::app::{modal_backdrop, modal_button, modal_button_enabled, modal_frame, modal_title, stay_above};
use crate::theme::Tokens;
use egui::{Align2, Context, Sense, Ui, vec2};
use notecraft_model::tag::SYMBOLS;
use notecraft_model::{CustomTag, NodeColor, Tag};

/// Sub-dialog state for New Tag / Modify Tag.
#[derive(Clone, Debug)]
pub enum SubDialog {
    New(TagEditor),
    Modify(usize, TagEditor),
}

/// Editable fields for a tag in New Tag / Modify Tag.
#[derive(Clone, Debug)]
pub struct TagEditor {
    pub name: String,
    pub symbol: String,
    pub color: NodeColor,
    pub highlight: Option<NodeColor>,
}

impl Default for TagEditor {
    fn default() -> Self {
        Self { name: String::new(), symbol: SYMBOLS.first().copied().unwrap_or("★").to_string(), color: NodeColor::ALL[0], highlight: None }
    }
}

impl TagEditor {
    fn from_tag(tag: &CustomTag) -> Self {
        Self { name: tag.name.clone(), symbol: tag.symbol.clone(), color: tag.color, highlight: None }
    }
}

/// Which row is selected in Customize Tags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selected {
    BuiltIn(usize),
    Custom(usize),
}

/// The dialog while it is open: the tags as they stand, selection, and optional sub-dialog.
#[derive(Clone, Debug, Default)]
pub struct Dialog {
    pub list: Vec<CustomTag>,
    pub selected: Option<Selected>,
    pub sub: Option<SubDialog>,
}

/// What a frame of the dialog did.
#[derive(Default)]
pub struct Outcome {
    /// The dialog was closed.
    pub closed: bool,
    /// The tags changed; these are the new ones, to keep.
    pub changed: Option<Vec<CustomTag>>,
    /// Something to say about the change.
    pub said: Option<String>,
}

impl Dialog {
    pub fn new(list: Vec<CustomTag>) -> Dialog {
        let selected = if list.is_empty() { Some(Selected::BuiltIn(0)) } else { Some(Selected::Custom(0)) };
        Dialog { list, selected, sub: None }
    }

    pub fn show(&mut self, ctx: &Context, t: &Tokens) -> Outcome {
        let mut out = Outcome::default();
        let mut open = true;
        let sub_open = self.sub.is_some();
        let backdrop = modal_backdrop(ctx, "custom-tags-backdrop");

        egui::Window::new(crate::tl_id!("ui.customize_tags_title"))
            .title_bar(false)
            .order(egui::Order::Foreground)
            .frame(modal_frame(t))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .enabled(!sub_open)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                stay_above(ui, backdrop);
                ui.set_width(420.0);
                modal_title(ui, t, crate::tl_id!("ui.customize_tags_title"));
                ui.horizontal_top(|ui| {
                    // Left: selectable tag list (built-in + custom)
                    egui::Frame::NONE.stroke(egui::Stroke::new(1.0, t.faint)).inner_margin(4.0).show(ui, |ui| {
                        ui.set_width(370.0);
                        ui.set_min_height(220.0);
                        egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                            ui.vertical(|ui| {
                                for (bi, tag) in Tag::ALL.into_iter().enumerate() {
                                    let sym = crate::ribbon::tag_emoji(tag);
                                    let label = crate::ribbon::tag_label(tag);
                                    let is_sel = self.selected == Some(Selected::BuiltIn(bi));
                                    if ui.selectable_label(is_sel, format!("{sym}  {label}")).clicked() {
                                        self.selected = Some(Selected::BuiltIn(bi));
                                    }
                                }
                                for (i, tag) in self.list.iter().enumerate() {
                                    let is_sel = self.selected == Some(Selected::Custom(i));
                                    let resp = ui.selectable_label(is_sel, format!("{}  {}", tag.symbol, tag.name));
                                    if resp.clicked() {
                                        self.selected = Some(Selected::Custom(i));
                                    }
                                }
                            });
                        });
                    });

                    // Right: Up / Down / Remove buttons (for custom tags)
                    ui.vertical(|ui| {
                        let sel = match self.selected {
                            Some(Selected::Custom(i)) if i < self.list.len() => Some(i),
                            _ => None,
                        };
                        let can_up = sel.is_some_and(|i| i > 0);
                        let can_down = sel.is_some_and(|i| i + 1 < self.list.len());
                        let can_remove = sel.is_some();

                        // i18n-exempt: directional glyph for the reorder control.
                        let step = ui.add_enabled(can_up, egui::Button::new("↑").min_size(egui::vec2(28.0, 28.0)));
                        let label = crate::tl_id!("ui.move_up");
                        ui.ctx().accesskit_node_builder(step.id, |node| node.set_label(label));
                        if step.on_hover_text(label).clicked()
                            && let Some(i) = sel
                        {
                            self.list.swap(i, i - 1);
                            self.selected = Some(Selected::Custom(i - 1));
                            out.said = Some(format!("{}: {} / {}", self.list[i - 1].name, (i - 1) + 1, self.list.len()));
                        }
                        // i18n-exempt: directional glyph for the reorder control.
                        let step = ui.add_enabled(can_down, egui::Button::new("↓").min_size(egui::vec2(28.0, 28.0)));
                        let label = crate::tl_id!("ui.move_down");
                        ui.ctx().accesskit_node_builder(step.id, |node| node.set_label(label));
                        if step.on_hover_text(label).clicked()
                            && let Some(i) = sel
                        {
                            self.list.swap(i, i + 1);
                            self.selected = Some(Selected::Custom(i + 1));
                            out.said = Some(format!("{}: {} / {}", self.list[i + 1].name, (i + 1) + 1, self.list.len()));
                        }
                        let remove_label = sel
                            .and_then(|i| self.list.get(i))
                            .map(|tag| crate::i18n::format_message_id("ui.remove_name", &[("name", &tag.name)]))
                            .unwrap_or_else(|| crate::tl_id!("ui.remove_tag").to_string());
                        // i18n-exempt: icon glyph; the accessible name is assigned below.
                        let remove = ui.add_enabled(can_remove, egui::Button::new("×"));
                        remove.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, can_remove, remove_label.clone()));
                        if remove.clicked()
                            && let Some(i) = sel
                        {
                            let gone = self.list.remove(i);
                            out.said = Some(crate::i18n::format_message_id("ui.tag_name_removed", &[("name", &gone.name)]));
                            self.selected =
                                if self.list.is_empty() { Some(Selected::BuiltIn(0)) } else { Some(Selected::Custom(i.min(self.list.len() - 1))) };
                        }
                    });
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(crate::tl_id!("ui.new_tag")).clicked() {
                        self.sub = Some(SubDialog::New(TagEditor::default()));
                    }
                    let can_modify = match self.selected {
                        Some(Selected::BuiltIn(bi)) => bi < Tag::ALL.len(),
                        Some(Selected::Custom(i)) => i < self.list.len(),
                        None => false,
                    };
                    if ui.add_enabled(can_modify, egui::Button::new(crate::tl_id!("ui.modify_tag"))).clicked() {
                        match self.selected {
                            Some(Selected::Custom(i)) if i < self.list.len() => {
                                self.sub = Some(SubDialog::Modify(i, TagEditor::from_tag(&self.list[i])));
                            }
                            Some(Selected::BuiltIn(bi)) if bi < Tag::ALL.len() => {
                                let tag = Tag::ALL[bi];
                                self.sub = Some(SubDialog::New(TagEditor {
                                    name: crate::ribbon::tag_label(tag),
                                    symbol: crate::ribbon::tag_emoji(tag).to_string(),
                                    color: NodeColor::ALL[0],
                                    highlight: None,
                                }));
                            }
                            _ => {}
                        }
                    }
                });

                ui.separator();
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 24.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if modal_button(ui, t, crate::tl_id!("ui.close"), false).clicked() {
                        out.closed = true;
                    }
                    if modal_button(ui, t, crate::tl_id!("ui.ok"), true).clicked() {
                        let keep: Vec<CustomTag> = self
                            .list
                            .iter()
                            .map(|c| if c.name.trim().is_empty() { CustomTag { name: c.id.clone(), ..c.clone() } } else { c.clone() })
                            .collect();
                        out.changed = Some(keep);
                        out.closed = true;
                    }
                });
            });

        if !open {
            out.closed = true;
        }

        if let Some(mut sub) = self.sub.take() {
            let mut keep_sub = true;
            let (title, editor, edit_idx) = match &mut sub {
                SubDialog::New(ed) => (crate::tl_id!("ui.new_tag_title"), ed, None),
                SubDialog::Modify(idx, ed) => (crate::tl_id!("ui.modify_tag_title"), ed, Some(*idx)),
            };
            let mut sub_win_open = true;
            egui::Window::new(title)
                .title_bar(false)
                .order(egui::Order::Foreground)
                .frame(modal_frame(t))
                .collapsible(false)
                .resizable(false)
                .fixed_size(vec2(340.0, 0.0))
                .open(&mut sub_win_open)
                .anchor(Align2::CENTER_CENTER, vec2(20.0, 20.0))
                .show(ctx, |ui| {
                    stay_above(ui, backdrop);
                    modal_title(ui, t, title);
                    let name_label = ui.label(crate::tl_id!("ui.display_name"));
                    ui.add(egui::TextEdit::singleline(&mut editor.name).desired_width(f32::INFINITY)).labelled_by(name_label.id);
                    ui.add_space(6.0);

                    ui.horizontal(|ui| {
                        // Symbol popup button
                        ui.vertical(|ui| {
                            ui.label(format!("{}:", crate::tl_id!("ui.symbol")));
                            let resp = picker(ui, 64.0, crate::tl_id!("ui.symbol"), t, |painter, rect| {
                                crate::ribbon::paint_symbol(
                                    painter,
                                    egui::Rect::from_center_size(rect.center() - vec2(5.0, 0.0), vec2(18.0, 18.0)),
                                    &editor.symbol,
                                    editor.color,
                                );
                            });
                            egui::Popup::menu(&resp).show(|ui| {
                                egui::Grid::new("tag-editor-symbols").spacing(vec2(2.0, 2.0)).show(ui, |ui| {
                                    for (n, s) in SYMBOLS.iter().enumerate() {
                                        if ui.selectable_label(editor.symbol == *s, egui::RichText::new(*s).size(16.0)).clicked() {
                                            editor.symbol = s.to_string();
                                        }
                                        if n % 8 == 7 {
                                            ui.end_row();
                                        }
                                    }
                                });
                            });
                        });

                        // Font Color popup button
                        ui.vertical(|ui| {
                            ui.label(format!("{}:", crate::tl_id!("ui.font_colour")));
                            let colour_name = crate::tl!(editor.color.label()).to_string();
                            let resp = picker(ui, 108.0, crate::tl_id!("ui.font_colour"), t, |painter, rect| {
                                let swatch = egui::Rect::from_min_size(rect.left_center() + vec2(6.0, -6.0), vec2(12.0, 12.0));
                                painter.rect_filled(swatch, 2.0, colour_of(painter.ctx(), editor.color));
                                painter.text(
                                    swatch.right_center() + vec2(6.0, 0.0),
                                    Align2::LEFT_CENTER,
                                    &colour_name,
                                    egui::FontId::proportional(12.0),
                                    t.text,
                                );
                            });
                            egui::Popup::menu(&resp).show(|ui| {
                                for c in NodeColor::ALL {
                                    ui.horizontal(|ui| {
                                        let (rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                                        ui.painter().rect_filled(rect, 2.0, colour_of(ui.ctx(), c));
                                        ui.selectable_value(&mut editor.color, c, crate::tl!(c.label()));
                                    });
                                }
                            });
                        });

                        // Highlight Color popup button
                        ui.vertical(|ui| {
                            ui.label(format!("{}:", crate::tl_id!("ui.text_highlight_colour")));
                            let hl_name =
                                editor.highlight.map_or_else(|| crate::tl_id!("ui.none").to_string(), |c| crate::tl!(c.label()).to_string());
                            let resp = picker(ui, 108.0, crate::tl_id!("ui.text_highlight_colour"), t, |painter, rect| {
                                let swatch = egui::Rect::from_min_size(rect.left_center() + vec2(6.0, -6.0), vec2(12.0, 12.0));
                                if let Some(hl) = editor.highlight {
                                    painter.rect_filled(swatch, 2.0, colour_of(painter.ctx(), hl));
                                } else {
                                    painter.rect_stroke(swatch, 2.0, egui::Stroke::new(1.0, t.faint), egui::StrokeKind::Inside);
                                }
                                painter.text(
                                    swatch.right_center() + vec2(6.0, 0.0),
                                    Align2::LEFT_CENTER,
                                    &hl_name,
                                    egui::FontId::proportional(12.0),
                                    t.text,
                                );
                            });
                            egui::Popup::menu(&resp).show(|ui| {
                                ui.selectable_value(&mut editor.highlight, None, crate::tl_id!("ui.none"));
                                for c in NodeColor::ALL {
                                    ui.horizontal(|ui| {
                                        let (rect, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                                        ui.painter().rect_filled(rect, 2.0, colour_of(ui.ctx(), c));
                                        ui.selectable_value(&mut editor.highlight, Some(c), crate::tl!(c.label()));
                                    });
                                }
                            });
                        });
                    });

                    ui.add_space(6.0);
                    ui.label(format!("{}:", crate::tl_id!("ui.preview")));
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let preview_name = if editor.name.trim().is_empty() { crate::tl_id!("ui.undefined") } else { editor.name.trim() };
                        let mut text = egui::RichText::new(format!("{}  {}", editor.symbol, preview_name)).color(colour_of(ui.ctx(), editor.color));
                        if let Some(hl) = editor.highlight {
                            text = text.background_color(colour_of(ui.ctx(), hl));
                        }
                        ui.label(text);
                    });

                    ui.add_space(6.0);
                    ui.allocate_ui_with_layout(vec2(ui.available_width(), 24.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if modal_button(ui, t, crate::tl_id!("ui.cancel"), false).clicked() {
                            keep_sub = false;
                        }
                        let valid = !editor.name.trim().is_empty();
                        if modal_button_enabled(ui, t, crate::tl_id!("ui.ok"), true, valid).clicked() {
                            if let Some(idx) = edit_idx {
                                if let Some(tag) = self.list.get_mut(idx) {
                                    tag.name = editor.name.trim().to_string();
                                    tag.symbol = editor.symbol.clone();
                                    tag.color = editor.color;
                                }
                            } else {
                                let mut tag = CustomTag::named(&editor.name, &self.list);
                                tag.symbol = editor.symbol.clone();
                                tag.color = editor.color;
                                out.said = Some(crate::i18n::format_message_id("ui.tag_name_added", &[("name", &tag.name)]));
                                self.list.push(tag);
                                self.selected = Some(Selected::Custom(self.list.len() - 1));
                            }
                            keep_sub = false;
                        }
                    });
                });

            if sub_win_open && keep_sub {
                self.sub = Some(sub);
            }
        }

        out
    }
}

fn colour_of(ctx: &Context, c: NodeColor) -> egui::Color32 {
    let (r, g, b) = c.rgb(ctx.global_style().visuals.dark_mode);
    egui::Color32::from_rgb(r, g, b)
}

/// A button that opens a list: what is chosen, drawn by `paint`, and an arrow, named for a
/// screen reader by `label`.
fn picker(ui: &mut Ui, width: f32, label: &str, t: &Tokens, paint: impl FnOnce(&egui::Painter, egui::Rect)) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_stroke(rect, 3.0, egui::Stroke::new(1.0, if resp.hovered() { t.accent } else { t.faint }), egui::StrokeKind::Inside);
    paint(&painter, rect);
    let c = egui::pos2(rect.max.x - 9.0, rect.center().y + 2.0);
    painter.line_segment([egui::pos2(c.x - 3.5, c.y - 3.0), c], egui::Stroke::new(1.3, t.text));
    painter.line_segment([c, egui::pos2(c.x + 3.5, c.y - 3.0)], egui::Stroke::new(1.3, t.text));
    let enabled = ui.is_enabled();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, enabled, label));
    resp.on_hover_text(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_dialog_translates_controls_but_preserves_custom_names() {
        crate::i18n::set_current("he");
        let ctx = egui::Context::default();
        crate::fonts::install_once(&ctx);
        ctx.enable_accesskit();
        let t = Tokens::for_theme(crate::theme::Theme { mode: crate::theme::Mode::Light, accent: crate::theme::Accent::Default });
        let labels = |dlg: &mut Dialog| {
            let mut frame = || {
                ctx.run_ui(egui::RawInput::default(), |ui| {
                    let _ = dlg.show(ui.ctx(), &t);
                })
            };
            // The first frame measures the floating window.
            frame().textures_delta.clear();
            let mut out = frame();
            out.textures_delta.clear();
            let update = out.platform_output.accesskit_update.expect("tag dialog");
            update.nodes.iter().filter_map(|(_, n)| n.label().or_else(|| n.value()).map(str::to_owned)).collect::<Vec<_>>()
        };
        // The custom name deliberately matches an English catalog string.
        let mut dlg = Dialog::new(vec![CustomTag::named("Important", &[])]);
        let main = labels(&mut dlg);
        for text in ["תגית חדשה...", "עריכת תגית...", "הסר את \u{2068}Important\u{2069}", "חשוב (Ctrl+2)", "קריטי"] {
            assert!(main.iter().any(|s| s.ends_with(text)), "missing {text} in {main:?}");
        }
        dlg.selected = Some(Selected::BuiltIn(0));
        assert!(labels(&mut dlg).iter().any(|s| s == "הסר תגית"));
        dlg.sub = Some(SubDialog::New(TagEditor::default()));
        let editor = labels(&mut dlg);
        for text in ["תגית חדשה", "שם תצוגה:", "סמל", "צבע גופן", "צבע סימון טקסט", "תצוגה מקדימה:", "לא מוגדר"]
        {
            assert!(editor.iter().any(|s| s.ends_with(text)), "missing {text} in {editor:?}");
        }
        dlg.sub = Some(SubDialog::Modify(0, TagEditor::from_tag(&dlg.list[0])));
        let modify = labels(&mut dlg);
        assert!(modify.iter().any(|s| s == "עריכת תגית"));
        assert!(modify.iter().any(|s| s.ends_with("  Important")));
        crate::i18n::set_current("en");
    }

    /// Every symbol a custom tag can take draws in the app's own fonts, not as an empty box.
    #[test]
    fn every_tag_symbol_draws() {
        let ctx = egui::Context::default();
        crate::fonts::install_once(&ctx);
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear();
        for s in notecraft_model::tag::SYMBOLS.into_iter().chain(["↑", "↓", "×"]) {
            assert!(ctx.fonts_mut(|f| f.has_glyphs(&egui::FontId::proportional(14.0), s)), "{s} would draw as a box");
        }
    }

    #[test]
    fn dialog_renders_customize_tags_and_subdialogs() {
        let ctx = egui::Context::default();
        crate::fonts::install_once(&ctx);
        let t = Tokens::for_theme(crate::theme::Theme { mode: crate::theme::Mode::Light, accent: crate::theme::Accent::Default });
        let mut dlg = Dialog::new(vec![CustomTag::named("Project A", &[])]);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = dlg.show(ui.ctx(), &t);
        });
        out.textures_delta.clear();
        dlg.sub = Some(SubDialog::New(TagEditor::default()));
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = dlg.show(ui.ctx(), &t);
        });
        out.textures_delta.clear();
        dlg.sub = Some(SubDialog::Modify(0, TagEditor::from_tag(&dlg.list[0])));
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = dlg.show(ui.ctx(), &t);
        });
        out.textures_delta.clear();
    }
}
