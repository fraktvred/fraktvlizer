//! The WGSL every pass is built from: the uniform struct and its float offsets, the helpers generators and
//! effects call (`vivid`, `wheel`, `own_ramp`, the tunnel functions...), and each kind of pass's fragment stage.

use super::*;

/// A vertex stage `vs` that covers the whole target with one triangle and
/// hands the fragment stage `V` (uv 0..1, top left origin). Public so the
/// `output` crate's full-target passes share it.
pub const VERTEX: &str = "
struct V { @builtin(position) pos: vec4f, @location(0) uv: vec2f }
@vertex fn vs(@builtin(vertex_index) i: u32) -> V {
    // one triangle covering the whole target
    let p = vec2f(f32(i32(i) / 2) * 4.0 - 1.0, f32(i32(i) % 2) * 4.0 - 1.0);
    return V(vec4f(p, 0.0, 1.0), vec2f(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5));
}";

/// The values every pass gets; `render_with_parts` fills them in this order. All passes of a frame
/// share one buffer, each at its own dynamic offset (`uniform_stride`).
pub(crate) const UNIFORM: &str = "
struct U { time: f32, beat: f32, opacity: f32, mode: f32, p: vec4f, aspect: f32, cx: f32, cy: f32, cs: f32, q: array<vec4f, 32>,
    audio: vec4f, hist: vec4f, last: vec4f, spec: array<vec4f, 16>, own: array<vec4f, 4>, chain: array<vec4f, 28> }
