//! Tests of the CPU painter's rasterizer (vendor/eframe/src/web/software_raster.rs).

use super::software_raster::SoftwareRaster;
use egui::epaint::{ClippedPrimitive, ImageDelta, Mesh, Primitive};
use egui::{Color32, ColorImage, Rect, TextureId, TextureOptions, pos2};

const ID: TextureId = TextureId::Managed(0);

fn image(size: [usize; 2], pixels: Vec<Color32>) -> ImageDelta {
    ImageDelta::full(ColorImage::new(size, pixels), TextureOptions::LINEAR)
}

fn white() -> SoftwareRaster {
    let mut raster = SoftwareRaster::default();
    raster.set_texture(ID, &image([1, 1], vec![Color32::WHITE]));
    raster
}

fn quad(rect: Rect, uv: Rect, color: Color32, clip: Rect) -> ClippedPrimitive {
    let mut mesh = Mesh::with_texture(ID);
    mesh.add_rect_with_uv(rect, uv, color);
    ClippedPrimitive { clip_rect: clip, primitive: Primitive::Mesh(mesh) }
}

fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
    Rect::from_min_max(pos2(x0, y0), pos2(x1, y1))
}

fn at(raster: &SoftwareRaster, x: usize, y: usize) -> [u8; 4] {
    let i = (y * raster.size()[0] + x) * 4;
    raster.pixels()[i..i + 4].try_into().expect("four bytes")
}

const EVERYWHERE: Rect = Rect::EVERYTHING;

#[test]
fn an_empty_frame_is_the_opaque_clear_colour() {
    let mut raster = white();
    raster.paint([3, 2], [10, 20, 30], &[], 1.0);
    assert_eq!(raster.pixels(), [10, 20, 30, 255].repeat(6));
}

#[test]
fn a_translucent_quad_covers_every_pixel_once_including_the_diagonal() {
    let mut raster = white();
    let half = Color32::from_rgba_premultiplied(128, 128, 128, 128);
    let shape = quad(rect(1.0, 1.0, 17.0, 17.0), rect(0.0, 0.0, 0.0, 0.0), half, EVERYWHERE);
    raster.paint([18, 18], [0, 0, 0], &[shape], 1.0);
    for y in 0..18 {
        for x in 0..18 {
            let inside = (1..17).contains(&x) && (1..17).contains(&y);
            let expected = if inside { 128 } else { 0 };
            assert_eq!(at(&raster, x, y), [expected, expected, expected, 255], "at {x},{y}");
        }
    }
}

#[test]
fn drawing_stops_at_the_clip_rectangle_and_scales_with_the_pixel_ratio() {
    let mut raster = white();
    let shape = quad(rect(0.0, 0.0, 10.0, 10.0), rect(0.0, 0.0, 0.0, 0.0), Color32::RED, rect(0.0, 0.0, 2.0, 3.0));
    raster.paint([20, 20], [0, 0, 0], &[shape], 2.0);
    let red = raster.pixels().as_chunks::<4>().0.iter().filter(|p| p[0] == 255).count();
    assert_eq!(red, 4 * 6);
    assert_eq!(at(&raster, 3, 5), [255, 0, 0, 255]);
    assert_eq!(at(&raster, 4, 5), [0, 0, 0, 255]);
}

#[test]
fn a_texture_drawn_one_to_one_keeps_its_texels_and_takes_a_partial_update() {
    let (r, g, b, w) = (Color32::RED, Color32::GREEN, Color32::BLUE, Color32::WHITE);
    let mut raster = SoftwareRaster::default();
    raster.set_texture(ID, &image([2, 2], vec![r, g, b, w]));
    let shape = || quad(rect(0.0, 0.0, 2.0, 2.0), rect(0.0, 0.0, 1.0, 1.0), Color32::WHITE, EVERYWHERE);
    raster.paint([2, 2], [0, 0, 0], &[shape()], 1.0);
    assert_eq!([at(&raster, 0, 0), at(&raster, 1, 0), at(&raster, 0, 1), at(&raster, 1, 1)], [r, g, b, w].map(|c| c.to_array()));

    let patch = ImageDelta::partial([1, 1], ColorImage::new([1, 1], vec![r]), TextureOptions::LINEAR);
    raster.set_texture(ID, &patch);
    raster.paint([2, 2], [0, 0, 0], &[shape()], 1.0);
    assert_eq!(at(&raster, 1, 1), r.to_array());
    assert_eq!(at(&raster, 0, 0), r.to_array());
}

#[test]
fn triangles_reaching_off_the_canvas_and_degenerate_ones_are_safe() {
    let mut raster = white();
    let huge = quad(rect(-1e6, -1e6, 1e6, 1e6), rect(0.0, 0.0, 0.0, 0.0), Color32::GREEN, EVERYWHERE);
    let flat = quad(rect(1.0, 1.0, 1.0, 5.0), rect(0.0, 0.0, 0.0, 0.0), Color32::RED, EVERYWHERE);
    raster.paint([4, 4], [0, 0, 0], &[huge, flat], 1.0);
    assert!(raster.pixels().as_chunks::<4>().0.iter().all(|p| *p == [0, 255, 0, 255]));
}

#[test]
fn a_freed_texture_draws_nothing() {
    let mut raster = white();
    raster.free_texture(ID);
    let shape = quad(rect(0.0, 0.0, 2.0, 2.0), rect(0.0, 0.0, 0.0, 0.0), Color32::RED, EVERYWHERE);
    raster.paint([2, 2], [0, 0, 0], &[shape], 1.0);
    assert_eq!(raster.pixels(), [0, 0, 0, 255].repeat(4));
}
