//! Spelling and the thesaurus (issues #276 and #524): which words in a line of prose are worth
//! checking, the dictionaries and thesauri this computer has, and a [`Proofer`] that checks words
//! in one proofing language, suggests corrections and keeps the person's own dictionary.
//!
//! Nothing here knows about pages. The caller hands in a line's visible words and the character
//! ranges of them that are prose (not code, maths or a picture), and gets back character ranges.
//!
//! Where the dictionaries come from, in this order:
//! - on Windows, the Windows spell checker, for every language Windows has one for;
//! - Hunspell dictionaries (`xx_YY.aff` with `xx_YY.dic`) in the person's own dictionaries
//!   folder and in the places the system keeps them (see [`default_folders`]);
//! - the built-in Brazilian Portuguese dictionary, when no other pt-BR checker was found.
//!
//! A language with no dictionary is reported as such ([`Status::NoDictionary`]); nothing is ever
//! underlined by a checker that is not there. A language whose script is not written with spaces
//! between words (Chinese, Japanese, Thai) has no spelling check at all ([`Status::NotChecked`]).

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod hunspell;
mod paragraphs;
mod suggestions;
mod thesaurus;

#[cfg(windows)]
#[path = "native.win.rs"]
mod native;

/// No platform spell checker is wired on this platform yet: Hunspell dictionaries only.
#[cfg(not(windows))]
mod native {
    pub fn languages() -> Vec<String> {
        Vec::new()
    }

    pub fn engine(_tag: &str) -> Option<Box<dyn super::Engine>> {
        None
    }

    pub const NAME: &str = "";
}

pub use hunspell::Hunspell;
pub use thesaurus::{Meaning, Thesaurus};

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use unicode_script::{Script, UnicodeScript};
use unicode_segmentation::UnicodeSegmentation;

/// Something that can say whether a word is spelt right and suggest others.
pub trait Engine {
    /// True when `word` is spelt right.
    fn check(&self, word: &str) -> bool;
    /// Words it may have been meant to be, best first.
    fn suggest(&self, word: &str) -> Vec<String>;
}

/// The words of `text` worth a spelling check, as character ranges, in order.
///
/// As Word and OneNote do by default, these are passed over: a word with a digit in it, a word
/// in capitals (an acronym), and anything that is part of an address: a web or mail address, a
/// file path, a name with a dot, an underscore or an `@` in it. Only the words wholly inside one
/// of the `prose` character ranges are taken; code, maths and pictures are not prose.
pub fn words(text: &str, prose: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let char_at = |byte: usize| chars.partition_point(|(b, _)| *b < byte);
    let addresses = addresses(text);
    let mut out = Vec::new();
    for (byte, word) in text.unicode_word_indices() {
        let start = char_at(byte);
        let end = start + word.chars().count();
        if !prose.iter().any(|&(a, b)| a <= start && end <= b) || addresses.iter().any(|&(a, b)| start < b && a < end) {
            continue;
        }
        if !word.chars().any(char::is_alphabetic) || word.chars().any(|c| c.is_numeric() || matches!(c, '.' | '_' | '@' | ':')) {
            continue;
        }
        let letters = word.chars().filter(|c| c.is_alphabetic()).count();
        if letters > 1 && word.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase) {
            continue;
        }
        out.push((start, end));
    }
    out
}

/// Portuguese clitics are part of the word Hunspell checks. Keep the existing
/// tokenizer for every other language, but join the small hyphenated forms
/// used by Brazilian Portuguese before sending them to the dictionary.
fn pt_br_words(text: &str, prose: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let found = words(text, prose);
    let chars: Vec<char> = text.chars().collect();
    let mut joined: Vec<(usize, usize)> = Vec::with_capacity(found.len());
    let mut joined_hyphen = false;
    let mut prose_end = 0;
    for (start, end) in found {
        let next = &chars[start..end];
        let clitic = matches!(
            next,
            ['m', 'e']
                | ['t', 'e']
                | ['s', 'e']
                | ['o']
                | ['a']
                | ['o', 's']
                | ['a', 's']
                | ['l', 'h', 'e']
                | ['l', 'h', 'e', 's']
                | ['l', 'o']
                | ['l', 'a']
                | ['l', 'o', 's']
                | ['l', 'a', 's']
                | ['n', 'o', 's']
                | ['v', 'o', 's']
        );
        if let Some(previous) = joined.last_mut()
            && end <= prose_end
            && chars[previous.1..start] == ['-']
            && (clitic || joined_hyphen && matches!(next, ['á'] | ['á', 's']))
        {
            previous.1 = end;
            joined_hyphen = true;
        } else {
            // Keep the furthest boundary among the prose ranges covering the start of this token.
            // The entire joined range, including every hyphen, must fit inside one of them.
            prose_end = prose.iter().filter(|&&(a, b)| a <= start && end <= b).map(|&(_, b)| b).max().unwrap_or(end);
            joined_hyphen = false;
            joined.push((start, end));
        }
    }
    joined
}

/// The character ranges of the whitespace-separated pieces of `text` that are addresses: they
/// have `://`, `www.` or `@` in them, or start with a slash or a backslash.
fn addresses(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = None;
    let mut piece = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, c) in chars.iter().copied().chain(std::iter::once(' ')).enumerate() {
        if c.is_whitespace() {
            if let Some(s) = start.take() {
                let address = piece.contains("://")
                    || piece.to_lowercase().contains("www.")
                    || piece.contains('@')
                    || piece.starts_with(['/', '\\'])
                    || piece.chars().nth(1) == Some(':') && piece.chars().nth(2).is_some_and(|c| c == '\\' || c == '/');
                if address {
                    out.push((s, i));
                }
                piece.clear();
            }
        } else {
            if start.is_none() {
                start = Some(i);
            }
            piece.push(c);
        }
    }
    out
}

