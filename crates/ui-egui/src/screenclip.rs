//! Insert > Screen Clipping (issue #172): the person picks an area of the screen and the picture
//! goes in the page at the caret.
//!
//! NoteCraft does not draw its own selection over the screen. It runs the capture tool the
//! computer already has, which asks the system for permission where the system wants it:
//!
//! - Windows: the system's screen clipper (`ms-screenclip:`), which puts the picture on the
//!   clipboard. NoteCraft waits for a new picture there.
//! - macOS: `screencapture -i`, which saves the area to a file.
//! - Linux: the first of GNOME Screenshot, Spectacle, grim with slurp, Flameshot, the Xfce
//!   screenshooter, maim or scrot that is installed.
//!
//! A capture command can also be chosen (the `screen_clip_tool` setting, set from the Screen
//! Clipping menu). With `{file}` in it, NoteCraft reads the picture from that file once the
//! command ends; without, it waits for the command to put a picture on the clipboard.
//!
//! Nothing is clipped until the person picks an area. A tool that ends without a picture, Cancel,
//! and two minutes without a picture all leave the page as it was.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// The setting that holds a chosen capture command.
pub const SETTING: &str = "screen_clip_tool";
/// How long a capture may take before it is given up.
pub const TIMEOUT: Duration = Duration::from_secs(120);
/// Where a command is told to save its picture.
pub const FILE: &str = "{file}";
/// The largest picture taken, as the clipboard's paste allows.
const MOST_BYTES: u64 = 256 * 1024 * 1024;

/// A capture command: a program and its arguments, `{file}` standing for the picture's path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    pub program: String,
    pub args: Vec<String>,
}

impl Tool {
    fn new(program: &str, args: &[&str]) -> Tool {
        Tool { program: program.to_string(), args: args.iter().map(|a| a.to_string()).collect() }
    }

