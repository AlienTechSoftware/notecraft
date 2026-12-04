//! The clipboard on Android, under the name `arboard` that `clipboard.rs` reads (issue #671).
//!
//! `arboard` has no Android backend: Android's clipboard is the Java `ClipboardManager`
//! service. The APK's activity reaches it, and `java.android.rs` calls the activity, so this
//! module only gives those calls `arboard`'s shape. Text and HTML go both ways; a picture copied
//! in another app (a screenshot, a picture from the browser) pastes into a note.
//!
//! The window that copies is the window in front, so Android 10 and later let it read the
//! clipboard; each read happens because the user pasted, never in the background.

use crate::java;
use std::borrow::Cow;
use std::fmt;

/// Why the clipboard could not be used. Only the cases `clipboard.rs` names are needed.
#[derive(Debug)]
pub enum Error {
    /// Never returned here; `clipboard.rs` retries on it on the desktop.
    #[allow(dead_code)]
    ClipboardOccupied,
    /// The clipboard holds nothing of the kind asked for, or Java could not be reached.
    ContentNotAvailable,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::ClipboardOccupied => f.write_str("the clipboard is in use by another app"),
            Error::ContentNotAvailable => f.write_str("the clipboard holds nothing of that kind"),
        }
    }
}

/// A picture as `arboard` hands it over: unmultiplied RGBA, row by row.
pub struct ImageData<'a> {
    pub width: usize,
    pub height: usize,
    pub bytes: Cow<'a, [u8]>,
}

/// The clipboard.
pub struct Clipboard;

impl Clipboard {
    pub fn new() -> Result<Clipboard, Error> {
        Ok(Clipboard)
    }
    pub fn get_image(&mut self) -> Result<ImageData<'static>, Error> {
        let encoded = java::clipboard_picture().ok_or(Error::ContentNotAvailable)?;
        let image = image::load_from_memory(&encoded).map_err(|_| Error::ContentNotAvailable)?.to_rgba8();
        let (width, height) = image.dimensions();
        Ok(ImageData { width: width as usize, height: height as usize, bytes: Cow::Owned(image.into_raw()) })
    }
    /// Pictures are not copied out to other apps yet; the window says so.
    pub fn set_image(&mut self, _image: ImageData<'_>) -> Result<(), Error> {
        Err(Error::ContentNotAvailable)
    }
    pub fn get_text(&mut self) -> Result<String, Error> {
        java::clipboard_text().ok_or(Error::ContentNotAvailable)
    }
    pub fn set_text(&mut self, text: String) -> Result<(), Error> {
        if java::set_clipboard(&text, None) { Ok(()) } else { Err(Error::ContentNotAvailable) }
    }
    pub fn set(&mut self) -> Set {
        Set
    }
    pub fn get(&mut self) -> Get {
        Get
    }
}

/// `Clipboard::set()`: the HTML flavour with its plain-text alternative.
pub struct Set;

impl Set {
    pub fn html(self, html: String, alt_text: Option<String>) -> Result<(), Error> {
        let text = alt_text.unwrap_or_else(|| html.clone());
        if java::set_clipboard(&text, Some(&html)) { Ok(()) } else { Err(Error::ContentNotAvailable) }
    }
}

/// `Clipboard::get()`: the HTML flavour.
pub struct Get;

impl Get {
    pub fn html(self) -> Result<String, Error> {
        java::clipboard_html().ok_or(Error::ContentNotAvailable)
    }
}

/// Whether a picture is on the clipboard, without reading it (see `java::clipboard_has_picture`).
pub fn has_picture() -> bool {
    java::clipboard_has_picture()
}
