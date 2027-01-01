//! A CPU rasterizer for egui meshes, for browsers that can create no GPU context.
//!
//! It draws what the glow and wgpu painters draw: vertex colour times texture, both
//! premultiplied, blended in gamma space. Paint callbacks need a GPU and are skipped.
//!
//! Depends only on `egui` and `ahash`-free std, so it is also tested natively.

use egui::epaint::{ImageData, ImageDelta, Mesh, Primitive, Vertex};
use egui::{ClippedPrimitive, Color32, TextureFilter, TextureId};
use std::collections::HashMap;

/// Sub-pixel steps per pixel.
const ONE: i64 = 256;

struct Texture {
    size: [usize; 2],
    pixels: Vec<Color32>,
    linear: bool,
}

/// The textures and the RGBA framebuffer of one canvas.
#[derive(Default)]
pub struct SoftwareRaster {
    textures: HashMap<TextureId, Texture>,
    size: [usize; 2],
    /// Opaque RGBA rows, top row first: what a canvas `ImageData` holds.
    pixels: Vec<u8>,
}

/// The pixels a primitive may touch: `x0..x1`, `y0..y1`.
#[derive(Clone, Copy)]
struct Clip {
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
}

#[inline]
fn div255(x: u32) -> u32 {
    let t = x + 128;
    (t + (t >> 8)) >> 8
}

/// Premultiplied "source over" onto an opaque pixel.
#[inline]
fn blend(dst: &mut [u8; 4], src: [u8; 4]) {
    if src[3] == 255 {
        *dst = src;
    } else if src != [0; 4] {
        let keep = 255 - u32::from(src[3]);
        for i in 0..3 {
            dst[i] = (u32::from(src[i]) + div255(u32::from(dst[i]) * keep)).min(255) as u8;
        }
    }
}

#[inline]
fn modulate(a: [u8; 4], b: [u8; 4]) -> [u8; 4] {
    std::array::from_fn(|i| div255(u32::from(a[i]) * u32::from(b[i])) as u8)
}

impl Texture {
    #[inline]
    fn texel(&self, x: i64, y: i64) -> [u8; 4] {
        let x = x.clamp(0, self.size[0] as i64 - 1) as usize;
        let y = y.clamp(0, self.size[1] as i64 - 1) as usize;
        self.pixels[y * self.size[0] + x].to_array()
    }

    /// The colour at a normalized position, clamped to the edges.
    #[inline]
    fn sample(&self, u: f32, v: f32) -> [u8; 4] {
        let x = u * self.size[0] as f32;
        let y = v * self.size[1] as f32;
        if !self.linear {
            return self.texel(x.floor() as i64, y.floor() as i64);
        }
        // In 1/256ths of a texel, from the centre of texel 0.
        let x = ((x - 0.5) * 256.0).round() as i64;
        let y = ((y - 0.5) * 256.0).round() as i64;
        let (ix, iy) = (x >> 8, y >> 8);
        let (fx, fy) = ((x & 255) as u32, (y & 255) as u32);
        if fx == 0 && fy == 0 {
            return self.texel(ix, iy);
        }
        let (a, b) = (self.texel(ix, iy), self.texel(ix + 1, iy));
        let (c, d) = (self.texel(ix, iy + 1), self.texel(ix + 1, iy + 1));
        std::array::from_fn(|i| {
            let top = u32::from(a[i]) * (256 - fx) + u32::from(b[i]) * fx;
            let bottom = u32::from(c[i]) * (256 - fx) + u32::from(d[i]) * fx;
            ((top * (256 - fy) + bottom * fy + 0x8000) >> 16) as u8
        })
    }
}

impl SoftwareRaster {
    #[cfg(test)]
    pub fn size(&self) -> [usize; 2] {
        self.size
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// A new or partly changed texture.
    pub fn set_texture(&mut self, id: TextureId, delta: &ImageDelta) {
        let ImageData::Color(image) = &delta.image;
        let linear = delta.options.magnification == TextureFilter::Linear;
        let [w, h] = image.size;
        let Some([x, y]) = delta.pos else {
            let texture = Texture {
                size: image.size,
                pixels: image.pixels.clone(),
                linear,
            };
            self.textures.insert(id, texture);
            return;
        };
        let Some(texture) = self.textures.get_mut(&id) else {
            return;
        };
        if x + w > texture.size[0] || y + h > texture.size[1] {
            return;
        }
        for row in 0..h {
            let to = (y + row) * texture.size[0] + x;
            texture.pixels[to..to + w].copy_from_slice(&image.pixels[row * w..(row + 1) * w]);
        }
    }

    pub fn free_texture(&mut self, id: TextureId) {
        self.textures.remove(&id);
    }

    /// Clears to `clear` (made opaque) and draws the primitives, at `size` pixels.
    pub fn paint(
        &mut self,
        size: [usize; 2],
        clear: [u8; 3],
        primitives: &[ClippedPrimitive],
        pixels_per_point: f32,
    ) {
        self.size = size;
        self.pixels.resize(size[0] * size[1] * 4, 0);
        self.pixels
            .as_chunks_mut::<4>()
            .0
            .fill([clear[0], clear[1], clear[2], 255]);

        for ClippedPrimitive {
            clip_rect,
            primitive,
        } in primitives
        {
            let Primitive::Mesh(mesh) = primitive else {
                continue;
            };
            let edge =
                |v: f32, max: usize| ((v * pixels_per_point).round() as i64).clamp(0, max as i64);
            let clip = Clip {
                x0: edge(clip_rect.min.x, size[0]),
                y0: edge(clip_rect.min.y, size[1]),
                x1: edge(clip_rect.max.x, size[0]),
                y1: edge(clip_rect.max.y, size[1]),
            };
            if clip.x0 < clip.x1 && clip.y0 < clip.y1 {
                self.mesh(mesh, clip, pixels_per_point);
            }
        }
    }

    fn mesh(&mut self, mesh: &Mesh, clip: Clip, pixels_per_point: f32) {
        let Some(texture) = self.textures.get(&mesh.texture_id) else {
            return;
        };
        let width = self.size[0];
        for indices in mesh.indices.as_chunks::<3>().0 {
            let [Some(a), Some(b), Some(c)] = indices.map(|i| mesh.vertices.get(i as usize)) else {
                continue;
            };
            triangle(
                &mut self.pixels,
                width,
                clip,
                texture,
                [a, b, c],
                pixels_per_point,
            );
        }
    }
}

fn triangle(
    pixels: &mut [u8],
    width: usize,
    clip: Clip,
    texture: &Texture,
    mut v: [&Vertex; 3],
    pixels_per_point: f32,
) {
    let snap = |p: &Vertex| {
        let to = |c: f32| (c * pixels_per_point * ONE as f32).round() as i64;
        (to(p.pos.x), to(p.pos.y))
    };
    let mut p = v.map(snap);
    let mut area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[1].1 - p[0].1) * (p[2].0 - p[0].0);
    if area == 0 {
        return;
    }
    if area < 0 {
        p.swap(1, 2);
        v.swap(1, 2);
        area = -area;
    }

