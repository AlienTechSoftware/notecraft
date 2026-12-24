//! Review > Linked Notes in the window (issue #522): a session the person starts with a source
//! they choose, while which every paragraph written on a page is tied to that source, and a pane
//! that lists the page's linked paragraphs and opens their sources again.
//!
//! OneNote's Linked Notes docks the window beside the browser or document being read, and notes
//! the page or file each paragraph was written against. NoteCraft does not look at other programs:
//! the source is what the person typed, pasted or picked (a web address, a file, a NoteCraft page),
//! so nothing is recorded that they did not choose. Starting docks the window as View > Dock to
//! Desktop does. The session is off until it is started, and nothing is kept outside the page.

use super::NoteCraftApp;
#[cfg(target_os = "android")]
use crate::filepicker as rfd;
use egui::{Context, Ui};
use notecraft_model::linked::{Kind, Source};
use notecraft_store::paragraphs::LinkedParagraph;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Linked Notes' state in a window.
#[derive(Default)]
pub(super) struct LinkedNotes {
    /// Whether the pane is shown beside the page.
    pub open: bool,
    /// The source paragraphs are tied to while a session runs; `None` when none is.
    pub session: Option<Source>,
    /// What is typed in the pane's source box.
    pub typed: String,
    /// The page's body as last tied: what is written after it is what the session ties.
    base: Option<(PathBuf, String)>,
    /// Why the last start was refused.
    pub problem: Option<String>,
    /// The page's linked paragraphs, read again when the page changes.
    listed: Option<(PathBuf, Option<crate::windows::Revision>, Vec<LinkedParagraph>)>,
}

impl LinkedNotes {
    /// Lets go of what was read from a page in `section`, which was locked.
    pub fn forget_in(&mut self, section: &std::path::Path) {
        self.base.take_if(|(page, _)| page.starts_with(section));
        self.listed.take_if(|(page, _, _)| page.starts_with(section));
    }
}

impl NoteCraftApp {
    /// Review > Linked Notes: shows or hides the pane.
    pub fn toggle_linked_notes(&mut self) {
        self.linked_notes.open = self.prefer_navigation || !self.linked_notes.open;
        self.prefer_navigation = false;
        self.linked_notes_last = true;
    }

    /// Whether a Linked Notes session is running.
    pub fn linked_notes_running(&self) -> bool {
        self.linked_notes.session.is_some()
    }

    /// Starts a Linked Notes session with the source `text` names: a web address, a
    /// `notecraft:` link to a page, or a file on this computer. The window docks to the side of
    /// the screen, as OneNote's does, unless it is docked already.
    pub fn start_linked_notes(&mut self, ctx: &Context, text: &str) -> Result<(), String> {
        let Some(source) = Source::from_text(text) else {
            let why = crate::tl_id!("ui.linked_notes_no_source").to_string();
            self.linked_notes.problem = Some(why.clone());
            return Err(why);
        };
        let problem = match source.kind {
            Kind::File if !Path::new(&source.target).is_file() => Some(crate::tl_id!("ui.linked_notes_no_such_file").to_string()),
            Kind::Page if !matches!(self.resolve_source_page(&source.target), Some(notecraft_store::links::Link::Node(_))) => {
                Some(crate::tl_id!("ui.linked_notes_no_such_page").to_string())
            }
            _ => None,
        };
        if let Some(why) = problem {
            self.linked_notes.problem = Some(why.clone());
            return Err(why);
        }
        // What is on the page now was not written against this source.
        self.save_now();
        self.linked_notes.base = self.editor.as_ref().map(|ed| (ed.dir.clone(), ed.saved_body.clone()));
        self.linked_notes.problem = None;
        self.linked_notes.typed = source.target.clone();
        self.say(crate::i18n::format_message_id("ui.linked_notes_started", &[("source", &source.title)]));
        self.linked_notes.session = Some(source);
        self.prefer_navigation = false;
        self.linked_notes.open = true;
        if !self.is_docked() {
            self.toggle_dock(ctx);
        }
        Ok(())
    }

    /// Stops the session. What was tied stays tied; the window stays where it is.
    pub fn stop_linked_notes(&mut self) {
        self.save_now();
        self.tie_linked_notes();
        if self.linked_notes.session.take().is_some() {
            self.say(crate::tl_id!("ui.linked_notes_stopped"));
        }
        self.linked_notes.base = None;
    }

    fn resolve_source_page(&self, target: &str) -> Option<notecraft_store::links::Link> {
        let mut roots = vec![self.session.root().to_path_buf()];
        roots.extend(self.session.opened_elsewhere().iter().cloned());
        let here = self.editor.as_ref().map(|ed| ed.dir.clone()).unwrap_or_else(|| self.session.root().to_path_buf());
        Some(notecraft_store::links::resolve_in(&roots, &here, target))
    }