@group(0) @binding(0) var<uniform> u: U;
// The audio's level 0..1 at `x` from 0 (30 Hz) to 1 (15 kHz) on a log scale, between the 64 bins of `Signals::spectrum`.
fn spectrum(x: f32) -> f32 {
    let f = clamp(x, 0.0, 1.0) * 63.0;
    let i = u32(f);
    let j = min(i + 1u, 63u);
    return mix(u.spec[i / 4u][i % 4u], u.spec[j / 4u][j % 4u], fract(f));
}
// Beats in a bar (Settings › Beats per bar), in `u.audio.w`; 4 for a pass given none.
fn bar_beats() -> f32 { return select(4.0, u.audio.w, u.audio.w > 0.5); }
// A step of a beat ladder written for bars of four: 4 beats or more are bars of `bar_beats()`.
fn in_bars(n: f32) -> f32 { return select(n, n * 0.25 * bar_beats(), n >= 4.0); }
// A fully saturated neon colour for `x`, wrapping at 1: cyan, blue, violet, magenta, pink and back. The
// cosine palettes it replaced never took a channel near 0 and came out pastel; yellow and green are
// left out because they read as mud next to the rest on a projector.
fn vivid(x: f32) -> vec3f {
    if (owns()) { return own_loop(x); }
    let h = 0.47 + 0.48 * (0.5 - 0.5 * cos(6.2831853 * x));
    let c = clamp(abs(fract(h + vec3f(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - 3.0) - 1.0, vec3f(0.0), vec3f(1.0));
    return c * c * (3.0 - 2.0 * c);
}
// The clip's or effect's own colours (`Clip::colours`, `Effect::colours`): `u.own[0].w` of them, in
// `u.own[i].rgb`. Without them each look keeps its built-in palette.
fn owns() -> bool { return u.own[0].w > 0.5; }
// The own colours round a loop, wrapping at 1 like `vivid`, each blended smoothly into the next.
fn own_loop(x: f32) -> vec3f {
    let n = u32(clamp(u.own[0].w, 1.0, 4.0));
    let f = fract(x) * f32(n);
    let i = min(u32(f), n - 1u);
    return mix(u.own[i].rgb, u.own[(i + 1u) % n].rgb, smoothstep(0.0, 1.0, fract(f)));
}
// The own colours from the first at 0 to the last at 1, for a palette read by brightness.
fn own_ramp(x: f32) -> vec3f {
    let n = u32(clamp(u.own[0].w, 1.0, 4.0));
    let f = clamp(x, 0.0, 1.0) * f32(n - 1u);
    let i = min(u32(f), max(n, 2u) - 2u);
    return mix(u.own[i].rgb, u.own[min(i + 1u, n - 1u)].rgb, f - f32(i));
}
// A colour wheel for a Hue slider: a rainbow, or the own colours round a loop.
fn wheel(x: f32) -> vec3f {
    if (owns()) { return own_loop(x); }
    return 0.5 + 0.5 * cos(6.2831853 * (x - vec3f(0.0, 0.3333, 0.6667)));
}
// For a loop over lines whose angle grows by the same step each time: `spin(a)` is the cos and sin
// of the first, `spun(s, spin(step))` each next one, two multiply-adds for a cos and a sin a line a
// pixel (Tunnel bend 8.8 ms at 4K so, Strings 6.7, Net 5.4, on the M3). It drifts by about 1e-7 a
// step, far under a pixel over the few hundred steps a loop here takes.
fn spin(a: f32) -> vec2f { return vec2f(cos(a), sin(a)); }
fn spun(s: vec2f, by: vec2f) -> vec2f { return vec2f(s.x * by.x - s.y * by.y, s.y * by.x + s.x * by.y); }
// Bend and Lift curve a tunnel away like a bent pipe: 0.5 straight, 0 or 1 the sharpest turn left or
// right, down or up.
fn tunnel_aim(bend: f32, lift: f32) -> vec2f { return vec2f(bend - 0.5, 0.5 - lift) * vec2f(u.aspect, 1.0) * 2.0; }
// The middle of a bent tunnel's ring of radius r. A ring of radius r is at depth 1 / r; a pipe whose
// centre line drifts by depth squared (a curve, seen from its start) puts that ring's middle at
// `aim / r` on screen, so near rings stay centred and the far end turns out of sight. Deep rings
// then cross nearer ones; `tunnel_bent` shows the nearest, as the pipe's outer wall hides the rest.
// shortcut: rings stay facing the viewer instead of turning with the pipe, upgrade if the walls of
// a sharp bend look too thin
fn tunnel_middle(r: f32, aim: vec2f) -> vec2f { return aim * 0.06 / r; }
// How far `d` is from a ring's middle, measured in a polygon of `sides` (at least 3) with the middle
// of a side straight up: its radius where it touches `d`. A fractional count (a glide, a modulation)
// is the mix of the two whole ones round it, so the shape morphs instead of jumping.
fn tunnel_shape(d: vec2f, sides: f32) -> f32 { return tunnel_polygon(length(d), atan2(d.x, d.y), sides); }
// `tunnel_shape` of the point at `len` and `angle` (`atan2(x, y)`, from straight up towards +x): a point
// turned by `a` is at `angle + a`, so a search over turned rings round one point needs one atan2.
fn tunnel_polygon(len: f32, angle: f32, sides: f32) -> f32 {
    let n = floor(max(sides, 3.0));
    let at = angle + 62.831853;
    let one = abs(fract(at / (6.2831853 / n) + 0.5) - 0.5) * (6.2831853 / n);
    // at rest the count is whole and the second polygon would be mixed away
    let between = max(sides, 3.0) - n;
    if (between == 0.0) { return len * cos(one); }
    let two = abs(fract(at / (6.2831853 / (n + 1.0)) + 0.5) - 0.5) * (6.2831853 / (n + 1.0));
    return len * mix(cos(one), cos(two), between);
}
// The least `tunnel_wall` can be as a share of |d|: a polygon of n sides is between |d| cos(pi / n)
// and |d| (a fractional count is a mix of n and n + 1, never below n's), a round wall |d|.
fn tunnel_least(sides: f32, square: f32) -> f32 { return 1.0 - square * (1.0 - cos(3.14159265 / floor(max(sides, 3.0)))); }
// Whether `d` is outside (or on) the ring of radius r, as `tunnel_wall(...) >= r`. The polygon costs an
// atan2 and two cos, so it is worked out only where |d| and `least` cannot tell: inside when |d| < r,
// outside when |d| least >= r. The searches below ask this dozens of times a pixel, and only the
// steps near the wall fall between (2026-11-17: Sides above Round made a bent Tunnel wrap 4 times as
// costly, 3 ms at 4K on an RTX 3080).
fn tunnel_outside(d: vec2f, r: f32, least: f32, sides: f32, square: f32, twist: f32, hole: f32) -> bool {
    let len = length(d);
    if (len < r) { return false; }
    if (len * least >= r) { return true; }
    return tunnel_wall(d, r, sides, square, twist, hole) >= r;
}
// Screen point `s` relative to the middle of the ring it shows, the wall the eye's ray meets first.
// A ring's shape is mix(round, `tunnel_shape(sides)`, square). Walking from near rings (large, `s`
// inside) inwards, the first ring `s` is not inside is that wall; halving then finds its edge.
// Twist turns each ring of radius r by `twist / tunnel_hole(r, hole)` (its depth), so the walls
// themselves wind round, not only what is drawn on them.
fn tunnel_bent(s: vec2f, aim: vec2f, sides: f32, square: f32, twist: f32, hole: f32) -> vec2f {
    if (aim.x == 0.0 && aim.y == 0.0) { return s; }
    // `s` is inside this ring: its middle is at most 0.06 |aim| out
    var hi = length(s) + length(aim) + 1.0;
    var lo = hi;
    let step = pow(0.0005 / hi, 1.0 / 64.0);
    let least = tunnel_least(sides, square);
    for (var i = 0; i < 64; i++) {
        lo = hi * step;
        if (tunnel_outside(s - tunnel_middle(lo, aim), lo, least, sides, square, twist, hole)) { break; }
        hi = lo;
    }
    // fewer halvings show: 14 moved up to a thousand pixels of a deep tunnel at 320×180 (2026-11-17)
    for (var i = 0; i < 20; i++) {
        let mid = (lo + hi) * 0.5;
        if (tunnel_outside(s - tunnel_middle(mid, aim), mid, least, sides, square, twist, hole)) { lo = mid; } else { hi = mid; }
    }
    return s - tunnel_middle((lo + hi) * 0.5, aim);
}
// `d` turned by `a` in the angle `tunnel_shape` measures (from straight up towards +x).
fn tunnel_turn(d: vec2f, a: f32) -> vec2f { return vec2f(d.x * cos(a) + d.y * sin(a), d.y * cos(a) - d.x * sin(a)); }
// How far `d` is from the middle of the ring of radius r, in that ring's shape: mix(round,
// `tunnel_shape(sides)`, square) turned by Twist. Round walls (square 0, a uniform) skip the polygon,
// which the searches would otherwise work out dozens of times a pixel only to mix it away.
fn tunnel_wall(d: vec2f, r: f32, sides: f32, square: f32, twist: f32, hole: f32) -> f32 {
    if (square == 0.0) { return length(d); }
    return tunnel_wall_at(length(d), atan2(d.x, d.y), r, sides, square, twist, hole);
}
// `tunnel_wall` of the point at `len` and `angle` (as `tunnel_polygon`); Twist turns the point by
// `twist / tunnel_hole(r, hole)`, which only adds to its angle.
fn tunnel_wall_at(len: f32, angle: f32, r: f32, sides: f32, square: f32, twist: f32, hole: f32) -> f32 {
    return mix(len, tunnel_polygon(len, angle + twist / tunnel_hole(r, hole), sides), square);
}
// The radius of the ring through `d` (centred), its shape mix(round, `tunnel_shape(sides)`, square) turned
// by Twist as in `tunnel_bent`. Turned rings can cross; the largest (nearest) one is the wall the eye sees.
fn tunnel_ring(d: vec2f, sides: f32, square: f32, twist: f32, hole: f32) -> f32 {
    let len = length(d);
    if (twist == 0.0 || square == 0.0) { return tunnel_wall(d, len, sides, square, twist, hole); }
    // `d` stays where it is while the rings turn, so its angle is worked out once
    let angle = atan2(d.x, d.y);
    // any polygon of 3 or more sides lies between half its corner radius and it: walk inwards from
    // `len` to the first ring `d` is not inside, then halve onto its edge
    var hi = len;
    var lo = len;
    for (var i = 0; i < 16; i++) {
        lo = hi - len * 0.5 / 16.0;
        if (tunnel_wall_at(len, angle, lo, sides, square, twist, hole) >= lo) { break; }
        hi = lo;
    }
    for (var i = 0; i < 10; i++) {
        let mid = (lo + hi) * 0.5;
        if (tunnel_wall_at(len, angle, mid, sides, square, twist, hole) >= mid) { lo = mid; } else { hi = mid; }
    }
    return (lo + hi) * 0.5;
}
// Distance: how far down a tunnel shows before it goes black. At 0.5 a ring fades from radius `near`
// to `end`; 1 shows eight times as deep, 0 an eighth as deep. Hole below 0.25 shrinks that
// dark middle too (`tunnel_core`).
fn tunnel_far(r: f32, near: f32, end: f32, distance: f32, hole: f32) -> f32 {
    let m = exp2((0.5 - distance) * 6.0) * tunnel_core(hole);
    return smoothstep(near * m, end * m, r);
}
// Hole up to 0.25 (the default, where it shows as tunnels did before Hole had this range) shrinks
// the dark middle Distance fades to, down to a 32nd at 0 (user, 2026-11-15: the smallest was not
// small enough); above 0.25 it opens the far end (`tunnel_open`).
fn tunnel_core(hole: f32) -> f32 { return exp2(min(hole * 4.0, 1.0) * 5.0 - 5.0); }
// The radius of the black opening Hole cuts at the far end: none up to 0.25, then up to 0.4 of
// the picture's height at 1.
fn tunnel_open(hole: f32) -> f32 { return max(hole - 0.25, 0.0) * (0.4 / 0.75); }
// Hole opens the far end: a ring's radius is measured from the edge of the black opening, so the
// depth crowds onto that edge instead of into a point.
fn tunnel_hole(r: f32, hole: f32) -> f32 { return max(r - tunnel_open(hole), 0.001); }
// How many frames a frames tunnel draws: frame i is `count / (16 (i + 1))` across, so drawing only
// `count` of them left a black middle 1/16 of the height at any Distance. Frames go on until
// `tunnel_far(open, 0.03, ...)` has made them black, down to 1/128 of the height.
fn tunnel_frames(count: f32, distance: f32, hole: f32) -> f32 {
    let m = exp2((0.5 - distance) * 6.0) * tunnel_core(hole);
    return min(ceil(count / (16.0 * 0.03 * m)), count * 8.0);
}";

/// `U` in floats: four scalars, `p`, `aspect`, the cell `src` reads (`cx`, `cy` its corner, `cs` its
/// share of the texture: 0, 0, 1 for the whole of it), `q` (the parameters of a patch), `audio`
/// (bass, mid, high 0..1, as `Signals::bands`; w the beats in a bar, `beats_per_bar`), `hist` (the cell `HISTORY` reads, as
/// `cx`, `cy`, `cs`) and `last` (a generator with memory: `u.time` and `u.beat` of the frame `prev`
/// holds, for its step clock), `spec` (`Signals::spectrum`), `own` (`Values::own`) and `chain` (a fused
/// pass's effects' own values, `fused::FUSED_ROWS` rows each).
pub(crate) const UNIFORM_FLOATS: usize = 12 + PATCH_PARAMS + 12 + SPECTRUM_BINS + 4 * OWN_COLOURS + 4 * CHAIN_ROWS;

/// `u.chain`'s rows: room for `fused::MOST_FUSED` effects. Must match the WGSL `struct U`.
pub(crate) const CHAIN_ROWS: usize = 28;

/// Where the cell (`cx`, `cy`, `cs`), `q`, `audio`, `hist`, `last`, `spec` and `own` start in a pass's values.
pub(crate) const CELL_AT: usize = 9;

pub(crate) const Q_AT: usize = 12;

pub(crate) const AUDIO_AT: usize = Q_AT + PATCH_PARAMS;

pub(crate) const HIST_AT: usize = AUDIO_AT + 4;

pub(crate) const LAST_AT: usize = HIST_AT + 4;

pub(crate) const SPEC_AT: usize = LAST_AT + 4;

pub(crate) const OWN_AT: usize = SPEC_AT + SPECTRUM_BINS;

pub(crate) const CHAIN_AT: usize = OWN_AT + 4 * OWN_COLOURS;

/// How many of `Clip::colours` / `Effect::colours` a pass gets.
pub const OWN_COLOURS: usize = 4;

pub(crate) const UNIFORM_BYTES: u64 = UNIFORM_FLOATS as u64 * 4;

// `SOURCE`'s texture and `src4`, shared by `SOURCE` and `EFFECT_SOURCE` (a macro, for `concat!`)
macro_rules! src4 {
    () => {
        "
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var smp: sampler;
// `uv` within the cell this pass reads: the whole texture, or one picture of an atlas
// (`Engine::render_pictures`), kept half a texel inside so a neighbour never bleeds in. For the
// whole texture that is what the sampler's clamp to the edge gives anyway.
fn src4(uv: vec2f) -> vec4f {
    let edge = 0.5 / (vec2f(textureDimensions(tex)) * u.cs);
    return textureSample(tex, smp, vec2f(u.cx, u.cy) + clamp(uv, edge, 1.0 - edge) * u.cs);
}"
    };
}

/// The picture a pass reads: the layer so far. Its alpha is 1 except where a key effect
/// (`EffectDef::keys`) made it see-through, or a HAP file has alpha of its own (`HAP_FRAGMENT`):
/// every other source pass writes 1, effects pass it on (`EFFECT_FRAGMENT`), and a layer's
/// composite multiplies its opacity by it.
pub(crate) const SOURCE: &str = concat!(src4!(), "\nfn src(uv: vec2f) -> vec3f { return src4(uv).rgb; }");

/// `SOURCE` for an effect's own pass (`Key::Effect`), which may run on a 3D object's picture, see-through
/// round the object (`on_object`, a Post row: `Values::on_object`). There `OBJECT_EFFECT_FRAGMENT` runs the
/// effect three times, `reading` how `src` (and `past` / `prev`, `effect_history`) hand it the picture: 1 its
/// colour premultiplied (on black where see-through), 2 its coverage as grey, 3 nothing; 0, everywhere else, as stored.
/// `effect_centre()` is the middle an effect works about (`EffectDef::centres`): on an object its centre on screen,
/// which the GPU copied into `u.last` (`centre.rs`, `values::CENTRE_AT`), else the frame's.
pub(crate) const EFFECT_SOURCE: &str = concat!(
    src4!(),
    "
var<private> reading: u32;
fn seen(s: vec4f) -> vec3f {
    if (reading == 1u) { return s.rgb * s.a; }
    if (reading == 2u) { return vec3f(s.a); }
    if (reading == 3u) { return vec3f(0.0); }
    return s.rgb;
}
fn src(uv: vec2f) -> vec3f { return seen(src4(uv)); }
fn on_object() -> bool { return u.hist.w > 0.5; }
fn effect_centre() -> vec2f {
    if (on_object() && u.last.w > 0.5) { return u.last.xy; }
    return vec2f(0.5);
}
// How far from `effect_centre()` the picture reaches, in heights: the frame's half diagonal, or on an object a
// little past its rim, from the share of the frame it covers (as a disc; Chromatic aberration's yardstick)
fn effect_reach() -> f32 {
    let frame = length(vec2f(u.aspect, 1.0) * 0.5);
    if (on_object() && u.last.w > 0.5 && u.last.z > 0.0) { return clamp(1.3 * sqrt(u.last.z * u.aspect / 3.14159), 0.02, frame); }
    return frame;
}
// 1 once a text effect went by the picture's transparency (`CUT`): it draws a ground of its own, so its pass is opaque
var<private> whole: f32 = 0.0;"
);

/// What a text effect (`EffectDef::mattes`) reads: `cut(uv, how)` is the picture's colour times how much of it covers
/// the pixel, and that share. With `MATTE`.
pub(crate) const CUT: &str = "
fn cut(uv: vec2f, how: f32) -> vec4f {
    let s = src4(uv);
    if (how * 3.99 < 1.0 || on_object()) { return matte(seen(s), -1.0, how); }
    whole = 1.0;
    return matte(s.rgb, s.a, how);
}";

/// `CUT` where a text effect is a patch node: a patch has no alpha.
pub(crate) const PATCH_CUT: &str = "
fn cut(uv: vec2f, how: f32) -> vec4f { return matte(in_a(uv), -1.0, how); }";

/// How `cut` reads a picture. `how` is the effect's Matte, floor(p * 3.99): Words (its brightness, white words on
/// black), Logo (its transparency), On light (that, and the effect draws a light ground) or Lifted (that, dark
/// colours raised until they show on black). `covered` is the pixel's alpha, below 0 to go by brightness.
pub(crate) const MATTE: &str = "
fn matte(colour: vec3f, covered: f32, how: f32) -> vec4f {
    let v = max(colour.r, max(colour.g, colour.b));
    if (covered < 0.0) { return vec4f(colour, v); }
    var c = colour;
    if (how * 3.99 >= 3.0) {
        // the hue kept, a near black turned grey
        let raised = max(v, 0.85);
        c = mix(vec3f(raised), mix(colour / max(v, 0.001) * raised, vec3f(raised), 0.35 * (1.0 - v)), smoothstep(0.0, 0.15, v));
    }
    return vec4f(c * covered, covered);
}
fn matte_light(how: f32) -> bool { return floor(how * 3.99) == 2.0; }
// A logo painted over in one colour keeps its darker parts apart; 1 for words
fn matte_detail(m: vec4f) -> f32 { return mix(0.45, 1.0, min(max(m.r, max(m.g, m.b)) / max(m.a, 0.001), 1.0)); }";
/// `effect_centre()` and `effect_reach()` where an effect is compiled outside its own pass (a patch node): the
/// frame's middle and half diagonal.
pub(crate) const FRAME_CENTRE: &str = "
fn effect_centre() -> vec2f { return vec2f(0.5); }
fn effect_reach() -> f32 { return length(vec2f(u.aspect, 1.0) * 0.5); }";

/// An effect's pass (`Key::Effect`, with `EFFECT_SOURCE`): `EFFECT_FRAGMENT` in a clip, layer or composition
/// chain. On a 3D object (user, 2026-11-20: Trails, RGB split, Kaleido, Mirror, Slice glitch, Feedback lost
/// whatever they moved past the object's outline, as each pixel kept its own alpha) the effect runs on the
/// colour premultiplied and again on the coverage, and a pixel is as opaque as the coverage the effect
/// brought there or, over the object itself, the light it drew, whichever is more: what moves takes its
/// outline along, and a line an effect draws on black (Edges) shows over what is below instead of a black
/// box. What the effect draws out of nothing (VHS snow, Scanlines' dim lines on black: its run on an empty
/// picture) is no coverage: it filled the whole see-through frame.
pub(crate) const OBJECT_EFFECT_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let s = src4(v.uv);
    if (on_object()) {
        reading = 1u;
        let c = max(fx(v.uv), vec3f(0.0));
        reading = 2u;
        let covered = fx(v.uv);
        reading = 3u;
        let k = max(covered - fx(v.uv), vec3f(0.0));
        reading = 0u;
        let a = clamp(max(max(k.r, max(k.g, k.b)), max(c.r, max(c.g, c.b)) * s.a), 0.0, 1.0);
        return vec4f(c / max(a, 1e-4), a);
    }
    let c = clamp(fx(v.uv), vec3f(0.0), max(vec3f(1.0), s.rgb));
    return vec4f(c, max(s.a, whole));
}";

/// Earlier frames for an effect that reads them (`Memory`): `hist` holds a ring of frames, `u.mode`
/// is the layer of the newest, `u.opacity` how many there are (0 on an effect's first frame, when
/// both read the picture as it is now), `u.hist.xyz` the effect's cell of each layer like `src`'s
/// (0, 0, 1 for all of it; pictures share one ring, a cell each). Sampled at level 0 so they may be
/// called anywhere.
pub(crate) const HISTORY: &str = "
@group(2) @binding(0) var hist: texture_2d_array<f32>;
@group(2) @binding(1) var hist_smp: sampler;
// `uv` in the effect's cell of a layer of `hist`.
fn hist_at(uv: vec2f) -> vec2f {
    let cell = u.hist.xyz;
    let edge = 0.5 / (vec2f(textureDimensions(hist)) * cell.z);
    return cell.xy + clamp(uv, edge, 1.0 - edge) * cell.z;
}
fn past(uv: vec2f, age: f32) -> vec3f {
    if (u.opacity < 0.5) { return src(uv); }
    let kept = max(u.opacity, 1.0);
    let n = f32(textureNumLayers(hist));
    let back = clamp(age, 0.0, 1.0) * (kept - 1.0);
    let a = floor(back);
    let newer = i32((u.mode - a + n) % n);
    let older = i32((u.mode - min(a + 1.0, kept - 1.0) + n) % n);
    let w = hist_at(uv);
    return mix(textureSampleLevel(hist, hist_smp, w, newer, 0.0).rgb, textureSampleLevel(hist, hist_smp, w, older, 0.0).rgb, back - a);
}
// the newest layer alone: `past(uv, 0.0)` would sample the one before it too, at weight 0
fn prev(uv: vec2f) -> vec3f {
    if (u.opacity < 0.5) { return src(uv); }
    return textureSampleLevel(hist, hist_smp, hist_at(uv), i32(u.mode), 0.0).rgb;
}";

/// `HISTORY` for an effect's own pass (with `EFFECT_SOURCE`): the frames kept read through `seen`, as `src`
/// does, so on a 3D object the effect sees their colour premultiplied or their coverage. The frames keep
/// their alpha for that (`Step::Remember` copies with it); in a clip they read as before.
pub(crate) fn effect_history() -> String {
    let history = HISTORY.replace("textureSampleLevel(", "seen(textureSampleLevel(").replace("0.0).rgb", "0.0))");
    assert_eq!(history.matches("seen(textureSampleLevel(").count(), 3, "HISTORY reads its frames three times");
    assert_eq!(history.matches("0.0))").count(), 3, "HISTORY's frame reads changed");
    history + EFFECT_CLOCK
}

/// An effect keeping its own output (Hold): whether a new nth of a beat began since the frame `prev` holds, whose
/// beat is in `u.last.y` (`Values::after`). True before a first frame is kept. A patch node gets its own from its
/// ring's row (`memory_reads`), or always true where it keeps no frames (`PREV_STUB`).
const EFFECT_CLOCK: &str = "
fn every_beat(n: f32) -> bool { return u.opacity < 0.5 || floor(u.beat * n) != floor(u.last.y * n); }";

/// `HISTORY` for a generator, which reads no picture: before its first frame `prev` is black.
/// With its step clock: a simulation takes a step only when `every_second(n)` or `every_beat(n)`
/// says one is due (a new nth of a second of `u.time`, or of a beat, since the frame `prev`
/// holds) and otherwise returns `prev(uv)`, so it runs at the same speed at 60 Hz, 120 Hz and in
/// a thumbnail. At most one step per frame: below n frames a second it falls behind. `prev_width()`
/// is how many pixels wide `prev` is, so a generator can move its last frame by whole pixels, unblurred.
pub(crate) fn generator_history() -> String {
    let history = HISTORY.replace("{ return src(uv); }", "{ return vec3f(0.0); }");
    assert_ne!(history, HISTORY, "HISTORY's first-frame fallback changed");
    history + GENERATOR_CLOCK
}

pub(crate) const GENERATOR_CLOCK: &str = "
fn every_second(n: f32) -> bool { return u.opacity < 0.5 || floor(u.time * n) != floor(u.last.x * n); }
fn every_beat(n: f32) -> bool { return u.opacity < 0.5 || floor(u.beat * n) != floor(u.last.y * n); }
fn prev_width() -> f32 { return f32(textureDimensions(hist).x) * u.hist.z; }";

/// A generator that simulates (`GeneratorDef::simulates`) keeps a float state of its own, apart
/// from its picture: `sim(uv)` returns the next state from `state(uv)`, run several times a frame
/// on a clock (`Engine::queue_sim`), and `gen` draws the picture from `state(uv)`. The state is
/// `SIM_HEIGHT` high whatever the composition, so its patterns are the same size everywhere; it
/// wraps at the edges. `u.opacity` is 0 for the step that seeds it (from nothing), else 1; `u.mode`
/// is the pass's number in this frame, `u.last.w` its place in its step's cycle of passes
/// (`GeneratorDef::sim_cycle`; always 0 for a step of one pass). `texel()` is one state pixel in uv.
pub(crate) const SIM_STATE: &str = "
@group(2) @binding(0) var hist: texture_2d_array<f32>;
@group(2) @binding(1) var hist_smp: sampler;
fn state(uv: vec2f) -> vec4f { return textureSampleLevel(hist, hist_smp, fract(uv), 0, 0.0); }
fn texel() -> vec2f { return 1.0 / vec2f(textureDimensions(hist)); }
// A particle generator's picture pass reads the dots its particles added (bound where the state is).
fn dots(uv: vec2f) -> vec3f { return textureSampleLevel(hist, hist_smp, uv, 0, 0.0).rgb; }
// What `particle(state, index)` says of one particle: where (uv), how big (screen heights), what colour (added).
struct Dot { at: vec2f, size: f32, colour: vec3f }";

/// A particle generator (`GeneratorDef::particles`) is a simulation whose state is one particle
/// per texel (`PARTICLE_STATE`): after its steps, this pass draws a soft dot per particle where
/// `particle(state, index)` says, added together into the dots texture (`Sim::dots`), which the
/// picture pass reads with `dots(uv)`. Additive, so its `gen` should tone-map, never clip.
pub(crate) const PARTICLE_DRAW: &str = "
struct DotV { @builtin(position) pos: vec4f, @location(0) corner: vec2f, @location(1) colour: vec3f }
@vertex fn vs(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> DotV {
    let size = textureDimensions(hist);
    let d = particle(textureLoad(hist, vec2u(i % size.x, i / size.x), 0, 0), i);
    var corners = array(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(-1.0, 1.0), vec2f(-1.0, 1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0));
    let c = corners[v];
    // measured in screen heights, so a dot is round whatever the composition's shape
    let at = d.at + c * d.size * vec2f(1.0 / u.aspect, 1.0);
    return DotV(vec4f(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0), c, d.colour);
}
@fragment fn fs(p: DotV) -> @location(0) vec4f {
    let fall = max(1.0 - dot(p.corner, p.corner), 0.0);
    // over a trail (`u.opacity` the fade per frame) the dots add up: fainter each frame, so a long trail is
    // about as bright as none, but kept at least a third so a streak still shows
    return vec4f(p.colour * fall * fall * min(3.0 * (1.0 - u.opacity), 1.0), 1.0);
}";

/// `PARTICLE_DRAW` for a particle generator that says where each dot was (`GeneratorDef::streaks`, its
/// `particle_from(state, index)`): each dot drawn as a line from there to where it is, so a fast dot leaves an unbroken
/// line in the trail instead of a row of beads. Round at the dot's end only: the next frame's line starts where this
/// one ends, and two round ends there doubled up into a bead; one that hardly moved is a round dot.
pub(crate) const PARTICLE_STREAK_DRAW: &str = "
struct StreakV {
    @builtin(position) pos: vec4f, @location(0) corner: vec2f, @location(1) colour: vec3f, @location(2) @interpolate(flat) half: f32
}
@vertex fn vs(@builtin(vertex_index) v: u32, @builtin(instance_index) i: u32) -> StreakV {
    let size = textureDimensions(hist);
    let s = textureLoad(hist, vec2u(i % size.x, i / size.x), 0, 0);
    let d = particle(s, i);
    // in screen heights, as a dot
    let a = particle_from(s, i) * vec2f(u.aspect, 1.0);
    let b = d.at * vec2f(u.aspect, 1.0);
    let span = length(b - a);
    let along = select(vec2f(1.0, 0.0), (b - a) / span, span > 1e-6);
    // half the line's length in dot radii
    let half = 0.5 * span / max(d.size, 1e-9);
    var corners = array(vec2f(-1.0, -1.0), vec2f(1.0, -1.0), vec2f(-1.0, 1.0), vec2f(-1.0, 1.0), vec2f(1.0, -1.0), vec2f(1.0, 1.0));
    let c = vec2f(corners[v].x * (half + 1.0), corners[v].y);
    let at = ((a + b) * 0.5 + (along * c.x + vec2f(-along.y, along.x) * c.y) * d.size) / vec2f(u.aspect, 1.0);
    return StreakV(vec4f(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0), c, d.colour, half);
}
@fragment fn fs(p: StreakV) -> @location(0) vec4f {
    // cut off where the line starts once it is longer than a dot: the last line's round end covers that
    let open = p.half > 0.5 && p.corner.x < -p.half;
    let off = vec2f(max(abs(p.corner.x) - p.half, 0.0), p.corner.y);
    let fall = select(max(1.0 - dot(off, off), 0.0), 0.0, open);
    return vec4f(p.colour * fall * fall * min(3.0 * (1.0 - u.opacity), 1.0), 1.0);
}";

/// `PARTICLE_DRAW`'s trail weight, which a beam (`GeneratorDef::beam`) leaves out: its brightest dot wins.
pub(crate) const PARTICLE_TRAIL_WEIGHT: &str = " * min(3.0 * (1.0 - u.opacity), 1.0)";

/// `SIM_STATE` for a particle generator's steps and dots pass: the state read texel by texel.
pub(crate) const PARTICLE_STATE_WGSL: &str = "
@group(2) @binding(0) var hist: texture_2d_array<f32>;
fn state(uv: vec2f) -> vec4f { let size = vec2f(textureDimensions(hist)); return textureLoad(hist, vec2i(fract(uv) * size), 0, 0); }
fn texel() -> vec2f { return 1.0 / vec2f(textureDimensions(hist)); }
fn dots(uv: vec2f) -> vec3f { return vec3f(0.0); }
struct Dot { at: vec2f, size: f32, colour: vec3f }
fn turn_so_far(rate: f32) -> f32 { return u.last.z; }";

/// A simulation's step: the state as it comes, not clipped.
pub(crate) const SIM_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f { return sim(v.uv); }";

/// A picture's cell of the drawing atlas, scaled into its cell of the atlas the UI shows; keyed
/// parts black, as on a layer with nothing below.
pub(crate) const PICTURE_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f { let c = src4(v.uv); return vec4f(c.rgb * c.a, 1.0); }";

/// A picture's frame into the ring its effects keep (`render_pictures`), as `Step::Remember` keeps the
/// output's: colour as it is and its alpha, which a Post row on a 3D object reads (`effect_history`). With
/// `PICTURE_FRAGMENT`'s alpha 1, RGB delay and Feedback in the 3D tab's view covered the floor in black
/// (user, 2026-11-20). An opaque picture's frame is what it was.
pub(crate) const PICTURE_RING_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f { return src4(v.uv); }";

/// `PICTURE_FRAGMENT` keeping the alpha, premultiplied as egui draws it (`Engine::pictures_keep_alpha`).
pub(crate) const PICTURE_ALPHA_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f { let c = src4(v.uv); return vec4f(c.rgb * c.a, c.a); }";

/// With `turn_so_far(rate)`: how far a generator has turned at `rate` per beat, added up by the engine
/// frame by frame (`Engine::turn`, in `u.last.z`), so a tap or a new rate never makes it jump.
pub(crate) const GENERATOR_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(clamp(gen(v.uv, u.time), vec3f(0.0), vec3f(1.0)), 1.0); }
fn turn_so_far(rate: f32) -> f32 { return u.last.z; }";

/// An effect passes on the alpha at the same place: right for colour effects; after a geometry
/// effect the see-through parts stay where they were (`shortcut:` put keys last in a chain).
/// It clips at white as 8 bits did, but no lower than its input at the same place, so a boosted
/// picture keeps its brightness through colour effects (shortcut: a geometry effect moves it to
/// places whose input was not boosted and clips it there; put HDR boost after those).
pub(crate) const EFFECT_FRAGMENT: &str = "
fn ceiling(c: vec3f) -> vec3f { return max(vec3f(1.0), c); }
@fragment fn fs(v: V) -> @location(0) vec4f { let s = src4(v.uv); return vec4f(clamp(fx(v.uv), vec3f(0.0), ceiling(s.rgb)), s.a); }";

/// The light a glow effect adds kept where the layer is see-through (`EffectDef::lights`; their chains'
/// combines too). Passing the layer's alpha on, as `EFFECT_FRAGMENT` does, dropped Bloom's halo round a 3D
/// clip, whose background is transparent (user, 2026-11-20: Bloom did not show). `c` is the effect's output,
/// clipped: where the layer is opaque it comes out as `c`; where it is see-through, the light added over the
/// layer shows as it would over black, with alpha enough to carry it.
pub(crate) const LIT_OVER: &str = "
fn lit_over(s: vec4f, c: vec3f) -> vec4f {
    let added = max(c - s.rgb, vec3f(0.0)) * (1.0 - s.a);
    let a = clamp(s.a + max(added.r, max(added.g, added.b)), 0.0, 1.0);
    return vec4f((c * s.a + added) / max(a, 1e-4), a);
}";

/// A glow effect's one pass (`EffectDef::lights`): as `EFFECT_FRAGMENT`, its halo kept over see-through parts.
pub(crate) const LIT_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f { let s = src4(v.uv); return lit_over(s, clamp(fx(v.uv), vec3f(0.0), max(vec3f(1.0), s.rgb))); }";

/// An effect that makes the picture brighter than white (`EffectDef::brightens`): no ceiling.
pub(crate) const BRIGHTEN_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(max(fx(v.uv), vec3f(0.0)), src4(v.uv).a); }";

