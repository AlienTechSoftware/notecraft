//! Playing a video inside NoteCraft (issue #548): a video beside the page, or one on the web
//! that a link points straight at, plays in a player over the page.
//!
//! Nothing is loaded until Play is pressed: opening a page, or the player, reaches no site and
//! reads no video. HTTPS files are downloaded with verified TLS to a temporary file.
//! NoteCraft has no video decoder of its own. It runs FFmpeg, the recorder Record
//! Video uses, which turns the video into pictures at the pace they are meant to be seen, and
//! FFplay, which comes with it, for the sound, with no window of its own. Pause stops both;
//! Play and a move along the bar start them again from that moment. Where FFmpeg is not
//! installed, the player says so and offers to open the video outside NoteCraft.
//!
//! Sites that show a video in a web page of their own (YouTube, Vimeo) are not played here: their
//! links open in the browser (see [`crate::onlinevideo`]).

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError};
use std::time::{Duration, Instant};

/// The file kinds played here.
pub const EXTENSIONS: [&str; 8] = ["mp4", "m4v", "webm", "mkv", "mov", "avi", "ogv", "mpg"];
/// Bound both dimensions of the decoded picture, including portrait and very tall videos.
const MOST_DIMENSION: u32 = 640;
/// The explicit output video timeline, in pictures per second.
const RATE: u32 = 25;
const PICTURE_PERIOD: Duration = Duration::from_millis(1000 / RATE as u64);
const MAX_WEB_VIDEO: u64 = 128 * 1024 * 1024;
const WEB_VIDEO_TIMEOUT: Duration = Duration::from_secs(60);
// Do not interpret a downloaded file as a playlist or a manifest that opens other inputs.
const WEB_VIDEO_FORMATS: &str = "mov,mp4,m4a,3gp,3g2,mj2,matroska,webm,avi,ogg,mpeg";
const PROBE_TIMEOUT: Duration = Duration::from_secs(15);
const PROBE_POLL: Duration = Duration::from_millis(20);
const DIAGNOSTIC_GRACE: Duration = Duration::from_millis(200);
const PICTURE_STALL: Duration = Duration::from_millis(320);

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
    let mut selected_video = false;
    for line in said.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Duration:") {
            let clock = rest.trim().split(',').next().unwrap_or("").trim();
            let parts: Vec<f64> = clock.split(':').filter_map(|p| p.parse().ok()).collect();
            if let [h, m, s] = parts[..] {
                probe.seconds = Some(h * 3600.0 + m * 60.0 + s);
            }
        }
        if line.starts_with("Stream") {
            selected_video = false;
        }
        if line.starts_with("Stream") && line.contains("Video:") && !line.contains("(attached pic)") && probe.width == 0 {
            let size = line.split([' ', ',']).find_map(|word| {
                let (w, h) = word.split_once('x')?;
                Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))
            });
            if let Some((w, h)) = size.filter(|(w, h)| *w > 0 && *h > 0) {
                selected_video = true;
                let aspect = line.split_once("[SAR ").and_then(|(_, rest)| {
                    let (n, d) = rest.split([' ', ']']).next()?.split_once(':')?;
                    let (n, d) = (n.parse::<u32>().ok()?, d.parse::<u32>().ok()?);
                    (n > 0 && d > 0).then_some(f64::from(n) / f64::from(d))
                });
                probe.width = aspect.map_or(w, |ratio| (f64::from(w) * ratio).round().clamp(1.0, f64::from(u32::MAX)) as u32);
                probe.height = h;
            }
        }
        if selected_video
            && let Some(rotation) = line.strip_prefix("displaymatrix: rotation of ")
            && let Some(angle) = rotation.split_whitespace().next().and_then(|degrees| degrees.parse::<f64>().ok())
            && (angle.rem_euclid(180.0) - 90.0).abs() < 0.1
        {
            // FFmpeg autorotates this input before the scale filter.
            std::mem::swap(&mut probe.width, &mut probe.height);
        }
        if line.starts_with("Stream") && line.contains("Audio:") {
            probe.sound = true;
        }
    }
    (probe.width > 0).then_some(probe)
}