    /// While a session runs, the paragraphs written since the page was last tied are tied to its
    /// source, once the page is saved. Called every frame; it does nothing until there is something
    /// to tie.
    pub(super) fn tie_linked_notes(&mut self) {
        let Some(source) = self.linked_notes.session.clone() else { return };
        let Some(ed) = self.editor.as_ref() else { return };
        if self.page_conflict || self.saver.busy() || ed.saving.is_some() {
            return;
        }
        let (dir, saved) = (ed.dir.clone(), ed.saved_body.clone());
        match &self.linked_notes.base {
            Some((was, body)) if *was == dir => {
                if *body == saved {
                    return;
                }
                let old = body.clone();
                match notecraft_store::paragraphs::link_written(&dir, &old, &source) {
                    Ok(tied) => {
                        if tied > 0 {
                            // The links are in the page's head: the window's own write.
                            self.page_revision = crate::windows::Revision::read(&dir).ok();
                            self.linked_notes.listed = None;
                        }
                    }
                    Err(e) => log::warn!("linked notes: {e}"),
                }
                self.linked_notes.base = Some((dir, saved));
            }
            // Another page: what it already has was not written in this session.
            _ => self.linked_notes.base = Some((dir, saved)),
        }
    }

    /// The page's linked paragraphs changed outside a Linked Notes session: they are read again.
    #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
    pub(super) fn linked_paragraphs_changed(&mut self) {
        self.linked_notes.listed = None;
    }

    /// The open page's paragraphs that have a source.
    pub fn linked_paragraphs(&mut self) -> Vec<LinkedParagraph> {
        let Some(dir) = self.editor.as_ref().map(|ed| ed.dir.clone()) else { return Vec::new() };
        let stamp = crate::windows::Revision::read(&dir).ok();
        if let Some((d, s, list)) = &self.linked_notes.listed
            && *d == dir
            && *s == stamp
        {
            return list.clone();
        }
        let list = notecraft_store::paragraphs::linked_paragraphs(&dir).unwrap_or_default();
        self.linked_notes.listed = Some((dir, stamp, list.clone()));
        list
    }

    /// Opens a source again: a web page in the browser, a page in this window, a file in the
    /// program the system has for it (after the same warning an attachment gets).
    pub fn open_linked_source(&mut self, ctx: &Context, source: &Source) {
        match source.kind {
            Kind::Web => {
                ctx.open_url(egui::OpenUrl::new_tab(source.target.clone()));
                self.say(crate::i18n::format_message_id("ui.opened_url_in_the_browser", &[("url", &source.target)]));
            }
            Kind::Page => self.follow_link(ctx, &source.target.clone()),
            // A moment in a recording (issue #261) plays from that moment.
            #[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
            Kind::Recording => self.play_recording_moment(source),
            #[cfg(any(target_arch = "wasm32", target_os = "android"))]
            Kind::Recording => self.complain(crate::tl_id!("ui.recording_desktop_required")),
            Kind::File => {
                let file = PathBuf::from(&source.target);
                if !file.is_file() {
                    self.complain(crate::tl_id!("ui.linked_notes_no_such_file"));
                } else if self.attachment_consent.allows(&file) {
                    if let Err(e) = super::open_file_for_viewer(&file) {
                        self.complain(&crate::i18n::format_message_id("ui.the_file_could_not_be_opened_error", &[("error", &e.to_string())]));
                    }
                } else {
                    self.dialog = Some(super::Dialog::OpenAttachmentWarning { path: file, suppress: false });
                }
            }
        }
    }

    /// Takes the source off the paragraph at `block`.
    pub fn unlink_paragraph(&mut self, block: usize) {
        let Some(dir) = self.editor.as_ref().map(|ed| ed.dir.clone()) else { return };
        self.save_now();
        match notecraft_store::paragraphs::unlink_paragraph(&dir, block) {
            Ok(_) => {
                self.page_revision = crate::windows::Revision::read(&dir).ok();
                self.linked_notes.listed = None;
            }
            Err(e) => self.complain(&e.to_string()),
        }
    }

