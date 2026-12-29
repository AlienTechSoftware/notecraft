#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
// NoteCraft is a GUI app on Windows in every profile. Diagnostics go to the local log/session
// files rather than opening a console beside the window.
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
//! NoteCraft desktop app: a native window over the engine.
//!
//! Usage: `notecraft [PATH] [--notebooks FOLDER] [--open PATH] [--expand-all] [--control PORT]`. The notebooks folder defaults to the
//! `NOTECRAFT_NOTEBOOKS` environment variable, then `Documents/NoteCraft` in the home folder.
//! PATH is a notebook, section group, section or page, relative to the notebooks folder or a
//! full path; anything but a page opens on its first page. A notebook kept elsewhere is opened.

mod applog;
mod telemetry;

use notecraft_engine::Session;
use notecraft_store::Settings;
use notecraft_ui_egui::NoteCraftApp;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::path::{Path, PathBuf};

struct Shell {
    windows: notecraft_ui_egui::windows::Host,
    _input_language_watcher: Option<notecraft_ui_egui::input_language::Watcher>,
}

impl eframe::App for Shell {
    /// Puts the clicks, keys and text that control requests queued into the next frame.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // Every key press in the app, for debugging (debug log level).
        for event in &raw_input.events {
            if let egui::Event::Key { key, pressed: true, modifiers, .. } = event {
                log::debug!("key press: {key:?} shift={} ctrl={} alt={}", modifiers.shift, modifiers.command, modifiers.alt);
            }
        }
        // Shift+Delete, Ctrl+Insert and Shift+Insert, which egui-winit reads on Windows only (issue #1306).
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        notecraft_ui_egui::clipboard::insert_and_delete_keys(&mut raw_input.events, notecraft_ui_egui::clipboard::text);
        // Ctrl+V, or Ctrl+Shift+V for the text only (issue #535).
        if let Some(plain) = notecraft_ui_egui::clipboard::take_keyboard_paste(&mut raw_input.events) {
            log::debug!("raw keyboard paste captured before egui clipboard handling (text only: {plain})");
            self.windows.queue_keyboard_paste(raw_input.viewport_id, plain);
        }
        // A precision touchpad's fractional wheel lines reach the page as points, so egui does
        // not smooth the system's own momentum into waves of speed (issue #710).
        let line = ctx.options(|o| o.input_options.line_scroll_speed);
        notecraft_ui_egui::fling::touchpad_lines_to_points(&mut raw_input.events, line);
        // A finger on the page pans it, and a palm under a pen goes nowhere (issues #667, #670).
        self.windows.route_touches(ctx, raw_input);
        self.windows.note_input(raw_input);
        raw_input.events.extend(self.windows.take_events(raw_input.viewport_id));
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.windows.logic(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.windows.show(ui);
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        opaque_clear(visuals)
    }
}

/// What the framebuffer is cleared to before each frame: the panel colour at full alpha.
/// eframe's default clear colour has alpha 0.7. This avoids partial alpha in the clear colour
/// without changing window transparency. Whether this helps the washout in issue #822 is unverified.
fn opaque_clear(visuals: &egui::Visuals) -> [f32; 4] {
    let fill = visuals.panel_fill;
    egui::Color32::from_rgb(fill.r(), fill.g(), fill.b()).to_normalized_gamma_f32()
}

fn use_own_window_frame(settings: &Settings) -> bool {
    settings.get("window_frame").as_deref() != Some("system")
}

/// Whether the window keeps drawing its own title bar, given the graphics backends it will be
/// drawn with (issue #805). On Windows, with OpenGL on an old driver (Intel HD Graphics 5500 in
/// the report), a window with no frame of the system's own was drawn about 20 points lower than
/// where it takes clicks, under a black band: every button had to be clicked above where it was
/// drawn. The Craft apps that use the system's title bar were not affected. So when OpenGL may be
/// used, the window opens with the system's frame, for this run only; the setting is not changed.
/// It has to be decided before the window exists: changing the frame of a window already drawn
/// with OpenGL leaves the same black band.
fn keep_own_frame(own_frame: bool, windows: bool, backends: Option<eframe::wgpu::Backends>) -> bool {
    own_frame && !(windows && backends.is_some_and(|b| b.contains(eframe::wgpu::Backends::GL)))
}

/// How the window shows each frame (issue #949). Vertical sync stays on unless File > Options >
/// Low-latency drawing is on, as PhotoCraft does for the same report: on some displays (G-SYNC on
/// NVIDIA, a 144 Hz screen among several) the pointer stuttered outside a focused NoteCraft and
/// was smooth inside it. `NOTECRAFT_PRESENT_MODE` (`vsync` or `novsync`) overrides the option, for
/// testing. Never an exact mode: wgpu stops at start-up on one the driver lacks, so off is
/// `AutoNoVsync`, which takes Immediate, else Mailbox, else Fifo.
fn present_mode(low_latency: Option<&str>, env: Option<&str>) -> eframe::wgpu::PresentMode {
    use eframe::wgpu::PresentMode;
    match env.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("vsync" | "fifo" | "autovsync") => return PresentMode::AutoVsync,
        Some("novsync" | "autonovsync" | "immediate" | "mailbox") => return PresentMode::AutoNoVsync,
        _ => {}
    }
    if low_latency.is_some_and(|v| v.trim() == "true") { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync }
}

/// The graphics backends the window will be created with, as `craft_gpu` chose them for this
/// computer: DirectX 12 alone when there is a usable graphics card, OpenGL as well or instead
/// when there is not, or what `WGPU_BACKEND` asks for.
fn planned_backends(options: &eframe::NativeOptions) -> Option<eframe::wgpu::Backends> {
    match &options.wgpu_options.wgpu_setup {
        eframe::egui_wgpu::WgpuSetup::CreateNew(setup) => Some(setup.instance_descriptor.backends),
        eframe::egui_wgpu::WgpuSetup::Existing(_) => None,
    }
}

