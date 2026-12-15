//! Calls into the APK's Java activity, `com.alientechsoftware.notecraft.NoteCraftActivity`
//! (`android/java`), for what Android offers only to Java: the clipboard (issue #671), the soft
//! keyboard's composing text (issue #672) and access to shared storage (issues #636, #657).
//!
//! No unsafe code. android-activity creates `jni`'s `JavaVM` singleton before `android_main`
//! runs and gives the app's thread the app's class loader, so the activity's class is found by
//! name with `load_class`, and only its static methods are called: no raw pointer is taken. The
//! one other thread here (the keyboard waker) cannot see the app's classes, so it is handed a
//! global reference to the class made on the app's thread.
//!
//! Every call answers `None` or `false` when Java is not there (the activity is restarting) or
//! throws; the reason goes to the log.

use jni::objects::{JByteArray, JClass, JObject, JString, JValue};
use jni::refs::Global;
use jni::{Env, JavaVM, jni_sig, jni_str};
use std::path::PathBuf;

/// Runs `f` with the activity's class, on the calling thread, which must be the app's own.
fn call<T>(what: &str, f: impl for<'local> FnOnce(&mut Env<'local>, &JClass<'local>) -> jni::errors::Result<T>) -> Option<T> {
    let vm = match JavaVM::singleton() {
        Ok(vm) => vm,
        Err(error) => {
            log::warn!("Java {what}: no JavaVM: {error}");
            return None;
        }
    };
    let result = vm.attach_current_thread(|env| -> jni::errors::Result<T> {
        let class = env.load_class(jni_str!("com.alientechsoftware.notecraft.NoteCraftActivity"))?;
        f(env, &class)
    });
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            log::warn!("Java {what}: {error}");
            None
        }
    }
}

fn string_of(env: &mut Env<'_>, object: JObject<'_>) -> jni::errors::Result<Option<String>> {
    if object.is_null() {
        return Ok(None);
    }
    let string = env.cast_local::<JString>(object)?;
    Ok(Some(string.try_to_string(env)?))
}

// ---- The clipboard ----

