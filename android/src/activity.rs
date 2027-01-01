//! The native activity: Android's entry point into NoteCraft, with the ArtCraft builder shell.
//!
//! ArtCraft's Android shell adds the builder's SAF picker bridge, localhost MCP endpoint,
//! system-font fallback, startup performance profile and stable GLES startup path on top of
//! NoteCraft's Android port. The activity keeps NoteCraft's own input/accessibility and
//! Welcome-notebook behavior.

use crate::{CONTROL_TX, EGUI_CTX, gpu_fallback, insets, mcp_http, mobile_text_bar, perf_profile, saf, storage, system_fonts, welcome};
use notecraft_engine::Session;
use notecraft_store::Settings;
use notecraft_ui_egui::NoteCraftApp;
use std::ffi::CString;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Android's loader calls this, by name, on the activity's own thread once the APK's
/// `libnotecraft_android.so` is loaded. The name must not be mangled; that attribute is the
/// only unsafe code in the shell itself (the JNI modules carry their own narrow allowances).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
fn android_main(app: android_activity::AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("NoteCraft"));
    std::panic::set_hook(Box::new(|info| log::error!("NoteCraft stopped: {info}")));
    perf_profile::init();
    if let Err(error) = run(app) {
        log::error!("NoteCraft could not start: {error}");
    }
}

