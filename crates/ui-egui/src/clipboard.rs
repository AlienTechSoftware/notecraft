//! What is on the clipboard, including the things egui does not hand us.
//!
//! egui's only paste event is `Paste(String)`, so a picture copied from a screen clipper,
//! a browser or a paint program never reaches the window: pressing Ctrl+V with a clipped
//! screenshot on the clipboard did nothing at all, which is what the owner ran into.
//!
//! The clipboard is read here directly instead, through `arboard`. Nothing new enters the
//! build for it: eframe already uses the same crate for the text clipboard, so this is a
//! direct edge to a crate that is compiled in either way.
//!
//! Everything here answers `None` rather than failing. A clipboard is shared with every
//! other program on the machine: it can be empty, held open by something else, or hold
//! something of a kind we do not want, and none of that is an error worth a message.

// Android has no `arboard`: a stand-in under the same name reaches Android's clipboard through
// the APK's Java activity (see clipboard.android.rs).
#[cfg(target_os = "android")]
#[path = "clipboard.android.rs"]
mod arboard;

/// The clipboard as the app uses it. The app holds one of these, made at startup, so that the
/// system clipboard is the only place a platform's clipboard is reached.
pub trait Board {
    /// The plain text on the clipboard, if there is any.
    fn text(&mut self) -> Option<String>;
    /// The HTML on the clipboard, if another application supplied any.
    fn html(&mut self) -> Option<String>;
    /// The picture on the clipboard, encoded as PNG.
    fn picture(&mut self) -> Option<Picture>;
    /// A change counter when the platform exposes one.
    fn generation(&self) -> Option<u64> {
        None
    }
    /// Whether a picture is on the clipboard now.
    fn has_picture(&mut self) -> bool;
    /// Puts plain text on the clipboard.
    fn set_text(&mut self, text: &str) -> Result<(), String>;
    /// Puts the same item on the clipboard as HTML and as plain text.
    fn set_html(&mut self, html: &str, text: &str) -> Result<(), String>;
}

/// The operating system's clipboard. On Windows this is the clipboard the user shares with
/// every other program.
pub struct System;

impl Board for System {
    fn text(&mut self) -> Option<String> {
        text()
    }
    fn html(&mut self) -> Option<String> {
        html()
    }
    fn picture(&mut self) -> Option<Picture> {
        picture()
    }
    #[cfg(windows)]
    fn generation(&self) -> Option<u64> {
        clipboard_win::seq_num().map(|seq| u64::from(seq.get()))
    }
    fn has_picture(&mut self) -> bool {
        has_picture()
    }
    fn set_text(&mut self, text: &str) -> Result<(), String> {
        set_text(text)
    }
    fn set_html(&mut self, html: &str, text: &str) -> Result<(), String> {
        set_html(html, text)
    }
}

/// Opens the system clipboard once, at startup. An error says why it cannot be used, so the
/// caller can tell the user instead of letting every paste fail in silence.
pub fn open() -> Result<Box<dyn Board>, String> {
    arboard::Clipboard::new().map(|_| Box::new(System) as Box<dyn Board>).map_err(|e| e.to_string())
}

/// The clipboard the app holds when the system one could not be opened. Every action reports
/// that the clipboard is unavailable, and nothing is read from or written to anywhere.
pub struct Unavailable;

const UNAVAILABLE: &str = "The clipboard is unavailable on this computer.";

impl Board for Unavailable {
    fn text(&mut self) -> Option<String> {
        None
    }
    fn html(&mut self) -> Option<String> {
        None
    }
    fn picture(&mut self) -> Option<Picture> {
        None
    }
    fn has_picture(&mut self) -> bool {
        false
    }
    fn set_text(&mut self, _text: &str) -> Result<(), String> {
        Err(UNAVAILABLE.to_string())
    }
    fn set_html(&mut self, _html: &str, _text: &str) -> Result<(), String> {
        Err(UNAVAILABLE.to_string())
    }
}

/// A picture from the clipboard, as PNG bytes ready to be written beside a page.
pub struct Picture {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// How large a pasted picture may be, in pixels each way. A screen clipping of a very
/// large display is still a screenshot; anything past this is a mistake or an attack, and
/// encoding it would stall the window.
const MAX_SIDE: u32 = 20_000;

/// The picture on the clipboard, encoded as PNG. `None` when there is no picture on it,
/// when the clipboard cannot be read, or when what is there is not a sane size.
pub fn picture() -> Option<Picture> {
    let image = image_on_board()?;
    let (w, h) = (u32::try_from(image.width).ok()?, u32::try_from(image.height).ok()?);
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
        return None;
    }
    // `arboard` gives unmultiplied RGBA, which is what `image` expects.
    let buffer = image::RgbaImage::from_raw(w, h, image.bytes.into_owned())?;
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(buffer).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(Picture { png, width: w, height: h })
}

