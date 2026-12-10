//! Print to NoteCraft (issue #818): documents printed into NoteCraft's print folder become
//! printouts in a notebook, the way OneNote's printer sends them to OneNote.
//!
//! A printer (or a person saving a PDF) writes the document into the print folder, a folder
//! beside the settings file. A watcher thread looks at the folder twice a second. A PDF whose
//! size and time have not changed since the last look is complete: it is moved into the
//! folder's own `.taking` folder, so no other window takes it too, and handed to the window with
//! the document's title. The window sends it where File > Options > Send to NoteCraft says
//! ([`Destination`]), asking in Select Location in NoteCraft by default, and removes the file
//! once it is on a page. A print that cannot be made into a printout is moved to `not-sent`.
//!
//! This module owns the folder and the setting. The page editor owns making the printout
//! ([`crate::printout`]) and putting it on a page.

// The web and Android builds keep the setting but watch no folder: they have nothing to print with.
#![cfg_attr(any(target_arch = "wasm32", target_os = "android"), allow(dead_code))]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The printer's name, as the system's printer list and the PDF menu show it.
pub const PRINTER: &str = "Send to NoteCraft";

// The printer itself is a different thing on each system: one file each, chosen here.
#[cfg(target_os = "windows")]
#[path = "send_to.win.rs"]
mod printer;
#[cfg(target_os = "macos")]
#[path = "send_to.mac.rs"]
mod printer;
#[cfg(target_os = "linux")]
#[path = "send_to.lnx.rs"]
mod printer;

/// Which kind of printer this system has, for what Options says about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrinterKind {
    /// No printer can be added here: the web and Android.
    None,
    /// A printer in the system's printer list, added with an administrator's permission.
    Printer,
    /// An entry in the Print dialog's PDF menu (macOS).
    PdfMenu,
}

impl PrinterKind {
    pub fn here() -> PrinterKind {
        if cfg!(target_os = "macos") {
            PrinterKind::PdfMenu
        } else if cfg!(any(target_os = "windows", target_os = "linux")) {
            PrinterKind::Printer
        } else {
            PrinterKind::None
        }
    }
}

/// Where the Send to NoteCraft printer stands, as Options shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PrinterState {
    /// Not looked for yet.
    #[default]
    Unknown,
    Looking,
    Installed,
    Missing,
    /// Being added or removed.
    Working,
    /// Adding or removing it did not work, and why.
    Failed(String),
}

/// What the printer's thread reports.
enum PrinterNews {
    Looked(bool),
    Added(Result<(), String>, bool),
    Removed(Result<(), String>, bool),
}

/// What became of adding or removing the printer, for the window to say.
pub(crate) enum PrinterDone {
    Added,
    Removed,
    Failed(String),
}

/// The Send to NoteCraft printer: looked for, added and removed on a thread of its own, since
/// each can wait on the spooler or on the person answering a permission prompt.
#[derive(Default)]
pub(crate) struct Printer {
    state: PrinterState,
    news: Option<std::sync::mpsc::Receiver<PrinterNews>>,
}

impl Printer {
    pub(crate) fn state(&self) -> &PrinterState {
        &self.state
    }

    #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
    fn start(&mut self, inbox: &Path, wake: impl Fn() + Send + 'static, work: fn(&Path) -> PrinterNews, state: PrinterState) {
        let (tell, news) = std::sync::mpsc::channel();
        let inbox = inbox.to_path_buf();
        let spawned = std::thread::Builder::new().name("notecraft-send-to-printer".into()).spawn(move || {
            let _ = tell.send(work(&inbox));
            wake();
        });
        if spawned.is_ok() {
            self.state = state;
            self.news = Some(news);
        }
    }

    /// Looks for the printer once.
    pub(crate) fn look(&mut self, inbox: &Path, wake: impl Fn() + Send + 'static) {
        if self.state != PrinterState::Unknown {
            return;
        }
        #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
        self.start(inbox, wake, |inbox| PrinterNews::Looked(printer::installed(inbox)), PrinterState::Looking);
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        {
            let _ = (inbox, wake);
            self.state = PrinterState::Missing;
        }
    }

