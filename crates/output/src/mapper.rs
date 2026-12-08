//! Draws one screen of a `Setup`: its slices of the composition (warped,
//! colour-corrected, edge-blended), then its masks, then the identify number.
//! Knows nothing about windows; the target is any texture view.
use crate::setup::{Scaling, Screen, Setup, SliceSource};
use crate::shape::{OUTLINE_POINTS, Shape, smooth};
use std::collections::HashMap;
use wgpu::util::DeviceExt;

/// A slice: the vertices come from `Slice::vertices`, already placed on the screen.
const SLICE: &str = "
struct U {
    gain: vec4f,                // rgb gain + brightness
    blend: vec4f,               // left top right bottom
    misc: vec4f,                // contrast gamma test index
    shape: vec4f,               // kind count width height (a quad's sides on the screen, for a run round it)
    points: array<vec4f, HALF>, // outline, two points a vec4f
    light: vec4f,               // picture fill edge (shape effects, written each frame)
    run: vec4f,                 // head length dashes strength: a light running round the outline (Light::run)
    post: vec4f,                // sharp dither: the screen's processing
}
@group(0) @binding(0) var<uniform> u: U;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var smp: sampler;
struct V { @builtin(position) pos: vec4f, @location(0) uv: vec2f, @location(1) st: vec2f }
@vertex fn vs(@location(0) pos: vec2f, @location(1) uv: vec2f, @location(2) st: vec2f) -> V {
    return V(vec4f(pos.x * 2.0 - 1.0, 1.0 - pos.y * 2.0, 0.0, 1.0), uv, st);
}
// How bright the picture is `d` into a blend zone of `width`. Two projectors
// overlapping with mirrored ramps add up to an even picture: the curve sums
// to 1 in light, and the gamma undoes the projector's own response.
fn ramp(d: f32, width: f32) -> f32 {
    if width <= 0.0 { return 1.0; }
    let x = clamp(d / width, 0.0, 1.0);
    let light = select(1.0 - 0.5 * pow(2.0 * (1.0 - x), 2.0), 0.5 * pow(2.0 * x, 2.0), x < 0.5);
    return pow(light, 1.0 / u.misc.y);
}
// How much of a pixel `px` wide a line of half width `w` covers at distance `d`: lines are drawn
// smooth (MSAA smooths only triangle edges), and never thinner than a pixel, so they don't break up.
fn line(d: f32, w: f32, px: f32) -> f32 {
    return clamp((max(w, 0.5 * px) - d) / px + 0.5, 0.0, 1.0);
}
// Alignment grid: 8 by 8 cells, the diagonals, a white border, a colour per slice.
fn pattern(st: vec2f, px: f32) -> vec3f {
    let cell = fract(st * 8.0);
    let grid = line(min(min(cell.x, cell.y), min(1.0 - cell.x, 1.0 - cell.y)) / 8.0, 0.00375, px);
    let cross = line(min(abs(st.x - st.y), abs(st.x + st.y - 1.0)), 0.004, px);
    let border = line(min(min(st.x, st.y), min(1.0 - st.x, 1.0 - st.y)), 0.012, px);
    let base = 0.35 * (0.5 + 0.5 * cos(6.2832 * (u.misc.w * 0.31 + vec3f(0.0, 0.33, 0.67))));
    return mix(base, vec3f(1.0), max(max(grid, cross), border));
}
fn point(i: i32) -> vec2f {
    let pair = u.points[i / 2];
    return select(pair.xy, pair.zw, i % 2 == 1);
}
// Signed distance in (s, t) to the slice's outline (kind 0 quad, 1 ellipse, 2 polygon), negative inside.
fn outline(st: vec2f) -> f32 {
    if u.shape.x < 0.5 { return -min(min(st.x, st.y), min(1.0 - st.x, 1.0 - st.y)); }
    if u.shape.x < 1.5 { return length(st - 0.5) - 0.5; }
    // signed distance to the polygon, as the mask shader does it
    let n = i32(u.shape.y);
    var d = dot(st - point(0), st - point(0));
    var s = 1.0;
    var j = n - 1;
    for (var i = 0; i < n; i++) {
        let a = point(i);
        let e = point(j) - a;
        let w = st - a;
        let b = w - e * clamp(dot(w, e) / max(dot(e, e), 1e-9), 0.0, 1.0);
        d = min(d, dot(b, b));
        let c = vec3<bool>((st.y >= a.y), (st.y < a.y + e.y), (e.x * w.y > e.y * w.x));
        if all(c) || all(!c) { s = -s; }
        j = i;
    }
    return s * sqrt(d);
}
// Where on the outline the point nearest `st` is, 0..1 round from the first corner.
// A quad's sides count at their length on the screen, so a run keeps one speed all round.
fn around(st: vec2f) -> f32 {
    if u.shape.x < 0.5 {
        var d = vec4f(st.y, 1.0 - st.x, 1.0 - st.y, st.x);
        var at = vec4f(st.x, st.y, 1.0 - st.x, 1.0 - st.y);
        let w = max(u.shape.z, 1e-5);
        let h = max(u.shape.w, 1e-5);
        var len = vec4f(w, h, w, h);
        var start = vec4f(0.0, w, w + h, w + w + h);
        var side = 0;
        for (var i = 1; i < 4; i++) { if d[i] < d[side] { side = i; } }
        return (start[side] + at[side] * len[side]) / (2.0 * (w + h));
    }
    if u.shape.x < 1.5 { return fract(atan2(st.y - 0.5, st.x - 0.5) / 6.2832); }
    let n = i32(u.shape.y);
    var best = 1e9;
    var at = 0.0;
    var total = 0.0;
    for (var i = 0; i < n; i++) {
        let a = point(i);
        let e = point((i + 1) % n) - a;
        let w = st - a;
        let k = clamp(dot(w, e) / max(dot(e, e), 1e-9), 0.0, 1.0);
        let d = length(w - e * k);
        if d < best { best = d; at = total + k * length(e); }
        total += length(e);
    }
    return at / max(total, 1e-9);
}
// How lit the outline is at `st` by the running light: a trail behind its head, or dashes.
fn running(st: vec2f) -> f32 {
    if u.run.w <= 0.0 { return 0.0; }
    let pos = around(st);
    if u.run.z > 0.5 { return u.run.w * f32(fract(pos * u.run.z - u.run.x) < abs(u.run.y)); }
    let behind = fract((u.run.x - pos) * sign(u.run.y));
    return u.run.w * max(0.0, 1.0 - behind / abs(u.run.y));
}
// The picture at `uv`, where one screen pixel spans `span` texels of it (`size`). Smooth: four taps
// spread over the span average every texel a pixel covers when the picture is scaled down; at 1:1
// or scaled up they meet in one point, the plain blend. Sharp: the nearest texel.
fn picture(uv: vec2f, span: vec2f, size: vec2f) -> vec3f {
    if u.post.x > 0.5 { return textureSampleLevel(tex, smp, (floor(uv * size) + 0.5) / size, 0.0).rgb; }
    let d = max(span - 1.0, vec2f(0.0)) / (3.0 * size);
    var c = vec3f(0.0);
    for (var i = 0; i < 4; i++) {
        let side = vec2f(f32(i % 2) * 2.0 - 1.0, f32(i / 2) * 2.0 - 1.0);
        c += textureSampleLevel(tex, smp, uv + side * d, 0.0).rgb;
    }
    return c * 0.25;
}
// Fixed noise 0..1 per screen pixel.
fn noise(p: vec2f) -> f32 {
    var h = u32(p.x) * 1973u + u32(p.y) * 9277u;
    h = (h ^ (h >> 15u)) * 0x2c1b3c6du;
    h = (h ^ (h >> 12u)) * 0x297a2d39u;
    h = h ^ (h >> 15u);
    return f32(h) / 4294967295.0;
}
@fragment fn fs(v: V) -> @location(0) vec4f {
    // taken before any branch: derivatives need every pixel of a quad to reach them
    let px = max(length(fwidth(v.st)), 1e-5);
    let size = vec2f(textureDimensions(tex));
    var c = picture(v.uv, fwidth(v.uv) * size, size);
    if u.misc.z > 0.5 { c = pattern(v.st, px); }
    // shape effects: part of the picture, a white fill, a line three pixels wide along the outline
    let edge = outline(v.st);
    c = c * u.light.x + vec3f(u.light.y);
    c = mix(c, vec3f(1.0), max(u.light.z, running(v.st)) * clamp(3.0 - abs(edge) / px, 0.0, 1.0));
    c = ((c - 0.5) * u.misc.x + 0.5) * u.gain.w * u.gain.rgb;
    // dither: triangular noise of one step of the target's bits (DITHER_STEP), so its mean adds nothing;
    // not on black or full white, which would otherwise sparkle with stray pixels a step off
    if u.post.y > 0.5 {
        let n = (noise(v.pos.xy) + noise(v.pos.xy + vec2f(4099.0, 0.0)) - 1.0) * DITHER_STEP;
        c += select(vec3f(0.0), vec3f(n), (c > vec3f(0.0)) & (c < vec3f(1.0)));
    }
    // a quad is cut by its triangles already; the outline only shapes the others
    let inside = select(clamp(0.5 - edge / px, 0.0, 1.0), 1.0, u.shape.x < 0.5);
    let a = ramp(v.st.x, u.blend.x) * ramp(v.st.y, u.blend.y) * ramp(1.0 - v.st.x, u.blend.z) * ramp(1.0 - v.st.y, u.blend.w) * inside;
    // premultiplied: the fade goes to black, or to a slice underneath
    return vec4f(light(c) * a, a);
}";

