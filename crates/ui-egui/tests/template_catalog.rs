//! Every built-in page template and category has a translated label in every language NoteCraft
//! ships, plus the two pseudo-locales used for testing. A template with no translation would show
//! English in the Templates pane, so this is checked against the real catalog files and the real
//! template list.

use notecraft_store::page_templates::{BUILT_IN, Category};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// The interface languages and the two pseudo-locales (`en-XA`, `ar-XB`).
const LANGUAGES: [&str; 20] =
    ["ar", "ar-XB", "de", "en", "en-XA", "es", "fa", "fr", "he", "hi", "it", "ja", "ko", "pl", "pt-BR", "ru", "tr", "uk", "ur", "zh"];

/// The catalog keys a template pane needs: one per category and one per built-in template.
fn required_keys() -> Vec<String> {
    let mut keys: Vec<String> = Category::ALL.iter().map(|c| format!("ui.template_category_{}", c.id())).collect();
    keys.extend(BUILT_IN.iter().map(|b| format!("ui.template_{}", b.id.replace('-', "_"))));
    keys
}

/// The keys a language file defines, read from its `@id<TAB>key<TAB>text` rows.
fn keys_in(language: &str) -> BTreeSet<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("i18n").join(format!("{language}.tsv"));
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    text.lines().filter_map(|line| line.strip_prefix("@id\t")).filter_map(|rest| rest.split('\t').next()).map(str::to_string).collect()
}

#[test]
fn every_template_label_is_translated_in_every_language() {
    let required = required_keys();
    let mut missing = Vec::new();
    for language in LANGUAGES {
        let have = keys_in(language);
        for key in &required {
            if !have.contains(key) {
                missing.push(format!("{language}: {key}"));
            }
        }
    }
    assert!(missing.is_empty(), "{} template labels have no translation:\n{}", missing.len(), missing.join("\n"));
}
