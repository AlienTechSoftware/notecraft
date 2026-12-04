//! Ink drawn by the graphics card, the way OneNote draws it.
//!
//! The painter path in [`crate::inkpad`] hands every visible stroke to egui each frame, which
//! turns it into triangles and sends them to the graphics card again: on a page of thousands of
//! strokes that cost tens of milliseconds a frame. Here the finished strokes are cut into runs
//! of [`RUN`] strokes, each run's triangles are sent to the graphics card once, and a frame only
//! says where the page is now. A run is sent again only when one of its strokes changes, or when
//! the zoom or the page colour does.
//!
//! The window turns this on at start when it draws with wgpu ([`install`]); without it (the web
//! build, tests, screenshots) the painter path is used, and draws the same triangles.

use egui::epaint::{Mesh, TessellationOptions, Tessellator};
use egui_wgpu::wgpu;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use wgpu::util::DeviceExt;

/// Strokes per run. Handwriting goes down the page in the order it was written, so a run lies
/// in one stretch of the page and a run off the screen is skipped whole.
pub(crate) const RUN: usize = 64;

/// How many frames a run or a page may go unpainted before the graphics card lets it go.
const KEEP_FRAMES: u64 = 600;

const SHADER: &str = r"
struct Locals {
    screen_size: vec2<f32>,
    offset: vec2<f32>,
    linear: u32,
};
@group(0) @binding(0) var<uniform> locals: Locals;

// A run built at one zoom and drawn at another is stretched by this much until it is built again.
struct RunLocals {
    scale: f32,
};
@group(1) @binding(0) var<uniform> run: RunLocals;

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(@location(0) pos: vec2<f32>, @location(1) color: u32) -> Out {
    let p = pos * run.scale + locals.offset;
    var out: Out;
    out.position = vec4<f32>(2.0 * p.x / locals.screen_size.x - 1.0, 1.0 - 2.0 * p.y / locals.screen_size.y, 0.0, 1.0);
    out.color = vec4<f32>(f32(color & 255u), f32((color >> 8u) & 255u), f32((color >> 16u) & 255u), f32((color >> 24u) & 255u)) / 255.0;
    return out;
}

// The colours are egui's: premultiplied, in gamma space. A linear framebuffer converts them on
// the way out, as egui's own shader does.
@fragment
fn fs_main(in: Out) -> @location(0) vec4<f32> {
    if locals.linear == 1u {
        let c = in.color.rgb;
        let low = c / vec3<f32>(12.92);
        let high = pow((c + vec3<f32>(0.055)) / vec3<f32>(1.055), vec3<f32>(2.4));
        return vec4<f32>(select(high, low, c < vec3<f32>(0.04045)), in.color.a);
    }
    return in.color;
}
";

/// Bytes of one vertex: position, then colour.
const VERTEX: u64 = 12;
/// Bytes of the uniform block, padded to 16.
const LOCALS: u64 = 32;
/// Bytes of a run's uniform block.
const RUN_LOCALS: u64 = 16;

/// What the graphics card keeps between frames, in egui's callback store.
struct Resources {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    run_layout: wgpu::BindGroupLayout,
    linear: bool,
    /// Counts `prepare` calls, so what is not painted for a while can be let go.
    tick: u64,
    runs: HashMap<u64, Run>,
    /// Where each page is drawn this frame, by page.
    pages: HashMap<u64, Page>,
}

struct Run {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
    locals: wgpu::Buffer,
    group: wgpu::BindGroup,
    /// The page the run belongs to.
    page: u64,
    used: u64,
}

struct Page {
    locals: wgpu::Buffer,
    group: wgpu::BindGroup,
    used: u64,
}

/// Sets the graphics card up for ink, and tells the window it can draw ink this way. Called
/// once, when the window starts.
pub fn install(render_state: &egui_wgpu::RenderState, ctx: &egui::Context) {
    let device = &render_state.device;
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("ink"), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ink_locals"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(LOCALS),
            },
            count: None,
        }],
    });
    let run_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ink_run"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: wgpu::BufferSize::new(RUN_LOCALS),
            },
            count: None,
        }],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ink"),
        bind_group_layouts: &[Some(&layout), Some(&run_layout)],
        immediate_size: 0,
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ink"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: VERTEX,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint32],
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format: render_state.target_format,
                // As egui blends its own shapes: premultiplied colour over what is there.
                blend: Some(wgpu::BlendState {
                    color: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::One,
                        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                        operation: wgpu::BlendOperation::Add,
                    },
                    alpha: wgpu::BlendComponent {
                        src_factor: wgpu::BlendFactor::OneMinusDstAlpha,
                        dst_factor: wgpu::BlendFactor::One,
                        operation: wgpu::BlendOperation::Add,
                    },
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        multiview_mask: None,
        cache: None,
    });
    let resources = Resources {
        pipeline,
        layout,
        run_layout,
        linear: render_state.target_format.is_srgb(),
        tick: 0,
        runs: HashMap::new(),
        pages: HashMap::new(),
    };
    render_state.renderer.write().callback_resources.insert(resources);
    ctx.data_mut(|d| d.insert_temp(on_id(), true));
}

fn on_id() -> egui::Id {
    egui::Id::new("notecraft-ink-on-the-graphics-card")
}

/// Whether ink is drawn by the graphics card in this window.
pub(crate) fn on(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(on_id())).unwrap_or(false)
}

