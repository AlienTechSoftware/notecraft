//! Insert > Record Audio and Record Video in the window (issue #261), and playing recordings
//! back.
//!
//! A recording is a file beside the page, named by the page and the time it began. A bar along
//! the bottom says it is recording, for how long, and how loud, with Pause, Resume and Stop. At
//! Stop, or when the microphone or camera fails, the link to the file goes under the paragraph the
//! caret was in when recording began, in one step Undo takes back, and what was recorded until
//! then is kept. Nothing about the page is lost when a recording fails.
//!
//! Paragraphs written on the page while it is being recorded are tied to the moment they were
//! written, with the page's Linked Notes (issue #522). The Linked Notes pane lists them, and opening
//! one plays the recording from that moment. Clicking a WAV recording's link plays it in NoteCraft;
//! a video opens in the system's player.

use super::NoteCraftApp;
use crate::cmdline::Command;
use craft_voice_runtime::player::Player;
use craft_voice_runtime::recorder::{Recorder, RecorderEvent};
use notecraft_model::linked::{Source, clock};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

/// What is being recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media {
    Audio,
    Video,
}

/// A video being recorded, part by part.
pub(super) struct Video {
    command: Command,
    /// The part being recorded now; `None` while paused.
    part: Option<crate::videorec::Part>,
    /// The parts already recorded.
    done: Vec<PathBuf>,
    /// The file the parts become.
    file: PathBuf,
    /// Seconds recorded in the parts done, and when the part now began.
    before: f64,
    since: Option<std::time::Instant>,
}

/// A recording in progress.
pub(super) struct Recording {
    media: Media,
    /// The page the recording belongs to, and the paragraph its link goes after.
    page: PathBuf,
    at: usize,
    /// `assets/<name>`, and the file.
    link: String,
    file: PathBuf,
    recorder: Option<Recorder>,
    video: Option<Video>,
    /// Whether sound is coming in, how loud, and how many seconds are recorded.
    listening: bool,
    paused: bool,
    level: f32,
    seconds: f64,
    problem: Option<String>,
    /// The page's body when paragraphs were last tied to the recording.
    base: Option<String>,
    /// A video's parts being stopped and joined, off the window's thread.
    closing: Option<Receiver<Result<Vec<PathBuf>, String>>>,
}

/// A recording being played.
pub(super) struct Playback {
    player: Player,
    /// The recording's name, as the bar shows it.
    name: String,
}

impl NoteCraftApp {
    /// Insert > Record Audio or Record Video: starts recording into a new file beside the page.
    pub fn start_recording(&mut self, media: Media) {
        if let Some(recording) = &self.recording {
            self.say(if recording.media == Media::Audio {
                crate::tl_id!("ui.recording_audio_already")
            } else {
                crate::tl_id!("ui.recording_video_already")
            });
            return;
        }
        let Some((page, at, title)) = self
            .editor
            .as_ref()
            .filter(|ed| ed.writable && !self.show_source)
            .map(|ed| (ed.dir.clone(), ed.caret.as_ref().map_or(ed.blocks.len(), |c| c.block + 1), ed.title.clone()))
        else {
            self.say(crate::tl_id!("ui.recording_needs_an_editable_page"));
            return;
        };
        let command = match media {
            Media::Audio => None,
            Media::Video => match crate::videorec::command(self.session.settings.get(crate::videorec::SETTING).as_deref()) {
                Ok(command) => Some(command),
                Err(why) => {
                    self.open_video_tool(Some(why));
                    return;
                }
            },
        };
        let stamp = notecraft_model::time::iso_now();
        let when: String = stamp.get(..16).unwrap_or(&stamp).replace('T', " ").replace(':', "-");
        let title = if title.trim().is_empty() { crate::tl_id!("ui.recording_untitled").to_string() } else { title };
        let extension = if media == Media::Audio { "wav" } else { "mkv" };
        let (link, file) = match notecraft_store::assets::reserve(&page, &format!("{title} {when}.{extension}")) {
            Ok(reserved) => reserved,
            Err(e) => {
                self.complain(&e.to_string());
                return;
            }
        };
        let mut recording = Recording {
            media,
            page,
            at,
            link,
            file: file.clone(),
            recorder: None,
            video: None,
            listening: false,
            paused: false,
            level: 0.0,
            seconds: 0.0,
            problem: None,
            base: self.editor.as_ref().map(|ed| ed.saved_body.clone()),
            closing: None,
        };
        match command {
            None => match Recorder::start(self.session.settings.get("voice_device").filter(|d| !d.is_empty()), &file) {
                Ok(recorder) => recording.recorder = Some(recorder),
                Err(why) => {
                    self.complain(&crate::i18n::format_message_id("ui.recording_cannot_start", &[("error", &why)]));
                    return;
                }
            },
            Some(command) => match crate::videorec::Part::start(&command, &file) {
                Ok(part) => {
                    recording.listening = true;
                    recording.video =
                        Some(Video { command, part: Some(part), done: Vec::new(), file, before: 0.0, since: Some(std::time::Instant::now()) });
                }
                Err(why) => {
                    self.open_video_tool(Some(why));
                    return;
                }
            },
        }
        self.recording = Some(recording);
        self.say(if media == Media::Audio { crate::tl_id!("ui.recording_audio_started") } else { crate::tl_id!("ui.recording_video_started") });
    }