/// Whether a picture is on the clipboard now. Used to decide whether to offer a menu item,
/// so it must be cheap enough to ask while drawing a frame and must never block.
#[cfg(not(target_os = "android"))]
pub fn has_picture() -> bool {
    image_on_board().is_some()
}

/// On Android the clipboard's description says whether a picture is there: reading the picture
/// itself would show Android's "pasted from your clipboard" notice each time a menu is drawn.
#[cfg(target_os = "android")]
pub fn has_picture() -> bool {
    arboard::has_picture()
}

/// Another program can hold the clipboard open for a moment (VirtualBox's clipboard sync
/// does, just after a copy), and asking once then made Ctrl+V do nothing. Only that case is
/// retried, and briefly: an empty clipboard or one with no picture answers at once.
fn image_on_board() -> Option<arboard::ImageData<'static>> {
    let mut board = arboard::Clipboard::new().map_err(|e| log::warn!("clipboard could not be opened: {e}")).ok()?;
    for attempt in 1..=OCCUPIED_ATTEMPTS {
        match board.get_image() {
            Ok(image) => return Some(image),
            Err(arboard::Error::ClipboardOccupied) if attempt < OCCUPIED_ATTEMPTS => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(arboard::Error::ClipboardOccupied) => {
                log::warn!("clipboard picture not read: another program kept the clipboard open");
                return None;
            }
            Err(error) => {
                log::debug!("clipboard picture read unavailable: {error}");
                return None;
            }
        }
    }
    None
}

const OCCUPIED_ATTEMPTS: u32 = 5;

/// The text on the clipboard, for the menu item that pastes without the keyboard.
/// Puts text on the clipboard. The window itself does not need this - egui writes the
/// clipboard through its own platform layer - but a test that wants to prove a copy
/// happened has to be able to put something else there first.
pub fn set_text(text: &str) -> Result<(), String> {
    with_writer(|board| board.set_text(text.to_string()))
}

/// Put the same copied item on the system clipboard as HTML and plain text. Setting these
/// together lets each receiving application choose the richer form it understands.
pub fn set_html(html: &str, text: &str) -> Result<(), String> {
    with_writer(|board| board.set().html(html.to_string(), Some(text.to_string())))
}

/// Puts a picture on the system clipboard, from its PNG bytes, so another program can paste it.
#[cfg(not(target_arch = "wasm32"))]
pub fn set_picture(png: &[u8]) -> Result<(), String> {
    let image = image::load_from_memory(png).map_err(|e| e.to_string())?.to_rgba8();
    let (width, height) = image.dimensions();
    with_writer(|board| {
        board.set_image(arboard::ImageData { width: width as usize, height: height as usize, bytes: std::borrow::Cow::Owned(image.into_raw()) })
    })
}

/// In the browser build the system clipboard cannot take a picture, so Copy and Cut say so.
#[cfg(target_arch = "wasm32")]
pub fn set_picture(_png: &[u8]) -> Result<(), String> {
    Err(UNAVAILABLE.to_string())
}

/// The rich HTML flavor for a copied page link.
pub fn html_link(title: &str, uri: &str) -> String {
    format!("<p><a href=\"{}\">{}</a></p>", notecraft_formats::html::escape(uri), notecraft_formats::html::escape(title))
}

// X11 and Wayland applications serve clipboard data on request. Keep the writer alive
// while NoteCraft runs so the copied HTML and its fallback remain available to other apps.
thread_local! {
    static WRITER: std::cell::RefCell<Option<arboard::Clipboard>> = const { std::cell::RefCell::new(None) };
}

fn with_writer(write: impl FnOnce(&mut arboard::Clipboard) -> Result<(), arboard::Error>) -> Result<(), String> {
    WRITER.with(|writer| {
        let mut slot = writer.try_borrow_mut().map_err(|e| e.to_string())?;
        if slot.is_none() {
            *slot = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }
        match slot.as_mut().map(write) {
            Some(Ok(())) => Ok(()),
            Some(Err(error)) => {
                *slot = None;
                Err(error.to_string())
            }
            None => Err("clipboard is unavailable".to_string()),
        }
    })
}

pub fn text() -> Option<String> {
    with_reader(|board| board.get_text().ok().filter(|text| !text.is_empty()))
}

