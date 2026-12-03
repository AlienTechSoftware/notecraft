//! Copy Text from Picture (issue #274): the printed text of a picture, or of one or every page
//! of a printout, shown for review before it is copied. Draw > Ink to Text (issue #271) uses the
//! same review for handwriting drawn as a picture: there the text is inserted into the page in
//! place of the ink, and it can be typed or corrected when recognition reads nothing.
//!
//! The text comes from [`notecraft_engine::picture_text`]: what was read when the page was
//! opened, while the picture is unchanged, or else the picture read now with the models on this
//! computer (the setting `ocr_models`). Nothing is uploaded, and the pictures are never changed.
//! Reading runs off the window's thread; the dialog shows how far it has got, and says so plainly
//! when recognition is not set up, when a picture cannot be read, or when no text was found.

use crate::theme::Tokens;
use egui::{Align2, Context, vec2};
use notecraft_engine::PictureTextError;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

/// What the text is taken from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// One picture.
    Picture,
    /// One page of a printout.
    PrintoutPage,
    /// Every page of a printout, in order.
    Printout,
    /// Handwriting picked up on the page, drawn as a picture (Ink to Text).
    Handwriting,
    /// A handwritten equation picked up on the page, drawn as a picture (Ink to Math, issue #272).
    /// What is read is the start of its TeX, shown drawn as the equation it makes.
    Math,
}

impl Scope {
    /// Whether the picture is ink on the page, whose review ends in the page rather than on the
    /// clipboard.
    pub fn is_ink(self) -> bool {
        matches!(self, Scope::Handwriting | Scope::Math)
    }
}

/// The reading, to run on a thread of its own or, where there is none, at once.
type Work = Box<dyn FnOnce() + Send>;

/// News from the reading thread.
enum News {
    /// This many pictures are read.
    Read(usize),
    /// Every picture is read: their texts in order, or why not.
    Done(Result<Vec<String>, PictureTextError>),
}

/// Where the dialog is.
#[derive(Debug, PartialEq)]
enum State {
    Reading {
        done: usize,
    },
    /// The text, for review. The person may change it before copying.
    Ready,
    /// No text was found.
    Empty,
    NotSetUp,
    Failed(String),
}

/// The dialog while it is open.
pub struct Dialog {
    scope: Scope,
    pictures: Vec<PathBuf>,
    total: usize,
    state: State,
    news: Option<Receiver<News>>,
    /// The text as read, then as the person edits it.
    pub text: String,
    copied: bool,
}

/// What a frame of the dialog asked for.
#[derive(Default, Debug, PartialEq)]
pub struct Outcome {
    pub closed: bool,
    /// Put this text on the clipboard.
    pub copy: Option<String>,
    /// Ask for the folder with the recognition models, then read again.
    pub choose_models: bool,
    /// Put this text in the page in place of the handwriting (Ink to Text), or this TeX as an
    /// equation (Ink to Math).
    pub insert: Option<String>,
}

impl Dialog {
    /// Starts reading `pictures` (their files, in order) with the models in `models`.
    pub fn start(scope: Scope, pictures: Vec<PathBuf>, models: Option<PathBuf>) -> Dialog {
        let total = pictures.len();
        let (tell, news) = std::sync::mpsc::channel();
        let work: Work = {
            let pictures = pictures.clone();
            Box::new(move || {
                let mut texts = Vec::with_capacity(pictures.len());
                for (i, picture) in pictures.iter().enumerate() {
                    match notecraft_engine::picture_text(models.as_deref(), picture) {
                        Ok(text) => texts.push(text),
                        Err(e) => {
                            let _ = tell.send(News::Done(Err(e)));
                            return;
                        }
                    }
                    let _ = tell.send(News::Read(i + 1));
                }
                let _ = tell.send(News::Done(Ok(texts)));
            })
        };
        // A browser has no threads to start: there the pictures are read at once.
        let work = std::sync::Arc::new(std::sync::Mutex::new(Some(work)));
        let run = |work: &std::sync::Mutex<Option<Work>>| {
            if let Some(work) = work.lock().ok().and_then(|mut w| w.take()) {
                work();
            }
        };
        let in_thread = std::sync::Arc::clone(&work);
        if std::thread::Builder::new().name("notecraft-picture-text".into()).spawn(move || run(&in_thread)).is_err() {
            run(&work);
        }
        let mut dialog = Dialog { scope, pictures, total, state: State::Reading { done: 0 }, news: Some(news), text: String::new(), copied: false };
        dialog.take_news();
        dialog
    }

    /// The pictures being read, for reading them again with other models.
    pub fn pictures(&self) -> &[PathBuf] {
        &self.pictures
    }

