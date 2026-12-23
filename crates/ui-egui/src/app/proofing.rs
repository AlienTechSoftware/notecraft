//! Review > Spelling, Thesaurus and Language in the window (issues #276 and #524): the panes
//! beside the page, the red lines under the words spelt wrong, the spelling entries on the page's
//! menu, and putting a word in place of another as one step Undo takes back.

use super::NoteCraftApp;
use crate::offthread::MOMENT;
use crate::pageedit;
use crate::spelling::{self, Found, Place, SpellMenu};
use egui::{Context, Ui};
use notecraft_proofing::{Meaning, Status, display_name};
use std::path::PathBuf;
use std::time::Duration;

/// How many corrections are offered for a word.
const SUGGESTIONS: usize = 6;

/// Where a word is on the page: the block, the table cell for one in a table, and its first and
/// last character as the caret counts them.
pub(super) type WordAt = (usize, Option<(usize, usize)>, usize, usize);

/// The spelling pane, while it is open.
pub(super) struct SpellingPane {
    pub page: PathBuf,
    /// The page's words and the language they were last checked against: a change to either is
    /// checked again.
    pub seen: (String, String, u64),
    pub found: Found,
    /// Whether a page has been checked yet: the dictionary may still be being read.
    pub checked: bool,
    /// Whether what the first check finds is still to be said.
    pub announce: bool,
    /// The word spelt wrong that is chosen in the list.
    pub current: usize,
}

/// The thesaurus, while it is open.
pub(super) struct ThesaurusPane {
    pub page: PathBuf,
    /// The word on the page the synonyms are for, when they are for one.
    pub place: Option<WordAt>,
    /// The word looked up, as it is in the box.
    pub query: String,
    /// The word last looked up, and what was found for it.
    pub looked: Option<(String, Lookup)>,
    pub focus: bool,
}

/// What looking a word up found.
#[derive(Clone, Debug)]
pub(super) enum Lookup {
    Meanings {
        language: String,
        meanings: Vec<Meaning>,
    },
    /// No thesaurus for the proofing language on this computer.
    NoThesaurus {
        language: String,
    },
    /// The thesaurus could not be read.
    Broken(String),
}

impl NoteCraftApp {
    /// Review > Spelling (F7): opens the pane, checking the page, or closes it.
    pub(super) fn toggle_spelling(&mut self) {
        if self.prefer_navigation && self.spelling.is_some() {
            self.prefer_navigation = false;
            return;
        }
        if self.spelling.take().is_some() {
            return;
        }
        let Some(page) = self.editor.as_ref().map(|ed| ed.dir.clone()) else {
            self.say(crate::tl_id!("ui.open_a_page_first"));
            return;
        };
        self.prefer_navigation = false;
        self.spelling = Some(SpellingPane { page, seen: Default::default(), found: Found::default(), checked: false, announce: true, current: 0 });
        self.proofing.prepare(MOMENT);
        self.refresh_spelling();
    }

    /// What the pane's first line says: how many words are spelt wrong, or why none can be.
    fn spelling_summary(&mut self) -> String {
        if self.spelling.as_ref().is_some_and(|p| !p.checked) {
            return crate::tl_id!("ui.proofing_languages_looking").to_string();
        }
        let language = display_name(&self.proofing.language());
        let count = self.spelling.as_ref().map_or(0, |p| p.found.places.len());
        match self.proofing.status().0 {
            Status::NoDictionary => crate::i18n::format_message_id("ui.spelling_no_dictionary", &[("language", &language)]),
            Status::NotChecked => crate::i18n::format_message_id("ui.spelling_not_checked", &[("language", &language)]),
            Status::Checking { .. } if count == 0 => crate::i18n::format_message_id("ui.spelling_none", &[("language", &language)]),
            Status::Checking { .. } => crate::i18n::format_message_id("ui.spelling_count", &[("count", &count.to_string()), ("language", &language)]),
        }
    }

