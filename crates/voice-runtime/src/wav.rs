//! Recordings of any length as PCM16 WAV files (issue #261): written as the sound comes in, so a
//! recording that is stopped by an error keeps what was heard, and read back for playback.
//!
//! [`crate::audio`] is for speech of at most a minute at the recogniser's rate. A recording is
//! kept at the microphone's own rate, as one channel, for as long as it goes on.

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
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
    let width = usize::from(bits / 8);
    let sample = |chunk: &[u8]| -> f32 {
        match (tag, bits) {
            (1, 8) => (f32::from(chunk[0]) - 128.0) / 128.0,
            (1, 16) => f32::from(i16::from_le_bytes([chunk[0], chunk[1]])) / 32768.0,
            (1, 24) => (i32::from_le_bytes([0, chunk[0], chunk[1], chunk[2]]) >> 8) as f32 / 8_388_608.0,
            (1, 32) => i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]) as f32 / 2_147_483_648.0,
            (3, 32) => f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]),
            _ => 0.0,
        }
    };
    if !matches!((tag, bits), (1, 8 | 16 | 24 | 32) | (3, 32)) {
        return Err(format!("WAV files of format {tag} with {bits}-bit samples cannot be played"));
    }
    let frame = width * usize::from(channels);
    let samples = data.chunks_exact(frame).map(|frame| frame.chunks_exact(width).map(sample).sum::<f32>() / f32::from(channels)).collect();
    Ok(Sound { rate, samples })
}

#[cfg(test)]
mod tests {
    use super::{WavWriter, read};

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
}