/// The size the pictures are decoded at: bounded, even numbers in both dimensions.
pub fn shown_size(probe: &Probe) -> (u32, u32) {
    let longest = u64::from(probe.width.max(probe.height).max(1));
    let scale = u64::from(MOST_DIMENSION).min(longest);
    let fit = |n| ((u64::from(n) * scale / longest) as u32).max(2) & !1;
    (fit(probe.width), fit(probe.height))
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

/// Owns the running probe request. Dropping it (Pause, Close, or a different video)
/// cancels the process without waiting for the worker from the UI thread.
struct PendingProbe {
    cancel: Arc<AtomicBool>,
    result: Receiver<Result<PreparedVideo, String>>,
}

impl Drop for PendingProbe {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn wait_for_probe(mut child: Child, cancel: &AtomicBool, timeout: Duration) -> io::Result<Vec<u8>> {
    let Some(mut stderr) = child.stderr.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(io::Error::other("Missing FFmpeg diagnostic pipe"));
    };
    // Drain the pipe concurrently or a full pipe could keep FFmpeg from exiting. Keep
    // only the first 128 KiB, where stream descriptions live, but continue draining.
    let (send, output) = mpsc::channel();
    let read = std::thread::Builder::new().spawn(move || {
        let mut read = || -> io::Result<Vec<u8>> {
            let mut output = Vec::new();
            stderr.by_ref().take(128 * 1024).read_to_end(&mut output)?;
            io::copy(&mut stderr, &mut io::sink())?;
            Ok(output)
        };
        let _ = send.send(read());
    });
    if let Err(err) = read {
        let _ = child.kill();
        let _ = child.wait();
        return Err(err);
    }
    let start = Instant::now();
    let time_left = || {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::Error::from(io::ErrorKind::Interrupted));
        }
        let left = timeout.saturating_sub(start.elapsed());
        if left.is_zero() { Err(io::Error::from(io::ErrorKind::TimedOut)) } else { Ok(left.min(PROBE_POLL)) }
    };
    let finish = loop {
        let wait = match time_left() {
            Ok(wait) => wait,
            Err(err) => break Err(err),
        };
        match child.try_wait() {
            Ok(Some(_)) => break Ok(()), // FFmpeg -i without an output normally exits nonzero.
            Ok(None) => std::thread::sleep(wait),
            Err(err) => break Err(err),
        }
    };
    if finish.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    finish?;
    // A process launched through a wrapper can exit while a descendant still owns
    // stderr. Never let that pipe extend the probe beyond the same deadline.
    loop {
        match output.recv_timeout(time_left()?) {
            Ok(output) => return output,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(io::Error::other("FFmpeg diagnostic reader stopped")),
        }
    }
}

struct PreparedVideo {
    decoder: PathBuf,
    probe: Probe,
    download: Option<tempfile::NamedTempFile>,
}

/// Keep the response off the UI thread and enforce the size bound even for a
/// response with no Content-Length (or one that supplied an inaccurate length).
fn copy_web_video(mut reader: impl Read, mut output: impl Write, cancel: &AtomicBool, limit: u64) -> io::Result<()> {
    let mut buffer = [0; 32 * 1024];
    let mut bytes_left = limit;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::Error::from(io::ErrorKind::Interrupted));
        }
        let count = reader.read(&mut buffer)?;
        if count == 0 {
            return Ok(());
        }
        bytes_left = bytes_left.checked_sub(count as u64).ok_or_else(|| io::Error::other("Video download exceeds limit"))?;
        output.write_all(&buffer[..count])?;
    }
}

fn download_video(source: &str, cancel: &AtomicBool) -> io::Result<tempfile::NamedTempFile> {
    // FFmpeg TLS verification is backend/version dependent. Let the existing
    // verified client own the only network connection. Do not redirect to another
    // host after the Play prompt names the original one.
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(WEB_VIDEO_TIMEOUT))
        .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .build();
    let mut response = ureq::Agent::new_with_config(config).get(source).call().map_err(io::Error::other)?;
    if !response.status().is_success() || response.body().content_length().is_some_and(|length| length > MAX_WEB_VIDEO) {
        return Err(io::Error::other("Video download rejected"));
    }
    let mut file = tempfile::NamedTempFile::new()?;
    copy_web_video(response.body_mut().as_reader(), file.as_file_mut(), cancel, MAX_WEB_VIDEO)?;
    Ok(file)
}

