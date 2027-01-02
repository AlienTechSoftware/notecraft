//! The native activity: Android's entry point into NoteCraft.

use crate::{insets, storage, welcome};
use eframe::{egui_wgpu::WgpuSetupCreateNew, wgpu};
use notecraft_engine::Session;
use notecraft_store::Settings;
use notecraft_ui_egui::NoteCraftApp;
use std::ffi::CString;
use std::path::PathBuf;
use winit::platform::android::activity::AndroidApp;

/// Android's loader calls this, by name, on the activity's own thread once the APK's
/// `libnotecraft_android.so` is loaded. The name must not be mangled; that attribute is the
/// only unsafe code in NoteCraft (see android/Cargo.toml).
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("NoteCraft"));
    std::panic::set_hook(Box::new(|info| log::error!("NoteCraft stopped: {info}")));
    if let Err(error) = run(app) {
        log::error!("NoteCraft could not start: {error}");
    }
}

fn run(app: AndroidApp) -> Result<(), String> {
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
    // A chosen folder that is not there is never swapped for the app folder in silence:
    // the app folder opens for this run, the saved choice stays saved, and the person is
    // told, so pages written meanwhile are known to be in the app folder. Choosing the
    // folder again, or "Use the default folder", is an explicit action in the settings.
    let saved = notecraft_store::settings::configured_notebooks_dir(&settings);
    let (root, unavailable) = storage::startup_root(saved, &layout.notebooks);
    if let Some(chosen) = unavailable {
        log::warn!("the chosen notebooks folder {} is not available; opening {} instead", chosen.display(), root.display());
        alerts.push((
            "notebooks-folder-unavailable",
            format!(
                "The notebooks folder you chose, {}, is not available, so NoteCraft has opened its own folder, {}, for now. \
                 Pages you write will be kept there, not in the folder you chose. Your choice is still saved: \
                 when the folder is back, restart NoteCraft or choose it again in the settings. \
                 To keep using this folder instead, choose \"Use the default folder\" in the settings.",
                chosen.display(),
                root.display()
            ),
        ));
    }
    let session = Session::new(&root, settings).map_err(|e| format!("cannot open the notebooks folder {}: {e}", root.display()))?;

    // Android's clipboard, through the APK's Java activity (crates/ui-egui/src/java.android.rs).
    let clipboard: Box<dyn notecraft_ui_egui::clipboard::Board> = match notecraft_ui_egui::clipboard::open() {
        Ok(board) => board,
        Err(error) => {
            log::info!("clipboard: {error}");
            Box::new(notecraft_ui_egui::clipboard::Unavailable)
        }
    };

    let window = app.clone();
    // eframe calls App::save only when it has a storage file, so the suspend save needs one.
    let options = eframe::NativeOptions {
        android_app: Some(app),
        wgpu_options: graphics(),
        persistence_path: Some(layout.app_data.join("eframe-state.ron")),
        ..Default::default()
    };
    eframe::run_native(
        "NoteCraft",
        options,
        Box::new(move |cc| {
            // Wakes the window when the soft keyboard sends text (issue #672).
            notecraft_ui_egui::java::start_keyboard_waker(cc.egui_ctx.clone());
            let setup_payload: PathBuf = payload.clone();
            let mut app = NoteCraftApp::new(session)
                .with_default_notebooks_root(layout.notebooks)
                .with_welcome_notebook_setup(move |notebooks_root, format, expected_manifest| match expected_manifest {
                    Some(expected) => notecraft_setup::install_edition_if_unchanged(&setup_payload, notebooks_root, format, expected)
                        .map_err(|error| error.to_string()),
                    None => notecraft_setup::install_edition(&setup_payload, notebooks_root, format).map(Some).map_err(|error| error.to_string()),
                })
                .with_clipboard(clipboard);
            for (key, message) in alerts.drain(..) {
                app.alert(key, "NoteCraft", &message);
            }
            log::info!("window ready");
            Ok(Box::new(Shell { app, focused: true, window, keyboard: Keyboard::default(), ctx: None }))
        }),
    )
    .map_err(|e| format!("the window failed: {e}"))
}

fn graphics() -> eframe::WgpuConfiguration {
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    let backends = setup.instance_descriptor.backends & wgpu::Instance::enabled_backend_features();
    if backends.contains(wgpu::Backends::VULKAN | wgpu::Backends::GL) {
        // Both graphics APIs can claim the same Android native window when wgpu creates
        // its surfaces. Find a usable Vulkan adapter before either API sees that window.
        let mut descriptor = setup.clone().instance_descriptor;
        descriptor.backends = wgpu::Backends::VULKAN;
        let instance = wgpu::Instance::new(descriptor);
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
        let supports_vulkan = adapters.iter().any(|adapter| {
            let device = (setup.device_descriptor)(adapter);
            adapter.features().contains(device.required_features) && device.required_limits.check_limits(&adapter.limits())
        });
        setup.instance_descriptor.backends = if supports_vulkan { wgpu::Backends::VULKAN } else { wgpu::Backends::GL };
    }
    log::info!("Android graphics backends: {:?}", setup.instance_descriptor.backends);
    eframe::WgpuConfiguration { wgpu_setup: setup.into(), ..Default::default() }
}

/// The egui app inside Android's window.
struct Shell {
    app: NoteCraftApp,
    /// Whether the activity had the input focus last frame.
    focused: bool,
    /// The activity, asked each frame where the system bars are.
    window: AndroidApp,
    /// The soft keyboard, through the Java activity's input view.
    keyboard: Keyboard,
    /// The last egui context, so a suspend can run one logic pass without a frame.
    ctx: Option<egui::Context>,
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
        if let Some(size) = window
            && let Some(free) = insets::safe_area((content.left, content.top, content.right, content.bottom), size.x, size.y, pixels_per_point)
        {
            let margin = egui::epaint::MarginF32 { left: free.left, right: free.right, top: free.top, bottom: free.bottom };
            raw_input.safe_area_insets = Some(egui::SafeAreaInsets(margin));
        }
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

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.ctx.is_none() {
            self.ctx = Some(ctx.clone());
        }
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
    }

    /// Android stops the app once it leaves the screen, and eframe calls this on the way out,
    /// even when no frame draws after the focus is lost. Writes the page then, idempotently.
    fn save(&mut self, _storage: &mut dyn eframe::Storage) {
        self.suspend_save();
        log::info!("suspend: page saved");
    }

    fn on_exit(&mut self) {
        self.app.save_page_now();
    }
}

impl Shell {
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
        drop(ctx.run_ui(raw, |ui| app.show_with_suspend(ui, true)));
    }
}
