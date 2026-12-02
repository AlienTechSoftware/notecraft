//! A private snapshot of a recording and its reviewed transcript.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};

use crate::temporary::JobFiles;
use crate::whisper::{Segment, parse_segments};
use crate::{Cancellation, WhisperConfig};

const MAX_RECORDING_BYTES: u64 = 64 * 1024 * 1024;
pub const AUDIO_EXTENSIONS: &[&str] = &["wav", "flac", "mp3", "ogg"];

pub fn is_audio(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| AUDIO_EXTENSIONS.iter().any(|known| known.eq_ignore_ascii_case(ext)))
}

/// Find the engine and model shipped with the app. Never search PATH or user settings.
pub fn bundled_config(app_executable: &Path, cache: PathBuf) -> Option<WhisperConfig> {
    let bin = app_executable.parent()?;
    let (program, resources) = if cfg!(target_os = "windows") {
        let voice = bin.join("voice");
        (voice.join("whisper-cli.exe"), voice)
    } else if cfg!(target_os = "macos") {
        let contents = bin.parent()?;
        (contents.join("Helpers/whisper-cli"), contents.join("Resources/voice"))
    } else {
        let voice = bin.parent()?.join("share/notecraft/voice");
        (voice.join("whisper-cli"), voice)
    };
    let model = resources.join("ggml-base-q5_1.bin");
    if !program.is_file() || !model.is_file() {
        return None;
    }
    let mut config = WhisperConfig::new(program, model, cache);
    config.timeout = std::time::Duration::from_secs(30 * 60);
    Some(config)
}

pub struct Recording {
    files: JobFiles,
    pub source: PathBuf,
    pub segments: Vec<Segment>,
}

pub enum Event {
    Recognizing,
    Finished(Result<Recording, String>),
}

pub struct Job {
    cancel: Cancellation,
    events: Receiver<Event>,
}

impl Job {
    pub fn start(mut config: WhisperConfig, source: PathBuf) -> Result<Self, String> {
        let cancel = Cancellation::default();
        let worker_cancel = cancel.clone();
        let (send, events) = mpsc::channel();
        std::thread::Builder::new()
            .name("recorded-transcription".into())
            .spawn(move || {
                let result = (|| {
                    config.validate(&worker_cancel)?;
                    let mut recording = stage(&source, &config.temporary_root, &worker_cancel)?;
                    let _ = send.send(Event::Recognizing);
                    let report = config.recognize_json(&recording.source, recording.files.dir.path(), &worker_cancel)?;
                    recording.segments = parse_segments(&report)?;
                    if recording.segments.is_empty() {
                        return Err("no speech was recognized in this recording".into());
                    }
                    Ok(recording)
                })();
                let _ = send.send(Event::Finished(result));
            })
            .map_err(|e| format!("cannot start the transcription worker: {e}"))?;
        Ok(Self { cancel, events })
    }

    pub fn poll(&self) -> Option<Event> {
        match self.events.try_recv() {
            Ok(event) => Some(event),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Event::Finished(Err("the transcription worker stopped".into()))),
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        // The worker reaps its own process and removes its private files. The UI remains free
        // to close the dialog while file I/O or process shutdown is in progress.
        self.cancel.cancel();
    }
}

fn stage(source: &Path, cache: &Path, cancel: &Cancellation) -> Result<Recording, String> {
    let cancelled = || Err("voice operation cancelled".into());
    if cancel.is_cancelled() {
        return cancelled();
    }
    if !is_audio(source) {
        return Err("choose a WAV, FLAC, MP3 or Ogg audio file".into());
    }
    let metadata = source.metadata().map_err(|e| format!("cannot read the recording: {e}"))?;
    if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_RECORDING_BYTES {
        return Err("choose a nonempty recording no larger than 64 MiB".into());
    }
    let files = JobFiles::new(cache)?;
    let staged = files.dir.path().join(source.file_name().ok_or("the recording has no file name")?);
    let file = File::open(source).map_err(|e| format!("cannot open the recording: {e}"))?;
    let mut reader = file.take(MAX_RECORDING_BYTES + 1);
    let mut output = File::create(&staged).map_err(|e| format!("cannot stage the recording: {e}"))?;
    let mut buffer = [0; 64 * 1024];
    let mut size = 0;
    loop {
        if cancel.is_cancelled() {
            return cancelled();
        }
        let n = reader.read(&mut buffer).map_err(|e| format!("cannot read the recording: {e}"))?;
        if n == 0 {
            break;
        }
        size += n as u64;
        if size > MAX_RECORDING_BYTES {
            return Err("the recording exceeds 64 MiB".into());
        }
        output.write_all(&buffer[..n]).map_err(|e| format!("cannot stage the recording: {e}"))?;
    }
    if size == 0 {
        return Err("the recording is empty".into());
    }
    Ok(Recording { files, source: staged, segments: Vec::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_keeps_audio_bytes_and_cleans_up_after_review_or_cancellation() {
        let temp = tempfile::tempdir().expect("temporary files");
        let source = temp.path().join("interview.wav");
        let cache = temp.path().join("voice-cache");
        let wav = crate::audio::PcmAudio::new(vec![0; 16000]).expect("audio").wav();
        std::fs::write(&source, &wav).expect("source");
        let cancel = Cancellation::default();
        let recording = stage(&source, &cache, &cancel).expect("stage");
        let staged = recording.source.clone();
        assert_eq!(std::fs::read(&staged).expect("staged copy"), wav);
        drop(recording);
        assert!(!staged.exists());
        assert_eq!(std::fs::read(&source).expect("source"), wav);
        cancel.cancel();
        assert!(stage(&source, &cache, &cancel).is_err());
        assert_eq!(std::fs::read_dir(cache).expect("cache").count(), 0);
    }
}
