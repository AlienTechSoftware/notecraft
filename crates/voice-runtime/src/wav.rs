//! Recordings of any length as PCM16 WAV files (issue #261): written as the sound comes in, so a
//! recording that is stopped by an error keeps what was heard, and read back for playback.
//!
//! [`crate::audio`] is for speech of at most a minute at the recogniser's rate. A recording is
//! kept at the microphone's own rate, as one channel, for as long as it goes on.

use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// The longest recording kept: a WAV file's sizes are 32-bit.
const MOST_DATA: u64 = u32::MAX as u64 - 64;

/// A WAV file being written.
pub struct WavWriter {
    file: Option<BufWriter<File>>,
    path: PathBuf,
    rate: u32,
    samples: u64,
}

impl WavWriter {
    /// Creates `path` (which must not exist) for one channel at `rate` samples a second.
    pub fn create(path: &Path, rate: u32) -> Result<Self, String> {
        if rate == 0 {
            return Err("the recording has no sample rate".into());
        }
        let file = File::options().write(true).create_new(true).open(path).map_err(|e| format!("cannot create {}: {e}", path.display()))?;
        let mut writer = Self { file: Some(BufWriter::new(file)), path: path.to_path_buf(), rate, samples: 0 };
        writer.header()?;
        Ok(writer)
    }

    /// Samples a second.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// The file being written.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// How many seconds are written.
    pub fn seconds(&self) -> f64 {
        self.samples as f64 / f64::from(self.rate)
    }

    /// Adds samples, each from -1 to 1.
    pub fn write(&mut self, samples: &[f32]) -> Result<(), String> {
        if (self.samples + samples.len() as u64) * 2 > MOST_DATA {
            return Err("the recording is as long as a WAV file can hold".into());
        }
        let file = self.file.as_mut().ok_or("the recording is closed")?;
        for sample in samples {
            let value = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16;
            file.write_all(&value.to_le_bytes()).map_err(|e| format!("cannot write the recording: {e}"))?;
        }
        self.samples += samples.len() as u64;
        Ok(())
    }

    fn header(&mut self) -> Result<(), String> {
        let bytes = (self.samples * 2) as u32;
        let rate = self.rate;
        let file = self.file.as_mut().ok_or("the recording is closed")?;
        let mut head = Vec::with_capacity(44);
        head.extend_from_slice(b"RIFF");
        head.extend_from_slice(&(36 + bytes).to_le_bytes());
        head.extend_from_slice(b"WAVEfmt ");
        head.extend_from_slice(&16_u32.to_le_bytes());
        head.extend_from_slice(&1_u16.to_le_bytes());
        head.extend_from_slice(&1_u16.to_le_bytes());
        head.extend_from_slice(&rate.to_le_bytes());
        head.extend_from_slice(&(rate * 2).to_le_bytes());
        head.extend_from_slice(&2_u16.to_le_bytes());
        head.extend_from_slice(&16_u16.to_le_bytes());
        head.extend_from_slice(b"data");
        head.extend_from_slice(&bytes.to_le_bytes());
        let at = file.stream_position().map_err(|e| e.to_string())?;
        file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
        file.write_all(&head).map_err(|e| format!("cannot write the recording: {e}"))?;
        file.seek(SeekFrom::Start(at.max(44))).map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Writes the sizes into the header and closes the file. Returns the seconds written.
    pub fn finish(mut self) -> Result<f64, String> {
        self.close()?;
        Ok(self.seconds())
    }

    fn close(&mut self) -> Result<(), String> {
        if self.file.is_none() {
            return Ok(());
        }
        self.header()?;
        let mut file = self.file.take().ok_or("the recording is closed")?;
        file.flush().map_err(|e| format!("cannot write the recording: {e}"))?;
        file.get_ref().sync_all().map_err(|e| format!("cannot write the recording: {e}"))
    }
}

impl Drop for WavWriter {
    /// A writer dropped without [`WavWriter::finish`] (a panic, an early return) still leaves a
    /// file that plays.
    fn drop(&mut self) {
        let _ = self.close();
    }
}

/// A recording read back: its rate, and its sound as one channel.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    pub rate: u32,
    pub samples: Vec<f32>,
}

impl Sound {
    /// Its length in seconds.
    pub fn seconds(&self) -> f64 {
        self.samples.len() as f64 / f64::from(self.rate.max(1))
    }
}

