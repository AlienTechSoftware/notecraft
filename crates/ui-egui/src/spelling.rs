//! Review > Spelling, Language and Thesaurus for the open page (issues #276 and #524).
//!
//! The words checked are the page's prose as the caret counts it, block by block and cell by
//! cell, so a place found is a place the caret can go and a word can be put in place of. Code,
//! maths, pictures, the title's echo under the title and the page's date are not prose. Both page
//! formats are read into the same blocks, so the same words are found in either.
//!
//! [`Proofing`] holds what the window knows: the dictionaries found, the proofing language chosen
//! (kept in the settings, apart from the language NoteCraft's own words are in), the checker for
//! it, the words ignored until NoteCraft is closed, and the thesauri read so far.

use crate::offthread::{self, Answer};
use crate::pageedit;
use notecraft_formats::Block;
use notecraft_proofing::{Catalog, Personal, Proofer, Status, Thesaurus};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::mpsc::Receiver;
use std::time::Duration;

/// The setting the proofing language is kept under. Empty, or not there, is Automatic.
pub const LANGUAGE_KEY: &str = "proofing_language";

/// One word spelt wrong: the block, the table cell for one in a table, where it starts and ends
/// in the characters the caret counts, and the word itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub block: usize,
    pub cell: Option<(usize, usize)>,
    pub start: usize,
    pub end: usize,
    pub word: String,
}

/// What a check of a page found: the words spelt wrong in reading order, and how many words
/// were passed over for being in another script than the proofing language's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub places: Vec<Place>,
    pub other_script: usize,
}

fn add(found: &mut Found, proofer: &Proofer, block: usize, cell: Option<(usize, usize)>, text: &str, prose: &[(usize, usize)]) {
    let (wrong, other) = proofer.misspelled(text, prose);
    found.other_script += other;
    let chars: Vec<char> = text.chars().collect();
    found.places.extend(wrong.into_iter().map(|(start, end)| Place { block, cell, start, end, word: chars[start..end].iter().collect() }));
}

/// The spelling entries for the page's menu (issue #276): the word spelt wrong that the caret
/// is on, where it is (block, table cell, first and last character), and what it may have been
/// meant to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpellMenu {
    pub place: (usize, Option<(usize, usize)>, usize, usize),
    pub word: String,
    pub suggestions: Vec<String>,
}

/// The words spelt wrong on a page, in reading order: table cells row by row.
pub fn check(blocks: &[Block], proofer: &Proofer, shown_title: &str) -> Found {
    let mut found = Found::default();
    for (at, block) in blocks.iter().enumerate() {
        if let Some((rows, columns)) = pageedit::table_size(block) {
            for row in 0..rows {
                for column in 0..columns {
                    if let Some((text, prose)) = pageedit::cell_prose(block, (row, column)) {
                        add(&mut found, proofer, at, Some((row, column)), &text, &prose);
                    }
                }
            }
            continue;
        }
        if pageedit::is_title_echo(blocks, at, shown_title) || pageedit::is_page_stamp(blocks, at) {
            continue;
        }
        if let Some((text, prose)) = pageedit::prose_of(block) {
            add(&mut found, proofer, at, None, &text, &prose);
        }
    }
    found
}

/// The word at character `at` of `text`, or touching it from either side, as a character range.
pub fn word_at(text: &str, at: usize) -> Option<(usize, usize)> {
    let len = text.chars().count();
    notecraft_proofing::words(text, &[(0, len)]).into_iter().find(|&(a, b)| a <= at && at <= b)
}

/// The last word that ends at or before character `at`: the word just written, when the caret
/// is after its full stop.
pub fn word_before(text: &str, at: usize) -> Option<(usize, usize)> {
    let len = text.chars().count();
    notecraft_proofing::words(text, &[(0, len)]).into_iter().rev().find(|&(_, b)| b <= at)
}

/// The words of a line, `text`, from `start` to `end` in characters.
pub fn slice(text: &str, (start, end): (usize, usize)) -> String {
    text.chars().skip(start).take(end.saturating_sub(start)).collect()
}