    /// Adds the printer, or with `add` false takes it away.
    pub(crate) fn set(&mut self, inbox: &Path, add: bool, wake: impl Fn() + Send + 'static) {
        if matches!(self.state, PrinterState::Working | PrinterState::Looking) {
            return;
        }
        #[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
        {
            let work: fn(&Path) -> PrinterNews = if add {
                |inbox| {
                    let done = printer::add(inbox);
                    PrinterNews::Added(done, printer::installed(inbox))
                }
            } else {
                |inbox| {
                    let done = printer::remove(inbox);
                    PrinterNews::Removed(done, printer::installed(inbox))
                }
            };
            self.start(inbox, wake, work, PrinterState::Working);
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
        let _ = (inbox, add, wake);
    }

    /// Takes in what the thread found. `Some` when adding or removing it has finished.
    pub(crate) fn poll(&mut self) -> Option<PrinterDone> {
        let news = self.news.as_ref()?.try_recv().ok()?;
        self.news = None;
        let there = |there: bool| if there { PrinterState::Installed } else { PrinterState::Missing };
        match news {
            PrinterNews::Looked(found) => {
                self.state = there(found);
                None
            }
            PrinterNews::Added(Ok(()), found) => {
                self.state = there(found);
                Some(PrinterDone::Added)
            }
            PrinterNews::Removed(Ok(()), found) => {
                self.state = there(found);
                Some(PrinterDone::Removed)
            }
            PrinterNews::Added(Err(why), _) | PrinterNews::Removed(Err(why), _) => {
                self.state = PrinterState::Failed(why.clone());
                Some(PrinterDone::Failed(why))
            }
        }
    }
}

/// The settings key for where printouts go.
pub(crate) const SETTING: &str = "print_to_notecraft";

/// The print folder's name, beside the settings file.
const INBOX: &str = "send-to-notecraft";
/// Where a print being sent waits, inside the print folder.
const TAKING: &str = ".taking";
/// Where a print that could not be sent is kept, inside the print folder.
const NOT_SENT: &str = "not-sent";

/// Where a printout goes, as File > Options > Send to NoteCraft says. OneNote: "Print to OneNote".
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    /// Ask each time, in Select Location in NoteCraft. The default, as in OneNote.
    Ask,
    /// Onto the page that is open, where the writer is.
    CurrentPage,
    /// A new page in the section that is open.
    CurrentSection,
    /// A new page in this section (the default location): the setting's value, relative to the
    /// notebooks folder when it is inside it.
    Section(String),
}

impl Destination {
    /// Reads the setting's value. Unset or empty is [`Destination::Ask`].
    pub fn parse(value: Option<&str>) -> Destination {
        match value.map(str::trim).unwrap_or_default() {
            "" | "ask" => Destination::Ask,
            "current-page" => Destination::CurrentPage,
            "current-section" => Destination::CurrentSection,
            section => Destination::Section(section.to_string()),
        }
    }

    /// The setting's value.
    pub fn value(&self) -> String {
        match self {
            Destination::Ask => "ask".into(),
            Destination::CurrentPage => "current-page".into(),
            Destination::CurrentSection => "current-section".into(),
            Destination::Section(section) => section.clone(),
        }
    }
}

/// The print folder for the settings file at `settings`.
pub fn inbox(settings: &Path) -> PathBuf {
    settings.parent().unwrap_or(Path::new(".")).join(INBOX)
}

/// A document printed to NoteCraft, taken out of the print folder.
#[derive(Clone, Debug)]
pub(crate) struct Arrived {
    /// Where it waits while it is sent, inside the print folder.
    pub file: PathBuf,
    /// The document's title, as the program that printed it gave it, else the file's name.
    pub title: String,
}

/// What the print folder held at the last look: each file's size and time.
type Seen = HashMap<PathBuf, (u64, Option<SystemTime>)>;

/// The files in `inbox` that can be sent: PDFs whose size and time are what they were at the
/// last look. `seen` is updated to this look. A file being written changes between looks; one
/// seen for the first time waits for the next.
fn ready(inbox: &Path, seen: &mut Seen) -> Vec<PathBuf> {
    let mut now = Seen::new();
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(inbox) else {
        *seen = now;
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        // Hidden and temporary files are someone's work in progress.
        if name.starts_with('.') || name.starts_with('~') {
            continue;
        }
        let is_pdf = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
        let Ok(meta) = entry.metadata() else { continue };
        if !is_pdf || !meta.is_file() || meta.len() == 0 {
            continue;
        }
        let stamp = (meta.len(), meta.modified().ok());
        if seen.get(&path) == Some(&stamp) {
            out.push(path.clone());
        }
        now.insert(path, stamp);
    }
    out.sort();
    *seen = now;
    out
}

/// A free name for `name` in `dir`: the name itself, else with ` (2)`, ` (3)` and so on before
/// its extension.
fn free_name(dir: &Path, name: &Path) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let stem = name.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let extension = name.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..).map(|n| dir.join(format!("{stem} ({n}){extension}"))).find(|p| !p.exists()).unwrap_or(first)
}

/// Moves `file` into the print folder's `.taking` folder. `None` when it cannot be moved: the
/// printer still has it open, or another window took it first.
fn take(inbox: &Path, file: &Path) -> Option<PathBuf> {
    let taking = inbox.join(TAKING);
    std::fs::create_dir_all(&taking).ok()?;
    let to = free_name(&taking, Path::new(file.file_name()?));
    std::fs::rename(file, &to).ok()?;
    Some(to)
}

