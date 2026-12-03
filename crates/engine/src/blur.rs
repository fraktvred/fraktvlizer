//! Blur on the main render as a chain of passes, after `bloom.rs`: the layer filtered down in halves with
//! Bloom's filter, then back up with its tent, each level up taking the wider one by how far Blur reaches,
//! and the result in place of the picture. Each tap of a smaller level stands for an area, so a wide blur
//! stays smooth: one pass of taps over a disc showed a wide reach as stepped copies of thin lines (a
//! 32-tap disc at 3% of the height, 2026-11-22). Pictures and patch nodes run `effects/blur.wgsl`'s one pass.
//! The chain reads the effect's own value, Amount `u.p.x`, through `blur_reach()` in that file.
//!
//! Level k (`down[k]`, `rows / 2^(k+1)` tall) stands for a reach of its own texel, so between two levels the
//! picture is a mix of the two by the log of the reach: Amount glides with no step, and a reach under a pixel
//! leaves the picture exactly as it was (the combine mixes in nothing).

use super::*;
use crate::bloom::{TAPS, TENT};

pub(crate) const NAME: &str = "Blur";

/// The widest reach `blur_reach()` gives, in heights; the levels go down until a texel is about that big.
const MOST_REACH: f32 = 0.06;

pub(crate) fn is_blur(effect: usize) -> bool {
    EFFECTS[effect].name == NAME
}

/// How many halvings until a texel is `MOST_REACH` of the height: 6 at 720, 7 at 1080, 8 at 2160.
fn levels(height: u32) -> usize {
    ((height as f32 * MOST_REACH).log2().ceil() as usize).clamp(1, 10)
}

/// The passes of the chain at a composition `height` rows tall: each level down, each but the smallest
/// back up, and the combine.
#[cfg(test)]
pub(crate) fn passes(height: u32) -> usize {
    2 * levels(height)
}

/// The effect's own WGSL (for `blur_reach`) reading the layer through Bloom's `at`, and how much of the
/// wider level a level of `rows` takes. The `max` keeps `log2` off 0 at Amount 0: Vulkan leaves `log2(0)`
/// undefined, and a NaN there would blank the layer.
fn reach_wgsl() -> String {
    let def = EFFECTS.iter().find(|def| def.name == NAME).expect("Blur is an effect");
    format!(
        "fn src(uv: vec2f) -> vec3f {{ return at(uv); }}\n{}\n\
         fn wider(rows: f32) -> f32 {{ return clamp(log2(max(blur_reach() * rows, 1.0)), 0.0, 1.0); }}\n",
        def.wgsl
    )
}

const DOWN: &str = "@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(down(v.uv, false), 1.0); }";
const UP: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    return vec4f(mix(at(v.uv), tent(v.uv), wider(f32(textureDimensions(tex).y))), 1.0);
}";
/// Each pixel keeps its own alpha, as one-pass effects pass it on (`EFFECT_FRAGMENT`). The half-size level is
/// already smooth, so one linear sample scales it up, as Bloom's combine does.
const COMBINE: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let s = textureSampleLevel(tex, smp, v.uv, 0.0);
    let blurred = textureSampleLevel(low, low_smp, v.uv, 0.0).rgb;
    return vec4f(mix(s.rgb, blurred, wider(f32(textureDimensions(tex).y))), s.a);
}";

pub(crate) struct BlurPipelines {
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    combine: wgpu::RenderPipeline,
}

impl BlurPipelines {
    pub(crate) fn new(device: &wgpu::Device, source: &wgpu::PipelineLayout, below: &wgpu::PipelineLayout) -> BlurPipelines {
        let reach = reach_wgsl();
        let make = |layout, fragment: &str, tent: &str| {
            pipeline(device, layout, &shader(device, &format!("{VERTEX}{UNIFORM}{TAPS}{tent}{reach}{fragment}")), WORK_FORMAT, None)
        };
        BlurPipelines { down: make(source, DOWN, ""), up: make(below, UP, TENT), combine: make(below, COMBINE, TENT) }
    }
}

/// The levels, each half the one above: `down[0]` is half the composition. `up[k]` holds `down[k]` with the
/// wider levels mixed in; the smallest needs none, so `up` is one shorter.
pub(crate) struct Chain {
    down: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
    up: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
}