/// The window's spelling and thesaurus state; see the module's notes.
pub struct Proofing {
    /// The folders to look in when not the usual ones (tests).
    folders: Option<Vec<PathBuf>>,
    /// The person's own dictionaries folder, looked in first.
    user_folder: PathBuf,
    /// The words the person added, one per line.
    personal_path: PathBuf,
    catalog: Option<Catalog>,
    /// The language chosen when its dictionary was asked for, whether the dictionaries had been
    /// looked for by then, and what was found, while it is read away from the window's thread;
    /// then the language it was read for.
    preparing: Option<(String, bool, Receiver<Catalog>)>,
    prepared: Option<String>,
    proofer: Option<Proofer>,
    /// Why the chosen language's dictionary could not be read, when it could not.
    problem: Option<String>,
    /// The same for the person's own words.
    personal_problem: Option<String>,
    /// The person's own words where they have no file (the browser), for the next checker.
    session_words: Option<Personal>,
    thesauri: HashMap<String, Result<Rc<Thesaurus>, String>>,
    /// The language chosen; empty is Automatic.
    chosen: String,
    /// The system's language, for Automatic.
    system: Option<String>,
    ignored: Vec<String>,
}

impl Proofing {
    /// The state for settings kept at `settings_file`: the person's dictionaries folder and their
    /// own words sit beside it.
    pub fn new(settings_file: &Path, chosen: String) -> Proofing {
        let dir = settings_file.parent().map(Path::to_path_buf).unwrap_or_default();
        Proofing {
            folders: None,
            user_folder: dir.join("dictionaries"),
            personal_path: dir.join("dictionary.txt"),
            catalog: None,
            preparing: None,
            prepared: None,
            proofer: None,
            problem: None,
            personal_problem: None,
            session_words: None,
            thesauri: HashMap::new(),
            chosen,
            system: sys_locale::get_locale(),
            ignored: Vec::new(),
        }
    }

    /// Looks in these folders only, never the platform's own checker, and takes `system` as the system's language.
    pub fn with_folders(mut self, folders: Vec<PathBuf>, system: Option<&str>) -> Proofing {
        self.folders = Some(folders);
        self.system = system.map(str::to_string);
        self.catalog = None;
        self.preparing = None;
        self.prepared = None;
        self.proofer = None;
        self
    }

    /// The person's own dictionaries folder, where a Hunspell dictionary or a thesaurus can be
    /// put to be found.
    pub fn user_folder(&self) -> &Path {
        &self.user_folder
    }

    /// What was found, looked for the first time it is asked.
    pub fn catalog(&mut self) -> &Catalog {
        if self.catalog.is_none() {
            let catalog = match &self.folders {
                Some(folders) => Catalog::scan(folders),
                None => Catalog::of_computer(&self.user_folder),
            };
            log::info!("proofing: languages {:?}, thesauri {:?}", catalog.languages(), catalog.thesaurus_languages());
            self.catalog = Some(catalog);
        }
        self.catalog.get_or_insert_with(Catalog::default)
    }

    /// Looks for the dictionaries again next time, so one just put in a folder is found.
    pub fn forget_scan(&mut self) {
        self.catalog = None;
        self.preparing = None;
        self.prepared = None;
        self.proofer = None;
        self.thesauri.clear();
    }

    /// The language words are checked in and what the checker can do, as far as is known
    /// without looking: `None` before the checker is first needed.
    pub fn known(&self) -> (String, Option<Status>) {
        match &self.proofer {
            Some(p) => (p.tag().to_string(), Some(p.status())),
            None if !self.chosen.is_empty() => (self.chosen.clone(), None),
            None => (self.system.clone().unwrap_or_default(), None),
        }
    }

    /// Whether the dictionaries have been looked for yet.
    pub fn scanned(&self) -> bool {
        self.catalog.is_some()
    }

    /// The languages spelling can be checked in.
    pub fn languages(&mut self) -> Vec<String> {
        self.catalog().languages()
    }

    /// The language chosen; empty is Automatic.
    pub fn chosen(&self) -> &str {
        &self.chosen
    }