/// A language tag in the usual form, from a dictionary's file name or a setting: `en_US`,
/// `en-us` and `EN_US` are all `en-US`; `de_DE_frami` is `de-DE`; `th_en_US_v2` (a MyThes
/// thesaurus) is `en-US`. `None` for a name that is not a language.
pub fn tag_from_name(name: &str) -> Option<String> {
    let name = name.strip_prefix("th_").unwrap_or(name);
    let mut parts = name.split(['_', '-']).filter(|p| !p.is_empty());
    let language = parts.next()?;
    if !(2..=3).contains(&language.len()) || !language.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut tag = language.to_ascii_lowercase();
    for part in parts {
        if part.len() == 4 && part.chars().all(|c| c.is_ascii_alphabetic()) {
            // A script: sr_Latn_RS.
            let mut script = part.to_ascii_lowercase();
            script[..1].make_ascii_uppercase();
            tag.push('-');
            tag.push_str(&script);
        } else if (part.len() == 2 && part.chars().all(|c| c.is_ascii_alphabetic())) || (part.len() == 3 && part.chars().all(|c| c.is_ascii_digit()))
        {
            tag.push('-');
            tag.push_str(&part.to_ascii_uppercase());
            break;
        } else {
            break;
        }
    }
    Some(tag)
}

/// The language part of a tag: `en` for `en-US`.
pub fn primary(tag: &str) -> &str {
    tag.split(['-', '_']).next().unwrap_or(tag)
}

/// The script a language is written in, for knowing which words are in it: a word in another
/// script (a Greek word in an English note, an English word in an Arabic one) is not that
/// language's to judge. `None` for a language written without spaces between words, which a
/// word list cannot check.
pub fn script_of_language(tag: &str) -> Option<Script> {
    if tag.contains("-Latn") {
        return Some(Script::Latin);
    }
    if tag.contains("-Cyrl") {
        return Some(Script::Cyrillic);
    }
    Some(match primary(tag).to_ascii_lowercase().as_str() {
        "zh" | "ja" | "ko" | "th" | "lo" | "km" | "my" | "bo" => return None,
        "ar" | "fa" | "ur" | "ps" | "sd" | "ug" => Script::Arabic,
        "he" | "yi" => Script::Hebrew,
        "ru" | "uk" | "be" | "bg" | "mk" | "kk" | "ky" | "mn" | "tg" | "tt" | "ba" | "cv" => Script::Cyrillic,
        "sr" => Script::Cyrillic,
        "el" => Script::Greek,
        "hy" => Script::Armenian,
        "ka" => Script::Georgian,
        "hi" | "mr" | "ne" | "sa" | "kok" => Script::Devanagari,
        "bn" | "as" => Script::Bengali,
        "pa" => Script::Gurmukhi,
        "gu" => Script::Gujarati,
        "or" => Script::Oriya,
        "ta" => Script::Tamil,
        "te" => Script::Telugu,
        "kn" => Script::Kannada,
        "ml" => Script::Malayalam,
        "si" => Script::Sinhala,
        "am" | "ti" => Script::Ethiopic,
        _ => Script::Latin,
    })
}

/// The one script a word's letters are written in, when they share one.
fn script_of_word(word: &str) -> Option<Script> {
    let mut found = None;
    for c in word.chars().filter(|c| c.is_alphabetic()) {
        let script = c.script();
        if matches!(script, Script::Common | Script::Inherited | Script::Unknown) {
            continue;
        }
        match found {
            None => found = Some(script),
            Some(s) if s == script => {}
            Some(_) => return None,
        }
    }
    found
}

/// A language's name as the list shows it: `English (US)`. The tag itself for one not known
/// here.
pub fn display_name(tag: &str) -> String {
    if tag.eq_ignore_ascii_case("pt-BR") || tag.eq_ignore_ascii_case("pt_BR") {
        return "Português (Brasil)".to_string();
    }
    let name = match primary(tag).to_ascii_lowercase().as_str() {
        "af" => "Afrikaans",
        "ar" => "Arabic",
        "bg" => "Bulgarian",
        "bn" => "Bengali",
        "ca" => "Catalan",
        "cs" => "Czech",
        "cy" => "Welsh",
        "da" => "Danish",
        "de" => "German",
        "el" => "Greek",
        "en" => "English",
        "eo" => "Esperanto",
        "es" => "Spanish",
        "et" => "Estonian",
        "eu" => "Basque",
        "fa" => "Persian",
        "fi" => "Finnish",
        "fr" => "French",
        "ga" => "Irish",
        "gl" => "Galician",
        "gu" => "Gujarati",
        "he" => "Hebrew",
        "hi" => "Hindi",
        "hr" => "Croatian",
        "hu" => "Hungarian",
        "hy" => "Armenian",
        "id" => "Indonesian",
        "is" => "Icelandic",
        "it" => "Italian",
        "ja" => "Japanese",
        "ka" => "Georgian",
        "kk" => "Kazakh",
        "kn" => "Kannada",
        "ko" => "Korean",
        "lt" => "Lithuanian",
        "lv" => "Latvian",
        "mk" => "Macedonian",
        "ml" => "Malayalam",
        "mr" => "Marathi",
        "ms" => "Malay",
        "nb" => "Norwegian Bokmål",
        "ne" => "Nepali",
        "nl" => "Dutch",
        "nn" => "Norwegian Nynorsk",
        "no" => "Norwegian",
        "pa" => "Punjabi",
        "pl" => "Polish",
        "pt" => "Portuguese",
        "ro" => "Romanian",
        "ru" => "Russian",
        "sk" => "Slovak",
        "sl" => "Slovenian",
        "sq" => "Albanian",
        "sr" => "Serbian",
        "sv" => "Swedish",
        "sw" => "Swahili",
        "ta" => "Tamil",
        "te" => "Telugu",
        "th" => "Thai",
        "tr" => "Turkish",
        "uk" => "Ukrainian",
        "ur" => "Urdu",
        "vi" => "Vietnamese",
        "zh" => "Chinese",
        _ => return tag.to_string(),
    };
    match tag.split(['-', '_']).nth(1) {
        Some(rest) => format!("{name} ({rest})"),
        None => name.to_string(),
    }
}

/// Where a language's spelling check comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// The platform's own spell checker.
    Native,
    /// A Hunspell dictionary: its `.aff` and `.dic`.
    Hunspell { aff: PathBuf, dic: PathBuf },
    /// The bundled Brazilian Portuguese Hunspell dictionary.
    BundledPtBr,
}