/// A key effect: `key(uv)` is how much of the pixel stays (0 see-through, 1 kept).
pub(crate) const KEY_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let s = src4(v.uv);
    return vec4f(clamp(fx(v.uv), vec3f(0.0), max(vec3f(1.0), s.rgb)), clamp(key(v.uv), 0.0, 1.0) * s.a);
}";

/// An effect that moves the whole picture (`EffectDef::moves`): `place(uv)` is where to read it and how much of it
/// covers the pixel. Its alpha and any light past white move along, and what it leaves uncovered is see-through, and
/// black for whatever reads the colour alone (the outputs, a later effect).
pub(crate) const MOVE_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let at = place(v.uv);
    let s = src4(at.xy);
    return vec4f(select(vec3f(0.0), s.rgb, at.z > 0.0), s.a * at.z);
}";

pub(crate) const COMPOSITE_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let s = src4(v.uv);
    let c = s.rgb;
    // a key effect's see-through parts count as less opacity
    let o = u.opacity * s.a;
    let mode = u32(u.mode + 0.5);
    // Multiply and Mask scale what is below, so opacity fades the layer towards white
    if mode == 1u { return vec4f(mix(vec3f(1.0), c, o), o); }
    let luma = dot(c, vec3f(0.2126, 0.7152, 0.0722));
    // Luma key: dark parts of the layer are see-through
    if mode == 2u { return vec4f(c * o * luma, o * luma); }
    // Mask: what is below shows only where the layer is bright
    if mode == 3u { return vec4f(vec3f(mix(1.0, luma, o)), 1.0); }
    return vec4f(c * o, o);
}";

