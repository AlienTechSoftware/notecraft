#![recursion_limit = "256"]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![allow(deprecated)]
//! NoteCraft egui front end (layer L6).
//!
//! A thin, swappable layer over the engine: nothing below it depends on egui. It
//! draws the notebook tree with code-drawn icons, edits pages in either format with
//! a live preview, and sends every action to the engine as a command.
//!
//! The crate depends on `egui` only. The window itself (eframe) lives in the app
//! crate, so this crate can also be driven headlessly in tests.

pub mod accessibility;
pub mod android_fullscreen;
pub mod app;
pub mod backstage;
pub mod backups;
pub mod bidi;
pub mod block_emoji;
pub mod browse;
pub mod clipboard;
pub mod cmdline;
pub mod codeview;
pub mod collect;
pub mod colour_picker;
pub mod combo;
pub mod compact;
pub mod containers;
pub mod control;
pub mod customtags;
mod date_formats;
pub mod datetime;
pub mod docpreview;
pub mod editstyles;
pub mod fling;
pub mod fscache;
#[cfg(target_os = "android")]
#[path = "java.android.rs"]
pub mod java;
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
pub mod picturesource;
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
pub mod screenclip;
pub mod settings_ui;
pub mod softkeyboard;
pub mod spelling;
pub mod update;
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
pub mod videoplay;
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
pub mod videorec;
// The updater is desktop only: the web build has no installed copy to update.
#[cfg(not(target_arch = "wasm32"))]
pub mod update_card;
#[cfg(not(target_arch = "wasm32"))]
pub mod update_prompt;
pub mod usage;
// Android has no `rfd`: app.rs reaches this stand-in under that name there.
pub mod changed;
pub mod diagramview;
#[cfg(target_os = "android")]
#[path = "filepicker.android.rs"]
pub mod filepicker;
/// On every other platform the system dialog backend is built in, so dialogs are available.
#[cfg(not(target_os = "android"))]
pub mod filepicker {
    pub fn available() -> bool {
        true
    }
}
pub mod floating;
pub mod followup;
pub mod font_install;
pub mod font_picker;
pub mod fonts;
pub mod gridcraft;
pub mod highlight;
pub mod history;
pub mod hscroll;
pub mod i18n;
pub mod icons;
pub mod imagemenu;
pub mod intree;
pub mod keytips;
pub mod language_flag;
pub mod longlist;
pub mod navrows;
pub mod offthread;
pub mod ownstyles;
pub mod pagelists;
pub mod searching;
pub mod turn;
pub mod versions;
pub mod window_place;
pub mod input_language {
    pub use notecraft_input_language::{Watcher, is_rtl, watch_changes};
}
pub mod image_text;
pub mod ink_text;
#[cfg(not(target_arch = "wasm32"))]
pub mod inkgpu;
pub mod inkpad;
pub mod mathview;
pub mod navdrag;
pub mod navhistory;
pub mod onlinevideo;
pub mod page_background;
pub mod pageedit;
pub mod pagemenu;
pub mod pagetext;
pub mod paper;
pub mod pencil_case;
pub mod picture_text;
pub mod pictures;
pub mod portable;
pub mod preview;
pub mod print;
pub(crate) mod printout;
pub mod quickaccess;
pub mod reader;
pub mod replay;
pub mod ribbon;
pub mod ribbon_custom;
pub mod ribbon_icons;
pub mod saver;
pub mod sectiontabs;
pub mod send_to;
pub mod snippets;
pub mod stylus;
pub mod telemetry_export;
pub mod template_thumb;
#[cfg(test)]
mod testing_context;
#[cfg(test)]
mod testing_dir;
pub mod textcolour;
pub mod theme;
pub mod touch;
pub mod translate;

pub use app::NoteCraftApp;

/// Translate a source string supplied dynamically by an enum or a shared UI helper.
#[macro_export]
macro_rules! tl {
    ($source:expr) => {
        $crate::i18n::t($source)
    };
}

/// Translate a user-facing string by its stable ID in `i18n/en.tsv`.
#[macro_export]
macro_rules! tl_id {
    ($id:expr) => {
        $crate::i18n::t_id($id)
    };
}

/// The app icon (256 x 256, transparent corners). See ATTRIBUTION.md.
pub const LOGO_PNG: &[u8] = include_bytes!("../../../assets/brand/notecraft-256.png");
/// The brand banner for the first-use wizard, light and dark variants.
pub const BANNER_LIGHT_PNG: &[u8] = include_bytes!("../../../assets/brand/notecraft-social-light.png");
pub const BANNER_DARK_PNG: &[u8] = include_bytes!("../../../assets/brand/notecraft-social-dark.png");
pub mod meeting;
pub mod stickers;
pub mod windows;