/// The dictionaries and thesauri found on this computer, by language.
#[derive(Clone, Debug, Default)]
pub struct Catalog {
    spelling: Vec<(String, Source)>,
    files: hunspell::FileCache,
    thesauri: Vec<(String, PathBuf)>,
}

impl Catalog {
    /// Looks in `folders` only, and one level of folders inside each (LibreOffice keeps each
    /// language in a folder of its own). The first folder to have a language wins, so the
    /// person's own folder goes first. The platform's own checker is not asked: what is found
    /// depends on the folders alone.
    pub fn scan(folders: &[PathBuf]) -> Catalog {
        Catalog::default().with_folders(folders)
    }

    /// Everything on this computer: the languages the platform's own checker has, then
    /// [`default_folders`] for the rest. `NOTECRAFT_DICTIONARIES` takes the place of both.
    pub fn of_computer(user: &Path) -> Catalog {
        if let Some(folders) = folders_named() {
            return Catalog::scan(&folders);
        }
        let mut catalog = Catalog::default();
        for tag in native::languages() {
            if let Some(tag) = tag_from_name(&tag) {
                catalog.add_spelling(tag, Source::Native);
            }
        }
        catalog.with_folders(&default_folders(user)).with_bundled_spelling()
    }

    fn with_folders(mut self, folders: &[PathBuf]) -> Catalog {
        for folder in folders {
            self.scan_folder(folder, 1);
        }
        self.spelling.sort_by(|a, b| a.0.cmp(&b.0));
        self.thesauri.sort_by(|a, b| a.0.cmp(&b.0));
        self
    }

    fn with_bundled_spelling(mut self) -> Catalog {
        self.add_spelling("pt-BR".to_string(), Source::BundledPtBr);
        self.spelling.sort_by(|a, b| a.0.cmp(&b.0));
        self
    }

    fn add_spelling(&mut self, tag: String, source: Source) {
        if !self.spelling.iter().any(|(t, _)| *t == tag) {
            self.spelling.push((tag, source));
        }
    }

    fn scan_folder(&mut self, folder: &Path, depth: usize) {
        let Ok(entries) = std::fs::read_dir(folder) else { return };
        let mut entries: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                if depth > 0 {
                    self.scan_folder(&path, depth - 1);
                }
                continue;
            }
            let (Some(stem), Some(ext)) = (path.file_stem().and_then(|s| s.to_str()), path.extension().and_then(|s| s.to_str())) else { continue };
            match ext.to_ascii_lowercase().as_str() {
                "dic" if !stem.starts_with("hyph") && !stem.starts_with("th_") => {
                    let aff = path.with_extension("aff");
                    if aff.is_file()
                        && let Some(tag) = tag_from_name(stem)
                    {
                        self.add_spelling(tag, Source::Hunspell { aff, dic: path.clone() });
                    }
                }
                "dat" if stem.starts_with("th_") => {
                    if let Some(tag) = tag_from_name(stem)
                        && !self.thesauri.iter().any(|(t, _)| *t == tag)
                    {
                        self.thesauri.push((tag, path.clone()));
                    }
                }
                _ => {}
            }
        }
    }

    /// Prepare the selected dictionary before opening the pane. On native
    /// builds a worker can call this on a clone of the window's catalog.
    /// Returns true if this call parsed a dictionary. Native checkers stay
    /// on their own thread. On the web, open directly or preload inline.
    pub fn preload(&self, tag: &str) -> Result<bool, String> {
        if script_of_language(tag).is_none() {
            return Ok(false);
        }
        let Some((_, source)) = self.source(tag) else { return Ok(false) };
        if let Source::Hunspell { aff, dic } = source {
            return self.files.preload(aff, dic);
        }
        let Some(loaded) = self.dictionary(source) else { return Ok(false) };
        loaded.map(|(_, parsed)| parsed)
    }

    fn dictionary(&self, source: &Source) -> Option<Result<(Hunspell, bool), String>> {
        match source {
            Source::Hunspell { aff, dic } => Some(self.files.load(aff, dic)),
            Source::BundledPtBr => Some(Hunspell::bundled()),
            Source::Native => None,
        }
    }

    /// The languages that can be checked, in order.
    pub fn languages(&self) -> Vec<String> {
        self.spelling.iter().map(|(tag, _)| tag.clone()).collect()
    }

    /// The languages a thesaurus was found for.
    pub fn thesaurus_languages(&self) -> Vec<String> {
        self.thesauri.iter().map(|(tag, _)| tag.clone()).collect()
    }

    /// Where the check for `tag` comes from: that language exactly, else the same language for
    /// another region (`en-GB` asked, only `en-US` here), else none.
    pub fn source(&self, tag: &str) -> Option<(&str, &Source)> {
        let exact = self.spelling.iter().find(|(t, _)| t.eq_ignore_ascii_case(tag));
        let near = || self.spelling.iter().find(|(t, _)| primary(t).eq_ignore_ascii_case(primary(tag)));
        exact.or_else(near).map(|(t, s)| (t.as_str(), s))
    }

    /// The thesaurus for `tag`, the same way.
    pub fn thesaurus(&self, tag: &str) -> Option<(&str, &Path)> {
        let exact = self.thesauri.iter().find(|(t, _)| t.eq_ignore_ascii_case(tag));
        let near = || self.thesauri.iter().find(|(t, _)| primary(t).eq_ignore_ascii_case(primary(tag)));
        exact.or_else(near).map(|(t, p)| (t.as_str(), p.as_path()))
    }

    /// The language to check in when the person has not chosen one: the system's, when it can
    /// be checked; else the first that can.
    pub fn automatic(&self, system: Option<&str>) -> Option<String> {
        system.and_then(|s| self.source(s)).map(|(t, _)| t.to_string()).or_else(|| self.spelling.first().map(|(t, _)| t.clone()))
    }
}

