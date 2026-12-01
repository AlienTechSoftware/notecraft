//! The catalog, a Hunspell dictionary and a thesaurus read from files, as the app finds them.

use notecraft_proofing::{Catalog, Personal, Proofer, Source, Status};
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

#[test]
fn a_folder_of_dictionaries_is_catalogued_by_language() {
    // The fixtures folder holds `dicts/`, one level down, as LibreOffice keeps its dictionaries.
    let catalog = Catalog::scan(&[fixtures()]);
    assert_eq!(catalog.languages(), ["en-US"], "only what the folder holds, whatever this computer has");
    assert!(matches!(catalog.source("en-US"), Some(("en-US", Source::Hunspell { .. }))));
    assert_eq!(catalog.source("en-GB").map(|(t, _)| t), Some("en-US"), "another region of the language");
    assert!(catalog.source("de-DE").is_none());
    assert_eq!(catalog.thesaurus("en").map(|(t, _)| t), Some("en-US"));
    assert_eq!(catalog.automatic(Some("de-DE")).as_deref(), Some("en-US"), "the first language when the system's has none");
}

#[test]
fn a_hunspell_dictionary_checks_words_with_their_endings_and_suggests() {
    let catalog = Catalog::scan(&[fixtures().join("dicts")]);
    let (proofer, problem) = Proofer::open(&catalog, "en-US", Personal::default());
    assert!(problem.is_none(), "{problem:?}");
    assert_eq!(proofer.status(), Status::Checking { native: false });
    for right in ["the", "The", "cats", "jumped", "notes", "NoteCraft", "Happy"] {
        assert!(proofer.is_correct(right), "{right}");
    }
    for wrong in ["teh", "catts", "jumpped", "speling"] {
        assert!(!proofer.is_correct(wrong), "{wrong}");
    }
    assert_eq!(proofer.suggest("teh", 3).first().map(String::as_str), Some("the"));
    assert_eq!(proofer.suggest("speling", 3).first().map(String::as_str), Some("spelling"));
    let text = "The quick brown fox jumpped over teh lazy dog";
    let (wrong, other) = proofer.misspelled(text, &[(0, text.chars().count())]);
    assert_eq!(wrong, vec![(20, 27), (33, 36)]);
    assert_eq!(other, 0);
}
