//! A Hunspell dictionary, read by `spellbook`. The two files name their encoding on the
//! affix file's `SET` line (UTF-8 for most, ISO8859-1 and others for older ones); they are
//! decoded from it before reading.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, OnceLock, Weak};

/// One Hunspell dictionary.
#[derive(Clone)]
pub struct Hunspell {
    dictionary: Arc<spellbook::Dictionary>,
}

impl Hunspell {
    /// Reads a dictionary from its two files. The error says which file and why.
    pub fn open(aff: &Path, dic: &Path) -> Result<Hunspell, String> {
        Self::load(aff, dic).map(|(dictionary, _)| dictionary)
    }

    pub(super) fn bundled() -> Result<(Self, bool), String> {
        static BUNDLED: OnceLock<Result<Hunspell, String>> = OnceLock::new();
        let mut parsed = false;
        let result = BUNDLED.get_or_init(|| {
            parsed = true;
            Self::from_texts(include_str!("../../../assets/dictionaries/pt_BR.aff"), include_str!("../../../assets/dictionaries/pt_BR.dic"))
        });
        result.clone().map(|dictionary| (dictionary, parsed))
    }

    /// Reads a dictionary from its two texts.
    pub fn from_texts(aff: &str, dic: &str) -> Result<Hunspell, String> {
        spellbook::Dictionary::new(aff, dic).map(|dictionary| Hunspell { dictionary: Arc::new(dictionary) }).map_err(|e| e.to_string())
    }

    // Check both files on open. A sync tool can preserve size and timestamps.
    // Two independent hashes avoid retaining a second copy of the files.
    fn load(aff: &Path, dic: &Path) -> Result<(Self, bool), String> {
        static HASHERS: LazyLock<[RandomState; 2]> = LazyLock::new(Default::default);
        let aff_bytes = std::fs::read(aff).map_err(|e| format!("{}: {e}", aff.display()))?;
        let dic_bytes = std::fs::read(dic).map_err(|e| format!("{}: {e}", dic.display()))?;
        let key = HASHERS.each_ref().map(|h| h.hash_one((&aff_bytes, &dic_bytes)));
        // Catalogs in different windows can find the same dictionary.
        // Only live checkers and their catalogs own it. Hold the lock
        // through parsing so two first opens cannot build it twice.
        type Dictionaries = HashMap<[u64; 2], Weak<spellbook::Dictionary>>;
        static OPEN: LazyLock<Mutex<Dictionaries>> = LazyLock::new(Mutex::default);
        let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(dictionary) = open.get(&key).and_then(Weak::upgrade) {
            return Ok((Hunspell { dictionary }, false));
        }
        open.retain(|_, entry| entry.strong_count() != 0);

        let encoding = declared_encoding(&aff_bytes);
        let (aff_text, _, _) = encoding.decode(&aff_bytes);
        let (dic_text, _, _) = encoding.decode(&dic_bytes);
        let dictionary = Hunspell::from_texts(aff_text.trim_start_matches('\u{feff}'), dic_text.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("{}: {e}", dic.display()))?;
        open.insert(key, Arc::downgrade(&dictionary.dictionary));
        Ok((dictionary, true))
    }
}

/// The file and its change time. A sync can restore the modification time.
#[derive(PartialEq, Eq)]
struct Identity {
    file: (u64, u64),
    changed: (i64, i64),
    modified: std::time::SystemTime,
    len: u64,
}

#[cfg(unix)]
fn identity(path: &Path) -> Option<Identity> {
    use std::os::unix::fs::MetadataExt;
    let m = path.metadata().ok()?;
    // Whole seconds alone cannot tell two writes close together apart.
    if m.ctime_nsec() == 0 {
        return None;
    }
    Some(Identity { file: (m.dev(), m.ino()), changed: (m.ctime(), m.ctime_nsec()), modified: m.modified().ok()?, len: m.len() })
}

#[cfg(not(unix))]
fn identity(_: &Path) -> Option<Identity> {
    None
}

fn files(aff: &Path, dic: &Path) -> Option<[Identity; 2]> {
    Some([identity(aff)?, identity(dic)?])
}

struct Kept {
    dictionary: Hunspell,
    prepared: Option<[Identity; 2]>,
}

/// Hold just the selected file dictionary across opens and catalog clones.
#[derive(Clone, Default)]
pub(super) struct FileCache(Arc<Mutex<Option<Kept>>>);

impl std::fmt::Debug for FileCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("FileCache")
    }
}

impl FileCache {
    pub(super) fn preload(&self, aff: &Path, dic: &Path) -> Result<bool, String> {
        // Capture both files before reading. A replacement during the read also invalidates it.
        let prepared = files(aff, dic);
        let (dictionary, parsed) = Hunspell::load(aff, dic)?;
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(Kept { dictionary, prepared });
        Ok(parsed)
    }

    pub(super) fn load(&self, aff: &Path, dic: &Path) -> Result<(Hunspell, bool), String> {
        // Only the first open can take the worker's result. Later opens and files without
        // a reliable identity still go through the content check.
        let prepared = self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_mut()
            .and_then(|kept| kept.prepared.take().map(|pair| (pair, kept.dictionary.clone())));
        if let Some((pair, dictionary)) = prepared
            && files(aff, dic) == Some(pair)
        {
            return Ok((dictionary, false));
        }
        let (dictionary, parsed) = Hunspell::load(aff, dic)?;
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(Kept { dictionary: dictionary.clone(), prepared: None });
        Ok((dictionary, parsed))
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
