//! Review > Translate in the window (issue #521): the dialog that names the service, sends the
//! words when asked, shows the translation, and then replaces the selection or makes a translated
//! copy of the page. The parts without a window are in [`crate::translate`].

use super::{NoteCraftApp, modal_backdrop, modal_button, modal_button_enabled, modal_frame, modal_title, params, path_str, stay_above};
use crate::translate::{self, Slot};
use egui::{Align2, Context, Key, vec2};
use notecraft_engine::Output;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};

fn default_target(locale: &str) -> &str {
    let code = locale.split(['-', '_']).next().unwrap_or_default();
    if code != "en" && translate::LANGUAGES.iter().any(|(known, _)| *known == code) { code } else { "fr" }
}

/// What is being translated.
pub(super) enum Scope {
    /// Words of the caret's line: the selection, or the whole line when nothing is selected.
    Line { block: usize, cell: Option<(usize, usize)>, range: (usize, usize), selected: bool, line: String },
    /// The open page: its title and the words of its blocks.
    Page { title: String, slots: Vec<Slot> },
}

/// The page and editing revision the text/slots came from. A save of that same
/// revision is harmless, but a reload or a different edit can invalidate its offsets.
struct Source {
    dir: PathBuf,
    page_id: Option<String>,
    generation: u64,
    body: String,
    title: String,
    title_buf: String,
}

impl Source {
    fn capture(ed: &super::Editor) -> Self {
        Self {
            dir: ed.dir.clone(),
            page_id: ed.page_id.clone(),
            generation: ed.generation,
            body: ed.body_to_save(),
            title: ed.title.clone(),
            title_buf: ed.title_buf.clone(),
        }
    }

    fn matches(&self, ed: &super::Editor) -> bool {
        self.dir == ed.dir
            && self.page_id == ed.page_id
            && self.generation == ed.generation
            && self.title == ed.title
            && self.title_buf == ed.title_buf
            && self.body == ed.body_to_save()
    }
}

