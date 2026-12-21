//! Home > Styles > More Styles > Edit Styles (issue #1027).
//!
//! Allows customizing NoteCraft's built-in text styles (`Page Title`, `Heading 1`..`Heading 6`,
//! `Citation`, `Quote`, `Code`, `Normal`), managing presets (`Default`, `OneNote`, `Custom`, and
//! user-saved presets), and applying a configuration globally or to the active notebook.

use crate::app::{modal_backdrop, modal_button, modal_button_enabled, modal_frame, modal_title, stay_above};
use crate::theme::Tokens;
use egui::{Align2, Color32, Context, Sense, Ui, vec2};
use notecraft_model::styles::{MAX_STYLE_SIZE, MIN_STYLE_SIZE, normalize_hex};
use notecraft_model::{StyleDef, StyleKind, StylePreset, StyleSet};

/// State for the Save Preset sub-dialog.
#[derive(Clone, Debug)]
pub struct SavePrompt {
    pub name: String,
    pub overwrite_id: Option<String>,
}

/// Modal dialog state for Edit Styles.
#[derive(Clone, Debug)]
pub struct Dialog {
    pub styles: StyleSet,
    pub selected: StyleKind,
    pub presets: Vec<StylePreset>,
    pub active_preset_id: Option<String>,
    // The user preset selected as the starting point for this draft.
    preset_origin: Option<String>,
    pub notebook_name: Option<String>,
    pub has_notebook_override: bool,
    pub save_prompt: Option<SavePrompt>,
    pub color_hex_buf: String,
    presets_dirty: bool,
    preset_save_failed: bool,
    save_error: Option<String>,
}

/// Actions emitted by one frame of [`Dialog::show`].
#[derive(Default)]
pub struct Outcome {
    pub closed: bool,
    pub apply_global: Option<(Option<String>, StyleSet)>,
    pub apply_notebook: Option<(Option<String>, StyleSet)>,
    pub clear_notebook: bool,
    pub updated_presets: Option<Vec<StylePreset>>,
}

impl Dialog {
    pub fn new(styles: StyleSet, presets: Vec<StylePreset>, notebook_name: Option<String>, has_notebook_override: bool) -> Self {
        let active_preset_id = StylePreset::matching_id(&styles, &presets);
        let color_hex_buf = styles.get(StyleKind::Heading1).color.clone().unwrap_or_default();
        Self {
            styles,
            selected: StyleKind::Heading1,
            presets,
            preset_origin: active_preset_id.clone(),
            active_preset_id,
            notebook_name,
            has_notebook_override,
            save_prompt: None,
            color_hex_buf,
            presets_dirty: false,
            preset_save_failed: false,
            save_error: None,
        }
    }

    pub fn save_failed(&mut self, message: String, presets: bool) {
        self.save_error = Some(message);
        self.preset_save_failed |= presets;
    }

    pub fn has_save_error(&self) -> bool {
        self.save_error.is_some()
    }

    pub fn presets_saved(&mut self) {
        self.preset_save_failed = false;
        self.save_error = None;
    }

    fn sync_preset_match(&mut self) {
        self.active_preset_id = StylePreset::matching_id(&self.styles, &self.presets);
    }

    fn save_preset_prompt(&self) -> SavePrompt {
        let existing = self.preset_origin.as_deref().and_then(|id| self.presets.iter().find(|preset| preset.id == id && !preset.builtin));
        SavePrompt {
            name: existing.map_or_else(|| format!("user_preset_{}", self.presets.len() + 1), |preset| preset.name.clone()),
            overwrite_id: existing.map(|preset| preset.id.clone()),
        }
    }

    fn select_kind(&mut self, kind: StyleKind) {
        self.selected = kind;
        self.color_hex_buf = self.styles.get(kind).color.clone().unwrap_or_default();
    }

    fn active_preset_label(&self) -> String {
        match self.active_preset_id.as_deref() {
            Some(StylePreset::DEFAULT_ID) => crate::tl_id!("ui.style_preset_default").to_string(),
            Some(StylePreset::ONENOTE_ID) => crate::tl_id!("ui.style_preset_onenote").to_string(),
            Some(id) => {
                self.presets.iter().find(|p| p.id == id).map_or_else(|| crate::tl_id!("ui.style_preset_custom").to_string(), |p| p.name.clone())
            }
            None => crate::tl_id!("ui.style_preset_custom").to_string(),
        }
    }

