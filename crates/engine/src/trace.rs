//! Scope trace on the main render: one beam drawing the outlines of the picture coming in (`effects/scope_trace.wgsl`
//! says what it shows; prototype in the session's `generator-ideas.html`). Per clip slot:
//!
//! 1. now and then the layer is drawn into a small copy (`SMALL`) and copied into a buffer, which is mapped once
//!    the frame is submitted (a `completion::Ring` of one) and read a frame or two later, never waited for;
//! 2. the CPU finds the outlines in it (`outline`): marching squares, chains joined nearest first into one
//!    path, uploaded as points into a float texture, but only when the pen starts a new round, so its head never jumps;
//! 3. the pen: the phosphor (at the layer's size) is dimmed by the trail, then the pen's stretch of the path drawn
//!    onto it brightest-wins (a tube keeps what it lit, it does not add up);
//! 4. the effect's own pass with `trace_drawn` reading the phosphor and `trace_head` the head (`chain_wgsl`).
//!
//! Pictures run the chain as well, per picture slot (`render_pictures`), so a Jam tile looks as the output will;
//! only patch nodes run the one pass, which glows every outline at once.

use super::*;
use crate::completion::Ring as Reads;
use crate::frames::PARTICLE_FORMAT;

pub(crate) const NAME: &str = "Scope trace";

/// The passes of the chain on a frame that also takes a copy: the copy, the pen, the effect.
#[cfg(test)]
pub(crate) const PASSES: usize = 3;

/// The small copy the outlines are found in: rows of 320 × 4 bytes, a whole number of the 256 a copy needs.
const SMALL: (u32, u32) = (320, 180);
/// Points a path holds at most, and the width of the texture holding them: rows 0..16 the points (x, y in uv,
/// z 1 where the beam jumps to the next outline), rows 16..32 their colours.
const MOST_POINTS: usize = 16384;
const PATH_WIDTH: u32 = 1024;
const PATH_ROWS: u32 = (MOST_POINTS as u32).div_ceil(PATH_WIDTH);
/// Outlines kept at most, the longest: the nearest-first join is quadratic in them, and a noisy picture has thousands.
const MOST_CHAINS: usize = 600;

/// Seconds a path waiting for the pen's next round is kept before it is found again.
const NEXT_FRESH: f32 = 0.5;

/// A beam path's points (x, y in uv, z 1 where it jumps) and their colours (`outline`).
type Path = (Vec<[f32; 3]>, Vec<[f32; 3]>);

pub(crate) fn is_trace(effect: usize) -> bool {
    EFFECTS[effect].name == NAME
}

/// Level 0..1 as the brightness the outline follows (`trace_level` in the WGSL).
fn level(value: f32) -> f32 {
    0.08 + 0.84 * value
}

/// Beats a round of the pen takes, from Draw: in_bars(exp2(3 - floor(p * 5 + 0.5))), 2 bars to a quarter beat
/// (`trace_beats`; user, 2026-11-30: 8 bars to a beat went round in slow motion).
fn beats(draw: f32) -> f32 {
    let n = (3.0 - (draw.clamp(0.0, 1.0) * 5.0 + 0.5).floor()).exp2();
    if n >= 4.0 { n * 0.25 * crate::beats_per_bar() } else { n }
}