    /// Whether something is being recorded.
    pub fn recording_media(&self) -> Option<Media> {
        self.recording.as_ref().map(|r| r.media)
    }

    /// Pauses or resumes the recording.
    pub fn pause_recording(&mut self, pause: bool) {
        if self.recording.as_ref().is_none_or(|r| r.closing.is_some()) {
            return;
        }
        self.tie_recording();
        let Some(recording) = self.recording.as_mut() else { return };
        recording.paused = pause;
        if let Some(recorder) = &recording.recorder {
            if pause {
                recorder.pause()
            } else {
                recorder.resume()
            }
            return;
        }
        let Some(video) = recording.video.as_mut() else { return };
        if pause {
            if let Some(part) = video.part.take() {
                video.before += video.since.take().map_or(0.0, |s| s.elapsed().as_secs_f64());
                video.done.push(part.stop());
            }
            recording.listening = false;
        } else if video.part.is_none() {
            let next = part_file(&video.file, video.done.len() + 1);
            match crate::videorec::Part::start(&video.command, &next) {
                Ok(part) => {
                    video.part = Some(part);
                    video.since = Some(std::time::Instant::now());
                    recording.listening = true;
                }
                Err(why) => {
                    recording.paused = true;
                    recording.problem = Some(why);
                }
            }
        }
    }

    /// Stops recording. The link goes in the page once the file is closed.
    pub fn stop_recording(&mut self) {
        self.tie_recording();
        let Some(recording) = self.recording.as_mut().filter(|r| r.closing.is_none()) else { return };
        if let Some(recorder) = &recording.recorder {
            recorder.stop();
            return;
        }
        let Some(video) = recording.video.as_mut() else { return };
        if let Some(part) = video.part.take() {
            video.before += video.since.take().map_or(0.0, |s| s.elapsed().as_secs_f64());
            video.done.push(PathBuf::new());
            let (tell, closing) = std::sync::mpsc::channel();
            let mut parts = std::mem::take(&mut video.done);
            let (command, file) = (video.command.clone(), video.file.clone());
            std::thread::spawn(move || {
                let last = part.stop();
                if let Some(slot) = parts.last_mut() {
                    *slot = last;
                }
                let _ = tell.send(Ok(join_parts(&command, parts, &file)));
            });
            recording.closing = Some(closing);
        } else {
            let parts = join_parts(&video.command, std::mem::take(&mut video.done), &video.file);
            self.finish_recording(Ok(parts));
        }
    }

    /// Ends the recording at once and puts it in the page, as the window closes: nothing that was
    /// recorded is lost to closing.
    pub fn end_recording_now(&mut self) {
        self.tie_recording();
        let Some(recording) = self.recording.as_mut() else { return };
        if let Some(recorder) = recording.recorder.take() {
            recording.seconds = recorder.seconds();
            // Dropping the recorder waits for its file to be closed.
            drop(recorder);
            let file = recording.file.clone();
            self.finish_recording(Ok(vec![file]));
        } else if let Some(mut video) = recording.video.take() {
            if let Some(part) = video.part.take() {
                video.done.push(part.stop());
            }
            let parts = join_parts(&video.command, video.done, &video.file);
            self.finish_recording(Ok(parts));
        } else if let Some(closing) = recording.closing.take() {
            let done = closing.recv().unwrap_or_else(|e| Err(e.to_string()));
            self.finish_recording(done);
        }
    }