    /// Reads a command line: words split at spaces, with "double quotes" around a word that has
    /// spaces in it. Double a quote inside a quoted word to keep it literal; backslashes
    /// (including Windows paths) are ordinary characters. `None` for an empty line or an unclosed quote.
    pub fn parse(line: &str) -> Option<Tool> {
        let mut words = Vec::new();
        let mut word = String::new();
        let (mut quoted, mut started) = (false, false);
        let mut chars = line.trim().chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '"' if quoted && chars.peek() == Some(&'"') => {
                    chars.next();
                    word.push('"');
                }
                '"' => {
                    quoted = !quoted;
                    started = true;
                }
                c if c.is_whitespace() && !quoted => {
                    if started {
                        words.push(std::mem::take(&mut word));
                        started = false;
                    }
                }
                c => {
                    word.push(c);
                    started = true;
                }
            }
        }
        if quoted {
            return None;
        }
        if started {
            words.push(word);
        }
        let mut words = words.into_iter();
        let program = words.next().filter(|p| !p.is_empty())?;
        Some(Tool { program, args: words.collect() })
    }

    /// Whether the command saves the picture to a file, rather than to the clipboard.
    pub fn saves_a_file(&self) -> bool {
        self.args.iter().any(|a| a.contains(FILE))
    }

    /// The command line, as [`Tool::parse`] reads it.
    pub fn line(&self) -> String {
        std::iter::once(&self.program)
            .chain(&self.args)
            .map(|w| {
                if w.is_empty() || w.contains('"') || w.contains(char::is_whitespace) { format!("\"{}\"", w.replace('"', "\"\"")) } else { w.clone() }
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// The tools tried on Linux, in order, and the programs each needs.
pub fn linux_tools() -> Vec<(Vec<&'static str>, Tool)> {
    vec![
        (vec!["gnome-screenshot"], Tool::new("gnome-screenshot", &["-a", "-f", FILE])),
        (vec!["spectacle"], Tool::new("spectacle", &["-r", "-b", "-n", "-o", FILE])),
        (vec!["grim", "slurp", "sh"], Tool::new("sh", &["-c", "grim -g \"$(slurp)\" \"$1\"", "sh", FILE])),
        (vec!["flameshot"], Tool::new("flameshot", &["gui", "-p", FILE])),
        (vec!["xfce4-screenshooter"], Tool::new("xfce4-screenshooter", &["-r", "-s", FILE])),
        (vec!["maim"], Tool::new("maim", &["-s", FILE])),
        (vec!["scrot"], Tool::new("scrot", &["-s", "-o", FILE])),
    ]
}

/// Whether `program` is on the search path.
fn installed(program: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else { return false };
    std::env::split_paths(&path).any(|dir| {
        let candidate = dir.join(program);
        executable(&candidate) || (cfg!(windows) && candidate.with_extension("exe").is_file())
    })
}

fn executable(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        rustix::fs::access(path, rustix::fs::Access::EXEC_OK).is_ok()
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn private_capture_dir(folder: &Path) -> std::io::Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("notecraft-clip-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    builder.tempdir_in(folder)
}

/// This computer's own capture tool, or `None` when it has none NoteCraft knows.
pub fn system_tool() -> Option<Tool> {
    if cfg!(target_os = "windows") {
        Some(Tool::new("explorer.exe", &["ms-screenclip:"]))
    } else if cfg!(target_os = "macos") {
        Some(Tool::new("/usr/sbin/screencapture", &["-i", "-x", FILE]))
    } else {
        linux_tools().into_iter().find(|(needs, _)| needs.iter().all(|p| installed(p))).map(|(_, tool)| tool)
    }
}

/// The tool to use: the chosen command if there is one, else the system's.
pub fn tool(chosen: Option<&str>) -> Result<Tool, String> {
    match chosen.map(str::trim).filter(|c| !c.is_empty()) {
        Some(line) => Tool::parse(line).ok_or_else(|| crate::tl_id!("ui.screen_clip_bad_command").to_string()),
        None => system_tool().ok_or_else(|| crate::tl_id!("ui.screen_clip_no_tool").to_string()),
    }
}

/// How a capture ended.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// The picture, as PNG, and its size.
    Picture { png: Vec<u8>, width: u32, height: u32 },
    /// The tool has ended and the picture is to come on the clipboard.
    OnTheClipboard,
    /// The tool ended without a picture: the person did not pick an area.
    Nothing,
    /// The tool could not be run, or its picture could not be read.
    Failed(String),
}

/// A capture tool running off the window's thread.
pub struct Capture {
    news: Receiver<Outcome>,
    cancel: Arc<AtomicBool>,
    pub started: Instant,
}

impl Capture {
    /// Runs `tool`, which saves its picture, if it saves one, in `folder`.
    pub fn start(tool: &Tool, folder: &Path) -> Capture {
        let (tell, news) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let folder = folder.to_path_buf();
        let tool = tool.clone();
        let spawned = std::thread::Builder::new().name("notecraft-screen-clip".into()).spawn(move || {
            let outcome = match private_capture_dir(&folder) {
                Ok(dir) => run(&tool, &dir.path().join("capture.png"), &stop),
                Err(error) => Outcome::Failed(error.to_string()),
            };
            let _ = tell.send(outcome);
        });
        if let Err(e) = spawned {
            let (tell, failed) = channel();
            let _ = tell.send(Outcome::Failed(e.to_string()));
            return Capture { news: failed, cancel, started: Instant::now() };
        }
        Capture { news, cancel, started: Instant::now() }
    }

    /// How the capture ended, once it has.
    pub fn poll(&self) -> Option<Outcome> {
        match self.news.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Outcome::Failed(crate::tl_id!("ui.screen_clip_stopped").to_string())),
        }
    }

    /// Stops the tool, if it is still running.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.cancel();
    }
}