    pub fn scope(&self) -> Scope {
        self.scope
    }

    /// Whether the pictures are still being read.
    pub fn reading(&self) -> bool {
        matches!(self.state, State::Reading { .. })
    }

    /// Whether recognition was found not set up.
    pub fn not_set_up(&self) -> bool {
        self.state == State::NotSetUp
    }

    /// The text was put on the clipboard.
    pub fn mark_copied(&mut self) {
        self.copied = true;
    }

    /// Takes what the reading thread has said since the last frame.
    fn take_news(&mut self) {
        let Some(news) = &self.news else { return };
        loop {
            match news.try_recv() {
                Ok(News::Read(done)) => self.state = State::Reading { done },
                Ok(News::Done(result)) => {
                    self.news = None;
                    self.state = match result {
                        Ok(texts) => {
                            self.text = join(&texts, self.scope);
                            if self.text.trim().is_empty() { State::Empty } else { State::Ready }
                        }
                        Err(PictureTextError::NotSetUp) => State::NotSetUp,
                        Err(PictureTextError::Failed(why)) => State::Failed(why),
                    };
                    return;
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    self.news = None;
                    self.state = State::Failed(crate::tl_id!("ui.picture_text_reading_stopped").to_string());
                    return;
                }
            }
        }
    }

    pub fn show(&mut self, ctx: &Context, t: &Tokens) -> Outcome {
        self.take_news();
        if self.reading() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let mut out = Outcome::default();
        let backdrop = crate::app::modal_backdrop(ctx, "picture-text-modal-backdrop");
        let title = match self.scope {
            Scope::Picture => crate::tl_id!("ui.copy_text_from_picture"),
            Scope::PrintoutPage => crate::tl_id!("ui.copy_text_from_this_printout_page"),
            Scope::Printout => crate::tl_id!("ui.copy_text_from_all_printout_pages"),
            Scope::Handwriting => crate::tl_id!("ui.ink_to_text"),
            Scope::Math => crate::tl_id!("ui.ink_to_math"),
        };
        let handwriting = self.scope.is_ink();
        let math = self.scope == Scope::Math;
        let screen = ctx.content_rect();
        let width = (screen.width() - 52.0).clamp(1.0, 560.0);
        egui::Window::new(title)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .frame(crate::app::modal_frame(t))
            .max_width(width)
            .show(ctx, |ui| {
                crate::app::stay_above(ui, backdrop);
                // A fixed width: the text arriving must not move the buttons under the pointer.
                ui.set_width(width);
                crate::app::modal_title(ui, t, title);
                match &self.state {
                    State::Reading { done } => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            if self.total > 1 {
                                ui.label(crate::i18n::format_message_id(
                                    "ui.picture_text_reading_page_of",
                                    &[("done", &(done + 1).min(self.total).to_string()), ("total", &self.total.to_string())],
                                ));
                            } else {
                                ui.label(crate::tl_id!("ui.picture_text_reading"));
                            }
                        });
                    }
                    State::Ready => {}
                    State::Empty => {
                        ui.label(match self.scope {
                            Scope::Printout => crate::tl_id!("ui.picture_text_none_in_printout"),
                            Scope::Handwriting | Scope::Math => crate::tl_id!("ui.ink_to_text_none_found"),
                            _ => crate::tl_id!("ui.picture_text_none_found"),
                        });
                    }
                    State::NotSetUp => {
                        ui.label(crate::tl_id!("ui.picture_text_not_set_up"));
                    }
                    State::Failed(why) => {
                        ui.colored_label(t.warn, crate::i18n::format_message_id("ui.picture_text_failed", &[("error", why)]));
                    }
                }
                let mut equation = None;
                // The text to review: what was read, or for handwriting also what was not, where the
                // person types what it says, so the ink can become text without recognition.
                if self.state == State::Ready || (handwriting && !self.reading()) {
                    if handwriting && self.state != State::Ready {
                        ui.add_space(6.0);
                    }
                    let label = ui.label(match self.scope {
                        Scope::Math => crate::tl_id!("ui.ink_to_math_review"),
                        Scope::Handwriting => crate::tl_id!("ui.ink_to_text_review"),
                        _ => crate::tl_id!("ui.picture_text_review"),
                    });
                    ui.add_space(6.0);
                    let rows = if math { 3 } else { 8 };
                    egui::ScrollArea::vertical().max_height((screen.height() * 0.5).clamp(120.0, 360.0)).show(ui, |ui| {
                        let edit =
                            egui::TextEdit::multiline(&mut self.text).desired_width(f32::INFINITY).desired_rows(rows).id_salt("picture-text-edit");
                        // TeX is code: its backslashes and braces read best in a fixed-width font.
                        let edit = if math { edit.code_editor() } else { edit };
                        ui.add(edit).labelled_by(label.id);
                    });
                    // The equation as it will look in the page, so a wrong symbol shows before it goes in.
                    if math {
                        equation = crate::ink_text::equation(&self.text);
                        ui.add_space(6.0);
                        ui.label(crate::tl_id!("ui.ink_to_math_preview"));
                        egui::Frame::new().fill(t.panel).inner_margin(8.0).corner_radius(4.0).show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            if let Some(tex) = &equation {
                                crate::mathview::display(ui, tex, 20.0, t.text);
                            } else {
                                ui.weak(crate::tl_id!("ui.ink_to_math_nothing_yet"));
                            }
                        });
                    }
                }
                ui.add_space(8.0);
                ui.weak(match self.scope {
                    Scope::Math => crate::tl_id!("ui.ink_to_math_language"),
                    Scope::Handwriting => crate::tl_id!("ui.ink_to_text_language"),
                    _ => crate::tl_id!("ui.picture_text_language"),
                });
                if self.copied {
                    ui.label(crate::tl_id!("ui.picture_text_copied"));
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    let (close, primary) = if handwriting {
                        (crate::tl_id!("ui.cancel"), false)
                    } else {
                        (crate::tl_id!("ui.close"), matches!(self.state, State::Reading { .. } | State::Empty | State::Failed(_)))
                    };
                    if crate::app::modal_button(ui, t, close, primary).clicked() {
                        out.closed = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if handwriting {
                            let ready = !self.reading() && if math { equation.is_some() } else { !self.text.trim().is_empty() };
                            let insert = if math { crate::tl_id!("ui.ink_to_math_insert") } else { crate::tl_id!("ui.ink_to_text_insert") };
                            if crate::app::modal_button_enabled(ui, t, insert, true, ready).clicked() {
                                out.insert = Some(self.text.clone());
                            }
                        } else if self.state == State::Ready && crate::app::modal_button(ui, t, crate::tl_id!("ui.copy_text"), true).clicked() {
                            out.copy = Some(self.text.clone());
                        }
                        if self.state == State::NotSetUp
                            && crate::app::modal_button(ui, t, crate::tl_id!("ui.choose_the_models_folder"), true).clicked()
                        {
                            out.choose_models = true;
                        }
                    });
                });
            });
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            out.closed = true;
        }
        out
    }
}