    let min_y = p.iter().map(|p| p.1).min().unwrap_or(0);
    let max_y = p.iter().map(|p| p.1).max().unwrap_or(0);
    // Rows whose centre is inside the bounding box.
    let y0 = ((min_y - ONE / 2 + ONE - 1).div_euclid(ONE)).max(clip.y0);
    let y1 = ((max_y - ONE / 2).div_euclid(ONE) + 1).min(clip.y1);

    // Edge i is opposite vertex i, as (dx, dy, from x, from y). The edge function is >= 0 inside.
    let edges: [(i64, i64, i64, i64); 3] = std::array::from_fn(|i| {
        let (from, to) = (p[(i + 1) % 3], p[(i + 2) % 3]);
        (to.0 - from.0, to.1 - from.1, from.0, from.1)
    });
    // The top-left rule, so a pixel centre on a shared edge is drawn once.
    let bias: [i64; 3] = std::array::from_fn(|i| {
        let (dx, dy, _, _) = edges[i];
        if dy < 0 || (dy == 0 && dx > 0) { 0 } else { -1 }
    });

    let colors = v.map(|v| v.color.to_array());
    let same_color = colors[0] == colors[1] && colors[1] == colors[2];
    let same_uv = v[0].uv == v[1].uv && v[1].uv == v[2].uv;
    let flat_texel = same_uv.then(|| texture.sample(v[0].uv.x, v[0].uv.y));
    let flat = flat_texel
        .filter(|_| same_color)
        .map(|t| modulate(t, colors[0]));
    if flat == Some([0; 4]) {
        return;
    }
    let inv_area = 1.0 / area as f32;

    for y in y0..y1 {
        let py = y * ONE + ONE / 2;
        let (mut left, mut right) = (clip.x0, clip.x1);
        let mut at_zero = [0_i64; 3];
        let mut step = [0_i64; 3];
        for i in 0..3 {
            let (dx, dy, fx, fy) = edges[i];
            // e = dx * (py - fy) - dy * (px - fx), with px the centre of column x.
            at_zero[i] = dx * (py - fy) - dy * (ONE / 2 - fx);
            step[i] = -dy * ONE;
            let base = at_zero[i] + bias[i];
            if step[i] > 0 {
                // x >= ceil(-base / step)
                left = left.max((-base + step[i] - 1).div_euclid(step[i]));
            } else if step[i] < 0 {
                // x <= floor(base / -step)
                right = right.min(base.div_euclid(-step[i]) + 1);
            } else if base < 0 {
                right = left;
            }
        }
        if left >= right {
            continue;
        }
        let row = y as usize * width * 4;
        let span = &mut pixels[row + left as usize * 4..row + right as usize * 4];
        let span = span.as_chunks_mut::<4>().0;

        if let Some(src) = flat {
            if src[3] == 255 {
                span.fill(src);
            } else {
                span.iter_mut().for_each(|dst| blend(dst, src));
            }
            continue;
        }

        for (offset, dst) in span.iter_mut().enumerate() {
            let x = left + offset as i64;
            let w1 = (at_zero[1] + step[1] * x) as f32 * inv_area;
            let w2 = (at_zero[2] + step[2] * x) as f32 * inv_area;
            let w0 = 1.0 - w1 - w2;
            let color = if same_color {
                colors[0]
            } else {
                std::array::from_fn(|c| {
                    let value = w0 * f32::from(colors[0][c])
                        + w1 * f32::from(colors[1][c])
                        + w2 * f32::from(colors[2][c]);
                    value.round().clamp(0.0, 255.0) as u8
                })
            };
            let texel = flat_texel.unwrap_or_else(|| {
                texture.sample(
                    w0 * v[0].uv.x + w1 * v[1].uv.x + w2 * v[2].uv.x,
                    w0 * v[0].uv.y + w1 * v[1].uv.y + w2 * v[2].uv.y,
                )
            });
            blend(dst, modulate(texel, color));
        }
    }
}
