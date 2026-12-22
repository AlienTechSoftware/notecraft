//! Only the checker that read the text keeps it. Reuse a paragraph even if
//! editing earlier in the page moved it or the same text occurs in a cell.

use super::{Proofer, pt_br_words, words};
use std::collections::HashMap;
use std::mem::size_of;

type Range = (usize, usize);

#[derive(Default)]
pub(super) struct Paragraphs {
    entries: HashMap<Box<str>, Vec<Paragraph>>,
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
    word: Box<str>,
    // A Portuguese clitic can also become correct one part at a time.
    missing_parts: Vec<Box<str>>,
}

impl Paragraphs {
    fn get(&mut self, text: &str, prose: &[Range]) -> Option<&Paragraph> {
        let paragraph = self.entries.get_mut(text)?.iter_mut().find(|p| p.prose.as_ref() == prose)?;
        paragraph.reused = true;
        Some(paragraph)
    }

    fn insert(&mut self, text: &str, paragraph: Paragraph) {
        // Bound old edits as well as large pages. Include room for the map
        // and the list of variants when the same text has different markup.
        const BUDGET: usize = 1024 * 1024;
        let bytes = paragraph.bytes(text);
        if bytes > BUDGET {
            return;
        }
        if self.bytes + bytes > BUDGET {
            // Old versions of the line being typed are usually seen once.
            // Keep the lines the window has been asking for on every edit.
            self.bytes = 0;
            self.entries.retain(|key, variants| {
                variants.retain_mut(|p| {
                    if !std::mem::take(&mut p.reused) {
                        return false;
                    }
                    self.bytes += p.bytes(key);
                    true
                });
                !variants.is_empty()
            });
            if self.bytes + bytes > BUDGET {
                return;
            }
        }
        self.bytes += bytes;
        if let Some(variants) = self.entries.get_mut(text) {
            variants.push(paragraph);
        } else {
            self.entries.insert(text.into(), vec![paragraph]);
        }
    }

    /// Ignore and Add only remove errors. No tokenization or dictionary lookup.
    pub(super) fn accept(&mut self, word: &str, personal: bool) {
        let matches = |s: &str| s == word || personal && s.to_lowercase() == word;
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
    fn bytes(&self, text: &str) -> usize {
        let mut bytes = text.len() + 128 + size_of_val(&*self.prose) + self.wrong.capacity() * size_of::<Miss>();
        for miss in &self.wrong {
            bytes += miss.word.len() + miss.missing_parts.capacity() * size_of::<Box<str>>();
            bytes += miss.missing_parts.iter().map(|s| s.len()).sum::<usize>();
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
        if let Some(paragraph) = self.paragraphs.borrow_mut().get(text, prose) {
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
                    missing_parts = word.split('-').filter(|part| part.is_empty() || !self.is_correct(part)).map(Box::from).collect();
                    if missing_parts.is_empty() {
                        continue;
                    }
                }
                paragraph.wrong.push(Miss { range: (a, b), word: word.into(), missing_parts });
            }
        }
        let result = paragraph.result();
        self.paragraphs.borrow_mut().insert(text, paragraph);
        result
    }
}
