//! Playing a recording back in NoteCraft (issue #261): play, pause, and go to a time, such as
//! the moment a note was written during the recording.
//!
//! The sound is read whole from a WAV file and played on the system's default output.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Where a recording is, in 1/65536ths of a sample, so a sound at one rate can be played at another.
const STEP: u64 = 1 << 16;

/// What the player and its output share.
struct Shared {
    samples: Vec<f32>,
    rate: u32,
    at: AtomicU64,
    playing: AtomicBool,
}

impl Shared {
    fn seconds(&self, at: u64) -> f64 {
        (at / STEP) as f64 / f64::from(self.rate.max(1))
    }
}

/// A recording ready to play.
pub struct Player {
    shared: Arc<Shared>,
    #[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
    _stream: cpal::Stream,
}

impl Player {
    /// Reads `path` and opens the system's sound output for it, paused at the start.
    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let sound = crate::wav::read(&bytes)?;
        let shared = Arc::new(Shared { samples: sound.samples, rate: sound.rate, at: AtomicU64::new(0), playing: AtomicBool::new(false) });
        #[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
        {
            let stream = output(shared.clone())?;
            Ok(Self { shared, _stream: stream })
        }
        #[cfg(not(all(feature = "microphone", not(target_arch = "wasm32"))))]
        {
            let _ = shared;
            Err("sound output is not enabled in this build".into())
        }
    }

    /// The recording's length in seconds.
    pub fn duration(&self) -> f64 {
        self.shared.samples.len() as f64 / f64::from(self.shared.rate.max(1))
    }

    /// Where playback is, in seconds.
    pub fn position(&self) -> f64 {
        self.shared.seconds(self.shared.at.load(Ordering::Acquire))
    }

    /// Whether it is playing now; it stops by itself at the end.
    pub fn playing(&self) -> bool {
        self.shared.playing.load(Ordering::Acquire)
    }

    /// Plays from where it is; from the start again when it is at the end.
    pub fn play(&self) {
        if self.position() >= self.duration() {
            self.seek(0.0);
        }
        self.shared.playing.store(true, Ordering::Release);
    }

    pub fn pause(&self) {
        self.shared.playing.store(false, Ordering::Release);
    }

    /// Goes to `seconds`, kept within the recording.
    pub fn seek(&self, seconds: f64) {
        let sample = (seconds.max(0.0) * f64::from(self.shared.rate)).round() as u64;
        let sample = sample.min(self.shared.samples.len() as u64);
        self.shared.at.store(sample * STEP, Ordering::Release);
    }
}

#[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
fn output(shared: Arc<Shared>) -> Result<cpal::Stream, String> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

    let device = cpal::default_host().default_output_device().ok_or("this computer has no sound output")?;
    let config = device.default_output_config().map_err(|e| format!("cannot open the sound output: {e}"))?;
    let channels = usize::from(config.channels().max(1));
    let rate = config.sample_rate().0.max(1);
    let step = (u64::from(shared.rate) * STEP) / u64::from(rate);
    let stream_config: cpal::StreamConfig = config.clone().into();
    macro_rules! stream {
        ($ty:ty) => {
            device.build_output_stream(&stream_config, move |data: &mut [$ty], _| fill(&shared, step, channels, data), |_| {}, None)
        };
    }
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => stream!(f32),
        cpal::SampleFormat::F64 => stream!(f64),
        cpal::SampleFormat::I16 => stream!(i16),
        cpal::SampleFormat::I32 => stream!(i32),
        cpal::SampleFormat::U16 => stream!(u16),
        cpal::SampleFormat::U8 => stream!(u8),
        cpal::SampleFormat::I8 => stream!(i8),
        _ => return Err("the sound output uses a sample format NoteCraft cannot play".into()),
    }
    .map_err(|e| format!("cannot open the sound output: {e}"))?;
    stream.play().map_err(|e| format!("cannot start the sound output: {e}"))?;
    Ok(stream)
}

/// Fills an output buffer from the recording, or with silence while paused.
#[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
fn fill<T: cpal::Sample + cpal::FromSample<f32>>(shared: &Shared, step: u64, channels: usize, data: &mut [T]) {
    let playing = shared.playing.load(Ordering::Acquire);
    let start = shared.at.load(Ordering::Acquire);
    let mut at = start;
    for frame in data.chunks_mut(channels) {
        let value = if playing {
            match shared.samples.get((at / STEP) as usize) {
                Some(&sample) => {
                    at += step.max(1);
                    sample
                }
                None => {
                    shared.playing.store(false, Ordering::Release);
                    0.0
                }
            }
        } else {
            0.0
        };
        for out in frame.iter_mut() {
            *out = T::from_sample(value);
        }
    }
    if playing {
        // A seek made while this buffer was filled wins over where the buffer got to.
        let _ = shared.at.compare_exchange(start, at, Ordering::AcqRel, Ordering::Acquire);
    }
}
