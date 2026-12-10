//! Calls into the APK's Java activity, `com.alientechsoftware.notecraft.NoteCraftActivity`
//! (`android/java`), for what Android offers only to Java: the clipboard (issue #671), the soft
//! keyboard's composing text (issue #672), access to shared storage (issues #636, #657) and the
//! folders another app shares through the system's folder picker (issue #862).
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

// ---- Folders other apps share (issue #862) ----

/// Runs `f` with `class` on the calling thread, which may be any thread: a worker cannot find
/// the activity's class by name, so it is given a global reference made on the app's thread.
fn call_on<T>(
    class: &Global<JClass<'static>>,
    what: &str,
    f: impl for<'local> FnOnce(&mut Env<'local>, &Global<JClass<'static>>) -> jni::errors::Result<T>,
) -> Option<T> {
    let vm = match JavaVM::singleton() {
        Ok(vm) => vm,
        Err(error) => {
            log::warn!("Java {what}: no JavaVM: {error}");
            return None;
        }
    };
    match vm.attach_current_thread(|env| f(env, class)) {
        Ok(value) => Some(value),
        Err(error) => {
            log::warn!("Java {what}: {error}");
            None
        }
    }
}

/// The activity's class, for the calls a worker thread makes.
pub fn activity_class() -> Option<Global<JClass<'static>>> {
    call("activity class", |env, class| env.new_global_ref(class))
}

/// Opens the system's folder picker; [`take_picked_folder`] has its answer later.
pub fn pick_shared_folder() -> bool {
    call("pickSharedFolder", |env, class| env.call_static_method(class, jni_str!("pickSharedFolder"), jni_sig!("()Z"), &[])?.z()).unwrap_or(false)
}

/// The picker's answer, once: a tree address, `""` when it was cancelled, `"!"` when no picker
/// opened. `None` while there is no answer.
pub fn take_picked_folder() -> Option<String> {
    call("takePickedFolder", |env, class| {
        let answer = env.call_static_method(class, jni_str!("takePickedFolder"), jni_sig!("()Ljava/lang/String;"), &[])?.l()?;
        string_of(env, answer)
    })
    .flatten()
}

/// The shared folder's name, as the app that shares it gives it.
pub fn shared_folder_name(tree: &str) -> Option<String> {
    call("sharedFolderName", |env, class| {
        let tree = env.new_string(tree)?;
        let name = env
            .call_static_method(class, jni_str!("sharedFolderName"), jni_sig!("(Ljava/lang/String;)Ljava/lang/String;"), &[JValue::Object(&tree)])?
            .l()?;
        string_of(env, name)
    })
    .flatten()
}

/// Gives back the access Android keeps for a shared folder. Its files are not touched.
pub fn forget_shared_folder(tree: &str) {
    call("forgetSharedFolder", |env, class| {
        let tree = env.new_string(tree)?;
        env.call_static_method(class, jni_str!("forgetSharedFolder"), jni_sig!("(Ljava/lang/String;)V"), &[JValue::Object(&tree)])?;
        Ok(())
    });
}

/// Whether NoteCraft still may read and write the shared folder.
pub fn can_use_shared_folder(class: &Global<JClass<'static>>, tree: &str) -> bool {
    call_on(class, "canUseSharedFolder", |env, class| {
        let tree = env.new_string(tree)?;
        env.call_static_method(class, jni_str!("canUseSharedFolder"), jni_sig!("(Ljava/lang/String;)Z"), &[JValue::Object(&tree)])?.z()
    })
    .unwrap_or(false)
}

/// One folder of the tree, as `NoteCraftActivity.listSharedFolder` writes it.
pub fn list_shared_folder(class: &Global<JClass<'static>>, tree: &str, id: &str) -> Option<String> {
    call_on(class, "listSharedFolder", |env, class| {
        let (tree, id) = (env.new_string(tree)?, env.new_string(id)?);
        let listing = env
            .call_static_method(
                class,
                jni_str!("listSharedFolder"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"),
                &[JValue::Object(&tree), JValue::Object(&id)],
            )?
            .l()?;
        string_of(env, listing)
    })
    .flatten()
}

/// One document's bytes.
pub fn read_shared_file(class: &Global<JClass<'static>>, tree: &str, id: &str) -> Option<Vec<u8>> {
    call_on(class, "readSharedFile", |env, class| {
        let (tree, id) = (env.new_string(tree)?, env.new_string(id)?);
        let bytes = env
            .call_static_method(
                class,
                jni_str!("readSharedFile"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;)[B"),
                &[JValue::Object(&tree), JValue::Object(&id)],
            )?
            .l()?;
        if bytes.is_null() {
            return Ok(None);
        }
        let bytes = env.cast_local::<JByteArray>(bytes)?;
        Ok(Some(env.convert_byte_array(&bytes)?))
    })
    .flatten()
}

/// Replaces one document's bytes; answers its new stamp.
pub fn write_shared_file(class: &Global<JClass<'static>>, tree: &str, id: &str, bytes: &[u8]) -> Option<String> {
    call_on(class, "writeSharedFile", |env, class| {
        let (tree, id) = (env.new_string(tree)?, env.new_string(id)?);
        let bytes = env.byte_array_from_slice(bytes)?;
        let stamp = env
            .call_static_method(
                class,
                jni_str!("writeSharedFile"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;[B)Ljava/lang/String;"),
                &[JValue::Object(&tree), JValue::Object(&id), JValue::Object(&bytes)],
            )?
            .l()?;
        string_of(env, stamp)
    })
    .flatten()
}

/// Makes a file or a folder in the folder `parent`; answers its id.
pub fn create_shared_item(class: &Global<JClass<'static>>, tree: &str, parent: &str, name: &str, folder: bool) -> Option<String> {
    call_on(class, "createSharedItem", |env, class| {
        let (tree, parent, name) = (env.new_string(tree)?, env.new_string(parent)?, env.new_string(name)?);
        let id = env
            .call_static_method(
                class,
                jni_str!("createSharedItem"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Z)Ljava/lang/String;"),
                &[JValue::Object(&tree), JValue::Object(&parent), JValue::Object(&name), JValue::Bool(folder)],
            )?
            .l()?;
        string_of(env, id)
    })
    .flatten()
}

/// Removes one document, or an empty folder.
pub fn delete_shared_item(class: &Global<JClass<'static>>, tree: &str, id: &str) -> bool {
    call_on(class, "deleteSharedItem", |env, class| {
        let (tree, id) = (env.new_string(tree)?, env.new_string(id)?);
        env.call_static_method(
            class,
            jni_str!("deleteSharedItem"),
            jni_sig!("(Ljava/lang/String;Ljava/lang/String;)Z"),
            &[JValue::Object(&tree), JValue::Object(&id)],
        )?
        .z()
    })
    .unwrap_or(false)
}
