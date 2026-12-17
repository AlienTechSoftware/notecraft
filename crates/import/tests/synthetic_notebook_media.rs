//! Synthetic notebook tests covering each embedded image (`png`, `gif`, `tiff`, `svg`)
//! and file attachment (`docx`, `pdf`, `pptx`, `xlsx`, `csv`, `rtf`) in its own test,
//! in both page formats.

use std::fs;
use std::path::{Path, PathBuf};

use notecraft_import::{Options, run};
use notecraft_model::PageFormat;
use notecraft_onenote::testing::OneNote;
use notecraft_store::testing::TempDir;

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

fn assert_single_asset_imports(is_picture: bool, name: &str, ext: &str, expected: &[u8]) {
    let attachment = if is_picture { OneNote::picture(name, name, ext, expected) } else { OneNote::file(name, ext, expected) };
    let mut section = OneNote::new();
    section.page_with_attachments(name, 1, &[OneNote::line(name)], &[attachment]);

    let src = TempDir::new("synthetic-media-src");
    let one_path = src.path().join(format!("{name}.one"));
    fs::write(&one_path, section.finish()).expect("write synthetic .one");

    for format in [PageFormat::Html, PageFormat::Cmgfm] {
        let temp = TempDir::new("synthetic-media-dest");
        let dest = temp.path().join("notebooks");
        let options = Options { format, ..Options::new(&one_path, &dest) };
        let report = run(&options, &mut quiet).expect("import synthetic section");
        assert_eq!(report.pages, 1, "{name} {format:?}");
        assert_eq!(report.images, usize::from(is_picture), "{name} {format:?}");
        assert_eq!(report.files, usize::from(!is_picture), "{name} {format:?}");

        let mut pages = Vec::new();
        page_folders(&dest, &mut pages);
        assert_eq!(pages.len(), 1, "{name} {format:?}");

        let matched = fs::read_dir(pages[0].join("assets"))
            .expect("assets dir")
            .flatten()
            .any(|e| e.file_name().to_string_lossy().ends_with(ext) && fs::read(e.path()).expect("asset").as_slice() == expected);
        assert!(matched, "{name} ({ext}) missing or altered in {format:?}");
    }
}

#[test]
fn imports_embedded_png() {
    assert_single_asset_imports(
        true,
        "sample.png",
        ".png",
        include_bytes!(concat!(env!("NOTECRAFT_ASSETS"), "/shared/fixtures/import/synthetic-pixel.png")),
    );
}

#[test]
fn imports_embedded_gif() {
    assert_single_asset_imports(
        true,
        "sample.gif",
        ".gif",
        b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;",
    );
}

#[test]
fn imports_embedded_tiff() {
    assert_single_asset_imports(true, "sample.tiff", ".tiff", b"II*\x00\x08\x00\x00\x00\x00\x00");
}

#[test]
fn imports_embedded_svg() {
    assert_single_asset_imports(true, "sample.svg", ".svg", b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\"/>");
}

#[test]
fn imports_attachment_docx() {
    assert_single_asset_imports(false, "doc.docx", ".docx", b"PK\x03\x04synthetic-docx");
}

#[test]
fn imports_attachment_pdf() {
    assert_single_asset_imports(false, "doc.pdf", ".pdf", b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n");
}

#[test]
fn imports_attachment_pptx() {
    assert_single_asset_imports(false, "deck.pptx", ".pptx", b"PK\x03\x04synthetic-pptx");
}

#[test]
fn imports_attachment_xlsx() {
    assert_single_asset_imports(false, "sheet.xlsx", ".xlsx", b"PK\x03\x04synthetic-xlsx");
}

#[test]
fn imports_attachment_csv() {
    assert_single_asset_imports(false, "data.csv", ".csv", b"col1,col2\n1,2\n");
}

#[test]
fn imports_attachment_rtf() {
    assert_single_asset_imports(false, "note.rtf", ".rtf", b"{\\rtf1\\ansi synthetic rtf}");
}
