//! Neon on the main render as a chain of passes, after `bloom.rs`: the picture's edges lit in a colour
//! (`effects/neon.wgsl`'s `neon_edge`, the same code), that edge picture filtered down in halves with
//! Bloom's filter, the levels added back up, each counted by its size, and the sum put onto the edges and
//! what Keep leaves of the picture. The prototype read the halo from the edge picture's mip levels 1 to 6,
//! level l counted 1 / l; the levels here are that, at any composition size (`level_weight`).
//! Pictures and patch nodes run `effects/neon.wgsl`'s one pass, whose taps stand for the same levels:
//! change the weights, the 1.4 or the edge in both.
//! The chain reads the effect's own values: Width `u.p.x`, Glow `u.p.y`, Tint `u.p.z`, Keep `u.p.w`.

use super::*;
use crate::bloom::{TAPS, TENT};

pub(crate) const NAME: &str = "Neon";

/// The coarsest level is about this many rows tall: the prototype's sixth level at the 360 rows of its tiles.
const SMALLEST: f32 = 360.0 / 64.0;

pub(crate) fn is_neon(effect: usize) -> bool {
    EFFECTS[effect].name == NAME
}

/// How many halvings reach about `SMALLEST` rows: 7 at 720, 8 at 1080, 9 at 2160.
fn levels(height: u32) -> usize {
    ((height as f32 / SMALLEST).log2().round() as usize).clamp(1, 10)
}

/// The passes of the chain at a composition `height` rows tall: the edges, each level down, each back up
/// (the smallest only weighted), and the combine.
#[cfg(test)]
pub(crate) fn passes(height: u32) -> usize {
    2 * levels(height) + 2
}

/// The effect's own WGSL reading the layer through Bloom's `at`, so the chain's edges are the one pass's.
fn edge_wgsl() -> String {
    let def = EFFECTS.iter().find(|def| def.name == NAME).expect("Neon is an effect");
    format!("fn src(uv: vec2f) -> vec3f {{ return at(uv); }}\n{}", def.wgsl)
}

const EDGES: &str = "@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(neon_edge(v.uv), 1.0); }";
const DOWN: &str = "@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(down(v.uv, false), 1.0); }";
/// A level whose rows are a 2^l th of 360 counts 1 / l, as the prototype's mip level l did; the finer ones a
/// large composition has above those count nothing (they only feed the filter).
const WEIGHT: &str = "
fn level_weight() -> f32 {
    let l = log2(360.0 / f32(textureDimensions(tex).y));
    return select(0.0, 1.0 / max(l, 1.0), l > 0.5);
}";
const UP_LAST: &str = "@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(at(v.uv) * level_weight(), 1.0); }";
const UP: &str = "@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(at(v.uv) * level_weight() + tent(v.uv), 1.0); }";
/// As `EFFECT_FRAGMENT` and the one pass: clipped at white unless the picture was brighter,
/// its light kept over see-through parts (`LIT_OVER`).
/// The edges are worked out again from the layer (a third texture would need a layout of its own).
const COMBINE: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let s = textureSampleLevel(tex, smp, v.uv, 0.0);
    let c = s.rgb * u.p.w + neon_edge(v.uv) + textureSampleLevel(low, low_smp, v.uv, 0.0).rgb * u.p.y * 1.4;
    return lit_over(s, clamp(c, vec3f(0.0), max(vec3f(1.0), s.rgb)));
}";

pub(crate) struct NeonPipelines {
    edges: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up_last: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    combine: wgpu::RenderPipeline,
}

impl NeonPipelines {
    pub(crate) fn new(device: &wgpu::Device, source: &wgpu::PipelineLayout, below: &wgpu::PipelineLayout) -> NeonPipelines {
        let make =
            |layout, body: String| pipeline(device, layout, &shader(device, &format!("{VERTEX}{UNIFORM}{TAPS}{body}")), WORK_FORMAT, None);
        let edge = edge_wgsl();
        NeonPipelines {
            edges: make(source, format!("{edge}{EDGES}")),
            down: make(source, DOWN.into()),
            up_last: make(source, format!("{WEIGHT}{UP_LAST}")),
            up: make(below, format!("{TENT}{WEIGHT}{UP}")),
            combine: make(below, format!("{TENT}{LIT_OVER}{edge}{COMBINE}")),
        }
    }
}

/// The edge picture at the composition's size, and its levels, each half the one above: `down[0]` is half
/// the composition. `up[k]` holds `down[k]` weighted, with the wider levels added.
pub(crate) struct Chain {
    edges: (wgpu::TextureView, wgpu::BindGroup),
    down: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
    up: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
}