    /// The language Automatic checks in now.
    pub fn automatic(&mut self) -> Option<String> {
        let system = self.system.clone();
        self.catalog().automatic(system.as_deref())
    }

    /// The language words are checked in: the one chosen, else Automatic's, else the system's
    /// (which then has no dictionary, and says so).
    pub fn language(&mut self) -> String {
        if !self.chosen.is_empty() {
            return self.chosen.clone();
        }
        self.automatic().or_else(|| self.system.clone()).unwrap_or_else(|| "en-US".to_string())
    }

    /// Chooses the language; empty is Automatic. The words ignored stay ignored.
    pub fn choose(&mut self, tag: &str) {
        self.chosen = tag.to_string();
        self.proofer = None;
        self.problem = None;
    }

    /// Whether the dictionary is in memory, so that asking for the checker holds nothing up. If
    /// not, it is read away from the window's thread, and waited for `wait` at most.
    pub fn prepare(&mut self, wait: Duration) -> bool {
        if self.proofer.is_some() || self.prepared.as_ref() == Some(&self.chosen) {
            return true;
        }
        // One that is for a language chosen before is let go.
        if let Some((chosen, looked, coming)) = self.preparing.take().filter(|(chosen, ..)| *chosen == self.chosen) {
            match coming.recv_timeout(wait) {
                // The dictionaries were looked for again meanwhile: the one now chosen may be
                // another, and is read from what that found.
                Ok(_) if !looked && self.catalog.is_some() => {}
                Ok(catalog) => return self.now_prepared(Some(catalog)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    self.preparing = Some((chosen, looked, coming));
                    return false;
                }
                // Nothing came of it: it is read as it is asked for.
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return self.now_prepared(None),
            }
        }
        let (catalog, folders, user) = (self.catalog.clone(), self.folders.clone(), self.user_folder.clone());
        let (chosen, system, looked) = (self.chosen.clone(), self.system.clone(), catalog.is_some());
        let read = move || {
            let catalog = catalog.unwrap_or_else(|| match &folders {
                Some(folders) => Catalog::scan(folders),
                None => Catalog::of_computer(&user),
            });
            let tag = if chosen.is_empty() { catalog.automatic(system.as_deref()) } else { Some(chosen) };
            // Why one cannot be read is said when the checker is opened.
            let _ = tag.map(|tag| catalog.preload(&tag));
            catalog
        };
        match offthread::ask("notecraft-dictionary", wait, read) {
            Answer::Here(catalog) => self.now_prepared(Some(catalog)),
            Answer::Coming(coming) => {
                self.preparing = Some((self.chosen.clone(), looked, coming));
                false
            }
        }
    }

    fn now_prepared(&mut self, catalog: Option<Catalog>) -> bool {
        self.catalog = catalog.or(self.catalog.take());
        self.prepared = Some(self.chosen.clone());
        true
    }

    /// Takes a dictionary that has been read since it was asked for, without asking for one.
    pub fn take_prepared(&mut self) {
        if self.preparing.as_ref().is_some_and(|(chosen, ..)| *chosen == self.chosen) {
            self.prepare(Duration::ZERO);
        }
    }

    /// Lets go of the words of the page last checked: another page is open, or its section locked.
    pub fn clear_page(&mut self) {
        if let Some(proofer) = self.proofer.as_mut() {
            proofer.clear_page();
        }
    }

    /// The checker for the language, opened the first time it is asked.
    pub fn proofer(&mut self) -> &mut Proofer {
        if self.proofer.is_none() {
            let tag = self.language();
            // A personal dictionary that cannot be read is reported, and adding a word
            // refuses until it can be.
            let (personal, personal_problem) = match self.session_words.clone().map_or_else(|| Personal::load(&self.personal_path), Ok) {
                Ok(personal) => (personal, None),
                Err(e) => {
                    let why = format!("{}: {e}", self.personal_path.display());
                    (Personal::unreadable(&self.personal_path), Some(why))
                }
            };
            let (mut proofer, problem) = Proofer::open(self.catalog(), &tag, personal);
            for word in &self.ignored {
                proofer.ignore(word);
            }
            for problem in problem.iter().chain(&personal_problem) {
                log::warn!("proofing: {problem}");
            }
            self.problem = problem;
            self.personal_problem = personal_problem;
            self.proofer = Some(proofer);
        }
        self.proofer.get_or_insert_with(|| Proofer::open(&Catalog::default(), "en-US", Personal::default()).0)
    }