const ONE_PASS_DRAWN: &str = "fn trace_drawn(uv: vec2f) -> vec4f {";
const ONE_PASS_HEAD: &str = "fn trace_head() -> vec3f { return vec3f(0.0); }";
const CHAIN_DRAWN: &str = "
@group(2) @binding(0) var hist: texture_2d_array<f32>;
@group(2) @binding(1) var hist_smp: sampler;
fn trace_drawn(uv: vec2f) -> vec4f { return textureSampleLevel(hist, hist_smp, uv, 0, 0.0); }
fn trace_head() -> vec3f { return u.last.xyz; }
fn trace_one_pass(uv: vec2f) -> vec4f {";

/// The effect's WGSL with the phosphor and the head read: the one pass's outline is kept but unused.
fn chain_wgsl() -> String {
    let def = EFFECTS.iter().find(|def| def.name == NAME).expect("Scope trace is an effect");
    assert!(def.wgsl.contains(ONE_PASS_DRAWN) && def.wgsl.contains(ONE_PASS_HEAD), "scope_trace.wgsl's swapped lines changed");
    def.wgsl.replace(ONE_PASS_HEAD, "").replace(ONE_PASS_DRAWN, CHAIN_DRAWN)
}

/// The pen: one quad per segment of the path, the pen's stretch of it lit, the rest off screen.
const PEN: &str = "
@group(1) @binding(0) var path: texture_2d_array<f32>;
fn trace_point(k: i32) -> vec4f { return textureLoad(path, vec2i(k % 1024, k / 1024), 0, 0); }
fn trace_colour(k: i32) -> vec4f { return textureLoad(path, vec2i(k % 1024, 16 + k / 1024), 0, 0); }
// Draw: in_bars(exp2(3 - floor(p * 5 + 0.5))) beats a round (`trace::beats`)
fn trace_beats() -> f32 { return in_bars(exp2(3.0 -floor(u.p.y * 5.0 + 0.5))); }
struct PenV {
    @builtin(position) pos: vec4f,
    @location(0) at: vec2f,
    @location(1) @interpolate(flat) a: vec2f,
    @location(2) @interpolate(flat) b: vec2f,
    @location(3) @interpolate(flat) lit: f32,
    @location(4) @interpolate(flat) tint: vec3f,
}
// the beam's sigma: a pixel of a 540-line picture, in heights
const SIGMA: f32 = 1.0 / 540.0;
@vertex fn vs(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> PenV {
    let n = i32(u.mode);
    let write = u.p.z;
    // Write 0 draws the whole path; up from there only the stretch behind the head, which goes round once a Draw
    var count = n;
    var first = 0;
    if write > 0.001 {
        count = max(4, i32(floor(f32(n - 1) * (1.0 - 0.98 * write))));
        first = i32(floor(fract(u.beat / trace_beats()) * f32(n))) - count + n;
    }
    if i32(i) >= count || n < 2 {
        return PenV(vec4f(2.0, 2.0, 0.0, 1.0), vec2f(0.0), vec2f(0.0), vec2f(0.0), 0.0, vec3f(0.0));
    }
    let k = (first + i32(i)) % n;
    let k1 = (k + 1) % n;
    let p0 = trace_point(k);
    let p1 = trace_point(k1);
    // in heights: x 0..aspect, y 0..1 down
    let scale = vec2f(u.aspect, 1.0);
    var a = p0.xy * scale;
    var b = p1.xy * scale;
    var dir = select(vec2f(1.0, 0.0), normalize(b - a), length(b - a) > 1e-6);
    var nr = vec2f(-dir.y, dir.x);
    // React: the spectrum makes the drawn line shiver sideways
    let shiver = u.p.w * 6.0 * SIGMA;
    a += nr * shiver * (spectrum(fract(f32(k) * 0.0137)) - 0.3);
    b += nr * shiver * (spectrum(fract(f32(k1) * 0.0137)) - 0.3);
    dir = select(dir, normalize(b - a), length(b - a) > 1e-6);
    nr = vec2f(-dir.y, dir.x);
    let ext = 10.0 * SIGMA;
    var corners = array(vec2f(0.0, -1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0), vec2f(0.0, -1.0), vec2f(1.0, 1.0), vec2f(0.0, 1.0));
    let c = corners[v];
    let at = select(b + dir * ext, a - dir * ext, c.x < 0.5) + nr * ext * c.y;
    let uv = at / scale;
    // a jump to the next outline is a faint fast stroke; the kick burns the line brighter
    let kick = exp(-fract(u.beat) * 6.0);
    let lit = select(1.0, 0.1, p1.z > 0.5) * (1.0 + 0.6 * kick * u.p.w);
    let own = trace_colour(k).rgb;
    let spread = max(u.q[0].z * 2.0 - 1.0, 0.0);
    let tint = mix(wheel(u.q[0].w), own / max(max(own.r, max(own.g, own.b)), 1e-3), spread);
    return PenV(vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0), at, a, b, lit, tint);
}
@fragment fn fs(p: PenV) -> @location(0) vec4f {
    let ab = p.b - p.a;
    let h = clamp(dot(p.at - p.a, ab) / max(dot(ab, ab), 1e-12), 0.0, 1.0);
    let d = length(p.at - p.a - ab * h) / SIGMA;
    let light = p.lit * (exp(-0.5 * d * d) + 0.07 * exp(-d * d / 32.0));
    return vec4f(light * p.tint, light);
}";

/// The layer into the small copy, clipped as 8 bits.
const SMALL_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(clamp(src(v.uv), vec3f(0.0), vec3f(1.0)), 1.0); }";

