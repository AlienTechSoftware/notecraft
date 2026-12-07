//! Insert > Record Video (issue #261): the camera recorded to a file beside the page by a video
//! recorder the computer has.
//!
//! NoteCraft has no camera code of its own. It runs FFmpeg when it is installed, with the
//! system's camera and microphone (DirectShow on Windows, AVFoundation on macOS, Video4Linux and
//! PulseAudio on Linux), or a recording command the person chooses. Pause ends the part being
//! recorded and Resume starts the next; FFmpeg joins the parts into one file at Stop, and with
//! another recorder each part is kept and linked in order.

use crate::cmdline::{Command, FILE};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Stdio};
use std::time::{Duration, Instant};

/// The setting that holds a chosen recording command.
pub const SETTING: &str = "video_record_tool";
/// How long FFmpeg is given to close its file after being told to stop.
const CLOSE_WITHIN: Duration = Duration::from_secs(10);

/// The cameras and microphones DirectShow lists, as `ffmpeg -list_devices` prints them.
pub fn dshow_devices(listing: &str) -> (Vec<String>, Vec<String>) {
    let (mut video, mut audio) = (Vec::new(), Vec::new());
    for line in listing.lines() {
        let Some(start) = line.find('"') else { continue };
        let Some(len) = line[start + 1..].find('"') else { continue };
        let name = line[start + 1..start + 1 + len].to_string();
        let rest = &line[start + 2 + len..];
        if rest.contains("(video)") {
            video.push(name);
        } else if rest.contains("(audio)") {
            audio.push(name);
        }
    }
    (video, audio)
}

/// FFmpeg's command for this computer's first camera and its microphone, or why there is none.
pub fn system_command() -> Result<Command, String> {
    let ffmpeg = crate::cmdline::find("ffmpeg").ok_or_else(|| crate::tl_id!("ui.video_no_recorder").to_string())?;
    let program = ffmpeg.to_string_lossy().into_owned();
    if cfg!(target_os = "windows") {
        let mut list = std::process::Command::new(&ffmpeg);
        list.args(["-hide_banner", "-list_devices", "true", "-f", "dshow", "-i", "dummy"]).stdin(Stdio::null()).stdout(Stdio::null());
        hide_console(&mut list);
        let listing = list.output().map(|o| String::from_utf8_lossy(&o.stderr).into_owned()).unwrap_or_default();
        let (video, audio) = dshow_devices(&listing);
        let camera = video.first().ok_or_else(|| crate::tl_id!("ui.video_no_camera").to_string())?;
        let input = match audio.first() {
            Some(microphone) => format!("video={camera}:audio={microphone}"),
            None => format!("video={camera}"),
        };
        Ok(Command { program, args: vec!["-hide_banner".into(), "-f".into(), "dshow".into(), "-i".into(), input, FILE.into()] })
    } else if cfg!(target_os = "macos") {
        Ok(Command::new(&program, &["-hide_banner", "-f", "avfoundation", "-framerate", "30", "-i", "0:0", FILE]))
    } else {
        if !Path::new("/dev/video0").exists() {
            return Err(crate::tl_id!("ui.video_no_camera").to_string());
        }
        Ok(Command::new(&program, &["-hide_banner", "-f", "v4l2", "-i", "/dev/video0", "-f", "pulse", "-i", "default", FILE]))
    }
}

/// The recorder to use: the chosen command if there is one, else FFmpeg's.
pub fn command(chosen: Option<&str>) -> Result<Command, String> {
    match chosen.map(str::trim).filter(|c| !c.is_empty()) {
        Some(line) => match Command::parse(line) {
            Some(command) if command.writes_a_file() => Ok(command),
            Some(_) => Err(crate::tl_id!("ui.video_command_needs_file").to_string()),
            None => Err(crate::tl_id!("ui.video_bad_command").to_string()),
        },
        None => system_command(),
    }
}

