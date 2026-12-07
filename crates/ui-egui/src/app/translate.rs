//! Review > Translate in the window (issue #521): the dialog that names the service, sends the
//! words when asked, shows the translation, and then replaces the selection or makes a translated
//! copy of the page. The parts without a window are in [`crate::translate`].

use super::{NoteCraftApp, modal_backdrop, modal_button, modal_button_enabled, modal_frame, modal_title, params, path_str, stay_above};
use crate::translate::{self, Slot};
use egui::{Align2, Context, Key, vec2};
use notecraft_engine::Output;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// What is being translated.
pub(super) enum Scope {
    /// Words of the caret's line: the selection, or the whole line when nothing is selected.
    Line { block: usize, cell: Option<(usize, usize)>, range: (usize, usize), selected: bool },
    /// The open page: its title and the words of its blocks.
    Page { dir: PathBuf, title: String, slots: Vec<Slot> },
}

/// Review > Translate's dialog.
pub(super) struct Translate {
    scope: Scope,
    /// The words sent, in order: for a page, its title first.
    texts: Vec<String>,
    target: String,
    service: String,
    key: String,
    busy: Option<Receiver<Result<Vec<String>, String>>>,
    answer: Option<Vec<String>>,
    problem: Option<String>,
}

impl Translate {
    /// Points the dialog at a service and a language, as typing them in would.
    #[cfg(test)]
    pub(super) fn set_for_test(&mut self, service: &str, target: &str) {
        self.service = service.to_string();
        self.target = target.to_string();
    }
}

impl NoteCraftApp {
    /// Review > Translate Selection (`page` false) or Translate Page.
    pub(super) fn open_translate(&mut self, page: bool) {
        let settings = &self.session.settings;
        let service = settings.get(translate::SERVICE_SETTING).unwrap_or_default();
        let key = settings.get(translate::KEY_SETTING).unwrap_or_default();
        let target = settings.get(translate::TARGET_SETTING).filter(|t| translate::LANGUAGES.iter().any(|(c, _)| c == t)).unwrap_or_else(|| {
            let ui = crate::i18n::current_code();
            let ui = ui.split(['-', '_']).next().unwrap_or("en").to_string();
            if ui == "en" { "fr".to_string() } else { ui }
        });
        let Some(ed) = self.editor.as_mut() else {
            self.say(crate::tl_id!("ui.open_a_page_first"));
            return;
        };
        let (scope, texts) = if page {
            if self.page_conflict {
                self.say(crate::tl_id!("ui.page_is_read_only"));
                return;
            }
            let pieces = translate::pieces(&ed.blocks);
            let title = ed.title.trim().to_string();
            let mut texts = vec![title.clone()];
            texts.extend(pieces.iter().map(|(_, t)| t.clone()));
            (Scope::Page { dir: ed.dir.clone(), title, slots: pieces.into_iter().map(|(s, _)| s).collect() }, texts)
        } else {
            Self::place_caret_for_format(ed);
            let Some(caret) = ed.caret.as_ref() else {
                self.say(crate::tl_id!("ui.click_in_the_page_first_then_use_the_ribbon"));
                return;
            };
            let (lo, hi) = (caret.selection.0.min(caret.selection.1), caret.selection.0.max(caret.selection.1));
            let selected = hi > lo;
            let range = if selected { (lo, hi) } else { (0, caret.text.chars().count()) };
            let words: String = caret.text.chars().skip(range.0).take(range.1 - range.0).collect();
            (Scope::Line { block: caret.block, cell: caret.cell, range, selected }, vec![words])
        };
        if !texts.iter().any(|t| t.chars().any(char::is_alphabetic)) {
            self.say(crate::tl_id!("ui.translate_nothing"));
            return;
        }
        self.dialog =
            Some(super::Dialog::Translate(Box::new(Translate { scope, texts, target, service, key, busy: None, answer: None, problem: None })));
    }