fn run(app: android_activity::AndroidApp) -> Result<(), String> {
    if let Ok(offset) = time::UtcOffset::current_local_offset() {
        notecraft_model::time::set_local_offset(offset.whole_seconds());
    }
    let layout = storage::layout(app.internal_data_path().as_deref(), app.external_data_path().as_deref())
        .ok_or("Android reported no internal storage for the app")?;
    log::info!(
        "start: NoteCraft {} notebooks={} settings={} temp={}",
        env!("CARGO_PKG_VERSION"),
        layout.notebooks.display(),
        layout.settings.display(),
        std::env::temp_dir().display()
    );
    log::info!("ArtCraft Android builder shell starting ({} + MCP + system fonts + GLES)", saf::SAF_MARKER);

    system_fonts::install_font_env(&app);
    let scraper = saf::Bridge::new(&app);
    let saf_state = Arc::new(SafState::default());
    install_saf_launcher(scraper.clone_ref(), Arc::clone(&saf_state));
    install_android_display_settings(&scraper);

    let mut alerts: Vec<(&str, String)> = Vec::new();

    // The bundled Welcome notebook: unpacked into app storage once per version. A failure is
    // shown in the window; the app runs without it.
    let payload = layout.payload.clone();
    match CString::new(welcome::ASSET).ok().and_then(|name| app.asset_manager().open(&name)) {
        Some(asset) => match welcome::refresh(asset, &payload, env!("CARGO_PKG_VERSION")) {
            Ok(true) => log::info!("Welcome notebook payload unpacked to {}", payload.display()),
            Ok(false) => log::info!("Welcome notebook payload is current"),
            Err(error) => alerts.push(("welcome-payload", format!("The Welcome notebook bundled with NoteCraft could not be unpacked: {error}"))),
        },
        None => alerts.push((
            "welcome-payload",
            format!("This build of NoteCraft has no {} asset, so the Welcome notebook cannot be installed.", welcome::ASSET),
        )),
    }

    std::fs::create_dir_all(&layout.notebooks).map_err(|e| format!("cannot create {}: {e}", layout.notebooks.display()))?;
    let settings = Settings::at(&layout.settings);
    let root = notecraft_store::settings::configured_notebooks_dir(&settings).filter(|p| p.is_dir()).unwrap_or_else(|| layout.notebooks.clone());
    let session = Session::new(&root, settings).map_err(|e| format!("cannot open the notebooks folder {}: {e}", root.display()))?;

    // Android's clipboard, through the APK's Java activity (crates/ui-egui/src/java.android.rs).
    let clipboard: Box<dyn notecraft_ui_egui::clipboard::Board> = match notecraft_ui_egui::clipboard::open() {
        Ok(board) => board,
        Err(error) => {
            log::info!("clipboard: {error}");
            Box::new(notecraft_ui_egui::clipboard::Unavailable)
        }
    };
    mobile_text_bar::set_clipboard_getter(|| notecraft_ui_egui::java::clipboard_text().unwrap_or_default());

    let window = app.clone();
    // Whether the window is on screen and drawing; the MCP endpoint waits for this and answers
    // quickly when Android has paused the activity off screen.
    let ready = Arc::new(AtomicBool::new(false));
    let mut options = eframe::NativeOptions {
        android_app: Some(app.clone()),
        // eframe calls App::save only when it has a storage file, so the suspend save needs one.
        persistence_path: Some(layout.app_data.join("eframe-state.ron")),
        ..Default::default()
    };
    let gpu_guard = gpu_fallback::configure_wgpu(&mut options, &layout.app_data);
    let app_bridge = scraper.clone_ref();
    let app_state = Arc::clone(&saf_state);
    let app_ready = Arc::clone(&ready);
    let result = eframe::run_native(
        "NoteCraft",
        options,
        Box::new(move |cc| {
            // Wakes the window when the soft keyboard sends text (issue #672).
            notecraft_ui_egui::java::start_keyboard_waker(cc.egui_ctx.clone());
            let setup_payload: PathBuf = payload.clone();
            let notebooks_root = layout.notebooks.clone();
            let token_dir = layout.notebooks.parent().map(PathBuf::from);
            let (control_tx, control_rx) = std::sync::mpsc::channel();
            if let Ok(mut slot) = CONTROL_TX.lock() {
                *slot = Some(control_tx);
            }
            if let Ok(mut slot) = EGUI_CTX.lock() {
                *slot = Some(cc.egui_ctx.clone());
            }
            let control_server =
                notecraft_ui_egui::control::ControlServer { port: 0, key_file: layout.app_data.join("control-key.local"), key: String::new() };
            let mut app = NoteCraftApp::new(session)
                .with_default_notebooks_root(notebooks_root)
                .with_welcome_notebook_setup(move |notebooks_root, format, expected_manifest| match expected_manifest {
                    Some(expected) => notecraft_setup::install_edition_if_unchanged(&setup_payload, notebooks_root, format, expected)
                        .map_err(|error| error.to_string()),
                    None => notecraft_setup::install_edition(&setup_payload, notebooks_root, format).map(Some).map_err(|error| error.to_string()),
                })
                .with_clipboard(clipboard)
                .with_control(control_server, control_rx);
            for (key, message) in alerts.drain(..) {
                app.alert(key, "NoteCraft", &message);
            }
            let ready_flag = Arc::clone(&app_ready);
            let mcp = mcp_http::start_mcp_service(
                "NoteCraft".to_string(),
                env!("CARGO_PKG_VERSION").to_string(),
                Arc::new(move || ready_flag.load(Ordering::Relaxed)),
                token_dir,
            );
            log::info!("window ready");
            Ok(Box::new(Shell {
                app,
                focused: true,
                window,
                keyboard: Keyboard::default(),
                ctx: None,
                bridge: app_bridge.clone_ref(),
                saf_state: Arc::clone(&app_state),
                ready: app_ready,
                render_state: None,
                _mcp: mcp,
            }))
        }),
    );
    if let Err(error) = result {
        gpu_guard.record_error();
        return Err(format!("the window failed: {error}"));
    }
    Ok(())
}

struct SafState {
    next_id: AtomicU64,
    mirror: saf::SaveMirror,
}

impl Default for SafState {
    fn default() -> Self {
        Self { next_id: AtomicU64::new(0), mirror: saf::SaveMirror::default() }
    }
}

fn install_android_display_settings(bridge: &saf::Bridge) {
    use notecraft_ui_egui::android_fullscreen;
    android_fullscreen::set_initial(bridge.is_immersive_fullscreen());
    android_fullscreen::set_keyboard_redraw_initial(bridge.is_keyboard_redraw_enabled());
    let fullscreen_bridge = bridge.clone_ref();
    android_fullscreen::set_handler(move |enabled| {
        if let Err(error) = fullscreen_bridge.set_immersive_fullscreen(enabled) {
            log::warn!("Android immersive mode: {error}");
        }
    });
    let keyboard_bridge = bridge.clone_ref();
    android_fullscreen::set_keyboard_redraw_handler(move |enabled| {
        if let Err(error) = keyboard_bridge.set_keyboard_redraw_enabled(enabled) {
            log::warn!("Android keyboard redraw: {error}");
        }
    });
}