/// A mask: the alpha it returns is how much of the screen below turns black.
const MASK: &str = "
struct M { info: vec4f, points: array<vec4f, POINTS> }  // count, feather, invert, aspect
@group(0) @binding(0) var<uniform> m: M;
@fragment fn fs(v: V) -> @location(0) vec4f {
    // distances in screen heights, so the soft edge is as wide across as down
    let scale = vec2f(m.info.w, 1.0);
    let p = v.uv * scale;
    let n = i32(m.info.x);
    // signed distance to a polygon (Inigo Quilez), negative inside
    var d = dot(p - m.points[0].xy * scale, p - m.points[0].xy * scale);
    var s = 1.0;
    var j = n - 1;
    for (var i = 0; i < n; i++) {
        let a = m.points[i].xy * scale;
        let e = m.points[j].xy * scale - a;
        let w = p - a;
        let b = w - e * clamp(dot(w, e) / max(dot(e, e), 1e-9), 0.0, 1.0);
        d = min(d, dot(b, b));
        let c = vec3<bool>((p.y >= a.y), (p.y < a.y + e.y), (e.x * w.y > e.y * w.x));  // brackets: a bare < reads as a template
        if all(c) || all(!c) { s = -s; }
        j = i;
    }
    // the soft edge is centred on the outline and at least a pixel wide (MSAA cannot smooth it: the
    // mask is one triangle over the screen); an edge on a pixel boundary stays sharp
    let inside = clamp(0.5 - s * sqrt(d) / max(m.info.y, fwidth(p.y)), 0.0, 1.0);
    return vec4f(0.0, 0.0, 0.0, select(inside, 1.0 - inside, m.info.z > 0.5));
}";