    /// Reads what the recorder has done since the last frame.
    pub(super) fn poll_recording(&mut self) {
        let Some(recording) = self.recording.as_mut() else { return };
        if let Some(recorder) = recording.recorder.as_mut() {
            let events = recorder.poll();
            recording.seconds = recorder.seconds();
            self.take_recording_events(events);
        } else if let Some(video) = recording.video.as_mut() {
            recording.seconds = video.before + video.since.map_or(0.0, |s| s.elapsed().as_secs_f64());
            if let Some(why) = video.part.as_mut().and_then(|part| part.ended()) {
                // The camera or the recorder stopped by itself: what it recorded is kept.
                recording.problem = Some(why);
                self.stop_recording();
            }
        }
        if let Some(done) = self.recording.as_ref().and_then(|r| r.closing.as_ref()).and_then(|c| c.try_recv().ok()) {
            self.finish_recording(done);
            return;
        }
        self.tie_recording();
    }

    /// Acts on what the audio recorder said.
    fn take_recording_events(&mut self, events: Vec<RecorderEvent>) {
        for event in events {
            let Some(recording) = self.recording.as_mut() else { return };
            match event {
                RecorderEvent::Listening => recording.listening = true,
                RecorderEvent::Level(level) => recording.level = level,
                RecorderEvent::Paused => {
                    recording.listening = false;
                    recording.level = 0.0;
                }
                RecorderEvent::Error(why) => recording.problem = Some(why),
                RecorderEvent::Finished { seconds } => {
                    recording.seconds = seconds;
                    let file = recording.file.clone();
                    self.finish_recording(Ok(vec![file]));
                }
            }
        }
    }

    /// Puts the recording's files in the page, or says why there are none.
    fn finish_recording(&mut self, files: Result<Vec<PathBuf>, String>) {
        self.tie_recording();
        let Some(recording) = self.recording.take() else { return };
        let files: Vec<PathBuf> = match files {
            Ok(files) => files.into_iter().filter(|f| has_content(f)).collect(),
            Err(why) => {
                self.complain(&why);
                Vec::new()
            }
        };
        // An empty file is nothing recorded: it does not stay beside the page.
        if !has_content(&recording.file) {
            let _ = std::fs::remove_file(&recording.file);
        }
        if files.is_empty() {
            let why = recording.problem.unwrap_or_else(|| crate::tl_id!("ui.recording_nothing").to_string());
            self.complain(&crate::i18n::format_message_id("ui.recording_nothing_kept", &[("error", &why)]));
            return;
        }
        let links: Vec<String> = files
            .iter()
            .filter_map(|f| f.file_name().map(|n| n.to_string_lossy().into_owned()))
            .inspect(|name| {
                let _ = notecraft_store::assets::ensure_icon(&recording.page, name);
            })
            .map(|name| format!("assets/{name}"))
            .collect();
        let inserted = self.insert_recording_links(&recording.page, recording.at, &links);
        let length = clock(recording.seconds);
        let name = links.first().map(|l| l.trim_start_matches("assets/").to_string()).unwrap_or_default();
        match (&recording.problem, inserted) {
            (Some(why), _) => self.complain(&crate::i18n::format_message_id("ui.recording_stopped_by_error", &[("error", why), ("length", &length)])),
            (None, true) => self.say(crate::i18n::format_message_id("ui.recording_saved", &[("name", &name), ("length", &length)])),
            (None, false) => self.complain(&crate::i18n::format_message_id("ui.recording_saved_page_changed", &[("name", &name)])),
        }
    }

