//! File > Options > Customize the Ribbon (issue #568): the person's own groups of commands, to
//! add, name, put on a tab, order, hide and fill, and a reset to the ribbon as it comes.
//!
//! Every control is an ordinary button, box or list, reached with Tab and worked with Enter or
//! Space, so the window is used from the keyboard as the rest are. The groups are only kept when
//! Save is pressed; Cancel leaves the ribbon as it was.

use super::{NoteCraftApp, modal_backdrop, modal_button, modal_frame, modal_title, stay_above};
use crate::ribbon_custom::{self, Command, Group, MOST_COMMANDS, MOST_GROUPS, TABS};
use egui::Context;

/// The groups as Customize the Ribbon is changing them.
pub(super) struct Editing {
    groups: Vec<Group>,
    /// The group whose commands are shown below the list.
    chosen: usize,
}

impl NoteCraftApp {
    /// Opens Customize the Ribbon with the groups as they are.
    pub(super) fn open_customize_ribbon(&mut self) {
        self.customizing = Some(Editing { groups: self.custom_groups.clone(), chosen: 0 });
    }

    /// Keeps `groups` as the ribbon's own groups, and in the settings.
    pub fn set_custom_groups(&mut self, groups: Vec<Group>) {
        match self.session.settings.set(ribbon_custom::KEY, &ribbon_custom::save(&groups)) {
            Ok(()) => {
                self.custom_groups = ribbon_custom::load(&ribbon_custom::save(&groups));
                self.say(crate::tl_id!("ui.ribbon_groups_saved"));
            }
            Err(e) => self.complain(&e.to_string()),
        }
    }

    /// The ribbon as it comes: none of the person's groups.
    pub fn reset_custom_groups(&mut self) {
        self.set_custom_groups(Vec::new());
    }

    /// The person's groups, by name, tab and commands, for `ui.inspect`.
    pub(super) fn custom_groups_state(&self) -> serde_json::Value {
        serde_json::Value::Array(
            self.custom_groups
                .iter()
                .map(|g| serde_json::json!({"name": g.name, "tab": g.tab, "shown": g.shown, "commands": g.commands.iter().map(|c| c.id()).collect::<Vec<_>>()}))
                .collect(),
        )
    }

