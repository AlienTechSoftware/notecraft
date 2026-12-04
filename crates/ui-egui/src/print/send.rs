//! Sending the sheets to a printer (issue #168) with the suite's print crate from craft-libs: CUPS
//! on macOS and Linux; on Windows the printers Windows knows (EnumPrinters, local and shared) and
//! the job drawn into the XPS print API in this process, with no PDF viewer or other program
//! started.
//!
//! Listing the printers and sending a job each run on a thread of their own: lpstat, a printer on
//! the network or a sleeping driver can take seconds to answer, and the dialog stays usable
//! meanwhile.

use craft_print::{Duplex, Job, Printer, Scaling};
use egui::Context;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Whether the job prints on one side of the paper or both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sides {
    /// As the printer is set up to print.
    AsSet,
    One,
    /// Both sides, turned over on the long edge, as a book is.
    LongEdge,
    /// Both sides, turned over on the short edge, as a notepad is.
    ShortEdge,
}

impl Sides {
    pub fn duplex(self) -> Option<Duplex> {
        match self {
            Sides::AsSet => None,
            Sides::One => Some(Duplex::Off),
            Sides::LongEdge => Some(Duplex::LongEdge),
            Sides::ShortEdge => Some(Duplex::ShortEdge),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Sides::AsSet => crate::tl_id!("ui.print_sides_as_set"),
            Sides::One => crate::tl_id!("ui.print_one_sided"),
            Sides::LongEdge => crate::tl_id!("ui.print_two_sided_long_edge"),
            Sides::ShortEdge => crate::tl_id!("ui.print_two_sided_short_edge"),
        }
    }
}

/// News from the thread a job is sent on.
enum Progress {
    /// Sheets handed to the printer so far, of all (Windows; CUPS says nothing until it is done).
    Sheet(usize, usize),
    Done(Result<String, String>),
}

/// The printer, its choices and the job being sent.
pub struct Spooler {
    /// The printers, once they are listed.
    printers: Option<Vec<Printer>>,
    listing: Option<Receiver<Vec<Printer>>>,
    /// The printer chosen; `None` is the system's default printer.
    pub printer: Option<String>,
    pub copies: u32,
    pub sides: Sides,
    /// A printer without the sheet's paper prints on its own paper, the sheets shrunk to fit,
    /// rather than refusing the job.
    pub fit_printer_paper: bool,
    sending: Option<Receiver<Progress>>,
    sent_sheets: (usize, usize),
}

impl Spooler {
    /// Starts listing the printers. `remembered` is the printer printed on last; it is chosen
    /// again while it is there.
    pub fn new(remembered: Option<String>) -> Spooler {
        let (tell, listed) = channel();
        let spawned = std::thread::Builder::new().name("notecraft-printers".into()).spawn(move || {
            let _ = tell.send(craft_print::printers());
        });
        let mut spooler = Spooler {
            printers: None,
            listing: None,
            printer: remembered.filter(|name| !name.is_empty()),
            copies: 1,
            sides: Sides::AsSet,
            fit_printer_paper: false,
            sending: None,
            sent_sheets: (0, 0),
        };
        if spawned.is_ok() {
            spooler.listing = Some(listed);
        } else {
            spooler.found(craft_print::printers());
        }
        spooler
    }

    /// The dialog for tests and pictures: these printers, listed already.
    #[cfg(test)]
    pub fn with_printers(printers: Vec<Printer>, remembered: Option<String>) -> Spooler {
        let mut spooler = Spooler {
            printers: None,
            listing: None,
            printer: remembered,
            copies: 1,
            sides: Sides::AsSet,
            fit_printer_paper: false,
            sending: None,
            sent_sheets: (0, 0),
        };
        spooler.found(printers);
        spooler
    }

    /// The printers have been listed: in alphabetical order (Windows lists them in the order they
    /// were added), a printer chosen before that is gone is no longer chosen, and without a
    /// default printer the first one is, so a job always has somewhere to go.
    fn found(&mut self, mut printers: Vec<Printer>) {
        printers.sort_by_cached_key(|p| shown_name(p).to_lowercase());
        if self.printer.as_ref().is_some_and(|name| !printers.iter().any(|p| &p.name == name)) {
            self.printer = None;
        }
        if self.printer.is_none() && !printers.iter().any(|p| p.default) {
            self.printer = printers.first().map(|p| p.name.clone());
        }
        self.printers = Some(printers);
    }