pub(crate) struct TracePipelines {
    small: wgpu::RenderPipeline,
    pen: wgpu::RenderPipeline,
    show: wgpu::RenderPipeline,
}

impl TracePipelines {
    pub(crate) fn new(
        device: &wgpu::Device,
        source: &wgpu::PipelineLayout,
        uniform_bind: &wgpu::BindGroupLayout,
        blit_bind: &wgpu::BindGroupLayout,
        history_bind: &wgpu::BindGroupLayout,
        particle_bind: &wgpu::BindGroupLayout,
    ) -> TracePipelines {
        let pen_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("trace pen"),
            bind_group_layouts: &[Some(uniform_bind), Some(particle_bind)],
            immediate_size: 0,
        });
        let show_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("trace show"),
            bind_group_layouts: &[Some(uniform_bind), Some(blit_bind), Some(history_bind)],
            immediate_size: 0,
        });
        let brightest = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        TracePipelines {
            small: pipeline(
                device,
                source,
                &shader(device, &format!("{VERTEX}{UNIFORM}{SOURCE}{SMALL_FRAGMENT}")),
                wgpu::TextureFormat::Rgba8Unorm,
                None,
            ),
            pen: pipeline(
                device,
                &pen_layout,
                &shader(device, &format!("{UNIFORM}{PEN}")),
                WORK_FORMAT,
                Some(wgpu::BlendState { color: brightest, alpha: brightest }),
            ),
            show: pipeline(
                device,
                &show_layout,
                &shader(device, &format!("{VERTEX}{UNIFORM}{SOURCE}{EFFECT_FRAGMENT}{}", chain_wgsl())),
                WORK_FORMAT,
                None,
            ),
        }
    }
}

/// One clip slot's trace.
pub(crate) struct Trace {
    small: (wgpu::Texture, wgpu::TextureView),
    /// The small copy's one read: a lost map callback is asked after by the ring, so the trace never freezes.
    read: Reads<(), ()>,
    /// Encode the copy this frame.
    copy_now: bool,
    path: wgpu::Texture,
    path_bind: wgpu::BindGroup,
    /// The path on the GPU, for the head's place.
    points: Vec<[f32; 3]>,
    /// The newest path found and its colours, waiting for the pen's next round.
    next: Option<Path>,
    /// When `next` was found.
    next_at: f32,
    round: f32,
    /// The phosphor at the layer's size, and that size.
    phosphor: Option<(Ring, (u32, u32))>,
    /// The time the pen last drew, for the trail's fade.
    drawn_at: f32,
    pub(crate) seen: Instant,
}

