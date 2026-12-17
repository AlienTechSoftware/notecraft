//! The picture formats the page draws, beyond what egui_extras reads by itself.
//!
//! egui_extras draws pictures through the `image` crate. JPEG XL (issue #29) is not one of the
//! formats `image` builds in, so its decoder, `jxl-oxide`, is registered with `image` as a
//! decoding hook for `.jxl` and for JPEG XL's two signatures. Once it is, a `.jxl` in a page's
//! `assets` folder is drawn like a PNG: the file loader's extension check, the page's own byte
//! loader and `image`'s format guessing all find it.

/// Registers the picture decoders `image` does not have, once for the whole process: the hooks
/// are global.
pub fn register_formats() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let _ = jxl_oxide::integration::register_image_decoding_hook();
    });
}

/// egui_extras' picture loaders, with every format above registered first. Each decoder is
/// wrapped in [`Capped`], so no picture reaches the graphics card bigger than it can hold.
pub fn install(ctx: &egui::Context) {
    register_formats();
    if ctx.is_loader_installed(Capped::<egui_extras::loaders::image_loader::ImageCrateLoader>::ID) {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if !ctx.is_loader_installed(egui_extras::loaders::file_loader::FileLoader::ID) {
        ctx.add_bytes_loader(Arc::new(egui_extras::loaders::file_loader::FileLoader::default()));
    }
    ctx.add_image_loader(Arc::new(Capped::new(egui_extras::loaders::image_loader::ImageCrateLoader::default())));
    ctx.add_image_loader(Arc::new(Capped::new(egui_extras::loaders::svg_loader::SvgLoader::default())));
}

use egui::load::{ImageLoadResult, ImageLoader, ImagePoll, SizeHint};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A picture decoder whose pictures are scaled down to the largest texture the graphics card
/// takes (issue #863). egui checks that size only in debug builds; in a release build a scan or
/// a long web clipping wider or taller than the card's limit (often 8192 pixels) was handed to
/// the card as it was, the card refused it, and NoteCraft closed. The page it was on was the page
/// it reopened next time, so it closed again on every start. The picture keeps its size on the
/// page; it is only drawn from fewer pixels.
pub struct Capped<L> {
    inner: L,
    smaller: Mutex<FittedImages>,
}

#[derive(Default)]
struct FittedImages {
    pass_index: u64,
    images: HashMap<(String, usize, Option<SizeHint>), FittedImage>,
}

struct FittedImage {
    image: Arc<egui::ColorImage>,
    last_used: u64,
}

impl<L> Capped<L> {
    pub const ID: &'static str = concat!(module_path!(), "::Capped");

    pub fn new(inner: L) -> Self {
        Capped { inner, smaller: Mutex::new(FittedImages::default()) }
    }
}

impl<L: ImageLoader> ImageLoader for Capped<L> {
    fn id(&self) -> &str {
        // One wrapper a decoder; egui tells loaders apart by these.
        if self.inner.id().contains("Svg") { concat!(module_path!(), "::Capped::Svg") } else { Self::ID }
    }

    fn load(&self, ctx: &egui::Context, uri: &str, size_hint: SizeHint) -> ImageLoadResult {
        let poll = self.inner.load(ctx, uri, size_hint)?;
        let ImagePoll::Ready { image } = poll else { return Ok(poll) };
        let side = ctx.input(|i| i.max_texture_side).max(1);
        if image.size[0] <= side && image.size[1] <= side {
            return Ok(ImagePoll::Ready { image });
        }
        // The raster decoder ignores the hint, so avoid storing the same bitmap at every zoom.
        let hint = self.inner.id().contains("Svg").then_some(size_hint);
        let key = (uri.to_owned(), side, hint);
        let Ok(mut smaller) = self.smaller.lock() else { return Ok(ImagePoll::Ready { image: Arc::new(fit(&image, side)) }) };
        let pass_index = smaller.pass_index;
        let entry = smaller.images.entry(key).or_insert_with(|| FittedImage { image: Arc::new(fit(&image, side)), last_used: pass_index });
        entry.last_used = pass_index;
        Ok(ImagePoll::Ready { image: entry.image.clone() })
    }

    fn forget(&self, uri: &str) {
        if let Ok(mut smaller) = self.smaller.lock() {
            smaller.images.retain(|(cached_uri, _, _), _| cached_uri != uri);
        }
        self.inner.forget(uri);
    }

    fn forget_all(&self) {
        if let Ok(mut smaller) = self.smaller.lock() {
            smaller.images.clear();
        }
        self.inner.forget_all();
    }

    fn end_pass(&self, pass_index: u64) {
        self.inner.end_pass(pass_index);
        if let Ok(mut smaller) = self.smaller.lock() {
            smaller.pass_index = pass_index;
            // Like the SVG decoder, drop inactive zoom variants. Keep the single fitted bitmap
            // per raster request, since changing a raster's display size does not re-decode it.
            smaller.images.retain(|(_, _, hint), entry| hint.is_none() || pass_index <= entry.last_used.saturating_add(1));
        }
    }

    fn byte_size(&self) -> usize {
        let own = self.smaller.lock().map_or(0, |smaller| smaller.images.values().map(|entry| entry.image.pixels.len() * 4).sum());
        self.inner.byte_size() + own
    }

    fn has_pending(&self) -> bool {
        self.inner.has_pending()
    }
}

/// `image` scaled down, keeping its shape, so neither side is over `side` pixels. Its size on the
/// page (`source_size`) stays what it was.
pub fn fit(image: &egui::ColorImage, side: usize) -> egui::ColorImage {
    let [w, h] = image.size;
    let scale = side as f64 / w.max(h).max(1) as f64;
    let (nw, nh) = (((w as f64 * scale).floor() as u32).clamp(1, side as u32), ((h as f64 * scale).floor() as u32).clamp(1, side as u32));
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
    let resized = image::RgbaImage::from_raw(w as u32, h as u32, bytes)
        .map(|full| image::imageops::resize(&full, nw, nh, image::imageops::FilterType::Triangle));
    let mut out = match resized {
        Some(small) => egui::ColorImage::from_rgba_premultiplied([nw as usize, nh as usize], small.as_raw()),
        None => egui::ColorImage::filled([nw as usize, nh as usize], egui::Color32::TRANSPARENT),
    };
    out.source_size = image.source_size;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 24 by 16, left half red, right half blue, lossless.
    const TWO_COLOURS: &[u8] = include_bytes!(concat!(env!("NOTECRAFT_ASSETS"), "/shared/fixtures/ui-egui/two-colours.jxl"));

    #[test]
    fn a_jpeg_xl_picture_decodes_by_its_signature() {
        register_formats();
        let picture = image::ImageReader::new(std::io::Cursor::new(TWO_COLOURS))
            .with_guessed_format()
            .expect("read")
            .decode()
            .expect("JPEG XL decodes once the hook is registered")
            .to_rgba8();
        assert_eq!(picture.dimensions(), (24, 16));
        assert_eq!(picture.get_pixel(2, 8).0, [255, 0, 0, 255], "the left half is red");
        assert_eq!(picture.get_pixel(21, 8).0, [0, 0, 255, 255], "the right half is blue");
    }

    #[test]
    fn junk_with_a_jpeg_xl_name_is_an_error_not_a_panic() {
        register_formats();
        let junk = [0xFF_u8, 0x0A, 1, 2, 3];
        let read = image::ImageReader::new(std::io::Cursor::new(&junk[..])).with_guessed_format().expect("read");
        assert!(read.decode().is_err());
    }

    #[test]
    fn one_svg_can_be_fitted_at_two_aspect_ratios() {
        struct Vector;
        impl ImageLoader for Vector {
            fn id(&self) -> &str {
                "TestSvg"
            }
            fn load(&self, _ctx: &egui::Context, _uri: &str, size_hint: SizeHint) -> ImageLoadResult {
                let size = match size_hint {
                    SizeHint::Width(_) => [2048, 4],
                    _ => [4, 2048],
                };
                Ok(ImagePoll::Ready { image: Arc::new(egui::ColorImage::filled(size, egui::Color32::WHITE)) })
            }
            fn forget(&self, _uri: &str) {}
            fn forget_all(&self) {}
            fn byte_size(&self) -> usize {
                0
            }
        }
        let ctx = egui::Context::default();
        ctx.begin_pass(egui::RawInput { max_texture_side: Some(1024), ..Default::default() });
        let loader = Capped::new(Vector);
        let uri = "test.svg";
        let ImagePoll::Ready { image: wide } = loader.load(&ctx, uri, SizeHint::Width(2048)).expect("image") else { panic!("ready") };
        let ImagePoll::Ready { image: tall } = loader.load(&ctx, uri, SizeHint::Height(2048)).expect("image") else { panic!("ready") };
        assert_eq!(wide.size, [1024, 2]);
        assert_eq!(tall.size, [2, 1024]);
        loader.end_pass(1);
        let _ = loader.load(&ctx, uri, SizeHint::Width(2048)).expect("still in use");
        loader.end_pass(2);
        let cache = loader.smaller.lock().expect("cache");
        assert_eq!(cache.images.len(), 1);
        assert!(cache.images.contains_key(&(uri.to_owned(), 1024, Some(SizeHint::Width(2048)))));
        drop(cache);
        loader.forget(uri);
        assert!(loader.smaller.lock().expect("cache").images.is_empty());
        ctx.end_pass().textures_delta.clear();
    }

    /// Issue #863: a picture over the graphics card's largest texture comes back small enough
    /// to upload, its shape and its size on the page unchanged; one that fits is left alone.
    #[test]
    fn a_picture_too_big_for_the_graphics_card_is_scaled_down_to_fit() {
        use notecraft_store::testing::TempDir;
        let t = TempDir::new("pictures-too-big");
        let page = t.path().join("page");
        std::fs::create_dir_all(page.join("assets")).expect("assets");
        let tall = image::RgbaImage::from_pixel(300, 12_000, image::Rgba([10, 200, 30, 255]));
        tall.save(page.join("assets").join("long-clipping.png")).expect("png");
        image::RgbaImage::from_pixel(40, 20, image::Rgba([0, 0, 0, 255])).save(page.join("assets").join("small.png")).expect("png");
        let ctx = egui::Context::default();
        install(&ctx);
        install(&ctx);
        let side = ctx.input(|i| i.max_texture_side);
        assert!(side < 12_000, "the test picture is over the limit: {side}");
        let load = |name: &str| {
            let uri = crate::preview::image_uri(&page, &format!("assets/{name}")).expect("uri");
            for _ in 0..500 {
                match ctx.try_load_image(&uri, egui::SizeHint::default()) {
                    Ok(ImagePoll::Ready { image }) => return image,
                    Ok(ImagePoll::Pending { .. }) => std::thread::sleep(std::time::Duration::from_millis(20)),
                    Err(e) => panic!("{uri}: {e}"),
                }
            }
            panic!("{name} never loaded");
        };
        let big = load("long-clipping.png");
        assert_eq!(big.size[1], side, "the long side is the card's limit");
        assert_eq!(big.size[0], 300 * side / 12_000, "the shape is kept");
        assert_eq!(big.source_size, egui::vec2(300.0, 12_000.0), "its size on the page is unchanged");
        assert_eq!(big.pixels[big.pixels.len() / 2], egui::Color32::from_rgb(10, 200, 30), "the pixels are the picture's");
        let small = load("small.png");
        assert_eq!(small.size, [40, 20], "a picture that fits is left as it is");
    }

    /// The same path a picture in a page's `assets` folder takes when it is drawn.
    #[test]
    fn a_jpeg_xl_attachment_loads_through_the_file_loader() {
        use notecraft_store::testing::TempDir;
        let t = TempDir::new("pictures-jxl");
        let page = t.path().join("page");
        std::fs::create_dir_all(page.join("assets")).expect("assets");
        std::fs::write(page.join("assets").join("two-colours.jxl"), TWO_COLOURS).expect("jxl");
        let uri = crate::preview::image_uri(&page, "assets/two-colours.jxl").expect("uri");
        let ctx = egui::Context::default();
        install(&ctx);
        let mut last = String::new();
        for _ in 0..100 {
            match ctx.try_load_image(&uri, egui::SizeHint::default()) {
                Ok(egui::load::ImagePoll::Ready { image }) => {
                    assert_eq!(image.size, [24, 16]);
                    return;
                }
                Ok(egui::load::ImagePoll::Pending { .. }) => last = "pending".into(),
                Err(e) => panic!("{uri}: {e}"),
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("never ready: {last}");
    }
}
