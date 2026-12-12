//! The Welcome notebook ships one folder per interface language (`10-en` to `26-uk`) in both
//! editions. The release packaging checks that count in scripts that run without the repository
//! (on a build machine, inside an APK check, in the installer), so each one states the number
//! itself. This gate keeps every stated number equal to the folders in `docs/demo/DemoNotebook`,
//! so adding a language fails `cargo xtask ci` instead of the nightly release.

use std::fs;
use std::path::Path;
use std::process::Command;

/// Both editions of the Welcome notebook. They must hold the same language folders.
const EDITIONS: [&str; 2] = ["html", "cmgfm"];

/// The folder numbers the packaging checks recognise as languages: their patterns are
/// `(1[0-9]|2[0-9])-[a-z][a-z]`, so a 30th-numbered folder would be missed by all of them.
const NUMBERS: std::ops::RangeInclusive<u8> = 10..=29;

/// Every release check that states the language count, and the text it must contain.
/// `{n}` stands for the number of language folders and `{last}` for the highest folder number.
const SITES: &[(&str, &[&str])] = &[
    ("android/test.sh", &["len(languages) == {n},", "expected {n}:"]),
    (".github/web-build/bundle_demo.py", &["len(language_folders) != {n}:", "expected {n}\""]),
    (".github/web-build/test_bundle_demo.py", &["len(languages), {n},"]),
    (".github/web-build/web.diff", &["languages.len() != {n} {", "expected {n}\""]),
    ("apps/notecraft-setup/src/lib.rs", &["Ok(10..={last})", "language_count != {n} {", "expected {n}\""]),
    ("packaging/linux/package.sh", &["\"$count\" -eq {n} ]", "expected {n}\""]),
    ("packaging/linux/test.sh", &["\"$count\" -eq {n} ]", "expected {n}\""]),
    ("packaging/OSX/package.sh", &["\"$languages\" = {n} ]]", "expected {n}\""]),
    ("packaging/OSX/verify.sh", &["\"$languages\" = {n} ]]", "expected {n}\""]),
    ("packaging/windows/package.ps1", &["$Languages.Count -ne {n})", "expected {n}\""]),
];

/// The phrase every language-count check uses in its failure message; a file that has it but is
/// not in [`SITES`] is a new check this gate does not cover yet.
const PHRASE: &str = "language folders";

/// Files that mention [`PHRASE`] without stating the shipped count: this gate, and notes.
const NOT_CHECKS: &[&str] = &["xtask/", "docs/", "SKILLS/"];

pub fn run(root: &Path) -> Result<(), String> {
    let (count, last) = languages(root)?;
    let mut problems = Vec::new();
    for (path, needles) in SITES {
        match fs::read_to_string(root.join(path)) {
            Ok(text) => problems.extend(site_problems(path, &text, needles, count, last)),
            Err(error) => problems.push(format!("{path}: cannot read it ({error}); update SITES in xtask/src/language_count.rs")),
        }
    }
    problems.extend(uncovered(&files_with_phrase(root)?));
    if problems.is_empty() {
        println!("language-count: {count} Welcome notebook languages, stated by all {} release checks", SITES.len());
        return Ok(());
    }
    Err(format!("the Welcome notebook has {count} language folders (last {last}), but release checks disagree:\n  {}", problems.join("\n  ")))
}

/// The number of language folders in the Welcome notebook and the highest folder number, after
/// checking that both editions hold the same ones and every number is one the checks recognise.
fn languages(root: &Path) -> Result<(usize, u8), String> {
    let mut editions = Vec::new();
    for edition in EDITIONS {
        let dir = root.join("docs/demo/DemoNotebook").join(edition);
        let entries = fs::read_dir(&dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
        let mut folders = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
            if entry.file_type().is_ok_and(|kind| kind.is_dir())
                && let Some(name) = entry.file_name().to_str()
                && let Some(number) = language_number(name)
            {
                folders.push((number, name.to_string()));
            }
        }
        folders.sort();
        editions.push(folders);
    }
    let [html, cmgfm] = editions.as_slice() else { return Err("expected two editions".into()) };
    if html != cmgfm {
        return Err(format!("the html and cmgfm editions hold different language folders: {html:?} and {cmgfm:?}"));
    }
    let Some((last, _)) = html.last() else { return Err("the Welcome notebook has no language folders".into()) };
    if let Some((_, name)) = html.iter().find(|(number, _)| !NUMBERS.contains(number)) {
        return Err(format!(
            "language folder {name} is outside {}-{}, so the packaging checks' folder patterns would not count it",
            NUMBERS.start(),
            NUMBERS.end()
        ));
    }
    Ok((html.len(), *last))
}