impl Engine {
    fn new_trace(&self) -> Trace {
        let (small_texture, small_view) = target(&self.device, SMALL, wgpu::TextureFormat::Rgba8Unorm, "trace small");
        let path = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("trace path"),
            size: wgpu::Extent3d { width: PATH_WIDTH, height: PATH_ROWS * 2, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: PARTICLE_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let layers =
            path.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let path_bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("trace path"),
            layout: &self.particle_bind_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&layers) }],
        });
        Trace {
            small: (small_texture, small_view),
            read: Reads::new(1),
            copy_now: false,
            path,
            path_bind,
            points: Vec::new(),
            next: None,
            next_at: 0.0,
            round: f32::NAN,
            phosphor: None,
            drawn_at: f32::INFINITY,
            seen: Instant::now(),
        }
    }

    /// The values of a Scope trace's pass at `key` for this frame, after taking in a finished read and starting
    /// the next: the trail's fade, the path's length and the pen's head (`Values::trace`).
    pub(crate) fn trace_values(&mut self, key: FramesKey, values: Values, all: &[f32; MOST_VALUES]) -> Values {
        if !self.traces.contains_key(&key) {
            let trace = self.new_trace();
            self.traces.insert(key, trace);
        }
        let size = self.size;
        let phosphor_wanted = self.traces[&key].phosphor.as_ref().is_none_or(|(_, at)| *at != size);
        let phosphor = phosphor_wanted.then(|| (self.make_ring(1, size, WORK_FORMAT), size));
        let (time, beat) = (values.time(), values.beat());
        let trace = self.traces.get_mut(&key).expect("made above");
        trace.seen = Instant::now();
        if let Some(phosphor) = phosphor {
            (trace.phosphor, trace.drawn_at) = (Some(phosphor), f32::INFINITY);
        }
        let beats = beats(all[1]);
        let round = (beat / beats).floor();
        // a read that cannot be taken leaves the last path playing
        let mut found = None;
        trace.read.take_finished(|pixels, _, ()| found = Some(outline(pixels, level(all[0]), round as i64)));
        if found.is_some() {
            (trace.next, trace.next_at) = (found, time);
        }
        if trace.read.free() == 0 {
            // the map's callback comes from a poll; one that does not wait never holds the device for long
            drop(self.device.poll(wgpu::PollType::Poll));
        }
        // Write 0 takes every path it can get; the pen takes one a round, so the waiting one is only kept fresh,
        // which spares the render thread finding outlines every other frame (1 to 3 ms in the dev profile)
        let write = all[2];
        let stale = trace.next.is_none() || time - trace.next_at > NEXT_FRESH || time < trace.next_at;
        if trace.read.free() > 0 && (write <= 0.001 || stale) {
            trace.copy_now = true;
        }
        // a new path only when the pen starts a round (or draws it all at once), so its head never jumps
        if trace.next.is_some() && (trace.points.is_empty() || write <= 0.001 || round != trace.round) {
            let (points, colours) = trace.next.take().expect("checked");
            let mut texels = vec![0.0f32; (PATH_WIDTH * PATH_ROWS * 2 * 4) as usize];
            let half = (PATH_WIDTH * PATH_ROWS * 4) as usize;
            for (index, (point, colour)) in points.iter().zip(&colours).enumerate() {
                texels[index * 4..index * 4 + 3].copy_from_slice(point);
                texels[half + index * 4..half + index * 4 + 3].copy_from_slice(colour);
            }
            self.queue.write_texture(
                trace.path.as_image_copy(),
                bytemuck_floats(&texels),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(PATH_WIDTH * 16), rows_per_image: None },
                trace.path.size(),
            );
            (trace.points, trace.round) = (points, round);
        }
        // the trail: 1.6 · Trail² seconds; a second draw in the same frame (a slice's part) keeps what is there
        let tau = 1.6 * all[4] * all[4];
        let since = time - trace.drawn_at;
        let fade = if since == 0.0 {
            1.0
        } else if tau > 0.004 && since.is_finite() && since > 0.0 {
            (-since / tau).exp()
        } else {
            0.0
        };
        trace.drawn_at = time;
        let n = trace.points.len();
        let head = (write > 0.001 && n >= 2).then(|| {
            let at = trace.points[(((beat / beats).fract() * n as f32) as usize).min(n - 1)];
            [at[0], at[1]]
        });
        values.trace(fade, n, head)
    }

    /// Draw the Scope trace at `key` from the layer in `scratch[1 - into]` to `scratch[into]`, with its values at
    /// `offset`, timed in `slot` when passes are timed.
    pub(crate) fn encode_trace(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        key: &FramesKey,
        offset: &[u32],
        into: usize,
        slot: Option<u32>,
    ) {
        let layer = self.scratch[1 - into].1.clone();
        let Some(phosphor_bind) = self.feed_trace(encoder, key, offset, &layer, slot) else { return };
        let end = slot
            .and_then(|slot| Some(self.timing.as_ref()?.writes(slot)))
            .map(|writes| wgpu::RenderPassTimestampWrites { beginning_of_pass_write_index: None, ..writes });
        let mut pass = begin_over(encoder, &self.scratch[into].0, end);
        pass.set_pipeline(&self.trace_pipelines.show);
        pass.set_bind_group(0, &self.uniform.1, offset);
        pass.set_bind_group(1, &layer, &[]);
        pass.set_bind_group(2, &phosphor_bind, &[]);
        pass.draw(0..3, 0..1);
    }

    /// The Scope trace at `key` before its effect's own pass: the small copy of `layer` when one is due, and the
    /// pen onto the phosphor. Returns the phosphor's bind group for that pass (`show`), None before it has one.
    /// Shared by the output (`encode_trace`) and pictures (`render_pictures`), so a Jam tile draws as the output.
    /// The pen's pass starts the timing `slot` (the effect's pass ends it).
    pub(crate) fn feed_trace(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        key: &FramesKey,
        offset: &[u32],
        layer: &wgpu::BindGroup,
        slot: Option<u32>,
    ) -> Option<wgpu::BindGroup> {
        let start = slot
            .and_then(|slot| Some(self.timing.as_ref()?.writes(slot)))
            .map(|writes| wgpu::RenderPassTimestampWrites { end_of_pass_write_index: None, ..writes });
        let trace = self.traces.get_mut(key)?;
        let device = &self.device;
        let make = || {
            let usage = wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ;
            let size = (SMALL.0 * SMALL.1 * 4) as u64;
            (device.create_buffer(&wgpu::BufferDescriptor { label: Some("trace read"), size, usage, mapped_at_creation: false }), ())
        };
        if std::mem::take(&mut trace.copy_now)
            && let Some(index) = trace.read.claim(|_| true, make)
        {
            {
                let mut pass = begin_over(encoder, &trace.small.1, None);
                pass.set_pipeline(&self.trace_pipelines.small);
                pass.set_bind_group(0, &self.uniform.1, offset);
                pass.set_bind_group(1, layer, &[]);
                pass.draw(0..3, 0..1);
            }
            encoder.copy_texture_to_buffer(
                trace.small.0.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &trace.read.slot(index).buffer,
                    layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SMALL.0 * 4), rows_per_image: None },
                },
                trace.small.0.size(),
            );
            trace.read.fill(index, (), encoder);
        }
        let ((phosphor, phosphor_bind), _) = trace.phosphor.as_ref()?;
        let mut pass = begin_with(encoder, &phosphor[0], None, start);
        // the trail: the master dim's pass scales what is there by `u.opacity`, the fade
        pass.set_pipeline(&self.dim_pipeline);
        pass.set_bind_group(0, &self.uniform.1, offset);
        pass.draw(0..3, 0..1);
        pass.set_pipeline(&self.trace_pipelines.pen);
        pass.set_bind_group(1, &trace.path_bind, &[]);
        pass.draw(0..6, 0..trace.points.len() as u32);
        Some(phosphor_bind.clone())
    }

    /// The Scope trace's own pass, which reads the layer and the phosphor `feed_trace` returned.
    pub(crate) fn trace_show(&self) -> &wgpu::RenderPipeline {
        &self.trace_pipelines.show
    }
}