/// Review > Translate's dialog.
pub(super) struct Translate {
    scope: Scope,
    source: Source,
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
    pub(super) fn page(&self) -> &std::path::Path {
        &self.source.dir
    }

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
        let title_pending = |ed: &super::Editor| ed.title_buf.trim() != if ed.titled { ed.title.as_str() } else { "" };
        if page && self.editor.as_ref().is_some_and(title_pending) {
            // Save the body first: committing a matching title can rewrite its first heading.
            // Neither change should occur between capturing the translation and applying it.
            self.take_saves(true);
            self.check_page_changes();
            if self.page_conflict {
                self.say(crate::tl_id!("ui.page_is_read_only"));
                return;
            }
            if !self.save_page_here((false, false)) {
                return;
            }
            self.save_pending_title();
            if self.editor.as_ref().is_some_and(title_pending) {
                return;
            }
        }
        let settings = &self.session.settings;
        let service = settings.get(translate::SERVICE_SETTING).unwrap_or_default();
        let key = settings.get(translate::KEY_SETTING).unwrap_or_default();
        let target = settings.get(translate::TARGET_SETTING).filter(|t| translate::LANGUAGES.iter().any(|(c, _)| c == t)).unwrap_or_else(|| {
            let ui = crate::i18n::current_code();
            default_target(&ui).to_string()
        });
        let Some(ed) = self.editor.as_mut() else {
            self.say(crate::tl_id!("ui.open_a_page_first"));
            return;
        };
        let source = Source::capture(ed);
        let (scope, texts) = if page {
            if self.page_conflict {
                self.say(crate::tl_id!("ui.page_is_read_only"));
                return;
            }
            // Derive the slots from the serialized snapshot the copy will read,
            // not transient editor blocks (Markdown can omit empty paragraphs).
            let (blocks, _) = notecraft_formats::boxes::read(ed.format, &source.body);
            let pieces = translate::pieces(&blocks);
            let title = ed.title.trim().to_string();
            let mut texts = vec![title.clone()];
            texts.extend(pieces.iter().map(|(_, t)| t.clone()));
            (Scope::Page { title, slots: pieces.into_iter().map(|(s, _)| s).collect() }, texts)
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
            (Scope::Line { block: caret.block, cell: caret.cell, range, selected, line: caret.text.clone() }, vec![words])
        };
        if !texts.iter().any(|t| t.chars().any(char::is_alphabetic)) {
            self.say(crate::tl_id!("ui.translate_nothing"));
            return;
        }
        self.dialog = Some(super::Dialog::Translate(Box::new(Translate {
            scope,
            source,
            texts,
            target,
            service,
            key,
            busy: None,
            answer: None,
            problem: None,
        })));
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
                    ui.add_enabled_ui(dialog.busy.is_none(), |ui| {
                        egui::ComboBox::from_id_salt("translate-target").selected_text(translate::language_name(&dialog.target)).show_ui(ui, |ui| {
                            for (code, name) in translate::LANGUAGES {
                                if ui.selectable_label(dialog.target == code, name).clicked() && dialog.busy.is_none() && dialog.target != code {
                                    dialog.target = code.to_string();
                                    dialog.answer = None;
                                }
                            }
                        });
                    });
                });
                ui.add_space(4.0);
                ui.label(crate::tl_id!("ui.translate_service"));
                ui.add(
                    egui::TextEdit::singleline(&mut dialog.service)
                        .id(egui::Id::new("translate-service-field"))
                        .desired_width(460.0)
                        .hint_text(crate::tl_id!("ui.translate_service_hint")),
                );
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
        if matches!(choice, Choice::Replace | Choice::Below) {
            self.take_saves(true);
            self.take_ink_save(true);
            self.check_page_changes();
            if let Err(why) = self.check_translation_source(&dialog.source).and_then(|ed| {
                let current = match (&dialog.scope, &ed.caret) {
                    (Scope::Line { block, cell, line, .. }, Some(caret)) => {
                        !ed.locked && ed.writable && caret.block == *block && caret.cell == *cell && caret.text == *line
                    }
                    _ => false,
                };
                if current { Ok(()) } else { Err(Self::stale_translation()) }
            }) {
                dialog.problem = Some(why);
                return true;
            }
        }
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
                if let Scope::Page { title, slots } = &dialog.scope
                    && let Err(why) = self.make_translated_page(&dialog.source, title, slots, &answer, &dialog.target)
                {
                    dialog.problem = Some(why);
                    return true;
                }
            }
        }
        false
    }

    fn stale_translation() -> String {
        crate::tl_id!("ui.the_page_changed_try_again").to_string()
    }

    fn check_translation_source(&self, source: &Source) -> Result<&super::Editor, String> {
        let Some(ed) = self.editor.as_ref().filter(|ed| !self.page_conflict && !self.show_source && source.matches(ed)) else {
            return Err(Self::stale_translation());
        };
        // The watcher may not yet have seen an external change (or may be unavailable).
        // Compare the live file with what this window last loaded/saved as well.
        let node = notecraft_store::tree::read_node(&ed.dir).ok_or_else(Self::stale_translation)?;
        let page = notecraft_store::page::load_page(&ed.dir).map_err(|e| e.to_string())?;
        if node.kind != notecraft_model::NodeKind::Page
            || ed.page_id.as_ref().is_some_and(|id| id != &node.id)
            || page.body != ed.saved_body
            || page.title != ed.title
            || page.read_only != ed.locked
            || page.format != ed.format
        {
            return Err(Self::stale_translation());
        }
        Ok(ed)
    }

    /// Copies the source beside itself with its translation and opens the copy.
    fn make_translated_page(&mut self, source: &Source, title: &str, slots: &[Slot], answer: &[String], target: &str) -> Result<(), String> {
        self.take_saves(true);
        self.take_ink_save(true);
        self.check_page_changes();
        let ed = self.check_translation_source(source)?;
        if ed.locked || !ed.writable {
            return Err(crate::tl_id!("ui.page_is_read_only").to_string());
        }
        if !self.save_page_here((false, false)) {
            return Err(if self.page_conflict { Self::stale_translation() } else { self.status.clone() });
        }
        self.save_ink_here();
        self.save_pending_title();
        if self.is_dirty() {
            return Err(self.status.clone());
        }
        // Saving the pending title may have renamed the source folder
        // (issue #1093); the editor is where the page is now.
        let (expected, dir) = {
            let ed = self.editor.as_ref().filter(|ed| ed.page_id == source.page_id).ok_or_else(Self::stale_translation)?;
            (ed.saved_body.clone(), ed.dir.clone())
        };
        let dir: &Path = &dir;
        let section = dir.parent().ok_or_else(|| crate::tl_id!("ui.page_is_read_only").to_string())?;
        // Check again under the notebook writer used by other windows before copying.
        let (output, _) = self
            .session
            .run_with_page("node.copy", &params(&[("path", &path_str(dir)), ("to", &path_str(section))]), dir, &expected)
            .map_err(|e| e.to_string())?;
        let Output::Path(copy) = output else {
            return Err(Self::stale_translation());
        };
        let page = notecraft_store::page::load_page(&copy).map_err(|e| e.to_string())?;
        if page.body != expected {
            // An outside file writer does not share the notebook lock. Never put
            // translations back by slot if even the copied body has changed.
            return Err(Self::stale_translation());
        }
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
        // Naming the copy renamed its folder too (issue #1093).
        let copy = match self.run("node.title", &params(&[("path", &path_str(&copy)), ("title", &new_title)])) {
            Some(Output::Path(moved)) => moved,
            _ => copy,
        };
        self.open_page(&copy);
        self.say(crate::i18n::format_message_id("ui.translate_page_made", &[("title", &new_title)]));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(markdown: bool) -> (notecraft_store::testing::TempDir, NoteCraftApp, PathBuf) {
        let tmp = notecraft_store::testing::TempDir::new("translate-checked-copy");
        let settings = notecraft_store::Settings::at(tmp.path().join("settings.toml"));
        let mut session = notecraft_engine::Session::new(&tmp.path().join("notebooks"), settings).expect("session");
        let sample = notecraft_engine::sample::create_sample(&mut session, None).expect("sample");
        let (page, body) = if markdown { (sample.md_page, "Hello\n\nWorld\n") } else { (sample.html_page, "<p>Hello</p>") };
        notecraft_store::page::save_body(&page, body).expect("set source body");
        let mut app = NoteCraftApp::new(session);
        app.open_path(&page.to_string_lossy());
        (tmp, app, page)
    }

    #[test]
    fn default_target_is_a_selectable_service_language() {
        assert_eq!(default_target("ur-PK"), "fr");
        assert_eq!(default_target("en"), "fr");
        assert_eq!(default_target("de-DE"), "de");
    }

    #[test]
    fn stale_translation_source_is_rejected_before_making_a_copy() {
        let (_tmp, mut app, page) = fixture(false);
        let source = Source::capture(app.editor.as_ref().expect("editor"));
        assert!(app.check_translation_source(&source).is_ok());
        notecraft_store::page::save_body(&page, "<p>Updated text</p>").expect("outside update");
        assert!(app.check_translation_source(&source).is_err(), "rejected even before the watcher reloads");
        let section = page.parent().expect("section");
        let entries = || std::fs::read_dir(section).expect("section entries").count();
        let before = entries();
        let result = app.make_translated_page(&source, "Title", &[Slot { block: 0, cell: None }], &["New title".into(), "Bonjour".into()], "fr");
        assert!(result.is_err());
        assert_eq!(entries(), before, "no stale copy is created");
        assert!(notecraft_store::page::load_page(&page).expect("source").body.contains("Updated text"));
    }

    #[test]
    fn markdown_copy_uses_saved_slots_when_empty_editor_blocks_disappear() {
        use notecraft_formats::markdown::Block;
        let (_tmp, mut app, page) = fixture(true);
        app.editor.as_mut().expect("markdown editor").blocks.insert(0, Block::Paragraph(vec![], vec![]));
        app.open_translate(true);
        let Some(super::super::Dialog::Translate(dialog)) = app.dialog.take() else { panic!("translation dialog") };
        let Scope::Page { title, slots } = &dialog.scope else { panic!("page scope") };
        assert_eq!(&dialog.texts[1..], ["Hello", "World"]);
        app.make_translated_page(&dialog.source, title, slots, &["New title".into(), "Bonjour".into(), "Monde".into()], "fr")
            .expect("translated markdown copy");
        let copy = &app.editor.as_ref().expect("translated editor").dir;
        assert_ne!(*copy, page);
        let body = notecraft_store::page::load_page(copy).expect("copy").body;
        assert_eq!(body.trim(), "Bonjour\n\nMonde");
        assert_eq!(notecraft_store::page::load_page(&page).expect("source").body.trim(), "Hello\n\nWorld");
    }

    #[test]
    fn page_translation_commits_a_pending_title_before_taking_its_snapshot() {
        let (_tmp, mut app, page) = fixture(false);
        app.editor.as_mut().expect("editor").title_buf = "Renamed source".into();
        app.open_translate(true);
        let Some(super::super::Dialog::Translate(dialog)) = app.dialog.take() else { panic!("translation dialog") };
        let Scope::Page { title, slots } = &dialog.scope else { panic!("page scope") };
        assert_eq!(title, "Renamed source");
        assert_eq!(dialog.texts.first().map(String::as_str), Some("Renamed source"));
        app.make_translated_page(&dialog.source, title, slots, &["Titre traduit".into(), "Bonjour".into()], "fr").expect("make copy");
        // Committing the pending title renamed the source folder too (#1093).
        let source = page.parent().expect("section").join("renamed-source");
        assert_eq!(notecraft_store::page::load_page(&source).expect("source").title, "Renamed source");
        assert_eq!(app.editor.as_ref().expect("copy").title, "Titre traduit");
    }

    #[test]
    fn a_current_translation_can_make_a_copy_without_changing_its_source() {
        let (_tmp, mut app, page) = fixture(false);
        let source = Source::capture(app.editor.as_ref().expect("editor"));
        app.make_translated_page(&source, "Title", &[Slot { block: 0, cell: None }], &["New title".into(), "Bonjour".into()], "fr")
            .expect("translated copy");
        let copy = &app.editor.as_ref().expect("copy editor").dir;
        assert_ne!(copy, &page);
        assert!(notecraft_store::page::load_page(copy).expect("copy").body.contains("Bonjour"));
        assert!(notecraft_store::page::load_page(&page).expect("source").body.contains("Hello"));
    }
}