    /// Whether the printers are still being listed.
    pub fn listing(&self) -> bool {
        self.listing.is_some()
    }

    /// Whether a job is being sent.
    pub fn sending(&self) -> bool {
        self.sending.is_some()
    }

    /// Whether there is a printer to send to and nothing is being sent.
    pub fn can_send(&self) -> bool {
        !self.sending() && self.target().is_some()
    }

    /// The printer the job goes to: the one chosen, else the default.
    pub fn target(&self) -> Option<&Printer> {
        let printers = self.printers.as_ref()?;
        match &self.printer {
            Some(name) => printers.iter().find(|p| &p.name == name),
            None => printers.iter().find(|p| p.default),
        }
    }

    /// Takes what the threads have said. Returns how a job ended, once it has.
    pub fn poll(&mut self, ctx: &Context) -> Option<Result<String, String>> {
        if let Some(listing) = &self.listing {
            match listing.try_recv() {
                Ok(printers) => {
                    self.listing = None;
                    self.found(printers);
                }
                Err(TryRecvError::Disconnected) => {
                    self.listing = None;
                    self.found(Vec::new());
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let mut ended = None;
        if let Some(sending) = &self.sending {
            loop {
                match sending.try_recv() {
                    Ok(Progress::Sheet(done, total)) => self.sent_sheets = (done, total),
                    Ok(Progress::Done(result)) => {
                        ended = Some(result);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        ended = Some(Err(crate::tl_id!("ui.print_job_stopped").to_string()));
                        break;
                    }
                }
            }
        }
        if ended.is_some() {
            self.sending = None;
        }
        if self.listing() || self.sending() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        ended
    }

    /// What the dialog says while a job is being sent.
    pub fn progress(&self) -> Option<String> {
        if !self.sending() {
            return None;
        }
        let (done, total) = self.sent_sheets;
        Some(if total > 0 {
            crate::i18n::format_message_id(
                "ui.print_sending_sheet_of",
                &[("sheet", &(done + 1).min(total).to_string()), ("total", &total.to_string())],
            )
        } else {
            crate::tl_id!("ui.print_sending").to_string()
        })
    }

    /// The printer, sides and copies.
    pub fn choices(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new(crate::tl_id!("ui.print_printer")).strong());
        let Some(printers) = &self.printers else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(crate::tl_id!("ui.print_finding_printers"));
            });
            return;
        };
        if printers.is_empty() {
            ui.weak(crate::tl_id!("ui.print_no_printers"));
            return;
        }
        let default = printers.iter().find(|p| p.default);
        let default_label = match default {
            Some(p) => crate::i18n::format_message_id("ui.print_default_printer_named", &[("name", shown_name(p))]),
            None => crate::tl_id!("ui.print_default_printer").to_string(),
        };
        let shown = match &self.printer {
            Some(name) => printers.iter().find(|p| &p.name == name).map_or_else(|| name.clone(), |p| shown_name(p).to_string()),
            None => default_label.clone(),
        };
        let mut chosen = self.printer.clone();
        egui::ComboBox::from_id_salt("print-printer").selected_text(shown).width(220.0).show_ui(ui, |ui| {
            if default.is_some() {
                ui.selectable_value(&mut chosen, None, default_label);
            }
            for printer in printers {
                let response = ui.selectable_value(&mut chosen, Some(printer.name.clone()), shown_name(printer));
                if !printer.description.is_empty() {
                    response.on_hover_text(&printer.name);
                }
            }
        });
        self.printer = chosen;
        // A printer that says it prints on one side only is not offered both.
        if self.target().and_then(|p| p.two_sided) != Some(false) {
            ui.horizontal(|ui| {
                ui.label(crate::tl_id!("ui.print_sides"));
                egui::ComboBox::from_id_salt("print-sides").selected_text(self.sides.label()).width(160.0).show_ui(ui, |ui| {
                    for sides in [Sides::AsSet, Sides::One, Sides::LongEdge, Sides::ShortEdge] {
                        ui.selectable_value(&mut self.sides, sides, sides.label());
                    }
                });
            });
        }
        ui.horizontal(|ui| {
            ui.label(crate::tl_id!("ui.print_copies"));
            ui.add(egui::DragValue::new(&mut self.copies).range(1..=99));
        });
        ui.checkbox(&mut self.fit_printer_paper, crate::tl_id!("ui.print_fit_printer_paper"));
    }

    /// The job for the choices as they are now.
    pub fn job(&self, title: &str) -> Job {
        let two_sided = self.target().and_then(|p| p.two_sided) != Some(false);
        Job {
            printer: self.printer.clone(),
            copies: self.copies.clamp(1, 99),
            collate: true,
            duplex: if two_sided { self.sides.duplex() } else { None },
            scaling: if self.fit_printer_paper { Scaling::ShrinkToFit } else { Scaling::Exact },
            title: if title.trim().is_empty() { "NoteCraft".to_string() } else { title.to_string() },
            ..Default::default()
        }
    }

    /// Sends `pdf` to the chosen printer, on a thread of its own.
    pub fn send(&mut self, pdf: Vec<u8>, title: &str, ctx: &Context) -> Result<(), String> {
        let job = self.job(title);
        let (tell, sending) = channel();
        let ctx = ctx.clone();
        std::thread::Builder::new()
            .name("notecraft-print-job".into())
            .spawn(move || {
                let mut progress = |done: usize, total: usize| {
                    let _ = tell.send(Progress::Sheet(done, total));
                    ctx.request_repaint();
                };
                let result = craft_print::submit_with_progress(&pdf, &job, &mut progress).map_err(|e| e.to_string());
                let _ = tell.send(Progress::Done(result));
                ctx.request_repaint();
            })
            .map_err(|e| e.to_string())?;
        self.sent_sheets = (0, 0);
        self.sending = Some(sending);
        Ok(())
    }
}