/// The number of a language folder such as `25-pt`; `00-start` and other folders are not languages.
fn language_number(name: &str) -> Option<u8> {
    let (number, language) = name.split_once('-')?;
    let valid = number.len() == 2 && language.len() == 2 && language.bytes().all(|b| b.is_ascii_lowercase());
    number.parse::<u8>().ok().filter(|n| valid && *n >= 10)
}

/// What one release check gets wrong: each needle, with the real count filled in, must appear.
fn site_problems(path: &str, text: &str, needles: &[&str], count: usize, last: u8) -> Vec<String> {
    needles
        .iter()
        .map(|needle| needle.replace("{n}", &count.to_string()).replace("{last}", &last.to_string()))
        .filter(|needle| !text.contains(needle.as_str()))
        .map(|needle| format!("{path} does not contain `{needle}`"))
        .collect()
}

/// The tracked files that mention [`PHRASE`], from `git grep`.
fn files_with_phrase(root: &Path) -> Result<Vec<String>, String> {
    let output =
        Command::new("git").args(["grep", "-l", "-F", PHRASE]).current_dir(root).output().map_err(|e| format!("cannot run git grep: {e}"))?;
    // `git grep` exits 1 when nothing matches.
    if !output.status.success() && output.status.code() != Some(1) {
        return Err(format!("git grep failed: {}", String::from_utf8_lossy(&output.stderr)));
    }
    Ok(String::from_utf8_lossy(&output.stdout).lines().map(str::to_string).collect())
}

/// Checks that mention [`PHRASE`] but are not in [`SITES`].
fn uncovered(files: &[String]) -> Vec<String> {
    files
        .iter()
        .filter(|file| !NOT_CHECKS.iter().any(|prefix| file.starts_with(prefix)))
        .filter(|file| !SITES.iter().any(|(path, _)| path == file))
        .map(|file| format!("{file} mentions \"{PHRASE}\" but is not in SITES in xtask/src/language_count.rs"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_numbers_skip_the_start_section() {
        assert_eq!(language_number("25-pt"), Some(25));
        assert_eq!(language_number("10-en"), Some(10));
        assert_eq!(language_number("00-start"), None);
        assert_eq!(language_number("05-xx"), None);
        assert_eq!(language_number("_node.toml"), None);
        assert_eq!(language_number("25-PT"), None);
    }

    #[test]
    fn a_check_left_at_the_old_count_is_reported() {
        let stale = r#"assert len(languages) == 14, f"... expected 14: {sorted(languages)}""#;
        let needles = ["len(languages) == {n},", "expected {n}:"];
        assert_eq!(site_problems("android/test.sh", stale, &needles, 16, 25).len(), 2);
        let current = stale.replace("14", "16");
        assert!(site_problems("android/test.sh", &current, &needles, 16, 25).is_empty());
    }

    #[test]
    fn the_last_folder_number_is_checked() {
        let text = "matches!(number.parse::<u8>(), Ok(10..=25))";
        assert!(site_problems("lib.rs", text, &["Ok(10..={last})"], 16, 25).is_empty());
        assert_eq!(site_problems("lib.rs", text, &["Ok(10..={last})"], 17, 26).len(), 1);
    }

    #[test]
    fn a_new_check_outside_the_list_is_reported() {
        let files = ["android/test.sh".to_string(), "packaging/new.sh".to_string(), "docs/testing.md".to_string()];
        assert_eq!(
            uncovered(&files),
            vec!["packaging/new.sh mentions \"language folders\" but is not in SITES in xtask/src/language_count.rs".to_string()]
        );
    }

    #[test]
    fn every_release_check_states_the_shipped_count() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().map(Path::to_path_buf).unwrap_or_default();
        assert_eq!(run(&root), Ok(()));
    }
}
