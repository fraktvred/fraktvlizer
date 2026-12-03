//! Track Sparks and Track Field on the main render as a chain of two passes (`effects/track.wgsl` says what they
//! draw; both passes are that file, so the trackers and the drawing are one piece of code):
//!
//! 1. the 32 trackers, worked out once a frame into a 32 × 2 float texture: row 0 a tracker's centre and half
//!    size, row 1 whether it shows and its hold period;
//! 2. the drawing, each pixel reading the 64 texels back.
//!
//! As one pass every pixel works out every tracker, about 700 reads a pixel (17 to 24 ms at 1080p on an M3 Pro
//! in the WebGL prototype; the chain 4 to 6 ms there). Pictures and patch nodes still run the
//! one pass. The two passes take the one pass's code with two of its lines swapped: `track_at` reads the
//! texture, and `track_rows` the layer's height, so lines are one pixel on any output (the one pass has no size
//! to read and draws as at 540 rows). The float texture is read with `textureLoad` on the particle state's bind
//! layout, as FM's sums are (32-bit floats filter only with an optional feature).

use super::*;
use crate::frames::PARTICLE_FORMAT;

pub(crate) const NAMES: [&str; 2] = ["Track Sparks", "Track Field"];

/// The passes of the chain: the trackers, the drawing.
#[cfg(test)]
pub(crate) const PASSES: usize = 2;

/// Must match the loop in `track.wgsl`'s `fx`.
const TRACKERS: u32 = 32;

pub(crate) fn is_track(effect: usize) -> bool {
    NAMES.contains(&EFFECTS[effect].name)
}

const ONE_PASS_ROWS: &str = "fn track_rows() -> f32 { return 540.0; }";
const ROWS: &str = "fn track_rows() -> f32 { return f32(textureDimensions(tex).y) * u.cs; }";
const ONE_PASS_AT: &str = "fn track_at(i: i32) -> Tracker { return track(i); }";
const FOUND: &str = "
@group(2) @binding(0) var trackers: texture_2d_array<f32>;
fn track_at(i: i32) -> Tracker {
    let a = textureLoad(trackers, vec2i(i, 0), 0, 0);
    let b = textureLoad(trackers, vec2i(i, 1), 0, 0);
    return Tracker(a.xy, a.zw, b.x, b.y);
}";
const FIND: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let t = track(i32(v.pos.x));
    return select(vec4f(t.on, t.epoch, 0.0, 0.0), vec4f(t.c, t.half_size), v.pos.y < 1.0);
}";

/// The effect's own WGSL, reading the layer's height.
fn chain_wgsl(name: &str) -> String {
    let def = EFFECTS.iter().find(|def| def.name == name).expect("a Track effect");
    assert!(def.wgsl.contains(ONE_PASS_ROWS) && def.wgsl.contains(ONE_PASS_AT), "track.wgsl's swapped lines changed");
    def.wgsl.replace(ONE_PASS_ROWS, ROWS)
}

pub(crate) struct TrackPipelines {
    /// Per effect, in `NAMES`' order: the trackers, the drawing.
    each: Vec<(wgpu::RenderPipeline, wgpu::RenderPipeline)>,
}

impl TrackPipelines {
    pub(crate) fn new(
        device: &wgpu::Device,
        source: &wgpu::PipelineLayout,
        uniform_bind: &wgpu::BindGroupLayout,
        blit_bind: &wgpu::BindGroupLayout,
        particle_bind: &wgpu::BindGroupLayout,
    ) -> TrackPipelines {
        // the drawing reads the layer in group 1 and the trackers in group 2
        let drawing = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("track drawing"),
            bind_group_layouts: &[Some(uniform_bind), Some(blit_bind), Some(particle_bind)],
            immediate_size: 0,
        });
        let make = |layout, body: String, format| {
            pipeline(device, layout, &shader(device, &format!("{VERTEX}{UNIFORM}{SOURCE}{body}")), format, None)
        };
        let each = NAMES
            .iter()
            .map(|name| {
                let wgsl = chain_wgsl(name);
                (
                    make(source, format!("{wgsl}{FIND}"), PARTICLE_FORMAT),
                    make(&drawing, format!("{}{FOUND}{EFFECT_FRAGMENT}", wgsl.replace(ONE_PASS_AT, "")), WORK_FORMAT),
                )
            })
            .collect();
        TrackPipelines { each }
    }
}

impl Engine {
    /// The trackers' texture, to draw into and bound to be read; the same at every composition size.
    fn track_trackers(&self) -> (wgpu::TextureView, wgpu::BindGroup) {
        let (texture, view) = target(&self.device, (TRACKERS, 2), PARTICLE_FORMAT, "track trackers");
        let layers = texture
            .create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let entries = [wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&layers) }];
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("track trackers"),
            layout: &self.particle_bind_layout,
            entries: &entries,
        });
        (view, bind)
    }

    /// Track `effect` from the layer in `scratch[1 - into]` to `scratch[into]`, with the effect's values at
    /// `offset`, timed in `slot` when passes are timed.
    pub(crate) fn encode_track(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        effect: usize,
        offset: &[u32],
        into: usize,
        slot: Option<u32>,
    ) {
        if self.track.is_none() {
            self.track = Some(self.track_trackers());
        }
        let Some((trackers, found)) = &self.track else { unreachable!("made above") };
        let index = NAMES.iter().position(|name| *name == EFFECTS[effect].name).expect("a Track effect");
        let (find, draw) = &self.track_pipelines.each[index];
        // the step's one timing slot spans the chain: the first pass writes the start, the second the end
        let (start, end) = match slot.and_then(|slot| Some(self.timing.as_ref()?.writes(slot))) {
            Some(writes) => (
                Some(wgpu::RenderPassTimestampWrites { end_of_pass_write_index: None, ..writes.clone() }),
                Some(wgpu::RenderPassTimestampWrites { beginning_of_pass_write_index: None, ..writes }),
            ),
            None => (None, None),
        };
        let layer = &self.scratch[1 - into].1;
        {
            let mut pass = begin_with(encoder, trackers, Some(wgpu::Color::TRANSPARENT), start);
            pass.set_pipeline(find);
            pass.set_bind_group(0, &self.uniform.1, offset);
            pass.set_bind_group(1, layer, &[]);
            pass.draw(0..3, 0..1);
        }
        let mut pass = begin_with(encoder, &self.scratch[into].0, Some(wgpu::Color::TRANSPARENT), end);
        pass.set_pipeline(draw);
        pass.set_bind_group(0, &self.uniform.1, offset);
        pass.set_bind_group(1, layer, &[]);
        pass.set_bind_group(2, found, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::neon::tests::{both_ways, mean_light};

    // The one pass draws its lines as at 540 rows, the chain at the picture's: the same boxes, the light close
    #[test]
    fn the_chain_and_the_one_pass_mark_the_picture_alike() {
        for name in NAMES {
            let clip = Clip { effects: vec![Effect::new(name).unwrap()], ..Clip::new("Rings") };
            let [chain, one_pass] = both_ways(&clip, name).map(|pixels| mean_light(&pixels));
            assert!(chain > 1.0, "{name}: the chain drew nothing: {chain}");
            assert!((chain - one_pass).abs() < chain * 0.25, "{name}: chain {chain}, one pass {one_pass}");
        }
    }
}
