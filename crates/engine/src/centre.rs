//! Where a 3D object is on screen, for the Post rows that work about a middle (Kaleido, Mirror, Feedback:
//! `EffectDef::centres`). User, 2026-11-20: about the frame's middle, an Orbit made Mirror lose the object and
//! Kaleido another pattern; about the object's own centre it stays in the pattern wherever it moves.
//!
//! The CPU cannot know where the object is (rows such as Orbit and Scatter move it in the vertex shader), so the
//! GPU finds it in the object's picture, after the mesh pass and before any step: its coverage's centroid, in
//! three passes into small float textures (as `track.rs` keeps its trackers; the engine has no compute passes):
//!
//! 1. `GRID` cells of the picture, each the mean of `TAPS` × `TAPS` filtered reads of its coverage and of the
//!    coverage times the place (512 × 288 reads over the frame, whatever its size);
//! 2. a pixel per row of cells adding it up;
//! 3. one pixel adding the rows up: the centroid in uv, the frame's middle when nothing is drawn.
//!
//! Three short passes, not two: one pixel adding up all the cells read them one after another (0.31 ms at 4K
//! on an RTX 3080 for 64 × 36 cells, 0.2 for 32 × 18 cells of 16 × 16 reads, against a 0.1 ms Mirror pass).
//!
//! That pixel is copied into the values (`values::CENTRE_AT`) of each Post pass that reads it, in the uniform
//! buffer itself: the copy is in the encoder, after `take_encoder`'s write of the frame's values, so the
//! effect's WGSL reads it as any value (`effect_centre()`, `EFFECT_SOURCE`) and no pipeline gains a binding. In
//! a clip, layer or patch `effect_centre()` is the frame's middle and the effects draw as they always did.
//! Not smoothed over time: the centroid of a smoothly moving picture moves smoothly (seen with an Orbit and
//! Feedback's echoes).

use super::*;
use crate::frames::PARTICLE_FORMAT;
use crate::values::CENTRE_AT;

/// The cells the picture is cut into, each way: a 16 : 9 grid.
const GRID: (u32, u32) = (64, 36);

/// Reads per cell, each way.
const TAPS: u32 = 8;

fn cells_wgsl() -> String {
    let (columns, rows) = GRID;
    format!(
        "
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var smp: sampler;
// the object's picture as its source step reads it: the share its mesh pass drew into in `u.p.xy`
@fragment fn fs(v: V) -> @location(0) vec4f {{
    let grid = vec2f({columns}.0, {rows}.0);
    let corner = floor(v.uv * grid);
    var sum = vec3f(0.0);
    for (var j = 0u; j < {TAPS}u; j++) {{
        for (var i = 0u; i < {TAPS}u; i++) {{
            let uv = (corner + (vec2f(f32(i), f32(j)) + 0.5) / {TAPS}.0) / grid;
            let a = min(textureSampleLevel(tex, smp, uv * vec2f(u.p.x, u.p.y), 0.0).a, 1.0);
            sum += vec3f(uv * a, a);
        }}
    }}
    return vec4f(sum / f32({TAPS}u * {TAPS}u), 0.0);
}}"
    )
}

/// A row of cells added up into its pixel of a column.
fn rows_wgsl() -> String {
    let (columns, _) = GRID;
    format!(
        "
@group(0) @binding(0) var cells: texture_2d_array<f32>;
@fragment fn fs(v: V) -> @location(0) vec4f {{
    let row = i32(v.pos.y);
    var sum = vec3f(0.0);
    for (var x = 0; x < {columns}; x++) {{
        sum += textureLoad(cells, vec2i(x, row), 0, 0).xyz;
    }}
    return vec4f(sum, 0.0);
}}"
    )
}

/// The rows added up: x, y the centroid in uv, z the share of the frame covered (`effect_reach()`), w 1, a
/// centre came (`effect_centre()`).
fn centre_wgsl() -> String {
    let (columns, rows) = GRID;
    format!(
        "
@group(0) @binding(0) var sums: texture_2d_array<f32>;
@fragment fn fs(v: V) -> @location(0) vec4f {{
    var sum = vec3f(0.0);
    for (var y = 0; y < {rows}; y++) {{
        sum += textureLoad(sums, vec2i(0, y), 0, 0).xyz;
    }}
    // nothing drawn (off screen, or not yet): the frame's middle
    if (sum.z < 0.01) {{ return vec4f(0.5, 0.5, 0.0, 1.0); }}
    return vec4f(sum.xy / sum.z, sum.z / f32({columns} * {rows}), 1.0);
}}"
    )
}

/// A small float target and its binding for the next pass to read (`textureLoad`, on the particle state's layout).
struct Stage {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind: wgpu::BindGroup,
}

impl Stage {
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, size: (u32, u32), label: &str) -> Stage {
        let (texture, view) = target(device, size, PARTICLE_FORMAT, label);
        let layers = texture
            .create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let entries = [wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&layers) }];
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(label), layout, entries: &entries });
        Stage { texture, view, bind }
    }
}