impl Engine {
    /// Blur from the picture at `from` into `into`, with the effect's values at `offset`, timed in `slot`
    /// when passes are timed.
    pub(crate) fn encode_blur(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        offset: &[u32],
        (from, into): (Place, Place),
        slot: Option<u32>,
    ) {
        if self.blur.is_none() {
            let mut sizes = vec![half_of(self.size)];
            for _ in 1..levels(self.size.1) {
                sizes.push(half_of(*sizes.last().expect("starts with one")));
            }
            let down = sizes.iter().map(|size| self.bound_target_of(*size)).collect();
            let up = sizes[..sizes.len() - 1].iter().map(|size| self.bound_target_of(*size)).collect();
            self.blur = Some(Chain { down, up });
        }
        let (Some(chain), pipelines) = (&self.blur, &self.blur_pipelines) else { unreachable!("made above") };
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
        pass(&chain.down[0].0, &pipelines.down, self.bind_at(from), None, false);
        for level in 1..chain.down.len() {
            pass(&chain.down[level].0, &pipelines.down, &chain.down[level - 1].1, None, false);
        }
        for level in (0..chain.up.len()).rev() {
            let below = chain.up.get(level + 1).unwrap_or(&chain.down[level + 1]);
            pass(&chain.up[level].0, &pipelines.up, &chain.down[level].1, Some(&below.1), false);
        }
        let blurred = chain.up.first().unwrap_or(&chain.down[0]);
        pass(self.view_at(into), &pipelines.combine, self.bind_at(from), Some(&blurred.1), true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::neon::tests::both_ways;

    #[test]
    fn the_levels_reach_the_widest_blur_at_any_size() {
        assert_eq!(levels(720), 6);
        assert_eq!(levels(1080), 7);
        assert_eq!(levels(2160), 8);
        assert_eq!(levels(1), 1);
    }

    /// How much a picture changes from one `size` × `size` block's mean to the next: what a blur takes away. In
    /// blocks of 4 the one pass's grain does not count as detail; in blocks of 1 it does.
    fn detail_in(pixels: &[u8], size: usize) -> f32 {
        let (width, height) = (PREVIEW_SIZE.0 as usize, PREVIEW_SIZE.1 as usize);
        let luma = |x: usize, y: usize| pixels[(y * width + x) * 4..][..3].iter().map(|c| *c as f32).sum::<f32>();
        let block = |bx: usize, by: usize| {
            (0..size * size).map(|i| luma(bx * size + i % size, by * size + i / size)).sum::<f32>() / (size * size) as f32
        };
        let (columns, rows) = (width / size, height / size);
        let mut sum = 0.0;
        for by in 0..rows - 1 {
            for bx in 0..columns - 1 {
                sum += (block(bx + 1, by) - block(bx, by)).abs() + (block(bx, by + 1) - block(bx, by)).abs();
            }
        }
        sum / ((columns - 1) * (rows - 1)) as f32
    }

    fn detail(pixels: &[u8]) -> f32 {
        detail_in(pixels, 4)
    }

    // the main render is the chain, not the one pass: at a wide reach only the one pass grains
    #[test]
    fn the_main_render_blurs_without_grain() {
        let blur = Effect { params: vec![Param::new(1.0)], ..Effect::new(NAME).unwrap() };
        let [chain, one_pass] =
            both_ways(&Clip { effects: vec![blur], ..Clip::new("Net") }, "Blur-grain").map(|pixels| detail_in(&pixels, 1));
        assert!(chain < one_pass * 0.5, "chain {chain}, one pass {one_pass}");
    }

    // The one pass's disc is fitted to the chain by eye and by this, not derived: change one, this tells
    #[test]
    fn the_chain_and_the_one_pass_blur_alike() {
        let sharp = detail(&both_ways(&Clip::new("Net"), "Net")[0]);
        let measured: Vec<(f32, f32, f32)> = [0.3, 0.6, 1.0]
            .map(|amount| {
                let mut blur = Effect::new(NAME).unwrap();
                blur.params[0].value = amount;
                let clip = Clip { effects: vec![blur], ..Clip::new("Net") };
                let [chain, one_pass] = both_ways(&clip, &format!("Blur-{amount}")).map(|pixels| detail(&pixels));
                (amount, chain, one_pass)
            })
            .to_vec();
        for &(amount, chain, one_pass) in &measured {
            assert!(chain < sharp * 0.9, "the chain at {amount} left {chain} of {sharp}");
            assert!((chain - one_pass).abs() < chain * 0.25, "sharp {sharp}, (amount, chain, one pass) {measured:?}");
        }
    }

    #[test]
    fn no_amount_leaves_the_picture_as_it_was() {
        let mut blur = Effect::new(NAME).unwrap();
        blur.params[0].value = 0.0;
        let [plain, plain_picture] = both_ways(&Clip::new("Net"), "Net");
        let [chain, one_pass] = both_ways(&Clip { effects: vec![blur], ..Clip::new("Net") }, "Blur-0");
        assert_eq!(chain, plain);
        assert_eq!(one_pass, plain_picture);
    }
}