    /// Puts a line linking each recording file in the page, after paragraph `at`. `false` when the
    /// page is no longer open: the files are still beside it.
    fn insert_recording_links(&mut self, page: &Path, at: usize, links: &[String]) -> bool {
        if self.editor.as_ref().map(|ed| ed.dir.as_path()) != Some(page) || self.page_conflict {
            return false;
        }
        self.read_pictures(page);
        let Some(ed) = self.editor.as_mut() else { return false };
        Self::remember_step(ed);
        let at = at.min(ed.blocks.len());
        for (n, link) in links.iter().enumerate() {
            let name = link.trim_start_matches("assets/").to_string();
            let span = notecraft_formats::markdown::Span { text: name, link: Some(link.clone()), ..Default::default() };
            ed.blocks.insert(at + n, notecraft_formats::markdown::Block::Paragraph(vec![span], Vec::new()));
        }
        let marks = ed.blocks_inserted(at, links.len());
        ed.rebuild_body();
        Self::mark_dirty_from_blocks(ed);
        ed.attachments = notecraft_store::assets::list(page);
        Self::remember_edit(ed);
        self.save_block_marks(marks);
        true
    }

    /// Ties the paragraphs written on the recording's page since last time to the moment now in
    /// the recording, once the page is saved.
    fn tie_recording(&mut self) {
        let Some(recording) = self.recording.as_ref() else { return };
        let Some(ed) = self.editor.as_ref().filter(|ed| ed.dir == recording.page) else { return };
        if self.page_conflict || self.saver.busy() || ed.saving.is_some() {
            return;
        }
        let saved = ed.saved_body.clone();
        let Some(base) = recording.base.clone() else {
            if let Some(r) = self.recording.as_mut() {
                r.base = Some(saved);
            }
            return;
        };
        if base == saved {
            return;
        }
        let source = Source::recording(&recording.link, recording.seconds);
        let page = recording.page.clone();
        match notecraft_store::paragraphs::link_written(&page, &base, &source) {
            Ok(tied) if tied > 0 => {
                self.page_revision = crate::windows::Revision::read(&page).ok();
                self.linked_paragraphs_changed();
            }
            Ok(_) => {}
            Err(e) => log::warn!("recording links: {e}"),
        }
        if let Some(r) = self.recording.as_mut() {
            r.base = Some(saved);
        }
    }

    /// Plays the recording at `link` beside the open page from `seconds`. `false` when it cannot
    /// be played here, and says why.
    pub fn play_recording(&mut self, file: &Path, seconds: f64) -> bool {
        match Player::open(file) {
            Ok(player) => {
                player.seek(seconds);
                player.play();
                let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                self.say(crate::i18n::format_message_id("ui.playing_recording", &[("name", &name), ("time", &clock(seconds))]));
                self.playback = Some(Playback { player, name });
                true
            }
            Err(why) => {
                self.complain(&crate::i18n::format_message_id("ui.recording_cannot_play", &[("error", &why)]));
                false
            }
        }
    }

    /// Plays a moment of a recording a paragraph was written at.
    pub(super) fn play_recording_moment(&mut self, source: &Source) {
        let Some((link, seconds)) = source.recording_moment() else { return };
        let Some(page) = self.editor.as_ref().map(|ed| ed.dir.clone()) else { return };
        let file = page.join(link);
        if !file.is_file() || link.contains("..") {
            self.complain(crate::tl_id!("ui.recording_missing"));
            return;
        }
        self.play_recording(&file, seconds);
    }

    /// Opens Insert > Record Video's recording command, saying first what went wrong, if anything.
    pub fn open_video_tool(&mut self, problem: Option<String>) {
        let command = self.session.settings.get(crate::videorec::SETTING).unwrap_or_default();
        self.dialog = Some(super::Dialog::VideoTool { command, problem, first: true });
    }