pub(crate) struct Centre {
    cells: wgpu::RenderPipeline,
    rows: wgpu::RenderPipeline,
    centre: wgpu::RenderPipeline,
    /// The cells, the rows' sums and the centre, made when an object first needs one; the same at every size.
    targets: Option<[Stage; 3]>,
}

impl Centre {
    pub(crate) fn new(device: &wgpu::Device, source: &wgpu::PipelineLayout, particle_bind: &wgpu::BindGroupLayout) -> Centre {
        let summing = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("object centre"),
            bind_group_layouts: &[Some(particle_bind)],
            immediate_size: 0,
        });
        let make = |layout, wgsl: String| pipeline(device, layout, &shader(device, &wgsl), PARTICLE_FORMAT, None);
        Centre {
            cells: make(source, format!("{VERTEX}{UNIFORM}{}", cells_wgsl())),
            rows: make(&summing, format!("{VERTEX}{}", rows_wgsl())),
            centre: make(&summing, format!("{VERTEX}{}", centre_wgsl())),
            targets: None,
        }
    }
}

/// For each 3D clip's source step in `steps` (with `values` beside them) whose Post rows read the object's
/// centre: its place, and the places of those rows' passes. They follow it directly, before its own effects.
pub(crate) fn centred<'a>(steps: impl IntoIterator<Item = &'a Step>, values: &[Values]) -> Vec<(usize, Vec<usize>)> {
    let steps: Vec<&Step> = steps.into_iter().collect();
    let mut found = Vec::new();
    for (at, step) in steps.iter().enumerate() {
        if !matches!(step, Step::Object(_)) {
            continue;
        }
        let readers: Vec<usize> = (at + 1..steps.len())
            .take_while(|after| matches!(steps[*after], Step::Effect(..) | Step::Fused(..) | Step::Remember(..)))
            .filter(|after| {
                matches!(steps[*after], Step::Effect(effect, ..) if EFFECTS[*effect].centres()) && values[*after].is_on_object()
            })
            .collect();
        if !readers.is_empty() {
            found.push((at, readers));
        }
    }
    found
}

impl Engine {
    /// Find the centre of the object picture `index` (`three.picture`), read with the values at pass `object`
    /// of the uniform buffer (its source step's), and copy it into the values of the passes `readers`.
    pub(crate) fn encode_centre(&mut self, encoder: &mut wgpu::CommandEncoder, index: usize, object: usize, readers: &[usize]) {
        if self.centre.targets.is_none() {
            let make = |size, label| Stage::new(&self.device, &self.particle_bind_layout, size, label);
            self.centre.targets =
                Some([make(GRID, "object centre cells"), make((1, GRID.1), "object centre rows"), make((1, 1), "object centre")]);
        }
        // one timing slot spans the three: the first pass writes the start, the last the end
        let slot = self.timing.as_mut().and_then(|timing| timing.pass(|| "3D centre".into()));
        let (start, end) = match slot.and_then(|slot| Some(self.timing.as_ref()?.writes(slot))) {
            Some(writes) => (
                Some(wgpu::RenderPassTimestampWrites { end_of_pass_write_index: None, ..writes.clone() }),
                Some(wgpu::RenderPassTimestampWrites { beginning_of_pass_write_index: None, ..writes }),
            ),
            None => (None, None),
        };
        let Some([cells, rows, centre]) = &self.centre.targets else { unreachable!("made above") };
        let stride = self.uniform_stride;
        {
            let mut pass = begin_over(encoder, &cells.view, start);
            pass.set_pipeline(&self.centre.cells);
            pass.set_bind_group(0, &self.uniform.1, &[(object as u64 * stride) as u32]);
            pass.set_bind_group(1, self.three.picture(index), &[]);
            pass.draw(0..3, 0..1);
        }
        for (pipeline, from, into, timed) in [(&self.centre.rows, cells, rows, None), (&self.centre.centre, rows, centre, end)] {
            let mut pass = begin_over(encoder, &into.view, timed);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &from.bind, &[]);
            pass.draw(0..3, 0..1);
        }
        for reader in readers {
            let offset = *reader as u64 * stride + (CENTRE_AT * 4) as u64;
            // The row pitch is given although the copy is one row: left out, Metal copied nothing (wgpu 30,
            // macOS, 2026-11-21: every centre read as unset, so Kaleido, Mirror and Chromatic aberration worked
            // about the frame's middle there), while Vulkan copied it either way. 256 is wgpu's row alignment;
            // one row needs only its own 16 bytes of room.
            let pitch = Some(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
            let layout = wgpu::TexelCopyBufferLayout { offset, bytes_per_row: pitch, rows_per_image: None };
            encoder.copy_texture_to_buffer(
                centre.texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo { buffer: &self.uniform.0, layout },
                wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            );
        }
    }
}