    pub fn show(&mut self, ctx: &Context, t: &Tokens) -> Outcome {
        let mut families = ctx.fonts(|f| {
            f.definitions()
                .families
                .keys()
                .filter_map(|fam| match fam {
                    egui::FontFamily::Name(name) => name.strip_prefix("notecraft-system-font:").map(str::to_string),
                    _ => None,
                })
                .collect::<std::collections::BTreeSet<_>>()
        });
        #[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
        {
            crate::fonts::keep_awake(ctx);
            crate::fonts::start_catalog();
            if let Some(Ok(catalog)) = crate::fonts::catalog_if_ready() {
                families.extend(catalog.families().iter().filter(|name| notecraft_formats::markdown::valid_font_family(name)).cloned());
            }
        }
        // The unmodified registry is also the correct list on mobile and WASM.
        let families = std::mem::take(&mut families).into_iter().collect::<Vec<_>>();
        let selected_family = self.styles.get(self.selected).font_family.iter().cloned().collect();
        let _ = crate::fonts::ensure_page_fonts(ctx, &selected_family);
        let mut out = Outcome::default();
        let mut open = true;
        let sub_open = self.save_prompt.is_some();
        let backdrop = modal_backdrop(ctx, "edit-styles-backdrop");

        egui::Window::new(crate::tl_id!("ui.edit_styles_title"))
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
                ui.set_width(560.0);
                modal_title(ui, t, crate::tl_id!("ui.edit_styles_title"));
                ui.add_space(6.0);

                if let Some(error) = &self.save_error {
                    ui.label(egui::RichText::new(error).color(t.warn));
                }
                if self.preset_save_failed && modal_button(ui, t, crate::tl_id!("ui.save"), false).clicked() {
                    self.presets_dirty = true;
                }

                // Top bar: Preset selector, Save Preset..., Delete Preset
                ui.horizontal(|ui| {
                    let current_label = self.active_preset_label();
                    egui::ComboBox::from_label(crate::tl_id!("ui.style_preset_label")).width(180.0).selected_text(current_label).show_ui(ui, |ui| {
                        for preset in StylePreset::builtins() {
                            let label = match preset.id.as_str() {
                                StylePreset::DEFAULT_ID => crate::tl_id!("ui.style_preset_default"),
                                StylePreset::ONENOTE_ID => crate::tl_id!("ui.style_preset_onenote"),
                                _ => preset.name.as_str(),
                            };
                            let selected = self.active_preset_id.as_deref() == Some(preset.id.as_str());
                            if ui.selectable_label(selected, label).clicked() {
                                self.styles = preset.styles;
                                self.preset_origin = Some(preset.id.clone());
                                self.active_preset_id = Some(preset.id);
                                self.color_hex_buf = self.styles.get(self.selected).color.clone().unwrap_or_default();
                            }
                        }
                        if !self.presets.is_empty() {
                            ui.separator();
                            for preset in self.presets.clone() {
                                let selected = self.active_preset_id.as_deref() == Some(preset.id.as_str());
                                if ui.selectable_label(selected, &preset.name).clicked() {
                                    self.styles = preset.styles;
                                    self.preset_origin = Some(preset.id.clone());
                                    self.active_preset_id = Some(preset.id);
                                    self.color_hex_buf = self.styles.get(self.selected).color.clone().unwrap_or_default();
                                }
                            }
                        }
                        if self.active_preset_id.is_none() {
                            ui.separator();
                            let _ = ui.selectable_label(true, crate::tl_id!("ui.style_preset_custom"));
                        }
                    });

                    if modal_button(ui, t, crate::tl_id!("ui.save_preset"), false).clicked() {
                        self.save_prompt = Some(self.save_preset_prompt());
                    }

                    let can_delete = self.active_preset_id.as_deref().is_some_and(|id| self.presets.iter().any(|p| p.id == id && !p.builtin));
                    if modal_button_enabled(ui, t, crate::tl_id!("ui.delete_preset"), false, can_delete).clicked()
                        && let Some(id) = self.active_preset_id.take()
                    {
                        self.presets.retain(|p| p.id != id);
                        if self.preset_origin.as_deref() == Some(id.as_str()) {
                            self.preset_origin = None;
                        }
                        self.presets_dirty = true;
                        self.sync_preset_match();
                    }
                });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                // Main split: left style list, right style properties + live preview
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(175.0);
                        egui::Frame::new().fill(t.panel).stroke(egui::Stroke::new(1.0, t.faint)).corner_radius(4.0).inner_margin(4.0).show(
                            ui,
                            |ui| {
                                egui::ScrollArea::vertical().id_salt("edit-styles-list").max_height(265.0).show(ui, |ui| {
                                    for kind in StyleKind::ALL {
                                        let is_selected = self.selected == kind;
                                        let def = self.styles.get(kind);
                                        if style_list_row(ui, kind, def, is_selected, t).clicked() {
                                            self.select_kind(kind);
                                        }
                                    }
                                });
                            },
                        );
                    });

                    ui.add_space(10.0);

                    ui.vertical(|ui| {
                        ui.set_width(365.0);
                        self.show_style_editor(ui, t, &families);
                    });
                });

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);

                // Bottom bar: Apply Globally, Apply to Notebook, Use Global, Cancel
                ui.horizontal(|ui| {
                    if modal_button(ui, t, crate::tl_id!("ui.apply_globally"), true).clicked() {
                        out.apply_global = Some((self.active_preset_id.clone(), self.styles.clone()));
                        out.closed = true;
                    }
                    let has_notebook = self.notebook_name.is_some();
                    let nb_tip = self.notebook_name.as_deref().unwrap_or("");
                    let nb_btn = modal_button_enabled(ui, t, crate::tl_id!("ui.apply_to_notebook"), false, has_notebook);
                    let nb_resp = if has_notebook { nb_btn.on_hover_text(nb_tip) } else { nb_btn };
                    if nb_resp.clicked() {
                        out.apply_notebook = Some((self.active_preset_id.clone(), self.styles.clone()));
                        out.closed = true;
                    }
                    if self.has_notebook_override && modal_button(ui, t, crate::tl_id!("ui.use_global_styles"), false).clicked() {
                        out.clear_notebook = true;
                        out.closed = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if modal_button(ui, t, crate::tl_id!("ui.cancel"), false).clicked() {
                            out.closed = true;
                        }
                    });
                });
            });

        if !open && !sub_open {
            out.closed = true;
        }
        if self.save_prompt.is_some() {
            self.show_save_prompt(ctx, t);
        }
        let applying = out.apply_global.is_some() || out.apply_notebook.is_some() || out.clear_notebook;
        if self.presets_dirty || (self.preset_save_failed && applying) {
            self.presets_dirty = false;
            out.updated_presets = Some(self.presets.clone());
        }
        out
    }

    fn show_style_editor(&mut self, ui: &mut Ui, t: &Tokens, families: &[String]) {
        let kind = self.selected;
        let mut def = self.styles.get(kind).clone();
        let mut changed = false;

        ui.horizontal(|ui| {
            crate::bidi::styled_ui_label(ui, egui::RichText::new(style_kind_label(kind)).strong().size(14.5).color(t.strong));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if modal_button(ui, t, crate::tl_id!("ui.reset_style"), false).clicked() {
                    def = StyleSet::default().get(kind).clone();
                    self.color_hex_buf = def.color.clone().unwrap_or_default();
                    changed = true;
                }
            });
        });

        ui.add_space(6.0);

        // Size & Weight/Italic row
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(crate::tl_id!("ui.style_size")).color(t.text));
            let size_resp = ui.add(egui::DragValue::new(&mut def.size).range(MIN_STYLE_SIZE..=MAX_STYLE_SIZE).speed(0.5).suffix(" pt"));
            if size_resp.changed() {
                changed = true;
            }
            ui.add_space(8.0);
            if ui.checkbox(&mut def.bold, crate::tl_id!("ui.bold")).changed() {
                changed = true;
            }
            if ui.checkbox(&mut def.italic, crate::tl_id!("ui.italic")).changed() {
                changed = true;
            }
        });

        ui.add_space(6.0);

        // Font family row
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(crate::tl_id!("ui.font_family")).color(t.text));
            let current_family = def.font_family.as_deref().unwrap_or(crate::tl_id!("ui.theme_default")).to_string();
            egui::ComboBox::from_id_salt("edit-styles-family").width(210.0).selected_text(current_family).show_ui(ui, |ui| {
                if ui.selectable_label(def.font_family.is_none(), crate::tl_id!("ui.theme_default")).clicked() {
                    def.font_family = None;
                    changed = true;
                }
                for fam in families {
                    let is_sel = def.font_family.as_deref() == Some(fam.as_str());
                    if ui.selectable_label(is_sel, fam).clicked() {
                        def.font_family = Some(fam.clone());
                        changed = true;
                    }
                }
            });
        });

        ui.add_space(6.0);

        // Color row + swatches
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(crate::tl_id!("ui.font_colour")).color(t.text));
            let mut use_default = def.color.is_none();
            if ui.checkbox(&mut use_default, crate::tl_id!("ui.theme_default")).changed() {
                if use_default {
                    def.color = None;
                    self.color_hex_buf.clear();
                } else {
                    let fallback = "#1E4E79".to_string();
                    def.color = Some(fallback.clone());
                    self.color_hex_buf = fallback;
                }
                changed = true;
            }
            if def.color.is_some() {
                let hex_edit = egui::TextEdit::singleline(&mut self.color_hex_buf).desired_width(76.0).hint_text("#1E4E79");
                if ui.add(hex_edit).changed()
                    && let Some(norm) = normalize_hex(&self.color_hex_buf)
                {
                    def.color = Some(norm);
                    changed = true;
                }
            }
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
            for hex in crate::textcolour::THEME_BASES {
                let swatch = crate::textcolour::parse(hex).unwrap_or(Color32::BLACK);
                let is_sel = def.color.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(hex));
                let (rect, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
                resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), is_sel, hex));
                ui.painter().rect_filled(rect, 3.0, swatch);
                let stroke = if is_sel { egui::Stroke::new(2.0, t.accent) } else { egui::Stroke::new(1.0, t.faint) };
                ui.painter().rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Inside);
                if resp.clicked() {
                    let norm = normalize_hex(hex);
                    def.color = norm.clone();
                    self.color_hex_buf = norm.unwrap_or_default();
                    changed = true;
                }
            }
        });

        ui.add_space(8.0);

        // Live preview box
        ui.label(egui::RichText::new(crate::tl_id!("ui.style_preview")).small().color(t.muted));
        egui::Frame::new().fill(t.editor).stroke(egui::Stroke::new(1.0, t.faint)).corner_radius(4.0).inner_margin(10.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(48.0);
            let color = resolve_preview_color(kind, &def, t);
            let mut text = egui::RichText::new(style_kind_label(kind)).size(def.size.min(34.0)).color(color);
            if def.bold {
                text = text.strong();
            }
            if def.italic {
                text = text.italics();
            }
            if kind == StyleKind::Code {
                text = text.monospace();
            }
            if let Some(fam) = def.font_family.as_deref() {
                let family = crate::fonts::named_family(fam);
                if ui.ctx().fonts(|f| f.definitions().families.contains_key(&family)) {
                    text = text.family(family);
                }
            }
            crate::bidi::styled_ui_label(ui, text);
        });

        if changed {
            *self.styles.get_mut(kind) = def.clamped();
            self.sync_preset_match();
        }
    }

    fn show_save_prompt(&mut self, ctx: &Context, t: &Tokens) {
        let Some(mut prompt) = self.save_prompt.take() else { return };
        let mut keep_open = true;
        let backdrop = modal_backdrop(ctx, "save-style-preset-backdrop");
        egui::Window::new(crate::tl_id!("ui.save_preset_title"))
            .title_bar(false)
            .order(egui::Order::Foreground)
            .frame(modal_frame(t))
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                stay_above(ui, backdrop);
                ui.set_width(320.0);
                modal_title(ui, t, crate::tl_id!("ui.save_preset_title"));
                ui.add_space(6.0);
                ui.label(egui::RichText::new(crate::tl_id!("ui.preset_name")).color(t.text));
                ui.add(egui::TextEdit::singleline(&mut prompt.name).desired_width(ui.available_width()));
                ui.add_space(8.0);
                let can_save = !prompt.name.trim().is_empty();
                ui.horizontal(|ui| {
                    if modal_button_enabled(ui, t, crate::tl_id!("ui.save"), true, can_save).clicked() {
                        let name = prompt.name.trim().to_string();
                        if let Some(id) = prompt.overwrite_id.as_deref()
                            && let Some(existing) = self.presets.iter_mut().find(|p| p.id == id && p.name == name)
                        {
                            existing.styles = self.styles.clone();
                            self.active_preset_id = Some(existing.id.clone());
                        } else {
                            let id = StylePreset::next_user_id(&name, &self.presets);
                            self.presets.push(StylePreset { id: id.clone(), name, builtin: false, styles: self.styles.clone() });
                            self.active_preset_id = Some(id);
                        }
                        self.preset_origin.clone_from(&self.active_preset_id);
                        self.presets_dirty = true;
                        keep_open = false;
                    }
                    if modal_button(ui, t, crate::tl_id!("ui.cancel"), false).clicked() {
                        keep_open = false;
                    }
                });
            });
        if keep_open {
            self.save_prompt = Some(prompt);
        }
    }
}