impl Engine {
    /// Neon from the picture at `from` into `into`, with the effect's values at `offset`, timed in `slot`
    /// when passes are timed.
    pub(crate) fn encode_neon(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        offset: &[u32],
        (from, into): (Place, Place),
        slot: Option<u32>,
    ) {
        if self.neon.is_none() {
            let mut sizes = vec![half_of(self.size)];
            for _ in 1..levels(self.size.1) {
                sizes.push(half_of(*sizes.last().expect("starts with one")));
            }
            let down = sizes.iter().map(|size| self.bound_target_of(*size)).collect();
            let up = sizes.iter().map(|size| self.bound_target_of(*size)).collect();
            self.neon = Some(Chain { edges: self.bound_target(), down, up });
        }
        let (Some(chain), pipelines) = (&self.neon, &self.neon_pipelines) else { unreachable!("made above") };
        // the step's one timing slot spans the chain: its first pass writes the start, the last the end
        let (start, end) = match slot.and_then(|slot| Some(self.timing.as_ref()?.writes(slot))) {
            Some(writes) => (
                Some(wgpu::RenderPassTimestampWrites { end_of_pass_write_index: None, ..writes.clone() }),
                Some(wgpu::RenderPassTimestampWrites { beginning_of_pass_write_index: None, ..writes }),
            ),
            None => (None, None),
        };
        let mut start = start;
        let mut pass = |target: &wgpu::TextureView,
                        pipeline: &wgpu::RenderPipeline,
                        reads: &wgpu::BindGroup,
                        low: Option<&wgpu::BindGroup>,
                        last: bool| {
            let writes = if last { end.clone() } else { start.take() };
            let mut pass = begin_with(encoder, target, Some(wgpu::Color::TRANSPARENT), writes);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.uniform.1, offset);
            pass.set_bind_group(1, reads, &[]);
            if let Some(low) = low {
                pass.set_bind_group(2, low, &[]);
            }
            pass.draw(0..3, 0..1);
        };
        let layer = self.bind_at(from);
        pass(&chain.edges.0, &pipelines.edges, layer, None, false);
        for level in 0..chain.down.len() {
            let above = if level == 0 { &chain.edges } else { &chain.down[level - 1] };
            pass(&chain.down[level].0, &pipelines.down, &above.1, None, false);
        }
        let smallest = chain.down.len() - 1;
        pass(&chain.up[smallest].0, &pipelines.up_last, &chain.down[smallest].1, None, false);
        for level in (0..smallest).rev() {
            pass(&chain.up[level].0, &pipelines.up, &chain.down[level].1, Some(&chain.up[level + 1].1), false);
        }
        pass(self.view_at(into), &pipelines.combine, layer, Some(&chain.up[0].1), true);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn the_smallest_level_is_about_the_same_height_at_any_size() {
        assert_eq!(levels(720), 7);
        assert_eq!(levels(1080), 8);
        assert_eq!(levels(2160), 9);
        assert_eq!(levels(1), 1);
        assert!(EFFECTS.iter().any(|def| def.name == NAME));
    }

    /// `clip` at 1280 × 720 as the main render draws it (an effect that is a chain of passes there) and as a
    /// picture (its one pass), both as `PREVIEW_SIZE` RGBA. `FRAKTVLIZER_SHOT=<dir>` saves the two as
    /// `<name>-chain.png` and `<name>-one-pass.png`, to look at side by side.
    pub(crate) fn both_ways(clip: &Clip, name: &str) -> [Vec<u8>; 2] {
        let Gpu { device, queue, .. } = Gpu::open();
        let mut engine = Engine::new(device.clone(), queue.clone(), 1280, 720);
        let signals = Signals { beat: 2.3, seconds: 5.0, ..Signals::default() };
        let layer = Layer { clips: vec![Some(clip.clone())], playing: Some(0), ..Layer::new("A", 1) };
        engine.render(&Show { width: 1280, height: 720, layers: vec![layer], ..Show::new() }, 5.0, &signals);
        let chain = engine.read_preview();
        let (width, height) = PREVIEW_SIZE;
        let atlas = preview_texture(&device, PREVIEW_SIZE);
        let view = atlas.create_view(&Default::default());
        assert_eq!(engine.render_pictures(&[(clip, (0, 0), 0)], 5.0, &signals, &view, 1, PREVIEW_SIZE), [true]);
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (width * 4 * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None };
        encoder.copy_texture_to_buffer(atlas.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &readback, layout }, atlas.size());
        crate::submit(&queue, [encoder.finish()]);
        readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("GPU device lost");
        let one_pass = readback.slice(..).get_mapped_range().expect("mapped").to_vec();
        if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
            for (pixels, way) in [(&chain, "chain"), (&one_pass, "one-pass")] {
                save_picture(&std::path::Path::new(&dir).join(format!("{name}-{way}.png")), PREVIEW_SIZE, pixels).unwrap();
            }
        }
        [chain, one_pass]
    }

    /// The mean of the red, green and blue of every pixel, 0..255.
    pub(crate) fn mean_light(pixels: &[u8]) -> f32 {
        pixels.chunks(4).map(|pixel| pixel[..3].iter().map(|c| *c as f32).sum::<f32>()).sum::<f32>() / (pixels.len() / 4 * 3) as f32
    }

    // Change the halo's weights or gain in one and this tells: they are fitted to each other, not derived
    #[test]
    fn the_chain_and_the_one_pass_light_the_picture_alike() {
        let clip = Clip { effects: vec![Effect::new(NAME).unwrap()], ..Clip::new("Tunnel") };
        let [chain, one_pass] = both_ways(&clip, "Neon").map(|pixels| mean_light(&pixels));
        assert!(chain > 3.0, "the chain drew nothing: {chain}");
        assert!((chain - one_pass).abs() < chain * 0.15, "chain {chain}, one pass {one_pass}");
    }
}
