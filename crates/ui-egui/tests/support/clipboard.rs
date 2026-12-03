//! A test double for the system clipboard. It stands in for the platform clipboard behind the
//! `Board` boundary, so a test that uses it neither reads nor writes the clipboard the user
//! shares with other programs. This is the one exemption to the no-mocks rule (see `AGENTS.md`);
//! it lives here, in the test folder, and product code has no hook for it.

use notecraft_ui_egui::clipboard::{Board, Picture};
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

    /// Puts plain text on the clipboard, as another program would.
    pub fn put_text(&self, text: &str) {
        if let Ok(mut held) = self.0.lock() {
            held.text = Some(text.to_string());
            held.picture = None;
            held.html = None;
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
            held.generation += 1;
        }
        Ok(())
    }
}
