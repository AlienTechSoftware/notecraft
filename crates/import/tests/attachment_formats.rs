//! Pictures and files of every format OneNote stores are imported with their bytes intact, in
//! both page formats. A picture with no recorded extension is saved with the type its bytes say.

use std::fs;
use std::path::{Path, PathBuf};

use notecraft_import::{Options, run};
use notecraft_model::PageFormat;
use notecraft_store::testing::TempDir;

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/synthetic");

fn quiet(_: &notecraft_import::Event<'_>) {}

fn page_folders(root: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(root).expect("dir").flatten() {
        let path = entry.path();
        if !path.is_dir() || path.file_name().is_some_and(|n| n == ".notecraft") {
            continue;
        }
        if path.join("index.md").exists() || path.join("index.html").exists() {
            out.push(path.clone());
        }
        page_folders(&path, out);
    }
}

fn assets_of(page: &Path) -> Vec<(String, Vec<u8>)> {
    let dir = page.join("assets");
    let mut out: Vec<(String, Vec<u8>)> = fs::read_dir(&dir)
        .map(|entries| entries.flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), fs::read(e.path()).expect("asset"))).collect())
        .unwrap_or_default();
    out.sort();
    out
}

#[test]
fn every_picture_and_file_keeps_its_bytes_in_both_formats() {
    let pixel_png = fs::read(format!("{FIXTURES}/attachments/sample.png")).expect("png");
    let pixel_jpg = fs::read(format!("{FIXTURES}/attachments/sample.jpg")).expect("jpg");
    let pixel_gif = fs::read(format!("{FIXTURES}/attachments/sample.gif")).expect("gif");
    let pixel_bmp = fs::read(format!("{FIXTURES}/attachments/sample.bmp")).expect("bmp");
    for format in [PageFormat::Html, PageFormat::Cmgfm] {
        let temp = TempDir::new("attachment-formats");
        let dest = temp.path().join("notebooks");
        let options = Options { format, ..Options::new(Path::new(FIXTURES).join("attachment-formats.one"), &dest) };
        let report = run(&options, &mut quiet).expect("import the attachment section");
        assert_eq!(report.pages, 1, "{format:?}");
        assert_eq!(report.images, 6, "{format:?}: six pictures");
        assert_eq!(report.files, 1, "{format:?}: one file");

        let mut pages = Vec::new();
        page_folders(&dest, &mut pages);
        assert_eq!(pages.len(), 1, "{format:?}");
        let assets = assets_of(&pages[0]);
        let bytes_of = |ext: &str| assets.iter().filter(|(name, _)| name.ends_with(ext)).map(|(_, b)| b.clone()).collect::<Vec<_>>();
        assert!(bytes_of(".png").contains(&pixel_png), "{format:?}: the PNG keeps its bytes");
        assert!(bytes_of(".jpg").contains(&pixel_jpg), "{format:?}: the JPEG keeps its bytes");
        assert!(bytes_of(".gif").contains(&pixel_gif), "{format:?}: the GIF keeps its bytes");
        assert!(bytes_of(".bmp").contains(&pixel_bmp), "{format:?}: the BMP keeps its bytes");
        assert!(bytes_of(".svg").iter().any(|b| b.starts_with(b"<svg")), "{format:?}: the SVG keeps its bytes");
        // The picture with no recorded extension is saved as the PNG its bytes are.
        assert!(bytes_of(".png").len() >= 2, "{format:?}: the picture with no extension is saved as a PNG");
        assert!(bytes_of(".txt").iter().any(|b| b == b"Synthetic attachment text.\n"), "{format:?}: the text file keeps its bytes");
    }
}