/// A single watcher owns this profile's claims and can recover unfinished prints after it exits.
fn claim_inbox(inbox: &Path) -> std::io::Result<Option<std::fs::File>> {
    // Keep the lock file in place so every process locks the same file. The OS releases the
    // lock when its owner exits, including an unexpected exit.
    let state = inbox.join(".watcher");
    std::fs::create_dir_all(&state)?;
    let lock = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(state.join("owner.lock"))?;
    match lock.try_lock() {
        Ok(()) => {
            put_back(inbox);
            Ok(Some(lock))
        }
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e),
    }
}

/// Puts back into the print folder what the former watcher left in `.taking`.
fn put_back(inbox: &Path) {
    let Ok(entries) = std::fs::read_dir(inbox.join(TAKING)) else { return };
    for entry in entries.flatten() {
        if let Some(name) = entry.path().file_name() {
            let _ = std::fs::rename(entry.path(), free_name(inbox, Path::new(name)));
        }
    }
}

/// Removes a print that was sent, or thrown away.
pub(crate) fn done_with(file: &Path) {
    let _ = std::fs::remove_file(file);
}

/// Keeps a print that could not be sent in the print folder's `not-sent` folder, and returns
/// that folder.
pub(crate) fn set_aside(file: &Path) -> Option<PathBuf> {
    let inbox = file.parent()?.parent()?;
    let not_sent = inbox.join(NOT_SENT);
    std::fs::create_dir_all(&not_sent).ok()?;
    let to = free_name(&not_sent, Path::new(file.file_name()?));
    std::fs::rename(file, &to).ok()?;
    Some(not_sent)
}

/// The document's title from the PDF's information dictionary, which printer drivers fill in
/// with the name the printing program gave the document; else the file's name without `.pdf`.
pub(crate) fn document_title(file: &Path) -> String {
    let from_file = || file.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let Ok(data) = std::fs::read(file) else { return from_file() };
    let Ok(pdf) = hayro::hayro_syntax::Pdf::new(std::sync::Arc::new(data)) else { return from_file() };
    pdf.metadata().title.as_deref().map(pdf_text).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).unwrap_or_else(from_file)
}

/// A PDF text string: UTF-16 with its byte order mark, UTF-8 with its mark, or else one byte a
/// character (PDFDocEncoding, read as Latin-1, which it matches for letters).
fn pdf_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    bytes.iter().map(|&b| char::from(b)).collect()
}

/// Watches the print folder on a thread of its own, and hands the window each document taken in.
/// The thread stops once the watcher is dropped.
pub(crate) struct Watcher {
    news: std::sync::mpsc::Receiver<Arrived>,
    _alive: std::sync::Arc<()>,
}

/// How often the print folder is looked at.
const LOOK_EVERY: std::time::Duration = std::time::Duration::from_millis(500);

impl Watcher {
    /// Starts watching `inbox`, making it if it is not there. `wake` is called when a document
    /// has been taken in, so the window looks for it without waiting for input.
    pub(crate) fn start(inbox: PathBuf, wake: impl Fn() + Send + 'static) -> Option<Watcher> {
        if let Err(e) = std::fs::create_dir_all(&inbox) {
            log::warn!("print folder {inbox:?} could not be made: {e}");
        }
        let (tell, news) = std::sync::mpsc::channel();
        let alive = std::sync::Arc::new(());
        let watching = std::sync::Arc::downgrade(&alive);
        let folder = inbox;
        let spawned = std::thread::Builder::new().name("notecraft-print-folder".into()).spawn(move || {
            let _owner = loop {
                if watching.upgrade().is_none() {
                    return;
                }
                match claim_inbox(&folder) {
                    Ok(Some(lock)) => break lock,
                    Ok(None) => std::thread::sleep(LOOK_EVERY),
                    Err(e) => {
                        log::warn!("cannot claim print folder {folder:?}: {e}");
                        return;
                    }
                }
            };
            let mut seen = Seen::new();
            while watching.upgrade().is_some() {
                for file in ready(&folder, &mut seen) {
                    let Some(taken) = take(&folder, &file) else { continue };
                    let title = document_title(&taken);
                    if tell.send(Arrived { file: taken, title }).is_err() {
                        return;
                    }
                    wake();
                }
                std::thread::sleep(LOOK_EVERY);
            }
        });
        match spawned {
            Ok(_) => Some(Watcher { news, _alive: alive }),
            Err(e) => {
                log::warn!("the print folder is not watched: {e}");
                None
            }
        }
    }