pub(crate) fn style_kind_label(kind: StyleKind) -> String {
    match kind {
        StyleKind::Heading1 => crate::i18n::format_message_id("ui.heading_level", &[("level", "1")]),
        StyleKind::Heading2 => crate::i18n::format_message_id("ui.heading_level", &[("level", "2")]),
        StyleKind::Heading3 => crate::i18n::format_message_id("ui.heading_level", &[("level", "3")]),
        StyleKind::Heading4 => crate::i18n::format_message_id("ui.heading_level", &[("level", "4")]),
        StyleKind::Heading5 => crate::i18n::format_message_id("ui.heading_level", &[("level", "5")]),
        StyleKind::Heading6 => crate::i18n::format_message_id("ui.heading_level", &[("level", "6")]),
        StyleKind::PageTitle => crate::tl_id!("ui.style_page_title").to_string(),
        StyleKind::Citation => crate::tl_id!("ui.style_citation").to_string(),
        StyleKind::Normal => crate::tl_id!("ui.style_normal").to_string(),
        StyleKind::Quote => crate::tl_id!("ui.quote_2").to_string(),
        StyleKind::Code => crate::tl_id!("ui.code_2").to_string(),
    }
}

fn resolve_preview_color(kind: StyleKind, def: &StyleDef, t: &Tokens) -> Color32 {
    if let Some(hex) = def.color.as_deref()
        && let Some(c) = crate::textcolour::shown_text(hex, t.editor, t.text)
    {
        return c;
    }
    match kind {
        StyleKind::Heading1 | StyleKind::Heading2 | StyleKind::Heading3 | StyleKind::Heading4 | StyleKind::Heading5 | StyleKind::Heading6 => t.strong,
        StyleKind::Citation | StyleKind::Quote => t.muted,
        _ => t.text,
    }
}

