//! Ink to Text and Ink to Math (issues #271, #272): the handwriting picked up on a page, drawn as
//! a picture (see `notecraft_engine::ink_picture`) for the recogniser Copy Text from Picture uses,
//! and the text read made ready for the page.

use std::path::PathBuf;

pub(crate) use notecraft_engine::ink_picture::{bounds, is_writing};
use notecraft_ink::Stroke;

/// The writing among `strokes` drawn black on white, or `None` when there is no writing.
pub fn picture(strokes: &[Stroke]) -> Option<image::GrayImage> {
    notecraft_engine::ink_picture::draw(strokes).map(|drawn| drawn.image)
}

/// Owns the scratch picture and recognition output for one review.
pub struct ReviewFolder(PathBuf);

impl ReviewFolder {
    fn create(path: PathBuf) -> std::io::Result<Self> {
        // Never reuse or clean up a directory we did not create.
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            std::fs::DirBuilder::new().mode(0o700).create(&path)?;
        }
        #[cfg(not(unix))]
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for ReviewFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Writes a review picture into its own private scratch directory.
pub fn save_picture(picture: &image::GrayImage) -> Result<(ReviewFolder, PathBuf), String> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!("notecraft-ink-to-text-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let folder = ReviewFolder::create(path).map_err(|e| e.to_string())?;
    let path = folder.0.join("handwriting.png");
    picture.save(&path).map_err(|e| e.to_string())?;
    Ok((folder, path))
}

/// The TeX of an equation as the page keeps it: one line, without a matching pair of outer
/// dollar delimiters. A lone or escaped dollar within the TeX is not a delimiter.
pub fn equation(tex: &str) -> Option<String> {
    let tex = tex.split_whitespace().collect::<Vec<_>>().join(" ");
    if tex.is_empty() || tex.bytes().all(|b| b == b'$') {
        return None;
    }

    let open = tex.bytes().take_while(|&b| b == b'$').count();
    let trailing = tex.bytes().rev().take_while(|&b| b == b'$').count();
    // A backslash escapes the first dollar of a trailing run, not the rest.
    let escapes = tex[..tex.len() - trailing].bytes().rev().take_while(|&b| b == b'\\').count();
    let close = trailing.saturating_sub(escapes % 2);
    if matches!(open, 1 | 2) && close == open {
        let inner = tex[open..tex.len() - close].trim();
        return (!inner.is_empty()).then(|| inner.to_owned());
    }
    Some(tex)
}

/// The text as paragraphs: one a line, without the blank lines.
pub fn paragraphs(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(unix, not(target_os = "android")))]
    #[test]
    fn scratch_picture_is_private_and_a_preexisting_folder_is_not_used() {
        use std::os::unix::fs::PermissionsExt as _;
        let sample = image::GrayImage::new(2, 2);
        let (folder, path) = save_picture(&sample).unwrap();
        let dir = folder.0.clone();
        assert!(path.is_file());
        assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o077, 0);
        assert!(ReviewFolder::create(dir.clone()).is_err());
        assert!(path.is_file());
        drop(folder);
        assert!(!dir.exists());
    }

    #[test]
    fn an_equation_is_one_line_of_tex_without_its_dollars() {
        assert_eq!(equation(" x^2 +\n y^2 = z^2 ").as_deref(), Some("x^2 + y^2 = z^2"));
        assert_eq!(equation(r"$$\frac{a}{b}$$").as_deref(), Some(r"\frac{a}{b}"));
        assert_eq!(equation(r"$e^{i\pi}$").as_deref(), Some(r"e^{i\pi}"));
        assert_eq!(equation(" $$ \n $$ "), None);
    }

    #[test]
    fn equation_keeps_escaped_and_unmatched_dollars() {
        for input in [r"x + \$", r"$x + \$", r"x + \$$", "$x$$", "$$x$", "$x", "x$"] {
            assert_eq!(equation(input).as_deref(), Some(input));
        }
        assert_eq!(equation(r"$x + \$$").as_deref(), Some(r"x + \$"));
        assert_eq!(equation(r"$$x + \$$$").as_deref(), Some(r"x + \$"));
        assert_eq!(equation(r"$$x + \$ $$").as_deref(), Some(r"x + \$"));
        assert_eq!(equation(r"$x \\$").as_deref(), Some(r"x \\"));
        for empty in ["", " ", "$", "$$", "$ $", "$$ $$"] {
            assert_eq!(equation(empty), None, "{empty:?}");
        }
    }

    #[test]
    fn the_text_becomes_one_paragraph_a_line() {
        assert_eq!(paragraphs("  Buy milk \n\nCall Sam\n"), vec!["Buy milk".to_string(), "Call Sam".to_string()]);
        assert!(paragraphs(" \n ").is_empty());
    }
}