fn desktop_options(viewport: egui::ViewportBuilder) -> eframe::NativeOptions {
    let defaults = eframe::NativeOptions::default();
    let wgpu_options = {
        let mut graphics = defaults.wgpu_options;
        if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut graphics.wgpu_setup {
            #[cfg(windows)]
            craft_gpu::configure(setup);
            // Issue #1039: egui asks for fixed limits (16 values between shader stages, 8192 pixel
            // textures) that some drivers lack, such as the Raspberry Pi 5's V3D (15, and 4096 on
            // OpenGL), and the window then never opens. Each limit is lowered to what the adapter has.
            let wanted = std::sync::Arc::clone(&setup.device_descriptor);
            setup.device_descriptor = std::sync::Arc::new(move |adapter| {
                let mut descriptor = wanted(adapter);
                descriptor.required_limits = fit_limits(descriptor.required_limits, &adapter.limits());
                descriptor
            });
        }
        graphics
    };
    eframe::NativeOptions { viewport, wgpu_options, ..defaults }
}

/// The limits asked for, each lowered to the adapter's where the adapter has less (issue #1039).
fn fit_limits(wanted: eframe::wgpu::Limits, adapter: &eframe::wgpu::Limits) -> eframe::wgpu::Limits {
    wanted.or_worse_values_from(adapter)
}

fn desktop_viewport(own_frame: bool) -> egui::ViewportBuilder {
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([820.0, 520.0])
        .with_title("NoteCraft")
        .with_app_id("com.alientechsoftware.notecraft");
    notecraft_ui_egui::windows::with_window_frame(viewport, own_frame)
}

fn notebooks_dir(args: &[String]) -> (PathBuf, bool) {
    let configured = notecraft_store::settings::configured_notebooks_dir(&Settings::default_location());
    // The development folder counts only in a debug build; a production install never reads it.
    let local = PathBuf::from("my-notebooks");
    let local = (cfg!(debug_assertions) && local.is_dir()).then_some(local);
    let may_use_local_app_data =
        implicit_notebooks_root(args, configured.as_deref(), local.as_deref(), std::env::var_os("NOTECRAFT_NOTEBOOKS").is_some());
    (notebooks_dir_from(args, configured, local, notecraft_store::settings::default_notebooks_dir()), may_use_local_app_data)
}

fn implicit_notebooks_root(args: &[String], configured: Option<&Path>, local: Option<&Path>, env_override: bool) -> bool {
    !env_override && configured.is_none() && local.is_none() && !args.iter().any(|arg| arg == "--notebooks")
}

fn notebooks_dir_from(args: &[String], configured: Option<PathBuf>, local: Option<PathBuf>, fallback: PathBuf) -> PathBuf {
    if let Some(i) = args.iter().position(|a| a == "--notebooks") {
        return args.get(i + 1).map(PathBuf::from).unwrap_or(fallback);
    }
    configured.or(local).unwrap_or(fallback)
}

/// Test/screenshot sandboxes are valid explicit roots but must never become the next
/// production default through `last_notebooks_root`.
fn should_remember_notebooks_root(root: &std::path::Path) -> bool {
    let temp = std::fs::canonicalize(std::env::temp_dir()).unwrap_or_else(|_| std::env::temp_dir());
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    !root.starts_with(temp)
}

/// Locates the generated HTML and CMGFM demo payload installed beside the app.
fn demo_payload(executable: &Path) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    #[cfg(target_os = "windows")]
    if let Some(parent) = executable.parent() {
        candidates.push(parent.join("demo").join("welcome-to-notecraft"));
    }

    #[cfg(target_os = "macos")]
    if let Some(parent) = executable.parent().and_then(|parent| parent.parent()) {
        candidates.push(parent.join("Resources/demo/welcome-to-notecraft"));
    }

    #[cfg(target_os = "linux")]
    candidates.extend(linux_demo_payload_candidates(executable, std::env::var_os("APPDIR").map(PathBuf::from)));

    #[cfg(target_os = "freebsd")]
    {
        if let Some(root) = executable.parent().and_then(|parent| parent.parent()) {
            candidates.push(root.join("share/notecraft/demo/welcome-to-notecraft"));
        }
        candidates.push(PathBuf::from("/usr/local/share/notecraft/demo/welcome-to-notecraft"));
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos", target_os = "freebsd")))]
    if let Some(parent) = executable.parent() {
        candidates.push(parent.join("demo").join("welcome-to-notecraft"));
    }

    let fallback = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/demo/DemoNotebook");
    Some(choose_demo_payload(&candidates, &fallback))
}

/// Linux installs are not necessarily under /usr: a portable tarball keeps share/ next to bin/.
/// Check that layout first, then the AppImage and system locations, so the wizard finds the
/// payload shipped with the running app instead of a build-machine path that does not exist.
#[cfg(target_os = "linux")]
fn linux_demo_payload_candidates(executable: &Path, appdir: Option<PathBuf>) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(root) = executable.parent().and_then(|parent| parent.parent()) {
        candidates.push(root.join("share/notecraft/demo/welcome-to-notecraft"));
    }
    if let Some(appdir) = appdir {
        candidates.push(appdir.join("usr/share/notecraft/demo/welcome-to-notecraft"));
    }
    candidates.push(PathBuf::from("/usr/share/notecraft/demo/welcome-to-notecraft"));
    candidates
}

/// First shipped payload that exists wins; the source copy is only a development fallback.
fn choose_demo_payload(candidates: &[PathBuf], fallback: &Path) -> PathBuf {
    candidates.iter().find(|path| path.is_dir()).cloned().unwrap_or_else(|| fallback.to_path_buf())
}