fn style_list_row(ui: &mut Ui, kind: StyleKind, def: &StyleDef, selected: bool, t: &Tokens) -> egui::Response {
    let label = style_kind_label(kind);
    let fit_size = (11.5 + (def.size - 14.5) * 0.42).clamp(9.5, 20.0);
    let color = resolve_preview_color(kind, def, t);
    let mut text = egui::RichText::new(&label).size(fit_size).color(color);
    if def.bold {
        text = text.strong();
    }
    if def.italic {
        text = text.italics();
    }
    if kind == StyleKind::Code {
        text = text.monospace();
    }
    let galley = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), selected, &label));
    if selected {
        ui.painter().rect_filled(rect, 3.0, t.row_selected);
        ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(1.0, t.accent), egui::StrokeKind::Inside);
    } else if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(rect, 3.0, t.row_hover);
    }
    if let Some(line) = crate::bidi::styled_line(ui, &galley) {
        line.paint(ui, egui::pos2(rect.left() + 6.0, rect.center().y - line.size.y / 2.0));
    } else {
        let at = egui::pos2(rect.left() + 6.0, rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(at, galley, color);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_modified_user_preset_defaults_to_updating_the_chosen_preset() {
        let mut saved = StyleSet::default();
        saved.normal.size = 24.0;
        let preset = StylePreset { id: "work".into(), name: "Work".into(), builtin: false, styles: saved.clone() };
        let mut dialog = Dialog::new(saved, vec![preset], None, false);
        dialog.styles.normal.size = 25.0;
        dialog.sync_preset_match();
        assert_eq!(dialog.active_preset_id, None);
        let prompt = dialog.save_preset_prompt();
        assert_eq!(prompt.overwrite_id.as_deref(), Some("work"));
        assert_eq!(prompt.name, "Work");
    }

    #[test]
    fn dialog_tracks_custom_and_saves_user_preset() {
        let mut dialog = Dialog::new(StyleSet::default(), Vec::new(), Some("Work".into()), false);
        assert_eq!(dialog.active_preset_id.as_deref(), Some(StylePreset::DEFAULT_ID));

        dialog.styles.heading1.size = 34.0;
        dialog.sync_preset_match();
        assert_eq!(dialog.active_preset_id, None, "modified style set becomes Custom");

        let id = StylePreset::next_user_id("My Style", &dialog.presets);
        dialog.presets.push(StylePreset { id: id.clone(), name: "My Style".into(), builtin: false, styles: dialog.styles.clone() });
        dialog.sync_preset_match();
        assert_eq!(dialog.active_preset_id.as_deref(), Some(id.as_str()));
    }
}