/// Reads a PCM WAV file of 8, 16, 24 or 32-bit samples or 32-bit floats, any rate and any number
/// of channels, as one channel. Extra RIFF chunks are passed over.
pub fn read(bytes: &[u8]) -> Result<Sound, String> {
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err("this is not a WAV file".into());
    }
    let u16_at = |at: usize| -> Option<u16> { Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?)) };
    let u32_at = |at: usize| -> Option<u32> { Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?)) };
    let mut at = 12_usize;
    let mut format = None;
    let mut data = None;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let len = u32_at(at + 4).ok_or("truncated WAV chunk")? as usize;
        let body = at + 8;
        let end = body.saturating_add(len).min(bytes.len());
        match id {
            b"fmt " => {
                let tag = u16_at(body).ok_or("truncated WAV format")?;
                let channels = u16_at(body + 2).ok_or("truncated WAV format")?;
                let rate = u32_at(body + 4).ok_or("truncated WAV format")?;
                let bits = u16_at(body + 14).ok_or("truncated WAV format")?;
                // WAVE_FORMAT_EXTENSIBLE names its real format in its sub-format.
                let tag = if tag == 0xFFFE { u16_at(body + 24).unwrap_or(tag) } else { tag };
                format = Some((tag, channels, rate, bits));
            }
            // A recording cut off before its sizes were written says it holds nothing; the
            // sound is what follows to the end of the file.
            b"data" => data = Some(if len == 0 { &bytes[body.min(bytes.len())..] } else { &bytes[body..end] }),
            _ => {}
        }
        at = body.saturating_add(len).saturating_add(len % 2);
    }
    let (tag, channels, rate, bits) = format.ok_or("the WAV file has no format")?;
    let data = data.ok_or("the WAV file has no sound")?;
    if channels == 0 || rate == 0 {
        return Err("the WAV file has no channels".into());
    }
    if !matches!((tag, bits), (1, 8 | 16 | 24 | 32) | (3, 32)) {
        return Err(format!("WAV files of format {tag} with {bits}-bit samples cannot be played"));
    }
    let width = usize::from(bits / 8);
    let frame = width * usize::from(channels);
    let samples = data
        .chunks_exact(frame)
        .map(|frame| frame.chunks_exact(width).map(|chunk| sample(tag, bits, chunk)).sum::<f32>() / f32::from(channels))
        .collect();
    Ok(Sound { rate, samples })
}

/// One sample of a supported format, from -1 to 1. `chunk` holds exactly the sample's bytes.
fn sample(tag: u16, bits: u16, chunk: &[u8]) -> f32 {
    match (tag, bits) {
        (1, 8) => (f32::from(chunk[0]) - 128.0) / 128.0,
        (1, 16) => f32::from(i16::from_le_bytes([chunk[0], chunk[1]])) / 32768.0,
        (1, 24) => (i32::from_le_bytes([0, chunk[0], chunk[1], chunk[2]]) >> 8) as f32 / 8_388_608.0,
        (1, 32) => i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) as f32 / 2_147_483_648.0,
        (3, 32) => f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]),
        _ => 0.0,
    }
}

/// A recording read back a block at a time, so playing a long one holds a block of it in
/// memory rather than the whole file and a float copy of it. The header is read when the
/// file is opened; the sound is read by [`Reader::read_frames`] at whatever offset is asked
/// for, which is what makes going to a time cheap.
pub struct Reader {
    file: File,
    tag: u16,
    channels: u16,
    rate: u32,
    bits: u16,
    /// Where the sound starts in the file, and how many frames of it there are.
    data_at: u64,
    frames: u64,
}

