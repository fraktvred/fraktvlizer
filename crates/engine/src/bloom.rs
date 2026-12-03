//! Bloom on the main render as a chain of small passes: the bright parts filtered down in halves, then
//! added back up with a tent filter, then onto the picture. Each tap of a smaller level stands for an area,
//! so the halo is smooth (no stepped copies, no grain) and cheaper than the single pass (4K median 2.3 ms,
//! was 11 ms; 2026-11-16). Pictures (thumbnails, Jam tiles) and patch nodes keep `effects/bloom.wgsl`'s one
//! pass: an atlas cell and a patch are one pass each, and at their size its grain does not show.
//! The chain reads the effect's own values: Amount `u.p.x`, Threshold `u.p.y`, Size `u.p.z`.

use super::*;

pub(crate) const NAME: &str = "Bloom";

/// The coarsest level is about this many pixels tall, so the halo has the same size in the picture at
/// any composition height.
const SMALLEST: u32 = 16;

pub(crate) fn is_bloom(effect: usize) -> bool {
    EFFECTS[effect].name == NAME
}

/// How many halvings fit above `SMALLEST` rows: 5 at 720, 6 at 1080, 7 at 2160.
fn levels(height: u32) -> usize {
    ((height / SMALLEST).max(2).ilog2() as usize).clamp(1, 8)
}

/// The passes of the chain at a composition `height` rows tall: each level down, each but the smallest
/// back up, and the combine.
#[cfg(test)]
pub(crate) fn passes(height: u32) -> usize {
    2 * levels(height)
}

pub(crate) const TAPS: &str = "
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var smp: sampler;
fn at(uv: vec2f) -> vec3f { return textureSampleLevel(tex, smp, uv, 0.0).rgb; }
// the light above the threshold, scaled so Threshold leaves the glow as strong (as the one pass's)
fn bright(c: vec3f) -> vec3f { return max(c - u.p.y, vec3f(0.0)) / max(1.0 - u.p.y, 0.05); }
// 13 taps over 4×4 texels of the level above, weighted so each counts once (Jimenez, Call of Duty: AW):
// a box filter that does not alias thin bright lines into flicker
fn down(uv: vec2f, first: bool) -> vec3f {
    let t = 1.0 / vec2f(textureDimensions(tex));
    var offsets = array<vec2f, 13>(
        vec2f(0.0, 0.0), vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(-1.0, 1.0), vec2f(1.0, 1.0),
        vec2f(-2.0, -2.0), vec2f(0.0, -2.0), vec2f(2.0, -2.0), vec2f(-2.0, 0.0),
        vec2f(2.0, 0.0), vec2f(-2.0, 2.0), vec2f(0.0, 2.0), vec2f(2.0, 2.0));
    var weights = array<f32, 13>(0.125, 0.125, 0.125, 0.125, 0.125,
        0.03125, 0.0625, 0.03125, 0.0625, 0.0625, 0.03125, 0.0625, 0.03125);
    var sum = vec3f(0.0);
    for (var i = 0; i < 13; i++) {
        var c = at(uv + offsets[i] * t);
        if (first) { c = bright(c); }
        sum = sum + c * weights[i];
    }
    return sum;
}";

/// The level below, scaled up with a 3×3 tent: smooth where a plain linear scale shows its texels.
pub(crate) const TENT: &str = "
@group(2) @binding(0) var low: texture_2d<f32>;
@group(2) @binding(1) var low_smp: sampler;
fn tent(uv: vec2f) -> vec3f {
    let t = 1.0 / vec2f(textureDimensions(low));
    var sum = vec3f(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let w = f32((2 - abs(x)) * (2 - abs(y)));
            sum = sum + textureSampleLevel(low, low_smp, uv + vec2f(f32(x), f32(y)) * t, 0.0).rgb * w;
        }
    }
    return sum / 16.0;
}
// how much of the wider levels reaches the picture: Size 0 a tight glow, 1 a wide one. Curve and the
// 3.5 in COMBINE fitted to the one pass's light on Tunnel lines at Sizes 0.1, 0.5, 0.9 (within ~10%)
fn spread() -> f32 { return mix(0.3, 0.97, pow(u.p.z, 0.35)); }";