/// Displace, as a layer blend and as a transition: `glass_push(uv)` is how far a picture under `tex`
/// moves at `uv` at full strength, in uv: along the slope of `tex`'s brightness, read near and far so
/// thin lines bend the space round them too, as through glass. Flat parts, black ones and see-through
/// ones move nothing. `GLASS_REACH` and `GLASS_PULL` are guesses (2026-12-18, untried).
macro_rules! glass {
    () => {
        "
const GLASS_REACH: f32 = 0.01;
const GLASS_PULL: f32 = 0.15;
fn glass_luma(uv: vec2f) -> f32 { let c = textureSampleLevel(tex, smp, uv, 0.0); return dot(c.rgb * c.a, vec3f(0.2126, 0.7152, 0.0722)); }
fn glass_slope(uv: vec2f, reach: f32) -> vec2f {
    let x = vec2f(reach / u.aspect, 0.0);
    let y = vec2f(0.0, reach);
    return vec2f(glass_luma(uv + x) - glass_luma(uv - x), glass_luma(uv + y) - glass_luma(uv - y));
}
fn glass_push(uv: vec2f) -> vec2f {
    let slope = clamp(glass_slope(uv, GLASS_REACH) + glass_slope(uv, GLASS_REACH * 4.0), vec2f(-1.0), vec2f(1.0));
    return slope * vec2f(GLASS_PULL / u.aspect, GLASS_PULL);
}"
    };
}

