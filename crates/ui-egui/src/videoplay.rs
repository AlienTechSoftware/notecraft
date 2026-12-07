//! Playing a video inside NoteCraft (issue #548): a video beside the page, or one on the web
//! that a link points straight at, plays in a player over the page.
//!
//! Nothing is loaded until Play is pressed: opening a page, or the player, reaches no site and
//! reads no video. NoteCraft has no video decoder of its own. It runs FFmpeg, the recorder Record
//! Video uses, which turns the video into pictures at the pace they are meant to be seen, and
//! FFplay, which comes with it, for the sound, with no window of its own. Pause stops both;
//! Play and a move along the bar start them again from that moment. Where FFmpeg is not
//! installed, the player says so and the video opens outside NoteCraft as before.
//!
//! Sites that show a video in a web page of their own (YouTube, Vimeo) are not played here: their
//! links open in the browser (see [`crate::onlinevideo`]).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Instant;

/// The file kinds played here.
pub const EXTENSIONS: [&str; 8] = ["mp4", "m4v", "webm", "mkv", "mov", "avi", "ogv", "mpg"];
/// The widest picture decoded: enough for a player over the page, and light to draw.
const MOST_WIDTH: u32 = 640;
/// Pictures a second.
const RATE: f64 = 25.0;

fn has_video_extension(path: &str) -> bool {
    path.rsplit_once('.').is_some_and(|(_, ext)| EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(ext)))
}

/// Whether a file is a video this player plays.
pub fn is_video_file(path: &Path) -> bool {
    has_video_extension(&path.to_string_lossy())
}

/// Whether a web address is a video file itself, `https`, which the player can read; a site's
/// watch page is not.
pub fn is_video_address(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let path = rest.split(['?', '#']).next().unwrap_or("");
    path.contains('/') && has_video_extension(path)
}

/// What FFmpeg says about a video before it plays.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Probe {
    pub width: u32,
    pub height: u32,
    pub seconds: Option<f64>,
    pub sound: bool,
}

/// Reads FFmpeg's description of its input (`ffmpeg -i file`, on its error output).
pub fn read_probe(said: &str) -> Option<Probe> {
    let mut probe = Probe::default();
    for line in said.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Duration:") {
            let clock = rest.trim().split(',').next().unwrap_or("").trim();
            let parts: Vec<f64> = clock.split(':').filter_map(|p| p.parse().ok()).collect();
            if let [h, m, s] = parts[..] {
                probe.seconds = Some(h * 3600.0 + m * 60.0 + s);
            }
        }
        if line.starts_with("Stream") && line.contains("Video:") && probe.width == 0 {
            let size = line.split([' ', ',']).find_map(|word| {
                let (w, h) = word.split_once('x')?;
                Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
            });
            if let Some((w, h)) = size.filter(|(w, h)| *w > 0 && *h > 0) {
                probe.width = w;
                probe.height = h;
            }
        }
        if line.starts_with("Stream") && line.contains("Audio:") {
            probe.sound = true;
        }
    }
    (probe.width > 0).then_some(probe)
}

/// The size the pictures are decoded at: no wider than [`MOST_WIDTH`], even numbers both ways.
pub fn shown_size(probe: &Probe) -> (u32, u32) {
    let width = probe.width.clamp(2, MOST_WIDTH) & !1;
    let height = ((u64::from(width) * u64::from(probe.height) / u64::from(probe.width.max(1))) as u32).max(2) & !1;
    (width, height)
}

/// `m:ss`, or `h:mm:ss` past an hour.
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

