//! Android display and touch settings built by the ArtCraft Android shell.
//!
//! The shell wires these to the activity's window and IME handling: immersive fullscreen,
//! reflowing the window above the on-screen keyboard, and the finger hold delay that acts as a
//! right click. The last one is also read by the touch router on every platform, where it stays
//! at the default unless the setting exists on Android.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

pub const DEFAULT_LONG_PRESS_MS: u64 = 500;
pub const MIN_LONG_PRESS_MS: u64 = 135;
pub const MAX_LONG_PRESS_MS: u64 = 4000;

static FULLSCREEN: AtomicBool = AtomicBool::new(true);
static KEYBOARD_REDRAW: AtomicBool = AtomicBool::new(true);
static LONG_PRESS_MS: AtomicU64 = AtomicU64::new(DEFAULT_LONG_PRESS_MS);
static LONG_PRESS_LOADED: AtomicBool = AtomicBool::new(false);
static LONG_PRESS_TEXT: Mutex<Option<String>> = Mutex::new(None);
static FULLSCREEN_HANDLER: Mutex<Option<Box<dyn Fn(bool) + Send + Sync>>> = Mutex::new(None);
static KEYBOARD_HANDLER: Mutex<Option<Box<dyn Fn(bool) + Send + Sync>>> = Mutex::new(None);

#[cfg(target_os = "android")]
fn long_press_path() -> Option<PathBuf> {
    std::env::var_os("HOME").or_else(|| std::env::var_os("XDG_DATA_HOME")).map(|dir| PathBuf::from(dir).join("long_press_ms.txt"))
}

#[cfg(not(target_os = "android"))]
fn long_press_path() -> Option<PathBuf> {
    None
}

/// How long a finger must be held still to act as a right click, in milliseconds.
pub fn long_press_ms() -> u64 {
    if !LONG_PRESS_LOADED.swap(true, Ordering::AcqRel)
        && let Some(value) = long_press_path().and_then(|path| std::fs::read_to_string(path).ok()).and_then(|text| text.trim().parse::<u64>().ok())
    {
        LONG_PRESS_MS.store(value.clamp(MIN_LONG_PRESS_MS, MAX_LONG_PRESS_MS), Ordering::Relaxed);
    }
    LONG_PRESS_MS.load(Ordering::Relaxed)
}

/// Saves the right-click hold delay, clamped to the supported range.
pub fn set_long_press_ms(ms: u64) {
    let clamped = ms.clamp(MIN_LONG_PRESS_MS, MAX_LONG_PRESS_MS);
    LONG_PRESS_LOADED.store(true, Ordering::Release);
    LONG_PRESS_MS.store(clamped, Ordering::Relaxed);
    if let Some(path) = long_press_path() {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, clamped.to_string());
    }
}

fn long_press_text() -> String {
    if let Ok(mut guard) = LONG_PRESS_TEXT.lock() {
        return guard.get_or_insert_with(|| long_press_ms().to_string()).clone();
    }
    long_press_ms().to_string()
}

fn set_long_press_text(text: String) {
    if let Ok(mut guard) = LONG_PRESS_TEXT.lock() {
        *guard = Some(text);
    }
}

/// Whether the activity hides the system bars for an immersive window.
pub fn is_enabled() -> bool {
    FULLSCREEN.load(Ordering::Relaxed)
}

/// Sets the starting fullscreen state read from the activity's saved preferences.
pub fn set_initial(enabled: bool) {
    FULLSCREEN.store(enabled, Ordering::Relaxed);
}

/// Registers the shell callback that applies the fullscreen setting to the activity.
pub fn set_handler(handler: impl Fn(bool) + Send + Sync + 'static) {
    if let Ok(mut guard) = FULLSCREEN_HANDLER.lock() {
        *guard = Some(Box::new(handler));
    }
}

/// Changes immersive fullscreen and asks the shell to apply it.
pub fn set_enabled(enabled: bool) {
    FULLSCREEN.store(enabled, Ordering::Relaxed);
    if let Ok(guard) = FULLSCREEN_HANDLER.lock()
        && let Some(handler) = guard.as_ref()
    {
        handler(enabled);
    }
}

