use std::{env, fs, path::PathBuf};

fn unescape(value: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next()? {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            '\\' => out.push('\\'),
            _ => return None,
        }
    }
    Some(out)
}

/// A function that finds the second text of a pair by its first. The pairs go into a map once: a
/// `match` on so many texts compares them one after another, and every label drawn asks each frame.
fn lookup(function: &str, table: &str, pairs: &[(String, String)]) -> String {
    let rows: String = pairs.iter().map(|(from, to)| format!("({from:?}, {to:?}),\n")).collect();
    format!(
        "static {table}: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| HashMap::from([\n{rows}]));\n\
         pub fn {function}(text: &str) -> Option<&'static str> {{ {table}.get(text).copied() }}\n"
    )
}

fn main() {
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let catalog = manifest.join("../../i18n/en.tsv");
    println!("cargo:rerun-if-changed={}", catalog.display());
    let text = fs::read_to_string(&catalog).expect("read English UI catalog");
    let mut entries = Vec::new();
    for line in text.lines() {
        let mut columns = line.splitn(3, '\t');
        if columns.next() != Some("@id") {
            continue;
        }
        let Some(id) = columns.next().and_then(unescape) else { continue };
        let Some(source) = columns.next().and_then(unescape) else { continue };
        if id != "language.name" {
            entries.push((source, id));
        }
    }
    entries.sort();
    let mut by_id: Vec<_> = entries.iter().map(|(source, id)| (id.clone(), source.clone())).collect();
    // With two rows of one name the first counts.
    by_id.sort_by(|a, b| a.0.cmp(&b.0));
    by_id.dedup_by(|later, first| later.0 == first.0);
    entries.dedup_by(|later, first| later.0 == first.0);
    let generated = format!("{}{}", lookup("english_text", "ENGLISH", &by_id), lookup("source_id", "IDS", &entries));
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("out dir")).join("i18n_source_ids.rs");
    fs::write(out, generated).expect("write generated source IDs");
}