    /// Checks the page again when its words or the language changed. The pane follows the page
    /// that is open.
    pub(super) fn refresh_spelling(&mut self) {
        if self.spelling.is_none() || !self.proofing.prepare(Duration::ZERO) {
            return;
        }
        let Some(pane) = self.spelling.as_ref() else { return };
        let Some(ed) = self.editor.as_ref() else { return };
        let language = self.proofing.language();
        if pane.page == ed.dir && pane.seen.0 == ed.body && pane.seen.1 == language {
            return;
        }
        let key = (ed.body.clone(), language, ed.generation);
        let shown_title = if self.hide_title { String::new() } else { ed.title.clone() };
        let found = spelling::check(&ed.blocks, self.proofing.proofer(), &shown_title);
        let dir = ed.dir.clone();
        if let Some(pane) = self.spelling.as_mut() {
            let same_page = pane.page == dir;
            let was = pane.found.places.get(pane.current).map(|p| (p.block, p.cell, p.start));
            pane.current =
                if same_page { was.and_then(|w| found.places.iter().position(|p| (p.block, p.cell, p.start) >= w)).unwrap_or(0) } else { 0 };
            pane.page = dir;
            pane.found = found;
            pane.seen = key;
            pane.checked = true;
            if std::mem::take(&mut pane.announce) {
                let message = self.spelling_summary();
                self.say(message);
            }
        }
    }

    /// Reads the dictionary a few seconds after a page is first opened, so that it is there when
    /// Spelling is asked for. No frame is asked for to do it: a window with nothing happening
    /// stays still, and the pointer moves before Spelling is clicked. In the browser it would
    /// hold the window up.
    pub(super) fn preload_dictionary(&mut self) {
        const AFTER: Duration = Duration::from_secs(3);
        if self.dictionary_preloaded || self.editor.is_none() || cfg!(target_arch = "wasm32") {
            return;
        }
        let since = *self.dictionary_wanted.get_or_insert_with(super::Instant::now);
        if since.elapsed() >= AFTER {
            self.dictionary_preloaded = true;
            self.proofing.prepare(Duration::ZERO);
        }
    }

    /// Waits for the check and the corrections being looked for, so that `ui.inspect` tells of
    /// the page as it is.
    pub(super) fn finish_spelling(&mut self) {
        if self.spelling.is_none() {
            return;
        }
        while !self.proofing.prepare(Duration::from_secs(1)) {}
        self.refresh_spelling();
        if let Some(word) = self.spelling.as_ref().and_then(|p| p.found.places.get(p.current)).map(|p| p.word.clone()) {
            self.proofing.proofer().suggest(&word, SUGGESTIONS);
        }
    }

    /// Lets go of every word of a page in a section that was locked.
    pub(super) fn forget_spelling(&mut self) {
        self.proofing.clear_page();
        if let Some(pane) = self.spelling.as_mut() {
            (pane.found, pane.seen) = Default::default();
        }
    }

    /// Hands the page the words to underline while the pane is open, and none once it is shut.
    fn publish_spell_marks(&self, ctx: &Context) {
        let id = pageedit::spell_marks_id(ctx);
        match self.spelling.as_ref().filter(|p| self.editor.as_ref().is_some_and(|ed| ed.dir == p.page)) {
            Some(pane) => {
                let words = pane.found.places.iter().filter(|p| p.cell.is_none()).map(|p| (p.block, p.start, p.end)).collect();
                ctx.data_mut(|d| d.insert_temp(id, pageedit::SpellMarks { words }));
            }
            None => ctx.data_mut(|d| d.remove::<pageedit::SpellMarks>(id)),
        }
    }

    /// The word at the caret or the selection's first word, with where it is. A selection of one
    /// word is that word.
    fn caret_word(&self) -> Option<(WordAt, String)> {
        let ed = self.editor.as_ref()?;
        let caret = ed.caret.as_ref()?;
        let block = ed.blocks.get(caret.block)?;
        let (text, _) = match caret.cell {
            Some(cell) => pageedit::cell_prose(block, cell)?,
            None => pageedit::prose_of(block)?,
        };
        let (a, b) = (caret.selection.0.min(caret.selection.1), caret.selection.0.max(caret.selection.1));
        let (start, end) = spelling::word_at(&text, a).or_else(|| spelling::word_before(&text, b))?;
        Some(((caret.block, caret.cell, start, end), spelling::slice(&text, (start, end))))
    }