impl Reader {
    /// Opens `path` and reads its header. The sound itself is not read.
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let len = file.metadata().map_err(|e| format!("cannot read {}: {e}", path.display()))?.len();
        let mut head = [0_u8; 12];
        if file.read_exact(&mut head).is_err() || &head[..4] != b"RIFF" || &head[8..12] != b"WAVE" {
            return Err("this is not a WAV file".into());
        }
        let mut format = None;
        let mut data = None;
        let mut at = 12_u64;
        while at + 8 <= len {
            file.seek(SeekFrom::Start(at)).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            let mut chunk = [0_u8; 8];
            file.read_exact(&mut chunk).map_err(|_| "truncated WAV chunk".to_string())?;
            let chunk_len = u64::from(u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]));
            let body = at + 8;
            match &chunk[..4] {
                b"fmt " => {
                    if body + 16 > len {
                        return Err("truncated WAV format".into());
                    }
                    let mut fmt = [0_u8; 40];
                    let take = usize::try_from(chunk_len.min(40)).unwrap_or(40);
                    file.read_exact(&mut fmt[..take]).map_err(|_| "truncated WAV format".to_string())?;
                    let u16_at = |at: usize| u16::from_le_bytes([fmt[at], fmt[at + 1]]);
                    let tag = u16_at(0);
                    // WAVE_FORMAT_EXTENSIBLE names its real format in its sub-format.
                    let tag = if tag == 0xFFFE && take >= 26 { u16_at(24) } else { tag };
                    format = Some((tag, u16_at(2), u32::from_le_bytes([fmt[4], fmt[5], fmt[6], fmt[7]]), u16_at(14)));
                }
                // A recording cut off before its sizes were written says it holds nothing; the
                // sound is what follows to the end of the file.
                b"data" => {
                    let held = if chunk_len == 0 { len.saturating_sub(body) } else { chunk_len.min(len.saturating_sub(body)) };
                    data = Some((body, held));
                }
                _ => {}
            }
            at = body.saturating_add(chunk_len).saturating_add(chunk_len % 2);
        }
        let (tag, channels, rate, bits) = format.ok_or("the WAV file has no format")?;
        let (data_at, data_len) = data.ok_or("the WAV file has no sound")?;
        if channels == 0 || rate == 0 {
            return Err("the WAV file has no channels".into());
        }
        if !matches!((tag, bits), (1, 8 | 16 | 24 | 32) | (3, 32)) {
            return Err(format!("WAV files of format {tag} with {bits}-bit samples cannot be played"));
        }
        let frame = u64::from(bits / 8) * u64::from(channels);
        Ok(Self { file, tag, channels, rate, bits, data_at, frames: data_len / frame })
    }

    /// Samples a second.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// How many frames of sound there are, one sample a channel in each.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Its length in seconds.
    pub fn seconds(&self) -> f64 {
        self.frames as f64 / f64::from(self.rate.max(1))
    }

    /// Reads up to `out.len()` frames from frame `at` into `out`, as one channel, and says how
    /// many were read: fewer at the end of the recording, and none past it or when the file
    /// cannot be read there any more.
    pub fn read_frames(&mut self, at: u64, out: &mut [f32]) -> usize {
        if at >= self.frames || out.is_empty() {
            return 0;
        }
        let width = usize::from(self.bits / 8);
        let frame = width * usize::from(self.channels);
        let count = usize::try_from((self.frames - at).min(out.len() as u64)).unwrap_or(out.len());
        let mut bytes = vec![0_u8; count * frame];
        let offset = self.data_at + at * frame as u64;
        if self.file.seek(SeekFrom::Start(offset)).is_err() || self.file.read_exact(&mut bytes).is_err() {
            return 0;
        }
        for (slot, frame) in out[..count].iter_mut().zip(bytes.chunks_exact(frame)) {
            *slot = frame.chunks_exact(width).map(|chunk| sample(self.tag, self.bits, chunk)).sum::<f32>() / f32::from(self.channels);
        }
        count
    }
}

#[cfg(test)]
mod tests {
    use super::{Reader, WavWriter, read};

    #[test]
    fn a_recording_is_read_back_as_written_and_survives_being_dropped() {
        let t = tempfile::tempdir().expect("temp");
        let path = t.path().join("note.wav");
        let mut writer = WavWriter::create(&path, 8000).expect("create");
        writer.write(&[0.0, 0.5, -0.5, 1.5]).expect("write");
        writer.write(&[0.25; 4000]).expect("write");
        assert!((writer.seconds() - 0.5005).abs() < 1e-9);
        assert_eq!(writer.finish().expect("finish"), 0.5005);
        let sound = read(&std::fs::read(&path).expect("read")).expect("a WAV file");
        assert_eq!(sound.rate, 8000);
        assert_eq!(sound.samples.len(), 4004);
        assert!((sound.samples[1] - 0.5).abs() < 1e-3 && (sound.samples[3] - 1.0).abs() < 1e-3, "clipped, not wrapped");
        assert!((sound.seconds() - 0.5005).abs() < 1e-9);

        let dropped = t.path().join("dropped.wav");
        let mut writer = WavWriter::create(&dropped, 16000).expect("create");
        writer.write(&[0.1; 1600]).expect("write");
        drop(writer);
        assert_eq!(read(&std::fs::read(&dropped).expect("read")).expect("still a WAV file").samples.len(), 1600);
        assert!(WavWriter::create(&dropped, 16000).is_err(), "a recording never overwrites a file");
    }