/// Whether the window should make room for the on-screen keyboard (on by default).
pub fn keyboard_redraw_enabled() -> bool {
    KEYBOARD_REDRAW.load(Ordering::Relaxed)
}

/// Sets the starting keyboard-redraw state read from the activity's saved preferences.
pub fn set_keyboard_redraw_initial(enabled: bool) {
    KEYBOARD_REDRAW.store(enabled, Ordering::Relaxed);
}

/// Registers the shell callback that applies the keyboard-redraw setting to the activity.
pub fn set_keyboard_redraw_handler(handler: impl Fn(bool) + Send + Sync + 'static) {
    if let Ok(mut guard) = KEYBOARD_HANDLER.lock() {
        *guard = Some(Box::new(handler));
    }
}

/// Changes whether the window reflows above the on-screen keyboard.
pub fn set_keyboard_redraw_enabled(enabled: bool) {
    KEYBOARD_REDRAW.store(enabled, Ordering::Relaxed);
    if let Ok(guard) = KEYBOARD_HANDLER.lock()
        && let Some(handler) = guard.as_ref()
    {
        handler(enabled);
    }
}

/// Draws the Android display and touch card in Options.
pub fn settings(ui: &mut egui::Ui, t: &crate::theme::Tokens) {
    use crate::settings_ui;
    settings_ui::card(ui, crate::tl_id!("ui.android_display_and_touch"), t, |rows| {
        let mut fullscreen = is_enabled();
        if rows
            .switch(
                &mut fullscreen,
                crate::tl_id!("ui.android_immersive_fullscreen"),
                Some(crate::tl_id!("ui.android_immersive_fullscreen_hint")),
                false,
            )
            .changed()
        {
            set_enabled(fullscreen);
        }
        let mut redraw = keyboard_redraw_enabled();
        if rows
            .switch(&mut redraw, crate::tl_id!("ui.android_keyboard_redraw"), Some(crate::tl_id!("ui.android_keyboard_redraw_hint")), false)
            .changed()
        {
            set_keyboard_redraw_enabled(redraw);
            rows.ui.ctx().request_repaint();
        }
        let delay_label = crate::tl_id!("ui.android_right_click_hold_delay");
        let delay_hint = crate::tl_id!("ui.android_right_click_hold_delay_hint");
        rows.row(Some(delay_label), Some(delay_hint), |ui| {
            let mut text = long_press_text();
            let response = ui.add(
                egui::TextEdit::singleline(&mut text)
                    .id(egui::Id::new("android-right-click-hold-delay"))
                    .desired_width(96.0)
                    .hint_text(crate::tl_id!("ui.android_right_click_hold_delay_range")),
            );
            if response.changed() {
                text.retain(|c| c.is_ascii_digit());
                set_long_press_text(text.clone());
                if let Ok(parsed) = text.parse::<u64>()
                    && (MIN_LONG_PRESS_MS..=MAX_LONG_PRESS_MS).contains(&parsed)
                {
                    set_long_press_ms(parsed);
                }
            }
            if response.lost_focus() {
                let clamped = text.parse::<u64>().unwrap_or_else(|_| long_press_ms()).clamp(MIN_LONG_PRESS_MS, MAX_LONG_PRESS_MS);
                set_long_press_ms(clamped);
                set_long_press_text(clamped.to_string());
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Options card shows all three ArtCraft Android settings.
    #[test]
    fn settings_renders_the_android_display_and_touch_controls() {
        let tokens = crate::theme::Theme::DEFAULT.tokens();
        let ctx = egui::Context::default();
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(700.0, 600.0))), ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| {
            ui.set_width(700.0);
            settings(ui, &tokens);
        });
        output.textures_delta.clear();
        let texts: Vec<String> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.job.text.clone()),
                _ => None,
            })
            .collect();
        for wanted in [
            crate::tl_id!("ui.android_display_and_touch"),
            crate::tl_id!("ui.android_immersive_fullscreen"),
            crate::tl_id!("ui.android_keyboard_redraw"),
            crate::tl_id!("ui.android_right_click_hold_delay"),
        ] {
            assert!(texts.iter().any(|text| text.as_str() == wanted), "missing {wanted:?} in {texts:?}");
        }
    }
}