/// An explicit first-use request reopens setup with the user's saved preferences.
fn apply_first_use_flag(args: &[String], settings: &Settings) -> notecraft_store::Result<()> {
    if args.iter().any(|arg| arg == "--first-use") {
        settings.set("privacy_welcome_seen", "")?;
    }
    Ok(())
}

fn flag_value(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

/// Flags that take the word after them.
const VALUE_FLAGS: [&str; 4] = ["--notebooks", "--open", "--control", "--update-from"];

/// What to open: `--open PATH`, or else the first word that is neither a flag nor a flag's
/// value, so `notecraft D:\Notes\Work` and a file manager's "Open with" both work.
fn open_arg(args: &[String]) -> Option<String> {
    if let Some(p) = flag_value(args, "--open") {
        return Some(p);
    }
    let mut words = args.iter();
    while let Some(a) = words.next() {
        if VALUE_FLAGS.contains(&a.as_str()) {
            words.next();
        } else if a == "--new-version" || a == "--set-version" {
            // The version after it is not a page to open.
            if args.iter().skip_while(|x| *x != a).nth(1).is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit())) {
                words.next();
            }
        } else if !a.starts_with("--") {
            return Some(a.clone());
        }
    }
    None
}

fn icon() -> Option<egui::IconData> {
    let img = match image::load_from_memory(notecraft_ui_egui::LOGO_PNG) {
        Ok(img) => img.into_rgba8(),
        Err(error) => {
            applog::info(&format!("app icon decode failed: {error}"));
            return None;
        }
    };
    let (width, height) = img.dimensions();
    applog::info(&format!("app icon decoded: source=embedded-logo-png size={width}x{height} rgba_bytes={}", img.as_raw().len()));
    Some(egui::IconData { rgba: img.into_raw(), width, height })
}

/// Where notebooks go when the default folder in Documents cannot be made (issue #1034): the
/// per-user local app data folder on Windows, which Controlled folder access does not guard.
fn fallback_notebooks_dir() -> Option<PathBuf> {
    if cfg!(windows) { std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("NoteCraft").join("Notebooks")) } else { None }
}

/// The note shown when notebooks went to the fallback folder instead of the default one.
fn fallback_notice(wanted: &Path, used: &Path, error: &str, save_error: Option<&str>) -> String {
    let persistence = save_error.map_or_else(
        || "This folder will be used on later starts.".to_string(),
        |error| format!("NoteCraft could not remember this folder ({error}). You may need to select it again after restarting."),
    );
    format!(
        "NoteCraft could not create its notebooks folder\n{}\n({error}){}\n\nYour notebooks are kept in\n{}\n{persistence} File > Options > Notebooks folder chooses another folder.",
        wanted.display(),
        blocked_folder_hint(),
        used.display(),
    )
}

/// On Windows, what most often stops NoteCraft writing in Documents, and where to allow it.
fn blocked_folder_hint() -> &'static str {
    if cfg!(windows) {
        "\n\nWindows Security may be blocking it: Controlled folder access keeps apps out of Documents until they are allowed (Windows Security > Virus & threat protection > Ransomware protection > Allow an app through Controlled folder access)."
    } else {
        ""
    }
}

/// A release build on Windows has no console, so show the startup failure in a box.
fn fail(message: &str) -> ! {
    eprintln!("{message}");
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("NoteCraft").set_description(message).show();
    std::process::exit(1);
}

/// The NoteCraft copy installed for everyone, when there is one (Windows).
fn installed_copy() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let program_files = std::env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
        let exe = program_files.join("NoteCraft").join("notecraft.exe");
        exe.is_file().then_some(exe)
    }
    #[cfg(not(windows))]
    None
}

/// A path as the log may show it: the home folder becomes `~`, so a pasted log line does
/// not publish the account name. A path outside the home folder is shown as it is.
fn home_relative(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        // Rebuild the rest from its components so every separator is the platform one: the input
        // path may use `/` on Windows, and `display()` would keep it.
        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.components().collect::<std::path::PathBuf>().display()),
        None => path.display().to_string(),
    }
}

fn log_path(path: &Path) -> String {
    home_relative(path, std::env::home_dir().as_deref())
}

/// The start line for the log. It names the executable file, how many arguments there were
/// and where the settings live, without the paths and argument values a pasted line would
/// otherwise publish: an argument is often the page or notebook that was opened.
fn start_line(version: &str, exe: Option<&Path>, arg_count: usize, settings: &Path, home: Option<&Path>) -> String {
    let exe = exe.and_then(Path::file_name).map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "unknown".to_string());
    format!("start: NoteCraft {version} exe={exe} args={arg_count} settings={}", home_relative(settings, home))
}