fn install_saf_launcher(bridge: saf::Bridge, state: Arc<SafState>) {
    let picker_bridge = bridge.clone_ref();
    let hook_state = Arc::clone(&state);
    notecraft_ui_egui::filepicker::set_picker_hook(move |kind| {
        use notecraft_ui_egui::filepicker::PickKind;
        let id = hook_state.next_id.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let is_save = matches!(&kind, PickKind::Save(_));
        let answer = match &kind {
            PickKind::Open { multiple } => picker_bridge.pick_open_blocking(id, *multiple, saf::PICK_TIMEOUT),
            PickKind::Save(name) => picker_bridge.pick_blocking(id, Some(name.as_str()), saf::PICK_TIMEOUT),
            PickKind::Folder => picker_bridge.pick_folder_blocking(id, saf::PICK_TIMEOUT),
        };
        match answer {
            Ok(saf::PickAnswer::Paths(paths)) => {
                if is_save && let Some(path) = paths.first() {
                    hook_state.mirror.track(id, path);
                }
                Some(paths.into_iter().map(PathBuf::from).collect())
            }
            Ok(saf::PickAnswer::Cancelled) => None,
            Err(error) if error == "STORAGE_ACCESS_REQUIRED" => {
                notecraft_ui_egui::filepicker::storage_access_needed();
                None
            }
            Err(error) => {
                log::error!("NoteCraft Android file picker: {error}");
                notecraft_ui_egui::filepicker::show_notice(error);
                None
            }
        }
    });
}

/// The egui app inside Android's window.
struct Shell {
    app: NoteCraftApp,
    /// Whether the activity had the input focus last frame.
    focused: bool,
    /// The activity, asked each frame where the system bars are.
    window: android_activity::AndroidApp,
    /// The soft keyboard, through the Java activity's input view.
    keyboard: Keyboard,
    /// The last egui context, so a suspend can run one logic pass without a frame.
    ctx: Option<egui::Context>,
    /// The ArtCraft SAF bridge for staged save commits.
    bridge: saf::Bridge,
    /// Shared save-mirror state owned by the picker hook.
    saf_state: Arc<SafState>,
    /// Whether the window is on screen and drawing (the MCP server checks this).
    ready: Arc<AtomicBool>,
    /// The wgpu renderer, kept so a suspend-save pass can apply its own texture changes.
    render_state: Option<eframe::egui_wgpu::RenderState>,
    /// The builder's localhost MCP endpoint; dropping it stops the server.
    _mcp: Option<mcp_http::Endpoint>,
}

impl Drop for Shell {
    fn drop(&mut self) {
        self.ready.store(false, Ordering::Relaxed);
        self.saf_state.mirror.flush(&self.bridge);
    }
}

/// The soft keyboard's state between frames (issue #672).
#[derive(Default)]
struct Keyboard {
    /// When the keyboard is shown, hidden or started afresh (issues #727, #756).
    tracker: notecraft_ui_egui::softkeyboard::Tracker,
    /// What the keyboard is composing, carried across frames.
    decoder: notecraft_ui_egui::softkeyboard::Decoder,
}

impl Keyboard {
    /// Passes a request on to the Java input view.
    fn ask(&mut self, request: Option<notecraft_ui_egui::softkeyboard::Request>) {
        use notecraft_ui_egui::softkeyboard::Request;
        match request {
            Some(Request::Show) => notecraft_ui_egui::java::set_keyboard(true),
            Some(Request::Hide) => {
                self.decoder.reset();
                notecraft_ui_egui::java::set_keyboard(false);
            }
            Some(Request::Restart) => {
                self.decoder.reset();
                notecraft_ui_egui::java::reset_keyboard();
            }
            None => {}
        }
    }
}

