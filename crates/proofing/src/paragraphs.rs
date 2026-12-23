//! Reuse a paragraph even when it moves, without keeping the text.

use super::{Proofer, TextKey, pt_br_words, text_key, words};
use std::collections::HashMap;
use std::mem::size_of;

type Range = (usize, usize);

#[derive(Default)]
pub(super) struct Paragraphs {
    entries: HashMap<TextKey, Vec<Paragraph>>,
    bytes: usize,
}

struct Paragraph {
    prose: Box<[Range]>,
    wrong: Vec<Miss>,
    other: usize,
    reused: bool,
}

struct Miss {
    range: Range,
    word: Word,
    // A Portuguese clitic can also become correct one part at a time.
    missing_parts: Vec<Word>,
}

struct Word {
    exact: TextKey,
    lower: TextKey,
}

impl Word {
    fn new(word: &str) -> Self {
        Self { exact: text_key(word), lower: text_key(&word.to_lowercase()) }
    }
}

impl Paragraphs {
    fn get(&mut self, key: &TextKey, prose: &[Range]) -> Option<&Paragraph> {
        let paragraph = self.entries.get_mut(key)?.iter_mut().find(|p| p.prose.as_ref() == prose)?;
        paragraph.reused = true;
        Some(paragraph)
    }

    fn insert(&mut self, key: TextKey, paragraph: Paragraph) {
        // Bound old edits as well as large pages. Include room for the map
        // and the list of variants when the same text has different markup.
        const BUDGET: usize = 1024 * 1024;
        let bytes = paragraph.bytes();
        if bytes > BUDGET {
            return;
        }
        if self.bytes + bytes > BUDGET {
            // Old versions of the line being typed are usually seen once.
            // Keep the lines the window has been asking for on every edit.
            self.bytes = 0;
            self.entries.retain(|_, variants| {
                variants.retain_mut(|p| {
                    if !std::mem::take(&mut p.reused) {
                        return false;
                    }
                    self.bytes += p.bytes();
                    true
                });
                !variants.is_empty()
            });
            if self.bytes + bytes > BUDGET {
                return;
            }
        }
        self.bytes += bytes;
        self.entries.entry(key).or_default().push(paragraph);
    }

    /// Ignore and Add only remove errors. No tokenization or dictionary lookup.
    pub(super) fn accept(&mut self, word: &str, personal: bool) {
        let key = text_key(word);
        let matches = |s: &Word| s.exact == key || personal && s.lower == key;
        for paragraph in self.entries.values_mut().flatten() {
            paragraph.wrong.retain_mut(|miss| {
                if matches(&miss.word) {
                    return false;
                }
                if miss.missing_parts.is_empty() {
                    return true;
                }
                miss.missing_parts.retain(|part| !matches(part));
                !miss.missing_parts.is_empty()
            });
        }
    }
}

impl Paragraph {
    fn bytes(&self) -> usize {
        let mut bytes = 128 + size_of_val(&*self.prose) + self.wrong.capacity() * size_of::<Miss>();
        for miss in &self.wrong {
            bytes += miss.missing_parts.capacity() * size_of::<Word>();
        }
        bytes
    }

    fn result(&self) -> (Vec<Range>, usize) {
        (self.wrong.iter().map(|miss| miss.range).collect(), self.other)
    }
}

impl Proofer {
    /// The words of `text` that are spelt wrong, as character ranges (see [`words`]), and how
    /// many words were passed over for being in another script.
    pub fn misspelled(&self, text: &str, prose: &[Range]) -> (Vec<Range>, usize) {
        if self.engine.is_none() {
            return (Vec::new(), 0);
        }
        let key = text_key(text);
        if let Some(paragraph) = self.paragraphs.borrow_mut().get(&key, prose) {
            return paragraph.result();
        }
        self.work.update(|mut work| {
            work.paragraphs += 1;
            work
        });
        let mut paragraph = Paragraph { prose: prose.into(), wrong: Vec::new(), other: 0, reused: false };
        let portuguese = self.tag.eq_ignore_ascii_case("pt-BR");
        let ranges = if portuguese { pt_br_words(text, prose) } else { words(text, prose) };
        let mut chars = text.chars();
        let mut previous = 0;
        for (a, b) in ranges {
            let word: String = chars.by_ref().skip(a - previous).take(b - a).collect();
            previous = b;
            if !self.in_script(&word) {
                paragraph.other += 1;
            } else if !self.correct_in_script(&word) {
                let mut missing_parts = Vec::new();
                if portuguese && word.contains('-') {
                    missing_parts = word.split('-').filter(|part| part.is_empty() || !self.is_correct(part)).map(Word::new).collect();
                    if missing_parts.is_empty() {
                        continue;
                    }
                }
                paragraph.wrong.push(Miss { range: (a, b), word: Word::new(&word), missing_parts });
            }
        }
        let result = paragraph.result();
        self.paragraphs.borrow_mut().insert(key, paragraph);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Hunspell, Personal};

    #[test]
    fn checking_a_paragraph_does_not_keep_its_text() {
        let dictionary = Hunspell::from_texts("SET UTF-8\n", "1\nword\n").unwrap();
        let checker = Proofer::with_engine("en-US", Box::new(dictionary), Personal::default());
        let text = "word ".repeat(4096);
        for _ in 0..2 {
            assert!(checker.misspelled(&text, &[(0, text.len())]).0.is_empty());
        }
        assert_eq!(checker.work().paragraphs, 1);
        assert!(checker.paragraphs.borrow().bytes < text.len(), "a copy of the paragraph survived the check");
    }
}
