//! A printout's pages for the Kotlin app. The phone draws each page of a PDF with its own
//! renderer into its cache; this keeps those pictures in the page's folder under the names the
//! desktop's printouts have (`crates/ui-egui/src/printout.rs`), `assets/<file>.printout-001.png`
//! and on, so either app reads the other's printouts.

use std::fs;
use std::path::{Path, PathBuf};

/// Copies `pages` (pictures, in order) into the assets of the page in `page_dir` as the
/// printout of `link` (`assets/a.pdf`, a file of that page), and gives their links. When one
/// can't be stored, those already stored are taken back out.
pub fn store(page_dir: &Path, link: &str, pages: &[PathBuf]) -> Result<Vec<String>, String> {
    let base = link
        .strip_prefix("assets/")
        .filter(|b| !b.is_empty() && !b.contains(['/', '\\']) && !matches!(*b, "." | ".."))
        .ok_or_else(|| format!("{link} is not a file of the page"))?;
    let assets = page_dir.join("assets");
    // The pictures go into the page's own folder only: an assets folder that is a link to
    // somewhere else (from a synced or imported notebook) is not written through.
    if is_link(&assets) {
        return Err("the page's files are kept somewhere else, so the printout can't be stored".into());
    }
    if !assets.join(base).is_file() {
        return Err(format!("{link} is not in the page's folder"));
    }
    if pages.is_empty() {
        return Err("the printout has no pages".into());
    }
    let mut stored: Vec<PathBuf> = Vec::with_capacity(pages.len());
    for (index, page) in pages.iter().enumerate() {
        let target = assets.join(format!("{base}.printout-{:03}.png", index + 1));
        // A link already under the picture's name is taken away, not written through.
        let cleared = if is_link(&target) { fs::remove_file(&target) } else { Ok(()) };
        if let Err(e) = cleared.and_then(|()| fs::copy(page, &target)) {
            for path in &stored {
                let _ = fs::remove_file(path);
            }
            return Err(format!("printout page {} could not be stored: {e}", index + 1));
        }
        stored.push(target);
    }
    Ok((1..=stored.len()).map(|n| format!("assets/{base}.printout-{n:03}.png")).collect())
}

/// Whether `path` is a symbolic link (whatever it points at, or nothing).
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

#[cfg(test)]
mod tests {
    use super::*;

    use notecraft_store::testing::TempDir;

    fn page_with(file: &str) -> (TempDir, PathBuf) {
        let root = TempDir::new("bridge-printout");
        let page = root.path().join("page");
        fs::create_dir_all(page.join("assets")).expect("assets");
        fs::write(page.join("assets").join(file), b"%PDF").expect("file");
        (root, page)
    }

    #[test]
    fn pages_get_the_desktops_names_beside_their_file() {
        let (root, page) = page_with("a.pdf");
        let drawn: Vec<PathBuf> = (1..=2).map(|n| root.path().join(format!("drawn-{n}.png"))).collect();
        for (n, path) in drawn.iter().enumerate() {
            fs::write(path, [n as u8]).expect("drawn");
        }
        let links = store(&page, "assets/a.pdf", &drawn).expect("stored");
        assert_eq!(links, vec!["assets/a.pdf.printout-001.png", "assets/a.pdf.printout-002.png"]);
        assert_eq!(fs::read(page.join("assets/a.pdf.printout-002.png")).expect("page 2"), vec![1]);
    }

    #[test]
    fn only_a_file_of_the_page_is_printed_out() {
        let (root, page) = page_with("a.pdf");
        let drawn = vec![root.path().join("drawn.png")];
        fs::write(&drawn[0], b"x").expect("drawn");
        for link in ["a.pdf", "assets/../a.pdf", "assets/sub/a.pdf", "assets/", "assets/missing.pdf", "https://x.test/a.pdf"] {
            assert!(store(&page, link, &drawn).is_err(), "{link}");
        }
        assert!(store(&page, "assets/a.pdf", &[]).is_err(), "no pages");
    }

    /// A link planted under a printout picture's name (a crafted or synced notebook) is
    /// replaced, so nothing outside the page's folder is written.
    #[cfg(unix)]
    #[test]
    fn a_link_under_a_pictures_name_is_not_written_through() {
        let (root, page) = page_with("a.pdf");
        let outside = root.path().join("outside.txt");
        fs::write(&outside, b"keep").expect("outside");
        std::os::unix::fs::symlink(&outside, page.join("assets/a.pdf.printout-001.png")).expect("link");
        let drawn = vec![root.path().join("drawn.png")];
        fs::write(&drawn[0], b"picture").expect("drawn");
        store(&page, "assets/a.pdf", &drawn).expect("stored");
        assert_eq!(fs::read(&outside).expect("outside"), b"keep");
        assert_eq!(fs::read(page.join("assets/a.pdf.printout-001.png")).expect("page 1"), b"picture");
    }

    #[test]
    fn a_page_that_cannot_be_stored_leaves_nothing_behind() {
        let (root, page) = page_with("a.pdf");
        let first = root.path().join("drawn-1.png");
        fs::write(&first, b"x").expect("drawn");
        let missing = root.path().join("never-drawn.png");
        assert!(store(&page, "assets/a.pdf", &[first, missing]).is_err());
        assert!(!page.join("assets/a.pdf.printout-001.png").exists());
    }
}
