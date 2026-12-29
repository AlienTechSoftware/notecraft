#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
//! NoteCraft for Android, built by the ArtCraft Android builder shell.
//!
//! The APK is an `android.app.NativeActivity` whose Java layer (`android/java`) supplies the
//! Android services the Rust shell cannot reach: the clipboard, the soft keyboard's composing
//! text, the screen reader's view, drag and drop, and the builder's Storage Access Framework
//! picker bridge (`SafBridge`). Android loads `libnotecraft_android.so` and calls
//! `android_main` ([`activity`]), which finds the app's folders, refreshes the bundled Welcome
//! notebook payload ([`welcome`]), starts the optional localhost MCP endpoint, installs the
//! device's system fonts, and runs the same egui window as the desktop app.
//!
//! `android/build.sh` builds the APK; `android/README.md` says how. [`welcome`], [`storage`]
//! and [`insets`] are platform neutral, so the host runs their tests too.

#[cfg(target_os = "android")]
mod activity;
#[cfg(target_os = "android")]
mod gpu_fallback;
#[cfg(target_os = "android")]
mod mcp_http;
#[cfg(target_os = "android")]
mod mobile_text_bar;
#[cfg(target_os = "android")]
mod perf_profile;
#[cfg(target_os = "android")]
mod saf;
#[cfg(target_os = "android")]
mod system_fonts;

pub mod insets;
pub mod storage;
pub mod welcome;

// Live control channel shared by the builder's MCP endpoint and the egui window.
#[cfg(target_os = "android")]
pub(crate) static CONTROL_TX: std::sync::Mutex<Option<std::sync::mpsc::Sender<notecraft_ui_egui::control::ControlRequest>>> =
    std::sync::Mutex::new(None);
#[cfg(target_os = "android")]
pub(crate) static EGUI_CTX: std::sync::Mutex<Option<egui::Context>> = std::sync::Mutex::new(None);
