//! RFC 0003: a page's OneNote strokes are kept beside its ink layer, as read, in `ink-original.json`.

use std::fs;
use std::path::{Path, PathBuf};

use notecraft_formats::ink::InkData;
use notecraft_import::{Options, run};
use notecraft_model::PageFormat;
use notecraft_store::testing::TempDir;

const SAMPLES: &str = concat!(env!("NOTECRAFT_ASSETS"), "/shared/fixtures/import/3p/onenote.rs/samples/joplin");

fn quiet(_: &notecraft_import::Event<'_>) {}

fn pages_with(root: &Path, file: &str, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(root).expect("dir").flatten() {
        let path = entry.path();
        if !path.is_dir() || path.file_name().is_some_and(|n| n == ".notecraft") {
            continue;
        }
        if path.join(file).exists() {
            out.push(path.clone());
        }
        pages_with(&path, file, out);
    }
}

#[test]
fn the_original_strokes_sit_beside_the_ink_layer_in_both_formats() {
    for format in [PageFormat::Html, PageFormat::Cmgfm] {
        let temp = TempDir::new("ink-original");
        let dest = temp.path().join("notebooks");
        let options = Options { format, ..Options::new(Path::new(SAMPLES).join("desktop_missing_ink.one"), &dest) };
        run(&options, &mut quiet).expect("import the ink section");

        let mut layers = Vec::new();
        pages_with(&dest, "ink.svg", &mut layers);
        assert!(!layers.is_empty(), "{format:?}: a page has an ink layer");
        let mut strokes = 0;
        for page in &layers {
            let text = fs::read_to_string(page.join("ink-original.json")).expect("the original strokes sit beside the layer");
            let data = InkData::from_json(&text).expect("readable original");
            assert_eq!(data.meta.get("source").map(String::as_str), Some("OneNote ink"));
            strokes += data.strokes.len();
        }
        assert_eq!(strokes, 14, "{format:?}: all 14 strokes, as read");
    }
}
