//! View > Live Captions (issue #300): words said into the microphone, shown as they are
//! recognised, in a bar along the bottom of the window.
//!
//! What is captioned is said on screen: the microphone chosen in the bar, and nothing else.
//! Sound that NoteCraft or another program plays is not heard, because nothing here records the
//! computer's own output. Words are recognised on this computer by the same Whisper program
//! Insert > Transcribe and dictation use; nothing is sent to a service.
//!
//! Captions are not kept. They are in the bar until the bar is closed or cleared, and go in the
//! page only when the person presses Insert into Page. The microphone is open only between Start
//! and Stop: Stop, Close, closing the window and every active-capture error close it, and the dot in
//! the bar tracks its state.
//!
//! The recogniser hears a stretch of at most a minute at a time (the voice runtime's limit). When
//! a stretch is full the next one starts straight away, and the last one's words are finished
//! while the new one listens, so captions go on for as long as the bar is listening.

use super::NoteCraftApp;
use craft_voice_runtime::{Runtime, RuntimeEvent, WhisperConfig};
use egui::Ui;
use serde_json::{Value, json};

#[cfg(any(target_os = "windows", target_os = "macos"))]
use super::microphone_privacy as platform;

/// The settings captions keep: the microphone and the language chosen in the bar.
const DEVICE_KEY: &str = "captions_device";
const LANGUAGE_KEY: &str = "captions_language";
/// How many characters of captions are shown; older words scroll out of the bar.
const SHOWN: usize = 600;
/// The languages offered by name; `auto` lets the recogniser tell.
const LANGUAGES: [(&str, &str); 11] = [
    ("auto", "voice.detect_automatically_25a36033"),
    ("en", "ui.english"),
    ("es", "voice.spanish_8df7f1b3"),
    ("fr", "voice.french_44389f6a"),
    ("de", "voice.german_da91388c"),
    ("pt", "voice.portuguese_23882c57"),
    ("it", "voice.italian_485b57ad"),
    ("nl", "voice.dutch_334a85f1"),
    ("zh", "voice.chinese_15dc1886"),
    ("ja", "voice.japanese_9239c22d"),
    ("ko", "voice.korean_dec66c5b"),
];

/// Whether the microphone is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listening {
    /// Closed.
    Off,
    /// Asked for, and no sound has come yet.
    Starting,
    /// Sound is coming in.
    On,
    /// Cancelled during startup; waiting for the worker to release the device.
    Stopping,
}

/// Live captions' state in a window.
pub(super) struct Captions {
    /// Whether the bar is shown.
    pub open: bool,
    listening: Listening,
    /// The stretch being heard now.
    runtime: Option<Runtime>,
    /// Cancelled workers retained until capture and decoding have exited.
    stopping: Vec<Runtime>,
    /// Clear starts a fresh stretch once the previous microphone is released.
    restart_after_cleanup: bool,
    /// Its session number; every stretch has a new one.
    session: u64,
    /// Stretches whose microphone is closed and whose last words are still being recognised.
    finishing: Vec<(u64, Runtime)>,
    /// What each stretch said, by session, in the order they were heard.
    heard: Vec<(u64, String)>,
    /// The loudest sound in the last moment, 0 to 1.
    level: f32,
    /// What went wrong, and whether it was the recogniser that is missing.
    problem: Option<String>,
    no_recogniser: bool,
    device: Option<String>,
    language: String,
    devices: Option<Result<Vec<String>, String>>,
}

impl Captions {
    pub fn new(settings: &notecraft_store::Settings) -> Self {
        Captions {
            open: false,
            listening: Listening::Off,
            runtime: None,
            stopping: Vec::new(),
            restart_after_cleanup: false,
            session: 0,
            finishing: Vec::new(),
            heard: Vec::new(),
            level: 0.0,
            problem: None,
            no_recogniser: false,
            device: settings.get(DEVICE_KEY).filter(|d| !d.trim().is_empty()),
            language: settings.get(LANGUAGE_KEY).filter(|l| LANGUAGES.iter().any(|(code, _)| code == l)).unwrap_or_else(|| "auto".into()),
            devices: None,
        }
    }

