//! Playing a recording back in NoteCraft (issue #261): play, pause, and go to a time, such as
//! the moment a note was written during the recording.
//!
//! The sound is streamed from a WAV file a block at a time and played on the system's default
//! output, so a recording of any length costs a couple of blocks of memory rather than the
//! whole file and a float copy of it. A thread of its own reads the blocks; the sound output
//! only ever reads the blocks already in memory, and asks for the next ones ahead of time.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
use std::sync::{Condvar, Mutex, MutexGuard};

/// Where a recording is, in 1/65536ths of a sample, so a sound at one rate can be played at another.
const STEP: u64 = 1 << 16;

/// Frames in one streamed block: a few seconds of sound, read well ahead of where it is played.
#[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
const BLOCK: u64 = 1 << 18;

/// A block of a recording held in memory.
#[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
struct Block {
    /// The frame the block starts at.
    start: u64,
    samples: Vec<f32>,
}

/// The blocks held, and where playback wants them from.
#[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
struct Cache {
    /// The block being played and the one after it, in no fixed order.
    blocks: [Option<Arc<Block>>; 2],
    /// The frame playback is at, or is going to: the loader keeps the block holding it and
    /// the block after that one read.
    wanted: u64,
    stop: bool,
}

/// What the player, its loader and its output share.
struct Shared {
    rate: u32,
    frames: u64,
    at: AtomicU64,
    playing: AtomicBool,
    #[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
    cache: Mutex<Cache>,
    #[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
    wake: Condvar,
}

impl Shared {
    fn seconds(&self, at: u64) -> f64 {
        (at / STEP) as f64 / f64::from(self.rate.max(1))
    }

    /// Tells the loader where playback is, so the blocks around there are read.
    #[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
    fn want(&self, frame: u64) {
        let mut cache = self.lock();
        if cache.wanted != frame {
            cache.wanted = frame;
            self.wake.notify_all();
        }
    }

    #[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
    fn lock(&self) -> MutexGuard<'_, Cache> {
        self.cache.lock().unwrap_or_else(|held| held.into_inner())
    }
}

/// A recording ready to play.
pub struct Player {
    shared: Arc<Shared>,
    #[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
    _stream: cpal::Stream,
    #[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
    loader: Option<std::thread::JoinHandle<()>>,
}

impl Player {
    /// Opens `path` and the system's sound output for it, paused at the start. Only the file's
    /// header is read here; the sound is streamed in blocks as it plays.
    pub fn open(path: &Path) -> Result<Self, String> {
        let reader = crate::wav::Reader::open(path)?;
        let shared = Arc::new(Shared {
            rate: reader.rate(),
            frames: reader.frames(),
            at: AtomicU64::new(0),
            playing: AtomicBool::new(false),
            #[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
            cache: Mutex::new(Cache { blocks: [None, None], wanted: 0, stop: false }),
            #[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
            wake: Condvar::new(),
        });
        #[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
        {
            let loader = load_blocks(reader, shared.clone());
            match output(shared.clone()) {
                Ok(stream) => Ok(Self { shared, _stream: stream, loader: Some(loader) }),
                Err(why) => {
                    stop(&shared);
                    let _ = loader.join();
                    Err(why)
                }
            }
        }
        #[cfg(not(all(feature = "microphone", not(target_arch = "wasm32"))))]
        {
            let _ = (reader, shared);
            Err("sound output is not enabled in this build".into())
        }
    }

    /// The recording's length in seconds.
    pub fn duration(&self) -> f64 {
        self.shared.frames as f64 / f64::from(self.shared.rate.max(1))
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
        #[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
        self.shared.want(self.shared.at.load(Ordering::Acquire) / STEP);
        self.shared.playing.store(true, Ordering::Release);
    }

    pub fn pause(&self) {
        self.shared.playing.store(false, Ordering::Release);
    }