fn bytemuck_floats(floats: &[f32]) -> &[u8] {
    // SAFETY: f32 has no padding and any byte is a valid u8; the slice covers exactly the floats' bytes
    unsafe { std::slice::from_raw_parts(floats.as_ptr().cast::<u8>(), std::mem::size_of_val(floats)) }
}

/// The outlines of a small RGBA copy (`SMALL`) where its brightness crosses `iso`, as one beam path: marching
/// squares over the picture blurred 3 × 3, the crossings chained, one smoothing pass, then joined nearest first,
/// each closed outline started where the beam already is (the first one moved round by `round`, so the drawing
/// does not always begin in one spot). Points are (x, y, jump) in uv, jump 1 where the beam leaves the last
/// outline; colours the picture's at each point.
pub(crate) fn outline(rgba: &[u8], iso: f32, round: i64) -> Path {
    let (w, h) = (SMALL.0 as usize, SMALL.1 as usize);
    let raw: Vec<f32> =
        rgba.as_chunks::<4>().0.iter().map(|p| (0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32) / 255.0).collect();
    let mut lum = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let (mut sum, mut n) = (0.0, 0.0);
            for yy in y.saturating_sub(1)..(y + 2).min(h) {
                for xx in x.saturating_sub(1)..(x + 2).min(w) {
                    sum += raw[yy * w + xx];
                    n += 1.0;
                }
            }
            lum[y * w + x] = sum / n;
        }
    }
    // a crossing on each edge of the grid: horizontal ones first, then vertical; each linked to at most two
    let vertical = w * h;
    let mut at = vec![[0.0f32; 2]; 2 * w * h];
    let mut links = vec![[usize::MAX; 2]; 2 * w * h];
    let cross = |a: f32, b: f32| ((iso - a) / (b - a)).clamp(0.0, 1.0);
    let link = |links: &mut Vec<[usize; 2]>, e1: usize, e2: usize| {
        for (from, to) in [(e1, e2), (e2, e1)] {
            let slot = if links[from][0] == usize::MAX { 0 } else { 1 };
            links[from][slot] = to;
        }
    };
    for y in 0..h - 1 {
        for x in 0..w - 1 {
            let corner = |x: usize, y: usize| lum[y * w + x];
            let (a, b, c, d) = (corner(x, y), corner(x + 1, y), corner(x + 1, y + 1), corner(x, y + 1));
            let case = (a > iso) as u8 | ((b > iso) as u8) << 1 | ((c > iso) as u8) << 2 | ((d > iso) as u8) << 3;
            if case == 0 || case == 15 {
                continue;
            }
            let mut edge = |id: usize, point: [f32; 2]| {
                at[id] = point;
                id
            };
            let bottom = edge(y * w + x, [x as f32 + cross(a, b), y as f32]);
            let top = edge((y + 1) * w + x, [x as f32 + cross(d, c), (y + 1) as f32]);
            let left = edge(vertical + y * w + x, [x as f32, y as f32 + cross(a, d)]);
            let right = edge(vertical + y * w + x + 1, [(x + 1) as f32, y as f32 + cross(b, c)]);
            match case {
                1 | 14 => link(&mut links, bottom, left),
                2 | 13 => link(&mut links, bottom, right),
                3 | 12 => link(&mut links, left, right),
                4 | 11 => link(&mut links, right, top),
                6 | 9 => link(&mut links, bottom, top),
                7 | 8 => link(&mut links, left, top),
                // a saddle: the middle's brightness says which way the two lines pair
                _ => {
                    let middle = (a + b + c + d) / 4.0 > iso;
                    if (case == 5) == middle {
                        link(&mut links, bottom, right);
                        link(&mut links, left, top);
                    } else {
                        link(&mut links, bottom, left);
                        link(&mut links, right, top);
                    }
                }
            }
        }
    }
    // chains: the open ones from their ends first, then the closed loops
    let mut seen = vec![false; 2 * w * h];
    let mut chains: Vec<(Vec<[f32; 2]>, bool)> = Vec::new();
    let mut walk = |start: usize, seen: &mut Vec<bool>| {
        let mut ids = vec![start];
        seen[start] = true;
        let mut current = start;
        loop {
            let [a, b] = links[current];
            let next = [a, b].into_iter().find(|&id| id != usize::MAX && !seen[id]);
            let Some(next) = next else { break };
            seen[next] = true;
            ids.push(next);
            current = next;
        }
        if ids.len() >= 4 {
            let closed = links[current].contains(&start);
            chains.push((ids.iter().map(|&id| [(at[id][0] + 0.5) / w as f32, (at[id][1] + 0.5) / h as f32]).collect(), closed));
        }
    };
    for id in 0..2 * w * h {
        if !seen[id] && links[id][0] != usize::MAX && links[id][1] == usize::MAX {
            walk(id, &mut seen);
        }
    }
    for id in 0..2 * w * h {
        if !seen[id] && links[id][0] != usize::MAX {
            walk(id, &mut seen);
        }
    }
    if chains.len() > MOST_CHAINS {
        chains.sort_by_key(|(points, _)| std::cmp::Reverse(points.len()));
        chains.truncate(MOST_CHAINS);
    }
    // one smoothing pass (Chaikin): the grid's steps would show as a staircase
    let mut left: Vec<(Vec<[f32; 2]>, bool)> = chains
        .into_iter()
        .map(|(c, closed)| {
            let mut out = vec![c[0]];
            for pair in c.windows(2) {
                let ([ax, ay], [bx, by]) = (pair[0], pair[1]);
                out.push([ax * 0.75 + bx * 0.25, ay * 0.75 + by * 0.25]);
                out.push([ax * 0.25 + bx * 0.75, ay * 0.25 + by * 0.75]);
            }
            out.push(c[c.len() - 1]);
            (out, closed)
        })
        .collect();
    let mut path: Vec<[f32; 3]> = Vec::new();
    let mut beam = [0.5f32, 0.5];
    let far = |p: [f32; 2], beam: [f32; 2]| (p[0] - beam[0]).powi(2) + (p[1] - beam[1]).powi(2);
    while !left.is_empty() && path.len() < MOST_POINTS {
        let (mut best, mut best_far, mut flip) = (0, f32::INFINITY, false);
        for (index, (c, _)) in left.iter().enumerate() {
            for (end, flipped) in [(c[0], false), (c[c.len() - 1], true)] {
                let d = far(end, beam);
                if d < best_far {
                    (best, best_far, flip) = (index, d, flipped);
                }
            }
        }
        let (mut c, closed) = left.swap_remove(best);
        if closed {
            let start = if path.is_empty() {
                ((round as f64 * 0.618034).rem_euclid(1.0) * c.len() as f64) as usize
            } else {
                (0..c.len()).min_by(|&i, &j| far(c[i], beam).total_cmp(&far(c[j], beam))).unwrap_or(0)
            };
            let start = start.min(c.len() - 1);
            c.rotate_left(start);
            c.push(c[0]);
        } else if flip {
            c.reverse();
        }
        path.extend(c.iter().enumerate().map(|(j, p)| [p[0], p[1], if j == 0 { 1.0 } else { 0.0 }]));
        beam = c[c.len() - 1];
    }
    path.truncate(MOST_POINTS);
    let colours = path
        .iter()
        .map(|p| {
            let x = ((p[0] * w as f32) as usize).min(w - 1);
            let y = ((p[1] * h as f32) as usize).min(h - 1);
            let o = (y * w + x) * 4;
            [rgba[o] as f32 / 255.0, rgba[o + 1] as f32 / 255.0, rgba[o + 2] as f32 / 255.0]
        })
        .collect();
    (path, colours)
}