#[cfg(windows)]
pub(crate) fn hide_console(command: &mut std::process::Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
pub(crate) fn hide_console(_command: &mut std::process::Command) {}

/// One part of a video being recorded.
pub struct Part {
    child: Child,
    stdin: Option<ChildStdin>,
    pub file: PathBuf,
    ffmpeg: bool,
    log: PathBuf,
}

impl Part {
    /// Starts `command` recording into `file`.
    pub fn start(command: &Command, file: &Path) -> Result<Part, String> {
        let log = std::env::temp_dir().join(format!(
            "notecraft-video-{}-{}.log",
            std::process::id(),
            file.file_stem().unwrap_or_default().to_string_lossy()
        ));
        let errors = std::fs::File::create(&log).map_err(|e| e.to_string())?;
        let mut process = std::process::Command::new(&command.program);
        process.args(command.args_for(&file.to_string_lossy())).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(errors);
        hide_console(&mut process);
        let mut child = process
            .spawn()
            .map_err(|e| crate::i18n::format_message_id("ui.video_cannot_run", &[("program", &command.program), ("error", &e.to_string())]))?;
        let stdin = child.stdin.take();
        Ok(Part { child, stdin, file: file.to_path_buf(), ffmpeg: command.is_ffmpeg(), log })
    }

    /// Why the recorder ended by itself, once it has: the last thing it said.
    pub fn ended(&mut self) -> Option<String> {
        match self.child.try_wait() {
            Ok(Some(_)) => {
                let said = std::fs::read_to_string(&self.log).unwrap_or_default();
                let last = said.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().to_string();
                Some(if last.is_empty() { crate::tl_id!("ui.video_recorder_stopped").to_string() } else { last })
            }
            Ok(None) => None,
            Err(e) => Some(e.to_string()),
        }
    }

    /// Tells the recorder to stop and waits for it to close its file. FFmpeg is asked, and only
    /// stopped by force if it does not close within ten seconds; another recorder is stopped.
    pub fn stop(mut self) -> PathBuf {
        if self.ffmpeg
            && let Some(mut stdin) = self.stdin.take()
        {
            let _ = stdin.write_all(b"q");
            let _ = stdin.flush();
            drop(stdin);
            let asked = Instant::now();
            while asked.elapsed() < CLOSE_WITHIN {
                if matches!(self.child.try_wait(), Ok(Some(_))) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.log);
        self.file.clone()
    }
}

/// Joins the parts of a recording into `into` with FFmpeg, without encoding them again.
pub fn join(ffmpeg: &str, parts: &[PathBuf], into: &Path) -> Result<(), String> {
    let list = into.with_extension("parts.txt");
    let lines: String = parts.iter().map(|p| format!("file '{}'\n", p.to_string_lossy().replace('\'', "'\\''"))).collect();
    std::fs::write(&list, lines).map_err(|e| e.to_string())?;
    let mut process = std::process::Command::new(ffmpeg);
    process
        .args(["-hide_banner", "-loglevel", "error", "-f", "concat", "-safe", "0", "-i"])
        .arg(&list)
        .args(["-c", "copy"])
        .arg(into)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    hide_console(&mut process);
    let status = process.status();
    let _ = std::fs::remove_file(&list);
    match status {
        Ok(status) if status.success() && into.is_file() => Ok(()),
        Ok(_) => Err(crate::tl_id!("ui.video_join_failed").to_string()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::{command, dshow_devices};

    #[test]
    fn directshow_cameras_and_microphones_are_read_from_ffmpegs_listing() {
        let listing = "[dshow @ 0000] \"Integrated Camera\" (video)\n[dshow @ 0000]   Alternative name \"@device_pnp_x\"\n[dshow @ 0000] \"Microphone Array (Realtek(R) Audio)\" (audio)\n[dshow @ 0000] \"OBS Virtual Camera\" (none)\n";
        let (video, audio) = dshow_devices(listing);
        assert_eq!(video, vec!["Integrated Camera"]);
        assert_eq!(audio, vec!["Microphone Array (Realtek(R) Audio)"]);
    }

    #[test]
    fn a_chosen_command_must_say_where_the_video_goes() {
        assert!(command(Some("recorder --out {file}")).is_ok());
        assert!(command(Some("recorder --out video.mkv")).is_err(), "no {{file}}: NoteCraft would not know the file");
        assert!(command(Some("\"recorder {file}")).is_err());
    }
}