impl eframe::App for Shell {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // The status bar and the navigation bar lie over the window's surface: what Android
        // leaves free between them becomes egui's content area, so nothing is drawn under them.
        let pixels_per_point = raw_input.viewport().native_pixels_per_point.unwrap_or_else(|| ctx.pixels_per_point());
        let window = raw_input.screen_rect.map(|r| r.size() * pixels_per_point);
        let content = self.window.content_rect();
        let ime_bottom = if pixels_per_point > 0.0 { self.bridge.ime_inset_bottom() as f32 / pixels_per_point } else { 0.0 };
        if let Some(size) = window
            && let Some(free) = insets::safe_area((content.left, content.top, content.right, content.bottom), size.x, size.y, pixels_per_point)
        {
            let margin = egui::epaint::MarginF32 { left: free.left, right: free.right, top: free.top, bottom: free.bottom.max(ime_bottom) };
            raw_input.safe_area_insets = Some(egui::SafeAreaInsets(margin));
        } else if ime_bottom > 0.0 {
            let margin = egui::epaint::MarginF32 { left: 0.0, right: 0.0, top: 0.0, bottom: ime_bottom };
            raw_input.safe_area_insets = Some(egui::SafeAreaInsets(margin));
        }
        // The builder's mobile selection bar sits above egui's text fields and consumes its own
        // taps before the window's normal touch routing.
        mobile_text_bar::process_raw_input(ctx, raw_input);
        // Android's Back button: it closes what is open over the page (a dialog, the
        // notebooks drawer, the File screen) before it does anything else.
        let mut back = false;
        raw_input.events.retain(|event| {
            let is_back = matches!(event, egui::Event::Key { key: egui::Key::BrowserBack, .. });
            if is_back && matches!(event, egui::Event::Key { pressed: true, .. }) {
                back = true;
            }
            !is_back
        });
        if back {
            self.app.system_back();
        }
        // What the soft keyboard sent: committed text, composing text and keys, in order. A tap
        // moves the caret, so the keyboard starts afresh and what it was composing stays typed.
        // The keyboard's events go first: they were sent before this frame's touches.
        // Java retires the connection before notifying NativeActivity. Drain it even
        // when the preceding frame already asked to hide the keyboard.
        if (self.keyboard.tracker.shown() || (self.focused && !raw_input.focused))
            && let Some(input) = notecraft_ui_egui::java::take_keyboard_input()
        {
            let typed = self.keyboard.decoder.events(&input);
            raw_input.events.splice(0..0, typed);
        }
        let tapped = raw_input.events.iter().any(|event| {
            matches!(event, egui::Event::Touch { phase: egui::TouchPhase::Start, .. } | egui::Event::PointerButton { pressed: true, .. })
        });
        let lifted = raw_input.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::Touch { phase: egui::TouchPhase::End | egui::TouchPhase::Cancel, .. }
                    | egui::Event::PointerButton { pressed: false, .. }
            )
        });
        if tapped {
            let request = self.keyboard.tracker.pressed();
            self.keyboard.ask(request);
        }
        if lifted {
            self.keyboard.tracker.lifted();
        }
        // A finger on the page pans it and a tap puts the caret there; a palm under a pen goes
        // nowhere (issues #665, #667, #670).
        self.app.route_touches(ctx, raw_input);
        raw_input.events.extend(self.app.take_events());
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Ok(mut slot) = EGUI_CTX.lock() {
            *slot = Some(ctx.clone());
        }
        self.sync_saf_mirror(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.ready.store(true, Ordering::Relaxed);
        let ctx = ui.ctx().clone();
        if self.ctx.is_none() {
            self.ctx = Some(ctx.clone());
        }
        if self.render_state.is_none() {
            self.render_state = frame.wgpu_render_state().cloned();
        }
        // The first frame painted means the GPU stack came up: clear the builder's startup marker.
        gpu_fallback::mark_ok();
        // Android may stop the app at any time once it leaves the screen: losing the focus
        // writes the page now rather than when the autosave would.
        let focused = ctx.input(|i| i.focused);
        let leaving = self.focused && !focused;
        self.focused = focused;
        let keyboard_navigation = ctx.input(|input| {
            input.events.iter().any(|event| {
                matches!(
                    event,
                    egui::Event::Key {
                        key: egui::Key::Enter
                            | egui::Key::Tab
                            | egui::Key::ArrowLeft
                            | egui::Key::ArrowRight
                            | egui::Key::ArrowUp
                            | egui::Key::ArrowDown
                            | egui::Key::Home
                            | egui::Key::End
                            | egui::Key::PageUp
                            | egui::Key::PageDown
                            | egui::Key::Backspace
                            | egui::Key::Delete,
                        pressed: true,
                        ..
                    }
                )
            })
        });
        self.app.show_with_suspend(ui, leaving);
        // A file dialog can return and the app write its file in this same frame; check right
        // away so the staged file is committed without waiting for another input event.
        self.sync_saf_mirror(&ctx);
        // Install system fallbacks once NoteCraft has installed its own bundled faces, so the
        // coverage check can skip scripts NoteCraft already draws (CJK, Arabic, emoji, ...).
        let notecraft_fonts = ctx.fonts(|view| view.definitions().font_data.contains_key(notecraft_ui_egui::fonts::INTERFACE_NAME));
        if notecraft_fonts {
            system_fonts::install_system_fonts(&ctx);
        }
        // The page editor reads keys itself rather than through a TextEdit, so it asks for the
        // soft keyboard here while a block has the caret. A TextEdit asks on its own.
        if let Some(cursor) = self.app.keyboard_caret_rect() {
            ctx.output_mut(|o| {
                if o.ime.is_none() {
                    o.ime = Some(egui::output::IMEOutput {
                        purpose: egui::viewport::IMEPurpose::Normal,
                        rect: cursor,
                        cursor_rect: cursor,
                        should_interrupt_composition: false,
                    });
                }
            });
        }
        // The soft keyboard follows what egui asked for, through the Java input view; a new text
        // box or block starts it afresh, once for each tap.
        let wanted = focused && ctx.output(|o| o.ime.is_some());
        let focus = ctx.memory(|m| m.focused());
        let request = self.keyboard.tracker.frame(wanted, focus, keyboard_navigation);
        self.keyboard.ask(request);
        // Copies egui makes itself (a text box's Ctrl+C, a fallback when HTML could not be set)
        // go to Android's clipboard too; eframe has no Android clipboard of its own.
        ctx.output(|o| {
            for command in &o.commands {
                if let egui::OutputCommand::CopyText(text) = command
                    && !notecraft_ui_egui::java::set_clipboard(text, None)
                {
                    log::warn!("copied text did not reach the Android clipboard");
                }
            }
        });
        mobile_text_bar::show_text_bar(&ctx);
    }

    /// Android saves pages itself and eframe's `save` runs on backgrounding. The periodic
    /// eframe autosave would run a paintless UI pass every 30 seconds, which stops text input
    /// and drops focus in the middle of typing, so leave it off on Android.
    fn auto_save_interval(&self) -> std::time::Duration {
        std::time::Duration::MAX
    }

    /// Android stops the app once it leaves the screen, and eframe calls this on the way out,
    /// even when no frame draws after the focus is lost. Writes the page then, idempotently.
    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        self.ready.store(false, Ordering::Relaxed);
        self.suspend_save();
        log::info!("suspend: page saved");
    }

    fn on_exit(&mut self) {
        self.saf_state.mirror.flush(&self.bridge);
        self.app.save_page_now();
    }
}

