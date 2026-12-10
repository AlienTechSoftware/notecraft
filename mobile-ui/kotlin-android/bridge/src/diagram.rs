//! A Mermaid diagram for the Kotlin app: `notecraft_diagram` draws it as SVG in the page's
//! colours, as on the desktop, and this rasterises that with resvg into a PNG the app shows,
//! since Android draws no SVG itself. Words are set in the phone's own fonts.

use notecraft_diagram::Palette;
use resvg::{tiny_skia, usvg};
use std::sync::{Arc, OnceLock};

/// The longest side of a drawn diagram, in pixels: a picture larger than this is drawn smaller.
const MAX_SIDE: f32 = 4096.0;

fn fonts() -> Arc<usvg::fontdb::Database> {
    static FONTS: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    FONTS
        .get_or_init(|| {
            let mut db = usvg::fontdb::Database::new();
            if cfg!(target_os = "android") {
                db.load_fonts_dir("/system/fonts");
                db.set_sans_serif_family("Roboto");
                db.set_serif_family("Noto Serif");
                db.set_monospace_family("Droid Sans Mono");
            } else {
                db.load_system_fonts();
            }
            Arc::new(db)
        })
        .clone()
}

/// The palette from the app: a JSON object with the `notecraft_diagram::Palette` fields as
/// CSS colours; any it leaves out keep the light page's.
pub fn palette(json: &str) -> Palette {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let pick = |key: &str, default: String| v.get(key).and_then(|c| c.as_str()).filter(|c| c.len() <= 32).map(str::to_string).unwrap_or(default);
    let d = Palette::default();
    Palette {
        background: pick("background", d.background),
        fill: pick("fill", d.fill),
        border: pick("border", d.border),
        text: pick("text", d.text),
        line: pick("line", d.line),
        label_background: pick("label_background", d.label_background),
        cluster_fill: pick("cluster_fill", d.cluster_fill),
        cluster_border: pick("cluster_border", d.cluster_border),
    }
}

/// `source` drawn at `scale` pixels a point, as PNG bytes, or why it can't be.
pub fn png(source: &str, palette: &Palette, scale: f32) -> Result<Vec<u8>, String> {
    svg_png(&notecraft_diagram::draw(source, palette)?, scale)
}

/// The largest SVG file read for a drawing's picture.
const MAX_SVG_BYTES: u64 = 16 * 1024 * 1024;

/// The SVG file at `path` (a drawing's picture, made on the desktop) drawn at `scale` pixels a
/// point, as PNG bytes, or why it can't be.
pub fn file_png(path: &std::path::Path, scale: f32) -> Result<Vec<u8>, String> {
    let size = std::fs::metadata(path).map_err(|e| format!("the picture could not be read: {e}"))?.len();
    if size > MAX_SVG_BYTES {
        return Err("the picture is too large to draw".into());
    }
    let svg = std::fs::read_to_string(path).map_err(|e| format!("the picture could not be read: {e}"))?;
    svg_png(&svg, scale)
}

/// An SVG document drawn at `scale` pixels a point, as PNG bytes, or why it can't be.
pub fn svg_png(svg: &str, scale: f32) -> Result<Vec<u8>, String> {
    // Pictures carried inside the SVG are drawn; one it only names (a file anywhere on the phone,
    // from a synced or imported notebook) is never read. Nested SVG pictures get the same options.
    let images = usvg::ImageHrefResolver { resolve_data: usvg::ImageHrefResolver::default_data_resolver(), resolve_string: Box::new(|_, _| None) };
    let options = usvg::Options { fontdb: fonts(), image_href_resolver: images, ..usvg::Options::default() };
    let tree = usvg::Tree::from_str(svg, &options).map_err(|e| format!("the drawing could not be read: {e}"))?;
    let size = tree.size();
    let wanted = if scale.is_finite() && scale > 0.0 { scale.min(8.0) } else { 1.0 };
    // A large diagram is drawn smaller rather than not at all.
    let scale = wanted.min(MAX_SIDE / size.width().max(1.0)).min(MAX_SIDE / size.height().max(1.0));
    let w = (size.width() * scale).ceil().max(1.0) as u32;
    let h = (size.height() * scale).ceil().max(1.0) as u32;
    let mut pixmap = tiny_skia::Pixmap::new(w, h).ok_or("the drawing has no room")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|e| format!("the drawing could not be stored: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flowchart_comes_out_as_a_png() {
        let bytes = png("graph TD; A-->B;", &Palette::default(), 2.0).expect("drawn");
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn nonsense_and_empty_say_why_and_nothing_breaks() {
        assert!(png("", &Palette::default(), 2.0).is_err());
        let _ = png("graph TD; A-->", &Palette::default(), f32::NAN);
        let _ = png("not a diagram at all", &Palette::default(), 1.0);
    }

    /// A drawing's picture, as the desktop keeps it beside the page, is drawn from its file; a
    /// missing or broken one says why.
    #[test]
    fn a_drawings_picture_is_drawn_from_its_file() {
        let dir = std::env::temp_dir().join(format!("notecraft-bridge-drawing-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let file = dir.join("sketch.svg");
        std::fs::write(&file, r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><path d="M2 2L38 18" stroke="black"/></svg>"#)
            .expect("write");
        let bytes = file_png(&file, 2.0).expect("drawn");
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        assert!(file_png(&dir.join("missing.svg"), 2.0).is_err());
        std::fs::write(&file, "not svg").expect("write");
        assert!(file_png(&file, 2.0).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An SVG from a notebook that names a file elsewhere (an image path) never gets it read.
    #[test]
    fn a_picture_the_svg_only_names_is_not_read() {
        let t = notecraft_store::testing::TempDir::new("bridge-svg-image");
        // An SVG file: raster pictures are not decoded in this build, SVG ones would be.
        let red = t.path().join("red.svg");
        let square = r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="4" height="4" fill="red"/></svg>"#;
        std::fs::write(&red, square).expect("write");
        let href = red.to_string_lossy().replace('\\', "/");
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><image href="{href}" width="4" height="4"/></svg>"#);
        // With the renderer's own defaults the named file would be drawn.
        let loose = usvg::Tree::from_str(&svg, &usvg::Options::default()).expect("svg");
        let mut seen = tiny_skia::Pixmap::new(4, 4).expect("pixmap");
        resvg::render(&loose, tiny_skia::Transform::identity(), &mut seen.as_mut());
        assert!(seen.pixels().iter().any(|p| p.alpha() > 0), "the test's file is a picture the defaults draw");
        let drawn = tiny_skia::Pixmap::decode_png(&svg_png(&svg, 1.0).expect("drawn")).expect("png");
        assert!(drawn.pixels().iter().all(|p| p.alpha() == 0), "nothing is drawn from the named file");
    }

    #[test]
    fn a_palette_takes_what_it_is_given_and_keeps_the_rest() {
        let p = palette(r##"{"background":"#101010","text":"#eeeeee"}"##);
        assert_eq!(p.background, "#101010");
        assert_eq!(p.text, "#eeeeee");
        assert_eq!(p.fill, Palette::default().fill);
        assert_eq!(palette("not json"), Palette::default());
    }
}
