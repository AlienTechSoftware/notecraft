//! Ink to Text and Ink to Math (issues #271, #272): the handwriting picked up on a page, drawn as
//! a picture (see `notecraft_engine::ink_picture`) for the recogniser Copy Text from Picture uses,
//! and the text read made ready for the page.

use std::path::{Path, PathBuf};

use notecraft_ink::Stroke;

/// The writing among `strokes` drawn black on white, or `None` when there is no writing.
pub fn picture(strokes: &[Stroke]) -> Option<image::GrayImage> {
    notecraft_engine::ink_picture::draw(strokes).map(|drawn| drawn.image)
}

/// A folder of its own for one reading: the picture and what the recogniser writes beside it.
/// The window removes it when the review closes.
pub fn folder() -> PathBuf {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    std::env::temp_dir().join(format!("notecraft-ink-to-text-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)))
}

/// Writes the picture of the writing into `folder` and gives its path.
pub fn save_picture(picture: &image::GrayImage, folder: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let path = folder.join("handwriting.png");
    picture.save(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

/// The TeX of an equation as the page keeps it: one line, without the `$$` a person may have typed
/// round it. `None` when nothing is left.
pub fn equation(tex: &str) -> Option<String> {
    let tex = tex.split_whitespace().collect::<Vec<_>>().join(" ");
    let tex = tex.trim().trim_start_matches("$$").trim_end_matches("$$").trim().trim_matches('$').trim().to_string();
    (!tex.is_empty()).then_some(tex)
}

/// The text as paragraphs: one a line, without the blank lines.
pub fn paragraphs(text: &str) -> Vec<String> {
    text.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_equation_is_one_line_of_tex_without_its_dollars() {
        assert_eq!(equation(" x^2 +\n y^2 = z^2 ").as_deref(), Some("x^2 + y^2 = z^2"));
        assert_eq!(equation(r"$$\frac{a}{b}$$").as_deref(), Some(r"\frac{a}{b}"));
        assert_eq!(equation(r"$e^{i\pi}$").as_deref(), Some(r"e^{i\pi}"));
        assert_eq!(equation(" $$ \n $$ "), None);
    }

    #[test]
    fn the_text_becomes_one_paragraph_a_line() {
        assert_eq!(paragraphs("  Buy milk \n\nCall Sam\n"), vec!["Buy milk".to_string(), "Call Sam".to_string()]);
        assert!(paragraphs(" \n ").is_empty());
    }
}