impl Shell {
    fn sync_saf_mirror(&self, ctx: &egui::Context) {
        if self.saf_state.mirror.sync(&self.bridge) {
            ctx.request_repaint_after(std::time::Duration::from_millis(220));
        }
    }

    /// Writes the page on suspend, including the last keyboard text. That text is still queued in
    /// Java, and no frame will run before the window goes, so it is applied here: one logic pass
    /// with no painting, then the save that `show_with_suspend(.., true)` makes at its end.
    fn suspend_save(&mut self) {
        let Some(ctx) = self.ctx.clone() else {
            self.app.save_page_now();
            return;
        };
        let typed = notecraft_ui_egui::java::take_keyboard_input().map(|input| self.keyboard.decoder.events(&input)).unwrap_or_default();
        let raw = egui::RawInput { screen_rect: Some(ctx.content_rect()), events: typed, ..Default::default() };
        let app = &mut self.app;
        let mut output = ctx.run_ui(raw, |ui| app.show_with_suspend(ui, true));
        // This pass is not painted through eframe, so apply any font-atlas or image texture
        // changes it made directly; dropping them would leave the GPU copy stale and a later
        // partial glyph update could overflow it (a wgpu validation panic on resume).
        let Some(state) = &self.render_state else {
            output.textures_delta.clear();
            return;
        };
        let mut renderer = state.renderer.write();
        for (id, deltas) in output.textures_delta.set.drain() {
            for delta in deltas {
                renderer.update_texture(&state.device, &state.queue, id, &delta);
            }
        }
        for id in output.textures_delta.free.drain() {
            renderer.free_texture(&id);
        }
    }
}