/// The screen's number as a seven-segment digit over a dimmed picture.
const IDENTIFY: &str = "
@group(0) @binding(0) var<uniform> u: vec4f;  // digit, aspect
fn stroke(p: vec2f, a: vec2f, b: vec2f) -> f32 {
    let e = b - a;
    let w = p - a;
    return f32(length(w - e * clamp(dot(w, e) / dot(e, e), 0.0, 1.0)) < 0.07);
}
@fragment fn fs(v: V) -> @location(0) vec4f {
    let p = (v.uv - 0.5) * vec2f(u.y, 1.0) * 2.4;  // the digit is half the screen high
    // segments a to g as x1 y1 x2 y2, and which of them each digit lights (bit 0 is a)
    var segments = array<vec4f, 7>(
        vec4f(-0.3, -0.6, 0.3, -0.6), vec4f(0.3, -0.6, 0.3, 0.0), vec4f(0.3, 0.0, 0.3, 0.6), vec4f(-0.3, 0.6, 0.3, 0.6),
        vec4f(-0.3, 0.0, -0.3, 0.6), vec4f(-0.3, -0.6, -0.3, 0.0), vec4f(-0.3, 0.0, 0.3, 0.0));
    var lit = array<u32, 10>(0x3fu, 0x06u, 0x5bu, 0x4fu, 0x66u, 0x6du, 0x7du, 0x07u, 0x7fu, 0x6fu);
    let bits = lit[u32(u.x) % 10u];
    var on = 0.0;
    for (var i = 0u; i < 7u; i++) {
        if (bits & (1u << i)) != 0u { on = max(on, stroke(p, segments[i].xy, segments[i].zw)); }
    }
    return vec4f(vec3f(on), max(on, 0.6));
}";

