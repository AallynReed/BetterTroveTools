//! The graphics card view: an iced `shader` primitive. `prepare` renders the scene into an
//! own 4x multisampled target with a depth buffer, only when the frame key changes; `draw`
//! puts the resolved picture over the backdrop inside iced's own pass.

use std::collections::HashMap;
use std::sync::Arc;

use iced::mouse;
use iced::wgpu;
use iced::widget::shader::{self, Viewport};
use iced::Rectangle;

use super::camera::perspective;
use super::scene::{part_matrices, Scene};

const SAMPLES: u32 = 4;
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const PART_STRIDE: u64 = 256;
/// The offscreen picture is at most this many pixels (36 bytes each with 4x samples and
/// depth, so about 108 MB); a bigger stage is drawn smaller and stretched.
const MAX_PIXELS: u64 = 3 << 20;

pub struct Program {
    pub scene: Arc<Scene>,
}

impl<M> shader::Program<M> for Program {
    type State = ();
    type Primitive = Frame;

    fn draw(&self, _state: &(), _cursor: mouse::Cursor, _bounds: Rectangle) -> Frame {
        Frame { scene: self.scene.clone() }
    }
}

#[derive(Debug)]
pub struct Frame {
    scene: Arc<Scene>,
}

struct GpuMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    opaque: u32,
    glass: u32,
    total: u32,
}

struct Target {
    size: (u32, u32),
    msaa: wgpu::TextureView,
    depth: wgpu::TextureView,
    resolved: wgpu::Texture,
    resolved_view: wgpu::TextureView,
    blit_group: wgpu::BindGroup,
}

pub struct Pipeline {
    opaque: wgpu::RenderPipeline,
    glass_depth: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
    ghost: wgpu::RenderPipeline,
    lines_over: wgpu::RenderPipeline,
    lines_depth: wgpu::RenderPipeline,
    blit: wgpu::RenderPipeline,
    globals_layout: wgpu::BindGroupLayout,
    blit_layout: wgpu::BindGroupLayout,
    globals: wgpu::Buffer,
    globals_group: wgpu::BindGroup,
    part_layout: wgpu::BindGroupLayout,
    parts: wgpu::Buffer,
    parts_cap: u64,
    parts_group: wgpu::BindGroup,
    blit_uniform: wgpu::Buffer,
    sampler: wgpu::Sampler,
    brdf_view: wgpu::TextureView,
    brdf_of: usize,
    line_buf: Option<(wgpu::Buffer, u64)>,
    meshes: HashMap<u64, GpuMesh>,
    target: Option<Target>,
    drawn: Option<(u64, (u32, u32))>,
    linear_out: bool,
    readback: Option<String>,
    used: bool,
}

fn f32s(out: &mut Vec<u8>, v: &[f32]) {
    for f in v {
        out.extend_from_slice(&f.to_le_bytes());
    }
}

fn texture(device: &wgpu::Device, label: &str, size: (u32, u32), format: wgpu::TextureFormat, samples: u32, usage: wgpu::TextureUsages) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: samples,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn uniform_entry(binding: u32, dynamic: bool, vis: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility: vis, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: dynamic, min_binding_size: None }, count: None }
}