/// Overlay (mode 4), Difference (5), Add (6), Subtract (7) and Displace (8): the layer and a copy of
/// what is below, mixed by opacity, written over the base without blending. Add and Subtract were fixed
/// function; in the float composition they would leave 0..1, which 8 bits clipped, and a layer
/// or group over them would then look different. So they clip here: at black, and at white
/// unless one side was brighter already (a boosted picture). Displace shows only what is below,
/// pushed by the layer (`glass_push`) as far as the opacity says.
pub(crate) const BELOW_FRAGMENT: &str = concat!(
    glass!(),
    "
@group(2) @binding(0) var below_tex: texture_2d<f32>;
@group(2) @binding(1) var below_smp: sampler;
@fragment fn fs(v: V) -> @location(0) vec4f {
    let s = src4(v.uv);
    let a = s.rgb;
    let below = textureSample(below_tex, below_smp, v.uv);
    let b = below.rgb;
    let o = u.opacity * s.a;
    let mode = u32(u.mode + 0.5);
    if mode == 8u { return textureSampleLevel(below_tex, below_smp, v.uv + glass_push(v.uv) * u.opacity, 0.0); }
    // the alpha as the fixed-function blend gave it, for a group texture
    if mode == 6u { return vec4f(min(b + a * o, max(vec3f(1.0), max(a, b))), min(below.a + o, 1.0)); }
    if mode == 7u { return vec4f(max(b - a * o, vec3f(0.0)), max(below.a - o, 0.0)); }
    var mixed = abs(a - b);
    if mode == 4u { mixed = select(1.0 - 2.0 * (1.0 - a) * (1.0 - b), 2.0 * a * b, b < vec3f(0.5)); }
    return vec4f(mix(b, mixed, o), 1.0);
}"
);