fn media_input(command: &mut Command, source: &str, download: Option<&tempfile::NamedTempFile>) {
    command.args(["-protocol_whitelist", "file"]);
    if let Some(download) = download {
        command.args(["-format_whitelist", WEB_VIDEO_FORMATS, "-i"]).arg(download.path());
    } else {
        command.args(["-i", source]);
    }
}

fn start_probe(decoder: PathBuf, source: String) -> io::Result<PendingProbe> {
    let (send, result) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = Arc::clone(&cancel);
    std::thread::Builder::new().spawn(move || {
        let run = || {
            let interrupted = || io::Error::from(io::ErrorKind::Interrupted);
            if stop.load(Ordering::Relaxed) {
                return Err(interrupted());
            }
            let download = if is_video_address(&source) { Some(download_video(&source, &stop)?) } else { None };
            if stop.load(Ordering::Relaxed) {
                return Err(interrupted());
            }
            let mut look = Command::new(&decoder);
            look.arg("-hide_banner").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
            media_input(&mut look, &source, download.as_ref());
            quiet(&mut look);
            let said = wait_for_probe(look.spawn()?, &stop, PROBE_TIMEOUT)?;
            let probe = read_probe(&String::from_utf8_lossy(&said)).ok_or_else(|| io::Error::other("No video stream"))?;
            Ok(PreparedVideo { decoder, probe, download })
        };
        let _ = send.send(run().map_err(|_: io::Error| crate::tl_id!("ui.video_player_unreadable").to_string()));
    })?;
    Ok(PendingProbe { cancel, result })
}

struct SoundProcess(Child);

impl Drop for SoundProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Keep sound on the displayed picture's timeline. The worker starts after the
/// first picture, stops even if the UI itself stops polling, and restarts at the
/// currently displayed position when pictures resume. This bounds drift during a
/// stall without starting a process on the UI thread or relying on OS signals.
fn follow_pictures<S>(positions: Receiver<(Instant, f64)>, stall: Duration, start: impl Fn(f64) -> Option<S>) {
    let mut audio = None;
    let mut last = None::<Instant>;
    loop {
        let next = if let Some(at) = last {
            match positions.recv_timeout(stall.saturating_sub(at.elapsed())) {
                Ok(next) => Some(next),
                Err(RecvTimeoutError::Timeout) => {
                    audio = None;
                    last = None;
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => None,
            }
        } else {
            positions.recv().ok()
        };
        let Some((now, position)) = next else { return };
        if now.elapsed() >= stall {
            continue;
        }
        // A queued update may be waiting after a decoder stall or worker delay.
        if last.is_some_and(|at| now.saturating_duration_since(at) >= stall) {
            audio = None;
        }
        if audio.is_none() {
            audio = start(position);
        }
        last = Some(now);
    }
}

struct SoundTrack {
    positions: SyncSender<(Instant, f64)>,
    failed: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<()>,
}

impl SoundTrack {
    fn start(decoder: PathBuf, source: String, download: Option<Arc<tempfile::NamedTempFile>>) -> io::Result<Self> {
        // One latest position is enough for the worker watchdog; avoid a backlog.
        let (positions, receive) = mpsc::sync_channel(1);
        let failed = Arc::new(AtomicBool::new(false));
        let report = Arc::clone(&failed);
        let thread = std::thread::Builder::new().spawn(move || {
            follow_pictures(receive, PICTURE_STALL, |position| {
                if report.load(Ordering::Relaxed) {
                    return None;
                }
                let at = format!("{position:.3}");
                let mut command = Command::new(&decoder);
                command
                    .args(["-hide_banner", "-loglevel", "error", "-nodisp", "-autoexit", "-vn", "-ss", &at])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                media_input(&mut command, &source, download.as_deref());
                quiet(&mut command);
                let process = command.spawn().ok().map(SoundProcess);
                report.store(process.is_none(), Ordering::Relaxed);
                process
            });
        })?;
        Ok(Self { positions, failed, thread })
    }

    fn stop(self) {
        drop(self.positions);
        let _ = self.thread.join();
    }
}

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
    download: Option<Arc<tempfile::NamedTempFile>>,
    probing: Option<PendingProbe>,
    /// The pictures on their way, while playing.
    frames: Option<Receiver<Frame>>,
    pictures: Option<Child>,
    diagnostics: Option<Receiver<Vec<u8>>>,
    diagnostic_deadline: Option<Instant>,
    playback_error: Option<String>,
    sound: Option<SoundTrack>,
    /// Start offset of this run and count of its consumed frames. The output filter
    /// emits exactly one frame per tick, so the displayed frame is on this media clock
    /// regardless of how long delivery took.
    from: f64,
    consumed: u64,
    next_picture: Option<Instant>,
    /// The newest picture, taken by the window to draw.
    latest: Option<Frame>,
    /// The sound is not heard: FFplay was not found.
    pub silent: bool,
    pub ended: bool,
}