    /// The bars along the bottom: the recording's while recording, the player's while playing.
    pub(super) fn recording_bars(&mut self, ui: &mut egui::Ui) {
        self.poll_recording();
        let tokens = self.tokens;
        if let Some(recording) = self.recording.as_ref() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            let (mut pause, mut resume, mut stop) = (false, false, false);
            let closing = recording.closing.is_some();
            egui::Panel::bottom("recording").show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                    let live = recording.listening && !recording.paused;
                    let colour = if live { egui::Color32::from_rgb(214, 48, 49) } else { tokens.muted };
                    ui.painter().circle_filled(dot.center(), if live { 5.0 } else { 3.0 }, colour);
                    let what = match (recording.media, closing, recording.paused, recording.listening) {
                        (_, true, _, _) => crate::tl_id!("ui.recording_saving"),
                        (_, _, true, _) => crate::tl_id!("ui.recording_paused"),
                        (Media::Audio, _, _, false) => crate::tl_id!("ui.recording_opening_microphone"),
                        (Media::Audio, _, _, true) => crate::tl_id!("ui.recording_audio_now"),
                        (Media::Video, _, _, _) => crate::tl_id!("ui.recording_video_now"),
                    };
                    ui.label(egui::RichText::new(what).strong());
                    ui.label(egui::RichText::new(clock(recording.seconds)).monospace());
                    if recording.media == Media::Audio {
                        let (bar, _) = ui.allocate_exact_size(egui::vec2(80.0, 8.0), egui::Sense::hover());
                        ui.painter().rect_filled(bar, 3.0, tokens.panel);
                        let mut filled = bar;
                        filled.set_width(bar.width() * recording.level.clamp(0.0, 1.0));
                        ui.painter().rect_filled(filled, 3.0, tokens.accent);
                    }
                    ui.add_enabled_ui(!closing, |ui| {
                        if recording.paused {
                            resume = ui.button(crate::tl_id!("ui.recording_resume")).clicked();
                        } else {
                            pause = ui.button(crate::tl_id!("ui.recording_pause")).clicked();
                        }
                        stop = ui.button(crate::tl_id!("ui.recording_stop")).clicked();
                    });
                    if let Some(problem) = &recording.problem {
                        ui.colored_label(tokens.warn, problem);
                    }
                });
            });
            if pause {
                self.pause_recording(true);
            }
            if resume {
                self.pause_recording(false);
            }
            if stop {
                self.stop_recording();
            }
        }
        if let Some(playback) = self.playback.as_ref() {
            let (mut toggle, mut close, mut seek) = (false, false, None);
            let (position, duration, playing) = (playback.player.position(), playback.player.duration(), playback.player.playing());
            if playing {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
            egui::Panel::bottom("playback").show(ui, |ui| {
                ui.horizontal(|ui| {
                    let label = if playing { crate::tl_id!("ui.playback_pause") } else { crate::tl_id!("ui.playback_play") };
                    toggle = ui.button(label).clicked();
                    ui.label(&playback.name);
                    let mut at = position;
                    let slider = ui.add(egui::Slider::new(&mut at, 0.0..=duration.max(0.1)).show_value(false));
                    if slider.changed() {
                        seek = Some(at);
                    }
                    ui.label(egui::RichText::new(format!("{} / {}", clock(position), clock(duration))).monospace());
                    close = ui.button(crate::tl_id!("ui.close")).clicked();
                });
            });
            if let Some(at) = seek {
                playback.player.seek(at);
            }
            if toggle {
                if playing { playback.player.pause() } else { playback.player.play() }
            }
            if close {
                self.playback = None;
            }
        }
    }

    /// Recording and playback for `ui.inspect`.
    pub(super) fn recording_state(&self) -> Value {
        json!({
            "recording": self.recording.as_ref().map(|r| json!({
                "media": if r.media == Media::Audio { "audio" } else { "video" },
                "link": r.link,
                "listening": r.listening,
                "paused": r.paused,
                "seconds": (r.seconds * 10.0).round() / 10.0,
                "problem": r.problem,
                "saving": r.closing.is_some(),
            })),
            "playback": self.playback.as_ref().map(|p| json!({
                "name": p.name,
                "playing": p.player.playing(),
                "position": (p.player.position() * 10.0).round() / 10.0,
                "duration": (p.player.duration() * 10.0).round() / 10.0,
            })),
        })
    }
}

/// Whether a recording file holds anything: a WAV file with sound after its header, or another
/// file with anything in it.
fn has_content(file: &Path) -> bool {
    let size = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
    let wav = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav"));
    if wav { size > 44 } else { size > 0 }
}

/// The file of part `n` (from 1) of a video: the video's own name for the first.
fn part_file(file: &Path, n: usize) -> PathBuf {
    if n <= 1 {
        return file.to_path_buf();
    }
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let extension = file.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    file.with_file_name(format!("{stem}-part-{n}{extension}"))
}

