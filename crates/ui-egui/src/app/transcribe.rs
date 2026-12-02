//! Insert reviewed text from an explicitly selected local audio file.

use super::*;
use craft_voice_runtime::recorded::{AUDIO_EXTENSIONS, Event, Job, Recording, is_audio};
use craft_voice_runtime::{WhisperConfig, whisper::Segment};

pub(super) struct Review {
    page: PathBuf,
    assets: Vec<String>,
    source: Option<PathBuf>,
    existing: Option<String>,
    executable: String,
    model: String,
    language: String,
    cache: PathBuf,
    job: Option<Job>,
    recognizing: bool,
    recording: Option<Recording>,
    error: Option<String>,
}

enum Action {
    Start,
    Insert,
    Cancel,
    ChooseSource,
    ChooseExecutable,
    ChooseModel,
}

impl Review {
    fn new(page: PathBuf, settings: &notecraft_store::Settings, cache: PathBuf) -> Self {
        let assets = notecraft_store::assets::list(&page).into_iter().map(|(name, _)| name).filter(|name| is_audio(Path::new(name))).collect();
        Self {
            page,
            assets,
            source: None,
            existing: None,
            executable: settings.get("voice_executable").unwrap_or_default(),
            model: settings.get("voice_model").unwrap_or_default(),
            language: settings.get("voice_language").unwrap_or_else(|| "auto".into()),
            cache,
            job: None,
            recognizing: false,
            recording: None,
            error: None,
        }
    }

    fn attachment(&mut self, name: String) {
        self.source = Some(self.page.join("assets").join(&name));
        self.existing = Some(name);
    }

    fn start(&mut self) -> Result<(), String> {
        let source = self.source.clone().ok_or_else(|| crate::tl_id!("transcribe.choose_audio").to_owned())?;
        let mut config = WhisperConfig::new(PathBuf::from(&self.executable), PathBuf::from(&self.model), self.cache.clone());
        config.language = self.language.trim().into();
        config.timeout = Duration::from_secs(30 * 60);
        self.job = Some(Job::start(config, source)?);
        self.recognizing = false;
        Ok(())
    }

    fn poll(&mut self, ctx: &Context) {
        match self.job.as_ref().and_then(Job::poll) {
            Some(Event::Recognizing) => self.recognizing = true,
            Some(Event::Finished(result)) => {
                self.job = None;
                match result {
                    Ok(recording) => self.recording = Some(recording),
                    Err(error) => self.error = Some(error),
                }
            }
            None => {}
        }
        if self.job.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn show(&mut self, ctx: &Context, tokens: &Tokens) -> Option<Action> {
        self.poll(ctx);
        let mut action = None;
        let modal = egui::Modal::new(egui::Id::new("recorded-transcription")).frame(modal_frame(tokens)).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 40.0).clamp(212.0, 490.0));
            modal_title(ui, tokens, crate::tl_id!("transcribe.title"));
            let mut controls = Vec::new();
            let mut confirm = None;
            if self.job.is_some() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(if self.recognizing { crate::tl_id!("transcribe.recognizing") } else { crate::tl_id!("transcribe.preparing") });
                });
            } else if let Some(recording) = self.recording.as_mut() {
                ui.label(crate::tl_id!("transcribe.review"));
                egui::ScrollArea::vertical().max_height((ctx.content_rect().height() - 180.0).clamp(100.0, 320.0)).show(ui, |ui| {
                    for segment in &mut recording.segments {
                        let title = segment.range_ms.map_or_else(|| crate::tl_id!("transcribe.time_unavailable").into(), range_label);
                        let label = ui.label(title).id;
                        controls.push(
                            ui.add(egui::TextEdit::multiline(&mut segment.text).desired_width(f32::INFINITY).desired_rows(2)).labelled_by(label),
                        );
                    }
                });
                confirm = Some((crate::tl_id!("ui.insert"), Action::Insert));
            } else {
                ui.label(crate::tl_id!("transcribe.local_requirements"));
                ui.label(crate::tl_id!("transcribe.page_audio"));
                if self.assets.is_empty() {
                    ui.label(crate::tl_id!("transcribe.no_audio"));
                }
                let mut selected = None;
                egui::ScrollArea::vertical().max_height(95.0).show(ui, |ui| {
                    for name in &self.assets {
                        let row = ui.selectable_label(self.existing.as_ref() == Some(name), name);
                        if row.clicked() {
                            selected = Some(name.clone());
                        }
                        controls.push(row);
                    }
                });
                if let Some(name) = selected {
                    self.attachment(name);
                }
                let browse = modal_button(ui, tokens, crate::tl_id!("transcribe.browse_audio"), false);
                if browse.clicked() {
                    action = Some(Action::ChooseSource);
                }
                controls.push(browse);
                if let Some(name) = self.source.as_ref().and_then(|p| p.file_name()) {
                    ui.label(name.to_string_lossy());
                }
                let executable = ui.label(crate::tl_id!("voice.recognizer_program_whisper_cli_eb53d9da")).id;
                controls.push(ui.add(egui::TextEdit::singleline(&mut self.executable).desired_width(f32::INFINITY)).labelled_by(executable));
                let browse = modal_button(ui, tokens, crate::tl_id!("transcribe.choose_recognizer"), false);
                if browse.clicked() {
                    action = Some(Action::ChooseExecutable);
                }
                controls.push(browse);
                let model = ui.label(crate::tl_id!("voice.speech_model_3c5f0bfe")).id;
                controls.push(ui.add(egui::TextEdit::singleline(&mut self.model).desired_width(f32::INFINITY)).labelled_by(model));
                let browse = modal_button(ui, tokens, crate::tl_id!("transcribe.choose_model"), false);
                if browse.clicked() {
                    action = Some(Action::ChooseModel);
                }
                controls.push(browse);
                let language = ui.label(crate::tl_id!("transcribe.language")).id;
                controls.push(ui.add(egui::TextEdit::singleline(&mut self.language).desired_width(90.0)).labelled_by(language));
                confirm = Some((crate::tl_id!("transcribe.start"), Action::Start));
            }
            if let Some(error) = &self.error {
                ui.colored_label(tokens.warn, error);
            }
            ui.horizontal(|ui| {
                let cancel = modal_button(ui, tokens, crate::tl_id!("ui.cancel"), false);
                if cancel.clicked() {
                    action = Some(Action::Cancel);
                }
                controls.push(cancel);
                if let Some((label, next)) = confirm {
                    let ok = modal_button(ui, tokens, label, true);
                    if ok.clicked() {
                        action = Some(next);
                    }
                    controls.push(ok);
                }
            });
            if let Some(first) = controls.first() {
                hold_modal_focus(first, &controls.iter().collect::<Vec<_>>());
            }
        });
        if modal.should_close() { Some(Action::Cancel) } else { action }
    }
}

