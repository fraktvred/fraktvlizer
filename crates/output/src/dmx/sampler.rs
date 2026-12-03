//! The render thread's half of the lights: every cell of every light drawn into one texel of a strip,
//! averaged (or its brightest taken) over the cell's area on the GPU, read back without waiting, as
//! Capture's `Grabber` reads its frames.
use super::*;
use crate::Take;
use engine::completion::Ring;

/// Taps a side over each cell's area.
const TAPS: u32 = 6;
/// Most cells sampled: a strip one texel high. shortcut: cells past this send dark, make the strip two
/// rows high if a rig ever needs more than 4096 cells
pub(crate) const MOST_CELLS: usize = 4096;
/// Readbacks in flight: one being drawn, one on its way back, one spare.
const READS: usize = 3;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

const SHADER: &str = "
struct Cell { rect: vec4<f32>, take: vec4<f32> };
@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
@group(0) @binding(2) var<storage, read> cells: array<Cell>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let cell = cells[u32(at.x)];
    let taps = TAPS;
    var sum = vec3<f32>(0.0);
    var brightest = vec3<f32>(0.0);
    for (var j = 0u; j < taps; j++) {
        for (var i = 0u; i < taps; i++) {
            let f = (vec2<f32>(f32(i), f32(j)) + 0.5) / f32(taps);
            let uv = clamp(cell.rect.xy + f * cell.rect.zw, vec2<f32>(0.0), vec2<f32>(1.0));
            // display-ready values; brighter than white (HDR boost) is full on a light
            let c = clamp(textureSampleLevel(picture, linear, uv, 0.0).rgb, vec3<f32>(0.0), vec3<f32>(1.0));
            sum += c;
            if (max(c.r, max(c.g, c.b)) > max(brightest.r, max(brightest.g, brightest.b))) { brightest = c; }
        }
    }
    let average = sum / f32(taps * taps);
    return vec4<f32>(select(average, brightest, cell.take.x > 0.5), 1.0);
}
";

/// A sampled frame waiting for its readback: when it was sampled, with what setup, how many cells,
/// its shape effects and signals.
struct Waiting {
    at: Instant,
    setup: Arc<Setup>,
    count: usize,
    shapes: Vec<crate::Light>,
    signals: engine::Signals,
}

pub(crate) struct Sampler {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    strip: wgpu::Texture,
    /// Each keeps its cells' buffer, and while in use the frame it holds once mapped.
    reads: Ring<wgpu::Buffer, Waiting>,
}

impl Sampler {
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Sampler {
        let source = SHADER.replace("TAPS;", &format!("{TAPS}u;"));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("lights sampler"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::FRAGMENT, ty, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lights sampler"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(
                    2,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lights sampler"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lights sampler"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                targets: &[Some(FORMAT.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("lights sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let strip = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lights strip"),
            size: wgpu::Extent3d { width: MOST_CELLS as u32, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        Sampler { device: device.clone(), queue: queue.clone(), pipeline, layout, sampler, strip, reads: Ring::new(READS) }
    }

    /// Hand the finished readbacks to the sender. Called once per loop turn.
    pub(crate) fn take_finished(&mut self, lights: &SharedLights) {
        self.reads.take_finished(|bytes, _, Waiting { at, setup, count, shapes, signals }| {
            let colours = bytes.as_chunks::<4>().0.iter().take(count).map(|p| [p[0], p[1], p[2]]).collect();
            hand_on(lights, Sampled { at, setup, colours, shapes, signals });
        });
    }

    /// Sample this composition for `setup`'s lights into `encoder`, after its passes. Nothing when no
    /// read is free: this frame's lights are left out, the sender keeps the last.
    pub(crate) fn encode(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        composition: &wgpu::TextureView,
        (setup, shapes, signals): (&Arc<Setup>, Vec<crate::Light>, engine::Signals),
        at: Instant,
    ) {
        let cells = cells(&setup.rig);
        let count = cells.len().min(MOST_CELLS);
        if count == 0 {
            return;
        }
        let Some(index) = self.free_read() else { return };
        let data: Vec<u8> = cells[..count]
            .iter()
            .flat_map(|cell| {
                let take = if cell.take == Take::Brightest { 1.0f32 } else { 0.0 };
                [cell.rect[0], cell.rect[1], cell.rect[2], cell.rect[3], take, 0.0, 0.0, 0.0]
            })
            .flat_map(f32::to_ne_bytes)
            .collect();
        let read = self.reads.slot(index);
        self.queue.write_buffer(&read.kept, 0, &data);
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lights sampler"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(composition) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: read.kept.as_entire_binding() },
            ],
        });
        let view = self.strip.create_view(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("lights sampler"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.set_viewport(0.0, 0.0, count as f32, 1.0, 0.0, 1.0);
            pass.set_scissor_rect(0, 0, count as u32, 1);
            pass.draw(0..3, 0..1);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.strip,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &read.buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: None, rows_per_image: None },
            },
            wgpu::Extent3d { width: count as u32, height: 1, depth_or_array_layers: 1 },
        );
        self.reads.fill(index, Waiting { at, setup: setup.clone(), count, shapes, signals }, encoder);
    }

    /// A read with room for every cell, not in use. Every read holds `MOST_CELLS`, so none is ever remade.
    fn free_read(&mut self) -> Option<usize> {
        let device = &self.device;
        let make = || {
            let buffer = |label, size, usage| {
                device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
            };
            (
                buffer("lights readback", (MOST_CELLS * 4) as u64, wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
                buffer("lights cells", (MOST_CELLS * 32) as u64, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST),
            )
        };
        self.reads.claim(|_| true, make)
    }
}