/// A layer's change from the clip going out (`from_tex`, kept by a Keep step) to the one coming in
/// (`src`): `u.opacity` is the progress, `u.mode` the `Blend::shader_mode`. Pictures are sampled
/// outside any branch on `uv`, as WGSL wants for `textureSample`. Also a layer blend with a
/// transition's look (`Blend::draws_as_transition`, `u.mode` past `AS_LAYER`): `from_tex` is then what
/// is below, the layer goes over it before the mix (so its see-through parts show what is below),
/// and the opacity is the progress.
pub(crate) const TRANSITION_FRAGMENT: &str = concat!(
    glass!(),
    "
const AS_LAYER: f32 = 100.0;
@group(2) @binding(0) var from_tex: texture_2d<f32>;
@group(2) @binding(1) var from_smp: sampler;
// Melt: how far each way a picture's slope is read (near and far, so thin lines pull on the space around them
// too), and how far a full slope pulls, in picture heights
const MELT_REACH: f32 = 0.012;
const MELT_PULL: f32 = 0.12;
fn tr_out(premultiplied: vec3f, alpha: f32) -> vec4f { return vec4f(premultiplied / max(alpha, 1e-4), alpha); }
fn tr_luma(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
fn tr_hash(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(12.9898, 78.233))) * 43758.5453); }
fn tr_noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let low = mix(tr_hash(i), tr_hash(i + vec2f(1.0, 0.0)), s.x);
    return mix(low, mix(tr_hash(i + vec2f(0.0, 1.0)), tr_hash(i + vec2f(1.0, 1.0)), s.x), s.y);
}
// how the brightness of a picture rises across `uv`, over a few pixels each way
fn tr_slope_from(uv: vec2f, x: vec2f, y: vec2f) -> vec2f {
    return vec2f(
        tr_luma(textureSampleLevel(from_tex, from_smp, uv + x, 0.0).rgb) - tr_luma(textureSampleLevel(from_tex, from_smp, uv - x, 0.0).rgb),
        tr_luma(textureSampleLevel(from_tex, from_smp, uv + y, 0.0).rgb) - tr_luma(textureSampleLevel(from_tex, from_smp, uv - y, 0.0).rgb));
}
fn tr_slope_to(uv: vec2f, x: vec2f, y: vec2f) -> vec2f {
    return vec2f(
        tr_luma(textureSampleLevel(tex, smp, uv + x, 0.0).rgb) - tr_luma(textureSampleLevel(tex, smp, uv - x, 0.0).rgb),
        tr_luma(textureSampleLevel(tex, smp, uv + y, 0.0).rgb) - tr_luma(textureSampleLevel(tex, smp, uv - y, 0.0).rgb));
}
@fragment fn fs(v: V) -> @location(0) vec4f {
    let mixed = tr_mix(v);
    // a layer blend: where the layer is see-through, what is below stays where it is (a Zoom would move it)
    let still = textureSample(from_tex, from_smp, v.uv);
    let cover = textureSample(tex, smp, v.uv).a;
    return select(mixed, mix(still, mixed, cover), u.mode > AS_LAYER - 0.5);
}
fn tr_mix(v: V) -> vec4f {
    let p = u.opacity;
    let layer = u.mode > AS_LAYER - 0.5;
    let kind = u32(u.mode + 0.5) % u32(AS_LAYER);
    var ua = v.uv;
    var ub = v.uv;
    // Zoom: the old picture grows away while the new one settles from twice its size
    if kind == 2u { ua = (v.uv - 0.5) / (1.0 + p) + 0.5; ub = (v.uv - 0.5) / (2.0 - p) + 0.5; }
    // Melt: each picture is pulled along the edges of the other, the old one more as it goes, the new one less as it settles
    if kind == 9u {
        let x = vec2f(MELT_REACH / u.aspect, 0.0);
        let y = vec2f(0.0, MELT_REACH);
        let pull = vec2f(MELT_PULL / u.aspect, MELT_PULL);
        let coming = tr_slope_to(v.uv, x, y) + tr_slope_to(v.uv, x * 4.0, y * 4.0);
        let going = tr_slope_from(v.uv, x, y) + tr_slope_from(v.uv, x * 4.0, y * 4.0);
        ua = v.uv + clamp(coming, vec2f(-1.0), vec2f(1.0)) * pull * p;
        ub = v.uv - clamp(going, vec2f(-1.0), vec2f(1.0)) * pull * (1.0 - p);
    }
    let a4 = textureSample(from_tex, from_smp, ua);
    let layer4 = textureSample(tex, smp, ub);
    // a layer blend: the layer over what is below at its own place, as Normal would put it
    let under = textureSample(from_tex, from_smp, ub);
    let over_a = layer4.a + under.a * (1.0 - layer4.a);
    let over = vec4f((layer4.rgb * layer4.a + under.rgb * under.a * (1.0 - layer4.a)) / max(over_a, 1e-4), over_a);
    let b4 = select(layer4, over, layer);
    // mixed premultiplied and written straight (`tr_out`), so a see-through picture (a 3D clip) stays
    // see-through and an opaque one is not weighted twice by the composite; opaque pairs are as before
    let a = a4.rgb * a4.a;
    let b = b4.rgb * b4.a;
    // Merge, Melt, Add, Difference, Darken: the old picture stays whole for the first half, the new one is whole from
    // the middle on, both whole at the middle
    let wa = min(2.0 - 2.0 * p, 1.0);
    let wb = min(2.0 * p, 1.0);
    // Merge and Melt: the lighter shows
    // each picture's share of alpha
    let shown = max(a4.a * wa, b4.a * wb);
    if kind == 5u || kind == 9u { return tr_out(max(a * wa, b * wb), shown); }
    // Add: clipped at white unless a picture was brighter, like the Add blend, so a show without HDR boost looks as in 8 bits
    if kind == 6u { return tr_out(min(a * wa + b * wb, max(vec3f(1.0), max(a, b))), shown); }
    if kind == 7u { return tr_out(abs(a * wa - b * wb), shown); }
    // Darken: each picture comes from (or goes to) the lighter of the two instead of black, so the darker shows
    if kind == 8u { let top = max(a, b); return tr_out(min(mix(top, a, wa), mix(top, b, wb)), shown); }
    // the blend modes (12 to 18): Merge's timing, the old picture going into the two blended by the mode
    // over the first half, that going into the new picture over the second; at the middle the blend alone
    if kind >= 12u {
        let key = clamp(tr_luma(b), 0.0, 1.0);
        var f = b;
        if kind == 12u { f = min(a + b - a * b, max(vec3f(1.0), max(a, b))); }
        if kind == 13u { f = a * b; }
        if kind == 14u { f = select(1.0 - 2.0 * (1.0 - a) * (1.0 - b), 2.0 * a * b, a < vec3f(0.5)); }
        if kind == 15u { f = max(a - b, vec3f(0.0)); }
        // Luma key: the new picture where it is bright; Mask: the old one only there
        if kind == 16u { f = mix(a, b, key); }
        if kind == 17u { f = a * key; }
        // Displace: the old picture seen through the new one as through glass
        if kind == 18u { let g = textureSampleLevel(from_tex, from_smp, v.uv + glass_push(v.uv), 0.0); f = g.rgb * g.a; }
        return tr_out(mix(mix(a, f, wb), b, 1.0 - wa), shown);
    }
    var m = p;
    // Luma: the bright parts of the new picture come first
    if kind == 3u { let e = 1.1 - p * 1.2; m = smoothstep(e - 0.1, e + 0.1, dot(b, vec3f(0.2126, 0.7152, 0.0722))); }
    // Dissolve: pixel by pixel in a fixed random order
    if kind == 4u { m = select(0.0, 1.0, fract(sin(dot(floor(v.pos.xy), vec2f(12.9898, 78.233))) * 43758.5453) < p); }
    // Liquid: soft blobs, where the new picture is bright a little earlier
    if kind == 10u {
        let e = 1.1 - p * 1.2;
        let field = tr_noise(v.uv * vec2f(u.aspect, 1.0) * 5.0) * 0.7 + min(tr_luma(b), 1.0) * 0.3;
        m = smoothstep(e - 0.06, e + 0.06, field);
    }
    return tr_out(mix(a, b, m), mix(a4.a, b4.a, m));
}"
);