fn main() -> eframe::Result {
    // First, while this is the only thread: on Linux and macOS the offset can only be read
    // safely then. Timestamps are kept in UTC and shown on the user's clock (issue #133); if
    // the offset cannot be read they are shown in UTC, as before.
    let local_offset = time::UtcOffset::current_local_offset();
    if let Ok(offset) = local_offset {
        notecraft_model::time::set_local_offset(offset.whole_seconds());
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The update helper started this copy with --finish-update: it runs the install and the restart,
    // then exits. This must run before any window opens.
    if let Some(result) =
        craft_update::self_update::finish(&notecraft_ui_egui::update_prompt::NOTECRAFT, &std::env::args_os().skip(1).collect::<Vec<_>>())
    {
        match &result {
            Ok(()) => applog::info("update helper: finished"),
            Err(e) => applog::line("ERROR", &format!("update helper: {e}")),
        }
        return Ok(());
    }
    let settings_dir = Settings::default_location().path().parent().map(std::path::Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    let telemetry_level =
        Settings::default_location().get("telemetry_level").as_deref().and_then(telemetry::Level::parse).unwrap_or_else(telemetry::Level::for_build);
    applog::init(settings_dir.clone(), telemetry_level == telemetry::Level::Debug);
    let telemetry = (telemetry_level != telemetry::Level::None)
        .then(|| telemetry::Session::start(telemetry::telemetry_root(&settings_dir), telemetry_level).ok())
        .flatten();
    if let Some(session) = &telemetry {
        notecraft_ui_egui::usage::register_session(telemetry_level.as_str(), session.id());
        let _ = session.record(telemetry::Level::Usage, "app_start", &[("version", env!("CARGO_PKG_VERSION"))]);
    }
    // The interface records its usage events through this sink. Every event goes to the local log;
    // it also goes to the telemetry session when one exists and its level allows the event.
    let session = telemetry;
    notecraft_ui_egui::usage::install(Box::new(move |level, event, fields| {
        // The log keeps the event name only; field values may name files, so they stay in the telemetry session.
        applog::info(&format!("event {event}"));
        if let Some(session) = &session {
            let level = match level {
                notecraft_ui_egui::usage::Level::Usage => telemetry::Level::Usage,
                notecraft_ui_egui::usage::Level::Warning => telemetry::Level::Warning,
                notecraft_ui_egui::usage::Level::Error => telemetry::Level::Error,
            };
            let _ = session.record(level, event, fields);
        }
    }));
    applog::info(&start_line(
        env!("CARGO_PKG_VERSION"),
        std::env::current_exe().ok().as_deref(),
        args.len(),
        Settings::default_location().path(),
        std::env::home_dir().as_deref(),
    ));
    match local_offset {
        Ok(offset) => applog::info(&format!("local time is UTC{offset}")),
        Err(error) => applog::info(&format!("local time offset unknown, timestamps are shown in UTC: {error}")),
    }
    if args.iter().any(|a| a == "--version") {
        println!("notecraft {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    // A development run tests an update against the installed copy: it hands `--new-version` to
    // the installed NoteCraft, which then downloads and installs over itself.
    #[allow(clippy::collapsible_if)]
    if cfg!(debug_assertions) && args.iter().any(|a| a == "--new-version" || a == "--set-version") {
        if let Some(installed) = installed_copy() {
            applog::info(&format!("development run: --new-version runs the installed copy {}", installed.display()));
            match std::process::Command::new(&installed).args(&args).spawn() {
                Ok(_) => return Ok(()),
                Err(error) => applog::line("ERROR", &format!("could not start the installed copy: {error}")),
            }
        }
    }
    let (root, may_use_local_app_data) = notebooks_dir(&args);
    applog::info(&format!("notebooks folder: {}", log_path(&root)));
    let executable = match std::env::current_exe() {
        Ok(path) => path,
        Err(error) => fail(&format!("Could not locate the generated Welcome notebook payload: {error}")),
    };
    let payload = demo_payload(&executable).unwrap_or_else(|| fail("Could not locate the generated Welcome notebook payload."));
    let (session, root) = match Session::new(&root, Settings::default_location()) {
        Ok(s) => (s, root),
        Err(e) => {
            applog::line("ERROR", &format!("cannot open the notebooks folder {}: {e}", log_path(&root)));
            // Issue #1034: the default folder in Documents could not be made, often because
            // Windows Security's Controlled folder access keeps apps it does not know out of
            // Documents (it reports "file not found"). Notebooks then go to a folder NoteCraft may
            // write, and the person is told where and why.
            let fallback = may_use_local_app_data.then(fallback_notebooks_dir).flatten().filter(|dir| *dir != root);
            match fallback.and_then(|dir| Session::new(&dir, Settings::default_location()).ok().map(|s| (s, dir))) {
                Some((s, dir)) => {
                    applog::info(&format!("notebooks folder: {} instead (issue #1034)", log_path(&dir)));
                    // Remember the alternate folder only when the settings save succeeds.
                    let save_error = s.settings.set_atomically("last_notebooks_root", &dir.to_string_lossy()).err().map(|error| error.to_string());
                    if let Some(error) = &save_error {
                        applog::line("WARN", &format!("could not keep the notebooks folder: {error}"));
                    }
                    rfd::MessageDialog::new()
                        .set_level(rfd::MessageLevel::Warning)
                        .set_title("NoteCraft")
                        .set_description(fallback_notice(&root, &dir, &e.to_string(), save_error.as_deref()))
                        .show();
                    (s, dir)
                }
                None => fail(&format!("NoteCraft cannot open the notebooks folder {}: {e}{}", root.display(), blocked_folder_hint())),
            }
        }
    };
    // An explicit command-line root becomes the next launch's remembered notebook root.
    // This prevents a demo or another deliberately selected notebook from being replaced
    // by the old default folder on the next start.
    if args.iter().any(|arg| arg == "--notebooks") && should_remember_notebooks_root(&root) {
        let remembered = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
        let _ = session.settings.set("last_notebooks_root", &remembered.to_string_lossy());
    }
    let mut startup_alerts: Vec<(&str, String)> = Vec::new();
    if let Err(error) = apply_first_use_flag(&args, &session.settings) {
        let message = format!("Could not reopen first-use setup: {error}");
        applog::line("ERROR", &message);
        startup_alerts.push(("first-use", message));
    }

    let own_frame = use_own_window_frame(&session.settings);
    // Where the window was left, and how big, maximized or not (issue #887).
    let place = notecraft_ui_egui::window_place::Place::read(&session.settings);
    applog::info(&format!("window place: {place:?}"));
    let mut viewport = place.apply(desktop_viewport(own_frame));
    if let Some(icon) = icon() {
        applog::info(&format!("app icon installed on native viewport: size={}x{} rgba_bytes={}", icon.width, icon.height, icon.rgba.len()));
        viewport = viewport.with_icon(icon);
    } else {
        applog::info("app icon was not installed on native viewport");
    }
    let mut options = desktop_options(viewport);
    options.wgpu_options.surface.present_mode = present_mode(
        session.settings.get(notecraft_ui_egui::app::LOW_LATENCY_KEY).as_deref(),
        std::env::var("NOTECRAFT_PRESENT_MODE").ok().as_deref(),
    );
    applog::info(&format!("present mode: {:?}", options.wgpu_options.surface.present_mode));
    // OpenGL on Windows: the system's frame, chosen before the window exists (issue #805).
    let own_frame = if keep_own_frame(own_frame, cfg!(windows), planned_backends(&options)) {
        own_frame
    } else {
        if own_frame {
            applog::info(
                "OpenGL may draw the window on Windows: it opens with the system's title bar so clicks land where the controls are drawn (issue #805)",
            );
            options.viewport = options.viewport.clone().with_decorations(true);
        }
        false
    };
    applog::info(&format!("session open ({} tree nodes); starting the window", session.tree().len()));
    let open = open_arg(&args);
    let expand = args.iter().any(|a| a == "--expand-all");
    let control_port: Option<u16> =
        flag_value(&args, "--control").or_else(|| std::env::var("NOTECRAFT_CONTROL_PORT").ok()).and_then(|p| p.parse().ok());
    let key_dir = Settings::default_location().path().parent().map(std::path::Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    // The clipboard is opened once, here. If it cannot be, the app still runs without it, and the
    // window says so.
    let clipboard: Box<dyn notecraft_ui_egui::clipboard::Board> = match notecraft_ui_egui::clipboard::open() {
        Ok(board) => board,
        Err(e) => {
            let message = format!("The clipboard could not be opened, so copy and paste do not work this session: {e}");
            eprintln!("{message}");
            startup_alerts.push(("clipboard-open", message));
            Box::new(notecraft_ui_egui::clipboard::Unavailable)
        }
    };
    let result = eframe::run_native(
        "NoteCraft",
        options,
        Box::new(move |cc| {
            let setup_payload = payload.clone();
            let mut app = NoteCraftApp::new(session)
                .with_welcome_notebook_setup(move |notebooks_root, format, expected_manifest| match expected_manifest {
                    Some(expected) => notecraft_setup::install_edition_if_unchanged(&setup_payload, notebooks_root, format, expected)
                        .map_err(|error| error.to_string()),
                    None => notecraft_setup::install_edition(&setup_payload, notebooks_root, format).map(Some).map_err(|error| error.to_string()),
                })
                .with_clipboard(clipboard);
            // A newer bundled Welcome notebook replaces the installed copy when it is
            // untouched, or asks once when it was changed. First-use setup is untouched:
            // the wizard asks about the notebook itself.
            app.check_welcome_notebook_update(env!("CARGO_PKG_VERSION"));
            for (key, message) in startup_alerts.drain(..) {
                app.alert(key, "NoteCraft", &message);
            }
            let input_language_watcher = cc.window_handle().ok().and_then(|window| match window.as_raw() {
                RawWindowHandle::Win32(handle) => {
                    let ctx = cc.egui_ctx.clone();
                    notecraft_ui_egui::input_language::watch_changes(handle.hwnd.get(), move || ctx.request_repaint())
                }
                _ => None,
            });
            // Ink is drawn by the graphics card when the window is (the usual case).
            if let Some(render_state) = cc.wgpu_render_state.as_ref() {
                notecraft_ui_egui::inkgpu::install(render_state, &cc.egui_ctx);
            }
            // With no frame of the system's own, the band across the top is the title bar.
            app.set_frameless(own_frame);
            if let Some(port) = control_port {
                match notecraft_ui_egui::control::start(port, &key_dir, cc.egui_ctx.clone()) {
                    Ok((server, rx)) => {
                        println!("NoteCraft control channel on 127.0.0.1:{}; key in {}", server.port, server.key_file.display());
                        app = app.with_control(server, rx);
                    }
                    Err(e) => eprintln!("NoteCraft: the control channel is off: {e}"),
                }
            }
            // `--new-version` shows a newer version; `--new-version 0.0.14` names it. Nothing is downloaded.
            if let Some(i) = args.iter().position(|a| a == "--new-version") {
                let named = args.get(i + 1).filter(|v| v.starts_with(|c: char| c.is_ascii_digit()));
                app.skip_first_use_wizard();
                app.simulate_new_version(named.map_or(notecraft_ui_egui::app::SIMULATED_NEW_VERSION, String::as_str));
            }
            // `--set-version 0.0.8` runs the real check as an installed copy of that version, for this
            // run only. Nothing is saved, so the next start is the real version again.
            if let Some(folder) = args.iter().position(|a| a == "--update-from").and_then(|i| args.get(i + 1)) {
                {
                    let running = args
                        .iter()
                        .position(|a| a == "--set-version")
                        .and_then(|j| args.get(j + 1))
                        .cloned()
                        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
                    app.skip_first_use_wizard();
                    app.start_local_update_check(&running, std::path::Path::new(folder));
                }
            }
            // A local update folder replaces the GitHub check, so --set-version does not start its own.
            // An installed copy checks GitHub at every start, as the update card promises. A
            // development run checks only when --set-version asks for it.
            // Only an installed copy checks by itself. A build tree (including a release build run
            // with cargo) is not installed, so the updater's own test decides it.
            let installed_start = craft_update::self_update::current(&notecraft_ui_egui::update_prompt::NOTECRAFT).is_some()
                && app.update_check_at_start()
                && app.first_use_done()
                && !args.iter().any(|a| a == "--update-from" || a == "--set-version" || a == "--new-version");
            if installed_start {
                app.start_update_check(env!("CARGO_PKG_VERSION"));
            }
            if let Some(running) = args
                .iter()
                .position(|a| a == "--set-version")
                .filter(|_| !args.iter().any(|a| a == "--update-from"))
                .and_then(|i| args.get(i + 1))
                .filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))
            {
                app.skip_first_use_wizard();
                app.start_update_check(running);
            }
            if expand {
                app.expand_all();
            }
            if let Some(p) = open.as_ref() {
                app.open_path(p);
            }
            applog::info("window ready");
            Ok(Box::new(Shell { windows: notecraft_ui_egui::windows::Host::new(app), _input_language_watcher: input_language_watcher }))
        }),
    );
    match &result {
        Ok(()) => applog::info("exit: the window was closed"),
        Err(e) => applog::line("ERROR", &format!("exit: the window failed: {e}")),
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_paths_hide_the_home_folder_and_the_start_line_hides_arguments() {
        let home = Path::new("/home/someone");
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(home_relative(Path::new("/home/someone/Documents/NoteCraft"), Some(home)), format!("~{sep}Documents{sep}NoteCraft"));
        assert_eq!(home_relative(home, Some(home)), "~");
        assert_eq!(home_relative(Path::new("/srv/notebooks"), Some(home)), "/srv/notebooks");
        assert_eq!(home_relative(Path::new("/home/someone-else/Notes"), Some(home)), "/home/someone-else/Notes");
        assert_eq!(home_relative(Path::new("/home/someone/Notes"), None), "/home/someone/Notes");

        let line = start_line(
            "0.0.41",
            Some(Path::new("/home/someone/bin/notecraft")),
            1,
            Path::new("/home/someone/.config/notecraft/settings.toml"),
            Some(home),
        );
        assert_eq!(line, format!("start: NoteCraft 0.0.41 exe=notecraft args=1 settings=~{sep}.config{sep}notecraft{sep}settings.toml"));
        assert!(!line.contains("someone"), "{line}");
    }

    /// Issue #805: only OpenGL on Windows gives up the window's own title bar, and only when the
    /// window was going to draw one.
    #[test]
    fn opengl_on_windows_takes_the_systems_title_bar() {
        use eframe::wgpu::Backends;
        assert!(!keep_own_frame(true, true, Some(Backends::GL)), "OpenGL on Windows: the system's frame");
        assert!(!keep_own_frame(true, true, Some(Backends::DX12 | Backends::GL)), "WARP and OpenGL: OpenGL is drawn with");
        assert!(keep_own_frame(true, true, Some(Backends::DX12)), "DirectX 12 alone keeps the window's own");
        assert!(keep_own_frame(true, true, None), "a graphics instance given from outside: as the setting says");
        assert!(keep_own_frame(true, false, Some(Backends::GL)), "OpenGL elsewhere keeps it");
        assert!(!keep_own_frame(false, true, Some(Backends::DX12)), "the system's frame chosen stays chosen");
    }

    #[test]
    fn the_window_is_cleared_to_an_opaque_colour() {
        for visuals in [egui::Visuals::dark(), egui::Visuals::light()] {
            let [_, _, _, alpha] = opaque_clear(&visuals);
            assert_eq!(alpha, 1.0, "issue #822: nothing behind the window shows through");
        }
    }

    /// Issue #1039: a driver with fewer inter-stage values or smaller textures than egui asks for,
    /// like the Raspberry Pi 5's, gets a device within its limits; a bigger one keeps egui's.
    #[test]
    fn device_limits_fit_what_the_adapter_has() {
        use eframe::wgpu::Limits;
        let egui = Limits { max_texture_dimension_2d: 8192, ..Limits::default() };
        let pi = Limits { max_inter_stage_shader_variables: 15, max_texture_dimension_2d: 4096, ..Limits::default() };
        let fitted = fit_limits(egui.clone(), &pi);
        assert_eq!(fitted.max_inter_stage_shader_variables, 15);
        assert_eq!(fitted.max_texture_dimension_2d, 4096);
        assert!(fitted.check_limits(&pi), "every limit is within the adapter's");
        let big = Limits { max_texture_dimension_2d: 16384, ..Limits::default() };
        assert_eq!(fit_limits(egui.clone(), &big).max_texture_dimension_2d, 8192, "never more than asked");
    }

    /// Issue #1034: when Documents is blocked, the note names the folder wanted, the error, and
    /// the folder used instead, and on Windows says where Controlled folder access is allowed.
    #[test]
    fn the_fallback_notice_says_what_failed_and_where_notebooks_went() {
        let wanted = Path::new("C:/Users/ada/Documents/NoteCraft");
        let used = Path::new("C:/Users/ada/AppData/Local/NoteCraft/Notebooks");
        let note = fallback_notice(wanted, used, "os error 2", None);
        let unsaved = fallback_notice(wanted, used, "os error 2", Some("settings read-only"));
        assert!(unsaved.contains("settings read-only") && unsaved.contains("select it again after restarting"), "{unsaved}");
        assert!(note.contains("Documents/NoteCraft") && note.contains("os error 2") && note.contains("Local/NoteCraft/Notebooks"), "{note}");
        assert_eq!(note.contains("Controlled folder access"), cfg!(windows));
        assert_eq!(fallback_notebooks_dir().is_some(), cfg!(windows) && std::env::var_os("LOCALAPPDATA").is_some());
    }

    /// Issue #949: vertical sync stays on unless the option or the override turns it off, and the
    /// override is never an exact mode a driver could lack.
    #[test]
    fn vsync_is_on_unless_low_latency_drawing_turns_it_off() {
        use eframe::wgpu::PresentMode;
        assert_eq!(present_mode(None, None), PresentMode::AutoVsync);
        assert_eq!(present_mode(Some("false"), None), PresentMode::AutoVsync);
        assert_eq!(present_mode(Some("true"), None), PresentMode::AutoNoVsync);
        assert_eq!(present_mode(Some("true"), Some("vsync")), PresentMode::AutoVsync, "the override wins");
        assert_eq!(present_mode(None, Some(" Immediate ")), PresentMode::AutoNoVsync, "never an exact mode");
        assert_eq!(present_mode(Some("true"), Some("nonsense")), PresentMode::AutoNoVsync, "a bad override is ignored");
    }

    /// The backends read for #805 are the ones the window is created with.
    #[cfg(windows)]
    #[test]
    fn the_planned_backends_are_the_windows_own() {
        let options = desktop_options(egui::ViewportBuilder::default());
        let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &options.wgpu_options.wgpu_setup else { panic!("a new instance") };
        assert_eq!(planned_backends(&options), Some(setup.instance_descriptor.backends));
    }

    #[cfg(windows)]
    #[test]
    fn windows_window_uses_safe_backends_or_the_explicit_override() {
        use eframe::{egui_wgpu::WgpuSetup, wgpu::Backends};

        let options = desktop_options(egui::ViewportBuilder::default());
        let WgpuSetup::CreateNew(setup) = options.wgpu_options.wgpu_setup else {
            panic!("the desktop window must configure its own graphics instance");
        };
        let backends = setup.instance_descriptor.backends;
        if let Some(explicit) = Backends::from_env() {
            assert_eq!(backends, explicit);
        } else {
            assert!(!backends.is_empty());
            assert!((Backends::DX12 | Backends::GL).contains(backends));
        }
    }

    #[test]
    fn the_default_window_frame_is_notecrafts() {
        let temp = notecraft_store::testing::TempDir::new("default-window-frame");
        let settings = Settings::at(temp.path().join("settings.toml"));
        assert!(use_own_window_frame(&settings));
    }

    #[test]
    fn a_saved_window_frame_is_used() {
        let temp = notecraft_store::testing::TempDir::new("saved-window-frame");
        let path = temp.path().join("settings.toml");
        let settings = Settings::at(&path);
        for (frame, own) in [("own", true), ("system", false)] {
            settings.set("window_frame", frame).expect("save the window frame preference");
            assert_eq!(use_own_window_frame(&Settings::at(&path)), own);
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_traffic_lights_share_the_apps_title_row() {
        let viewport = desktop_viewport(true);
        assert_eq!(viewport.decorations, Some(true));
        assert_eq!(viewport.fullsize_content_view, Some(true));
        assert_eq!(viewport.title_shown, Some(false));
        assert_eq!(viewport.titlebar_shown, Some(false));
        assert_eq!(viewport.titlebar_buttons_shown, Some(true));

        let system = desktop_viewport(false);
        assert_eq!(system.decorations, Some(true));
        assert_ne!(system.fullsize_content_view, Some(true));
        assert_ne!(system.title_shown, Some(false));
        assert_ne!(system.titlebar_shown, Some(false));
    }

    #[test]
    fn normal_startup_preserves_completed_setup_and_saved_preferences() {
        let temp = notecraft_store::testing::TempDir::new("welcome-upgrades");
        let path = temp.path().join("settings.toml");
        let settings = Settings::at(&path);
        settings.set("privacy_welcome_seen", "true").expect("finish setup");
        settings.set("first_use_install_marker", "previous install").expect("save legacy installer state");
        settings.set("welcome_notebook_update_prompt", "true").expect("save legacy update choice");
        settings.set("telemetry_level", "warning").expect("save logging choice");
        settings.set_default_format(notecraft_model::PageFormat::Cmgfm).expect("save format choice");
        settings.set("theme_mode", "dark").expect("save theme");

        let saved = std::fs::read(&path).expect("read settings");
        let reopened = Settings::at(&path);
        apply_first_use_flag(&[], &reopened).expect("start after upgrade");
        assert!(!reopened.first_use_pending(), "completed setup stays completed after an upgrade");
        assert_eq!(std::fs::read(&path).expect("read settings"), saved, "startup preserves preferences");
    }

    #[test]
    fn first_use_flag_reopens_setup_without_resetting_saved_preferences() {
        let temp = notecraft_store::testing::TempDir::new("welcome-rerun");
        let path = temp.path().join("settings.toml");
        let settings = Settings::at(&path);
        settings.set("privacy_welcome_seen", "true").expect("finish setup");
        settings.set("telemetry_level", "warning").expect("save logging choice");
        settings.set_default_format(notecraft_model::PageFormat::Cmgfm).expect("save format choice");
        settings.set("theme_mode", "dark").expect("save theme");

        apply_first_use_flag(&["--first-use".to_string()], &settings).expect("request first-use setup");

        let reopened = Settings::at(&path);
        assert!(reopened.first_use_pending(), "the wizard opens after an explicit request");
        assert_eq!(reopened.get("telemetry_level").as_deref(), Some("warning"));
        assert_eq!(reopened.default_format(), Some(notecraft_model::PageFormat::Cmgfm));
        assert_eq!(reopened.get("theme_mode").as_deref(), Some("dark"));
    }

    #[test]
    fn the_notebooks_flag_wins() {
        let args = vec!["--notebooks".to_string(), "somewhere".to_string()];
        assert_eq!(notebooks_dir(&args).0, PathBuf::from("somewhere"));
    }

    #[test]
    fn notebook_root_candidates_follow_cli_settings_local_default_precedence() {
        let configured = PathBuf::from("configured-notebooks");
        let local = PathBuf::from("my-notebooks");
        let fallback = PathBuf::from("Documents/NoteCraft");
        let args = Vec::new();

        assert_eq!(notebooks_dir_from(&args, Some(configured.clone()), Some(local.clone()), fallback.clone()), configured);
        assert_eq!(notebooks_dir_from(&args, None, Some(local.clone()), fallback.clone()), local);
        assert_eq!(notebooks_dir_from(&args, None, None, fallback.clone()), fallback);
        assert_eq!(notebooks_dir_from(&["--notebooks".into(), "cli-root".into()], None, None, PathBuf::from("default")), PathBuf::from("cli-root"));
    }

    #[test]
    fn startup_can_fall_back_only_from_an_implicit_notebooks_root() {
        let default = Path::new("Documents/NoteCraft");
        assert!(implicit_notebooks_root(&[], None, None, false));
        assert!(!implicit_notebooks_root(&["--notebooks".into(), default.to_string_lossy().into()], None, None, false));
        assert!(!implicit_notebooks_root(&[], Some(default), None, false));
        assert!(!implicit_notebooks_root(&[], None, Some(default), false));
        assert!(!implicit_notebooks_root(&[], None, None, true));
    }

    #[test]
    fn notebook_flag_without_a_value_uses_the_default_not_a_saved_root() {
        let args = vec!["--notebooks".to_string()];
        assert_eq!(
            notebooks_dir_from(&args, Some(PathBuf::from("saved")), Some(PathBuf::from("local")), PathBuf::from("default")),
            PathBuf::from("default")
        );
    }

    #[test]
    fn a_trailing_flag_without_a_value_falls_back_to_the_default() {
        let args = vec!["--notebooks".to_string()];
        assert_eq!(notebooks_dir(&args).0, notecraft_store::settings::default_notebooks_dir());
    }

    #[test]
    fn a_version_after_new_version_is_not_a_page_to_open() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(open_arg(&a(&["--new-version", "0.0.14"])), None);
        assert_eq!(open_arg(&a(&["--new-version", "0.0.14", "Notes/Work"])), Some("Notes/Work".to_string()));
        assert_eq!(open_arg(&a(&["--set-version", "0.0.8"])), None);
    }

    #[test]
    fn the_folder_after_update_from_is_not_a_page_to_open() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(open_arg(&a(&["--set-version", "0.0.8", "--update-from", "updates"])), None);
        assert_eq!(open_arg(&a(&["--update-from", "updates", "Notes/Work"])), Some("Notes/Work".to_string()));
    }

    #[test]
    fn a_temp_notebooks_root_is_not_persisted_as_the_production_default() {
        assert!(!should_remember_notebooks_root(&std::env::temp_dir()));
        assert!(should_remember_notebooks_root(std::path::Path::new("Documents/NoteCraft")));
    }

    #[test]
    #[cfg(not(target_os = "windows"))]
    fn a_windows_saved_path_is_not_used_on_linux() {
        let settings = Settings::at(std::env::temp_dir().join("notecraft-windows-saved-path.toml"));
        settings.set("last_notebooks_root", r"C:\Notes").expect("save Windows path");
        assert_eq!(notecraft_store::settings::configured_notebooks_dir(&settings), None);
    }

    #[test]
    fn the_path_to_open_is_the_flag_or_the_first_plain_word() {
        let a = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(open_arg(&a(&["--open", "nb/page"])).as_deref(), Some("nb/page"));
        assert_eq!(open_arg(&a(&["D:\\Notes\\Work"])).as_deref(), Some("D:\\Notes\\Work"));
        // A flag's value is not the path, and a switch is skipped.
        assert_eq!(open_arg(&a(&["--notebooks", "root", "--expand-all", "nb"])).as_deref(), Some("nb"));
        assert_eq!(open_arg(&a(&["--control", "0", "--notebooks", "root"])), None);
        assert_eq!(open_arg(&a(&[])), None);
    }

    #[test]
    fn the_icon_decodes() {
        let i = icon().expect("icon");
        assert_eq!((i.width, i.height), (256, 256));
        assert_eq!(i.rgba.len(), 256 * 256 * 4);
    }

    #[test]
    fn installed_demo_payload_wins_and_missing_install_uses_the_source_copy() {
        let t = notecraft_store::testing::TempDir::new("demo-payload");
        let installed = t.path().join("installed");
        let fallback = t.path().join("source");
        std::fs::create_dir_all(&installed).expect("create installed payload");
        std::fs::create_dir_all(&fallback).expect("create source payload");
        let missing = t.path().join("missing");

        assert_eq!(choose_demo_payload(&[installed.clone(), missing.clone()], &fallback), installed);
        assert_eq!(choose_demo_payload(std::slice::from_ref(&missing), &fallback), fallback);
        assert_eq!(choose_demo_payload(&[], &missing), missing);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn portable_linux_install_finds_the_payload_beside_the_executable() {
        let t = notecraft_store::testing::TempDir::new("demo-payload-portable");
        let root = t.path().join("Applications/notecraft");
        let executable = root.join("bin/notecraft");
        let payload = root.join("share/notecraft/demo/welcome-to-notecraft");
        std::fs::create_dir_all(executable.parent().expect("bin folder")).expect("create bin");
        std::fs::create_dir_all(&payload).expect("create portable payload");

        let candidates = linux_demo_payload_candidates(&executable, None);
        assert_eq!(candidates.first(), Some(&payload), "the portable copy comes before /usr/share");
        assert_eq!(choose_demo_payload(&candidates, &t.path().join("source")), payload);
        assert_eq!(demo_payload(&executable), Some(payload));
    }

    #[test]
    fn explicit_open_path_wins_over_an_earlier_positional_path() {
        let args = vec!["positional".to_string(), "--open".to_string(), "explicit".to_string()];
        assert_eq!(open_arg(&args).as_deref(), Some("explicit"));
    }

    #[test]
    fn a_missing_open_value_falls_back_to_the_positional_path() {
        let args = vec!["positional".to_string(), "--open".to_string()];
        assert_eq!(open_arg(&args).as_deref(), Some("positional"));
    }
}