fn timestamp(ms: u64) -> String {
    let seconds = ms / 1000;
    format!("{:02}:{:02}:{:02}.{:03}", seconds / 3600, seconds / 60 % 60, seconds % 60, ms % 1000)
}

fn range_label((start, end): (u64, u64)) -> String {
    format!("{} - {}", timestamp(start), timestamp(end))
}

fn reviewed_text(segments: &[Segment]) -> String {
    segments
        .iter()
        .filter_map(|segment| {
            let words = segment.text.trim();
            (!words.is_empty()).then(|| match segment.range_ms {
                Some(range) => format!("[{}] {words}", range_label(range)),
                None => words.into(),
            })
        })
        .collect::<Vec<_>>()
        .join("\n")
}

impl NoteCraftApp {
    pub(super) fn open_transcription(&mut self) {
        let Some(ed) = self.editor.as_ref().filter(|ed| ed.writable && !self.show_source) else {
            self.say(crate::tl_id!("transcribe.editable_page"));
            return;
        };
        match voice_cache_root(&self.session) {
            Ok(cache) => self.dialog = Some(Dialog::Transcribe(Box::new(Review::new(ed.dir.clone(), &self.session.settings, cache)))),
            Err(error) => self.say(error),
        }
    }

    pub(super) fn transcribe_dialog(&mut self, ctx: &Context, dialog: &mut Review) -> bool {
        let Some(action) = dialog.show(ctx, &self.tokens) else { return true };
        match action {
            Action::Cancel => return false,
            Action::ChooseSource => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title(crate::tl_id!("transcribe.browse_audio"))
                    .add_filter(crate::tl_id!("transcribe.audio_files"), AUDIO_EXTENSIONS)
                    .pick_file()
                {
                    dialog.source = Some(path);
                    dialog.existing = None;
                }
            }
            Action::ChooseExecutable => {
                if let Some(path) = rfd::FileDialog::new().set_title(crate::tl_id!("transcribe.choose_recognizer")).pick_file() {
                    dialog.executable = path.to_string_lossy().into_owned();
                }
            }
            Action::ChooseModel => {
                if let Some(path) = rfd::FileDialog::new().set_title(crate::tl_id!("transcribe.choose_model")).pick_file() {
                    dialog.model = path.to_string_lossy().into_owned();
                }
            }
            Action::Start => dialog.error = dialog.start().err(),
            Action::Insert => match self.insert_recording(dialog) {
                Ok(()) => return false,
                Err(error) => dialog.error = Some(error),
            },
        }
        true
    }

    fn insert_recording(&mut self, dialog: &Review) -> Result<(), String> {
        let recording = dialog.recording.as_ref().ok_or(crate::tl_id!("transcribe.no_transcript"))?;
        self.insert_reviewed_audio(&dialog.page, &recording.source, dialog.existing.as_deref(), &recording.segments)
    }

    fn insert_reviewed_audio(&mut self, page: &Path, source: &Path, existing: Option<&str>, segments: &[Segment]) -> Result<(), String> {
        let source = source.to_str().ok_or(crate::tl_id!("transcribe.invalid_path"))?;
        if self.page_conflict || self.show_source || self.editor.as_ref().is_none_or(|ed| !ed.writable || ed.dir != page) {
            return Err(crate::tl_id!("transcribe.page_changed").into());
        }
        let mut parameters = params(&[("path", &path_str(page)), ("source", source), ("text", &reviewed_text(segments))]);
        if let Some(name) = existing {
            parameters.insert("existing".into(), name.into());
        }
        self.take_saves(true);
        let result = self.run_recording("page.transcript", &parameters).map_err(|e| e.to_string())?;
        let Output::Text(snippet) = result else { return Err(crate::tl_id!("transcribe.no_transcript").into()) };
        crate::fscache::forget_all();
        self.insert_in_own_container(&snippet);
        self.say(crate::tl_id!("transcribe.inserted"));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reviewed_recording_survives_save_reopen_and_editor_history_in_both_formats() {
        for format in PageFormat::ALL {
            let temp = notecraft_store::testing::TempDir::new("transcript-insertion");
            let settings = notecraft_store::Settings::at(temp.path().join("settings.toml"));
            settings.set("privacy_welcome_seen", "true").expect("setup");
            let mut session = Session::new(&temp.path().join("notebooks"), settings).expect("notebooks");
            session.run("notebook.create", &params(&[("name", "Audio"), ("format", format.id())])).expect("notebook");
            let page = session.root().join("audio/new-section-1/untitled-page");
            let mut app = NoteCraftApp::new(session);
            app.open_page(&page);
            let before = app.editor.as_ref().expect("page").blocks.clone();
            let source = temp.path().join("Meeting.wav");
            let wav = craft_voice_runtime::audio::PcmAudio::new(vec![0; 16000]).expect("audio").wav();
            std::fs::write(&source, &wav).expect("source");
            let segments = [
                Segment { text: "Edited <words> *with markup*".into(), range_ms: Some((250, 1800)) },
                Segment { text: "Unstamped words".into(), range_ms: None },
            ];
            app.insert_reviewed_audio(&page, &source, None, &segments).expect("insert approved review");
            let after = app.editor.as_ref().expect("page").blocks.clone();
            assert_eq!(after.len(), before.len() + 3);
            assert_eq!(std::fs::read(page.join("assets/Meeting.wav")).expect("original audio"), wav);
            app.undo();
            assert_eq!(app.editor.as_ref().expect("page").blocks, before);
            assert!(page.join("assets/Meeting.wav").is_file(), "undo must leave the audio recoverable");
            app.redo();
            assert_eq!(app.editor.as_ref().expect("page").blocks, after);
            app.save_now();
            let saved = notecraft_store::page::load_page(&page).expect("saved");
            assert_eq!(notecraft_formats::boxes::read(format, &saved.body).0, after);
            let notecraft_formats::Block::Paragraph(spans, _) = &after[before.len()] else { panic!("source link") };
            assert_eq!(spans[0].link.as_deref(), Some("assets/Meeting.wav"));
            assert_eq!(pageedit::caret_text(&after[before.len() + 1]), "[00:00:00.250 - 00:00:01.800] Edited <words> *with markup*");
            let mut reopened = NoteCraftApp::new(Session::new(app.session.root(), app.session.settings.clone()).expect("session"));
            reopened.open_page(&page);
            assert_eq!(reopened.editor.as_ref().expect("reopened").blocks, after);
            reopened.insert_reviewed_audio(&page, &source, Some("Meeting.wav"), &segments).expect("reused page attachment");
            assert_eq!(notecraft_store::assets::list(&page), [("Meeting.wav".into(), wav.len() as u64)]);
        }
    }

    #[test]
    fn review_keeps_source_timing_and_skips_empty_edits() {
        let segments = [
            Segment { text: "First words".into(), range_ms: Some((1520, 5321)) },
            Segment { text: "Edited words".into(), range_ms: None },
            Segment { text: " ".into(), range_ms: Some((5321, 6000)) },
        ];
        assert_eq!(reviewed_text(&segments), "[00:00:01.520 - 00:00:05.321] First words\nEdited words");
    }
}