    pub(super) fn customize_ribbon_window(&mut self, ctx: &Context) {
        let Some(mut editing) = self.customizing.take() else { return };
        let tokens = self.tokens;
        let (mut keep, mut save, mut reset) = (true, false, false);
        let backdrop = modal_backdrop(ctx, "customize-ribbon-backdrop");
        egui::Window::new(crate::tl_id!("ui.customize_the_ribbon"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .fixed_size(egui::vec2(560.0, 0.0))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(modal_frame(&tokens))
            .show(ctx, |ui| {
                stay_above(ui, backdrop);
                modal_title(ui, &tokens, crate::tl_id!("ui.customize_the_ribbon"));
                ui.label(egui::RichText::new(crate::tl_id!("ui.customize_the_ribbon_about")).size(11.5).color(tokens.muted));
                ui.add_space(6.0);
                let groups = &mut editing.groups;
                let mut remove: Option<usize> = None;
                let mut shift: Option<(usize, isize)> = None;
                egui::ScrollArea::vertical().id_salt("custom-groups").max_height(180.0).show(ui, |ui| {
                    if groups.is_empty() {
                        ui.weak(crate::tl_id!("ui.no_custom_groups_yet"));
                    }
                    for (i, group) in groups.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.radio(editing.chosen == i, "").on_hover_text(crate::tl_id!("ui.custom_group_commands_below")).clicked() {
                                editing.chosen = i;
                            }
                            let name = ui.add(
                                egui::TextEdit::singleline(&mut group.name).desired_width(150.0).hint_text(crate::tl_id!("ui.custom_group_name")),
                            );
                            if name.gained_focus() {
                                editing.chosen = i;
                            }
                            egui::ComboBox::from_id_salt(("custom-group-tab", i)).width(90.0).selected_text(crate::tl!(group.tab)).show_ui(
                                ui,
                                |ui| {
                                    for tab in TABS {
                                        if ui.selectable_label(group.tab == tab, crate::tl!(tab)).clicked() {
                                            group.tab = tab;
                                        }
                                    }
                                },
                            );
                            ui.checkbox(&mut group.shown, crate::tl_id!("ui.custom_group_shown"));
                            // i18n-exempt: arrow and cross glyphs, named by their hover text
                            if ui.small_button("\u{25B2}").on_hover_text(crate::tl_id!("ui.move_up")).clicked() {
                                shift = Some((i, -1));
                            }
                            // i18n-exempt: arrow and cross glyphs, named by their hover text
                            if ui.small_button("\u{25BC}").on_hover_text(crate::tl_id!("ui.move_down")).clicked() {
                                shift = Some((i, 1));
                            }
                            // i18n-exempt: arrow and cross glyphs, named by their hover text
                            if ui.small_button("\u{2715}").on_hover_text(crate::tl_id!("ui.remove_custom_group")).clicked() {
                                remove = Some(i);
                            }
                        });
                    }
                });
                if let Some((i, by)) = shift {
                    ribbon_custom::shift(groups, i, by);
                    editing.chosen = i.checked_add_signed(by).filter(|to| *to < groups.len()).unwrap_or(i);
                }
                if let Some(i) = remove {
                    groups.remove(i);
                    editing.chosen = editing.chosen.min(groups.len().saturating_sub(1));
                }
                if groups.len() < MOST_GROUPS && ui.button(crate::tl_id!("ui.new_custom_group")).clicked() {
                    groups.push(Group::new(crate::tl_id!("ui.new_group_name")));
                    editing.chosen = groups.len() - 1;
                }
                ui.separator();
                if let Some(group) = groups.get_mut(editing.chosen) {
                    ui.label(egui::RichText::new(crate::i18n::format_message_id("ui.commands_in_group", &[("name", &group.name)])).strong());
                    let mut drop: Option<usize> = None;
                    let mut nudge: Option<(usize, isize)> = None;
                    for (i, command) in group.commands.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(command.label());
                            // i18n-exempt: arrow and cross glyphs, named by their hover text
                            if ui.small_button("\u{25B2}").on_hover_text(crate::tl_id!("ui.move_up")).clicked() {
                                nudge = Some((i, -1));
                            }
                            // i18n-exempt: arrow and cross glyphs, named by their hover text
                            if ui.small_button("\u{25BC}").on_hover_text(crate::tl_id!("ui.move_down")).clicked() {
                                nudge = Some((i, 1));
                            }
                            // i18n-exempt: arrow and cross glyphs, named by their hover text
                            if ui.small_button("\u{2715}").on_hover_text(crate::tl_id!("ui.remove_command")).clicked() {
                                drop = Some(i);
                            }
                        });
                    }
                    if let Some((i, by)) = nudge {
                        ribbon_custom::shift(&mut group.commands, i, by);
                    }
                    if let Some(i) = drop {
                        group.commands.remove(i);
                    }
                    if group.commands.len() < MOST_COMMANDS {
                        let offered: Vec<Command> = Command::ALL.into_iter().filter(|c| !group.commands.contains(c)).collect();
                        let mut added = None;
                        egui::ComboBox::from_id_salt("custom-group-add").width(220.0).selected_text(crate::tl_id!("ui.add_a_command")).show_ui(
                            ui,
                            |ui| {
                                for command in offered {
                                    if ui.selectable_label(false, command.label()).clicked() {
                                        added = Some(command);
                                    }
                                }
                            },
                        );
                        if let Some(command) = added {
                            group.commands.push(command);
                        }
                    }
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(crate::tl_id!("ui.reset_ribbon_groups")).on_hover_text(crate::tl_id!("ui.reset_ribbon_groups_tip")).clicked() {
                        reset = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if modal_button(ui, &tokens, crate::tl_id!("ui.save_custom_groups"), true).clicked() {
                            save = true;
                        }
                        if modal_button(ui, &tokens, crate::tl_id!("ui.cancel"), false).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            keep = false;
                        }
                    });
                });
            });
        if reset {
            self.reset_custom_groups();
            keep = false;
        } else if save {
            self.set_custom_groups(editing.groups.clone());
            keep = false;
        }
        if keep {
            self.customizing = Some(editing);
        }
    }
}