/// Edit on output: triangles in straight colour over everything else.
const OVERLAY: &str = "
struct V { @builtin(position) pos: vec4f, @location(0) c: vec4f }
@vertex fn vs(@location(0) pos: vec2f, @location(1) c: vec4f) -> V {
    return V(vec4f(pos.x * 2.0 - 1.0, 1.0 - pos.y * 2.0, 0.0, 1.0), c);
}
@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(light(v.c.rgb), v.c.a); }";

/// What the slice and overlay shaders write, by target: an 8-bit one takes the display-ready
/// values clipped at white; a float one (an HDR window, `Target::pick_format`) wants linear light
/// with 1 as the display's white, so the sRGB curve is undone, extended past 1 for a boosted picture.
const LIGHT_SDR: &str = "
fn light(c: vec3f) -> vec3f { return clamp(c, vec3f(0.0), vec3f(1.0)); }";
const LIGHT_HDR: &str = "
fn light(c: vec3f) -> vec3f {
    let k = max(c, vec3f(0.0));
    return select(k / 12.92, pow((k + 0.055) / 1.055, vec3f(2.4)), k > vec3f(0.04045));
}";

/// Where `light` (then `run`) starts in the slice uniform: `gain`, `blend`, `misc`, `shape`, then the outline.
const LIGHT_OFFSET: u64 = ((4 + OUTLINE_POINTS / 2) * 16) as u64;

/// Samples per pixel of an antialiased screen: 4 is the count every GPU has for every format a
/// window takes.
const SAMPLES: u32 = 4;

/// One step of what `format` stores, which a dithered screen's noise is: 0 for a float (HDR) window.
fn dither_step(format: wgpu::TextureFormat) -> f32 {
    match format {
        wgpu::TextureFormat::Rgba16Float => 0.0,
        wgpu::TextureFormat::Rgb10a2Unorm => 1.0 / 1023.0,
        _ => 1.0 / 255.0,
    }
}

/// An antialiased screen's multisampled picture: the format and size it was made for, its view.
type Multisampled = (wgpu::TextureFormat, (u32, u32), wgpu::TextureView);

/// What a screen's GPU objects were built from; they are rebuilt when it changes.
type Key = (Screen, bool, (u32, u32));

/// One slice drawn on a screen.
struct BuiltSlice {
    vertices: wgpu::Buffer,
    count: u32,
    /// Its uniform, and the buffer behind it, which the shape effects' light is written into when
    /// it changes; `light` is what it holds now.
    uniform: (wgpu::Buffer, wgpu::BindGroup),
    light: crate::Light,
    source: SliceSource,
    /// Its index among the screen's slices, hidden ones included.
    number: usize,
}

struct Built {
    key: Key,
    slices: Vec<BuiltSlice>,
    masks: Vec<wgpu::BindGroup>,
    identify: wgpu::BindGroup,
}