    /// What the checker can do, and why not when it cannot.
    pub fn status(&mut self) -> (Status, Option<String>) {
        let status = self.proofer().status();
        (status, self.problem.clone().or_else(|| self.personal_problem.clone()))
    }

    /// Passes over a word everywhere until NoteCraft is closed.
    pub fn ignore(&mut self, word: &str) {
        self.ignored.push(word.to_string());
        self.proofer().ignore(word);
    }

    /// Adds a word to the person's dictionary.
    pub fn add(&mut self, word: &str) -> std::io::Result<()> {
        self.proofer().add(word)?;
        self.session_words = Some(self.proofer().personal()).filter(|personal| !personal.has_file()).cloned();
        // The file was just read and written, so whatever was wrong with it is over.
        self.personal_problem = None;
        Ok(())
    }

    /// The thesaurus for `tag`, read the first time it is asked. `Ok(None)` when there is none
    /// for that language; `Err` when there is one and it could not be read.
    pub fn thesaurus(&mut self, tag: &str) -> Result<Option<(String, Rc<Thesaurus>)>, String> {
        let Some((found, path)) = self.catalog().thesaurus(tag).map(|(t, p)| (t.to_string(), p.to_path_buf())) else { return Ok(None) };
        let read = self.thesauri.entry(found.clone()).or_insert_with(|| Thesaurus::open(&path).map(Rc::new));
        match read {
            Ok(t) => Ok(Some((found, Rc::clone(t)))),
            Err(e) => Err(e.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_formats::markdown::parse;

    struct Small;
    impl notecraft_proofing::Engine for Small {
        fn check(&self, word: &str) -> bool {
            ["The", "the", "cat", "sat", "on", "mat", "Name", "a", "code"].contains(&word)
        }
        fn suggest(&self, _: &str) -> Vec<String> {
            Vec::new()
        }
    }

    fn proofer() -> Proofer {
        Proofer::with_engine("en-US", Box::new(Small), Personal::default())
    }

    #[test]
    fn the_page_is_checked_as_the_caret_counts_it_and_code_is_left_alone() {
        let blocks = parse("The cat **szat** on `teh` mat\n\n| Name |\n|---|\n| catt |\n\n```\nteh\n```\n");
        let found = check(&blocks, &proofer(), "");
        let words: Vec<_> = found.places.iter().map(|p| (p.block, p.cell, p.start, p.end, p.word.as_str())).collect();
        assert_eq!(words, vec![(0, None, 8, 12, "szat"), (1, Some((1, 0)), 0, 4, "catt")], "{found:?}");
    }

    #[test]
    fn a_word_is_found_round_the_caret() {
        assert_eq!(word_at("the quick fox", 5), Some((4, 9)));
        assert_eq!(word_at("the quick fox", 9), Some((4, 9)), "touching its end");
        assert_eq!(word_at("the quick fox", 3), Some((0, 3)));
        assert_eq!(word_at("  ", 1), None);
        assert_eq!(word_before("the quick fox.", 14), Some((10, 13)), "after the full stop");
        assert_eq!(slice("the quick fox", (4, 9)), "quick");
    }

    #[test]
    fn automatic_follows_the_system_and_a_choice_is_kept_apart() {
        let dicts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../proofing/tests/fixtures/dicts");
        let t = std::env::temp_dir().join(format!("nc-spelling-{}", std::process::id()));
        let mut p = Proofing::new(&t.join("settings.toml"), String::new()).with_folders(vec![dicts], Some("en-GB"));
        assert_eq!(p.languages(), ["en-US"]);
        assert_eq!(p.automatic().as_deref(), Some("en-US"), "the system's language for another region");
        assert_eq!(p.language(), "en-US");
        assert_eq!(p.status().0, Status::Checking { native: false });
        p.choose("fr-FR");
        assert_eq!(p.status().0, Status::NoDictionary, "a language with no dictionary says so");
        p.choose("");
        assert!(!p.proofer().is_correct("speling"));
        p.ignore("speling");
        p.choose("en-US");
        assert!(p.proofer().is_correct("speling"), "an ignored word stays ignored in the new checker");
        let (tag, th) = p.thesaurus("en-GB").expect("read").expect("found");
        assert_eq!(tag, "en-US");
        assert!(!th.lookup("happy").is_empty());
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn an_unreadable_personal_dictionary_is_reported_until_a_word_is_saved_again() {
        let dicts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../proofing/tests/fixtures/dicts");
        let t = notecraft_store::testing::TempDir::new("personal-dictionary");
        let words = t.path().join("dictionary.txt");
        std::fs::write(&words, b"caf\xe9\n").expect("dictionary");
        let mut p = Proofing::new(&t.path().join("settings.toml"), String::new()).with_folders(vec![dicts], Some("en-US"));
        assert!(p.status().1.is_some_and(|why| why.contains("dictionary.txt")));
        p.add("speling").expect_err("the file is still unreadable");
        assert!(p.status().1.is_some(), "still reported");
        assert!(!p.proofer().is_correct("speling"));
        std::fs::write(&words, "szat\n").expect("repaired");
        p.add("speling").expect("saved");
        assert_eq!(p.status().1, None);
        assert!(p.proofer().is_correct("szat"), "a word from the file is known without a restart");
        assert_eq!(std::fs::read_to_string(&words).expect("dictionary").lines().skip(1).collect::<Vec<_>>(), ["speling", "szat"]);
    }

    #[test]
    fn words_added_without_a_file_outlast_a_change_of_language() {
        let dicts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../proofing/tests/fixtures/dicts");
        let t = notecraft_store::testing::TempDir::new("session-words");
        let mut p = Proofing::new(&t.path().join("settings.toml"), "en-US".to_string()).with_folders(vec![dicts], Some("en-US"));
        // As in the browser: a checker whose personal words have no file.
        p.proofer = Some(proofer());
        p.add("speling").expect("kept in memory");
        p.choose("fr-FR");
        assert_eq!(p.status().0, Status::NoDictionary);
        p.choose("en-US");
        assert!(p.proofer().is_correct("speling"));
        assert!(!t.path().join("dictionary.txt").exists());
    }

    #[test]
    fn dictionaries_found_while_one_is_read_are_kept_and_read_too() {
        let t = notecraft_store::testing::TempDir::new("read-ahead");
        let add = |tag: &str| {
            std::fs::write(t.path().join(format!("{tag}.aff")), "SET UTF-8\n").expect("affixes");
            std::fs::write(t.path().join(format!("{tag}.dic")), format!("1\nword-{tag}\n")).expect("dictionary");
        };
        let folders = vec![t.path().to_owned()];
        let mut p = Proofing::new(&t.path().join("settings.toml"), String::new()).with_folders(folders.clone(), Some("de-DE"));
        p.take_prepared();
        assert!(!p.scanned() && p.preparing.is_none(), "nothing was asked for");

        // Read ahead with one dictionary there; then another is put there, and the Language menu
        // looks before word comes back.
        add("en_US");
        let english = Catalog::scan(&folders);
        let (tx, coming) = std::sync::mpsc::channel();
        p.preparing = Some((String::new(), false, coming));
        add("de_DE");
        assert_eq!(p.languages(), ["de-DE", "en-US"]);
        tx.send(english).expect("still wanted");
        let end = std::time::Instant::now() + Duration::from_secs(20);
        while p.prepared.is_none() {
            assert!(std::time::Instant::now() < end, "it was not read");
            p.take_prepared();
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(p.automatic().as_deref(), Some("de-DE"));
        assert_eq!(p.catalog().preload("de-DE"), Ok(false), "it is in memory already");
    }
}