    /// What `ui.inspect` reports.
    pub(super) fn linked_notes_state(&self) -> Value {
        let paragraphs = self.editor.as_ref().and_then(|ed| notecraft_store::paragraphs::linked_paragraphs(&ed.dir).ok()).unwrap_or_default();
        json!({
            "open": self.linked_notes.open,
            "running": self.linked_notes.session.as_ref().map(|s| json!({"kind": s.kind.id(), "target": s.target, "title": s.title})),
            "problem": self.linked_notes.problem,
            "paragraphs": paragraphs.iter().map(|p| json!({"block": p.block, "source": p.source.target, "kind": p.source.kind.id()})).collect::<Vec<_>>(),
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn pick_source_file(&mut self) {
        if let Some(file) = rfd::FileDialog::new().set_title(crate::tl_id!("ui.linked_notes_choose_file")).pick_file() {
            self.linked_notes.typed = file.to_string_lossy().into_owned();
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn pick_source_file(&mut self) {}

    /// The Linked Notes pane, beside the page.
    pub(super) fn linked_notes_panel(&mut self, ui: &mut Ui) {
        self.tie_linked_notes();
        if self.prefer_navigation || !self.linked_notes.open {
            return;
        }
        let ctx = ui.ctx().clone();
        let tokens = self.tokens;
        let paragraphs = self.linked_paragraphs();
        let blocks = self.editor.as_ref().map(|ed| ed.blocks.clone()).unwrap_or_default();
        let running = self.linked_notes.session.clone();
        let problem = self.linked_notes.problem.clone();
        let mut typed = self.linked_notes.typed.clone();
        let (mut close, mut start, mut stop, mut browse) = (false, false, false, false);
        let (mut open, mut go, mut unlink) = (None::<Source>, None::<usize>, None::<usize>);
        let panel = if self.compact {
            egui::Panel::right("linked-notes-compact").resizable(false).exact_size(ui.available_width())
        } else {
            egui::Panel::right("linked-notes")
                .resizable(true)
                .default_size(300.0)
                .size_range(220.0..=(ui.available_width() - 324.0).clamp(220.0, 600.0))
        };
        panel.show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.strong(crate::tl_id!("ui.linked_notes"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(crate::tl_id!("ui.close")).clicked() {
                        close = true;
                    }
                });
            });
            match &running {
                Some(source) => {
                    ui.label(crate::i18n::format_message_id("ui.linked_notes_linking_to", &[("source", &source.title)]));
                    ui.label(egui::RichText::new(&source.target).small().color(tokens.muted));
                    if ui.button(crate::tl_id!("ui.linked_notes_stop")).clicked() {
                        stop = true;
                    }
                }
                None => {
                    ui.label(egui::RichText::new(crate::tl_id!("ui.linked_notes_about")).small().color(tokens.muted));
                    ui.add(
                        egui::TextEdit::singleline(&mut typed).hint_text(crate::tl_id!("ui.linked_notes_source_hint")).desired_width(f32::INFINITY),
                    )
                    .labelled_by(ui.label(crate::tl_id!("ui.linked_notes_source")).id);
                    ui.horizontal(|ui| {
                        if ui.button(crate::tl_id!("ui.linked_notes_browse")).clicked() {
                            browse = true;
                        }
                        if ui.add_enabled(!typed.trim().is_empty(), egui::Button::new(crate::tl_id!("ui.linked_notes_start"))).clicked() {
                            start = true;
                        }
                    });
                    if let Some(why) = &problem {
                        ui.label(egui::RichText::new(why).small().color(tokens.warn));
                    }
                }
            }
            ui.separator();
            ui.label(egui::RichText::new(crate::tl_id!("ui.linked_notes_on_this_page")).strong());
            if paragraphs.is_empty() {
                ui.label(egui::RichText::new(crate::tl_id!("ui.linked_notes_none")).small().color(tokens.muted));
            }
            egui::ScrollArea::vertical().id_salt("linked-notes-list").auto_shrink([false, false]).show(ui, |ui| {
                for (n, p) in paragraphs.iter().enumerate() {
                    ui.push_id(n, |ui| {
                        let words = blocks
                            .get(p.block)
                            .map(|b| notecraft_formats::render::blocks_to_text(std::slice::from_ref(b)))
                            .unwrap_or_default()
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ");
                        let shown: String =
                            if words.chars().count() > 80 { format!("{}\u{2026}", words.chars().take(79).collect::<String>()) } else { words };
                        if ui.link(shown).clicked() {
                            go = Some(p.block);
                        }
                        ui.label(egui::RichText::new(&p.source.title).small().color(tokens.muted)).on_hover_text(&p.source.target);
                        ui.horizontal(|ui| {
                            let open_label = crate::i18n::format_message_id("ui.linked_notes_open_source", &[("source", &p.source.title)]);
                            if ui.small_button(crate::tl_id!("ui.linked_notes_open")).on_hover_text(open_label).clicked() {
                                open = Some(p.source.clone());
                            }
                            if ui.small_button(crate::tl_id!("ui.linked_notes_unlink")).clicked() {
                                unlink = Some(p.block);
                            }
                        });
                        ui.separator();
                    });
                }
            });
        });
        self.linked_notes.typed = typed.clone();
        if close {
            self.linked_notes.open = false;
        }
        if browse {
            self.pick_source_file();
        }
        if start {
            let _ = self.start_linked_notes(&ctx, &typed);
        }
        if stop {
            self.stop_linked_notes();
        }
        if let Some(source) = open {
            self.open_linked_source(&ctx, &source);
        }
        if let Some(block) = go {
            self.go_to_block(&ctx, block);
        }
        if let Some(block) = unlink {
            self.unlink_paragraph(block);
        }
    }
}