/// Where `uv` of the composition falls on a camera's picture of `size`: Fill crops it to the
/// composition's shape, else it fits with black bars; outside 0..1 where it shows nothing.
macro_rules! feed_place {
    () => {
        "
fn feed_place(uv: vec2f, size: vec2f, fill: f32, mirror: f32) -> vec2f {
    let wider = size.x / size.y / u.aspect;
    var p = uv - 0.5;
    p.x = select(p.x, -p.x, mirror > 0.5);
    return p * select(vec2f(1.0, wider), vec2f(1.0 / wider, 1.0), (wider > 1.0) == (fill > 0.5)) + 0.5;
}
fn feed_shows(p: vec2f) -> bool { return all(p >= vec2f(0.0)) && all(p <= vec2f(1.0)); }"
    };
}

/// The camera's newest frame in group 1 (black before the first), and `camera(uv, fill, mirror)`
/// to place it (`feed_place`). Read at level 0, so a patch node may call it anywhere. In every
/// patch's shader, for the Camera node.
pub(crate) const CAMERA: &str = concat!(
    feed_place!(),
    "
@group(1) @binding(0) var cam_tex: texture_2d<f32>;
@group(1) @binding(1) var cam_smp: sampler;
fn camera(uv: vec2f, fill: f32, mirror: f32) -> vec3f {
    let p = feed_place(uv, vec2f(textureDimensions(cam_tex)), fill, mirror);
    return select(vec3f(0.0), textureSampleLevel(cam_tex, cam_smp, p, 0.0).rgb, feed_shows(p));
}"
);

/// The depth camera's picture (`depth.rs` `packed`) in group 2, for an effect that reads it
/// (`EffectDef::reads_depth`), and `depth_at(uv, fill, mirror)` placed as a Depth clip with that
/// Fill and Mirror places it: x the distance as a share of `DEPTH_RANGE_M`, y the share of the
/// pixels around that were measured (1 inside a silhouette, 0 outside it), z 1 where the people finder
/// says a person stands (`person_in`; everywhere while it has no mask, so People falls back to Near / Far).
pub(crate) fn depth_read() -> String {
    concat!(
        feed_place!(),
        "
@group(2) @binding(0) var depth_tex: texture_2d<f32>;
@group(2) @binding(1) var depth_smp: sampler;
fn depth_at(uv: vec2f, fill: f32, mirror: f32) -> vec3f {
    let p = feed_place(uv, vec2f(textureDimensions(depth_tex)), fill, mirror);
    let c = select(vec4f(0.0), textureSampleLevel(depth_tex, depth_smp, p, 0.0), feed_shows(p));
    let depth = (c.r + c.g / 255.0) / max(c.b, 1e-4);
    return vec3f(depth, c.b, select(0.0, 1.0, person_in(c, depth)));
}"
    )
    .to_string()
        + &crate::depth::people_wgsl()
}

/// `depth_read` for a simulation's step (`GeneratorDef::reads_depth`): in group 1, since its state is in group 2.
pub(crate) fn depth_read_for_steps() -> String {
    let read = depth_read().replace("@group(2)", "@group(1)");
    assert_eq!(read.matches("@group(1)").count(), 2, "depth_read's bindings moved");
    read
}

/// `depth_at` in a patch, which binds no depth picture: nothing measured, so a Depth mask node passes
/// its input on (a key effect in a patch draws its `fx` alone).
pub(crate) const DEPTH_STUB: &str = "\nfn depth_at(uv: vec2f, fill: f32, mirror: f32) -> vec3f { return vec3f(0.0); }";

/// A camera clip: `u.p` is Fill and Mirror (`CAMERA_PARAMS`).
pub(crate) const CAMERA_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(camera(v.uv, u.p.x, u.p.y), 1.0); }";

/// A depth clip (`depth.rs` `packed`): `u.p` is Fill, Mirror, Near and Far, `u.q[0]` Colour, View
/// and People (`DEPTH_PARAMS`). Placed as the camera is; grey from Near (white) to Far (black), black where under
/// half the pixels around have a reading, so a silhouette's edge stays sharp, and with People on black but
/// for people (`person_in`, with `people_wgsl` beside it). Above Colour 0 the hue runs half round `vivid`
/// from Near (at Colour) to Far, dimming to a quarter. Reads the picture itself, not through `camera`, for
/// the people mask in its alpha. Past its own values a band (`u.q[0].w` to `u.q[1].x`, shares of
/// `DEPTH_RANGE_M`), which only the inspector's Near / Far preview sets (`DepthBand` in the UI): with one,
/// what lies in it is tinted `u.own[0]` and the rest dimmed, so what a source's Near and Far cut away still shows.
pub(crate) const DEPTH_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let p = feed_place(v.uv, vec2f(textureDimensions(cam_tex)), u.p.x, u.p.y);
    let c = select(vec4f(0.0), textureSampleLevel(cam_tex, cam_smp, p, 0.0), feed_shows(p));
    let depth = (c.r + c.g / 255.0) / max(c.b, 1e-4);
    let near = clamp((u.p.w - depth) / max(u.p.w - u.p.z, 1e-4), 0.0, 1.0);
    let coloured = vivid(u.q[0].x + 0.5 * (1.0 - near)) * mix(0.25, 1.0, near);
    let inside = depth >= u.q[0].w && depth <= u.q[1].x;
    let banded = select(vec3f(near) * 0.3, mix(vec3f(near), u.own[0].rgb, 0.6), inside);
    let shown = select(select(vec3f(near), coloured, u.q[0].x > 0.005), banded, u.q[1].x > 0.0);
    let person = u.q[0].z < 0.5 || person_in(c, depth);
    return vec4f(select(vec3f(0.0), shown, c.b > 0.5 && person), 1.0);
}";

/// An infrared clip (`depth.rs` `packed_infrared`): `u.p` is Fill, Mirror and Gain
/// (`INFRARED_PARAMS`). The square root of the infrared against a white level Gain sets, 1 (Gain 0)
/// down to 1/64 of `INFRARED_RANGE` (Gain 1), so dim rooms read.
pub(crate) const INFRARED_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let c = camera(v.uv, u.p.x, u.p.y);
    let share = c.r + c.g / 255.0;
    return vec4f(vec3f(sqrt(clamp(share * exp2(6.0 * u.p.z), 0.0, 1.0))), 1.0);
}";