/// The folders `NOTECRAFT_DICTIONARIES` names, a list separated as `PATH` is. They take the place
/// of every other folder and of the platform's own checker, so what is checked never depends on
/// what a machine has installed.
fn folders_named() -> Option<Vec<PathBuf>> {
    std::env::var_os("NOTECRAFT_DICTIONARIES").map(|list| std::env::split_paths(&list).collect())
}

/// The folders searched for dictionaries: the person's own first (`user`), then the system's.
/// The ones `NOTECRAFT_DICTIONARIES` names take the place of all of them.
pub fn default_folders(user: &Path) -> Vec<PathBuf> {
    if let Some(folders) = folders_named() {
        return folders;
    }
    let mut out = vec![user.to_path_buf()];
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(target_os = "linux") || cfg!(target_os = "freebsd") {
        for dir in [
            "/usr/share/hunspell",
            "/usr/share/myspell",
            "/usr/share/myspell/dicts",
            "/usr/share/mythes",
            "/usr/local/share/hunspell",
            "/app/share/hunspell",
        ] {
            out.push(PathBuf::from(dir));
        }
        if let Some(home) = &home {
            out.push(home.join(".local/share/hunspell"));
        }
    }
    if cfg!(target_os = "macos") {
        if let Some(home) = &home {
            out.push(home.join("Library/Spelling"));
        }
        for dir in ["/Library/Spelling", "/opt/homebrew/share/hunspell", "/usr/local/share/hunspell"] {
            out.push(PathBuf::from(dir));
        }
    }
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(dir) = std::env::var_os(var) {
                out.push(PathBuf::from(dir).join("LibreOffice").join("share").join("extensions"));
            }
        }
    }
    out
}

/// What a [`Proofer`] can do for its language.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Words are checked, by the platform's checker or a Hunspell dictionary.
    Checking { native: bool },
    /// No dictionary for this language on this computer.
    NoDictionary,
    /// The language is written without spaces between words; spelling is not checked.
    NotChecked,
}

/// The words the person has added: one per line, kept in a file of theirs. Every window has its
/// own copy, so the file is read again each time a word is added.
#[derive(Clone, Debug, Default)]
pub struct Personal {
    path: Option<PathBuf>,
    words: BTreeSet<String>,
}

impl Personal {
    /// The words in `path`, or none when it is not there yet. A file that is there but cannot be
    /// read (not UTF-8, no permission) is an error, so the caller can say so and go on with
    /// [`Personal::unreadable`]. The browser has no files, so there the words last as long as
    /// this value does.
    pub fn load(path: &Path) -> std::io::Result<Personal> {
        match std::fs::read_to_string(path) {
            Ok(text) => Ok(Personal { path: Some(path.to_path_buf()), words: personal_words(&text) }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Personal { path: Some(path.to_path_buf()), words: BTreeSet::new() }),
            Err(e) if cfg!(target_arch = "wasm32") && e.kind() == std::io::ErrorKind::Unsupported => Ok(Personal::default()),
            Err(e) => Err(e),
        }
    }

    /// A personal dictionary whose file could not be read. It knows none of the words in it, and
    /// [`Personal::add`] refuses until the file can be read or is gone.
    pub fn unreadable(path: &Path) -> Personal {
        Personal { path: Some(path.to_path_buf()), words: BTreeSet::new() }
    }

    /// Whether the words are kept in a file, not only in memory.
    pub fn has_file(&self) -> bool {
        self.path.is_some()
    }

    /// True when the word was added, as written or in small letters.
    pub fn contains(&self, word: &str) -> bool {
        self.words.contains(word) || self.words.contains(&word.to_lowercase())
    }

