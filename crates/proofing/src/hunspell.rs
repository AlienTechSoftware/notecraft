//! A Hunspell dictionary, read by `spellbook`. The two files name their encoding on the
//! affix file's `SET` line (UTF-8 for most, ISO8859-1 and others for older ones); they are
//! decoded from it before reading.

use std::path::Path;

/// One Hunspell dictionary.
pub struct Hunspell {
    dictionary: spellbook::Dictionary,
}

impl Hunspell {
    /// Reads a dictionary from its two files. The error says which file and why.
    pub fn open(aff: &Path, dic: &Path) -> Result<Hunspell, String> {
        let aff_bytes = std::fs::read(aff).map_err(|e| format!("{}: {e}", aff.display()))?;
        let dic_bytes = std::fs::read(dic).map_err(|e| format!("{}: {e}", dic.display()))?;
        let encoding = declared_encoding(&aff_bytes);
        let aff_text = decode(&aff_bytes, encoding);
        let dic_text = decode(&dic_bytes, encoding);
        let dictionary = spellbook::Dictionary::new(&aff_text, &dic_text).map_err(|e| format!("{}: {e}", dic.display()))?;
        Ok(Hunspell { dictionary })
    }

    /// Reads a dictionary from its two texts.
    pub fn from_texts(aff: &str, dic: &str) -> Result<Hunspell, String> {
        spellbook::Dictionary::new(aff, dic).map(|dictionary| Hunspell { dictionary }).map_err(|e| e.to_string())
    }
}

impl super::Engine for Hunspell {
    fn check(&self, word: &str) -> bool {
        self.dictionary.check(word)
    }

    fn suggest(&self, word: &str) -> Vec<String> {
        let mut out = Vec::new();
        self.dictionary.suggest(word, &mut out);
        out
    }
}

/// The encoding an affix file declares on its `SET` line; UTF-8 when it names none or one not
/// known.
fn declared_encoding(aff: &[u8]) -> &'static encoding_rs::Encoding {
    let head = String::from_utf8_lossy(&aff[..aff.len().min(4096)]);
    head.lines()
        .map(str::trim)
        .find_map(|l| l.strip_prefix("SET ").or_else(|| l.strip_prefix("SET\t")))
        .and_then(|label| {
            let label = label.trim();
            // Hunspell writes ISO8859-1; the encoding standard spells it ISO-8859-1.
            let fixed = label.replacen("ISO8859", "ISO-8859", 1);
            encoding_rs::Encoding::for_label(fixed.as_bytes()).or_else(|| encoding_rs::Encoding::for_label(label.as_bytes()))
        })
        .unwrap_or(encoding_rs::UTF_8)
}

fn decode(bytes: &[u8], encoding: &'static encoding_rs::Encoding) -> String {
    let (text, _, _) = encoding.decode(bytes);
    // Hunspell lines end in either style; spellbook reads both, but a BOM it does not.
    text.trim_start_matches('\u{feff}').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;

    #[test]
    fn the_declared_encoding_is_used() {
        assert_eq!(declared_encoding(b"SET ISO8859-1\nTRY abc\n").name(), "windows-1252");
        assert_eq!(declared_encoding(b"SET ISO8859-2\n").name(), "ISO-8859-2");
        assert_eq!(declared_encoding(b"SET UTF-8\n").name(), "UTF-8");
        assert_eq!(declared_encoding(b"TRY abc\n").name(), "UTF-8");
    }

    #[test]
    fn a_latin1_dictionary_reads_its_accents() {
        let t = std::env::temp_dir().join(format!("nc-hunspell-{}", std::process::id()));
        std::fs::create_dir_all(&t).expect("folder");
        std::fs::write(t.join("fr.aff"), b"SET ISO8859-1\nTRY esiaq\n").expect("aff");
        std::fs::write(t.join("fr.dic"), b"2\ncaf\xe9\nth\xe9\n").expect("dic");
        let h = Hunspell::open(&t.join("fr.aff"), &t.join("fr.dic")).expect("read");
        assert!(h.check("café"));
        assert!(!h.check("cafe"));
        assert!(h.suggest("cafe").contains(&"café".to_string()));
        let _ = std::fs::remove_dir_all(&t);
    }
}