const DOWN_FIRST: &str = "@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(down(v.uv, true), 1.0); }";
const DOWN: &str = "@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(down(v.uv, false), 1.0); }";
const UP: &str = "@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(mix(at(v.uv), tent(v.uv), spread()), 1.0); }";
/// As `EFFECT_FRAGMENT` and the one pass: clipped at white unless the picture was brighter,
/// its light kept over see-through parts (`LIT_OVER`).
/// The half-size glow is already smooth, so one linear sample scales it up (a tent here cost 1.5 ms at 4K).
const COMBINE: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let s = textureSampleLevel(tex, smp, v.uv, 0.0);
    let c = s.rgb + textureSampleLevel(low, low_smp, v.uv, 0.0).rgb * u.p.x * 3.5;
    return lit_over(s, clamp(c, vec3f(0.0), max(vec3f(1.0), s.rgb)));
}";

pub(crate) struct BloomPipelines {
    down_first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    combine: wgpu::RenderPipeline,
}

impl BloomPipelines {
    pub(crate) fn new(device: &wgpu::Device, source: &wgpu::PipelineLayout, below: &wgpu::PipelineLayout) -> BloomPipelines {
        let make = |layout, fragment: &str, tent: &str| {
            pipeline(device, layout, &shader(device, &format!("{VERTEX}{UNIFORM}{TAPS}{tent}{fragment}")), WORK_FORMAT, None)
        };
        BloomPipelines {
            down_first: make(source, DOWN_FIRST, ""),
            down: make(source, DOWN, ""),
            up: make(below, UP, TENT),
            combine: make(below, COMBINE, &format!("{TENT}{LIT_OVER}")),
        }
    }
}

/// The levels, each half the one above: `down[0]` is half the composition. `up[k]` holds `down[k]` with
/// the wider levels added; the smallest needs none, so `up` is one shorter.
pub(crate) struct Chain {
    down: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
    up: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
}

impl Engine {
    /// Bloom from the picture at `from` into `into`, with the effect's values at `offset`, timed in `slot`
    /// when passes are timed.
    pub(crate) fn encode_bloom(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        offset: &[u32],
        (from, into): (Place, Place),
        slot: Option<u32>,
    ) {
        if self.bloom.is_none() {
            let mut sizes = vec![half_of(self.size)];
            for _ in 1..levels(self.size.1) {
                sizes.push(half_of(*sizes.last().expect("starts with one")));
            }
            let down = sizes.iter().map(|size| self.bound_target_of(*size)).collect();
            let up = sizes[..sizes.len() - 1].iter().map(|size| self.bound_target_of(*size)).collect();
            self.bloom = Some(Chain { down, up });
        }
        let (Some(chain), pipelines) = (&self.bloom, &self.bloom_pipelines) else { unreachable!("made above") };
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
        pass(&chain.down[0].0, &pipelines.down_first, self.bind_at(from), None, false);
        for level in 1..chain.down.len() {
            pass(&chain.down[level].0, &pipelines.down, &chain.down[level - 1].1, None, false);
        }
        for level in (0..chain.up.len()).rev() {
            let below = chain.up.get(level + 1).unwrap_or(&chain.down[level + 1]);
            pass(&chain.up[level].0, &pipelines.up, &chain.down[level].1, Some(&below.1), false);
        }
        let glow = chain.up.first().unwrap_or(&chain.down[0]);
        pass(self.view_at(into), &pipelines.combine, self.bind_at(from), Some(&glow.1), true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smallest_level_is_about_the_same_height_at_any_size() {
        assert_eq!(levels(720), 5);
        assert_eq!(levels(1080), 6);
        assert_eq!(levels(2160), 7);
        assert_eq!(levels(1), 1);
        assert!(EFFECTS.iter().any(|def| def.name == NAME));
    }
}
