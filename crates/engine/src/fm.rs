//! FM on the main render as a chain of passes: every line of the picture sent as an FM signal and received
//! again (`effects/fm.wgsl` says how; this chain includes that file, so the lines, the carrier and the rows
//! are one piece of code). It works on a grid of `LINES` lines of `SAMPLES` samples whatever the
//! composition's size, so the look is the same on every output:
//!
//! 1. the picture along every line, into a 32-bit float texture (the sums reach 1024);
//! 2. the running sum along each line, in `DOUBLINGS` passes: pass k adds to each sample the one 2^k before
//!    it (Hillis and Steele), back and forth between two textures;
//! 3. the FM itself, a sample from its running sum and the one before it (Low-pass: the 64 before it);
//! 4. onto the layer: each pixel reads its place along its line.
//!
//! The running sum is doubling passes, not a compute pass (2026-11-18): the engine has no compute pipeline,
//! bind layout or timing for one, and ten passes of half a megapixel, two reads each, are about a tenth of a
//! millisecond; a compute pass would walk each line in order, 512 threads of 1024 steps, no faster for a
//! second kind of pipeline. The float textures are read with the particle state's layout (texel by texel, no
//! filtering: 32-bit floats filter only with an optional feature), as one-layer arrays.
//! Pictures and patch nodes run `effects/fm.wgsl`'s one pass, where a pixel adds up its own line.
//! The chain reads the effect's own values: Carrier `u.p.x`, Depth `u.p.y`, Levels `u.p.z`, Channels `u.p.w`,
//! Rows `u.q[0].x`, Direction `u.q[0].y`, Filter `u.q[0].z`, Negate `u.q[0].w`.

use super::*;
use crate::bloom::{TAPS, TENT};
use crate::frames::PARTICLE_FORMAT;

pub(crate) const NAME: &str = "FM";

/// The grid: the site works at the image's pixels, and 1024 matches its look on a picture about 1000 wide.
const SAMPLES: u32 = 1024;
const LINES: u32 = 512;
/// 2^10 = `SAMPLES`: after these every sample holds the sum from its line's start.
const DOUBLINGS: usize = 10;

/// The passes of the chain: the lines, the doublings, the FM, the combine.
#[cfg(test)]
pub(crate) const PASSES: usize = DOUBLINGS + 3;

pub(crate) fn is_fm(effect: usize) -> bool {
    EFFECTS[effect].name == NAME
}

/// The effect's own WGSL reading the layer through Bloom's `at`.
fn shared_wgsl() -> String {
    let def = EFFECTS.iter().find(|def| def.name == NAME).expect("FM is an effect");
    format!("fn src(uv: vec2f) -> vec3f {{ return at(uv); }}\n{}", def.wgsl)
}

/// The signal along every line. Alpha is the stride the next doubling adds from.
const ALONG: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let to = fm_to_uv(v.uv.x, v.uv.y);
    return vec4f(fm_signal(at(clamp(to, vec2f(0.0), vec2f(1.0))), to), 1.0);
}";

const SUMS: &str = "
@group(2) @binding(0) var sums: texture_2d_array<f32>;";

/// One doubling: each sample and the one `stride` before it. The stride rides in alpha and doubles, so one
/// pipeline does every pass.
const DOUBLE: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let at = vec2i(v.pos.xy);
    let c = textureLoad(sums, at, 0, 0);
    let stride = i32(c.a);
    let back = textureLoad(sums, vec2i(max(at.x - stride, 0), at.y), 0, 0).rgb;
    return vec4f(c.rgb + select(vec3f(0.0), back, at.x >= stride), c.a * 2.0);
}";

/// Each sample received. The filters run forward from 64 samples back, where the slowest has forgotten its
/// start (0.76^64), the same as running from the line's start.
const RECEIVE: &str = "
fn carrier(j: i32, y: i32, omega: f32, maxp: f32, q: f32) -> vec3f {
    return fm_carrier(f32(j), textureLoad(sums, vec2i(j, y), 0, 0).rgb, omega, maxp, q);
}
@fragment fn fs(v: V) -> @location(0) vec4f {
    let n = f32(textureDimensions(sums).x);
    let omega = fm_omega(n);
    let maxp = fm_depth() * omega;
    let q = fm_levels();
    // a line's first sample has none before it: it shows as its second, not as a black or a bright edge
    let x = max(i32(v.pos.x), 1);
    let y = i32(v.pos.y);
    if u.q[0].z < 0.5 {
        return vec4f(fm_plain(abs(carrier(x, y, omega, maxp, q) - carrier(x - 1, y, omega, maxp, q)), omega, maxp), 1.0);
    }
    let a = fm_filters(n);
    let first = max(x - 64, 1);
    var before = carrier(first - 1, y, omega, maxp, q);
    // from the line's start the filters begin as if it had always been at its first sample; from further on
    // at 0, forgotten by the time they reach x
    var y1 = vec3f(0.0);
    if first == 1 { y1 = vec3f(omega) + maxp * (2.0 * textureLoad(sums, vec2i(0, y), 0, 0).rgb - 1.0); }
    var y2 = y1;
    var y3 = y1;
    for (var j = first; j <= x; j++) {
        let m = carrier(j, y, omega, maxp, q);
        y1 = mix(y1, abs(m - before), a.x);
        y2 = mix(y2, y1, a.y);
        y3 = mix(y3, y2, a.z);
        before = m;
    }
    return vec4f(fm_filtered(y3, omega, maxp), 1.0);
}";

