use std::fs;
use std::io;
use std::path::Path;

use notecraft_onenote::testing::{OneNote, Toc};

/// Writes the deterministic `.one` files used by the importer regression corpus.
pub fn generate(root: &Path) -> io::Result<()> {
    fs::create_dir_all(root)?;

    let mut rich = OneNote::new();
    rich.page("Start", 1, &[OneNote::line("synthetic plain text"), OneNote::styled("synthetic bold", true, false)]);
    rich.page("Child", 2, &[OneNote::line("synthetic child page")]);
    rich.page("Arabic page", 1, &[OneNote::line("مرحبا بالعالم"), OneNote::line("نص تجريبي آمن")]);
    write_case(root, "rich-content.one", rich.finish())?;

    let mut hierarchy = OneNote::new();
    hierarchy.page("Top level", 1, &[OneNote::line("synthetic top-level page")]);
    hierarchy.page("Second level", 2, &[OneNote::line("synthetic second-level page")]);
    hierarchy.page("Third level", 3, &[OneNote::line("synthetic third-level page")]);
    hierarchy.page("Next top level", 1, &[OneNote::line("synthetic next top-level page")]);
    write_case(root, "page-hierarchy.one", hierarchy.finish())?;

    let mut formatted = OneNote::new();
    formatted.page(
        "Formatted text",
        1,
        &[
            OneNote::line("synthetic plain run"),
            OneNote::styled("synthetic bold run", true, false),
            OneNote::styled("synthetic italic run", false, true),
        ],
    );
    write_case(root, "formatted-text.one", formatted.finish())?;

    let png = include_bytes!(concat!(env!("NOTECRAFT_ASSETS"), "/shared/fixtures/import/synthetic-pixel.png"));
    let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="2"><path d="M0 0L2 2" stroke="#000"/></svg>"##;
    let text = b"Synthetic attachment content.\n";
    let mut assets = OneNote::new();
    assets.page_with_attachments(
        "Asset gallery",
        1,
        &[OneNote::line("synthetic assets stay attached")],
        &[
            OneNote::picture("sample.png", "raster sample", "png", png),
            OneNote::picture("sample.svg", "vector sample", "svg", svg),
            OneNote::picture_without_data("missing.png", "missing sample", "png"),
            OneNote::file("notes.txt", "txt", text),
        ],
    );
    write_case(root, "asset-pack.one", assets.finish())?;

    let current = OneNote::new().with_page("Current", &[OneNote::line("newest synthetic version")]).finish();
    let previous = OneNote::new().with_page("Previous", &[OneNote::line("older synthetic version")]).finish();
    let broken = current.get(..64).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "synthetic section is too short"))?.to_vec();
    write_case(root, "versions (On 1-2-2026).one", current.clone())?;
    write_case(root, "versions (On 1-2-2025).one", previous)?;
    write_case(root, "broken.one", broken)?;

    // Every picture format OneNote stores, a picture with no extension recorded, an SVG, and a text
    // file. All carry their data, so the section is complete for any reader.
    let mut formats = OneNote::new();
    let png = include_bytes!(concat!(env!("NOTECRAFT_ASSETS"), "/shared/fixtures/import/synthetic/attachments/sample.png"));
    let jpg = include_bytes!(concat!(env!("NOTECRAFT_ASSETS"), "/shared/fixtures/import/synthetic/attachments/sample.jpg"));
    let gif = include_bytes!(concat!(env!("NOTECRAFT_ASSETS"), "/shared/fixtures/import/synthetic/attachments/sample.gif"));
    let bmp = include_bytes!(concat!(env!("NOTECRAFT_ASSETS"), "/shared/fixtures/import/synthetic/attachments/sample.bmp"));
    let vector = br##"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="4" height="4" fill="#c83c28"/></svg>"##;
    formats.page_with_attachments(
        "Picture formats",
        1,
        &[OneNote::line("synthetic pictures and files")],
        &[
            OneNote::picture("sample-png.png", "png picture", "png", png),
            OneNote::picture("sample-jpg.jpg", "jpeg picture", "jpg", jpg),
            OneNote::picture("sample-gif.gif", "gif picture", "gif", gif),
            OneNote::picture("sample-bmp.bmp", "bmp picture", "bmp", bmp),
            OneNote::picture("no-extension", "picture without a recorded type", "", png),
            OneNote::picture("sample-svg.svg", "svg picture", "svg", vector),
            OneNote::file(
                "notes.txt",
                "txt",
                b"Synthetic attachment text.
",
            ),
        ],
    );
    write_case(root, "attachment-formats.one", formats.finish())?;

    // Issue #416 shape: a blank titled page, then a repeated title and a last page.
    let mut shape = OneNote::new();
    shape.page("Overview", 1, &[]);
    shape.page("Solar", 1, &[OneNote::line("synthetic solar text")]);
    shape.page("Mini System", 1, &[OneNote::line("synthetic mini system text")]);
    shape.page("Overview", 1, &[OneNote::line("synthetic second overview text")]);
    shape.page("Wind", 1, &[OneNote::line("synthetic wind text")]);
    write_case(root, "issue-416-shape.one", shape.finish())?;

    // Mixed nesting: level 2 and 3 pages under level 1, a level 3 page directly under a level 2, and a
    // level 2 page after deeper pages.
    let mut nested = OneNote::new();
    nested.page("Alpha", 1, &[OneNote::line("synthetic alpha text")]);
    nested.page("Alpha one", 2, &[OneNote::line("synthetic alpha one text")]);
    nested.page("Alpha one a", 3, &[OneNote::line("synthetic alpha one a text")]);
    nested.page("Alpha one b", 3, &[OneNote::line("synthetic alpha one b text")]);
    nested.page("Alpha two", 2, &[OneNote::line("synthetic alpha two text")]);
    nested.page("Beta", 1, &[OneNote::line("synthetic beta text")]);
    nested.page("Beta deep", 3, &[OneNote::line("synthetic beta deep text")]);
    nested.page("Beta one", 2, &[OneNote::line("synthetic beta one text")]);
    write_case(root, "nested-levels.one", nested.finish())?;

    // Section groups are folders: an outer group with a section, a nested group, and a loose section.
    let groups = root.join("groups");
    fs::create_dir_all(groups.join("Outer").join("Inner"))?;
    let loose = OneNote::new().with_page("Loose section page", &[OneNote::line("synthetic loose section text")]).finish();
    fs::write(groups.join("Loose.one"), loose)?;
    let outer = OneNote::new().with_page("Outer section page", &[OneNote::line("synthetic outer section text")]).finish();
    fs::write(groups.join("Outer").join("Outer section.one"), outer)?;
    let inner = OneNote::new().with_page("Inner section page", &[OneNote::line("synthetic inner section text")]).finish();
    fs::write(groups.join("Outer").join("Inner").join("Inner section.one"), inner)?;

    let color_root = root.join("colors").join("Work");
    fs::create_dir_all(&color_root)?;
    let planning = OneNote::new()
        .with_identity(2)
        .with_color(0x001E_8A44)
        .with_page("Synthetic color page", &[OneNote::line("synthetic color metadata")])
        .finish();
    fs::write(color_root.join("Planning.one"), planning)?;
    let archive = OneNote::new()
        .with_identity(3)
        .with_color(0x00C0_392B)
        .with_page("Synthetic archive page", &[OneNote::line("synthetic fallback color")])
        .finish();
    fs::write(color_root.join("Archive.one"), archive)?;
    let toc = Toc::new()
        .with_color(0x007A_45B8)
        .section("Planning.one", OneNote::file_identity(2), Some(0x001A_5FD0))
        .section("Archive.one", OneNote::file_identity(3), Some(u32::MAX))
        .finish();
    fs::write(color_root.join(".onetoc2"), toc)?;
    Ok(())
}

fn write_case(root: &Path, name: &str, bytes: Vec<u8>) -> io::Result<()> {
    fs::write(root.join(name), bytes)
}