/// The texts of the pictures as one text. The pages of a printout are kept apart by a blank line.
fn join(texts: &[String], scope: Scope) -> String {
    let texts: Vec<&str> = texts.iter().map(|t| t.trim_end()).collect();
    match scope {
        Scope::Printout => texts.into_iter().filter(|t| !t.trim().is_empty()).collect::<Vec<_>>().join("\n\n"),
        // An equation is one line of TeX, however the recogniser broke the writing into rows.
        Scope::Math => texts.iter().flat_map(|t| t.lines()).map(str::trim).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" "),
        _ => texts.join("\n"),
    }
}

/// The printout a picture is a page of: the file it was made from, when `src` names a printout
/// page (`assets/report.pdf.printout-002.png`).
pub fn printout_source(src: &str) -> Option<&str> {
    let (source, page) = src.rsplit_once(".printout-")?;
    let number = page.strip_suffix(".png")?;
    (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())).then_some(source)
}

/// Whether a models folder has the two files recognition needs.
pub fn models_folder_is_complete(folder: &std::path::Path) -> bool {
    folder.join("text-detection.onnx").is_file() && folder.join("text-recognition.onnx").is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printout_pages_are_told_from_other_pictures() {
        assert_eq!(printout_source("assets/report.pdf.printout-002.png"), Some("assets/report.pdf"));
        assert_eq!(printout_source("assets/photo.png"), None);
        assert_eq!(printout_source("assets/report.pdf.printout-.png"), None);
        assert_eq!(printout_source("assets/report.pdf.printout-2a.png"), None);
    }

    #[test]
    fn printout_pages_are_kept_apart_and_empty_pages_dropped() {
        let texts = vec!["Page one\n".to_string(), String::new(), "Page three".to_string()];
        assert_eq!(join(&texts, Scope::Printout), "Page one\n\nPage three");
        assert_eq!(join(&["Total 4.50\n".to_string()], Scope::Picture), "Total 4.50");
        assert_eq!(join(&["x^2 +\n\n y = 3\n".to_string()], Scope::Math), "x^2 + y = 3", "an equation read in rows is one line of TeX");
    }
}