impl Video {
    /// A video in the player, not loaded.
    pub fn new(source: String) -> Video {
        Video {
            source,
            probe: None,
            download: None,
            probing: None,
            frames: None,
            pictures: None,
            diagnostics: None,
            diagnostic_deadline: None,
            playback_error: None,
            sound: None,
            from: 0.0,
            consumed: 0,
            next_picture: None,
            latest: None,
            silent: false,
            ended: false,
        }
    }

    /// A video whose pictures come from `frames` rather than FFmpeg: for tests.
    pub fn from_frames(source: String, probe: Probe, frames: Receiver<Frame>) -> Video {
        let mut video = Video::new(source);
        video.probe = Some(probe);
        video.frames = Some(frames);
        video.silent = true;
        video
    }

    pub fn loaded(&self) -> bool {
        self.probe.is_some()
    }

    pub fn playing(&self) -> bool {
        self.frames.is_some()
    }

    pub fn probing(&self) -> bool {
        self.probing.is_some()
    }

    /// Consume a finished probe and start decoding without blocking the UI.
    pub fn poll_probe(&mut self) -> Result<(), String> {
        let Some(pending) = self.probing.as_ref() else { return Ok(()) };
        let result = match pending.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return Ok(()),
            Err(TryRecvError::Disconnected) => Err(crate::tl_id!("ui.video_player_unreadable").to_string()),
        };
        self.probing = None;
        let PreparedVideo { decoder, probe, download } = result?;
        self.download = download.map(Arc::new);
        self.probe = Some(probe);
        self.start_playback(&decoder, probe)
    }

    pub fn seconds(&self) -> Option<f64> {
        self.probe.and_then(|p| p.seconds)
    }

    /// Where playback is, in seconds.
    pub fn position(&self) -> f64 {
        let at = self.from + self.consumed.saturating_sub(1) as f64 / f64::from(RATE);
        self.seconds().map_or(at, |end| at.min(end))
    }

    /// Play from the displayed moment. The first request starts a cancellable probe
    /// and returns immediately; later requests reuse the stream description.
    pub fn play(&mut self) -> Result<(), String> {
        if self.playing() || self.probing() {
            return Ok(());
        }
        let ffmpeg = crate::cmdline::find("ffmpeg").ok_or_else(|| crate::tl_id!("ui.video_player_needs_ffmpeg").to_string())?;
        if let Some(probe) = self.probe {
            self.start_playback(&ffmpeg, probe)
        } else {
            self.probing = Some(start_probe(ffmpeg, self.source.clone()).map_err(|err| err.to_string())?);
            Ok(())
        }
    }

    fn start_playback(&mut self, ffmpeg: &Path, probe: Probe) -> Result<(), String> {
        if self.ended {
            self.from = 0.0;
            self.ended = false;
        }
        let (width, height) = shown_size(&probe);
        let at = format!("{:.3}", self.from);
        let mut pictures = Command::new(ffmpeg);
        // The fps filter already emits regular RATE timestamps. Raw video needs no
        // additional sync option (notably -fps_mode is missing on older FFmpeg).
        pictures.args(["-hide_banner", "-loglevel", "error", "-ss", &at]);
        media_input(&mut pictures, &self.source, self.download.as_deref());
        pictures
            .args(["-map", "0:V:0", "-an"])
            .args(["-vf", &format!("fps={RATE}:start_time=0,scale={width}:{height},setsar=1"), "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        quiet(&mut pictures);
        let mut child = pictures.spawn().map_err(|e| e.to_string())?;
        let (Some(mut out), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(crate::tl_id!("ui.video_player_unreadable").to_string());
        };
        let (diagnostic_send, diagnostics) = mpsc::sync_channel(1);
        if let Err(err) = std::thread::Builder::new().spawn(move || {
            let mut first = Vec::new();
            let _ = stderr.by_ref().take(4096).read_to_end(&mut first);
            let _ = diagnostic_send.send(first);
            // Drain beyond the captured prefix, so diagnostics cannot stall the decoder.
            let _ = io::copy(&mut stderr, &mut io::sink());
        }) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(err.to_string());
        }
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
        self.next_picture = Some(Instant::now());
        self.diagnostics = Some(diagnostics);
        self.playback_error = None;
        self.frames = Some(frames);
        self.silent = !probe.sound;
        if probe.sound {
            self.sound = crate::cmdline::find("ffplay").and_then(|ffplay| SoundTrack::start(ffplay, self.source.clone(), self.download.clone()).ok());
            self.silent = self.sound.is_none();
        }
        self.consumed = 0;
        Ok(())
    }

    /// Stops where it is, keeping the place.
    pub fn pause(&mut self) {
        self.from = self.position();
        self.consumed = 0;
        self.probing = None;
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
        self.next_picture = None;
        self.diagnostics = None;
        self.diagnostic_deadline = None;
        if let Some(mut child) = self.pictures.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(sound) = self.sound.take() {
            sound.stop();
        }
    }

    /// A decoder failure, distinct from normal end-of-stream.
    pub fn take_playback_error(&mut self) -> Option<String> {
        self.playback_error.take()
    }

    fn finish_playback(&mut self) {
        let unreadable = || crate::tl_id!("ui.video_player_unreadable");
        if let Some(child) = self.pictures.as_mut() {
            match child.try_wait() {
                Ok(None) => return, // The pipe can close just before the process exits.
                Ok(Some(status)) if status.success() => self.ended = true,
                Ok(Some(status)) => {
                    let detail = match self.diagnostics.as_ref().map(Receiver::try_recv) {
                        Some(Ok(detail)) => Some(detail),
                        Some(Err(TryRecvError::Empty)) => {
                            // Repaint polls can wait for stderr without blocking on a reader
                            // or a wrapper that keeps the pipe open after FFmpeg exits.
                            let now = Instant::now();
                            if now < *self.diagnostic_deadline.get_or_insert(now + DIAGNOSTIC_GRACE) {
                                return;
                            }
                            None
                        }
                        _ => None,
                    };
                    let detail = detail.as_deref().map(String::from_utf8_lossy);
                    let line = detail.as_deref().and_then(|text| text.lines().find(|line| !line.trim().is_empty()));
                    let failure = format!("{} ({status})", unreadable());
                    self.playback_error = Some(match line {
                        Some(line) => format!("{failure}: {}", line.replace(&self.source, "…")),
                        None => failure,
                    });
                }
                Err(err) => self.playback_error = Some(format!("{} ({err})", unreadable())),
            }
        } else {
            self.ended = true;
        }
        self.from = self.position();
        self.consumed = 0;
        self.stop_processes();
    }

    /// The newest picture that has come, if one came since the last call; notes the end.
    pub fn take_frame(&mut self) -> Option<&Frame> {
        let now = Instant::now();
        if self.next_picture.is_some_and(|at| now < at) {
            return None;
        }
        let mut newest = None;
        let mut exhausted = false;
        if let Some(frames) = self.frames.as_ref() {
            loop {
                match frames.try_recv() {
                    Ok(frame) => {
                        self.consumed += 1;
                        newest = Some(frame);
                        if let Some(at) = self.next_picture.as_mut() {
                            // Drive presentation at the decoded output rate, not at the
                            // rate FFmpeg happens to emit buffered packets. Do not catch
                            // up in a burst after a stall.
                            if now.saturating_duration_since(*at) >= PICTURE_PERIOD {
                                *at = now;
                            }
                            *at += PICTURE_PERIOD;
                            break;
                        }
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        exhausted = true;
                        break;
                    }
                }
            }
        }
        if exhausted && newest.is_none() {
            self.finish_playback();
        }
        if let Some(sound) = &self.sound {
            self.silent = sound.failed.load(Ordering::Relaxed);
            if newest.is_some() {
                let _ = sound.positions.try_send((Instant::now(), self.position()));
            }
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
    fn sound_waits_for_pictures_and_restarts_from_the_picture_after_a_stall() {
        struct Running(mpsc::Sender<Option<f64>>);
        impl Drop for Running {
            fn drop(&mut self) {
                let _ = self.0.send(None);
            }
        }
        let (positions, receive) = mpsc::channel();
        let (notify, events) = mpsc::channel();
        let stall = Duration::from_millis(100);
        let worker = std::thread::spawn(move || {
            follow_pictures(receive, stall, |position| {
                notify.send(Some(position)).expect("notify test");
                Some(Running(notify.clone()))
            });
        });
        let timeout = Duration::from_secs(3);
        assert!(matches!(events.try_recv(), Err(TryRecvError::Empty)));
        positions.send((Instant::now(), 5.0)).expect("send picture");
        assert_eq!(events.recv_timeout(timeout).expect("audio starts"), Some(5.0));
        assert_eq!(events.recv_timeout(timeout).expect("audio stops with no pictures"), None);
        positions.send((Instant::now(), 5.5)).expect("send resumed picture");
        assert_eq!(events.recv_timeout(timeout).expect("audio restarts"), Some(5.5));
        drop(positions);
        assert_eq!(events.recv_timeout(timeout).expect("audio stops on close"), None);
        worker.join().expect("worker exits");
    }

    #[test]
    fn web_video_download_does_not_exceed_the_limit_or_write_after_cancel() {
        let canceled = AtomicBool::new(false);
        let mut received = Vec::new();
        assert!(copy_web_video(&b"abcd"[..], &mut received, &canceled, 3).is_err());
        assert!(received.is_empty());
        assert!(copy_web_video(&b"abc"[..], &mut received, &canceled, 3).is_ok());
        assert_eq!(received, b"abc");
        canceled.store(true, Ordering::Relaxed);
        assert_eq!(copy_web_video(&b"z"[..], &mut received, &canceled, 3).expect_err("canceled").kind(), io::ErrorKind::Interrupted);
        assert_eq!(received, b"abc");
    }

    #[test]
    fn a_verified_web_video_only_passes_a_local_file_to_the_decoder() {
        let file = tempfile::NamedTempFile::new().expect("test file");
        let mut command = Command::new("ffmpeg");
        media_input(&mut command, "https://example.test/video.mp4?sensitive=1", Some(&file));
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(args[0], "-protocol_whitelist");
        assert_eq!(args[1], "file");
        assert_eq!(args[2], "-format_whitelist");
        assert_eq!(args[3], WEB_VIDEO_FORMATS);
        assert_eq!(args[4], "-i");
        assert_eq!(args[5], file.path().as_os_str());
        assert_eq!(args.len(), 6);
    }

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
        assert_eq!(shown_size(&Probe { width: 1080, height: 1920, seconds: None, sound: false }), (360, 640));
    }

    #[test]
    fn probe_uses_rotation_and_pixel_aspect_of_the_actual_video_stream() {
        let said = "Stream #0:0: Video: mjpeg, 1280x720 (attached pic)\n\
                    Stream #0:1: Video: h264, 720x480 [SAR 4:3 DAR 2:1]\n  \
                    Side data:\n    displaymatrix: rotation of -90.00 degrees\n\
                    Stream #0:2: Video: h264, 1920x1080\n  \
                    Side data:\n    displaymatrix: rotation of 90.00 degrees\n";
        let probe = read_probe(said).expect("a movie");
        assert_eq!((probe.width, probe.height), (480, 960));
        assert_eq!(shown_size(&probe), (320, 640));
    }

    #[test]
    fn the_clock_reads_minutes_and_hours() {
        assert_eq!(clock(62.5), "1:02");
        assert_eq!(clock(3725.0), "1:02:05");
    }

    #[test]
    fn pause_uses_the_last_displayed_frame_not_time_spent_waiting() {
        let (send, frames) = mpsc::sync_channel(4);
        let mut video = Video::from_frames("clip.mp4".into(), Probe { width: 2, height: 2, seconds: Some(20.0), sound: false }, frames);
        video.from = 5.0;
        assert_eq!(video.position(), 5.0, "buffering has not displayed a frame");
        for _ in 0..3 {
            send.send(Frame { size: [2, 2], rgba: vec![1; 16] }).expect("frame");
        }
        let _ = video.take_frame();
        // Another packet arrives, but has not been displayed when Pause is pressed.
        send.send(Frame { size: [2, 2], rgba: vec![1; 16] }).expect("frame");
        video.pause();
        assert!((video.position() - 5.08).abs() < 1e-9);
        assert!(!video.playing());
    }

    #[cfg(unix)]
    #[test]
    fn probe_process_is_bounded_and_a_cancelled_probe_does_not_wait() {
        let child = || Command::new("sleep").arg("10").stderr(Stdio::piped()).spawn().expect("sleep process");
        let start = Instant::now();
        let cancel = AtomicBool::new(false);
        assert_eq!(wait_for_probe(child(), &cancel, Duration::from_millis(40)).unwrap_err().kind(), io::ErrorKind::TimedOut);
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(wait_for_probe(child(), &cancel, Duration::from_secs(10)).unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert!(start.elapsed() < Duration::from_secs(5), "neither call waits for the sleeping child");
    }

    #[cfg(unix)]
    #[test]
    fn a_process_exiting_does_not_let_an_inherited_probe_pipe_extend_the_deadline() {
        // This shell exits immediately, but the harmless timer inherits its stderr.
        let child = Command::new("sh").args(["-c", "sleep 1 &"]).stderr(Stdio::piped()).spawn().expect("probe child");
        let cancel = AtomicBool::new(false);
        assert_eq!(wait_for_probe(child, &cancel, Duration::from_millis(60)).unwrap_err().kind(), io::ErrorKind::TimedOut);
    }

    #[cfg(unix)]
    #[test]
    fn decoder_error_reports_its_diagnostic_instead_of_reaching_the_end() {
        let (send, frames) = mpsc::sync_channel(1);
        let (report, diagnostics) = mpsc::sync_channel(1);
        let mut video = Video::from_frames("clip.mp4".into(), Probe { width: 2, height: 2, seconds: Some(20.0), sound: false }, frames);
        let mut child = Command::new("sh").args(["-c", "exit 42"]).spawn().expect("test process");
        assert!(!child.wait().expect("exit status").success());
        video.pictures = Some(child);
        video.diagnostics = Some(diagnostics);
        drop(send);
        video.from = 3.0;
        assert!(video.take_frame().is_none());
        assert!(video.playing() && video.take_playback_error().is_none(), "the diagnostic reader has not sent yet");
        report.send(b"Cannot decode clip.mp4".to_vec()).expect("test diagnostic");
        assert!(video.take_frame().is_none());
        assert!(!video.ended && !video.playing());
        assert_eq!(video.position(), 3.0);
        let problem = video.take_playback_error().expect("decoder error");
        assert!(problem.contains("42") && problem.contains("Cannot decode") && !problem.contains("clip.mp4"), "{problem}");
    }

    #[cfg(unix)]
    #[test]
    fn decoder_failure_does_not_wait_indefinitely_for_a_diagnostic() {
        let (send, frames) = mpsc::sync_channel(1);
        let (_report, diagnostics) = mpsc::sync_channel(1);
        let mut video = Video::from_frames("clip.mp4".into(), Probe { width: 2, height: 2, seconds: None, sound: false }, frames);
        let mut child = Command::new("sh").args(["-c", "exit 42"]).spawn().expect("test process");
        assert!(!child.wait().expect("exit status").success());
        video.pictures = Some(child);
        video.diagnostics = Some(diagnostics);
        drop(send);
        assert!(video.take_frame().is_none());
        assert!(video.playing());
        video.diagnostic_deadline = Some(Instant::now());
        assert!(video.take_frame().is_none());
        assert!(!video.playing() && !video.ended);
        assert!(video.take_playback_error().expect("generic decoder error").contains("42"));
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