    /// The documents taken in since the last call.
    pub(crate) fn arrived(&self) -> Vec<Arrived> {
        self.news.try_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_store::testing::TempDir;

    #[test]
    fn the_setting_reads_back_as_written_and_asks_by_default() {
        for d in [Destination::Ask, Destination::CurrentPage, Destination::CurrentSection, Destination::Section("my-notebook/ideas".into())] {
            assert_eq!(Destination::parse(Some(&d.value())), d);
        }
        assert_eq!(Destination::parse(None), Destination::Ask);
        assert_eq!(Destination::parse(Some("  ")), Destination::Ask);
    }

    #[test]
    fn the_print_folder_is_beside_the_settings_file() {
        let folder = inbox(Path::new("/a/b/settings.toml"));
        assert_eq!(folder, Path::new("/a/b").join("send-to-notecraft"));
    }

    #[test]
    fn a_print_is_ready_once_it_has_not_changed_since_the_last_look() {
        let t = TempDir::new("send-to-ready");
        let mut seen = Seen::new();
        let file = t.path().join("doc.pdf");
        std::fs::write(&file, b"%PDF-1.4 part").expect("write");
        std::fs::write(t.path().join("notes.txt"), b"text").expect("write");
        std::fs::write(t.path().join(".hidden.pdf"), b"%PDF").expect("write");
        std::fs::write(t.path().join("empty.pdf"), b"").expect("write");
        assert!(ready(t.path(), &mut seen).is_empty(), "seen for the first time: it may still be being written");
        std::fs::write(&file, b"%PDF-1.4 part and more").expect("grow");
        assert!(ready(t.path(), &mut seen).is_empty(), "it changed since the last look");
        assert_eq!(ready(t.path(), &mut seen), vec![file], "unchanged: ready, and only the PDF");
    }

    #[test]
    fn taking_a_print_moves_it_aside_under_a_free_name_and_a_new_window_puts_it_back() {
        let t = TempDir::new("send-to-take");
        for _ in 0..2 {
            std::fs::write(t.path().join("Send to NoteCraft.pdf"), b"%PDF").expect("write");
            take(t.path(), &t.path().join("Send to NoteCraft.pdf")).expect("taken");
        }
        let taking = t.path().join(".taking");
        assert!(taking.join("Send to NoteCraft.pdf").is_file());
        assert!(taking.join("Send to NoteCraft (2).pdf").is_file(), "the second does not overwrite the first");
        assert!(!t.path().join("Send to NoteCraft.pdf").exists());
        put_back(t.path());
        assert!(t.path().join("Send to NoteCraft.pdf").is_file() && t.path().join("Send to NoteCraft (2).pdf").is_file());
        assert_eq!(std::fs::read_dir(&taking).map(|d| d.count()).unwrap_or(0), 0);
        let kept = set_aside(&take(t.path(), &t.path().join("Send to NoteCraft.pdf")).expect("taken")).expect("kept");
        assert!(kept.join("Send to NoteCraft.pdf").is_file(), "a print not sent is kept in not-sent");
    }

    #[test]
    fn a_second_watcher_recovers_a_print_only_after_the_owner_exits() {
        let t = TempDir::new("send-to-owner");
        let original = t.path().join("doc.pdf");
        let owner = claim_inbox(t.path()).expect("open ownership").expect("first owner");
        std::fs::write(&original, b"%PDF").expect("write");
        let claimed = take(t.path(), &original).expect("claim print");
        assert!(claim_inbox(t.path()).expect("check ownership").is_none());
        assert!(claimed.is_file() && !original.exists(), "starting another watcher must not move an active claim");
        assert!(
            std::fs::read_dir(t.path()).expect("inbox").flatten().all(|entry| !entry.path().is_file()),
            "internal watcher state must not appear as a top-level print"
        );

        drop(owner);
        let _successor = claim_inbox(t.path()).expect("open ownership").expect("successor");
        assert!(original.is_file() && !claimed.exists(), "an abandoned claim is returned for delivery");
    }

    #[test]
    fn pdf_titles_are_read_in_each_encoding() {
        assert_eq!(pdf_text(b"Router log"), "Router log");
        assert_eq!(pdf_text(&[0xFE, 0xFF, 0x00, 0x52, 0x00, 0xE9]), "R\u{e9}");
        assert_eq!(pdf_text(&[0xFF, 0xFE, 0x52, 0x00]), "R");
        assert_eq!(pdf_text(&[0xEF, 0xBB, 0xBF, b'o', b'k']), "ok");
        assert_eq!(pdf_text(&[b'c', b'a', b'f', 0xE9]), "caf\u{e9}");
    }

    #[test]
    fn the_title_comes_from_the_document_else_its_file_name() {
        let t = TempDir::new("send-to-title");
        let plain = t.path().join("Quarterly report.pdf");
        std::fs::write(&plain, b"not a pdf at all").expect("write");
        assert_eq!(document_title(&plain), "Quarterly report");
    }
}
