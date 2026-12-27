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

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn one_parse_serves_concurrent_windows_and_region_fallbacks() {
    let dir = dictionary_folder();
    std::fs::write(dir.join("en_US.dic"), "2\ncats\nwindows\n").unwrap();
    let catalog = Catalog::scan(std::slice::from_ref(&dir));
    let other = Catalog::scan(std::slice::from_ref(&dir));
    let parses = std::thread::scope(|scope| {
        let handles = [(&catalog, "en-US"), (&catalog, "en-GB"), (&other, "en"), (&other, "en-US")].map(|(source, tag)| {
            let catalog = source.clone();
            scope.spawn(move || catalog.preload(tag).expect("read"))
        });
        handles.into_iter().map(|h| h.join().expect("worker")).filter(|loaded| *loaded).count()
    });
    let (mut first, _) = Proofer::open(&catalog, "en", Personal::default());
    first.ignore("teh");
    let (second, _) = Proofer::open(&catalog, "en-GB", Personal::default());
    assert!(first.is_correct("teh"));
    assert!(!second.is_correct("teh"));
    assert!(second.is_correct("cats"));
    assert!(!catalog.preload("en").expect("still loaded"));
    std::fs::remove_dir_all(dir).unwrap();
    assert_eq!(parses, 1);
}

fn dictionary_folder() -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("nc-dict-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("en_US.aff"), "SET UTF-8\n").unwrap();
    dir
}

#[test]
fn reopening_sees_replaced_words_even_with_the_same_size_and_time() {
    let dir = dictionary_folder();
    let dic = dir.join("en_US.dic");
    std::fs::write(&dic, "1\ncat\n").unwrap();
    let time = dic.metadata().unwrap().modified().unwrap();
    let catalog = Catalog::scan(std::slice::from_ref(&dir));
    let (first, _) = Proofer::open(&catalog, "en", Personal::default());
    std::fs::write(&dic, "1\ndog\n").unwrap();
    std::fs::File::options().write(true).open(&dic).unwrap().set_modified(time).unwrap();
    let (second, _) = Proofer::open(&catalog, "en", Personal::default());
    assert!(first.is_correct("cat") && !first.is_correct("dog"));
    assert!(second.is_correct("dog") && !second.is_correct("cat"));
    std::fs::remove_dir_all(dir).unwrap();
}