    /// Everything the bar has heard, oldest first.
    pub fn text(&self) -> String {
        self.heard.iter().map(|(_, words)| words.trim()).filter(|words| !words.is_empty()).collect::<Vec<_>>().join(" ")
    }

    /// Cancel all capture and decoding without joining workers on the UI thread.
    fn cancel_stretches(&mut self, restart: bool) {
        for mut runtime in self.runtime.take().into_iter().chain(self.finishing.drain(..).map(|(_, runtime)| runtime)) {
            runtime.cancel_pending();
            self.stopping.push(runtime);
        }
        self.restart_after_cleanup = restart;
        self.listening = if self.stopping.is_empty() { Listening::Off } else { Listening::Stopping };
        self.level = 0.0;
    }

    /// The text of stretch `session`, which a newer reading of it replaces.
    fn heard_in(&mut self, session: u64, words: &str) {
        let words = words.trim().to_string();
        match self.heard.binary_search_by_key(&session, |(id, _)| *id) {
            Ok(index) => self.heard[index].1 = words,
            Err(index) => self.heard.insert(index, (session, words)),
        }
    }
}

impl NoteCraftApp {
    /// View > Live Captions: shows the bar, or hides it and closes the microphone.
    pub fn toggle_live_captions(&mut self) {
        if self.captions.open {
            self.close_live_captions();
        } else {
            self.captions.open = true;
        }
    }

    /// Hides the bar: the microphone is closed and the captions are gone.
    pub fn close_live_captions(&mut self) {
        self.captions.cancel_stretches(false);
        self.captions.open = false;
        self.captions.heard.clear();
        self.captions.problem = None;
    }

    /// A window that is actually closing has no future frames to reap its workers.
    pub(super) fn shut_down_live_captions(&mut self) {
        self.close_live_captions();
        self.captions.stopping.clear();
        self.captions.listening = Listening::Off;
    }

    /// Drop all pre-clear audio and captions, then resume with a new stretch if listening.
    fn clear_live_captions(&mut self) {
        let restart = self.captions.runtime.is_some() || self.captions.restart_after_cleanup;
        self.captions.cancel_stretches(restart);
        self.captions.heard.clear();
    }

    /// Whether the microphone is open for captions.
    pub fn captions_listening(&self) -> Listening {
        self.captions.listening
    }

    /// Opens the microphone and starts captioning.
    pub fn start_live_captions(&mut self) {
        if self.captions.runtime.is_some() || !self.captions.stopping.is_empty() {
            return;
        }
        self.captions.open = true;
        self.captions.problem = None;
        self.captions.no_recogniser = false;
        match self.start_caption_stretch() {
            Ok(()) => self.captions.listening = Listening::Starting,
            Err(why) => {
                self.captions.problem = Some(why);
                self.captions.listening = Listening::Off;
            }
        }
    }

    /// Closes the microphone. Words already heard are still finished and shown.
    pub fn stop_live_captions(&mut self) {
        if !self.captions.stopping.is_empty() {
            self.captions.restart_after_cleanup = false;
            return;
        }
        self.captions.level = 0.0;
        if let Some(mut runtime) = self.captions.runtime.take() {
            if self.captions.listening == Listening::Starting {
                // A system device call may still be in progress. Do not join the
                // worker on this frame or claim the microphone is already closed.
                runtime.cancel_pending();
                self.captions.stopping.push(runtime);
                self.captions.listening = Listening::Stopping;
                return;
            }
            runtime.stop();
            self.captions.finishing.push((self.captions.session, runtime));
        }
        self.captions.listening = Listening::Off;
    }

    fn start_caption_stretch(&mut self) -> Result<(), String> {
        self.captions.session += 1;
        let (session, device, language) = (self.captions.session, self.captions.device.clone(), self.captions.language.clone());
        // The recogniser is looked for first, so a computer without one never opens the microphone.
        let mut config = self.caption_recogniser().ok_or_else(|| {
            self.captions.no_recogniser = true;
            crate::tl_id!("ui.captions_no_recogniser").to_string()
        })?;
        config.language = language;
        self.captions.runtime = Some(Runtime::start(session, Box::new(config), device)?);
        Ok(())
    }

