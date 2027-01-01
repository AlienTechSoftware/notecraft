//! A test double for the system clipboard. It stands in for the platform clipboard behind the
//! `Board` boundary, so a test that uses it neither reads nor writes the clipboard the user
//! shares with other programs. This is the one exemption to the no-mocks rule (see `AGENTS.md`);
//! it lives here, in the test folder, and product code has no hook for it.

use notecraft_ui_egui::clipboard::{Board, Offer, Picture};
use std::sync::{Arc, Mutex};

/// An in-memory clipboard. Clones share one clipboard, so a test keeps one clone to put text on
/// it and gives the other to the app.
#[derive(Clone, Default)]
pub struct MemoryBoard(Arc<Mutex<Held>>);

#[derive(Default)]
struct Held {
    text: Option<String>,
    html: Option<String>,
    picture: Option<(Vec<u8>, u32, u32)>,
    offer: Option<Offer>,
    generation: u64,
}

impl MemoryBoard {
    pub fn new() -> MemoryBoard {
        MemoryBoard::default()
    }

    /// The plain text on the clipboard now, empty if there is none.
    pub fn read_text(&self) -> String {
        self.0.lock().ok().and_then(|held| held.text.clone()).unwrap_or_default()
    }

    /// Puts a picture on the clipboard, as PNG, as a screen clipper or a paint program would.
    pub fn put_picture(&self, png: Vec<u8>, width: u32, height: u32) {
        if let Ok(mut held) = self.0.lock() {
            held.picture = Some((png, width, height));
            held.generation += 1;
        }
    }

    /// The whole item the last offer put on the clipboard, text, HTML and picture together, if
    /// the last thing put there was an offer.
    pub fn offer(&self) -> Option<Offer> {
        self.0.lock().ok().and_then(|held| held.offer.clone())
    }

    /// Puts plain text on the clipboard, as another program would.
    pub fn put_text(&self, text: &str) {
        if let Ok(mut held) = self.0.lock() {
            held.text = Some(text.to_string());
            held.picture = None;
            held.html = None;
            held.offer = None;
            held.generation += 1;
        }
    }
}

impl Board for MemoryBoard {
    fn text(&mut self) -> Option<String> {
        self.0.lock().ok().and_then(|held| held.text.clone()).filter(|text| !text.is_empty())
    }

    fn html(&mut self) -> Option<String> {
        self.0.lock().ok().and_then(|held| held.html.clone())
    }

    fn picture(&mut self) -> Option<Picture> {
        let held = self.0.lock().ok()?;
        held.picture.as_ref().map(|(png, width, height)| Picture { png: png.clone(), width: *width, height: *height })
    }

    fn generation(&self) -> Option<u64> {
        self.0.lock().ok().map(|held| held.generation)
    }

    fn has_picture(&mut self) -> bool {
        self.0.lock().is_ok_and(|held| held.picture.is_some())
    }

    fn set_text(&mut self, text: &str) -> Result<(), String> {
        self.put_text(text);
        Ok(())
    }

    fn set_html(&mut self, html: &str, text: &str) -> Result<(), String> {
        if let Ok(mut held) = self.0.lock() {
            held.text = Some(text.to_string());
            held.picture = None;
            held.html = Some(html.to_string());
            held.offer = None;
            held.generation += 1;
        }
        Ok(())
    }

    fn notecraft_source(&mut self) -> Option<String> {
        self.0.lock().ok().and_then(|held| held.offer.as_ref().filter(|o| o.notecraft_source).map(|o| o.text.clone()))
    }

    fn set_offer(&mut self, offer: &Offer) -> Result<(), String> {
        // The picture is kept as PNG, as the app reads it back, so it is readable through the boundary.
        let picture = offer.picture.as_ref().and_then(|raw| {
            let buffer = image::RgbaImage::from_raw(raw.width, raw.height, raw.rgba.clone())?;
            let mut png = Vec::new();
            image::DynamicImage::ImageRgba8(buffer).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
            Some((png, raw.width, raw.height))
        });
        if let Ok(mut held) = self.0.lock() {
            held.text = Some(offer.text.clone());
            held.picture = picture;
            held.html = offer.html.clone();
            held.offer = Some(offer.clone());
            held.generation += 1;
        }
        Ok(())
    }
}