    /// The page's menu entries for the word at the caret, when the pane is open and that word is
    /// one of those spelt wrong (issue #276).
    pub(super) fn spell_menu(&mut self) -> Option<SpellMenu> {
        self.refresh_spelling();
        let pane = self.spelling.as_ref()?;
        let ((block, cell, start, end), _) = self.caret_word()?;
        // The proofing language can join hyphenated parts into one reported word.
        let found = pane.found.places.iter().find(|p| p.block == block && p.cell == cell && p.start <= start && end <= p.end)?;
        let suggestions = self.proofing.proofer().suggest(&found.word, 5);
        Some(SpellMenu { place: (block, cell, found.start, found.end), word: found.word.clone(), suggestions })
    }

    /// Puts `with` in place of the words at `at`, when they are still `expected` there. One step
    /// of the history; the words keep their style and link, and the caret goes after them.
    pub(super) fn replace_word(&mut self, (block, cell, start, end): WordAt, expected: &str, with: &str) -> bool {
        let Some(ed) = self.editor.as_mut().filter(|ed| ed.writable && !ed.locked) else {
            self.complain(crate::tl_id!("ui.spelling_page_locked"));
            return false;
        };
        let Some(b) = ed.blocks.get(block).cloned() else { return false };
        let text = match cell {
            Some(c) => pageedit::cell_text(&b, c),
            None => Some(pageedit::caret_text(&b)),
        };
        let Some(text) = text.filter(|t| spelling::slice(t, (start, end)) == expected) else {
            self.complain(crate::tl_id!("ui.spelling_word_moved"));
            return false;
        };
        Self::remember_step(ed);
        let mut caret = pageedit::Caret { block, text, focus: true, selection: (start, end), place: Some(end), cell, span: None, inline: None };
        caret.replace_words(&b, (start, end), with);
        if let Some(b) = ed.blocks.get_mut(block) {
            caret.write(b);
        }
        ed.caret = Some(caret);
        ed.across = None;
        ed.rebuild_body();
        Self::mark_dirty_from_blocks(ed);
        Self::remember_edit(ed);
        true
    }

    /// Takes the page to a word: its line or cell gets the caret with the word picked, brought
    /// into view.
    fn go_to_word(&mut self, ctx: &Context, (block, cell, start, end): WordAt) {
        let Some(ed) = self.editor.as_mut() else { return };
        let Some(b) = ed.blocks.get(block) else { return };
        let text = match cell {
            Some(c) => pageedit::cell_text(b, c).unwrap_or_default(),
            None => pageedit::caret_text(b),
        };
        ed.across = None;
        ed.caret = Some(pageedit::Caret { block, text, focus: true, selection: (end, start), place: Some(end), cell, span: None, inline: None });
        if cell.is_none() {
            let restore = pageedit::restore_selection_id(ctx);
            ctx.data_mut(|d| d.insert_temp(restore, (block, end, start)));
        }
        let id = pageedit::find_marks_id(ctx);
        ctx.data_mut(|d| {
            let marks = d.get_temp_mut_or_default::<pageedit::FindMarks>(id);
            marks.reveal = Some(block);
            marks.reveal_cell = cell;
        });
        pageedit::reveal_caret(ctx);
    }

    /// Changes the word at `place` and checks the page again.
    pub(super) fn spelling_change(&mut self, place: WordAt, word: &str, with: &str) {
        if self.replace_word(place, word, with) {
            self.say(crate::i18n::format_message_id("ui.spelling_changed", &[("word", word), ("with", with)]));
            self.refresh_spelling();
        }
    }

