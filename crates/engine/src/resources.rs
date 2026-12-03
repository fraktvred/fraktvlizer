//! Small wgpu helpers: buffers, textures, bind groups, pipelines and render passes.

use super::*;

/// A uniform buffer of `size` bytes, bound one pass's values (`UNIFORM_BYTES`) at a time at a dynamic offset.
pub(crate) fn uniform_buffer(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, size: u64) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buffer,
                offset: 0,
                size: wgpu::BufferSize::new(UNIFORM_BYTES),
            }),
        }],
    });
    (buffer, bind)
}

pub(crate) fn shader(device: &wgpu::Device, source: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(source.into()) })
}

/// Half of `size` each way (a quarter of the pixels), at least 1.
pub(crate) fn half_of((width, height): (u32, u32)) -> (u32, u32) {
    (width.div_ceil(2), height.div_ceil(2))
}

/// A texture the engine draws into and reads back from.
/// `label` names it in wgpu's errors, which come at the submit, far from where it went wrong.
pub(crate) fn target(
    device: &wgpu::Device,
    (width, height): (u32, u32),
    format: wgpu::TextureFormat,
    label: &str,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    (texture, view)
}

/// A texture for camera frames of `size`, with its bind group; serial 0, as nothing is in it yet.
pub(crate) fn camera_texture(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    (width, height): (u32, u32),
) -> (u64, wgpu::Texture, wgpu::BindGroup) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: PREVIEW_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let bind = blit_bind(device, layout, &texture.create_view(&Default::default()), sampler);
    (0, texture, bind)
}

/// A 4:2:0 frame (`video::frame_bytes`) into its texture as `VIDEO_FRAGMENT` reads it: the luma
/// plane on top, U and V side by side under it.
pub(crate) fn upload_frame(queue: &wgpu::Queue, texture: &wgpu::Texture, (width, height): (u32, u32), frame: &[u8]) {
    let (luma, chroma) = (width * height, width * height / 4);
    let planes = [
        (0, (0, 0), (width, height)),
        (luma, (0, height), (width / 2, height / 2)),
        (luma + chroma, (width / 2, height), (width / 2, height / 2)),
    ];
    for (offset, (x, y), (w, h)) in planes {
        let layout = wgpu::TexelCopyBufferLayout { offset: offset as u64, bytes_per_row: Some(w), rows_per_image: None };
        let place = wgpu::TexelCopyTextureInfo { origin: wgpu::Origin3d { x, y, z: 0 }, ..texture.as_image_copy() };
        queue.write_texture(place, frame, layout, wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 });
    }
}

pub(crate) fn blit_bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    })
}

pub(crate) fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(layout),
        vertex: wgpu::VertexState { module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// A pass onto `view`, cleared to `clear` first, or drawing over what is there.
/// `timestamps` times it on the GPU (`Timing`).
pub(crate) fn begin_with<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    clear: Option<wgpu::Color>,
    timestamps: Option<wgpu::RenderPassTimestampWrites>,
) -> wgpu::RenderPass<'a> {
    let load = match clear {
        Some(colour) => wgpu::LoadOp::Clear(colour),
        None => wgpu::LoadOp::Load,
    };
    begin_loading(encoder, view, load, timestamps)
}

/// A pass whose pipeline writes every pixel of `view` without blending (one triangle over all of
/// it, no `discard`): what was there is neither loaded nor cleared first.
pub(crate) fn begin_over<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    timestamps: Option<wgpu::RenderPassTimestampWrites>,
) -> wgpu::RenderPass<'a> {
    // SAFETY: wgpu asks that every pixel is written before it is read or stored; the passes that
    // come here draw one triangle covering the target with blending off, and no WGSL discards
    let dont_care = unsafe { wgpu::LoadOpDontCare::enabled() };
    begin_loading(encoder, view, wgpu::LoadOp::DontCare(dont_care), timestamps)
}

fn begin_loading<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
    timestamps: Option<wgpu::RenderPassTimestampWrites>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: timestamps,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// Group 3 of a patch's pass: `drawn` in its first places (what the passes before it drew), the
/// 1 × 1 `dummy` in the rest; then the frames kept by the node of pass k at `patch_hist{k}` (`rings`, by pass),
/// a 1 × 1 ring of one layer for the passes keeping none; then the patch's media (`media`, else that ring too).
pub(crate) fn patch_reads(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    (drawn, dummy): (&[&wgpu::TextureView], &wgpu::TextureView),
    (rings, dummy_ring): (&[(usize, &wgpu::TextureView)], &wgpu::TextureView),
    media: Option<&wgpu::TextureView>,
) -> wgpu::BindGroup {
    let mut entries: Vec<wgpu::BindGroupEntry> = (0..MOST_PASSES)
        .map(|at| wgpu::BindGroupEntry {
            binding: at as u32,
            resource: wgpu::BindingResource::TextureView(drawn.get(at).copied().unwrap_or(dummy)),
        })
        .collect();
    entries.push(wgpu::BindGroupEntry { binding: MOST_PASSES as u32, resource: wgpu::BindingResource::Sampler(sampler) });
    for pass in 0..MOST_PASSES {
        let ring = rings.iter().find(|(at, _)| *at == pass).map_or(dummy_ring, |(_, ring)| *ring);
        entries.push(wgpu::BindGroupEntry {
            binding: (crate::PATCH_HIST_AT + pass) as u32,
            resource: wgpu::BindingResource::TextureView(ring),
        });
    }
    entries.push(wgpu::BindGroupEntry {
        binding: crate::PATCH_MEDIA_AT as u32,
        resource: wgpu::BindingResource::TextureView(media.unwrap_or(dummy_ring)),
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
}

/// An encoder's descriptor with a name, which wgpu's errors quote.
pub(crate) fn labelled(label: &str) -> wgpu::CommandEncoderDescriptor<'_> {
    wgpu::CommandEncoderDescriptor { label: Some(label) }
}
