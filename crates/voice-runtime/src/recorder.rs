//! Insert > Record Audio (issue #261): the microphone written to a WAV file for as long as the
//! person records, with pause and resume.
//!
//! The microphone is open only while recording: Pause closes it and Resume opens it again, so the
//! system's own microphone light says when NoteCraft is listening. The file is written as the
//! sound comes in. Stop, an error, or the recorder being dropped all close it as a file that plays,
//! holding everything heard until then.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Receiver;
use std::thread::JoinHandle;

/// What the recorder says.
#[derive(Clone, Debug, PartialEq)]
pub enum RecorderEvent {
    /// The microphone is sending sound.
    Listening,
    /// The loudest sound in the last moment, 0 to 1.
    Level(f32),
    /// The microphone is closed for a pause.
    Paused,
    /// The recording failed; what was heard before is kept in the file.
    Error(String),
    /// The file is closed, with so many seconds in it.
    Finished { seconds: f64 },
}

/// The shared state of a recording, read by the window while the recording thread writes.
#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    paused: AtomicBool,
    /// Thousandths of a second recorded.
    millis: AtomicU64,
}

/// A recording in progress.
pub struct Recorder {
    shared: Arc<Shared>,
    events: Receiver<RecorderEvent>,
    path: PathBuf,
    worker: Option<JoinHandle<()>>,
}

impl Recorder {
    /// Opens the microphone (`None` for the system's default) and records into `path`, a new file.
    pub fn start(device: Option<String>, path: &Path) -> Result<Self, String> {
        #[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
        {
            let shared = Arc::new(Shared::default());
            let (tell, events) = std::sync::mpsc::channel();
            // Keep the platform stream on the worker that opens it. Report startup errors
            // synchronously without sending the native stream across threads.
            let (started, startup) = std::sync::mpsc::sync_channel(1);
            let (state, output) = (shared.clone(), path.to_path_buf());
            let worker = std::thread::Builder::new()
                .name("craft-recorder".into())
                .spawn(move || {
                    let setup = crate::capture::Capture::start(device.as_deref()).and_then(|capture| {
                        let writer = crate::wav::WavWriter::create(&output, capture.rate)?;
                        Ok((capture, writer))
                    });
                    match setup {
                        Ok((capture, writer)) => {
                            if started.send(Ok(())).is_ok() {
                                record(capture, writer, device, &state, &tell);
                            }
                        }
                        Err(why) => {
                            let _ = started.send(Err(why));
                        }
                    }
                })
                .map_err(|e| format!("cannot start the recorder: {e}"))?;
            if let Err(why) = startup.recv().map_err(|_| "the recorder stopped during startup".to_string()).and_then(|result| result) {
                let _ = worker.join();
                return Err(why);
            }
            Ok(Self { shared, events, path: path.to_path_buf(), worker: Some(worker) })
        }
        #[cfg(not(all(feature = "microphone", not(target_arch = "wasm32"))))]
        {
            let _ = (device, path);
            Err("microphone support is not enabled in this build".into())
        }
    }

    /// The file being written.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The seconds recorded so far.
    pub fn seconds(&self) -> f64 {
        self.shared.millis.load(Ordering::Acquire) as f64 / 1000.0
    }

    /// Whether the recording is paused.
    pub fn paused(&self) -> bool {
        self.shared.paused.load(Ordering::Acquire)
    }

    /// Closes the microphone until [`Recorder::resume`]; nothing is recorded meanwhile.
    pub fn pause(&self) {
        self.shared.paused.store(true, Ordering::Release);
    }

    /// Opens the microphone again and goes on recording into the same file.
    pub fn resume(&self) {
        self.shared.paused.store(false, Ordering::Release);
    }

    /// Stops recording; [`RecorderEvent::Finished`] says when the file is closed.
    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::Release);
    }

    /// What has happened since the last call.
    pub fn poll(&mut self) -> Vec<RecorderEvent> {
        self.events.try_iter().take(64).collect()
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
fn record(
    capture: crate::capture::Capture,
    mut writer: crate::wav::WavWriter,
    device: Option<String>,
    shared: &Shared,
    tell: &std::sync::mpsc::Sender<RecorderEvent>,
) {
    let mut capture = Some(capture);
    let mut heard = false;
    let mut loudest = 0.0_f32;
    let mut reported = std::time::Instant::now();
    let mut last_sound = std::time::Instant::now();
    let failure = loop {
        if shared.stop.load(Ordering::Acquire) {
            break None;
        }
        if shared.paused.load(Ordering::Acquire) {
            if capture.take().is_some() {
                let _ = tell.send(RecorderEvent::Paused);
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
            continue;
        }
        let open = match capture.take() {
            Some(open) => open,
            None => match crate::capture::Capture::start(device.as_deref()) {
                Ok(open) if open.rate == writer.rate() => {
                    heard = false;
                    last_sound = std::time::Instant::now();
                    open
                }
                Ok(_) => break Some("the microphone came back at another rate".to_string()),
                Err(why) => break Some(why),
            },
        };
        let chunk = match open.read() {
            Ok(chunk) => chunk,
            Err(why) => break Some(why),
        };
        let channels = open.channels;
        capture = Some(open);
        let Some(chunk) = chunk else {
            if last_sound.elapsed() > std::time::Duration::from_secs(5) {
                break Some("The microphone opened but sent no audio for 5 seconds. Check that the right microphone is selected and that your system lets desktop apps use it.".to_string());
            }
            continue;
        };
        let samples = chunk.samples.get(..chunk.len).unwrap_or_default();
        if samples.is_empty() {
            continue;
        }
        last_sound = std::time::Instant::now();
        if !heard {
            heard = true;
            let _ = tell.send(RecorderEvent::Listening);
        }
        let mono: Vec<f32> = samples.chunks(channels.max(1)).map(|frame| frame.iter().sum::<f32>() / frame.len() as f32).collect();
        loudest = loudest.max(crate::audio::peak(&mono));
        if let Err(why) = writer.write(&mono) {
            break Some(why);
        }
        shared.millis.store((writer.seconds() * 1000.0) as u64, Ordering::Release);
        if reported.elapsed() >= std::time::Duration::from_millis(100) {
            let _ = tell.send(RecorderEvent::Level(loudest));
            loudest = 0.0;
            reported = std::time::Instant::now();
        }
    };
    drop(capture);
    if let Some(why) = failure {
        let _ = tell.send(RecorderEvent::Error(why));
    }
    match writer.finish() {
        Ok(seconds) => {
            let _ = tell.send(RecorderEvent::Finished { seconds });
        }
        Err(why) => {
            let _ = tell.send(RecorderEvent::Error(why));
        }
    }
}