    /// Every place `word` is spelt wrong on the page, changed to `with`, as one step. Places are
    /// changed from the last back, so the ones before keep their place.
    fn spelling_change_all(&mut self, word: &str, with: &str) {
        let Some(pane) = self.spelling.as_ref() else { return };
        let places: Vec<Place> = pane.found.places.iter().filter(|p| p.word == word).cloned().collect();
        let Some(ed) = self.editor.as_mut().filter(|ed| ed.writable && !ed.locked) else {
            self.complain(crate::tl_id!("ui.spelling_page_locked"));
            return;
        };
        Self::remember_step(ed);
        let mut changed = 0;
        for p in places.iter().rev() {
            let Some(b) = ed.blocks.get(p.block).cloned() else { continue };
            let text = match p.cell {
                Some(c) => pageedit::cell_text(&b, c),
                None => Some(pageedit::caret_text(&b)),
            };
            let Some(text) = text.filter(|t| spelling::slice(t, (p.start, p.end)) == p.word) else { continue };
            let mut caret = pageedit::Caret {
                block: p.block,
                text,
                focus: true,
                selection: (p.start, p.end),
                place: Some(p.end),
                cell: p.cell,
                span: None,
                inline: None,
            };
            caret.replace_words(&b, (p.start, p.end), with);
            if let Some(b) = ed.blocks.get_mut(p.block) {
                caret.write(b);
            }
            changed += 1;
        }
        ed.caret = None;
        ed.across = None;
        ed.rebuild_body();
        Self::mark_dirty_from_blocks(ed);
        Self::remember_edit(ed);
        self.say(crate::i18n::format_message_id("ui.spelling_changed_all", &[("count", &changed.to_string()), ("word", word), ("with", with)]));
        self.refresh_spelling();
    }

    /// Passes over a word everywhere until NoteCraft is closed.
    pub(super) fn spelling_ignore(&mut self, word: &str) {
        self.proofing.ignore(word);
        self.say(crate::i18n::format_message_id("ui.spelling_ignored", &[("word", word)]));
        self.force_spelling_check();
    }

    /// Adds a word to the person's dictionary, for every page and every language.
    pub(super) fn spelling_add(&mut self, word: &str) {
        match self.proofing.add(word) {
            Ok(()) => self.say(crate::i18n::format_message_id("ui.spelling_added", &[("word", word)])),
            Err(e) => {
                log::warn!("proofing: cannot add {word:?} to the dictionary: {e}");
                self.complain(crate::tl_id!("ui.spelling_cannot_add"));
            }
        }
        self.force_spelling_check();
    }

    fn force_spelling_check(&mut self) {
        if let Some(pane) = self.spelling.as_mut() {
            pane.seen = Default::default();
        }
        self.refresh_spelling();
    }

    /// Review > Language: checks in this language from now on, and keeps the choice.
    pub(super) fn choose_proofing_language(&mut self, tag: &str) {
        self.proofing.choose(tag);
        let _ = self.session.settings.set(spelling::LANGUAGE_KEY, tag);
        let language = display_name(&self.proofing.language());
        self.say(crate::i18n::format_message_id("ui.proofing_language_chosen", &[("language", &language)]));
        self.force_spelling_check();
        if let Some(pane) = self.thesaurus.as_mut() {
            pane.looked = None;
        }
    }

    /// Opens the person's dictionaries folder, made first if need be, so a dictionary or a
    /// thesaurus can be put there. It is looked in again next time the languages are listed.
    pub(super) fn open_dictionaries(&mut self) {
        let folder = self.proofing.user_folder().to_path_buf();
        if let Err(e) = std::fs::create_dir_all(&folder) {
            log::warn!("proofing: cannot make {}: {e}", folder.display());
        }
        self.proofing.forget_scan();
        match super::open_folder(&folder) {
            Ok(()) => self.say(crate::i18n::format_message_id("ui.proofing_dictionaries_opened", &[("folder", &folder.display().to_string())])),
            Err(_) => self.say(crate::i18n::format_message_id("ui.proofing_dictionaries_folder", &[("folder", &folder.display().to_string())])),
        }
    }