    /// Adds a word to the ones in the file and writes the list. What the file holds now counts,
    /// not what it held when it was loaded: another window may have added words since, or the
    /// file may not have been there yet. Only when it is not there now, or has nothing at all in
    /// it because another program is part way through writing it, are the words in memory
    /// written. A file that cannot be read, or may not be written, is left as it is and the word
    /// is not kept in memory either: saying it was added when it was not saved would be untrue.
    ///
    /// The file is replaced through a staging file beside it and a rename, so a failed or
    /// interrupted write leaves the old list in place.
    pub fn add(&mut self, word: &str) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            self.words.insert(word.to_string());
            return Ok(());
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let target = linked_file(path)?;
        // Held until the rename, so the read and the write are one step for every window.
        let _lock = PersonalLock::take(&target);
        // Opened for writing too: the rename below would replace even a read-only file.
        let (saved, permissions) = match std::fs::OpenOptions::new().read(true).write(true).open(&target) {
            Ok(mut file) => {
                let mut text = String::new();
                std::io::Read::read_to_string(&mut file, &mut text)?;
                let words = (!text.trim().is_empty()).then(|| personal_words(&text));
                (words, Some(file.metadata()?.permissions()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (None, None),
            Err(e) => return Err(e),
        };
        let restore = saved.is_none();
        let mut words = saved.unwrap_or_else(|| self.words.clone());
        if words.insert(word.to_string()) || restore {
            write_personal(&target, &words, permissions)?;
        }
        self.words = words;
        Ok(())
    }

    pub fn words(&self) -> impl Iterator<Item = &str> {
        self.words.iter().map(String::as_str)
    }
}

/// The words in a personal dictionary's text: one per line, `#` starts a note.
fn personal_words(text: &str) -> BTreeSet<String> {
    text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(str::to_string).collect()
}

/// The file `path` stands for: itself, or where its links lead, whether or not that file is
/// there yet. A linked dictionary is written through its link; a rename onto the link itself
/// would put a regular file in its place.
fn linked_file(path: &Path) -> std::io::Result<PathBuf> {
    let mut file = path.to_path_buf();
    for _ in 0..=32 {
        let Ok(next) = std::fs::read_link(&file) else { return Ok(file) };
        file = file.parent().unwrap_or(Path::new("")).join(next);
    }
    Err(std::io::Error::other("the personal dictionary's links lead nowhere"))
}

/// Puts `words` in place of `target` in one step.
fn write_personal(target: &Path, words: &BTreeSet<String>, permissions: Option<std::fs::Permissions>) -> std::io::Result<()> {
    let mut text = String::from("# Words added to NoteCraft's dictionary, one per line.\n");
    for w in words {
        text.push_str(w);
        text.push('\n');
    }
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    static STAGING_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = STAGING_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let staging = target.with_file_name(format!(".dictionary-{}-{nonce}-{seq}.tmp", std::process::id()));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    // A private dictionary's words are private in the staging file too, from the start.
    #[cfg(unix)]
    if let Some(permissions) = &permissions {
        use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
        options.mode(permissions.mode());
    }
    let mut file = options.open(&staging)?;
    let written = (|| {
        std::io::Write::write_all(&mut file, text.as_bytes())?;
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        file.sync_all()
    })();
    drop(file);
    written.and_then(|()| std::fs::rename(&staging, target)).inspect_err(|_| {
        let _ = std::fs::remove_file(&staging);
    })
}

/// Lets one window at a time change the personal dictionary. The lock is on a file beside it,
/// because the dictionary itself is replaced by each write. That file is left there, empty; the
/// system releases the lock when its holder stops.
struct PersonalLock(std::fs::File);

impl PersonalLock {
    /// Waits for the lock. None where the folder's file system has no locks, or the lock file
    /// cannot be opened: refusing every word there would be worse than two windows adding one at
    /// the very same moment.
    fn take(dictionary: &Path) -> Option<PersonalLock> {
        let mut name = dictionary.file_name()?.to_os_string();
        name.push(".lock");
        let file = std::fs::OpenOptions::new().write(true).create(true).truncate(false).open(dictionary.with_file_name(name)).ok()?;
        file.lock().ok()?;
        Some(PersonalLock(file))
    }
}

impl Drop for PersonalLock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// Work since this checker was opened. Cache hits do not count.
#[derive(Clone, Copy, Debug, Default)]
pub struct Work {
    pub paragraphs: usize,
    pub suggestions: usize,
}

// Only the immutable Hunspell dictionary can travel to a worker.
// In particular a Windows COM checker stays on the thread that opened it.
enum Checker {
    Dictionary(Hunspell),
    Local(Box<dyn Engine>),
}

impl Checker {
    fn as_engine(&self) -> &dyn Engine {
        match self {
            Self::Dictionary(h) => h,
            Self::Local(engine) => engine.as_ref(),
        }
    }
}

// The checker has no section or lock events. Keep two independent
// fingerprints for cache lookups so the keys never own the page text.
type TextKey = [u64; 2];

fn text_key(text: &str) -> TextKey {
    use std::hash::{BuildHasher, RandomState};
    static KEYS: std::sync::OnceLock<[RandomState; 2]> = std::sync::OnceLock::new();
    KEYS.get_or_init(Default::default).each_ref().map(|key| key.hash_one(text))
}

/// Checks words in one language.
pub struct Proofer {
    tag: String,
    script: Option<Script>,
    engine: Option<Checker>,
    native: bool,
    personal: Personal,
    ignored: HashSet<String>,
    paragraphs: RefCell<paragraphs::Paragraphs>,
    work: Cell<Work>,
    known: RefCell<HashMap<TextKey, bool>>,
    suggestions: RefCell<suggestions::Suggestions>,
}

impl std::fmt::Debug for Proofer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Proofer").field("tag", &self.tag).field("status", &self.status()).finish()
    }
}

impl Proofer {
    /// A proofer for `tag` with what `catalog` has for it, and the person's own words. A
    /// dictionary that cannot be read leaves the language unchecked, with the reason.
    pub fn open(catalog: &Catalog, tag: &str, personal: Personal) -> (Proofer, Option<String>) {
        let script = script_of_language(tag);
        let mut problem = None;
        let (tag, engine, native) = match (script, catalog.source(tag)) {
            (None, _) | (_, None) => (tag.to_string(), None, false),
            (Some(_), Some((found, source))) => match catalog.dictionary(source) {
                None => (found.to_string(), native::engine(found).map(Checker::Local), true),
                Some(Ok((h, _))) => (found.to_string(), Some(Checker::Dictionary(h)), false),
                Some(Err(e)) => {
                    problem = Some(e);
                    (found.to_string(), None, false)
                }
            },
        };
        let proofer = Proofer {
            tag,
            script,
            engine,
            native,
            personal,
            ignored: HashSet::new(),
            paragraphs: RefCell::default(),
            work: Cell::default(),
            known: RefCell::new(HashMap::new()),
            suggestions: RefCell::default(),
        };
        (proofer, problem)
    }

    /// A proofer with a checker given directly, for tests and other engines.
    pub fn with_engine(tag: &str, engine: Box<dyn Engine>, personal: Personal) -> Proofer {
        Proofer {
            tag: tag.to_string(),
            script: script_of_language(tag),
            engine: Some(Checker::Local(engine)),
            native: false,
            personal,
            ignored: HashSet::new(),
            paragraphs: RefCell::default(),
            work: Cell::default(),
            known: RefCell::new(HashMap::new()),
            suggestions: RefCell::default(),
        }
    }

    /// Counts actual checks and suggestion requests, including background work.
    pub fn work(&self) -> Work {
        self.work.get()
    }

    /// The language it checks.
    pub fn tag(&self) -> &str {
        &self.tag
    }

    pub fn status(&self) -> Status {
        match (self.script, &self.engine) {
            (None, _) => Status::NotChecked,
            (_, None) => Status::NoDictionary,
            (_, Some(_)) => Status::Checking { native: self.native },
        }
    }

    /// True when the word's letters are in this language's script, so it is this language's to
    /// judge.
    pub fn in_script(&self, word: &str) -> bool {
        self.script.is_some_and(|s| script_of_word(word) == Some(s))
    }

    /// True when `word` is spelt right, was added or ignored, or is not this language's to
    /// judge. Always true when there is no checker.
    pub fn is_correct(&self, word: &str) -> bool {
        self.engine.is_none() || !self.in_script(word) || self.correct_in_script(word)
    }