/// The files a video ends as: its parts joined into one by FFmpeg, or else each part.
fn join_parts(command: &Command, parts: Vec<PathBuf>, file: &Path) -> Vec<PathBuf> {
    let parts: Vec<PathBuf> = parts.into_iter().filter(|p| has_content(p)).collect();
    if parts.len() < 2 || !command.is_ffmpeg() {
        return parts;
    }
    let joined = file.with_file_name(format!(
        "{}-joined.{}",
        file.file_stem().unwrap_or_default().to_string_lossy(),
        file.extension().unwrap_or_default().to_string_lossy()
    ));
    match crate::videorec::join(&command.program, &parts, &joined) {
        Ok(()) => {
            for part in &parts {
                let _ = std::fs::remove_file(part);
            }
            if std::fs::rename(&joined, file).is_ok() { vec![file.to_path_buf()] } else { vec![joined] }
        }
        Err(_) => parts,
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::{Media, Recording, Source, part_file};
    use craft_voice_runtime::recorder::RecorderEvent;
    use craft_voice_runtime::wav::WavWriter;
    use notecraft_model::linked::Kind;
    use notecraft_store::{Settings, testing::TempDir};

    fn app(format: PageFormat) -> (TempDir, NoteCraftApp, PathBuf) {
        let t = TempDir::new("recording");
        let settings = Settings::at(t.path().join("settings.toml"));
        settings.set("privacy_welcome_seen", "true").expect("privacy preference");
        settings.set("pressure_unavailable_never", "true").expect("test preference");
        let mut session = Session::new(&t.path().join("notebooks"), settings).expect("session");
        session.run("notebook.create", &params(&[("name", "Lectures"), ("format", format.id())])).expect("notebook");
        let body = if format == PageFormat::Html { "<p>Agenda</p>\n<p>Last</p>\n" } else { "Agenda\n\nLast\n" };
        session.run("page.save", &params(&[("path", "lectures/new-section-1/untitled-page"), ("body", body)])).expect("page");
        let page = t.path().join("notebooks/lectures/new-section-1/untitled-page");
        let mut app = NoteCraftApp::new(session);
        app.open_page(&page);
        let ed = app.editor.as_mut().expect("editor");
        ed.caret = Some(pageedit::Caret { block: 0, text: pageedit::caret_text(&ed.blocks[0]), selection: (0, 0), ..Default::default() });
        (t, app, page)
    }

    /// A recording in progress as the recorder would leave it, writing a real WAV file: what the
    /// microphone is, here, is the samples given.
    fn recording(page: &Path, at: usize, name: &str, samples: usize) -> Recording {
        let (link, file) = notecraft_store::assets::reserve(page, name).expect("reserve");
        let mut writer = WavWriter::create(&file, 16000).expect("wav");
        writer.write(&vec![0.2; samples]).expect("samples");
        writer.finish().expect("finish");
        Recording {
            media: Media::Audio,
            page: page.to_path_buf(),
            at,
            link,
            file,
            recorder: None,
            video: None,
            listening: true,
            paused: false,
            level: 0.0,
            seconds: samples as f64 / 16000.0,
            problem: None,
            base: None,
            closing: None,
        }
    }

    /// Issue #261: at Stop the link to the recording goes under the paragraph the caret was in, in
    /// both formats, as one step Undo takes back, and the file is kept beside the page.
    #[test]
    fn a_finished_recording_is_linked_under_the_caret_and_undone_in_one_step() {
        for format in PageFormat::ALL {
            let (_t, mut app, page) = app(format);
            let before = app.editor.as_ref().expect("editor").blocks.clone();
            app.recording = Some(recording(&page, 1, "Lecture.wav", 32000));
            app.take_recording_events(vec![RecorderEvent::Listening, RecorderEvent::Finished { seconds: 2.0 }]);
            assert!(app.recording.is_none());
            let blocks = app.editor.as_ref().expect("editor").blocks.clone();
            assert_eq!(blocks.len(), before.len() + 1);
            let notecraft_formats::Block::Paragraph(spans, _) = &blocks[1] else { panic!("{format:?}: a link line, got {:?}", blocks[1]) };
            assert_eq!(spans[0].link.as_deref(), Some("assets/Lecture.wav"));
            assert!(page.join("assets/Lecture.wav").is_file());
            assert!(app.status.contains("Lecture.wav") && app.status.contains("0:02"), "{}", app.status);
            app.undo();
            assert_eq!(app.editor.as_ref().expect("editor").blocks, before, "{format:?}: one Undo");
            assert!(page.join("assets/Lecture.wav").is_file(), "the recording stays beside the page");
        }
    }

    /// Issue #261: a microphone that fails keeps what was recorded and says why; one that fails
    /// before any sound leaves no empty file and no link, and the page as it was.
    #[test]
    fn a_failed_recording_keeps_what_was_heard_and_leaves_nothing_when_nothing_was() {
        let (_t, mut app, page) = app(PageFormat::Cmgfm);
        app.recording = Some(recording(&page, 1, "Kept.wav", 8000));
        app.take_recording_events(vec![RecorderEvent::Error("microphone disconnected".into()), RecorderEvent::Finished { seconds: 0.5 }]);
        assert!(app.body().unwrap_or_default().contains("assets/Kept.wav"), "what was heard is linked");
        assert!(app.status.contains("microphone disconnected"), "{}", app.status);

        let before = app.editor.as_ref().expect("editor").blocks.clone();
        app.recording = Some(recording(&page, 1, "Empty.wav", 0));
        app.take_recording_events(vec![RecorderEvent::Error("no matching input device".into()), RecorderEvent::Finished { seconds: 0.0 }]);
        assert_eq!(app.editor.as_ref().expect("editor").blocks, before, "nothing recorded, nothing changed");
        assert!(!page.join("assets/Empty.wav").exists(), "no empty file is left");
        assert!(app.status.contains("no matching input device"), "{}", app.status);
    }

    /// Issue #261: a paragraph written while recording is tied to the moment it was written, and
    /// is listed with that moment as its source.
    #[test]
    fn notes_written_while_recording_are_tied_to_their_moment() {
        for format in PageFormat::ALL {
            let (_t, mut app, page) = app(format);
            let mut live = recording(&page, 1, "Talk.wav", 16000);
            live.base = app.editor.as_ref().map(|ed| ed.saved_body.clone());
            live.seconds = 75.25;
            app.recording = Some(live);
            let body = if format == PageFormat::Html {
                "<p>Agenda</p>\n<p>Last</p>\n<p>Budget is approved</p>\n"
            } else {
                "Agenda\n\nLast\n\nBudget is approved\n"
            };
            app.session.run("page.save", &params(&[("path", &path_str(&page)), ("body", body)])).expect("save");
            app.open_page(&page);
            app.tie_recording();
            let linked = notecraft_store::paragraphs::linked_paragraphs(&page).expect("linked");
            let tied = linked.iter().find(|p| p.source.kind == Kind::Recording).unwrap_or_else(|| panic!("{format:?}: {linked:?}"));
            assert_eq!(tied.source.recording_moment(), Some(("assets/Talk.wav", 75.2)), "{format:?}");
            assert_eq!(tied.block, 2, "the paragraph written, not the ones before");
        }
    }

    /// Issue #261: opening a note's moment whose recording is gone says so, and a recording
    /// that cannot be played here says why; neither leaves a player open.
    #[test]
    fn a_missing_or_unplayable_recording_says_why() {
        let (_t, mut app, page) = app(PageFormat::Html);
        app.play_recording_moment(&Source::recording("assets/Gone.wav", 3.0));
        assert!(app.playback.is_none());
        assert!(app.status.contains("no longer beside the page"), "{}", app.status);
        let (_, file) = notecraft_store::assets::reserve(&page, "Broken.wav").expect("reserve");
        std::fs::write(&file, b"not a recording").expect("write");
        assert!(!app.play_recording(&file, 0.0));
        assert!(app.playback.is_none());
        assert!(app.status.contains("cannot be played here"), "{}", app.status);
    }

    #[test]
    fn a_videos_later_parts_are_numbered_after_its_name() {
        let file = Path::new("/notes/assets/Talk 2026-12-03 10-00.mkv");
        assert_eq!(part_file(file, 1), file);
        assert_eq!(part_file(file, 3), Path::new("/notes/assets/Talk 2026-12-03 10-00-part-3.mkv"));
    }
}