    /// The spelling pane beside the page: what the check found, in what language, and for the
    /// word chosen what it may have been meant to be, with Change, Change All, Ignore and Add to
    /// Dictionary.
    pub(super) fn spelling_panel(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if self.spelling.is_none() {
            // One read ahead is taken; none is asked for while the pane is closed.
            self.proofing.take_prepared();
            return self.publish_spell_marks(&ctx);
        }
        let ready = self.proofing.prepare(Duration::ZERO);
        if !ready && let Some(pane) = self.spelling.as_mut() {
            // What was found with the dictionary before says nothing about this language.
            (pane.found, pane.seen, pane.checked) = Default::default();
        }
        self.refresh_spelling();
        self.publish_spell_marks(&ctx);
        if self.prefer_navigation || self.spelling.is_none() {
            return;
        }
        let summary = self.spelling_summary();
        let (status, problem) = if ready { self.proofing.status() } else { (Status::NotChecked, None) };
        let native = matches!(status, Status::Checking { native: true });
        let tokens = self.tokens;
        let Some(pane) = self.spelling.as_ref() else { return };
        let places = pane.found.places.clone();
        let (other, checked) = (pane.found.other_script, pane.checked);
        let current = pane.current.min(places.len().saturating_sub(1));
        let chosen = places.get(current).cloned();
        let suggested = chosen.as_ref().map(|p| self.proofing.proofer().poll_suggestions(&p.word, SUGGESTIONS));
        let looking = suggested == Some(None);
        let suggestions = suggested.flatten().unwrap_or_default();
        // The dictionary may have come in just after the page was to be checked with it.
        if looking || !ready || (!checked && self.editor.is_some()) {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        let language = if ready { display_name(&self.proofing.language()) } else { String::new() };
        let (mut close, mut pick, mut action) = (false, None, None::<SpellAction>);
        let panel = if self.compact {
            egui::Panel::right("spelling-compact").resizable(false).exact_size(ui.available_width())
        } else {
            egui::Panel::right("spelling").resizable(true).default_size(300.0).size_range(240.0..=(ui.available_width() - 324.0).clamp(240.0, 600.0))
        };
        panel.show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.strong(crate::tl_id!("ui.spelling"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(crate::tl_id!("ui.close")).on_hover_text(crate::tl_id!("ui.spelling_close_tip")).clicked() {
                        close = true;
                    }
                });
            });
            ui.label(egui::RichText::new(&summary).small().color(tokens.muted));
            let from = if native {
                crate::i18n::format_message_id(
                    "ui.spelling_from_native",
                    &[("language", &language), ("checker", notecraft_proofing::Proofer::native_name())],
                )
            } else {
                crate::i18n::format_message_id("ui.spelling_from_dictionary", &[("language", &language)])
            };
            if matches!(status, Status::Checking { .. }) {
                ui.label(egui::RichText::new(from).small().color(tokens.muted));
            }
            if let Some(problem) = &problem {
                ui.label(
                    egui::RichText::new(crate::i18n::format_message_id("ui.spelling_dictionary_unreadable", &[("why", problem)]))
                        .small()
                        .color(tokens.muted),
                );
            }
            if matches!(status, Status::NoDictionary) {
                ui.label(egui::RichText::new(crate::tl_id!("ui.spelling_how_to_add")).small().color(tokens.muted));
                if ui.button(crate::tl_id!("ui.proofing_add_dictionaries")).clicked() {
                    action = Some(SpellAction::OpenDictionaries);
                }
            }
            if other > 0 {
                ui.label(
                    egui::RichText::new(crate::i18n::format_message_id(
                        "ui.spelling_other_script",
                        &[("count", &other.to_string()), ("language", &language)],
                    ))
                    .small()
                    .color(tokens.muted),
                );
            }
            ui.separator();
            if let Some(word) = &chosen {
                ui.label(egui::RichText::new(crate::tl_id!("ui.spelling_not_in_dictionary")).small().color(tokens.muted));
                ui.label(egui::RichText::new(&word.word).strong().size(16.0).color(tokens.text));
                ui.add_space(2.0);
                ui.label(egui::RichText::new(crate::tl_id!("ui.spelling_suggestions")).small().color(tokens.muted));
                if looking {
                    ui.spinner();
                } else if suggestions.is_empty() {
                    ui.label(egui::RichText::new(crate::tl_id!("ui.spelling_no_suggestions")).color(tokens.muted));
                }
                for s in &suggestions {
                    let tip = crate::i18n::format_message_id("ui.spelling_change_to", &[("word", &word.word), ("with", s)]);
                    if ui.add(egui::Button::new(s.as_str()).min_size(egui::vec2(ui.available_width(), 0.0))).on_hover_text(tip).clicked() {
                        action = Some(SpellAction::Change(word.clone(), s.clone()));
                    }
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let first = suggestions.first().cloned();
                    if ui
                        .add_enabled(first.is_some(), egui::Button::new(crate::tl_id!("ui.spelling_change")))
                        .on_hover_text(crate::tl_id!("ui.spelling_change_tip"))
                        .clicked()
                        && let Some(with) = first.clone()
                    {
                        action = Some(SpellAction::Change(word.clone(), with));
                    }
                    if ui
                        .add_enabled(first.is_some(), egui::Button::new(crate::tl_id!("ui.spelling_change_all")))
                        .on_hover_text(crate::tl_id!("ui.spelling_change_all_tip"))
                        .clicked()
                        && let Some(with) = first
                    {
                        action = Some(SpellAction::ChangeAll(word.word.clone(), with));
                    }
                    if ui.button(crate::tl_id!("ui.spelling_ignore")).on_hover_text(crate::tl_id!("ui.spelling_ignore_tip")).clicked() {
                        action = Some(SpellAction::Ignore(word.word.clone()));
                    }
                    if ui.button(crate::tl_id!("ui.spelling_add")).on_hover_text(crate::tl_id!("ui.spelling_add_tip")).clicked() {
                        action = Some(SpellAction::Add(word.word.clone()));
                    }
                });
                ui.separator();
            }
            egui::ScrollArea::vertical().id_salt("spelling-list").auto_shrink([false, false]).show(ui, |ui| {
                for (n, place) in places.iter().enumerate() {
                    ui.push_id(n, |ui| {
                        let label = crate::i18n::format_message_id("ui.spelling_go_to_word", &[("word", &place.word)]);
                        let row = ui.selectable_label(n == current, place.word.as_str()).on_hover_text(label);
                        if row.clicked() {
                            pick = Some(n);
                        }
                    });
                }
            });
        });
        if close {
            self.toggle_spelling();
            self.publish_spell_marks(&ctx);
            return;
        }
        if let Some(n) = pick {
            if let Some(pane) = self.spelling.as_mut() {
                pane.current = n;
            }
            if let Some(p) = places.get(n) {
                self.go_to_word(&ctx, (p.block, p.cell, p.start, p.end));
            }
        }
        match action {
            Some(SpellAction::Change(place, with)) => self.spelling_change((place.block, place.cell, place.start, place.end), &place.word, &with),
            Some(SpellAction::ChangeAll(word, with)) => self.spelling_change_all(&word, &with),
            Some(SpellAction::Ignore(word)) => self.spelling_ignore(&word),
            Some(SpellAction::Add(word)) => self.spelling_add(&word),
            Some(SpellAction::OpenDictionaries) => self.open_dictionaries(),
            None => {}
        }
    }

    /// Review > Thesaurus (Shift+F7): opens the thesaurus on the word at the caret, or closes it.
    pub(super) fn toggle_thesaurus(&mut self) {
        if self.prefer_navigation && self.thesaurus.is_some() {
            self.prefer_navigation = false;
            return;
        }
        if self.thesaurus.take().is_some() {
            return;
        }
        let Some(page) = self.editor.as_ref().map(|ed| ed.dir.clone()) else {
            self.say(crate::tl_id!("ui.open_a_page_first"));
            return;
        };
        let (place, query) = match self.caret_word() {
            Some((place, word)) => (Some(place), word),
            None => (None, String::new()),
        };
        self.prefer_navigation = false;
        self.thesaurus = Some(ThesaurusPane { page, place, query, looked: None, focus: true });
        self.look_up_thesaurus();
    }

    /// Looks up the word in the thesaurus box, in the proofing language.
    fn look_up_thesaurus(&mut self) {
        let Some(query) = self.thesaurus.as_ref().map(|p| p.query.trim().to_string()) else { return };
        if query.is_empty() {
            if let Some(pane) = self.thesaurus.as_mut() {
                pane.looked = None;
            }
            return;
        }
        let language = self.proofing.language();
        let found = match self.proofing.thesaurus(&language) {
            Ok(Some((tag, thesaurus))) => Lookup::Meanings { language: tag, meanings: thesaurus.lookup(&query) },
            Ok(None) => Lookup::NoThesaurus { language },
            Err(e) => Lookup::Broken(e),
        };
        let message = match &found {
            Lookup::Meanings { meanings, .. } if meanings.is_empty() => crate::i18n::format_message_id("ui.thesaurus_nothing", &[("word", &query)]),
            Lookup::Meanings { meanings, .. } => {
                crate::i18n::format_message_id("ui.thesaurus_found", &[("word", &query), ("count", &meanings.len().to_string())])
            }
            Lookup::NoThesaurus { language } => crate::i18n::format_message_id("ui.thesaurus_none", &[("language", &display_name(language))]),
            Lookup::Broken(why) => crate::i18n::format_message_id("ui.thesaurus_unreadable", &[("why", why)]),
        };
        if let Some(pane) = self.thesaurus.as_mut() {
            pane.looked = Some((query, found));
        }
        self.say(message);
    }

    /// The thesaurus beside the page: the word, its meanings each with its words, and Insert to
    /// put one in place of the word on the page. Clicking a word looks that word up in turn.
    pub(super) fn thesaurus_panel(&mut self, ui: &mut Ui) {
        if self.thesaurus.as_ref().is_some_and(|p| self.editor.as_ref().is_none_or(|ed| ed.dir != p.page)) {
            self.thesaurus = None;
        }
        if self.prefer_navigation {
            return;
        }
        let Some(pane) = self.thesaurus.as_mut() else { return };
        let tokens = self.tokens;
        let (mut close, mut look, mut insert, mut open) = (false, None::<String>, None::<String>, false);
        let on_page = pane.place.is_some();
        let field_id = egui::Id::new(("thesaurus-field", ui.ctx().viewport_id()));
        let panel = if self.compact {
            egui::Panel::right("thesaurus-compact").resizable(false).exact_size(ui.available_width())
        } else {
            egui::Panel::right("thesaurus").resizable(true).default_size(280.0).size_range(220.0..=(ui.available_width() - 324.0).clamp(220.0, 560.0))
        };
        panel.show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.strong(crate::tl_id!("ui.thesaurus"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(crate::tl_id!("ui.close")).on_hover_text(crate::tl_id!("ui.thesaurus_close_tip")).clicked() {
                        close = true;
                    }
                });
            });
            ui.horizontal(|ui| {
                let name = ui.label(crate::tl_id!("ui.thesaurus_word"));
                let field = ui.add(egui::TextEdit::singleline(&mut pane.query).id(field_id).desired_width(150.0)).labelled_by(name.id);
                if pane.focus {
                    field.request_focus();
                    pane.focus = false;
                }
                if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    look = Some(pane.query.clone());
                }
                if ui.button(crate::tl_id!("ui.thesaurus_look_up")).clicked() {
                    look = Some(pane.query.clone());
                }
            });
            ui.separator();
            match pane.looked.as_ref().map(|(_, l)| l) {
                None => {
                    ui.label(egui::RichText::new(crate::tl_id!("ui.thesaurus_put_caret")).small().color(tokens.muted));
                }
                Some(Lookup::NoThesaurus { language }) => {
                    ui.label(
                        egui::RichText::new(crate::i18n::format_message_id("ui.thesaurus_none", &[("language", &display_name(language))]))
                            .color(tokens.muted),
                    );
                    ui.label(egui::RichText::new(crate::tl_id!("ui.thesaurus_how_to_add")).small().color(tokens.muted));
                    if ui.button(crate::tl_id!("ui.proofing_add_dictionaries")).clicked() {
                        open = true;
                    }
                }
                Some(Lookup::Broken(why)) => {
                    ui.label(egui::RichText::new(crate::i18n::format_message_id("ui.thesaurus_unreadable", &[("why", why)])).color(tokens.muted));
                }
                Some(Lookup::Meanings { meanings, .. }) if meanings.is_empty() => {
                    let word = pane.looked.as_ref().map(|(w, _)| w.clone()).unwrap_or_default();
                    ui.label(egui::RichText::new(crate::i18n::format_message_id("ui.thesaurus_nothing", &[("word", &word)])).color(tokens.muted));
                }
                Some(Lookup::Meanings { language, meanings }) => {
                    ui.label(egui::RichText::new(display_name(language)).small().color(tokens.muted));
                    egui::ScrollArea::vertical().id_salt("thesaurus-list").auto_shrink([false, false]).show(ui, |ui| {
                        for (n, meaning) in meanings.iter().enumerate() {
                            ui.push_id(n, |ui| {
                                if !meaning.part.is_empty() {
                                    ui.label(egui::RichText::new(&meaning.part).italics().small().color(tokens.muted));
                                }
                                for word in &meaning.words {
                                    ui.horizontal(|ui| {
                                        // Each named for its word, so a screen reader tells the
                                        // rows apart; the name keeps the words that are shown.
                                        let tip = crate::i18n::format_message_id("ui.thesaurus_look_up_word", &[("word", word)]);
                                        let link = ui.link(word.as_str());
                                        link.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Link, true, &tip));
                                        if link.on_hover_text(&tip).clicked() {
                                            look = Some(word.clone());
                                        }
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            let label = crate::i18n::format_message_id("ui.thesaurus_insert_word", &[("word", word)]);
                                            let button = ui.add_enabled(on_page, egui::Button::new(crate::tl_id!("ui.thesaurus_insert")).small());
                                            button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, on_page, &label));
                                            if button.on_hover_text(&label).clicked() {
                                                insert = Some(word.clone());
                                            }
                                        });
                                    });
                                }
                                ui.add_space(4.0);
                            });
                        }
                    });
                }
            }
        });
        if close {
            self.thesaurus = None;
            return;
        }
        if open {
            self.open_dictionaries();
        }
        if let Some(word) = look {
            if let Some(pane) = self.thesaurus.as_mut() {
                pane.query = word;
            }
            self.look_up_thesaurus();
        }
        if let Some(with) = insert {
            let Some((place, expected)) = self.thesaurus.as_ref().and_then(|p| {
                let place = p.place?;
                let ed = self.editor.as_ref()?;
                let b = ed.blocks.get(place.0)?;
                let text = match place.1 {
                    Some(c) => pageedit::cell_text(b, c)?,
                    None => pageedit::caret_text(b),
                };
                Some((place, spelling::slice(&text, (place.2, place.3))))
            }) else {
                return;
            };
            if self.replace_word(place, &expected, &with) {
                let end = place.2 + with.chars().count();
                if let Some(pane) = self.thesaurus.as_mut() {
                    pane.place = Some((place.0, place.1, place.2, end));
                }
                self.say(crate::i18n::format_message_id("ui.spelling_changed", &[("word", &expected), ("with", &with)]));
            }
        }
    }

    /// What the control channel's `inspect` shows of spelling and the thesaurus.
    pub(super) fn proofing_state(&self) -> serde_json::Value {
        let (language, status) = self.proofing.known();
        let status = match status {
            Some(Status::Checking { native: true }) => "native",
            Some(Status::Checking { native: false }) => "dictionary",
            Some(Status::NoDictionary) => "no-dictionary",
            Some(Status::NotChecked) => "not-checked",
            None => "not-loaded",
        };
        serde_json::json!({
            "language": language,
            "chosen": self.proofing.chosen(),
            "status": status,
            "spelling": self.spelling.as_ref().map(|p| serde_json::json!({
                "current": p.current,
                "otherScript": p.found.other_script,
                "words": p.found.places.iter().map(|w| serde_json::json!({
                    "word": w.word, "block": w.block, "cell": w.cell.map(|(r, c)| [r, c]), "start": w.start, "end": w.end,
                })).collect::<Vec<_>>(),
            })),
            "thesaurus": self.thesaurus.as_ref().map(|p| serde_json::json!({
                "query": p.query,
                "place": p.place.map(|(b, c, s, e)| serde_json::json!({"block": b, "cell": c.map(|(r, c)| [r, c]), "start": s, "end": e})),
                "meanings": match p.looked.as_ref().map(|(_, l)| l) {
                    Some(Lookup::Meanings { meanings, .. }) => meanings.iter().map(|m| serde_json::json!({"part": m.part, "words": m.words})).collect::<Vec<_>>(),
                    _ => Vec::new(),
                },
                "missing": matches!(p.looked.as_ref().map(|(_, l)| l), Some(Lookup::NoThesaurus { .. })),
            })),
        })
    }
}

/// What a button in the spelling pane asked for.
enum SpellAction {
    Change(Place, String),
    ChangeAll(String, String),
    Ignore(String),
    Add(String),
    OpenDictionaries,
}