fn brdf_texture(device: &wgpu::Device, queue: &wgpu::Queue, w: u32, h: u32, rgba: &[u8]) -> wgpu::TextureView {
    let tex = texture(device, "btt.blueprint.brdf", (w, h), COLOR, 1, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        rgba,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: Some(h) },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

impl Pipeline {
    fn globals_group(&self, device: &wgpu::Device) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("btt.blueprint.globals"),
            layout: &self.globals_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.brdf_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        })
    }

    fn parts_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, buf: &wgpu::Buffer) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("btt.blueprint.parts"),
            layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: buf, offset: 0, size: wgpu::BufferSize::new(128) }) }],
        })
    }

    fn ensure_target(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        if self.target.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let att = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let msaa = texture(device, "btt.blueprint.msaa", size, COLOR, SAMPLES, att).create_view(&Default::default());
        let depth = texture(device, "btt.blueprint.depth", size, DEPTH, SAMPLES, att).create_view(&Default::default());
        let resolved = texture(device, "btt.blueprint.resolved", size, COLOR, 1, att | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC);
        let resolved_view = resolved.create_view(&Default::default());
        let blit_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("btt.blueprint.blit"),
            layout: &self.blit_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&resolved_view) }, wgpu::BindGroupEntry { binding: 1, resource: self.blit_uniform.as_entire_binding() }],
        });
        self.target = Some(Target { size, msaa, depth, resolved, resolved_view, blit_group });
        self.drawn = None;
    }
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Pipeline {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("btt.blueprint.voxel"), source: wgpu::ShaderSource::Wgsl(include_str!("voxel.wgsl").into()) });
        let blit_module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("btt.blueprint.blit"), source: wgpu::ShaderSource::Wgsl(include_str!("blit.wgsl").into()) });
        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("btt.blueprint.globals"),
            entries: &[
                uniform_entry(0, false, both),
                wgpu::BindGroupLayoutEntry { binding: 1, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
                wgpu::BindGroupLayoutEntry { binding: 2, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let part_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("btt.blueprint.part"), entries: &[uniform_entry(0, true, wgpu::ShaderStages::VERTEX)] });
        let blit_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("btt.blueprint.blit"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
                uniform_entry(1, false, wgpu::ShaderStages::FRAGMENT),
            ],
        });
        let voxel_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("btt.blueprint.voxel"), bind_group_layouts: &[&globals_layout, &part_layout], push_constant_ranges: &[] });
        let line_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("btt.blueprint.lines"), bind_group_layouts: &[&globals_layout], push_constant_ranges: &[] });
        let blit_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("btt.blueprint.blit"), bind_group_layouts: &[&blit_layout], push_constant_ranges: &[] });

        let voxel_attrs = [
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Unorm8x4, offset: 12, shader_location: 1 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Uint8x4, offset: 16, shader_location: 2 },
        ];
        let line_attrs = [wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 }, wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 12, shader_location: 1 }];
        let alpha_blend = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
        };
        let make = |label: &str, layout: &wgpu::PipelineLayout, vs: &str, fs: &str, attrs: &[wgpu::VertexAttribute], stride: u64, topology: wgpu::PrimitiveTopology, blend: Option<wgpu::BlendState>, write: bool, compare: wgpu::CompareFunction, colours: wgpu::ColorWrites| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[wgpu::VertexBufferLayout { array_stride: stride, step_mode: wgpu::VertexStepMode::Vertex, attributes: attrs }] },
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format: COLOR, blend, write_mask: colours })] }),
                primitive: wgpu::PrimitiveState { topology, cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState { format: DEPTH, depth_write_enabled: write, depth_compare: compare, stencil: Default::default(), bias: Default::default() }),
                multisample: wgpu::MultisampleState { count: SAMPLES, mask: !0, alpha_to_coverage_enabled: false },
                multiview: None,
                cache: None,
            })
        };
        let tri = wgpu::PrimitiveTopology::TriangleList;
        let lines = wgpu::PrimitiveTopology::LineList;
        let less = wgpu::CompareFunction::LessEqual;
        let all = wgpu::ColorWrites::ALL;
        let opaque = make("btt.blueprint.opaque", &voxel_layout, "vs", "fs", &voxel_attrs, 20, tri, None, true, less, all);
        // The game fills in the depth of all glass first, so only the pane nearest to the eye is seen.
        let glass_depth = make("btt.blueprint.glass_depth", &voxel_layout, "vs", "fs", &voxel_attrs, 20, tri, None, true, less, wgpu::ColorWrites::empty());
        let glass = make("btt.blueprint.glass", &voxel_layout, "vs", "fs", &voxel_attrs, 20, tri, Some(alpha_blend), false, wgpu::CompareFunction::Equal, all);
        let ghost = make("btt.blueprint.ghost", &voxel_layout, "vs", "fs", &voxel_attrs, 20, tri, Some(alpha_blend), false, less, all);
        let lines_over = make("btt.blueprint.lines_over", &line_layout, "line_vs", "line_fs", &line_attrs, 28, lines, Some(alpha_blend), false, wgpu::CompareFunction::Always, all);
        let lines_depth = make("btt.blueprint.lines_depth", &line_layout, "line_vs", "line_fs", &line_attrs, 28, lines, Some(alpha_blend), false, less, all);
        let blit = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("btt.blueprint.blit"),
            layout: Some(&blit_pl),
            vertex: wgpu::VertexState { module: &blit_module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState { module: &blit_module, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })] }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let globals = device.create_buffer(&wgpu::BufferDescriptor { label: Some("btt.blueprint.globals"), size: 256, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let parts_cap = 64;
        let parts = device.create_buffer(&wgpu::BufferDescriptor { label: Some("btt.blueprint.parts"), size: parts_cap * PART_STRIDE, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let parts_group = Pipeline::parts_group(device, &part_layout, &parts);
        let blit_uniform = device.create_buffer(&wgpu::BufferDescriptor { label: Some("btt.blueprint.blit"), size: 32, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("btt.blueprint.brdf"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let brdf_view = brdf_texture(device, queue, 1, 1, &[0, 0, 0, 255]);
        let globals_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("btt.blueprint.globals"),
            layout: &globals_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&brdf_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        Pipeline {
            opaque,
            glass_depth,
            glass,
            ghost,
            lines_over,
            lines_depth,
            blit,
            globals_layout,
            blit_layout,
            globals,
            globals_group,
            part_layout,
            parts,
            parts_cap,
            parts_group,
            blit_uniform,
            sampler,
            brdf_view,
            brdf_of: 0,
            line_buf: None,
            meshes: HashMap::new(),
            target: None,
            drawn: None,
            linear_out: format.is_srgb(),
            readback: if cfg!(debug_assertions) { std::env::var("BTT_BLUEPRINT_READBACK").ok() } else { None },
            used: false,
        }
    }

    /// Called after every frame: a frame that drew no stage gives the picture and meshes back.
    fn trim(&mut self) {
        if !self.used {
            self.target = None;
            self.meshes.clear();
            self.line_buf = None;
            self.drawn = None;
        }
        self.used = false;
    }
}

impl shader::Primitive for Frame {
    type Pipeline = Pipeline;

    fn prepare(&self, p: &mut Pipeline, device: &wgpu::Device, queue: &wgpu::Queue, bounds: &Rectangle, viewport: &Viewport) {
        let s = viewport.scale_factor();
        let (w, h) = ((bounds.width * s).round().max(1.0) as u64, (bounds.height * s).round().max(1.0) as u64);
        let k = if w * h > MAX_PIXELS { (MAX_PIXELS as f64 / (w * h) as f64).sqrt() } else { 1.0 };
        let size = (((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1));
        p.used = true;
        p.ensure_target(device, size);
        if p.drawn == Some((self.scene.key, size)) {
            return;
        }
        let scene = &self.scene;

        let brdf_of = scene.brdf.as_ref().map(|b| Arc::as_ptr(b) as usize).unwrap_or(0);
        if brdf_of != p.brdf_of {
            p.brdf_view = match &scene.brdf {
                Some(b) => brdf_texture(device, queue, b.width, b.height, &b.rgba),
                None => brdf_texture(device, queue, 1, 1, &[0, 0, 0, 255]),
            };
            p.globals_group = p.globals_group(device);
            p.brdf_of = brdf_of;
        }

        let live: std::collections::HashSet<u64> = scene.parts.iter().map(|q| q.mesh.id).collect();
        p.meshes.retain(|id, _| live.contains(id));
        for part in &scene.parts {
            let m = &part.mesh;
            if p.meshes.contains_key(&m.id) || m.quads.is_empty() {
                continue;
            }
            let mut vb = Vec::with_capacity(m.quads.len() * 80);
            for v in m.vertices() {
                f32s(&mut vb, &v.pos);
                vb.extend_from_slice(&v.rgba);
                vb.extend_from_slice(&v.info);
            }
            let mut ib = Vec::with_capacity(m.quads.len() * 24);
            for i in m.indices() {
                ib.extend_from_slice(&i.to_le_bytes());
            }
            let vertices = device.create_buffer(&wgpu::BufferDescriptor { label: Some("btt.blueprint.vertices"), size: vb.len() as u64, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            let indices = device.create_buffer(&wgpu::BufferDescriptor { label: Some("btt.blueprint.indices"), size: ib.len() as u64, usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            queue.write_buffer(&vertices, 0, &vb);
            queue.write_buffer(&indices, 0, &ib);
            p.meshes.insert(m.id, GpuMesh { vertices, indices, opaque: m.opaque as u32 * 6, glass: m.glass as u32 * 6, total: m.quads.len() as u32 * 6 });
        }

        let proj = perspective(size.0 as f32 / size.1 as f32);
        let mut g = Vec::with_capacity(256);
        f32s(&mut g, &proj);
        f32s(&mut g, &scene.view);
        f32s(&mut g, &[scene.sun[0], scene.sun[1], scene.sun[2], 0.0]);
        f32s(&mut g, &[scene.light.sun, scene.light.spec, scene.light.ambient, 0.0]);
        queue.write_buffer(&p.globals, 0, &g);

        let n = scene.parts.len() as u64;
        if n > p.parts_cap {
            p.parts_cap = n.next_power_of_two();
            p.parts = device.create_buffer(&wgpu::BufferDescriptor { label: Some("btt.blueprint.parts"), size: p.parts_cap * PART_STRIDE, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
            p.parts_group = Pipeline::parts_group(device, &p.part_layout, &p.parts);
        }
        let mut pu = vec![0u8; (n * PART_STRIDE) as usize];
        for (i, part) in scene.parts.iter().enumerate() {
            let (mv, nm) = part_matrices(&scene.view, &part.model);
            let mut one = Vec::with_capacity(128);
            f32s(&mut one, &mv);
            f32s(&mut one, &nm);
            pu[i * PART_STRIDE as usize..i * PART_STRIDE as usize + 128].copy_from_slice(&one);
        }
        if n > 0 {
            queue.write_buffer(&p.parts, 0, &pu);
        }

        let mut lb = Vec::new();
        let mut over = 0u32;
        for pass in [false, true] {
            for l in scene.lines.iter().filter(|l| l.depth == pass) {
                for v in [l.a, l.b] {
                    f32s(&mut lb, &v);
                    f32s(&mut lb, &l.rgba);
                }
                if !pass {
                    over += 2;
                }
            }
        }
        let line_count = (lb.len() / 28) as u32;
        if !lb.is_empty() {
            if p.line_buf.as_ref().is_none_or(|(_, cap)| *cap < lb.len() as u64) {
                let cap = (lb.len() as u64).next_power_of_two();
                p.line_buf = Some((device.create_buffer(&wgpu::BufferDescriptor { label: Some("btt.blueprint.lines"), size: cap, usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }), cap));
            }
            queue.write_buffer(&p.line_buf.as_ref().unwrap().0, 0, &lb);
        }

        let mut blit = Vec::with_capacity(32);
        let flat = scene.backdrop.unwrap_or([0.0; 3]);
        f32s(&mut blit, &[size.0 as f32, size.1 as f32, if p.linear_out { 1.0 } else { 0.0 }, if scene.backdrop.is_some() { 1.0 } else { 0.0 }, flat[0], flat[1], flat[2], 1.0]);
        queue.write_buffer(&p.blit_uniform, 0, &blit);

        let target = p.target.as_ref().unwrap();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("btt.blueprint") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("btt.blueprint"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.msaa,
                    depth_slice: None,
                    resolve_target: Some(&target.resolved_view),
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Discard },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &target.depth, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }), stencil_ops: None }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &p.globals_group, &[]);
            let solid: Vec<usize> = (0..scene.parts.len()).collect();
            for (stage, pipeline) in [&p.opaque, &p.glass_depth, &p.glass, &p.ghost].into_iter().enumerate() {
                pass.set_pipeline(pipeline);
                for &i in if stage == 0 { &solid } else { &scene.glass } {
                    let part = &scene.parts[i];
                    let Some(m) = p.meshes.get(&part.mesh.id) else { continue };
                    let range = [0..m.opaque, m.opaque..m.glass, m.opaque..m.glass, m.glass..m.total][stage].clone();
                    if range.is_empty() {
                        continue;
                    }
                    pass.set_bind_group(1, &p.parts_group, &[(i as u64 * PART_STRIDE) as u32]);
                    pass.set_vertex_buffer(0, m.vertices.slice(..));
                    pass.set_index_buffer(m.indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(range, 0, 0..1);
                }
            }
            if let Some((buf, _)) = p.line_buf.as_ref().filter(|_| line_count > 0) {
                pass.set_vertex_buffer(0, buf.slice(..));
                if over > 0 {
                    pass.set_pipeline(&p.lines_over);
                    pass.draw(0..over, 0..1);
                }
                if line_count > over {
                    pass.set_pipeline(&p.lines_depth);
                    pass.draw(over..line_count, 0..1);
                }
            }
        }
        queue.submit([encoder.finish()]);
        p.drawn = Some((scene.key, size));
        if let Some(path) = p.readback.take().filter(|_| !scene.parts.is_empty()) {
            readback(device, queue, &target.resolved, size, &path);
        }
    }

    fn draw(&self, p: &Pipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        let Some(t) = &p.target else { return true };
        pass.set_pipeline(&p.blit);
        pass.set_bind_group(0, &t.blit_group, &[]);
        pass.draw(0..3, 0..1);
        true
    }
}

/// Debug builds: the offscreen picture, read back from the card, as proof it drew.
fn readback(device: &wgpu::Device, queue: &wgpu::Queue, tex: &wgpu::Texture, size: (u32, u32), path: &str) {
    let row = (size.0 * 4).div_ceil(256) * 256;
    let buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("btt.blueprint.readback"), size: (row * size.1) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("btt.blueprint.readback") });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(size.1) } },
        wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
    );
    queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    if device.poll(wgpu::PollType::wait_indefinitely()).is_err() {
        return;
    }
    let data = buf.slice(..).get_mapped_range();
    let mut px = Vec::with_capacity((size.0 * size.1 * 4) as usize);
    for y in 0..size.1 {
        let o = (y * row) as usize;
        px.extend_from_slice(&data[o..o + (size.0 * 4) as usize]);
    }
    drop(data);
    buf.unmap();
    let covered = px.chunks(4).filter(|p| p[3] > 0).count();
    crate::log::info("blueprint", format!("gpu readback {}x{}: {covered} covered pixels -> {path}", size.0, size.1));
    if let Some(img) = image::RgbaImage::from_raw(size.0, size.1, px) {
        let _ = img.save(path);
    }
}

#[cfg(test)]
mod tests {
    use super::super::camera::{Aabb, Camera, IDENTITY};
    use super::super::mesh::{build, Voxels};
    use super::super::scene::{guide_lines, LightCtl, Part};
    use super::*;
    use iced::futures::executor::block_on;
    use iced::widget::shader::Primitive as _;

    /// A real device draws a lit scene with glass, guide lines and a flat backdrop through
    /// both shaders; without a graphics card the test has nothing to check.
    #[test]
    fn the_card_draws_the_lit_scene_over_a_flat_backdrop() {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let Ok(adapter) = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else { return };
        if !adapter.get_downlevel_capabilities().is_webgpu_compliant() {
            return;
        }
        let Ok((device, queue)) = block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())) else { return };
        device.push_error_scope(wgpu::ErrorFilter::Validation);

        let mut v = Voxels::default();
        for (x, kind, level) in [(0, 0u8, 255u8), (1, 1, 112), (2, 0, 255)] {
            v.x.push(x);
            v.y.push(0);
            v.z.push(0);
            v.rgb.push(0xd04040);
            v.kind.push(kind);
            v.level.push(level);
            v.spec.push(0);
            v.live.push(true);
        }
        let mesh = Arc::new(build(&v, true).0);
        let mut cam = Camera::default();
        cam.frame(&Aabb { min: [-0.5; 3], max: [2.5, 0.5, 0.5] });
        let light = LightCtl { intensity: 60.0, azimuth: 200.0, elevation: 30.0 }.lighting();
        let mut lines = Vec::new();
        guide_lines(light.dir, [1.0, 0.0, 0.0], 1.5, 0.6, &mut lines);
        let backdrop = [0.2, 0.4, 0.6];
        let scene = Arc::new(Scene::lit(vec![Part { mesh, model: IDENTITY }], &cam, Arc::new(lines), None, false, light, Some(backdrop)));
        assert_eq!(scene.glass, vec![0]);

        let format = wgpu::TextureFormat::Rgba8Unorm;
        let mut p = <Pipeline as shader::Pipeline>::new(&device, &queue, format);
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/native-tests/blueprint");
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("gpu_frame.png");
        let (w, h) = (160u32, 100u32);
        let frame = Frame { scene };
        frame.prepare(&mut p, &device, &queue, &Rectangle { x: 0.0, y: 0.0, width: w as f32, height: h as f32 }, &Viewport::with_physical_size(iced::Size::new(w, h), 1.0));
        let tex = texture(&device, "btt.blueprint.test", (w, h), format, 1, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
        let view = tex.create_view(&Default::default());
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store } })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            frame.draw(&p, &mut pass);
        }
        queue.submit([enc.finish()]);
        readback(&device, &queue, &tex, (w, h), &out.display().to_string());
        let err = block_on(device.pop_error_scope());
        assert!(err.is_none(), "{err:?}");
        let img = image::open(&out).unwrap().to_rgba8();
        let corner = img.get_pixel(1, 1).0;
        let want = backdrop.map(|c| (c * 255.0f32).round() as i32);
        assert!((0..3).all(|k| (corner[k] as i32 - want[k]).abs() <= 1), "{corner:?}");
        let centre = img.get_pixel(w / 2, h / 2).0;
        assert!((0..3).any(|k| (centre[k] as i32 - want[k]).abs() > 8), "the model is missing: {centre:?}");
    }
}