    /// Draws the dialog; false once it is done with.
    pub(super) fn translate_dialog(&mut self, ctx: &Context, dialog: &mut Translate) -> bool {
        if let Some(busy) = dialog.busy.as_ref() {
            match busy.try_recv() {
                Ok(Ok(texts)) => {
                    dialog.answer = Some(texts);
                    dialog.busy = None;
                }
                Ok(Err(why)) => {
                    dialog.problem = Some(why);
                    dialog.busy = None;
                }
                Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(150)),
                Err(TryRecvError::Disconnected) => {
                    dialog.problem = Some(crate::tl_id!("ui.translate_service_odd_answer").to_string());
                    dialog.busy = None;
                }
            }
        }
        let t = self.tokens;
        let service = translate::service(&dialog.service);
        let title = match &dialog.scope {
            Scope::Page { .. } => crate::tl_id!("ui.translate_title_page"),
            Scope::Line { selected: true, .. } => crate::tl_id!("ui.translate_title_selection"),
            Scope::Line { .. } => crate::tl_id!("ui.translate_title_paragraph"),
        };
        enum Choice {
            Cancel,
            Send,
            Replace,
            Below,
            Copy,
            Page,
        }
        let mut choice = None;
        let backdrop = modal_backdrop(ctx, "translate-backdrop");
        egui::Window::new(crate::tl_id!("ui.translate"))
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .fixed_size(vec2(480.0, 0.0))
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .frame(modal_frame(&t))
            .show(ctx, |ui| {
                stay_above(ui, backdrop);
                modal_title(ui, &t, title);
                let sent: String = dialog.texts.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("\n");
                egui::ScrollArea::vertical().id_salt("translate-source").max_height(90.0).show(ui, |ui| {
                    ui.add(egui::Label::new(egui::RichText::new(sent).color(t.muted)).wrap());
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(crate::tl_id!("ui.translate_into"));
                    egui::ComboBox::from_id_salt("translate-target").selected_text(translate::language_name(&dialog.target)).show_ui(ui, |ui| {
                        for (code, name) in translate::LANGUAGES {
                            if ui.selectable_label(dialog.target == code, name).clicked() && dialog.target != code {
                                dialog.target = code.to_string();
                                dialog.answer = None;
                            }
                        }
                    });
                });
                ui.add_space(4.0);
                ui.label(crate::tl_id!("ui.translate_service"));
                ui.add(egui::TextEdit::singleline(&mut dialog.service).desired_width(460.0).hint_text(crate::tl_id!("ui.translate_service_hint")));
                ui.label(egui::RichText::new(crate::tl_id!("ui.translate_key")).size(11.5).color(t.muted));
                ui.add(egui::TextEdit::singleline(&mut dialog.key).desired_width(460.0).password(true));
                match &service {
                    None if dialog.service.trim().is_empty() => {
                        ui.label(egui::RichText::new(crate::tl_id!("ui.translate_no_service")).size(11.5).color(t.muted));
                    }
                    None => {
                        ui.colored_label(t.warn, crate::tl_id!("ui.translate_service_bad"));
                    }
                    Some(address) => {
                        let host = translate::host(address);
                        ui.label(
                            egui::RichText::new(crate::i18n::format_message_id("ui.translate_will_send", &[("host", host)]))
                                .size(11.5)
                                .color(t.muted),
                        );
                    }
                }
                if let Some(problem) = &dialog.problem {
                    ui.colored_label(t.warn, problem);
                }
                if let Some(answer) = &dialog.answer {
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(crate::tl_id!("ui.translate_preview")).strong().color(t.text));
                    let shown: String = answer.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("\n");
                    egui::ScrollArea::vertical().id_salt("translate-answer").max_height(160.0).show(ui, |ui| {
                        ui.add(egui::Label::new(egui::RichText::new(shown).color(t.text)).wrap());
                    });
                    if matches!(dialog.scope, Scope::Page { .. }) {
                        ui.label(egui::RichText::new(crate::tl_id!("ui.translate_page_note")).size(11.5).color(t.muted));
                    }
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if modal_button(ui, &t, crate::tl_id!("ui.cancel"), false).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                        choice = Some(Choice::Cancel);
                    }
                    if dialog.busy.is_some() {
                        ui.spinner();
                        ui.label(crate::tl_id!("ui.translate_busy"));
                    } else if dialog.answer.is_none() {
                        let label = match &service {
                            Some(address) => crate::i18n::format_message_id("ui.translate_send", &[("host", translate::host(address))]),
                            None => crate::tl_id!("ui.translate").to_string(),
                        };
                        if modal_button_enabled(ui, &t, &label, true, service.is_some()).clicked() {
                            choice = Some(Choice::Send);
                        }
                    } else {
                        match dialog.scope {
                            Scope::Line { selected, .. } => {
                                let replace =
                                    if selected { crate::tl_id!("ui.translate_replace") } else { crate::tl_id!("ui.translate_replace_line") };
                                if modal_button(ui, &t, replace, true).clicked() {
                                    choice = Some(Choice::Replace);
                                }
                                if modal_button(ui, &t, crate::tl_id!("ui.translate_insert_below"), false).clicked() {
                                    choice = Some(Choice::Below);
                                }
                            }
                            Scope::Page { .. } => {
                                if modal_button(ui, &t, crate::tl_id!("ui.translate_make_page"), true).clicked() {
                                    choice = Some(Choice::Page);
                                }
                            }
                        }
                        if modal_button(ui, &t, crate::tl_id!("ui.translate_copy"), false).clicked() {
                            choice = Some(Choice::Copy);
                        }
                    }
                });
            });
        let Some(choice) = choice else { return true };
        let answer = dialog.answer.clone().unwrap_or_default();
        match choice {
            Choice::Cancel => return false,
            Choice::Send => {
                let Some(address) = service else { return true };
                let settings = &self.session.settings;
                let _ = settings.set(translate::SERVICE_SETTING, &address);
                let _ = settings.set(translate::KEY_SETTING, dialog.key.trim());
                let _ = settings.set(translate::TARGET_SETTING, &dialog.target);
                let (send, receive) = mpsc::channel();
                let (key, target, texts) = (dialog.key.clone(), dialog.target.clone(), dialog.texts.clone());
                // An empty title is not sent: the service may not take an empty piece.
                let work = move || {
                    let sent: Vec<String> = texts.iter().filter(|t| !t.is_empty()).cloned().collect();
                    let answer = translate::request(&address, &key, &target, &sent)
                        .map(|mut back| texts.iter().map(|t| if t.is_empty() { String::new() } else { back.remove(0) }).collect());
                    let _ = send.send(answer);
                };
                // A browser has no threads; there the request only says it needs the desktop.
                #[cfg(not(target_arch = "wasm32"))]
                std::thread::spawn(work);
                #[cfg(target_arch = "wasm32")]
                work();
                dialog.busy = Some(receive);
                dialog.problem = None;
                return true;
            }
            Choice::Copy => {
                let text = answer.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("\n");
                match self.clipboard.set_text(&text) {
                    Ok(()) => self.say(crate::tl_id!("ui.translate_copied")),
                    Err(e) => self.complain(&e.to_string()),
                }
            }
            Choice::Replace => {
                if let (Scope::Line { block, cell, range, .. }, Some(text)) = (&dialog.scope, answer.first()) {
                    self.replace_in_caret_line(*block, *cell, *range, text);
                }
            }
            Choice::Below => {
                if let Some(text) = answer.first() {
                    let format = self.editor.as_ref().map(|e| e.format);
                    if let Some(format) = format {
                        let block = notecraft_formats::markdown::Block::Paragraph(
                            vec![notecraft_formats::markdown::Span { text: text.clone(), ..Default::default() }],
                            Vec::new(),
                        );
                        let snippet = notecraft_formats::boxes::write(format, &[block], None);
                        self.insert_snippet_blocks(&snippet);
                    }
                }
            }
            Choice::Page => {
                if let Scope::Page { dir, title, slots } = &dialog.scope {
                    let (dir, title, slots) = (dir.clone(), title.clone(), slots.clone());
                    let target = dialog.target.clone();
                    if let Err(why) = self.make_translated_page(&dir, &title, &slots, &answer, &target) {
                        dialog.problem = Some(why);
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Copies the page in `dir` beside it, in its section, with the translation in place of its
    /// words and a title that names the language, and opens the copy.
    fn make_translated_page(&mut self, dir: &std::path::Path, title: &str, slots: &[Slot], answer: &[String], target: &str) -> Result<(), String> {
        self.save_now();
        let section = dir.parent().ok_or_else(|| crate::tl_id!("ui.page_is_read_only").to_string())?;
        let Some(Output::Path(copy)) = self.run("node.copy", &params(&[("path", &path_str(dir)), ("to", &path_str(section))])) else {
            return Err(self.status.clone());
        };
        let page = notecraft_store::page::load_page(&copy).map_err(|e| e.to_string())?;
        let (blocks, boxes) = notecraft_formats::boxes::read(page.format, &page.body);
        let words = answer.get(1..).unwrap_or_default();
        let translated = translate::put_back(&blocks, slots, words);
        let body = notecraft_formats::boxes::write(page.format, &translated, boxes.as_deref());
        if self.run("page.save", &params(&[("path", &path_str(&copy)), ("body", &body)])).is_none() {
            return Err(self.status.clone());
        }
        let new_title = match answer.first().filter(|t| !t.trim().is_empty()) {
            Some(t) => t.trim().to_string(),
            None => crate::i18n::format_message_id(
                "ui.translate_page_title",
                &[
                    ("title", if title.is_empty() { crate::tl_id!("ui.untitled_page") } else { title }),
                    ("language", translate::language_name(target)),
                ],
            ),
        };
        let _ = self.run("node.title", &params(&[("path", &path_str(&copy)), ("title", &new_title)]));
        self.session.refresh();
        self.open_page(&copy);
        self.say(crate::i18n::format_message_id("ui.translate_page_made", &[("title", &new_title)]));
        Ok(())
    }
}