/// The rich HTML flavour on the clipboard, when another application supplied one.
/// Keeping this separate from [`text`] lets callers prefer formatted content while
/// retaining plain text as the fallback for applications that only offer it.
pub fn html() -> Option<String> {
    with_reader(|board| board.get().html().ok().filter(|html| !html.trim().is_empty()))
}

fn with_reader<T>(read: impl FnOnce(&mut arboard::Clipboard) -> Option<T>) -> Option<T> {
    let mut read = Some(read);
    WRITER.with(|writer| {
        if let Ok(mut slot) = writer.try_borrow_mut()
            && let Some(board) = slot.as_mut()
        {
            let read = read.take()?;
            return read(board);
        }
        let mut board = arboard::Clipboard::new().ok()?;
        let read = read.take()?;
        read(&mut board)
    })
}

/// A name for a pasted picture, so two pastes do not fight over one file. The clock is
/// enough: a person cannot paste twice in the same second by hand, and `attach_bytes`
/// makes the name unique anyway if they manage it.
pub fn picture_name() -> String {
    let now = notecraft_model::time::iso_now();
    let stamp: String = now.chars().filter(char::is_ascii_alphanumeric).collect();
    format!("pasted-{stamp}.png")
}

#[cfg(test)]
mod tests {
    use super::*;
    // std's own Instant panics on wasm32-unknown-unknown, which has no clock; web_time is
    // the same type everywhere else and performance.now()/Date.now() there.
    use web_time::Instant;

    #[test]
    fn a_pasted_pictures_name_is_a_plain_file_name() {
        let name = picture_name();
        assert!(name.starts_with("pasted-") && name.ends_with(".png"), "{name}");
        assert!(name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.'), "nothing in it needs escaping: {name}");
        assert!(name.len() > 12, "the clock is in it: {name}");
    }

    /// The clipboard belongs to the machine the tests run on, so this cannot assert what
    /// is on it. What it can assert is that asking never panics and never blocks, whatever
    /// is there, which is the part that would break a window.
    #[test]
    fn asking_the_clipboard_is_always_safe() {
        let before = Instant::now();
        let _ = has_picture();
        let _ = picture();
        let _ = html();
        let _ = text();
        assert!(before.elapsed() < std::time::Duration::from_secs(5), "asking the clipboard does not hang the window");
    }

    #[test]
    fn a_copied_page_link_has_an_html_anchor() {
        assert_eq!(html_link("A <page>", "notecraft:/book/page?a&b"), "<p><a href=\"notecraft:/book/page?a&amp;b\">A &lt;page&gt;</a></p>");
    }
}

/// Takes a native keyboard paste out of a frame's raw `events`, before egui handles it itself:
/// Ctrl or Cmd with V, or a pasted picture. Returns `Some(true)` for Ctrl+Shift+V, the paste of
/// the text only (issue #535), `Some(false)` for any other paste, and `None` when there was none.
/// The app's native window hook calls it; the queued paste then goes to `paste_plain` or
/// `paste_here`.
pub fn take_keyboard_paste(events: &mut Vec<egui::Event>) -> Option<bool> {
    let mut found: Option<bool> = None;
    events.retain(|event| {
        let plain = match event {
            egui::Event::Key { key: egui::Key::V, pressed: true, modifiers, .. } if modifiers.ctrl || modifiers.command => Some(modifiers.shift),
            egui::Event::PasteImage(_) => Some(false),
            _ => None,
        };
        if let Some(plain) = plain {
            found = Some(found.unwrap_or(false) || plain);
        }
        plain.is_none()
    });
    found
}

#[cfg(test)]
mod keyboard_paste_tests {
    use super::take_keyboard_paste;

    fn key(shift: bool) -> egui::Event {
        egui::Event::Key {
            key: egui::Key::V,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers { ctrl: true, command: true, shift, ..egui::Modifiers::NONE },
        }
    }

    /// Issue #535: the native hook tells Ctrl+Shift+V (text only) from Ctrl+V, and takes the key
    /// out either way, leaving the rest of the frame's events.
    #[test]
    fn the_native_hook_tells_the_text_only_paste_from_the_ordinary_one() {
        let mut events = vec![key(true), egui::Event::Text("a".into())];
        assert_eq!(take_keyboard_paste(&mut events), Some(true));
        assert_eq!(events, vec![egui::Event::Text("a".into())]);
        let mut events = vec![key(false)];
        assert_eq!(take_keyboard_paste(&mut events), Some(false));
        assert!(events.is_empty());
        let mut events = vec![egui::Event::Text("v".into())];
        assert_eq!(take_keyboard_paste(&mut events), None);
    }
}