pub struct Mapper {
    device: wgpu::Device,
    queue: wgpu::Queue,
    uniform_layout: wgpu::BindGroupLayout,
    texture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// For the slice pass (uniform and composition), the full-target passes (uniform only), the overlay (nothing).
    layouts: [wgpu::PipelineLayout; 3],
    /// Slice, mask, identify, overlay, per target format and sample count; built for both sample
    /// counts when a format is first drawn to (`prepare`).
    pipelines: HashMap<(wgpu::TextureFormat, u32), [wgpu::RenderPipeline; 4]>,
    /// Per screen, the multisampled picture an antialiased screen is drawn into and resolved from,
    /// with the format and size it was made for.
    multisampled: Vec<Option<Multisampled>>,
    /// Per screen of the setup.
    built: Vec<Option<Built>>,
    /// Bindings of the pictures slices read (the composition, parts), kept while the same textures
    /// come in, which is until the composition changes size.
    bound: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
    /// GPU time of each screen's pass, by screen, once `time_passes` turned it on (a `Timing`
    /// per screen; the render loop puts every screen's pass in one submission, `draw` submits one alone).
    timing: Option<Vec<engine::Timing>>,
}

impl Mapper {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Mapper {
        let layout = |entries: &[wgpu::BindingType]| {
            let entries: Vec<_> = entries
                .iter()
                .enumerate()
                .map(|(binding, ty)| wgpu::BindGroupLayoutEntry {
                    binding: binding as u32,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: *ty,
                    count: None,
                })
                .collect();
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &entries })
        };
        let uniform_layout = layout(&[wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        }]);
        let texture_layout = layout(&[
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        ]);
        let pipeline_layout = |binds: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: binds, immediate_size: 0 })
        };
        let layouts = [
            pipeline_layout(&[Some(&uniform_layout), Some(&texture_layout)]),
            pipeline_layout(&[Some(&uniform_layout)]),
            pipeline_layout(&[]),
        ];
        // the composition's edge repeats outside it, which only an input selection past the edge shows
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Mapper {
            device,
            queue,
            uniform_layout,
            texture_layout,
            sampler,
            layouts,
            pipelines: HashMap::new(),
            multisampled: Vec::new(),
            built: Vec::new(),
            bound: Vec::new(),
            timing: None,
        }
    }

    /// Time each screen's pass on the GPU from now on, if the device has `TIMESTAMP_QUERY`.
    pub fn time_passes(&mut self) {
        if self.device.features().contains(wgpu::Features::TIMESTAMP_QUERY) {
            self.timing.get_or_insert_with(Vec::new);
        }
    }

    /// The GPU milliseconds of screen `index`'s last pass read back; None while untimed.
    pub fn pass_time(&self, index: usize) -> Option<f32> {
        self.timing.as_ref()?.get(index).filter(|timing| !timing.last.is_empty()).map(|timing| timing.span)
    }

    /// Draw screen `index` of `setup` onto `target`, which is `size` pixels, and `overlay` (Edit on
    /// output) over it. A screen the setup does not have is drawn black. A slice showing a layer or
    /// group alone takes its picture from `sources`; one missing there shows the composition.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        setup: &Setup,
        index: usize,
        composition: &wgpu::TextureView,
        sources_in: &[(SliceSource, &wgpu::TextureView)],
        lights: &[crate::Light],
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        overlay: &[crate::overlay::Vertex],
    ) {
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.encode(&mut encoder, setup, index, composition, sources_in, lights, target, format, size, overlay);
        engine::submit(&self.queue, [encoder.finish()]);
    }

    /// `draw` into `encoder`, which the caller submits.
    #[allow(clippy::too_many_arguments)]
    pub fn encode(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        setup: &Setup,
        index: usize,
        composition: &wgpu::TextureView,
        sources_in: &[(SliceSource, &wgpu::TextureView)],
        lights: &[crate::Light],
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        overlay: &[crate::overlay::Vertex],
    ) {
        if self.built.len() <= index {
            self.built.resize_with(index + 1, || None);
        }
        match setup.screens.get(index) {
            Some(screen) => {
                // compared in place: a clone of the screen every frame only to compare it is waste
                let same = |built: &Built| built.key.0 == *screen && (built.key.1, built.key.2) == (setup.test_pattern, size);
                if !self.built[index].as_ref().is_some_and(same) {
                    self.built[index] = Some(self.build((screen.clone(), setup.test_pattern, size), index));
                }
            }
            None => self.built[index] = None,
        }
        let antialias = setup.screens.get(index).is_some_and(|screen| screen.antialias) && self.antialiases(format);
        let samples = if antialias { SAMPLES } else { 1 };
        self.prepare(format);
        // an antialiased screen draws into a multisampled picture of its size, resolved into the target
        if self.multisampled.len() <= index {
            self.multisampled.resize_with(index + 1, || None);
        }
        let multisampled = &mut self.multisampled[index];
        if !antialias {
            *multisampled = None;
        } else if multisampled.as_ref().is_none_or(|(made, at, _)| (*made, *at) != (format, size)) {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("antialiased screen"),
                size: wgpu::Extent3d { width: size.0.max(1), height: size.1.max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: SAMPLES,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            *multisampled = Some((format, size, texture.create_view(&Default::default())));
        }
        let (view, resolve_target) = match &self.multisampled[index] {
            Some((_, _, samples)) => (samples, Some(target)),
            None => (target, None),
        };
        let [slice_pipeline, mask_pipeline, identify_pipeline, overlay_pipeline] = &self.pipelines[&(format, samples)];
        // the shape effects' light can change every frame, so it is written into the built uniforms, not part of
        // their key; only when it changed, since every write costs wgpu a staging buffer
        if let Some(built) = &mut self.built[index] {
            for slice in &mut built.slices {
                let light = lights.get(slice.number).copied().unwrap_or(crate::UNTOUCHED);
                if light == slice.light {
                    continue;
                }
                slice.light = light;
                let bytes: Vec<u8> = light.uniform().iter().flat_map(|v| v.to_ne_bytes()).collect();
                self.queue.write_buffer(&slice.uniform.0, LIGHT_OFFSET, &bytes);
            }
        }
        let overlay = (!overlay.is_empty()).then(|| {
            let bytes: Vec<u8> = overlay.iter().flatten().flat_map(|v| v.to_ne_bytes()).collect();
            (
                self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: None,
                    contents: &bytes,
                    usage: wgpu::BufferUsages::VERTEX,
                }),
                overlay.len() as u32,
            )
        });
        let bound = &mut self.bound;
        let mut bind = |view: &wgpu::TextureView| {
            if let Some((_, bind)) = bound.iter().find(|(seen, _)| seen == view) {
                return bind.clone();
            }
            let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.texture_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            });
            bound.push((view.clone(), bind.clone()));
            bind
        };
        let composition_bind = bind(composition);
        let sources: Vec<(SliceSource, wgpu::BindGroup)> = sources_in.iter().map(|(source, view)| (*source, bind(view))).collect();
        self.bound.retain(|(view, _)| view == composition || sources_in.iter().any(|(_, seen)| *seen == view));
        let composition = composition_bind;
        let picture = |source: &SliceSource| sources.iter().find(|(s, _)| s == source).map_or(&composition, |(_, bind)| bind);
        let timing = self.timing.as_mut().map(|timings| {
            while timings.len() <= index {
                timings.push(engine::Timing::new(&self.device, &self.queue));
            }
            let timing = &mut timings[index];
            timing.begin_frame();
            let slot = timing.pass(|| format!("Output mapping, screen {}", index + 1));
            (timing, slot)
        });
        {
            // named, since wgpu reports a pass's error at the submit, where the backtrace no longer says which pass it was
            let label = format!("screen {} mapping{}", index + 1, if resolve_target.is_some() { ", antialiased" } else { "" });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(&label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target,
                    // the samples are needed only until they are resolved
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: if resolve_target.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: timing.as_ref().and_then(|(timing, slot)| Some(timing.writes((*slot)?))),
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if let Some(built) = &self.built[index] {
                pass.set_pipeline(slice_pipeline);
                for slice in &built.slices {
                    pass.set_bind_group(1, picture(&slice.source), &[]);
                    pass.set_bind_group(0, &slice.uniform.1, &[]);
                    pass.set_vertex_buffer(0, slice.vertices.slice(..));
                    pass.draw(0..slice.count, 0..1);
                }
                pass.set_pipeline(mask_pipeline);
                for mask in &built.masks {
                    pass.set_bind_group(0, mask, &[]);
                    pass.draw(0..3, 0..1);
                }
                if setup.identify {
                    pass.set_pipeline(identify_pipeline);
                    pass.set_bind_group(0, &built.identify, &[]);
                    pass.draw(0..3, 0..1);
                }
            }
            if let Some((vertices, count)) = &overlay {
                pass.set_pipeline(overlay_pipeline);
                pass.set_vertex_buffer(0, vertices.slice(..));
                pass.draw(0..*count, 0..1);
            }
        }
        if let Some((timing, _)) = timing {
            timing.end_frame(encoder);
        }
    }

    /// Whether screens drawn in `format` can be antialiased (`SAMPLES` × MSAA).
    fn antialiases(&self, format: wgpu::TextureFormat) -> bool {
        format.guaranteed_format_features(self.device.features()).flags.sample_count_supported(SAMPLES)
    }

    /// Builds the pipelines for `format` at both sample counts, if they aren't yet. Compiling takes
    /// 55 to 92 ms a shader, so both are built when the format is first drawn to (an output window
    /// opening, HDR switched), never later when a screen's Antialias is switched mid-show.
    fn prepare(&mut self, format: wgpu::TextureFormat) {
        if self.pipelines.contains_key(&(format, 1)) {
            return;
        }
        let light = if format == wgpu::TextureFormat::Rgba16Float { LIGHT_HDR } else { LIGHT_SDR };
        let shader = |source: String| {
            self.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(source.into()) })
        };
        let shaders = [
            shader(format!(
                "{}{light}",
                SLICE.replace("HALF", &(OUTLINE_POINTS / 2).to_string()).replace("DITHER_STEP", &format!("{:?}", dither_step(format)))
            )),
            shader(format!("{}{}", engine::VERTEX, MASK.replace("POINTS", &OUTLINE_POINTS.to_string()))),
            shader(format!("{}{IDENTIFY}", engine::VERTEX)),
            shader(format!("{OVERLAY}{light}")),
        ];
        let pipeline = |samples: u32, shader: usize, layout: usize, blend, buffers: &[Option<wgpu::VertexBufferLayout>]| {
            pipeline(&self.device, &self.layouts[layout], &shaders[shader], format, samples, blend, buffers)
        };
        let slice_vertices = wgpu::VertexBufferLayout {
            array_stride: 24,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x2],
        };
        // a mask scales what is there towards black by its alpha
        let darken = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let overlay_vertices = wgpu::VertexBufferLayout {
            array_stride: 24,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4],
        };
        for samples in [1, SAMPLES] {
            if samples > 1 && !self.antialiases(format) {
                continue;
            }
            let pipelines = [
                pipeline(samples, 0, 0, wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING, &[Some(slice_vertices.clone())]),
                pipeline(samples, 1, 1, wgpu::BlendState { color: darken, alpha: darken }, &[]),
                pipeline(samples, 2, 1, wgpu::BlendState::ALPHA_BLENDING, &[]),
                pipeline(samples, 3, 2, wgpu::BlendState::ALPHA_BLENDING, &[Some(overlay_vertices.clone())]),
            ];
            self.pipelines.insert((format, samples), pipelines);
        }
    }

    fn build(&self, key: Key, index: usize) -> Built {
        let (screen, test_pattern, (width, height)) = &key;
        let aspect = *width as f32 / (*height).max(1) as f32;
        let slices = screen
            .slices
            .iter()
            .enumerate()
            .filter(|(_, slice)| !slice.hidden)
            .map(|(number, slice)| {
                let vertices = slice.vertices();
                let bytes: Vec<u8> = vertices.iter().flatten().flat_map(|v| v.to_ne_bytes()).collect();
                let buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: None,
                    contents: &bytes,
                    usage: wgpu::BufferUsages::VERTEX,
                });
                let ([r, g, b], [left, top, right, bottom]) = (slice.gain, slice.blend);
                let test = if *test_pattern { 1.0 } else { 0.0 };
                // in the order of the shader's `U`
                // the quad's mean width and height in screen heights (the mesh's bends left out)
                let [top_left, top_right, bottom_right, bottom_left] = slice.corners.map(|[x, y]| [x * aspect, y]);
                let span = |p: [f32; 2], q: [f32; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
                let width = (span(top_left, top_right) + span(bottom_left, bottom_right)) / 2.0;
                let height = (span(top_left, bottom_left) + span(top_right, bottom_right)) / 2.0;
                let (kind, outline) = match &slice.shape {
                    Shape::Quad => (0.0, Vec::new()),
                    Shape::Ellipse => (1.0, Vec::new()),
                    shape => (2.0, shape.outline()),
                };
                let mut values = vec![
                    r,
                    g,
                    b,
                    slice.brightness,
                    left,
                    top,
                    right,
                    bottom,
                    slice.contrast,
                    slice.gamma.max(0.1),
                    test,
                    number as f32,
                    kind,
                    outline.len() as f32,
                    width,
                    height,
                ];
                values.extend(outline.iter().flatten());
                values.resize(16 + OUTLINE_POINTS * 2, 0.0);
                values.extend(crate::UNTOUCHED.uniform());
                let flag = |on: bool| if on { 1.0 } else { 0.0 };
                values.extend([flag(screen.scaling == Scaling::Sharp), flag(screen.dither), 0.0, 0.0]);
                let uniform = self.uniform_buffer(&values);
                BuiltSlice {
                    vertices: buffer,
                    count: vertices.len() as u32,
                    uniform,
                    light: crate::UNTOUCHED,
                    source: slice.source,
                    number,
                }
            })
            .collect();
        // fewer than three points enclose nothing
        let masks = screen
            .masks
            .iter()
            .filter(|mask| mask.points.len() >= 3)
            .map(|mask| {
                let outline = smooth(&mask.points, &mask.curved, OUTLINE_POINTS);
                let mut values = vec![outline.len() as f32, mask.feather, if mask.invert { 1.0 } else { 0.0 }, aspect];
                values.extend(outline.iter().flat_map(|[x, y]| [*x, *y, 0.0, 0.0]));
                values.resize(4 + OUTLINE_POINTS * 4, 0.0);
                self.uniform(&values)
            })
            .collect();
        let identify = self.uniform(&[(index + 1) as f32, aspect, 0.0, 0.0]);
        Built { key, slices, masks, identify }
    }

    /// A uniform buffer holding `values`, bound.
    fn uniform(&self, values: &[f32]) -> wgpu::BindGroup {
        self.uniform_buffer(values).1
    }

    /// A uniform buffer holding `values` that can be written again, and its binding.
    fn uniform_buffer(&self, values: &[f32]) -> (wgpu::Buffer, wgpu::BindGroup) {
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_ne_bytes()).collect();
        let buffer = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents: &bytes,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.uniform_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
        });
        (buffer, bind)
    }
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    samples: u32,
    blend: wgpu::BlendState,
    buffers: &[Option<wgpu::VertexBufferLayout>],
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: Some(layout),
        vertex: wgpu::VertexState { module, entry_point: Some("vs"), compilation_options: Default::default(), buffers },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend: Some(blend), write_mask: wgpu::ColorWrites::ALL })],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
        multiview_mask: None,
        cache: None,
    })
}
