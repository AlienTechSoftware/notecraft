//! A MyThes thesaurus (`th_xx_YY_v2.dat`), the format LibreOffice and many Linux systems use.
//!
//! The file's first line names its encoding. Each entry is a line `word|count` followed by
//! `count` lines of meanings, each `(part of speech)|synonym|synonym|...`. A synonym may carry
//! a note in brackets after it: `(similar term)`, `(generic term)`, `(antonym)`. Antonyms are
//! not offered in place of a word; the other notes are taken off.

use std::collections::HashMap;
use std::path::Path;

/// One meaning of a word: its part of speech (`noun`, or empty) and the words for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meaning {
    pub part: String,
    pub words: Vec<String>,
}

/// A whole thesaurus, in memory, by word in small letters.
#[derive(Clone, Debug, Default)]
pub struct Thesaurus {
    entries: HashMap<String, Vec<Meaning>>,
}

impl Thesaurus {
    /// Reads a thesaurus file.
    pub fn open(dat: &Path) -> Result<Thesaurus, String> {
        let bytes = std::fs::read(dat).map_err(|e| format!("{}: {e}", dat.display()))?;
        let first = bytes.split(|b| *b == b'\n').next().unwrap_or_default();
        let label = String::from_utf8_lossy(first).trim().replacen("ISO8859", "ISO-8859", 1);
        let encoding = encoding_rs::Encoding::for_label(label.as_bytes()).unwrap_or(encoding_rs::UTF_8);
        let (text, _, _) = encoding.decode(&bytes);
        Ok(Thesaurus::parse(&text))
    }

    /// Reads a thesaurus from its text, encoding line and all.
    pub fn parse(text: &str) -> Thesaurus {
        let mut entries: HashMap<String, Vec<Meaning>> = HashMap::new();
        let mut lines = text.lines().skip(1);
        while let Some(line) = lines.next() {
            let Some((word, count)) = line.rsplit_once('|') else { continue };
            let Ok(count) = count.trim().parse::<usize>() else { continue };
            // The count comes from the file and is not trusted with an
            // allocation: a huge one must not panic or abort the app. The
            // loop below stops at the end of the file either way.
            let mut meanings = Vec::with_capacity(count.min(16));
            for _ in 0..count {
                let Some(meaning) = lines.next() else { break };
                let mut parts = meaning.split('|');
                let part = parts.next().unwrap_or_default().trim().trim_matches(['(', ')']).trim();
                let part = if part == "-" { "" } else { part };
                let words: Vec<String> = parts
                    .map(str::trim)
                    .filter(|w| !w.is_empty() && !w.ends_with("(antonym)"))
                    .map(|w| match w.find(" (") {
                        Some(at) if w.ends_with(')') => w[..at].trim().to_string(),
                        _ => w.to_string(),
                    })
                    .filter(|w| !w.eq_ignore_ascii_case(word.trim()))
                    .collect();
                if !words.is_empty() {
                    meanings.push(Meaning { part: part.to_string(), words });
                }
            }
            if !meanings.is_empty() {
                entries.entry(word.trim().to_lowercase()).or_default().extend(meanings);
            }
        }
        Thesaurus { entries }
    }

    /// The meanings of `word`, as it is written or in small letters. A word that starts with a
    /// capital gets its synonyms capitalised the same way, so one can take its place at the start
    /// of a sentence.
    pub fn lookup(&self, word: &str) -> Vec<Meaning> {
        let Some(found) = self.entries.get(&word.trim().to_lowercase()) else { return Vec::new() };
        let capital = word.chars().next().is_some_and(char::is_uppercase) && word.chars().skip(1).any(char::is_lowercase);
        found
            .iter()
            .map(|m| Meaning {
                part: m.part.clone(),
                words: m
                    .words
                    .iter()
                    .map(|w| {
                        if capital {
                            let mut c = w.chars();
                            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
                        } else {
                            w.clone()
                        }
                    })
                    .collect(),
            })
            .collect()
    }

    /// How many words it has.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: &str = "UTF-8\nhappy|2\n(adj)|glad|cheerful (similar term)|sad (antonym)\n(adj)|felicitous|happy\nbig|1\n-|large|huge\nbroken|x\n";

    #[test]
    fn meanings_are_read_with_their_notes_taken_off() {
        let t = Thesaurus::parse(SMALL);
        assert_eq!(
            t.lookup("happy"),
            vec![
                Meaning { part: "adj".into(), words: vec!["glad".into(), "cheerful".into()] },
                Meaning { part: "adj".into(), words: vec!["felicitous".into()] }
            ]
        );
        assert_eq!(t.lookup("big"), vec![Meaning { part: String::new(), words: vec!["large".into(), "huge".into()] }]);
        assert!(t.lookup("missing").is_empty());
        assert_eq!(t.len(), 2, "an entry with no count is skipped");
    }

    #[test]
    fn a_huge_meaning_count_does_not_panic() {
        let t = Thesaurus::parse("UTF-8\nhappy|18446744073709551615\n(adj)|glad\n");
        assert_eq!(t.lookup("happy"), vec![Meaning { part: "adj".into(), words: vec!["glad".into()] }]);
        let t = Thesaurus::parse("UTF-8\nbig|100000000000\n-|large\n");
        assert_eq!(t.lookup("big"), vec![Meaning { part: String::new(), words: vec!["large".into()] }]);
    }

    #[test]
    fn a_capitalised_word_gets_capitalised_synonyms() {
        let t = Thesaurus::parse(SMALL);
        assert_eq!(t.lookup("Big")[0].words, ["Large", "Huge"]);
        assert_eq!(t.lookup("BIG")[0].words, ["large", "huge"], "capitals throughout are left alone");
    }

    #[test]
    fn a_latin1_file_is_decoded() {
        let t = std::env::temp_dir().join(format!("nc-thes-{}", std::process::id()));
        std::fs::create_dir_all(&t).expect("folder");
        std::fs::write(t.join("th_fr_FR_v2.dat"), b"ISO8859-1\ncaf\xe9|1\n(nom)|bistrot|estaminet\n").expect("dat");
        let th = Thesaurus::open(&t.join("th_fr_FR_v2.dat")).expect("read");
        assert_eq!(th.lookup("café")[0].words, ["bistrot", "estaminet"]);
        let _ = std::fs::remove_dir_all(&t);
    }
}
