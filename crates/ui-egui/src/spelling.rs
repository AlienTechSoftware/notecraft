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

use crate::pageedit;
use crate::speller::{Opening, Speller};
use notecraft_formats::Block;
use notecraft_proofing::{Catalog, Personal, Proofer, Status, Thesaurus};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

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

/// One line of a page, or a table's cell, with the ranges of it that are prose.
#[derive(Clone, Debug)]
pub struct Line {
    pub block: usize,
    pub cell: Option<(usize, usize)>,
    pub text: String,
    pub prose: Vec<(usize, usize)>,
}

/// The words spelt wrong in `lines`, in their order.
pub fn check_lines(lines: &[Line], proofer: &Proofer) -> Found {
    let mut found = Found::default();
    for Line { block, cell, text, prose } in lines {
        let (wrong, other) = proofer.misspelled(text, prose);
        found.other_script += other;
        let chars: Vec<char> = text.chars().collect();
        let place = |(start, end): (usize, usize)| Place { block: *block, cell: *cell, start, end, word: chars[start..end].iter().collect() };
        found.places.extend(wrong.into_iter().map(place));
    }
    found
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
    check_lines(&lines(blocks, shown_title), proofer)
}

/// What there is to check on a page, in reading order.
pub fn lines(blocks: &[Block], shown_title: &str) -> Vec<Line> {
    let mut out = Vec::new();
    for (at, block) in blocks.iter().enumerate() {
        if let Some((rows, columns)) = pageedit::table_size(block) {
            for row in 0..rows {
                for column in 0..columns {
                    if let Some((text, prose)) = pageedit::cell_prose(block, (row, column)) {
                        out.push(Line { block: at, cell: Some((row, column)), text, prose });
                    }
                }
            }
            continue;
        }
        if pageedit::is_title_echo(blocks, at, shown_title) || pageedit::is_page_stamp(blocks, at) {
            continue;
        }
        if let Some((text, prose)) = pageedit::prose_of(block) {
            out.push(Line { block: at, cell: None, text, prose });
        }
    }
    out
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
    speller: Option<Speller>,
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
            speller: None,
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
        self.speller = None;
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
        self.speller = None;
        self.thesauri.clear();
    }

    /// The language words are checked in and what the checker can do, as far as is known
    /// without looking: `None` before the checker is first needed.
    pub fn known(&self) -> (String, Option<Status>) {
        match self.speller.as_ref().and_then(Speller::opened) {
            Some((tag, status, _)) => (tag.clone(), Some(status.clone())),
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
        self.speller = None;
    }

    /// The checker for the language, which starts to open the first time it is asked.
    pub fn speller(&mut self) -> &mut Speller {
        let speller = match self.speller.take() {
            Some(speller) => speller,
            None => {
                let tag = self.language();
                let personal = Personal::load(&self.personal_path).words().map(str::to_string).collect();
                Speller::open(Opening { catalog: self.catalog().clone(), tag, personal, ignored: self.ignored.clone() })
            }
        };
        self.speller.insert(speller)
    }

    /// What the checker can do, and why not when it cannot; `None` until it is open.
    pub fn status(&self) -> Option<(Status, Option<String>)> {
        self.speller.as_ref().and_then(Speller::opened).map(|(_, status, problem)| (status.clone(), problem.clone()))
    }

    /// Whether the checker is still at something that was asked of it.
    pub fn busy(&self) -> bool {
        self.speller.as_ref().is_some_and(Speller::busy)
    }

    /// Waits for all that was asked of the checker.
    pub fn finish(&mut self) {
        if let Some(speller) = self.speller.as_mut() {
            speller.finish();
        }
    }

    /// Passes over a word everywhere until NoteCraft is closed.
    pub fn ignore(&mut self, word: &str) {
        self.ignored.push(word.to_string());
        self.speller().ignore(word);
    }

    /// Adds a word to the person's dictionary, as its file is now.
    pub fn add(&mut self, word: &str) -> std::io::Result<()> {
        let written = Personal::load(&self.personal_path).add(word);
        self.speller().add(word);
        written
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
        // Whether the checker, once it is open, finds nothing wrong with the word.
        let is_correct = |p: &mut Proofing, word: &str| {
            p.speller().check(lines(&parse(word), ""), std::time::Duration::ZERO);
            p.finish();
            p.speller().take_found().expect("checked").places.is_empty()
        };
        let status = |p: &mut Proofing| {
            is_correct(p, "a");
            p.status().map(|(status, _)| status)
        };
        let dicts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../proofing/tests/fixtures/dicts");
        let t = std::env::temp_dir().join(format!("nc-spelling-{}", std::process::id()));
        let mut p = Proofing::new(&t.join("settings.toml"), String::new()).with_folders(vec![dicts], Some("en-GB"));
        assert_eq!(p.languages(), ["en-US"]);
        assert_eq!(p.automatic().as_deref(), Some("en-US"), "the system's language for another region");
        assert_eq!(p.language(), "en-US");
        assert_eq!(status(&mut p), Some(Status::Checking { native: false }));
        p.choose("fr-FR");
        assert_eq!(status(&mut p), Some(Status::NoDictionary), "a language with no dictionary says so");
        p.choose("");
        assert!(!is_correct(&mut p, "speling"));
        p.ignore("speling");
        p.choose("en-US");
        assert!(is_correct(&mut p, "speling"), "an ignored word stays ignored in the new checker");
        let (tag, th) = p.thesaurus("en-GB").expect("read").expect("found");
        assert_eq!(tag, "en-US");
        assert!(!th.lookup("happy").is_empty());
        let _ = std::fs::remove_dir_all(&t);
    }
}