    #[test]
    fn stereo_and_other_formats_are_read_as_one_channel_and_others_are_refused() {
        let mut stereo = Vec::new();
        let frames: [[i16; 2]; 3] = [[1000, 3000], [-2000, 2000], [0, 0]];
        let data: Vec<u8> = frames.iter().flatten().flat_map(|s| s.to_le_bytes()).collect();
        stereo.extend_from_slice(b"RIFF");
        stereo.extend_from_slice(&(36 + data.len() as u32 + 12).to_le_bytes());
        stereo.extend_from_slice(b"WAVEfmt ");
        stereo.extend_from_slice(&16_u32.to_le_bytes());
        stereo.extend_from_slice(&1_u16.to_le_bytes());
        stereo.extend_from_slice(&2_u16.to_le_bytes());
        stereo.extend_from_slice(&44100_u32.to_le_bytes());
        stereo.extend_from_slice(&(44100_u32 * 4).to_le_bytes());
        stereo.extend_from_slice(&4_u16.to_le_bytes());
        stereo.extend_from_slice(&16_u16.to_le_bytes());
        stereo.extend_from_slice(b"LIST");
        stereo.extend_from_slice(&4_u32.to_le_bytes());
        stereo.extend_from_slice(b"INFO");
        stereo.extend_from_slice(b"data");
        stereo.extend_from_slice(&(data.len() as u32).to_le_bytes());
        stereo.extend_from_slice(&data);
        let sound = read(&stereo).expect("stereo");
        assert_eq!(sound.rate, 44100);
        assert_eq!(sound.samples.len(), 3);
        assert!((sound.samples[0] - 2000.0 / 32768.0).abs() < 1e-6);
        assert!(sound.samples[1].abs() < 1e-6);
        assert!(read(b"RIFF\0\0\0\0WAVEjunk").is_err());
        assert!(read(b"not a wav file at all").is_err());
    }
    #[test]
    fn a_long_recording_is_read_a_block_at_a_time_at_any_offset() {
        let t = tempfile::tempdir().expect("temp");
        let path = t.path().join("long.wav");
        // Ten minutes at 16 kHz. The value at each frame says where it is, so a block read at
        // an offset can be checked against the offset it was asked for.
        let frames = 16_000_u64 * 600;
        let value = |at: u64| (at % 2000) as f32 / 2000.0 - 0.5;
        let mut writer = WavWriter::create(&path, 16000).expect("create");
        let mut at = 0_u64;
        while at < frames {
            let block: Vec<f32> = (at..(at + 16_000).min(frames)).map(value).collect();
            writer.write(&block).expect("write");
            at += block.len() as u64;
        }
        assert_eq!(writer.finish().expect("finish"), 600.0);

        let mut reader = Reader::open(&path).expect("open");
        assert_eq!(reader.rate(), 16000);
        assert_eq!(reader.frames(), frames);
        assert_eq!(reader.seconds(), 600.0);
        // Only the block asked for is ever held: the reader's answers fit in `out`.
        let mut out = [0.0_f32; 8];
        for start in [0, 123_456, frames - 8] {
            assert_eq!(reader.read_frames(start, &mut out), 8);
            for (i, held) in out.iter().enumerate() {
                assert!((held - value(start + i as u64)).abs() < 1e-3, "frame {} read back as {held}", start + i as u64);
            }
        }
        assert_eq!(reader.read_frames(frames - 3, &mut out), 3, "a block at the end is short, not padded");
        assert_eq!(reader.read_frames(frames, &mut out), 0);
        assert_eq!(reader.read_frames(frames + 1000, &mut out), 0);
    }

    #[test]
    fn the_block_reader_mixes_channels_and_refuses_what_read_refuses() {
        let t = tempfile::tempdir().expect("temp");
        let path = t.path().join("stereo.wav");
        let frames: [[i16; 2]; 3] = [[1000, 3000], [-2000, 2000], [0, 0]];
        let data: Vec<u8> = frames.iter().flatten().flat_map(|s| s.to_le_bytes()).collect();
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&44100_u32.to_le_bytes());
        bytes.extend_from_slice(&(44100_u32 * 4).to_le_bytes());
        bytes.extend_from_slice(&4_u16.to_le_bytes());
        bytes.extend_from_slice(&16_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&data);
        std::fs::write(&path, &bytes).expect("write");
        let mut reader = Reader::open(&path).expect("open");
        assert_eq!(reader.frames(), 3);
        let mut out = [0.0_f32; 4];
        assert_eq!(reader.read_frames(1, &mut out), 2);
        assert!(out[0].abs() < 1e-6 && out[1].abs() < 1e-6);

        let junk = t.path().join("junk.wav");
        std::fs::write(&junk, b"not a wav file at all").expect("write");
        assert!(Reader::open(&junk).is_err());
        assert!(Reader::open(&t.path().join("missing.wav")).is_err());
    }
}