    /// The Whisper program and model: the ones that come with NoteCraft, or else the ones chosen
    /// for dictation. `None` when there are neither.
    fn caption_recogniser(&self) -> Option<WhisperConfig> {
        let cache = super::voice_cache_root(&self.session).ok()?;
        if let Some(bundled) = std::env::current_exe().ok().and_then(|exe| craft_voice_runtime::recorded::bundled_config(&exe, cache.clone())) {
            return Some(bundled);
        }
        let program = self.session.settings.get("voice_executable").filter(|p| !p.trim().is_empty())?;
        let model = self.session.settings.get("voice_model").filter(|m| !m.trim().is_empty())?;
        Some(WhisperConfig::new(program.into(), model.into(), cache))
    }

    /// Reads what the recogniser has said since the last frame.
    fn poll_captions(&mut self) {
        self.captions.stopping.retain(|runtime| !runtime.is_finished());
        if self.captions.stopping.is_empty() && self.captions.listening == Listening::Stopping {
            self.captions.listening = Listening::Off;
            if std::mem::take(&mut self.captions.restart_after_cleanup) {
                self.start_live_captions();
            }
        }
        let mut events = Vec::new();
        if let Some(runtime) = self.captions.runtime.as_mut() {
            events.extend(runtime.poll());
        }
        for (_, runtime) in &mut self.captions.finishing {
            events.extend(runtime.poll());
        }
        self.take_caption_events(events);
    }

    /// Acts on what the recogniser said: words shown, the next stretch started, errors told.
    fn take_caption_events(&mut self, events: Vec<RuntimeEvent>) {
        for event in events {
            match event {
                RuntimeEvent::Ready { session } if session == self.captions.session && self.captions.runtime.is_some() => {
                    self.captions.listening = Listening::On;
                }
                RuntimeEvent::Progress { session, level, .. } if session == self.captions.session => self.captions.level = level,
                // The stretch is full and its microphone closed: the next one starts listening
                // while this one's last words are finished.
                RuntimeEvent::Stopped { session } if session == self.captions.session => {
                    if let Some(runtime) = self.captions.runtime.take() {
                        self.captions.finishing.push((session, runtime));
                        self.captions.level = 0.0;
                        match self.start_caption_stretch() {
                            Ok(()) => self.captions.listening = Listening::Starting,
                            Err(why) => {
                                self.captions.problem = Some(why);
                                self.captions.listening = Listening::Off;
                            }
                        }
                    }
                }
                RuntimeEvent::Transcript(words) => {
                    self.captions.heard_in(words.session, &words.text);
                    if words.is_final {
                        self.captions.finishing.retain(|(s, _)| *s != words.session);
                    }
                }
                // A capture failure closes the active microphone. A finishing stretch
                // can fail without affecting any other stretch.
                RuntimeEvent::Error { session, message } => {
                    if session == self.captions.session && self.captions.runtime.is_some() {
                        self.captions.cancel_stretches(false);
                    } else {
                        // Only this finishing stretch failed, even if it was the last one
                        // to use the microphone.
                        self.captions.finishing.retain(|(s, _)| *s != session);
                    }
                    self.captions.problem = Some(message);
                }
                _ => {}
            }
        }
    }

    /// Puts what the bar has heard in the page at the caret, as plain paragraphs.
    fn insert_captions(&mut self) {
        let text = self.captions.text();
        self.insert_plain_text(Some(text), crate::tl_id!("ui.captions_nothing_to_insert"));
    }

