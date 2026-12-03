//! Star flare on the main render as a chain of small passes, like `bloom.rs`: the bright spots found at
//! half size, filtered down to a quarter (Bloom's filter), streaked along each line of the star at that
//! size, and added onto the picture. At a quarter a small spot covers a texel or two and the streak takes
//! a tap per texel, so its arms are continuous; the one pass at full size skips most of a small spot's
//! pixels and draws its arms as grain. Pictures and patch nodes keep `effects/star_flare.wgsl`'s one pass.
//! The chain reads the effect's own values: Amount `u.p.x`, Threshold `u.p.y`, Length `u.p.z`, Points
//! `u.p.w`, Angle `u.q[0].x`, Kick `u.q[0].y`; the arm's fall-off and gain match the one pass's.

use super::*;
use crate::bloom::{TAPS, TENT};

pub(crate) const NAME: &str = "Star flare";

/// The most lines through a spot (8 points); a pass whose line Points leaves out passes the sum on.
const LINES: usize = 4;

/// The passes of the chain: the spots at half size, down to a quarter, a streak per line, the combine.
#[cfg(test)]
pub(crate) const PASSES: usize = 3 + LINES;

pub(crate) fn is_star(effect: usize) -> bool {
    EFFECTS[effect].name == NAME
}

/// Line `DIR` of the star through every bright texel within reach, both ways, added to the lines before it
/// (in `low`; line 0 has none).
const STREAK: &str = "
fn streak(uv: vec2f) -> vec3f {
    // 2 + floor(p * 2 + 0.5), as the one pass
    let lines = 2.0 + floor(u.p.w * 2.0 + 0.5);
    if DIR >= lines { return vec3f(0.0); }
    let kick = exp(-fract(u.beat) * 5.0);
    let reach = mix(0.02, 0.45, u.p.z) * (1.0 + u.q[0].y * kick);
    let a = (u.q[0].x + DIR) * 3.14159265 / lines;
    let along = vec2f(cos(a), sin(a)) * reach / vec2f(u.aspect, 1.0);
    // a tap per texel of the arm, so no step skips a spot
    let n = clamp(ceil(length(along * vec2f(textureDimensions(tex)))), 4.0, 160.0);
    var sum = vec3f(0.0);
    for (var i = 0; i < 160; i++) {
        if f32(i) >= n { break; }
        let x = (f32(i) + 0.5) / n;
        // the one pass's star_arm at the same distance (its taps sit at x², these evenly)
        let r = x * reach;
        let w = 10.0 / (r + 0.01) * (1.0 - sqrt(x)) * (1.0 - sqrt(x)) * reach / n;
        sum += (at(uv + along * x) + at(uv - along * x)) * w;
    }
    return sum;
}
@fragment fn fs(v: V) -> @location(0) vec4f {
    let before = select(textureSampleLevel(low, low_smp, v.uv, 0.0).rgb, vec3f(0.0), DIR < 0.5);
    return vec4f(before + streak(v.uv), 1.0);
}";

/// As Bloom's: clipped at white unless the picture was brighter,
/// its light kept over see-through parts (`LIT_OVER`). 2 is the one pass's gain.
const COMBINE: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let s = textureSampleLevel(tex, smp, v.uv, 0.0);
    let c = s.rgb + textureSampleLevel(low, low_smp, v.uv, 0.0).rgb * u.p.x * 2.0;
    return lit_over(s, clamp(c, vec3f(0.0), max(vec3f(1.0), s.rgb)));
}";

/// The light of spots and line crossings alone, at half size: the one pass's `star_spot`, which says why
/// (lines and broad areas give nothing). Change both together.
const SPOTS: &str = "
fn spot(uv: vec2f) -> vec3f {
    let c = at(uv);
    let d = 0.015 / vec2f(u.aspect, 1.0);
    let luma = vec3f(0.2126, 0.7152, 0.0722);
    var lit = vec4f(0.0);
    for (var k = 0; k < 4; k++) {
        let a = f32(k) * 0.78539816;
        let off = vec2f(cos(a), sin(a)) * d;
        lit[k] = dot(min(at(uv + off), at(uv - off)), luma);
    }
    let hi = max(lit.x, lit.y);
    let lo = min(lit.x, lit.y);
    let hi2 = max(lit.z, lit.w);
    let lo2 = min(lit.z, lit.w);
    let most = max(hi, hi2);
    let second = max(min(hi, hi2), max(lo, lo2));
    let third = min(min(hi, hi2), max(lo, lo2));
    let own = dot(c, luma);
    let keep = clamp((max(own - most, 0.0) + max(second - third, 0.0)) / max(own, 0.001), 0.0, 1.0);
    return bright(c * keep);
}
@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(spot(v.uv), 1.0); }";
const DOWN: &str = "@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(down(v.uv, false), 1.0); }";

pub(crate) struct StarPipelines {
    down_first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    streaks: Vec<wgpu::RenderPipeline>,
    combine: wgpu::RenderPipeline,
}

impl StarPipelines {
    pub(crate) fn new(device: &wgpu::Device, source: &wgpu::PipelineLayout, below: &wgpu::PipelineLayout) -> StarPipelines {
        let make = |layout, fragment: &str| {
            pipeline(device, layout, &shader(device, &format!("{VERTEX}{UNIFORM}{TAPS}{fragment}")), WORK_FORMAT, None)
        };
        StarPipelines {
            down_first: make(source, SPOTS),
            down: make(source, DOWN),
            streaks: (0..LINES).map(|line| make(below, &format!("{TENT}\nconst DIR: f32 = {line}.0;{STREAK}"))).collect(),
            combine: make(below, &format!("{TENT}{LIT_OVER}{COMBINE}")),
        }
    }
}

/// The bright parts at half and at a quarter of the composition, and two quarter-size sums the lines
/// are added into in turn.
pub(crate) struct Chain {
    half: (wgpu::TextureView, wgpu::BindGroup),
    quarter: (wgpu::TextureView, wgpu::BindGroup),
    sums: [(wgpu::TextureView, wgpu::BindGroup); 2],
}

impl Engine {
    /// Star flare from the picture at `from` into `into`, with the effect's values at `offset`, timed in
    /// `slot` when passes are timed.
    pub(crate) fn encode_star(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        offset: &[u32],
        (from, into): (Place, Place),
        slot: Option<u32>,
    ) {
        if self.star.is_none() {
            let quarter = half_of(half_of(self.size));
            self.star = Some(Chain {
                half: self.bound_target_of(half_of(self.size)),
                quarter: self.bound_target_of(quarter),
                sums: [self.bound_target_of(quarter), self.bound_target_of(quarter)],
            });
        }
        let (Some(chain), pipelines) = (&self.star, &self.star_pipelines) else { unreachable!("made above") };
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
        pass(&chain.half.0, &pipelines.down_first, self.bind_at(from), None, false);
        pass(&chain.quarter.0, &pipelines.down, &chain.half.1, None, false);
        // line k adds itself to the sum line k - 1 left in the other texture (line 0 ignores it)
        for (line, streak) in pipelines.streaks.iter().enumerate() {
            pass(&chain.sums[line % 2].0, streak, &chain.quarter.1, Some(&chain.sums[1 - line % 2].1), false);
        }
        let sum = &chain.sums[(LINES - 1) % 2];
        pass(self.view_at(into), &pipelines.combine, self.bind_at(from), Some(&sum.1), true);
    }
}