/// A text clip: its rasterized lines placed on the composition. `u.p` is size, x, y and how far
/// a scroll has gone; `u.mode` the `Motion`; `u.opacity` the flash; `u.q[0]` the colour and the
/// align (0 left, 1 centre, 2 right: which side of the box sits on x); `u.q[1]` the texture's
/// width over height, its number of lines, Outline and how many of its pixels a depth of 1 is (its
/// green, `text::Raster`); `u.q[2].x` how far apart the lines sit (`text::line_pitch`, at least a
/// half, so at most three of them overlap a pixel). An outline is the letter less what lies deeper in
/// it than the line is wide: from all of it down to 2 pixels of the texture's 128 a line (a guess).
pub(crate) const TEXT_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let line = max(u.p.x * 0.5, 1e-5);
    let lines = u.q[1].y;
    let pitch = u.q[2].x;
    let h = line * ((lines - 1.0) * pitch + 1.0);
    let w = line * lines * u.q[1].x / u.aspect;
    var left = u.p.y - w * u.q[0].w * 0.5;
    var top = u.p.z - h * 0.5;
    let s = u.p.w;
    let motion = u32(u.mode + 0.5);
    if motion == 1u { left = 1.0 - s * (1.0 + w); }
    if motion == 2u { left = s * (1.0 + w) - w; }
    if motion == 3u { top = 1.0 - s * (1.0 + h); }
    if motion == 4u { top = s * (1.0 + h) - h; }
    let x = (v.uv.x - left) / max(w, 1e-5);
    let y = (v.uv.y - top) / line;
    let wide = mix(u.q[1].w + 1.0, 2.0, u.q[1].z);
    var c = 0.0;
    if x >= 0.0 && x <= 1.0 {
        let last = min(floor(y / pitch), lines - 1.0);
        for (var at = max(ceil((y - 1.0) / pitch), 0.0); at <= last; at += 1.0) {
            let letter = textureSampleLevel(tex, smp, vec2f(x, (at + y - at * pitch) / lines), 0.0);
            let hollow = select(0.0, clamp(letter.g * u.q[1].w - wide + 0.5, 0.0, 1.0), u.q[1].z > 0.0);
            c = max(c, letter.r * (1.0 - hollow));
        }
    }
    return vec4f(u.q[0].rgb * c * u.opacity, 1.0);
}";

/// An image clip: its picture fitted into the composition (whole, black bars around), then scaled,
/// turned and placed. `u.p` is Size (0.5 fits), X, Y and Turn; `u.q[0].x` the picture's width over
/// its height, `u.q[0].y` Background (`BACKGROUND`'s step). A PNG's see-through parts and the bars
/// round the picture pass on as straight alpha, as HAP's do, so the layers below show through;
/// with Background Black they are drawn over black instead.
pub(crate) const IMAGE_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let shape = u.q[0].x;
    let fit = select(vec2f(shape / u.aspect, 1.0), vec2f(1.0, u.aspect / shape), shape > u.aspect) * u.p.x * 2.0;
    let a = u.p.w * 6.2831853;
    let d = (v.uv - u.p.yz) * vec2f(u.aspect, 1.0);
    let turned = vec2f(d.x * cos(a) + d.y * sin(a), d.y * cos(a) - d.x * sin(a));
    let t = turned / max(fit * vec2f(u.aspect, 1.0), vec2f(1e-5)) + 0.5;
    let inside = select(0.0, 1.0, all(t >= vec2f(0.0)) && all(t <= vec2f(1.0)));
    let c = textureSample(tex, smp, clamp(t, vec2f(0.0), vec2f(1.0)));
    let alpha = c.a * inside;
    if u.q[0].y > 0.5 { return vec4f(c.rgb * alpha, 1.0); }
    return vec4f(c.rgb, alpha);
}";

/// A HAP clip: its frame's textures as the file holds them (`hap.rs`), fitted with bars like
/// `VIDEO_FRAGMENT`. `u.p` is the kind (`hap::Frame::kind`: 0 RGB, 1 RGB and alpha, 2 HAP Q's
/// scaled YCoCg, 3 that and the alpha in group 2, 4 alpha alone, drawn white) and the picture's
/// size, of which the textures (whole 4 × 4 blocks) may be a little larger. A file with alpha
/// passes it on, straight, and its bars are see-through; the others are opaque with black bars.
pub(crate) const HAP_FRAGMENT: &str = "
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var smp: sampler;
@group(2) @binding(0) var alpha_tex: texture_2d<f32>;
@group(2) @binding(1) var alpha_smp: sampler;
fn hap_at(t: texture_2d<f32>, s: sampler, uv: vec2f, size: vec2f) -> vec4f {
    let p = clamp(uv * size, vec2f(0.5), size - 0.5);
    return textureSampleLevel(t, s, p / vec2f(textureDimensions(t)), 0.0);
}
@fragment fn fs(v: V) -> @location(0) vec4f {
    let kind = u32(u.p.x + 0.5);
    let size = max(u.p.yz, vec2f(1.0));
    let wider = size.x / size.y / u.aspect;
    let uv = (v.uv - 0.5) * select(vec2f(1.0 / wider, 1.0), vec2f(1.0, wider), wider > 1.0) + 0.5;
    let see_through = kind == 1u || kind >= 3u;
    if any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) {
        return vec4f(0.0, 0.0, 0.0, select(1.0, 0.0, see_through));
    }
    let c = hap_at(tex, smp, uv, size);
    var rgb = c.rgb;
    var a = select(1.0, c.a, kind == 1u);
    if kind == 2u || kind == 3u {
        // HAP's YCoCg: Co and Cg about a half, divided by the block's scale; Y in alpha
        let scale = c.b * (255.0 / 8.0) + 1.0;
        let co = (c.r - 128.0 / 255.0) / scale;
        let cg = (c.g - 128.0 / 255.0) / scale;
        rgb = vec3f(c.a + co - cg, c.a + cg, c.a - co - cg);
    }
    if kind == 3u {
        a = hap_at(alpha_tex, alpha_smp, uv, size).r;
    }
    if kind == 4u {
        rgb = vec3f(1.0);
        a = c.r;
    }
    return vec4f(clamp(rgb, vec3f(0.0), vec3f(1.0)), a);
}";

/// Master opacity: scales the finished composition towards black.
pub(crate) const DIM_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(0.0, 0.0, 0.0, 1.0 - u.opacity); }";

/// The master strobe's flash: its colour in `u.p` over the whole composition or part.
pub(crate) const FLASH_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(u.p.xyz, 1.0); }";

pub(crate) const BLIT_FRAGMENT: &str = "
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
@fragment fn fs(v: V) -> @location(0) vec4f { return vec4f(textureSample(tex, smp, v.uv).rgb, 1.0); }";

/// A video clip: its frame, 4:2:0 (`video::frame_bytes`), in one `R8Unorm` texture as wide as the
/// frame and 1.5 times as tall: the luma plane on top, U and V side by side under it (`upload_frame`),
/// converted to RGB, scaled and fitted with black bars here. Each plane is sampled half a texel
/// inside its own area, so the filter never blends in its neighbour.
pub(crate) const VIDEO_FRAGMENT: &str = "
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var smp: sampler;
fn plane(uv: vec2f, origin: vec2f, size: vec2f) -> f32 {
    let p = clamp(uv * size, vec2f(0.5), size - 0.5) + origin;
    return textureSampleLevel(tex, smp, p / vec2f(textureDimensions(tex)), 0.0).r;
}
@fragment fn fs(v: V) -> @location(0) vec4f {
    let all = vec2f(textureDimensions(tex));
    let luma = vec2f(all.x, all.y * 2.0 / 3.0);
    let chroma = luma / 2.0;
    // fit the frame's shape into the composition's, black around it
    let wider = luma.x / luma.y / u.aspect;
    let uv = (v.uv - 0.5) * select(vec2f(1.0 / wider, 1.0), vec2f(1.0, wider), wider > 1.0) + 0.5;
    if any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) {
        return vec4f(0.0, 0.0, 0.0, 1.0);
    }
    // the file's matrix (Kr, Kb) and range (`video::Colour`)
    let kr = u.p.x;
    let kb = u.p.y;
    let full = u.p.z > 0.5;
    let y = select((plane(uv, vec2f(0.0), luma) - 16.0 / 255.0) * (255.0 / 219.0), plane(uv, vec2f(0.0), luma), full);
    let scale = select(255.0 / 224.0, 1.0, full);
    let cb = (plane(uv, vec2f(0.0, luma.y), chroma) - 128.0 / 255.0) * scale;
    let cr = (plane(uv, vec2f(chroma.x, luma.y), chroma) - 128.0 / 255.0) * scale;
    let g = y - (2.0 * kb * (1.0 - kb) * cb + 2.0 * kr * (1.0 - kr) * cr) / (1.0 - kr - kb);
    let rgb = vec3f(y + 2.0 * (1.0 - kr) * cr, g, y + 2.0 * (1.0 - kb) * cb);
    return vec4f(clamp(rgb, vec3f(0.0), vec3f(1.0)), 1.0);
}";