/// Onto the layer: each pixel reads its place along its line (its row's middle line with Rows). Alpha passed on.
const COMBINE: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let st = fm_from_uv(v.uv);
    let row = fm_rows(v.uv, st.y);
    let received = textureSampleLevel(low, low_smp, vec2f(st.x, row.x), 0.0).rgb;
    return vec4f(fm_shown(received, row.y), textureSampleLevel(tex, smp, v.uv, 0.0).a);
}";

pub(crate) struct FmPipelines {
    along: wgpu::RenderPipeline,
    double: wgpu::RenderPipeline,
    receive: wgpu::RenderPipeline,
    combine: wgpu::RenderPipeline,
}

impl FmPipelines {
    pub(crate) fn new(
        device: &wgpu::Device,
        source: &wgpu::PipelineLayout,
        below: &wgpu::PipelineLayout,
        state: &wgpu::PipelineLayout,
    ) -> FmPipelines {
        let make =
            |layout, body: String, format| pipeline(device, layout, &shader(device, &format!("{VERTEX}{UNIFORM}{body}")), format, None);
        let shared = shared_wgsl();
        // `fx` in the shared file reads `src`, which the passes on the sums have no picture for
        let no_picture = format!("fn at(uv: vec2f) -> vec3f {{ return vec3f(0.0); }}\n{shared}");
        FmPipelines {
            along: make(source, format!("{TAPS}{shared}{ALONG}"), PARTICLE_FORMAT),
            double: make(state, format!("{SUMS}{DOUBLE}"), PARTICLE_FORMAT),
            receive: make(state, format!("{SUMS}{no_picture}{RECEIVE}"), WORK_FORMAT),
            combine: make(below, format!("{TAPS}{TENT}{shared}{COMBINE}"), WORK_FORMAT),
        }
    }
}

/// The two float textures the sums go back and forth between (each as a view to draw into and bound to be
/// read), and the received picture.
pub(crate) struct Chain {
    sums: [(wgpu::TextureView, wgpu::BindGroup); 2],
    received: (wgpu::TextureView, wgpu::BindGroup),
}

impl Engine {
    fn fm_sums(&self) -> (wgpu::TextureView, wgpu::BindGroup) {
        let (texture, view) = target(&self.device, (SAMPLES, LINES), PARTICLE_FORMAT, "fm sums");
        let layers = texture
            .create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let entries = [wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&layers) }];
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.particle_bind_layout,
            entries: &entries,
        });
        (view, bind)
    }

    /// FM from the picture at `from` into `into`, with the effect's values at `offset`, timed in `slot`
    /// when passes are timed.
    pub(crate) fn encode_fm(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        offset: &[u32],
        (from, into): (Place, Place),
        slot: Option<u32>,
    ) {
        if self.fm.is_none() {
            self.fm = Some(Chain { sums: [self.fm_sums(), self.fm_sums()], received: self.bound_target_of((SAMPLES, LINES)) });
        }
        let (Some(chain), pipelines) = (&self.fm, &self.fm_pipelines) else { unreachable!("made above") };
        // the step's one timing slot spans the chain: its first pass writes the start, the last the end
        let (start, end) = match slot.and_then(|slot| Some(self.timing.as_ref()?.writes(slot))) {
            Some(writes) => (
                Some(wgpu::RenderPassTimestampWrites { end_of_pass_write_index: None, ..writes.clone() }),
                Some(wgpu::RenderPassTimestampWrites { beginning_of_pass_write_index: None, ..writes }),
            ),
            None => (None, None),
        };
        let mut start = start;
        // `reads` in group 1 (a picture) or 2 (the sums), `low` a second picture in group 2
        let mut pass = |target: &wgpu::TextureView,
                        pipeline: &wgpu::RenderPipeline,
                        group: u32,
                        reads: &wgpu::BindGroup,
                        low: Option<&wgpu::BindGroup>,
                        last: bool| {
            let writes = if last { end.clone() } else { start.take() };
            let mut pass = begin_with(encoder, target, Some(wgpu::Color::TRANSPARENT), writes);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &self.uniform.1, offset);
            pass.set_bind_group(group, reads, &[]);
            if let Some(low) = low {
                pass.set_bind_group(2, low, &[]);
            }
            pass.draw(0..3, 0..1);
        };
        let layer = self.bind_at(from);
        pass(&chain.sums[0].0, &pipelines.along, 1, layer, None, false);
        for doubling in 0..DOUBLINGS {
            pass(&chain.sums[1 - doubling % 2].0, &pipelines.double, 2, &chain.sums[doubling % 2].1, None, false);
        }
        pass(&chain.received.0, &pipelines.receive, 2, &chain.sums[DOUBLINGS % 2].1, None, false);
        pass(self.view_at(into), &pipelines.combine, 1, layer, Some(&chain.received.1), true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::neon::tests::{both_ways, mean_light};

    // The one pass adds up 256 samples a line where the chain has 1024: the same picture, coarser
    #[test]
    fn the_chain_and_the_one_pass_light_the_picture_alike() {
        assert_eq!(1 << DOUBLINGS, SAMPLES);
        for (values, name) in [(vec![], "FM"), (vec![0.126, 0.288, 0.337, 1.0, 0.3, 1.0, 1.0, 0.0], "FM-round-low-pass")] {
            let mut effect = Effect::new(NAME).unwrap();
            for (param, value) in effect.params.iter_mut().zip(values) {
                param.value = value;
            }
            let clip = Clip { effects: vec![effect], ..Clip::new("Plasma") };
            let [chain, one_pass] = both_ways(&clip, name).map(|pixels| mean_light(&pixels));
            assert!(chain > 3.0, "{name}: the chain drew nothing: {chain}");
            assert!((chain - one_pass).abs() < chain * 0.25, "{name}: chain {chain}, one pass {one_pass}");
        }
    }
}
