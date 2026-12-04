//! Ink drawn by the graphics card (`src/inkgpu.rs`) must look the same as ink drawn through the
//! painter: the same triangles, the same colours, in the same places.

use egui::{Color32, vec2};
use egui_kittest::Harness;
use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};
use egui_wgpu::{RenderState, Renderer, RendererOptions};
use notecraft_ink::{Dab, Rgb, Stroke, Tool};
use notecraft_ui_egui::inkpad::{Pad, Pen, show};

const SIZE: f32 = 400.0;

fn shared() -> &'static RenderState {
    static STATE: std::sync::OnceLock<RenderState> = std::sync::OnceLock::new();
    STATE.get_or_init(|| create_render_state(default_wgpu_setup(), RendererOptions::PREDICTABLE))
}

/// Strokes enough for several runs of the graphics card's, curved, of every width and nib,
/// some of them dots, some going off the page.
fn page(dir: &std::path::Path) -> Pad {
    let mut pad = Pad::of_page(dir);
    for n in 0..300u32 {
        let tool = [Tool::Pen, Tool::Highlighter, Tool::Pencil, Tool::BrushPen][(n % 4) as usize];
        let mut stroke = Stroke::new(tool, Rgb((n * 37 % 255) as u8, (n * 91 % 255) as u8, 40), 1.0 + (n % 9) as f32 * 1.5);
        let (x, y) = ((n * 53 % 380) as f32, (n * 29 % 700) as f32 - 100.0);
        for k in 0..(n % 7) {
            let t = k as f32;
            stroke.dabs.push(Dab::new(x + t * 9.0, y + (t * 0.9).sin() * 14.0, 0.2 + (t * 0.13) % 0.8));
        }
        if stroke.dabs.is_empty() {
            stroke.dabs.push(Dab::new(x, y, 1.0));
        }
        pad.drawing.add(stroke);
    }
    pad
}

fn picture(on_card: bool, scrolled: f32, zoom: f32) -> image::RgbaImage {
    // The page's own folder, which the pad would save into; gone when the picture is taken.
    let dir = tempfile::tempdir().expect("a temporary folder");
    let base = shared();
    let state = RenderState {
        renderer: std::sync::Arc::new(egui::mutex::RwLock::new(Renderer::new(&base.device, base.target_format, RendererOptions::PREDICTABLE))),
        ..base.clone()
    };
    let installed = state.clone();
    let tokens = notecraft_ui_egui::theme::Tokens::for_theme(notecraft_ui_egui::theme::Theme {
        mode: notecraft_ui_egui::theme::Mode::Light,
        accent: notecraft_ui_egui::theme::Accent::Default,
    });
    let mut h = Harness::builder().with_size(vec2(SIZE, SIZE)).renderer(WgpuTestRenderer::from_render_state(state)).build_ui_state(
        move |ui, pad: &mut Pad| {
            let screen = ui.max_rect();
            ui.set_clip_rect(screen);
            ui.painter().rect_filled(screen, 0.0, Color32::WHITE);
            let body = egui::Rect::from_min_size(egui::pos2(0.0, -scrolled), vec2(SIZE, 5000.0));
            let pen = Pen { pointer: notecraft_ui_egui::ribbon::Pointer::Write, ..Pen::default() };
            show(ui, body, body, body.min, pad, pen, 1.0, &tokens, zoom, false);
        },
        page(dir.path()),
    );
    if on_card {
        notecraft_ui_egui::inkgpu::install(&installed, &h.ctx);
    }
    h.run();
    static READBACK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _turn = READBACK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    h.render().expect("an offscreen renderer")
}

#[test]
fn ink_on_the_graphics_card_looks_as_it_does_through_the_painter() {
    for (scrolled, zoom) in [(0.0, 1.0), (150.0, 1.0), (0.0, 0.5), (60.0, 1.75)] {
        let painted = picture(false, scrolled, zoom);
        let carded = picture(true, scrolled, zoom);
        if let Some(dir) = std::env::var_os("NOTECRAFT_UI_VISUAL_DIR") {
            let _ = painted.save(std::path::Path::new(&dir).join(format!("ink-painter-{scrolled}-{zoom}.png")));
            let _ = carded.save(std::path::Path::new(&dir).join(format!("ink-card-{scrolled}-{zoom}.png")));
        }
        let inked = painted.pixels().filter(|p| p.0 != [255, 255, 255, 255]).count();
        assert!(inked > 2000, "there is ink to compare: {inked} pixels");
        // Allowed: the soft edge of a dot. egui draws a small dot from a disc it keeps in its
        // font texture, and the graphics card's ink, which has no texture, draws it as a polygon
        // with the same soft edge; they differ by a little on that edge's pixels and nowhere else.
        let off = painted.pixels().zip(carded.pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(x, y)| x.abs_diff(y) > 2)).count();
        assert!(off * 30 < inked, "scrolled {scrolled}, zoom {zoom}: {off} of {inked} inked pixels differ");
        let far = painted.pixels().zip(carded.pixels()).filter(|(a, b)| a.0.iter().zip(b.0).any(|(x, y)| x.abs_diff(y) > 96)).count();
        assert!(far * 300 < inked, "scrolled {scrolled}, zoom {zoom}: {far} pixels differ by much");
    }
}