    fn correct_in_script(&self, word: &str) -> bool {
        let Some(engine) = &self.engine else { return true };
        if self.ignored.contains(word) || self.personal.contains(word) {
            return true;
        }
        let key = text_key(word);
        if let Some(known) = self.known.borrow().get(&key) {
            return *known;
        }
        let engine = engine.as_engine();
        let ok = engine.check(word) || word.contains('\u{2019}') && engine.check(&word.replace('\u{2019}', "'"));
        // Bound the word cache even for very long pasted text.
        if word.len() <= 128 {
            let mut known = self.known.borrow_mut();
            if known.len() >= 4096 {
                known.clear();
            }
            known.insert(key, ok);
        }
        ok
    }

    /// Discard page text and join any pending suggestion before locking a
    /// section. Explicit session ignores and the personal dictionary survive.
    pub fn clear_page(&mut self) {
        self.known.get_mut().clear();
        self.suggestions = RefCell::default();
        self.paragraphs = RefCell::default();
    }

    /// Passes over a word everywhere until the app is closed.
    pub fn ignore(&mut self, word: &str) {
        if self.ignored.insert(word.to_string()) {
            self.paragraphs.get_mut().accept(word, false);
        }
    }

    /// The words ignored so far.
    pub fn ignored(&self) -> impl Iterator<Item = &str> {
        self.ignored.iter().map(String::as_str)
    }

    /// Adds a word to the person's dictionary, so it is right from now on, in every language.
    pub fn add(&mut self, word: &str) -> std::io::Result<()> {
        let mut expected = self.personal.words.clone();
        self.personal.add(word)?;
        expected.insert(word.to_string());
        if self.personal.words == expected {
            self.paragraphs.get_mut().accept(word, true);
        } else {
            // The file held other words than this window knew, so check the page again.
            *self.paragraphs.get_mut() = Default::default();
        }
        Ok(())
    }

    /// The person's dictionary, to carry over to a proofer for another language when it has no
    /// file to be read from again.
    pub fn personal(&self) -> &Personal {
        &self.personal
    }

    /// The name of the platform's own checker, for saying where a check comes from.
    pub fn native_name() -> &'static str {
        native::NAME
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(text: &str) -> Vec<(usize, usize)> {
        vec![(0, text.chars().count())]
    }

