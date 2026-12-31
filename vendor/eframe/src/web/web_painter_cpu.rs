//! Draws egui with the CPU onto a 2D canvas, for browsers with neither WebGPU nor WebGL.

use egui::ScreenshotCallback;
use std::sync::Arc;
use wasm_bindgen::{Clamped, JsCast as _, JsValue};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, ImageData};

use super::software_raster::SoftwareRaster;
use super::web_painter::WebPainter;

/// Large enough for the font atlas and ordinary pictures, without unbounded memory.
const MAX_TEXTURE_SIDE: usize = 8192;

pub(crate) struct WebPainterCpu {
    canvas: HtmlCanvasElement,
    context: CanvasRenderingContext2d,
    raster: SoftwareRaster,
}

impl WebPainterCpu {
    pub fn new(canvas: HtmlCanvasElement) -> Result<Self, String> {
        let context = canvas
            .get_context("2d")
            .map_err(|err| format!("Could not get a 2D canvas context: {err:?}"))?
            .ok_or("This canvas has no 2D context")?
            .dyn_into::<CanvasRenderingContext2d>()
            .map_err(|_| "The 2D canvas context has an unexpected type")?;
        Ok(Self {
            canvas,
            context,
            raster: SoftwareRaster::default(),
        })
    }
}

impl WebPainter for WebPainterCpu {
    fn canvas(&self) -> &HtmlCanvasElement {
        &self.canvas
    }

    fn max_texture_side(&self) -> usize {
        MAX_TEXTURE_SIDE
    }

    fn paint_and_update_textures(
        &mut self,
        clear_color: [f32; 4],
        clipped_primitives: &[egui::ClippedPrimitive],
        pixels_per_point: f32,
        textures_delta: &mut egui::TexturesDelta,
        capture: Vec<ScreenshotCallback>,
    ) -> Result<(), JsValue> {
        #[expect(clippy::iter_over_hash_type)] // Order doesn't matter here
        for (id, image_deltas) in textures_delta.set.drain() {
            for image_delta in image_deltas {
                self.raster.set_texture(id, &image_delta);
            }
        }

        let size = [self.canvas.width() as usize, self.canvas.height() as usize];
        if size[0] > 0 && size[1] > 0 {
            let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            let clear = [
                channel(clear_color[0]),
                channel(clear_color[1]),
                channel(clear_color[2]),
            ];
            self.raster
                .paint(size, clear, clipped_primitives, pixels_per_point);
            let image = ImageData::new_with_u8_clamped_array_and_sh(
                Clamped(self.raster.pixels()),
                size[0] as u32,
                size[1] as u32,
            )?;
            self.context.put_image_data(&image, 0.0, 0.0)?;

            if !capture.is_empty() {
                let shot = Arc::new(egui::ColorImage::from_rgba_premultiplied(
                    size,
                    self.raster.pixels(),
                ));
                for callback in capture {
                    callback.complete(Arc::clone(&shot));
                }
            }
        }

        #[expect(clippy::iter_over_hash_type)] // Order doesn't matter here
        for id in textures_delta.free.drain() {
            self.raster.free_texture(id);
        }

        Ok(())
    }

    fn destroy(&mut self) {
        self.raster = SoftwareRaster::default();
    }
}