/// What a printer is called in the list: its description where the spooler gives one (a CUPS queue
/// name cannot hold spaces), else its name.
fn shown_name(printer: &Printer) -> &str {
    if printer.description.is_empty() { &printer.name } else { &printer.description }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn printer(name: &str, default: bool, two_sided: Option<bool>) -> Printer {
        Printer { name: name.into(), description: String::new(), default, two_sided }
    }

    #[test]
    fn the_default_printer_is_used_unless_another_is_chosen() {
        let spooler = Spooler::with_printers(vec![printer("Office", false, None), printer("Home", true, None)], None);
        assert_eq!(spooler.printer, None, "nothing is chosen: the default is used");
        assert_eq!(spooler.target().map(|p| p.name.as_str()), Some("Home"));
        assert!(spooler.can_send());
        assert_eq!(spooler.job("Notes").printer, None, "the job goes to the system's default printer");
    }

    #[test]
    fn the_printer_printed_on_last_is_chosen_again_while_it_is_there() {
        let printers = vec![printer("Office", false, None), printer("Home", true, None)];
        let spooler = Spooler::with_printers(printers.clone(), Some("Office".into()));
        assert_eq!(spooler.job("Notes").printer.as_deref(), Some("Office"));
        let gone = Spooler::with_printers(printers, Some("Gone".into()));
        assert_eq!(gone.printer, None, "a printer that has gone falls back to the default");
    }

    #[test]
    fn without_a_default_the_first_printer_is_chosen_and_without_printers_nothing_is_sent() {
        let spooler =
            Spooler::with_printers(vec![printer("Office", false, None), printer("iR-ADV", false, None), printer("Home", false, None)], None);
        assert_eq!(spooler.printer.as_deref(), Some("Home"), "a job always has a printer to go to: the first in the list");
        let names: Vec<&str> = spooler.printers.iter().flatten().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Home", "iR-ADV", "Office"], "the list is alphabetical, whatever the case");
        let none = Spooler::with_printers(Vec::new(), None);
        assert!(!none.can_send(), "there is nowhere to send to: save a PDF instead");
    }

    #[test]
    fn the_job_carries_the_copies_the_sides_and_the_scaling() {
        let mut spooler = Spooler::with_printers(vec![printer("Duplex", true, Some(true)), printer("Simplex", false, Some(false))], None);
        spooler.copies = 3;
        spooler.sides = Sides::LongEdge;
        let job = spooler.job("  ");
        assert_eq!((job.copies, job.collate, job.duplex, job.scaling), (3, true, Some(Duplex::LongEdge), Scaling::Exact));
        assert_eq!(job.title, "NoteCraft", "an untitled page prints under the app's name");
        spooler.fit_printer_paper = true;
        spooler.printer = Some("Simplex".into());
        let job = spooler.job("Plans");
        assert_eq!(job.duplex, None, "a one-sided printer is not asked for both sides");
        assert_eq!(job.scaling, Scaling::ShrinkToFit);
        assert_eq!(job.title, "Plans");
    }
}