    fn picked(text: &str) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        words(text, &all(text)).into_iter().map(|(a, b)| chars[a..b].iter().collect()).collect()
    }

    #[test]
    fn words_skip_numbers_acronyms_and_addresses() {
        assert_eq!(picked("The NASA team met at 9am in room B12 and said hello"), ["The", "team", "met", "at", "in", "room", "and", "said", "hello"]);
        assert_eq!(picked("see https://exmple.com/pathh or mail me@exmple.com"), ["see", "or", "mail"]);
        assert_eq!(picked(r"open C:\Users\nobody\notez please"), ["open", "please"]);
        assert_eq!(picked("e.g. file_name don't won\u{2019}t"), ["don't", "won\u{2019}t"]);
    }

    #[test]
    fn words_stay_inside_the_prose() {
        // "speling" is code here (characters 4 to 11), so it is not checked.
        let text = "use speling now";
        assert_eq!(words(text, &[(0, 4), (11, 15)]), vec![(0, 3), (12, 15)]);
    }

    #[test]
    fn words_count_in_characters_not_bytes() {
        let text = "مرحبا بالعالم café";
        let found = words(text, &all(text));
        assert_eq!(found, vec![(0, 5), (6, 13), (14, 18)]);
    }

    #[test]
    fn tags_are_read_from_file_names() {
        assert_eq!(tag_from_name("en_US").as_deref(), Some("en-US"));
        assert_eq!(tag_from_name("de_DE_frami").as_deref(), Some("de-DE"));
        assert_eq!(tag_from_name("th_en_US_v2").as_deref(), Some("en-US"));
        assert_eq!(tag_from_name("sr_Latn_RS").as_deref(), Some("sr-Latn-RS"));
        assert_eq!(tag_from_name("es_419").as_deref(), Some("es-419"));
        assert_eq!(tag_from_name("fr").as_deref(), Some("fr"));
        assert_eq!(tag_from_name("README"), None);
        assert_eq!(display_name("en-US"), "English (US)");
        assert_eq!(display_name("pt-BR"), "Português (Brasil)");
        assert_eq!(display_name("xx-YY"), "xx-YY");
    }

    #[test]
    fn the_bundled_brazilian_dictionary_checks_words_without_installing_files() {
        let catalog = Catalog::default().with_bundled_spelling();
        assert!(matches!(catalog.source("pt-BR"), Some(("pt-BR", Source::BundledPtBr))));
        let (proofer, problem) = Proofer::open(&catalog, "pt-BR", Personal::default());
        assert!(problem.is_none(), "{problem:?}");
        assert!(matches!(proofer.status(), Status::Checking { native: false }));
        assert!(proofer.is_correct("português"));
        assert!(!proofer.is_correct("portugûes"));
    }

    #[test]
    fn the_bundled_dictionary_checks_brazilian_clitics_as_whole_words() {
        let catalog = Catalog::default().with_bundled_spelling();
        let (proofer, problem) = Proofer::open(&catalog, "pt-BR", Personal::default());
        assert!(problem.is_none(), "{problem:?}");
        for word in ["vendidíssima", "vendidíssimas", "vendidíssimo", "vendidíssimos"] {
            assert!(proofer.is_correct(word), "Portuguese participle superlative {word}");
        }
        assert!(!proofer.is_correct("vendidísmo"), "shortened suffix must not generate a misspelling");
        let text = "amá-lo-á";
        let (wrong, other) = proofer.misspelled(text, &[(0, text.chars().count())]);
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!(other, 0);
        let text = "bem-te-vi dia-a-dia é-me";
        let (wrong, other) = proofer.misspelled(text, &[(0, text.chars().count())]);
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!(other, 0);
    }

    #[test]
    fn portuguese_clitics_join_only_within_a_single_prose_range() {
        assert_eq!(pt_br_words("zzzz-me", &[(0, 4), (5, 7)]), [(0, 4), (5, 7)]);
        assert_eq!(pt_br_words("amá-lo-á", &[(0, 8)]), [(0, 8)]);
        assert_eq!(pt_br_words("amá-lo-á", &[(0, 6), (7, 8)]), [(0, 6), (7, 8)]);
        assert_eq!(pt_br_words("amá-á", &[(0, 5)]), [(0, 3), (4, 5)]);

        let long = format!("amá{}", "-me".repeat(10_000));
        let end = long.chars().count();
        assert_eq!(pt_br_words(&long, &[(0, end)]), [(0, end)]);
    }

    #[test]
    fn the_bundled_dictionary_keeps_custom_dictionaries_in_control() {
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|duration| duration.as_nanos()).unwrap_or_default();
        let folder = std::env::temp_dir().join(format!("nc-proofing-pt-br-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&folder).expect("unique dictionary folder");
        struct TempFolder(std::path::PathBuf);
        impl Drop for TempFolder {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = TempFolder(folder.clone());
        let nested = folder.join("vero-custom");
        std::fs::create_dir_all(&nested).expect("dictionary folder");
        let aff = nested.join("pt_BR.aff");
        let dic = nested.join("pt_BR.dic");
        std::fs::write(&aff, "SET UTF-8\n").expect("custom affix file");
        let catalog = Catalog::scan(std::slice::from_ref(&folder)).with_bundled_spelling();
        assert!(matches!(catalog.source("pt-BR"), Some(("pt-BR", Source::BundledPtBr))));
        assert!(!dic.exists());
        std::fs::write(&dic, "1\ncustomword\n").expect("custom word list");
        let catalog = Catalog::scan(std::slice::from_ref(&folder)).with_bundled_spelling();
        assert!(matches!(catalog.source("pt-BR"), Some(("pt-BR", Source::Hunspell { aff: a, dic: d })) if a == &aff && d == &dic));
        assert!(!folder.join("pt_BR.aff").exists());
        assert!(!folder.join("pt_BR.dic").exists());
    }

    #[test]
    fn scripts_decide_whose_word_it_is() {
        assert_eq!(script_of_language("ar"), Some(Script::Arabic));
        assert_eq!(script_of_language("sr-Latn-RS"), Some(Script::Latin));
        assert_eq!(script_of_language("ja-JP"), None);
        assert_eq!(script_of_word("hello"), Some(Script::Latin));
        assert_eq!(script_of_word("שלום"), Some(Script::Hebrew));
        assert_eq!(script_of_word("hiπ"), None);
    }

    struct Small;
    impl Engine for Small {
        fn check(&self, word: &str) -> bool {
            ["the", "The", "cat", "sat", "don't"].contains(&word)
        }
        fn suggest(&self, word: &str) -> Vec<String> {
            if word == "teh" { vec!["the".into(), "teh".into(), "ten".into()] } else { Vec::new() }
        }
    }

    #[test]
    fn a_proofer_finds_words_in_its_script_and_keeps_what_the_person_said() {
        let t = std::env::temp_dir().join(format!("nc-proofing-{}", std::process::id()));
        let path = t.join("dictionary.txt");
        let mut p = Proofer::with_engine("en-US", Box::new(Small), Personal::load(&path).expect("personal dictionary"));
        let text = "teh cat sat on Καλημέρα don\u{2019}t";
        let (wrong, other) = p.misspelled(text, &all(text));
        assert_eq!(wrong, vec![(0, 3), (12, 14)], "teh and on; the curly apostrophe is read as the straight one");
        assert_eq!(other, 1, "the Greek word is not English's to judge");
        assert_eq!(p.suggest("teh", 5), ["the", "ten"], "the word itself is never suggested");
        p.ignore("on");
        assert!(p.is_correct("on"));
        p.add("teh").expect("added");
        assert!(p.is_correct("teh"));
        assert!(Personal::load(&path).expect("personal dictionary").contains("teh"), "the added word is kept in the person's file");
        assert!(Personal::load(&path).expect("personal dictionary").contains("Teh"), "an added word starting a sentence is right too");
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn an_unreadable_personal_dictionary_is_never_rewritten() {
        let t = std::env::temp_dir().join(format!("nc-proofing-unreadable-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(&t).expect("folder");
        let path = t.join("dictionary.txt");
        // One line in a legacy encoding: not UTF-8, so the file cannot be read.
        let before: &[u8] = b"foo\ncaf\xe9\nbar\n";
        std::fs::write(&path, before).expect("dictionary");
        Personal::load(&path).expect_err("not UTF-8 is an error, not an empty list");
        let mut personal = Personal::unreadable(&path);
        assert!(personal.add("teh").is_err(), "adding refuses while the file is unread");
        assert!(!personal.contains("teh"), "a refused word is not kept in memory");
        assert_eq!(std::fs::read(&path).expect("dictionary"), before, "the file is byte for byte unchanged");
        let _ = std::fs::remove_dir_all(&t);
    }

    #[test]
    fn a_missing_personal_dictionary_starts_empty_and_is_written() {
        let t = std::env::temp_dir().join(format!("nc-proofing-missing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        let path = t.join("dictionary.txt");
        let mut personal = Personal::load(&path).expect("no file yet is an empty list");
        personal.add("teh").expect("added");
        assert!(Personal::load(&path).expect("written").contains("teh"));
        let _ = std::fs::remove_dir_all(&t);
    }

    /// A fresh folder for one test, removed when it ends.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let folder = std::env::temp_dir().join(format!("nc-proofing-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).expect("folder");
            Folder(folder)
        }

        fn dictionary(&self) -> PathBuf {
            self.0.join("dictionary.txt")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn saved(path: &Path) -> Vec<String> {
        Personal::load(path).expect("personal dictionary").words().map(str::to_string).collect()
    }

    #[test]
    fn two_windows_keep_each_others_words() {
        let t = Folder::new("two-windows");
        std::fs::write(t.dictionary(), "foo\n").expect("dictionary");
        let mut first = Personal::load(&t.dictionary()).expect("first window");
        let mut second = Personal::load(&t.dictionary()).expect("second window");
        first.add("one").expect("added");
        second.add("two").expect("added");
        assert_eq!(saved(&t.dictionary()), ["foo", "one", "two"]);
        assert!(second.contains("one"), "the second window knows the first one's word now");
        let staged = std::fs::read_dir(&t.0).expect("folder").flatten().any(|e| e.file_name().to_string_lossy().ends_with(".tmp"));
        assert!(!staged, "no staging file is left behind");
    }

    #[test]
    fn words_added_at_the_same_moment_are_all_kept() {
        let t = Folder::new("same-moment");
        let path = t.dictionary();
        std::thread::scope(|threads| {
            for window in 0..8 {
                let path = &path;
                threads.spawn(move || {
                    let mut personal = Personal::load(path).expect("personal dictionary");
                    for word in 0..5 {
                        personal.add(&format!("w{window}x{word}")).expect("added");
                    }
                });
            }
        });
        assert_eq!(saved(&path).len(), 40);
    }

    #[test]
    fn a_dictionary_that_was_away_when_loaded_is_added_to() {
        let t = Folder::new("away-at-load");
        let mut personal = Personal::load(&t.dictionary()).expect("no file yet is an empty list");
        std::fs::write(t.dictionary(), "many\nold\nwords\n").expect("the file is back");
        personal.add("teh").expect("added");
        assert_eq!(saved(&t.dictionary()), ["many", "old", "teh", "words"]);
    }

    #[test]
    fn a_dictionary_that_is_away_when_added_to_is_written_from_memory() {
        let t = Folder::new("away-at-add");
        std::fs::write(t.dictionary(), "foo\n").expect("dictionary");
        let mut personal = Personal::load(&t.dictionary()).expect("personal dictionary");
        std::fs::remove_file(t.dictionary()).expect("removed");
        personal.add("teh").expect("added");
        assert_eq!(saved(&t.dictionary()), ["foo", "teh"]);
    }

    #[test]
    fn a_dictionary_emptied_by_another_program_is_written_from_memory() {
        let t = Folder::new("emptied");
        std::fs::write(t.dictionary(), "foo\nteh\n").expect("dictionary");
        let mut personal = Personal::load(&t.dictionary()).expect("personal dictionary");
        std::fs::write(t.dictionary(), "").expect("emptied");
        personal.add("teh").expect("a word known already still writes the list again");
        assert_eq!(saved(&t.dictionary()), ["foo", "teh"]);
        std::fs::write(t.dictionary(), "").expect("emptied");
        personal.add("one").expect("added");
        assert_eq!(saved(&t.dictionary()), ["foo", "one", "teh"]);
        // A list with its heading and no words was emptied on purpose.
        std::fs::write(t.dictionary(), "# My words\n").expect("cleared");
        personal.add("two").expect("added");
        assert_eq!(saved(&t.dictionary()), ["two"]);
    }

    #[test]
    fn a_word_that_could_not_be_saved_stays_misspelt_until_the_file_is_repaired() {
        let t = Folder::new("repaired");
        std::fs::write(t.dictionary(), b"on\ncaf\xe9\n").expect("dictionary");
        assert!(Personal::load(&t.dictionary()).is_err());
        let mut p = Proofer::with_engine("en-US", Box::new(Small), Personal::unreadable(&t.dictionary()));
        let text = "teh cat sat on";
        let wrong = vec![(0, 3), (12, 14)];
        assert_eq!(p.misspelled(text, &all(text)).0, wrong);
        p.add("teh").expect_err("the file is still unreadable");
        assert_eq!(p.misspelled(text, &all(text)).0, wrong, "a word that was not saved is still marked");
        std::fs::write(t.dictionary(), "on\n").expect("repaired");
        p.add("teh").expect("the file is read again");
        assert_eq!(saved(&t.dictionary()), ["on", "teh"]);
        assert_eq!(p.misspelled(text, &all(text)).0, [], "the words read from the file are right at once");
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_dictionary_is_left_alone() {
        use std::os::unix::fs::PermissionsExt as _;
        let t = Folder::new("read-only");
        std::fs::write(t.dictionary(), "foo\n").expect("dictionary");
        std::fs::set_permissions(t.dictionary(), std::fs::Permissions::from_mode(0o444)).expect("read-only");
        if std::fs::OpenOptions::new().write(true).open(t.dictionary()).is_ok() {
            return; // The administrator may write any file.
        }
        let mut personal = Personal::load(&t.dictionary()).expect("personal dictionary");
        personal.add("teh").expect_err("the file may not be written");
        assert!(!personal.contains("teh"));
        assert_eq!(saved(&t.dictionary()), ["foo"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_private_dictionary_stays_private() {
        use std::os::unix::fs::PermissionsExt as _;
        let t = Folder::new("private");
        std::fs::write(t.dictionary(), "foo\n").expect("dictionary");
        std::fs::set_permissions(t.dictionary(), std::fs::Permissions::from_mode(0o600)).expect("private");
        Personal::load(&t.dictionary()).expect("personal dictionary").add("teh").expect("added");
        let mode = std::fs::metadata(t.dictionary()).expect("dictionary").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_dictionary_is_written_through_its_link() {
        let t = Folder::new("linked");
        let kept = t.0.join("kept");
        std::fs::create_dir(&kept).expect("folder");
        std::os::unix::fs::symlink("kept/words.txt", t.dictionary()).expect("link");
        let mut personal = Personal::load(&t.dictionary()).expect("the linked file is not there yet");
        personal.add("one").expect("the linked file is made");
        personal.add("two").expect("the linked file is replaced");
        assert_eq!(saved(&kept.join("words.txt")), ["one", "two"]);
        assert!(std::fs::symlink_metadata(t.dictionary()).expect("link").file_type().is_symlink(), "the link is still a link");
    }

    #[test]
    fn a_language_without_a_dictionary_says_so_and_flags_nothing() {
        let (p, problem) = Proofer::open(&Catalog::default(), "en-US", Personal::default());
        assert_eq!(p.status(), Status::NoDictionary);
        assert!(problem.is_none());
        assert_eq!(p.misspelled("teh", &[(0, 3)]).0, Vec::<(usize, usize)>::new());
        let (p, _) = Proofer::open(&Catalog::default(), "ja-JP", Personal::default());
        assert_eq!(p.status(), Status::NotChecked);
    }
}