    /// The captions bar along the bottom of the window, while it is open.
    pub(super) fn live_captions_bar(&mut self, ui: &mut Ui) {
        self.poll_captions();
        if self.captions.listening != Listening::Off || !self.captions.finishing.is_empty() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        if !self.captions.open {
            return;
        }
        if self.captions.devices.is_none() {
            self.captions.devices = Some(craft_voice_runtime::microphone_devices());
        }
        let tokens = self.tokens;
        let listening = self.captions.listening;
        let finishing = !self.captions.finishing.is_empty();
        let text = self.captions.text();
        let (mut start, mut stop, mut close, mut insert, mut copy, mut clear, mut privacy) = (false, false, false, false, false, false, false);
        #[cfg(feature = "voice")]
        let mut setup = false;
        let mut device = self.captions.device.clone();
        let mut language = self.captions.language.clone();
        egui::Panel::bottom("live-captions").resizable(true).default_size(150.0).size_range(110.0..=360.0).show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.strong(crate::tl_id!("ui.live_captions"));
                // The dot says when the microphone is open, in words as well as colour.
                let (dot, rect) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                let colour = if listening == Listening::Off { tokens.muted } else { egui::Color32::from_rgb(214, 48, 49) };
                ui.painter().circle_filled(dot.center(), if listening == Listening::Off { 3.0 } else { 5.0 }, colour);
                let state = match listening {
                    Listening::Off if finishing => crate::tl_id!("ui.captions_finishing"),
                    Listening::Off => crate::tl_id!("ui.captions_microphone_closed"),
                    Listening::Starting => crate::tl_id!("ui.captions_opening_microphone"),
                    Listening::Stopping => crate::tl_id!("ui.captions_closing_microphone"),
                    Listening::On => crate::tl_id!("ui.captions_listening"),
                };
                rect.on_hover_text(state);
                ui.label(egui::RichText::new(state).color(if listening == Listening::Off { tokens.muted } else { tokens.text }));
                if listening == Listening::Off {
                    if ui.button(crate::tl_id!("ui.captions_start")).on_hover_text(crate::tl_id!("ui.captions_start_tip")).clicked() {
                        start = true;
                    }
                } else if ui
                    .add_enabled(
                        listening != Listening::Stopping || self.captions.restart_after_cleanup,
                        egui::Button::new(crate::tl_id!("ui.captions_stop")),
                    )
                    .on_hover_text(crate::tl_id!("ui.captions_stop_tip"))
                    .clicked()
                {
                    stop = true;
                }
                ui.add_enabled_ui(listening == Listening::Off, |ui| {
                    let chosen = device.clone().unwrap_or_else(|| crate::tl_id!("ui.captions_default_microphone").to_string());
                    egui::ComboBox::from_id_salt("captions-device").width(180.0).selected_text(chosen).show_ui(ui, |ui| {
                        if ui.selectable_label(device.is_none(), crate::tl_id!("ui.captions_default_microphone")).clicked() {
                            device = None;
                        }
                        if let Some(Ok(names)) = &self.captions.devices {
                            for name in names {
                                if ui.selectable_label(device.as_deref() == Some(name), name).clicked() {
                                    device = Some(name.clone());
                                }
                            }
                        }
                    });
                    let named = LANGUAGES.iter().find(|(code, _)| *code == language).map_or("", |(_, id)| crate::i18n::t_id(id));
                    egui::ComboBox::from_id_salt("captions-language").width(140.0).selected_text(named).show_ui(ui, |ui| {
                        for (code, id) in LANGUAGES {
                            if ui.selectable_label(language == code, crate::i18n::t_id(id)).clicked() {
                                language = code.to_string();
                            }
                        }
                    });
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(crate::tl_id!("ui.close")).on_hover_text(crate::tl_id!("ui.captions_close_tip")).clicked() {
                        close = true;
                    }
                    ui.add_enabled_ui(!text.is_empty(), |ui| {
                        if ui.button(crate::tl_id!("ui.captions_clear")).clicked() {
                            clear = true;
                        }
                        if ui.button(crate::tl_id!("ui.captions_copy")).clicked() {
                            copy = true;
                        }
                        if ui.button(crate::tl_id!("ui.captions_insert")).on_hover_text(crate::tl_id!("ui.captions_insert_tip")).clicked() {
                            insert = true;
                        }
                    });
                });
            });
            ui.label(egui::RichText::new(crate::tl_id!("ui.captions_scope")).small().color(tokens.muted));
            if let Some(problem) = &self.captions.problem {
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new(crate::i18n::format_message_id("ui.captions_problem", &[("problem", problem)])).color(tokens.warn));
                    if self.captions.no_recogniser {
                        #[cfg(feature = "voice")]
                        if ui.button(crate::tl_id!("ui.captions_set_up_recognition")).clicked() {
                            setup = true;
                        }
                    } else if cfg!(any(target_os = "windows", target_os = "macos"))
                        && ui.button(crate::tl_id!("ui.captions_microphone_privacy")).clicked()
                    {
                        privacy = true;
                    }
                });
            }
            ui.separator();
            egui::ScrollArea::vertical().id_salt("captions-words").stick_to_bottom(true).auto_shrink([false, false]).show(ui, |ui| {
                if text.is_empty() {
                    let hint = match listening {
                        Listening::Off => crate::tl_id!("ui.captions_press_start"),
                        _ => crate::tl_id!("ui.captions_words_appear"),
                    };
                    ui.label(egui::RichText::new(hint).size(15.0).color(tokens.muted));
                } else {
                    // The last of what was said, large enough to read across a room.
                    let start = text.char_indices().rev().nth(SHOWN).map_or(0, |(at, _)| at);
                    let shown = if start > 0 { format!("\u{2026}{}", &text[start..]) } else { text.clone() };
                    ui.label(egui::RichText::new(shown).size(22.0).color(tokens.text));
                }
            });
        });
        if device != self.captions.device {
            let _ = self.session.settings.set(DEVICE_KEY, device.as_deref().unwrap_or(""));
            self.captions.device = device;
        }
        if language != self.captions.language {
            let _ = self.session.settings.set(LANGUAGE_KEY, &language);
            self.captions.language = language;
        }
        if start {
            self.start_live_captions();
        }
        if stop {
            self.stop_live_captions();
        }
        if insert {
            self.insert_captions();
        }
        if copy {
            ui.ctx().copy_text(text.clone());
            self.say(crate::tl_id!("ui.captions_copied"));
        }
        if clear {
            self.clear_live_captions();
        }
        if close {
            self.close_live_captions();
        }
        #[cfg(feature = "voice")]
        if setup {
            self.open_dictation_setup();
        }
        if privacy {
            #[cfg(any(target_os = "windows", target_os = "macos"))]
            if let Err(e) = platform::open_microphone_settings() {
                self.complain(&crate::i18n::format_message_id(
                    "voice.cannot_open_the_microphone_settings_error_b3a9cb13",
                    &[("error", &e.to_string())],
                ));
            }
        }
    }

    /// Live captions for `ui.inspect`.
    pub(super) fn live_captions_state(&self) -> Value {
        json!({
            "open": self.captions.open,
            "listening": match self.captions.listening { Listening::Off => "off", Listening::Starting => "starting", Listening::On => "on", Listening::Stopping => "stopping" },
            "finishing": self.captions.finishing.len(),
            "text": self.captions.text(),
            "device": self.captions.device,
            "language": self.captions.language,
            "problem": self.captions.problem,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use super::Listening;
    use craft_voice_core::Transcript;
    use craft_voice_runtime::{Runtime, RuntimeEvent, WhisperConfig, audio::PcmAudio};
    use notecraft_store::{Settings, testing::TempDir};

    /// A window with a page open and the caret in its first paragraph, in `format`.
    fn app(format: PageFormat) -> (TempDir, NoteCraftApp) {
        let t = TempDir::new("live-captions");
        let settings = Settings::at(t.path().join("settings.toml"));
        settings.set("privacy_welcome_seen", "true").expect("privacy preference");
        settings.set("pressure_unavailable_never", "true").expect("test preference");
        let mut session = Session::new(&t.path().join("notebooks"), settings).expect("session");
        session.run("notebook.create", &params(&[("name", "Captions"), ("format", format.id())])).expect("notebook");
        let body = if format == PageFormat::Html { "<p>Agenda</p>\n" } else { "Agenda\n" };
        session.run("page.save", &params(&[("path", "captions/new-section-1/untitled-page"), ("body", body)])).expect("page");
        let mut app = NoteCraftApp::new(session);
        app.open_page(&t.path().join("notebooks/captions/new-section-1/untitled-page"));
        let ed = app.editor.as_mut().expect("editor");
        ed.caret = Some(pageedit::Caret { block: 0, text: pageedit::caret_text(&ed.blocks[0]), selection: (0, 0), ..Default::default() });
        (t, app)
    }

    fn words(session: u64, revision: u64, text: &str, is_final: bool) -> RuntimeEvent {
        RuntimeEvent::Transcript(Transcript::new(session, revision, text, is_final))
    }

    /// A recogniser run for real on a moment of silence, with a Whisper program that is not there:
    /// it fails as a broken one would, and never opens a microphone.
    fn broken_stretch(t: &TempDir, session: u64) -> Runtime {
        let config = WhisperConfig::new(t.path().join("missing-whisper"), t.path().join("missing-model"), t.path().into());
        Runtime::from_audio(session, Box::new(config), PcmAudio::new(vec![0; 160]).expect("audio")).expect("worker")
    }

    fn poll_until(app: &mut NoteCraftApp, done: impl Fn(&NoteCraftApp) -> bool) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !done(app) && std::time::Instant::now() < end {
            app.poll_captions();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    #[test]
    fn late_caption_stretches_keep_recording_order() {
        let (_t, mut app) = app(PageFormat::Html);
        app.take_caption_events(vec![words(2, 1, "second", false), words(1, 1, "first", true), words(2, 2, "second revised", true)]);
        assert_eq!(app.captions.text(), "first second revised");
    }

    /// Issue #300: what the recogniser says is shown as it is heard, a newer reading of a stretch
    /// replaces the older one, words go on across stretches, and nothing goes in the page until
    /// Insert into Page, in both page formats.
    #[test]
    fn captions_are_shown_as_heard_and_go_in_the_page_only_when_inserted() {
        for format in PageFormat::ALL {
            let (_t, mut app) = app(format);
            app.toggle_live_captions();
            assert!(app.captions.open);
            assert_eq!(app.captions_listening(), Listening::Off, "opening the bar does not open the microphone");
            app.captions.session = 1;
            app.captions.listening = Listening::Starting;
            app.take_caption_events(vec![
                RuntimeEvent::Progress { session: 1, seconds: 0.5, level: 0.4 },
                words(1, 1, "the quarterly budget", false),
            ]);
            assert_eq!(app.captions.level, 0.4);
            assert_eq!(app.captions.text(), "the quarterly budget");
            let before = app.editor.as_ref().expect("editor").blocks.clone();
            app.take_caption_events(vec![words(1, 2, "the quarterly budget is ready", true), words(2, 1, "ship it", false)]);
            assert_eq!(app.captions.text(), "the quarterly budget is ready ship it");
            assert_eq!(app.editor.as_ref().expect("editor").blocks, before, "{format:?}: captions do not change the page by themselves");
            app.insert_captions();
            let body = app.body().unwrap_or_default();
            assert!(body.contains("the quarterly budget is ready ship it"), "{format:?}: Insert into Page puts them in: {body}");
            assert!(body.contains("Agenda"), "{format:?}: and keeps what was there");
            app.close_live_captions();
            assert!(!app.captions.open);
            assert_eq!(app.captions.text(), "", "captions are not kept once the bar is closed");
        }
    }

    /// Issue #300: an error from the stretch listening now closes the microphone and says why; one
    /// from an older stretch being finished loses only that stretch's words. The error comes from
    /// the real voice runtime with a Whisper program that is not there.
    #[test]
    fn errors_close_the_microphone_and_say_why() {
        let (t, mut app) = app(PageFormat::Cmgfm);
        app.toggle_live_captions();
        app.captions.session = 3;
        app.captions.listening = Listening::On;
        app.captions.runtime = Some(broken_stretch(&t, 3));
        poll_until(&mut app, |app| app.captions.problem.is_some() && app.captions_listening() == Listening::Off);
        assert_eq!(app.captions_listening(), Listening::Off, "an error closes the microphone");
        assert!(app.captions.runtime.is_none());
        assert!(app.captions.problem.is_some(), "and says why");

        app.captions.problem = None;
        app.captions.session = 5;
        app.captions.listening = Listening::On;
        app.captions.finishing.push((4, broken_stretch(&t, 4)));
        poll_until(&mut app, |app| app.captions.problem.is_some());
        assert!(app.captions.finishing.is_empty(), "the older stretch is dropped");
        assert_eq!(app.captions_listening(), Listening::On, "the stretch listening now is not");
        app.before_close();
        assert_eq!(app.captions_listening(), Listening::Off, "closing the window closes the microphone");
    }

    #[test]
    fn stopping_startup_waits_in_later_frames_and_prevents_restart() {
        let (t, mut app) = app(PageFormat::Html);
        app.captions.session = 1;
        app.captions.listening = Listening::Starting;
        app.captions.runtime = Some(broken_stretch(&t, 1));
        app.stop_live_captions();
        assert_eq!(app.captions_listening(), Listening::Stopping);
        assert!(!app.captions.stopping.is_empty());
        app.start_live_captions();
        assert_eq!(app.captions.session, 1, "cannot reopen before shutdown");
        poll_until(&mut app, |app| app.captions_listening() == Listening::Off);
        assert_eq!(app.captions_listening(), Listening::Off);
        assert!(app.captions.stopping.is_empty());
    }

    #[test]
    fn closing_the_bar_defers_cleanup_and_cancels_a_pending_restart() {
        let (t, mut app) = app(PageFormat::Html);
        app.captions.open = true;
        app.captions.session = 1;
        app.captions.listening = Listening::Starting;
        app.captions.runtime = Some(broken_stretch(&t, 1));
        app.captions.heard_in(1, "old words");
        app.clear_live_captions();
        assert!(app.captions.restart_after_cleanup);
        assert_eq!(app.captions.text(), "");
        app.close_live_captions();
        assert!(!app.captions.open);
        assert!(!app.captions.restart_after_cleanup);
        assert_eq!(app.captions_listening(), Listening::Stopping);
        assert_eq!(app.captions.stopping.len(), 1, "the worker is reaped only in a later frame");
        poll_until(&mut app, |app| app.captions_listening() == Listening::Off);
        assert!(app.captions.stopping.is_empty());
        assert_eq!(app.captions.session, 1, "closing never starts another microphone");
        assert_eq!(app.captions.text(), "");
    }

    #[test]
    fn error_from_last_stopped_stretch_preserves_earlier_pending_words() {
        let (t, mut app) = app(PageFormat::Html);
        app.captions.session = 2;
        app.captions.finishing.push((1, broken_stretch(&t, 1)));
        app.captions.finishing.push((2, broken_stretch(&t, 2)));
        app.take_caption_events(vec![RuntimeEvent::Error { session: 2, message: "recognition failed".into() }]);
        assert_eq!(app.captions.finishing.iter().map(|(id, _)| *id).collect::<Vec<_>>(), vec![1]);
        app.take_caption_events(vec![words(1, 1, "earlier words", true)]);
        assert_eq!(app.captions.text(), "earlier words");
    }

    /// Issue #300: with no Whisper program, neither the bundled one nor one chosen for dictation,
    /// Start says so and the microphone is never opened.
    #[test]
    fn start_without_a_recogniser_says_so_and_never_opens_the_microphone() {
        let (_t, mut app) = app(PageFormat::Html);
        app.toggle_live_captions();
        app.start_live_captions();
        assert_eq!(app.captions_listening(), Listening::Off);
        assert!(app.captions.runtime.is_none(), "nothing listens");
        assert!(app.captions.no_recogniser);
        assert_eq!(app.captions.problem.as_deref(), Some(crate::tl_id!("ui.captions_no_recogniser")));
    }
}
