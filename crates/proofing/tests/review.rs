//! Work done by the spelling pane as it moves through the page.
use notecraft_proofing::{Catalog, Personal, Proofer};
use std::path::PathBuf;

fn english() -> Proofer {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dicts");
    let (checker, problem) = Proofer::open(&Catalog::scan(&[folder]), "en-US", Personal::default());
    assert!(problem.is_none());
    checker
}

fn check(p: &Proofer, text: &str) -> (Vec<(usize, usize)>, usize) {
    p.misspelled(text, &[(0, text.chars().count())])
}

#[test]
fn review_rechecks_only_the_edited_paragraph() {
    let mut p = english();
    let mut page: Vec<_> = (0..64).map(|i| format!("The cat jumpped over teh dog. {i}")).collect();
    let scan = |p: &Proofer, page: &[String]| page.iter().map(|text| check(p, text).0.len()).sum::<usize>();
    assert_eq!(scan(&p, &page), 128);
    assert_eq!(p.work().paragraphs, 64);
    assert_eq!(p.work().suggestions, 0);
    p.ignore("teh");
    assert_eq!(scan(&p, &page), 64);
    assert_eq!(p.work().paragraphs, 64);
    p.add("jumpped").unwrap();
    assert_eq!(scan(&p, &page), 0);
    assert_eq!(p.work().paragraphs, 64);
    page[31].push_str(" Speling");
    assert_eq!(scan(&p, &page), 1);
    assert_eq!(p.work().paragraphs, 65);
    assert_eq!(p.work().suggestions, 0);
}

#[test]
fn review_keeps_prose_ranges_script_counts_and_case_distinct() {
    let mut p = english();
    let text = "Teh teh \u{03c0}";
    assert_eq!(check(&p, text), (vec![(0, 3), (4, 7)], 1));
    assert_eq!(p.misspelled(text, &[(0, 3)]), (vec![(0, 3)], 0));
    p.ignore("teh");
    assert_eq!(check(&p, text), (vec![(0, 3)], 1));
    p.add("teh").unwrap();
    assert_eq!(check(&p, text), (vec![], 1));
    assert_eq!(p.misspelled(text, &[(0, 3)]), (vec![], 0));
    assert_eq!(p.work().paragraphs, 2);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn review_only_requests_the_selected_word_and_reuses_it_for_the_menu() {
    let mut p = english();
    assert_eq!(check(&p, "teh speling jumpped").0.len(), 3);
    assert_eq!(p.work().suggestions, 0);
    assert!(p.suggest("teh", 0).is_empty());
    assert_eq!(p.work().suggestions, 0);
    assert_eq!(p.poll_suggestions("teh", 6), None);
    assert_eq!(p.suggest("teh", 1), ["the"]);
    assert_eq!(p.work().suggestions, 1);
    assert_eq!(p.poll_suggestions("teh", 5), Some(p.suggest("teh", 5)));
    assert_eq!(p.poll_suggestions("speling", 6), None);
    let choices = loop {
        if let Some(choices) = p.poll_suggestions("jumpped", 6) {
            break choices;
        }
        std::thread::yield_now();
    };
    assert_eq!(choices, english().suggest("jumpped", 6));
    assert_eq!(p.work().suggestions, 3);
    assert_eq!(p.poll_suggestions("catts", 6), None);
    p.clear_page();
    check(&p, "teh speling jumpped");
    assert_eq!(p.work().paragraphs, 2);
    assert_eq!(p.poll_suggestions("teh", 5), None);
    assert_eq!(p.suggest("teh", 1), ["the"]);
    assert_eq!(p.work().suggestions, 5);
}

#[test]
fn review_accepts_a_portuguese_word_when_its_last_part_is_accepted() {
    let dictionary = notecraft_proofing::Hunspell::from_texts("SET UTF-8\n", "1\nlivro\n").unwrap();
    let mut p = Proofer::with_engine("pt-BR", Box::new(dictionary), Personal::default());
    let text = "Vender-me vender-me";
    assert_eq!(check(&p, text).0, [(0, 9), (10, 19)]);
    p.ignore("me");
    assert_eq!(check(&p, text).0, [(0, 9), (10, 19)]);
    p.add("vender").unwrap();
    assert!(check(&p, text).0.is_empty());
    assert_eq!(p.work().paragraphs, 1);
}

#[test]
fn review_keeps_the_unchanged_line_while_typing_many_edits() {
    let p = english();
    for n in 0..5_000 {
        assert_eq!(check(&p, "teh dog").0, [(0, 3)]);
        check(&p, &format!("the cat {n} jumpped"));
    }
    assert_eq!(p.work().paragraphs, 5_001);
}