#[cfg(test)]
mod tests {
    use super::*;

    // a white disc on black: one closed outline round it, no point at a corner or off the picture, and the start
    // moves from round to round
    #[test]
    fn a_disc_is_one_closed_outline() {
        let (w, h) = (SMALL.0 as usize, SMALL.1 as usize);
        let mut rgba = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let inside = (x as f32 - 160.0).powi(2) + (y as f32 - 90.0).powi(2) < 50.0f32.powi(2);
                rgba[(y * w + x) * 4..(y * w + x) * 4 + 4].copy_from_slice(&if inside { [255; 4] } else { [0, 0, 0, 255] });
            }
        }
        let (path, colours) = outline(&rgba, 0.5, 0);
        assert_eq!(path.len(), colours.len());
        assert!(path.len() > 100, "{} points", path.len());
        assert_eq!(path.iter().filter(|p| p[2] > 0.5).count(), 1, "one outline, one jump onto it");
        for p in &path {
            let r = ((p[0] - 0.5) * w as f32).hypot((p[1] - 0.5) * h as f32);
            assert!((r - 50.0).abs() < 2.5, "a point {r} from the middle");
        }
        assert_eq!(path.first().map(|p| [p[0], p[1]]), path.last().map(|p| [p[0], p[1]]), "closed");
        assert_ne!(outline(&rgba, 0.5, 1).0[0], path[0], "the start moves round");
        assert!(outline(&vec![0; w * h * 4], 0.5, 0).0.is_empty(), "black has no outline");
    }

    /// `clip` played at 60 frames a second for `frames` frames at 1280 × 720, as the main render draws it.
    /// `FRAKTVLIZER_SHOT=<dir>` saves the last as `<name>.png`.
    fn played(clip: &Clip, frames: usize, name: &str) -> Vec<u8> {
        let crate::Gpu { device, queue, .. } = crate::Gpu::open();
        let mut engine = Engine::new(device, queue, 1280, 720);
        let layer = Layer { clips: vec![Some(clip.clone())], playing: Some(0), ..Layer::new("A", 1) };
        let show = Show { width: 1280, height: 720, layers: vec![layer], ..Show::new() };
        for frame in 0..frames {
            let seconds = 5.0 + frame as f32 / 60.0;
            engine.render(&show, seconds, &Signals { beat: seconds * 2.0, seconds, ..Signals::default() });
            engine.submit();
            let _ = engine.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None });
        }
        let pixels = engine.read_preview();
        if let Some(dir) = std::env::var_os("FRAKTVLIZER_SHOT") {
            save_picture(&std::path::Path::new(&dir).join(format!("{name}.png")), PREVIEW_SIZE, &pixels).unwrap();
        }
        pixels
    }

    // the chain needs a few frames for its first path; then it draws, and draws all of it at Write 0
    #[test]
    fn the_chain_draws_the_outlines() {
        let mut effect = Effect::new(NAME).unwrap();
        let light = |effect: &Effect, name| {
            let clip = Clip { effects: vec![effect.clone()], ..Clip::new("Rings") };
            crate::neon::tests::mean_light(&played(&clip, 40, name))
        };
        let pen = light(&effect, "trace-pen");
        // Write 0 and a short trail, as a vector display
        effect.params[2].value = 0.0;
        effect.params[4].value = 0.2;
        let all = light(&effect, "trace-all");
        assert!(pen > 0.3, "the pen drew nothing: {pen}");
        assert!(all > pen, "all at once {all} is no brighter than the pen {pen}");
    }

    /// What finding the outlines costs the render thread, on a busy picture (noise: thousands of little outlines)
    /// and a plain one (rings). `cargo test --release -p engine --lib outline_cost -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn outline_cost() {
        let (w, h) = (SMALL.0 as usize, SMALL.1 as usize);
        let mut seed = 1u32;
        let noise: Vec<u8> = (0..w * h * 4)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 24) as u8
            })
            .collect();
        let rings: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let r = ((i % w) as f32 - 160.0).hypot((i / w) as f32 - 90.0);
                let v = if (r / 12.0).sin() > 0.0 { 255 } else { 0 };
                [v, v, v, 255]
            })
            .collect();
        for (name, pixels) in [("noise", &noise), ("rings", &rings)] {
            let start = Instant::now();
            let (path, _) = outline(pixels, 0.4, 0);
            println!("{name}: {:.2} ms, {} points", start.elapsed().as_secs_f32() * 1000.0, path.len());
        }
    }

    #[test]
    fn draw_ladder_matches_the_wgsl() {
        assert_eq!(beats(0.0), 2.0 * crate::beats_per_bar());
        assert_eq!(beats(0.5), 1.0);
        assert_eq!(beats(1.0), 0.25);
    }
}