fn run(tool: &Tool, file: &Path, stop: &AtomicBool) -> Outcome {
    let path = file.to_string_lossy();
    let args: Vec<String> = tool.args.iter().map(|a| a.replace(FILE, &path)).collect();
    let mut command = Command::new(&tool.program);
    command.args(&args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let failed = |error: &dyn std::fmt::Display| {
        Outcome::Failed(crate::i18n::format_message_id("ui.screen_clip_cannot_run", &[("program", &tool.program), ("error", &error.to_string())]))
    };
    let child = match command.spawn() {
        Ok(child) => child,
        Err(e) => return failed(&e),
    };
    let status = match wait(child, stop) {
        Ok(Some(status)) => status,
        Ok(None) => return Outcome::Nothing,
        Err(e) => return failed(&e),
    };
    // Explorer delegates to the system picker, whose result is a clipboard picture,
    // not the launcher status.
    let system_clipboard = cfg!(windows) && tool.program.eq_ignore_ascii_case("explorer.exe") && tool.args == ["ms-screenclip:"];
    if !status.success() && !system_clipboard {
        let program = Path::new(&tool.program).file_stem().and_then(|p| p.to_str());
        // Flameshot documents exit code 2 as an aborted screenshot.
        if matches!(program, Some("flameshot" | "flameshot-cli")) && status.code() == Some(2) {
            return Outcome::Nothing;
        }
        return failed(&status);
    }
    if !tool.saves_a_file() {
        return Outcome::OnTheClipboard;
    }
    read_picture(file)
}

/// Waits for the tool to end; `None` when stopped or timed out.
fn wait(mut child: Child, stop: &AtomicBool) -> std::io::Result<Option<ExitStatus>> {
    let started = Instant::now();
    loop {
        match child.try_wait()? {
            Some(status) => return Ok(Some(status)),
            None if stop.load(Ordering::Acquire) || started.elapsed() > TIMEOUT => {
                // Unix shell-based pickers can have a live selection helper. Only signal
                // the separate group made for this capture, not the app's own group.
                #[cfg(unix)]
                if let Ok(pid) = i32::try_from(child.id())
                    && let Some(pgid) = rustix::process::Pid::from_raw(pid)
                {
                    let _ = rustix::process::kill_process_group(pgid, rustix::process::Signal::KILL);
                }
                let _ = child.kill();
                let _ = child.wait();
                return Ok(None);
            }
            None => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// The picture a tool saved: as PNG, whatever kind of picture it wrote. No file, or an empty one,
/// is no picture.
pub fn read_picture(file: &Path) -> Outcome {
    let size = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
    if size == 0 {
        return Outcome::Nothing;
    }
    if size > MOST_BYTES {
        return Outcome::Failed(crate::tl_id!("ui.screen_clip_too_large").to_string());
    }
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(e) => return Outcome::Failed(e.to_string()),
    };
    let picture = match image::load_from_memory(&bytes) {
        Ok(picture) => picture,
        Err(e) => return Outcome::Failed(crate::i18n::format_message_id("ui.screen_clip_not_a_picture", &[("error", &e.to_string())])),
    };
    let (width, height) = (picture.width(), picture.height());
    if bytes.starts_with(b"\x89PNG") {
        return Outcome::Picture { png: bytes, width, height };
    }
    let mut png = Vec::new();
    match picture.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png) {
        Ok(()) => Outcome::Picture { png, width, height },
        Err(e) => Outcome::Failed(e.to_string()),
    }
}

/// A short fingerprint of a picture, to tell a new clipping from the one already on the clipboard.
pub fn fingerprint(png: &[u8]) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(png).into()
}

/// The folder a capture saves into: the system's temporary folder.
pub fn scratch_folder() -> PathBuf {
    std::env::temp_dir()
}

#[cfg(test)]
mod tests {
    use super::{Capture, FILE, Outcome, Tool, linux_tools, read_picture};
    use notecraft_store::testing::TempDir;

    #[cfg(unix)]
    #[test]
    fn capture_temp_directory_is_private_and_only_executables_are_found() {
        use std::os::unix::fs::PermissionsExt;
        let parent = TempDir::new("screen-clip-private");
        let capture = super::private_capture_dir(parent.path()).expect("private folder");
        assert_eq!(capture.path().metadata().expect("mode").permissions().mode() & 0o777, 0o700);
        let helper = parent.path().join("capture-tool");
        std::fs::write(&helper, "#!/bin/sh\n").expect("fixture");
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o600)).expect("mode");
        assert!(!super::executable(&helper));
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o700)).expect("mode");
        assert!(super::executable(&helper));
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let picture = image::RgbaImage::from_pixel(width, height, image::Rgba([10, 120, 200, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(picture).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).expect("png");
        png
    }

    /// A real program that does what a capture tool does once an area is picked: saves a picture.
    fn copying(source: &std::path::Path) -> Tool {
        if cfg!(windows) {
            Tool { program: "cmd".into(), args: vec!["/c".into(), "copy".into(), "/y".into(), source.display().to_string(), FILE.into()] }
        } else {
            Tool { program: "cp".into(), args: vec![source.display().to_string(), FILE.into()] }
        }
    }

    fn finish(capture: &Capture) -> Outcome {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            if let Some(outcome) = capture.poll() {
                return outcome;
            }
            assert!(std::time::Instant::now() < end, "the capture never ended");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn a_command_line_is_read_with_quotes_and_written_back() {
        let tool = Tool::parse(r#"  "C:\Program Files\Clip\clip.exe" --area  {file} "#).expect("a command");
        assert_eq!(tool.program, r"C:\Program Files\Clip\clip.exe");
        assert_eq!(tool.args, vec!["--area", FILE]);
        assert!(tool.saves_a_file());
        assert_eq!(Tool::parse(&tool.line()), Some(tool));
        assert!(!Tool::parse("flameshot gui").expect("a command").saves_a_file(), "no {{file}}: the clipboard");
        assert_eq!(Tool::parse("   "), None);
        assert_eq!(Tool::parse("\"unclosed {file}"), None);
        assert_eq!(Tool::parse(r#"clip "" {file}"#).expect("an empty word").args, vec!["", FILE]);
    }

    #[test]
    fn every_linux_tool_saves_its_picture_where_it_is_told() {
        for (needs, tool) in linux_tools() {
            assert!(!needs.is_empty());
            assert!(tool.saves_a_file(), "{tool:?}");
            assert_eq!(Tool::parse(&tool.line()), Some(tool), "the displayed command preserves its arguments");
        }
    }

    #[test]
    fn a_saved_picture_is_read_and_one_of_another_kind_becomes_png() {
        let t = TempDir::new("screen-clip-read");
        let file = t.path().join("clip.png");
        assert_eq!(read_picture(&file), Outcome::Nothing, "no file is no picture");
        std::fs::write(&file, b"").expect("empty");
        assert_eq!(read_picture(&file), Outcome::Nothing, "an empty file is no picture");
        let picture = png(12, 7);
        std::fs::write(&file, &picture).expect("png");
        assert_eq!(read_picture(&file), Outcome::Picture { png: picture, width: 12, height: 7 });
        let jpeg = t.path().join("clip.jpg");
        image::RgbImage::from_pixel(5, 4, image::Rgb([1, 2, 3])).save(&jpeg).expect("jpeg");
        match read_picture(&jpeg) {
            Outcome::Picture { png, width, height } => {
                assert!(png.starts_with(b"\x89PNG"));
                assert_eq!((width, height), (5, 4));
            }
            other => panic!("{other:?}"),
        }
        std::fs::write(&file, b"not a picture").expect("text");
        assert!(matches!(read_picture(&file), Outcome::Failed(_)));
    }

    #[test]
    fn a_real_command_that_saves_a_picture_is_a_clipping_and_its_file_is_removed() {
        let t = TempDir::new("screen-clip-run");
        let source = t.path().join("area.png");
        let picture = png(20, 10);
        std::fs::write(&source, &picture).expect("source");
        let scratch = t.path().join("scratch");
        std::fs::create_dir_all(&scratch).expect("scratch");
        let capture = Capture::start(&copying(&source), &scratch);
        assert_eq!(finish(&capture), Outcome::Picture { png: picture, width: 20, height: 10 });
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert_eq!(std::fs::read_dir(&scratch).expect("scratch").count(), 0, "the tool's file does not stay behind");
    }

    #[cfg(unix)]
    #[test]
    fn cancellation_stops_a_capture_helpers_own_child() {
        let t = TempDir::new("screen-clip-process-group");
        let ready = t.path().join("ready");
        let marker = t.path().join("should-not-run");
        let script = r#"sh -c 'touch "$1"; sleep 1; touch "$2"' child "$1" "$2" & wait"#;
        let tool = Tool::new("sh", &["-c", script, "parent", ready.to_str().expect("path"), marker.to_str().expect("path")]);
        let capture = Capture::start(&tool, t.path());
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !ready.exists() && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(ready.exists(), "the helper subprocess started");
        capture.cancel();
        assert_eq!(finish(&capture), Outcome::Nothing);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        assert!(!marker.exists(), "the subprocess was stopped along with the shell");
    }

    #[test]
    fn a_nonzero_command_exit_does_not_start_the_clipboard_wait() {
        let t = TempDir::new("screen-clip-exit-status");
        let broken = if cfg!(windows) { Tool::new("cmd", &["/c", "exit 17"]) } else { Tool::new("sh", &["-c", "exit 17"]) };
        match finish(&Capture::start(&broken, t.path())) {
            Outcome::Failed(reason) => assert!(reason.contains("17"), "{reason}"),
            outcome => panic!("expected a command failure, got {outcome:?}"),
        }
    }

    #[test]
    fn a_missing_program_fails_a_clipboard_tool_waits_and_cancel_stops_a_tool() {
        let t = TempDir::new("screen-clip-cases");
        let missing = Tool { program: t.path().join("no-such-clipper").display().to_string(), args: vec![FILE.into()] };
        assert!(matches!(finish(&Capture::start(&missing, t.path())), Outcome::Failed(_)));
        let clipboard = if cfg!(windows) { Tool::parse("cmd /c rem") } else { Tool::parse("true") }.expect("a command");
        assert_eq!(finish(&Capture::start(&clipboard, t.path())), Outcome::OnTheClipboard);
        let nothing = if cfg!(windows) { Tool::parse("cmd /c rem {file}") } else { Tool::parse("true {file}") }.expect("a command");
        assert_eq!(finish(&Capture::start(&nothing, t.path())), Outcome::Nothing, "ended without a picture");
        let picking = if cfg!(windows) { Tool::parse("ping -n 60 127.0.0.1") } else { Tool::parse("sleep 60") }.expect("a command");
        let capture = Capture::start(&picking, t.path());
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(capture.poll(), None, "still picking");
        let started = std::time::Instant::now();
        capture.cancel();
        assert_eq!(finish(&capture), Outcome::Nothing);
        assert!(started.elapsed() < std::time::Duration::from_secs(10), "Cancel stops the tool at once");
    }
}
