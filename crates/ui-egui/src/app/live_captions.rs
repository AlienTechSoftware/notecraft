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
//! and Stop: Stop, Close, closing the window and every error close it at once, and the dot in the
//! bar says when it is open.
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

/// A stretch of listening: the voice runtime, or in tests a script of what it would say.
pub trait CaptionStream {
    /// What has happened since the last call.
    fn poll(&mut self) -> Vec<RuntimeEvent>;
    /// Close the microphone; the words heard are still finished.
    fn stop(&self);
    /// Close the microphone and drop the words not yet finished.
    fn cancel(&self);
}

impl CaptionStream for Runtime {
    fn poll(&mut self) -> Vec<RuntimeEvent> {
        Runtime::poll(self)
    }
    fn stop(&self) {
        Runtime::stop(self);
    }
    fn cancel(&self) {
        Runtime::cancel(self);
    }
}

/// Starts the recogniser for a stretch: its session number, the microphone (`None` for the
/// system's default) and the language. Tests give one that needs no microphone.
pub type CaptionStarter = Box<dyn Fn(u64, Option<String>, &str) -> Result<Box<dyn CaptionStream>, String>>;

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
}

/// Live captions' state in a window.
pub(super) struct Captions {
    /// Whether the bar is shown.
    pub open: bool,
    listening: Listening,
    /// The stretch being heard now.
    runtime: Option<Box<dyn CaptionStream>>,
    /// Its session number; every stretch has a new one.
    session: u64,
    /// Stretches whose microphone is closed and whose last words are still being recognised.
    finishing: Vec<(u64, Box<dyn CaptionStream>)>,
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
    starter: Option<CaptionStarter>,
}

impl Captions {
    pub fn new(settings: &notecraft_store::Settings) -> Self {
        Captions {
            open: false,
            listening: Listening::Off,
            runtime: None,
            session: 0,
            finishing: Vec::new(),
            heard: Vec::new(),
            level: 0.0,
            problem: None,
            no_recogniser: false,
            device: settings.get(DEVICE_KEY).filter(|d| !d.trim().is_empty()),
            language: settings.get(LANGUAGE_KEY).filter(|l| LANGUAGES.iter().any(|(code, _)| code == l)).unwrap_or_else(|| "auto".into()),
            devices: None,
            starter: None,
        }
    }

    /// Everything the bar has heard, oldest first.
    pub fn text(&self) -> String {
        self.heard.iter().map(|(_, words)| words.trim()).filter(|words| !words.is_empty()).collect::<Vec<_>>().join(" ")
    }

    /// Closes the microphone and drops every stretch, without waiting for its words.
    fn close_microphone(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.cancel();
        }
        for (_, runtime) in self.finishing.drain(..) {
            runtime.cancel();
        }
        self.listening = Listening::Off;
        self.level = 0.0;
    }

    /// The text of stretch `session`, which a newer reading of it replaces.
    fn heard_in(&mut self, session: u64, words: &str) {
        match self.heard.iter_mut().find(|(s, _)| *s == session) {
            Some((_, text)) => *text = words.trim().to_string(),
            None => self.heard.push((session, words.trim().to_string())),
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
        self.captions.close_microphone();
        self.captions.open = false;
        self.captions.heard.clear();
        self.captions.problem = None;
    }

    /// Replaces how a stretch is started: tests use a recogniser that needs no microphone.
    pub fn set_caption_starter(&mut self, starter: CaptionStarter) {
        self.captions.starter = Some(starter);
    }

    /// Whether the microphone is open for captions.
    pub fn captions_listening(&self) -> Listening {
        self.captions.listening
    }

    /// Opens the microphone and starts captioning.
    pub fn start_live_captions(&mut self) {
        if self.captions.runtime.is_some() {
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
        if let Some(runtime) = self.captions.runtime.take() {
            runtime.stop();
            self.captions.finishing.push((self.captions.session, runtime));
        }
        self.captions.listening = Listening::Off;
        self.captions.level = 0.0;
    }

    fn start_caption_stretch(&mut self) -> Result<(), String> {
        self.captions.session += 1;
        let (session, device, language) = (self.captions.session, self.captions.device.clone(), self.captions.language.clone());
        let runtime = match &self.captions.starter {
            Some(start) => start(session, device, &language)?,
            None => {
                let mut config = self.caption_recogniser().ok_or_else(|| {
                    self.captions.no_recogniser = true;
                    crate::tl_id!("ui.captions_no_recogniser").to_string()
                })?;
                config.language = language;
                Box::new(Runtime::start(session, Box::new(config), device)?)
            }
        };
        self.captions.runtime = Some(runtime);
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
        let mut events = Vec::new();
        if let Some(runtime) = self.captions.runtime.as_mut() {
            events.extend(runtime.poll());
        }
        for (_, runtime) in &mut self.captions.finishing {
            events.extend(runtime.poll());
        }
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
                        if let Err(why) = self.start_caption_stretch() {
                            self.captions.problem = Some(why);
                            self.captions.listening = Listening::Off;
                        }
                    }
                }
                RuntimeEvent::Transcript(words) => {
                    self.captions.heard_in(words.session, &words.text);
                    if words.is_final {
                        self.captions.finishing.retain(|(s, _)| *s != words.session);
                    }
                }
                // Any failure closes the microphone: captions never go on listening after an
                // error they cannot show.
                RuntimeEvent::Error { session, message } => {
                    if session == self.captions.session {
                        self.captions.close_microphone();
                    } else {
                        // An older stretch that could not be finished: its words are lost, the
                        // microphone listening now is not.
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
        if !self.captions.open {
            return;
        }
        if self.captions.listening != Listening::Off || !self.captions.finishing.is_empty() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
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
                    Listening::On => crate::tl_id!("ui.captions_listening"),
                };
                rect.on_hover_text(state);
                ui.label(egui::RichText::new(state).color(if listening == Listening::Off { tokens.muted } else { tokens.text }));
                if listening == Listening::Off {
                    if ui.button(crate::tl_id!("ui.captions_start")).on_hover_text(crate::tl_id!("ui.captions_start_tip")).clicked() {
                        start = true;
                    }
                } else if ui.button(crate::tl_id!("ui.captions_stop")).on_hover_text(crate::tl_id!("ui.captions_stop_tip")).clicked() {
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
                    let named = LANGUAGES.iter().find(|(code, _)| *code == language).map_or("", |(_, id)| crate::tl!(id));
                    egui::ComboBox::from_id_salt("captions-language").width(140.0).selected_text(named).show_ui(ui, |ui| {
                        for (code, id) in LANGUAGES {
                            if ui.selectable_label(language == code, crate::tl!(id)).clicked() {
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
            self.captions.heard.clear();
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
            "listening": match self.captions.listening { Listening::Off => "off", Listening::Starting => "starting", Listening::On => "on" },
            "finishing": self.captions.finishing.len(),
            "text": self.captions.text(),
            "device": self.captions.device,
            "language": self.captions.language,
            "problem": self.captions.problem,
        })
    }
}