/// The clipboard's text.
pub fn clipboard_text() -> Option<String> {
    call("clipboardText", |env, class| {
        let text = env.call_static_method(class, jni_str!("clipboardText"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
        string_of(env, text)
    })
    .flatten()
}

/// The clipboard's HTML, when the app that copied gave some.
pub fn clipboard_html() -> Option<String> {
    call("clipboardHtml", |env, class| {
        let html = env.call_static_method(class, jni_str!("clipboardHtml"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
        string_of(env, html)
    })
    .flatten()
}

/// Puts text on the clipboard, with HTML beside it when there is some.
pub fn set_clipboard(text: &str, html: Option<&str>) -> bool {
    call("setClipboard", |env, class| {
        let text = env.new_string(text)?;
        let html = match html {
            Some(html) => JObject::from(env.new_string(html)?),
            None => JObject::null(),
        };
        env.call_static_method(
            class,
            jni_str!("setClipboard"),
            jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Z"),
            &[JValue::Object(&text), JValue::Object(&html)],
        )?
        .z()
    })
    .unwrap_or(false)
}

/// Whether a picture is on the clipboard, judged from its description only.
pub fn clipboard_has_picture() -> bool {
    call("clipboardHasPicture", |env, class| env.call_static_method(class, jni_str!("clipboardHasPicture"), jni_sig!("()Z"), &[])?.z())
        .unwrap_or(false)
}

/// The encoded file (PNG, JPEG, WebP) of the picture on the clipboard.
pub fn clipboard_picture() -> Option<Vec<u8>> {
    call("clipboardPicture", |env, class| {
        let bytes = env.call_static_method(class, jni_str!("clipboardPicture"), jni_sig!("()[B"), &[])?.l()?;
        if bytes.is_null() {
            return Ok(None);
        }
        let bytes = env.cast_local::<JByteArray>(bytes)?;
        Ok(Some(env.convert_byte_array(&bytes)?))
    })
    .flatten()
}

// ---- Dragging in from other apps ----

/// Tells the activity the page a drop from another app is for from now on (none while no page
/// has the window). It keeps it with each drop as the drop lands. False when it was not told.
pub fn set_drop_page(page: Option<u64>) -> bool {
    call("setDropPage", |env, class| {
        let page = env.new_string(page.map(|p| p.to_string()).unwrap_or_default())?;
        env.call_static_method(class, jni_str!("setDropPage"), jni_sig!("(Ljava/lang/String;)V"), &[JValue::Object(&page)])?;
        Ok(())
    })
    .is_some()
}

/// The oldest drop whose copies are made: the page it landed on, the pictures as files the
/// activity copied into the cache, how many dropped items were not pictures, and an optional failed name. The activity
/// hands it over as lines (editor identity, that count, failed name, then one path a line), as
/// `storage_roots` hands its paths over.
pub fn take_drop() -> Option<(Option<u64>, Vec<PathBuf>, usize, Option<String>)> {
    let text = call("takeDrop", |env, class| {
        let text = env.call_static_method(class, jni_str!("takeDrop"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
        string_of(env, text)
    })
    .flatten()
    .filter(|text| !text.is_empty())?;
    let mut lines = text.lines();
    let page = lines.next().and_then(|page| page.parse().ok());
    let skipped = lines.next().and_then(|n| n.parse().ok()).unwrap_or(0);
    let failed = lines.next().filter(|name| !name.is_empty()).map(str::to_owned);
    Some((page, lines.filter(|line| !line.is_empty()).map(PathBuf::from).collect(), skipped, failed))
}

// ---- The soft keyboard ----

/// Shows or hides the soft keyboard.
pub fn set_keyboard(shown: bool) {
    call("setKeyboard", |env, class| {
        env.call_static_method(class, jni_str!("setKeyboard"), jni_sig!("(Z)V"), &[JValue::Bool(shown)])?;
        Ok(())
    });
}

/// Starts the keyboard afresh after the caret moved, showing it again if it was put away.
pub fn reset_keyboard() {
    call("resetKeyboard", |env, class| {
        env.call_static_method(class, jni_str!("resetKeyboard"), jni_sig!("()V"), &[])?;
        Ok(())
    });
}

/// What the keyboard sent since the last call, as `softkeyboard::Decoder` reads it.
pub fn take_keyboard_input() -> Option<String> {
    call("takeKeyboardInput", |env, class| {
        let input = env.call_static_method(class, jni_str!("takeKeyboardInput"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
        string_of(env, input)
    })
    .flatten()
}

/// Starts a thread that wakes the window whenever the keyboard sends something, so typed text
/// appears without the window drawing frames while it waits. Call once, from the app's thread.
pub fn start_keyboard_waker(ctx: egui::Context) {
    let Some(class) = call("keyboard waker", |env, class| env.new_global_ref(class)) else { return };
    let spawned = std::thread::Builder::new().name("keyboard-waker".into()).spawn(move || wait_for_keyboard(&class, &ctx));
    if let Err(error) = spawned {
        log::warn!("keyboard waker: {error}");
    }
}

fn wait_for_keyboard(class: &Global<JClass<'static>>, ctx: &egui::Context) {
    let Ok(vm) = JavaVM::singleton() else { return };
    loop {
        let woke = vm.attach_current_thread(|env| -> jni::errors::Result<bool> {
            env.call_static_method(class, jni_str!("waitForKeyboardInput"), jni_sig!("(J)Z"), &[JValue::Long(5_000)])?.z()
        });
        match woke {
            Ok(true) => ctx.request_repaint(),
            Ok(false) => {}
            Err(error) => {
                log::warn!("keyboard waker stopped: {error}");
                return;
            }
        }
    }
}

// ---- Shared storage ----

/// Whether NoteCraft may read and write folders anywhere in shared storage.
pub fn has_all_files_access() -> bool {
    call("hasAllFilesAccess", |env, class| env.call_static_method(class, jni_str!("hasAllFilesAccess"), jni_sig!("()Z"), &[])?.z()).unwrap_or(false)
}

/// Opens Android's screen (or dialog) that grants access to shared storage.
pub fn ask_all_files_access() {
    call("askAllFilesAccess", |env, class| {
        env.call_static_method(class, jni_str!("askAllFilesAccess"), jni_sig!("()V"), &[])?;
        Ok(())
    });
}

/// The roots of shared storage: the phone's own first, then SD cards and USB drives.
pub fn storage_roots() -> Vec<PathBuf> {
    call("storageRoots", |env, class| {
        let roots = env.call_static_method(class, jni_str!("storageRoots"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
        string_of(env, roots)
    })
    .flatten()
    .map(|roots| roots.lines().filter(|line| !line.is_empty()).map(PathBuf::from).collect())
    .unwrap_or_default()
}