#[cfg(windows)]
fn quiet(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn quiet(_command: &mut Command) {}

/// One picture of the video.
pub struct Frame {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

/// A video in the player.
pub struct Video {
    /// The file or address played.
    pub source: String,
    probe: Option<Probe>,
    /// The pictures on their way, while playing.
    frames: Option<Receiver<Frame>>,
    pictures: Option<Child>,
    sound: Option<Child>,
    /// Where playback was when it last started, and when that was.
    from: f64,
    started: Option<Instant>,
    /// The newest picture, taken by the window to draw.
    latest: Option<Frame>,
    /// The sound is not heard: FFplay was not found.
    pub silent: bool,
    pub ended: bool,
}

impl Video {
    /// A video in the player, not loaded.
    pub fn new(source: String) -> Video {
        Video { source, probe: None, frames: None, pictures: None, sound: None, from: 0.0, started: None, latest: None, silent: false, ended: false }
    }

    /// A video whose pictures come from `frames` rather than FFmpeg: for tests.
    pub fn from_frames(source: String, probe: Probe, frames: Receiver<Frame>) -> Video {
        let mut video = Video::new(source);
        video.probe = Some(probe);
        video.frames = Some(frames);
        video.started = Some(Instant::now());
        video.silent = true;
        video
    }

    pub fn loaded(&self) -> bool {
        self.probe.is_some()
    }

    pub fn playing(&self) -> bool {
        self.started.is_some()
    }

    pub fn seconds(&self) -> Option<f64> {
        self.probe.and_then(|p| p.seconds)
    }

    /// Where playback is, in seconds.
    pub fn position(&self) -> f64 {
        let at = self.from + self.started.map_or(0.0, |s| s.elapsed().as_secs_f64());
        self.seconds().map_or(at, |end| at.min(end))
    }

    /// Plays from where it was: loads the video the first time. Runs FFmpeg, so call it on a
    /// press of Play.
    pub fn play(&mut self) -> Result<(), String> {
        if self.playing() {
            return Ok(());
        }
        let ffmpeg = crate::cmdline::find("ffmpeg").ok_or_else(|| crate::tl_id!("ui.video_player_needs_ffmpeg").to_string())?;
        if self.probe.is_none() {
            let mut look = Command::new(&ffmpeg);
            look.args(["-hide_banner", "-i", &self.source]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
            quiet(&mut look);
            let said = look.output().map(|o| String::from_utf8_lossy(&o.stderr).into_owned()).map_err(|e| e.to_string())?;
            let probe = read_probe(&said).ok_or_else(|| crate::tl_id!("ui.video_player_unreadable").to_string())?;
            self.probe = Some(probe);
        }
        let probe = self.probe.unwrap_or_default();
        if self.ended {
            self.from = 0.0;
            self.ended = false;
        }
        let (width, height) = shown_size(&probe);
        let at = format!("{:.3}", self.from);
        let mut pictures = Command::new(&ffmpeg);
        pictures
            .args(["-hide_banner", "-loglevel", "error", "-re", "-ss", &at, "-i", &self.source, "-an"])
            .args(["-vf", &format!("scale={width}:{height}"), "-r", &RATE.to_string(), "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        quiet(&mut pictures);
        let mut child = pictures.spawn().map_err(|e| e.to_string())?;
        let Some(mut out) = child.stdout.take() else { return Err(crate::tl_id!("ui.video_player_unreadable").to_string()) };
        let (send, frames) = mpsc::sync_channel(3);
        let size = [width as usize, height as usize];
        std::thread::spawn(move || {
            let mut rgba = vec![0u8; size[0] * size[1] * 4];
            while out.read_exact(&mut rgba).is_ok() {
                if send.send(Frame { size, rgba: rgba.clone() }).is_err() {
                    break;
                }
            }
        });
        self.pictures = Some(child);
        self.frames = Some(frames);
        self.silent = !probe.sound;
        if probe.sound {
            let ffplay = crate::cmdline::find("ffplay");
            self.silent = ffplay.is_none();
            if let Some(ffplay) = ffplay {
                let mut sound = Command::new(ffplay);
                sound
                    .args(["-hide_banner", "-loglevel", "error", "-nodisp", "-autoexit", "-vn", "-ss", &at, "-i", &self.source])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                quiet(&mut sound);
                self.sound = sound.spawn().ok();
            }
        }
        self.started = Some(Instant::now());
        Ok(())
    }

    /// Stops where it is, keeping the place.
    pub fn pause(&mut self) {
        self.from = self.position();
        self.started = None;
        self.stop_processes();
    }

    /// Goes to `seconds`, playing on if it was playing.
    pub fn seek(&mut self, seconds: f64) -> Result<(), String> {
        let playing = self.playing();
        self.pause();
        self.from = seconds.max(0.0);
        self.ended = false;
        if playing { self.play() } else { Ok(()) }
    }

    fn stop_processes(&mut self) {
        self.frames = None;
        for child in [self.pictures.take(), self.sound.take()].into_iter().flatten() {
            let mut child = child;
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    /// The newest picture that has come, if one came since the last call; notes the end.
    pub fn take_frame(&mut self) -> Option<&Frame> {
        let mut newest = None;
        if let Some(frames) = self.frames.as_ref() {
            loop {
                match frames.try_recv() {
                    Ok(frame) => newest = Some(frame),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        if newest.is_none() {
                            self.ended = true;
                        }
                        break;
                    }
                }
            }
        }
        if self.ended && newest.is_none() && self.playing() {
            self.started = None;
            self.from = self.seconds().unwrap_or(self.from);
            self.stop_processes();
        }
        self.latest = newest;
        self.latest.as_ref()
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        self.stop_processes();
    }
}

/// Where the source of a video file beside a page is, for FFmpeg.
pub fn file_source(path: &Path) -> String {
    PathBuf::from(path).to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn video_files_and_addresses_straight_to_one_are_played() {
        assert!(is_video_file(Path::new("assets/Clip.MP4")));
        assert!(is_video_file(Path::new("talk.webm")));
        assert!(!is_video_file(Path::new("notes.wav")));
        assert!(is_video_address("https://media.example.org/talks/one.mp4?t=3"));
        assert!(!is_video_address("http://media.example.org/one.mp4"), "only https");
        assert!(!is_video_address("https://www.youtube.com/watch?v=abc"), "a watch page is not a video file");
        assert!(!is_video_address("https://example.mp4"), "a site's name is not a file");
    }

    #[test]
    fn ffmpeg_s_description_gives_the_size_length_and_sound() {
        let said = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'clip.mp4':\n  Duration: 00:01:02.50, start: 0.000000, bitrate: 1205 kb/s\n  \
                    Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(progressive), 1920x1080 [SAR 1:1 DAR 16:9], 1070 kb/s, 30 fps\n  \
                    Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 48000 Hz, stereo, fltp, 128 kb/s\n";
        let probe = read_probe(said).expect("a video");
        assert_eq!((probe.width, probe.height, probe.sound), (1920, 1080, true));
        assert!((probe.seconds.unwrap_or_default() - 62.5).abs() < 1e-6);
        assert_eq!(shown_size(&probe), (640, 360));
        assert_eq!(read_probe("Stream #0:0: Audio: mp3, 44100 Hz"), None, "no pictures, no video");
        assert_eq!(shown_size(&Probe { width: 321, height: 241, seconds: None, sound: false }), (320, 240));
    }

    #[test]
    fn the_clock_reads_minutes_and_hours() {
        assert_eq!(clock(62.5), "1:02");
        assert_eq!(clock(3725.0), "1:02:05");
    }

    #[test]
    fn pictures_that_come_are_shown_and_the_end_stops_it() {
        let (send, frames) = mpsc::sync_channel(4);
        let mut video = Video::from_frames("clip.mp4".into(), Probe { width: 2, height: 2, seconds: Some(1.0), sound: false }, frames);
        send.send(Frame { size: [2, 2], rgba: vec![1; 16] }).expect("send");
        send.send(Frame { size: [2, 2], rgba: vec![2; 16] }).expect("send");
        assert_eq!(video.take_frame().map(|f| f.rgba[0]), Some(2), "the newest picture is shown");
        assert!(video.take_frame().is_none(), "nothing new");
        drop(send);
        let _ = video.take_frame();
        assert!(video.ended && !video.playing(), "the end stops it");
    }
}