/// A new name for a page or a run, never used before in this run of the program.
pub(crate) fn fresh_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The triangles of some shapes, as one mesh. `pixels_per_point` is the screen's.
pub(crate) fn mesh_of<'a>(shapes: impl Iterator<Item = &'a egui::Shape>, pixels_per_point: f32) -> Mesh {
    let mut tessellator = Tessellator::new(pixels_per_point, TessellationOptions::default(), [1, 1], Vec::new());
    let mut mesh = Mesh::default();
    for shape in shapes {
        tessellator.tessellate_shape(shape.clone(), &mut mesh);
    }
    mesh
}

/// One frame's ink for one page: the runs to draw, each with how far it is stretched, and where
/// the page's top left corner is.
pub(crate) struct Draw {
    pub page: u64,
    pub runs: Vec<(u64, Arc<Mesh>, f32)>,
    pub offset: egui::Vec2,
}

impl egui_wgpu::CallbackTrait for Draw {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        screen: &egui_wgpu::ScreenDescriptor,
        _encoder: &mut wgpu::CommandEncoder,
        resources: &mut egui_wgpu::CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(res) = resources.get_mut::<Resources>() else { return Vec::new() };
        res.tick += 1;
        let tick = res.tick;
        for (id, mesh, scale) in &self.runs {
            let run = res.runs.entry(*id).or_insert_with(|| upload(device, &res.run_layout, mesh, self.page));
            run.used = tick;
            let mut bytes = scale.to_le_bytes().to_vec();
            bytes.resize(RUN_LOCALS as usize, 0);
            queue.write_buffer(&run.locals, 0, &bytes);
        }
        let page = res.pages.entry(self.page).or_insert_with(|| {
            let locals = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("ink_locals"),
                size: LOCALS,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ink_locals"),
                layout: &res.layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: locals.as_entire_binding() }],
            });
            Page { locals, group, used: tick }
        });
        page.used = tick;
        let ppp = screen.pixels_per_point.max(0.01);
        let mut bytes = Vec::with_capacity(LOCALS as usize);
        for v in [screen.size_in_pixels[0] as f32 / ppp, screen.size_in_pixels[1] as f32 / ppp, self.offset.x, self.offset.y] {
            bytes.extend(v.to_le_bytes());
        }
        bytes.extend(u32::from(res.linear).to_le_bytes());
        bytes.resize(LOCALS as usize, 0);
        queue.write_buffer(&page.locals, 0, &bytes);
        // What has not been painted for a while goes.
        // This frame's draw names every run the page still has, so one of its runs not named
        // has been built again or is off the screen: its buffers go now. Kept for frames, a
        // drag that rebuilt a run every frame left hundreds of copies on the graphics card.
        // Another page's runs (a window closed or switched away) go once unused for a while.
        let page_now = self.page;
        res.runs.retain(|_, run| if run.page == page_now { run.used == tick } else { tick - run.used < KEEP_FRAMES });
        res.pages.retain(|_, page| tick - page.used < KEEP_FRAMES);
        Vec::new()
    }

    fn paint(&self, info: egui::PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, resources: &egui_wgpu::CallbackResources) {
        let Some(res) = resources.get::<Resources>() else { return };
        let Some(page) = res.pages.get(&self.page) else { return };
        // egui narrows the viewport to the callback's rectangle; the ink is placed on the whole
        // screen, and egui's scissor still keeps it inside the page.
        let [w, h] = info.screen_size_px;
        pass.set_viewport(0.0, 0.0, w as f32, h as f32, 0.0, 1.0);
        pass.set_pipeline(&res.pipeline);
        pass.set_bind_group(0, &page.group, &[]);
        for (id, _, _) in &self.runs {
            if let Some(run) = res.runs.get(id) {
                pass.set_bind_group(1, &run.group, &[]);
                pass.set_vertex_buffer(0, run.vertices.slice(..));
                pass.set_index_buffer(run.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..run.count, 0, 0..1);
            }
        }
    }
}

fn upload(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, mesh: &Mesh, page: u64) -> Run {
    // Twelve bytes a corner, put down whole: a byte at a time, a zoomed-in page's ink took tens
    // of milliseconds just to be turned into bytes.
    let mut vertices = Vec::with_capacity(mesh.vertices.len() * VERTEX as usize);
    for v in &mesh.vertices {
        let ([x0, x1, x2, x3], [y0, y1, y2, y3], [r, g, b, a]) = (v.pos.x.to_le_bytes(), v.pos.y.to_le_bytes(), v.color.to_array());
        vertices.extend_from_slice(&[x0, x1, x2, x3, y0, y1, y2, y3, r, g, b, a]);
    }
    let mut indices = Vec::with_capacity(mesh.indices.len() * 4);
    for i in &mesh.indices {
        indices.extend_from_slice(&i.to_le_bytes());
    }
    // A buffer may not be empty.
    if vertices.is_empty() {
        vertices.resize(VERTEX as usize, 0);
    }
    if indices.is_empty() {
        indices.resize(4, 0);
    }
    let locals = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ink_run"),
        size: RUN_LOCALS,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    Run {
        vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ink_vertices"),
            contents: &vertices,
            usage: wgpu::BufferUsages::VERTEX,
        }),
        indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ink_indices"),
            contents: &indices,
            usage: wgpu::BufferUsages::INDEX,
        }),
        count: u32::try_from(mesh.indices.len()).unwrap_or(0),
        group: device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ink_run"),
            layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: locals.as_entire_binding() }],
        }),
        locals,
        page,
        used: 0,
    }
}