    /// Goes to `seconds`, kept within the recording.
    pub fn seek(&self, seconds: f64) {
        let sample = (seconds.max(0.0) * f64::from(self.shared.rate)).round() as u64;
        let sample = sample.min(self.shared.frames);
        self.shared.at.store(sample * STEP, Ordering::Release);
        #[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
        self.shared.want(sample);
    }
}

#[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
impl Drop for Player {
    fn drop(&mut self) {
        self.pause();
        stop(&self.shared);
        if let Some(loader) = self.loader.take() {
            let _ = loader.join();
        }
    }
}

/// Tells the loader to stop, and wakes it to hear so.
#[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
fn stop(shared: &Shared) {
    shared.lock().stop = true;
    shared.wake.notify_all();
}

/// The loader: keeps the block playback is in and the one after it read, and nothing else.
/// It waits while both are held, so a paused or finished recording costs no reading.
#[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
fn load_blocks(mut reader: crate::wav::Reader, shared: Arc<Shared>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        loop {
            let start = {
                let mut cache = shared.lock();
                loop {
                    if cache.stop {
                        return;
                    }
                    let first = cache.wanted / BLOCK * BLOCK;
                    let held = |cache: &Cache, start: u64| cache.blocks.iter().flatten().any(|block| block.start == start);
                    if !held(&cache, first) {
                        break first;
                    }
                    if first + BLOCK < shared.frames && !held(&cache, first + BLOCK) {
                        break first + BLOCK;
                    }
                    cache = shared.wake.wait(cache).unwrap_or_else(|held| held.into_inner());
                }
            };
            let mut samples = vec![0.0_f32; BLOCK as usize];
            let read = reader.read_frames(start, &mut samples);
            samples.truncate(read);
            let block = Arc::new(Block { start, samples });
            let mut cache = shared.lock();
            if cache.stop {
                return;
            }
            // Keep the blocks around where playback is now; the slot holding anything else, or
            // nothing, is the one the new block takes.
            let first = cache.wanted / BLOCK * BLOCK;
            let slot =
                cache.blocks.iter().position(|held| held.as_ref().is_none_or(|held| held.start != first && held.start != first + BLOCK)).unwrap_or(0);
            cache.blocks[slot] = Some(block);
        }
    })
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

/// Fills an output buffer from the recording, or with silence while paused. A frame whose
/// block has not been read yet is silence and playback waits there for the loader, rather
/// than skipping sound it has not reached.
#[cfg(all(feature = "microphone", not(target_arch = "wasm32")))]
fn fill<T: cpal::Sample + cpal::FromSample<f32>>(shared: &Shared, step: u64, channels: usize, data: &mut [T]) {
    let playing = shared.playing.load(Ordering::Acquire);
    let start = shared.at.load(Ordering::Acquire);
    let mut at = start;
    // The blocks are taken once for the whole buffer; the loader swaps in new ones between
    // buffers, never under a buffer being filled.
    let blocks: [Option<Arc<Block>>; 2] = if playing {
        let cache = shared.lock();
        [cache.blocks[0].clone(), cache.blocks[1].clone()]
    } else {
        [None, None]
    };
    let mut waiting = false;
    for frame in data.chunks_mut(channels) {
        let value = if playing && !waiting {
            let index = at / STEP;
            if index >= shared.frames {
                shared.playing.store(false, Ordering::Release);
                waiting = true;
                0.0
            } else {
                match blocks.iter().flatten().find(|block| (block.start..block.start + BLOCK).contains(&index)) {
                    Some(block) => match block.samples.get((index - block.start) as usize) {
                        Some(&sample) => {
                            at += step.max(1);
                            sample
                        }
                        // The block was read short: the file ends or cannot be read there, so
                        // playback ends there too.
                        None => {
                            shared.playing.store(false, Ordering::Release);
                            waiting = true;
                            0.0
                        }
                    },
                    None => {
                        waiting = true;
                        0.0
                    }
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
        // Crossing into another block, or waiting for one, is the loader's cue to read ahead.
        if waiting || at / STEP / BLOCK != start / STEP / BLOCK {
            shared.want(at / STEP);
        }
    }
}
