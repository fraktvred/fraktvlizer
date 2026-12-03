//! The mesh pass's shaders, one per way of drawing (solid, wire, dots, beads, voxels), and the source
//! step that reads its picture.

use super::*;

/// A mesh's own colours (`mesh::Paint`, `stage::paint_bind`) and the object's Texture (`m.frame.w`): how
/// far every way of drawing goes from its Surface's look to the file's colours under the Light.
pub(crate) const PAINT: &str = "
@group(1) @binding(0) var paint_tex: texture_2d_array<f32>;
@group(1) @binding(1) var paint_smp: sampler;
// the file's own colour at a point: its material's colour times its image's (none at layer -1); a level of
// its own, so the vertex stage can read it too
fn own_at(uv: vec2f, layer: f32, colour: vec3f) -> vec3f {
    let image = textureSampleLevel(paint_tex, paint_smp, uv, max(i32(layer), 0), 0.0).rgb;
    return colour * select(vec3f(1.0), image, layer >= 0.0);
}
fn texture_amount() -> f32 { return clamp(m.frame.w, 0.0, 1.0); }
";

pub(crate) const MESH_SHADER: &str = "
struct VIn { @location(0) pos: vec3f, @location(1) normal: vec3f, @location(2) centre: vec3f, @location(3) node: f32,
    @location(4) uv: vec2f, @location(5) layer: f32, @location(6) colour: vec3f, @location(7) look: vec2f }
struct VOut { @builtin(position) clip: vec4f, @location(0) normal: vec3f, @location(1) world: vec3f,
    @location(2) @interpolate(flat) fade: f32, @location(3) @interpolate(flat) hull: f32, @location(4) rest: vec3f,
    @location(5) uv: vec2f, @location(6) @interpolate(flat) layer: f32, @location(7) colour: vec3f,
    @location(8) @interpolate(flat) look: vec2f }
// Hologram's Glitch (`more.x`): for the first quarter of each beat a few hashed bands of the object's
// height (`y`, -1..1 of its size) are knocked sideways by this share of its size; 0 elsewhere
fn glitched(y: f32) -> f32 {
    if !surface_is(SURFACE_HOLOGRAM) || m.more.x <= 0.0 || fract(m.frame.y) > 0.25 { return 0.0; }
    let h = pcg(bitcast<u32>(i32(floor((y + 1.0) * 8.0))) ^ pcg(bitcast<u32>(i32(floor(m.frame.y)))));
    let pick = f32(h & 65535u) / 65535.0;
    if pick > m.more.x * 0.5 { return 0.0; }
    return (f32(h >> 16u) / 65535.0 - 0.5) * 0.8 * m.more.x;
}
@vertex fn vs(v: VIn, @builtin(instance_index) instance: u32) -> VOut {
    // Toon draws each copy twice: the second time as its outline, a dark shell pushed out
    let copies = max(u32(m.surface.w + 0.5), 1u);
    let hull = surface_is(SURFACE_TOON) && instance >= copies;
    let copy = select(instance, instance - copies, hull);
    var at = placed(v.pos, v.node);
    let centre = placed(v.centre, v.node);
    if hull {
        // each shell triangle grown about its centre by about the outline too, so the faces pushed out
        // overlap where they meet at a hard edge (the Cube, text) instead of opening a gap
        let grow = m.surface.y * 24.0 / 1080.0 * 0.536 * 4.0 / max(length(m.model[0].xyz), 1e-4);
        at += normalize(at - centre + vec3f(1e-6)) * grow;
    }
    let normal0 = placed_normal(v.normal, v.node);
    let c = copy_of(copy);
    let p = run(at, centre, c);
    // the normal after the rows: the chain run a hair along the surface both ways
    let side = select(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 1.0, 0.0), abs(normal0.x) > 0.9);
    let t1 = normalize(cross(normal0, side));
    let t2 = cross(normal0, t1);
    let e = 0.002;
    let across = cross(run(at + t1 * e, centre, c) - p, run(at + t2 * e, centre, c) - p);
    let n = outward(across, run(at + normal0 * e, centre, c) - p, e);
    var world = m.model * vec4f(p, 1.0);
    let size = max(length(m.model[0].xyz), 1e-4);
    world.x += glitched((world.y - m.model[3].y) / size) * size;
    // the placement scales evenly, so its turn is the normals' too
    let normal = (m.model * vec4f(n, 0.0)).xyz;
    if hull {
        // Outline is a share of the picture's height (0.536 is the height the camera sees a unit away)
        let far = (m.clip * world).w;
        world = vec4f(world.xyz + normalize(normal) * m.surface.y * 24.0 / 1080.0 * 0.536 * far, 1.0);
    }
    return VOut(aged(m.clip * world, copy), normal, world.xyz, faded(copy), select(0.0, 1.0, hull), placed(v.pos, v.node),
        v.uv, v.layer, v.colour, v.look);
}
@fragment fn fs(o: VOut) -> @location(0) vec4f {
    // read before any branch: a texture is sampled in uniform control flow (filtered, not a level, for the
    // faces: mipless, so the same)
    let image = textureSample(paint_tex, paint_smp, o.uv, max(i32(o.layer), 0)).rgb;
    let own = o.colour * select(vec3f(1.0), image, o.layer >= 0.0);
    let look = surfaced(o);
    let t = texture_amount();
    // Toon's outline stays its ink, Dissolve's rim its colour
    if t <= 0.0 || o.hull > 0.5 || dissolve_rim(o.rest) { return look; }
    if surface_is(SURFACE_HOLOGRAM) || surface_is(SURFACE_XRAY) || surface_is(SURFACE_IRIDESCENT) {
        // a see-through glow (`Key::Glass`, added up): the paint only colours it; how much shows (lines,
        // rim, fill) stays the surface's. An opaque painted face on every layer added up to a white blob.
        // A Colour picked mixes half into the paint as `tint` saturates (user, 2026-12-02: at Texture 1 it did
        // nothing; replacing the paint hid the model's colours)
        let glow = look.rgb / max(look.a, 1e-6);
        let colour = select(m.surface.z, m.surface.w, surface_is(SURFACE_IRIDESCENT));
        let paint = t * (1.0 - 0.5 * min(colour * 8.0, 1.0));
        return vec4f(mix(glow, pow(min(own, vec3f(1.0)), vec3f(1.0 / 2.2)), paint) * look.a, look.a);
    }
    let view = normalize(vec3f(0.0, 0.0, 4.0) - o.world);
    world_at = o.world;
    var n = normalize(o.normal);
    if dot(n, view) < 0.0 { n = -n; }
    // gloss and metal (`o.look`): a coat reflecting the Light's surround, stronger at a glance (Schlick), a
    // metal's in its own colour and with no diffuse under it. 0.1 face-on, not the physical 0.04: at 0.04 a
    // car's clear coat read as plastic (user, 2026-11-20)
    let gloss = o.look.x;
    let metal = o.look.y;
    let glance = pow(1.0 - max(dot(n, view), 0.0), 5.0);
    let mirror = surround_at(reflect(-view, n), 1.0 - gloss) * mix(vec3f(0.1 + 0.9 * glance), own, metal) * gloss;
    var lit = shade(n, view) * own * (1.0 - metal * gloss) + mirror;
    // Toon: the paint under its flat bands, no gloss (a highlight would cut across the bands)
    if surface_is(SURFACE_TOON) { lit = banded(shade(n, view)) * own; }
    // Beads' Solid fades the solid under the beads, painted or not
    let solid = select(1.0, m.surface.y, surface_is(SURFACE_BEADS));
    let painted = vec4f(pow(min(lit, vec3f(1.0)), vec3f(1.0 / 2.2)), 1.0) * o.fade * solid;
    return mix(look, painted, t);
}
// Toon's light in flat bands, its hue kept. The bottom band is a tenth of full, but no brighter than the
// light itself where that is darker still (under Studio it never is), so a dark light (Strobe between
// flashes, Neon rim's front) leaves Toon dark instead of an even grey
fn banded(lit: vec3f) -> vec3f {
    let l = max(max(lit.r, lit.g), max(lit.b, 1e-4));
    let bands = m.look.w;
    let step = min(floor(l * bands), bands - 1.0) / (bands - 1.0);
    return lit / l * mix(0.1, 1.0, step) * min(l / 0.06, 1.0);
}
// Dissolve's noise at the point at rest (so the holes stay on the surface as rows move it), 0..1: a hole
// where it is under `dissolve_gone()`
fn dissolve_noise(rest: vec3f) -> f32 {
    let f = mix(2.0, 9.0, m.surface.y);
    // Drift (`more.x`) slides the noise round a closed loop on a fixed 32-beat round, so it is how far the
    // holes crawl, never how fast (as Beads' Drift), and wraps without a seam
    let lap = TAU * m.frame.y / 32.0;
    let crawl = vec3f(cos(lap), sin(lap * 2.0) * 0.5, sin(lap)) * m.more.x * 3.0;
    return clamp((noise3(rest * f + crawl) + noise3(rest * f * 2.1 + vec3f(17.0) + crawl * 1.3) * 0.5) * 0.6 + 0.5, 0.0, 1.0);
}
fn dissolve_gone() -> f32 { return m.surface.x * 1.1 - 0.05; }
// on Dissolve's rim round a hole (Edge wide)
fn dissolve_rim(rest: vec3f) -> bool {
    if !surface_is(SURFACE_DISSOLVE) || m.surface.x <= 0.0 { return false; }
    let v = dissolve_noise(rest);
    return v >= dissolve_gone() && v < dissolve_gone() + m.surface.z * 0.15;
}
// the Surface's look, as before Texture
fn surfaced(o: VOut) -> vec4f {
    let view = normalize(vec3f(0.0, 0.0, 4.0) - o.world);
    world_at = o.world;
    // both sides lit: a mesh's winding says nothing (a plane, a deformer turning a face round)
    var n = normalize(o.normal);
    let facing = dot(n, view);
    if facing < 0.0 { n = -n; }
    if o.hull > 0.5 {
        // of the shell only the side turned away shows, round the silhouette: no winding needed
        if facing > 0.0 { discard; }
        // Ink (`more.x`): black at 0, as before, fading into its vivid colour, unlit, so it shows on black
        let ink = mix(vec3f(0.01), pow(vivid(m.more.x), vec3f(1.0 / 2.2)), min(m.more.x * 8.0, 1.0));
        return vec4f(ink, 1.0) * o.fade;
    }
    if surface_is(SURFACE_DISSOLVE) && m.surface.x > 0.0 {
        // Dissolve: holes where a noise of the point at rest is under Amount, a rim of Colour round them
        let v = dissolve_noise(o.rest);
        let gone = dissolve_gone();
        if v < gone { discard; }
        if v < gone + m.surface.z * 0.15 { return vec4f(pow(tint(m.surface.w), vec3f(1.0 / 2.2)), 1.0) * o.fade; }
    }
    if surface_is(SURFACE_TOON) {
        // Toon: the light in flat bands (`banded`), its hue kept
        let c = banded(shade(n, view)) * tint(m.surface.z);
        return vec4f(pow(min(c, vec3f(1.0)), vec3f(1.0 / 2.2)), 1.0) * o.fade;
    }
    if surface_is(SURFACE_HOLOGRAM) {
        // Hologram: lines across the object's height, a whole number of them over its 2 units, moved up
        // by that height once a cycle (`surface.w` its phase), so it wraps without a jump
        let size = length(m.model[0].xyz);
        let y = (o.world.y - m.model[3].y) / max(size, 1e-4);
        let s = fract(y * m.look.w * 0.5 - m.surface.w * m.look.w);
        let line = 1.0 - smoothstep(0.12, 0.3, abs(s - 0.5));
        let edge = pow(1.0 - abs(facing), 1.5);
        let knocked = select(1.0, 0.45, glitched(y) != 0.0);
        let w = clamp((0.06 + line * 0.7) * (0.25 + edge * 1.5), 0.0, 1.0) * knocked;
        // added up, seen through (`Key::Glass`): premultiplied as the dots are
        return vec4f(pow(tint(m.surface.z), vec3f(1.0 / 2.2)) * w, w) * o.fade;
    }
    if surface_is(SURFACE_XRAY) {
        // X-ray: added up, seen through (`Key::Glass`) as Hologram is: bright where the surface turns away,
        // sharper by Edge, Fill on the faces turned to the view
        let rim = pow(1.0 - abs(facing), mix(0.8, 6.0, m.surface.x));
        let w = clamp(m.surface.y * 0.35 + rim * 0.9, 0.0, 1.0);
        return vec4f(pow(tint(m.surface.z), vec3f(1.0 / 2.2)) * w, w) * o.fade;
    }
    if surface_is(SURFACE_IRIDESCENT) {
        // Iridescent: X-ray's glow, its hue running round the wheel toward the rim by Shift (a little by height
        // too, so a round body is not one ring of each colour), and a grid on the point at rest (so rows never
        // slide it) dimming the film between its lines by Mesh
        let turned = 1.0 - abs(facing);
        let rim = pow(turned, mix(0.8, 5.0, m.surface.x));
        // 12 cells a unit (24 across the object; 48 were finer than a pixel on a small object, user 2026-11-20)
        let g = abs(fract(o.rest * 12.0) - vec3f(0.5));
        let line = smoothstep(0.38, 0.5, max(g.x, max(g.y, g.z)));
        let w = clamp((0.2 + rim * 0.9) * (1.0 - m.surface.y * 0.7 * (1.0 - line)), 0.0, 1.0);
        let hue = fract(m.surface.w + m.surface.z * (turned * 0.6 + n.y * 0.15));
        let c = mix(vec3f(1.0), vivid(hue), min(m.surface.w * 8.0, 1.0));
        return vec4f(pow(c, vec3f(1.0 / 2.2)) * w, w) * o.fade;
    }
    // the composition holds sRGB-encoded values; premultiplied, so a Trail's fading copies see-through
    // and Beads' solid fades by Solid
    let solid = select(1.0, m.surface.y, surface_is(SURFACE_BEADS));
    return vec4f(pow(min(shade(n, view), vec3f(1.0)), vec3f(1.0 / 2.2)), 1.0) * o.fade * solid;
}";

/// Wireframe: each line segment of the mesh a quad `Line` wide on screen (wgpu draws lines one
/// pixel wide), seen through: no depth test. Lit by the Light as faces are (user, 2026-11-20), each
/// line facing the way its point lies from its copy's middle, less the share along the line (`lit_line`).
pub(crate) const WIRE_SHADER: &str = "
struct LIn { @location(0) a: vec3f, @location(1) b: vec3f, @location(2) corner: f32, @location(3) node: f32,
    @location(4) along: vec2f }
struct LOut { @builtin(position) clip: vec4f, @location(0) @interpolate(flat) fade: f32, @location(1) along: f32,
    @location(2) near: f32, @location(3) normal: vec3f, @location(4) world: vec3f }
// a line has no surface, so its normal is made: the way its point `p` lies from its copy's middle
// (`middle`), less the share along the line (`dir`), so a sphere's lines face as its surface does, a
// cube's edge halfway between its two faces, and a rim line is turned away from the view
fn line_normal(p: vec3f, middle: vec3f, dir: vec3f) -> vec3f {
    let out = p - middle;
    let across = out - dot(out, dir) * dir;
    return select(out, across, dot(across, across) > 1e-8);
}
@vertex fn vs(l: LIn, @builtin(instance_index) copy: u32) -> LOut {
    let a = placed(l.a, l.node);
    let b = placed(l.b, l.node);
    // a line flies apart in one piece: its middle stands for a face's centre
    let middle = (a + b) * 0.5;
    let c = copy_of(copy);
    let ra = run(a, middle, c);
    let rb = run(b, middle, c);
    let wa = m.model * vec4f(ra, 1.0);
    let wb = m.model * vec4f(rb, 1.0);
    let pa = m.clip * wa;
    let pb = m.clip * wb;
    let corner = u32(l.corner + 0.5);
    // corners 0, 1, 2 and 3, 4, 5: two triangles; which end, which side
    let end = select(0.0, 1.0, corner == 1u || corner == 2u || corner == 4u);
    let side = select(-1.0, 1.0, corner == 2u || corner == 4u || corner == 5u);
    let aspect = m.clip[1][1] / m.clip[0][0];
    let screen = (pb.xy / pb.w - pa.xy / pa.w) * vec2f(aspect, 1.0);
    let dir = normalize(select(screen, vec2f(1.0, 0.0), length(screen) < 1e-6));
    // Line is a share of the picture's height, so a thumbnail and the output look alike
    let width = (0.6 + m.surface.x * 6.0) / 1080.0;
    let p = mix(pa, pb, end);
    // how far along its line at rest (`mesh::line_distances`), so the dashes stay on the object as rows move it
    let along = mix(l.along.x, l.along.y, end);
    // Depth (`more.x`): an end at the back of the object (toward -z from its middle) dimmed, nearly gone at 1
    let z = clamp((mix(wa.z, wb.z, end) - m.model[3].z) / max(length(m.model[0].xyz), 1e-4), -1.0, 1.0);
    let near = 1.0 - m.more.x * 0.92 * (1.0 - smoothstep(-1.0, 0.6, z));
    // the copy's middle: where the rows take the middle of the unit ball (a Ring's copy, a shard's flight)
    let centre = run(vec3f(0.0), vec3f(0.0), c);
    let line = rb - ra;
    let made = line_normal(mix(ra, rb, end), centre, line / max(length(line), 1e-6));
    let normal = (m.model * vec4f(made, 0.0)).xyz;
    let at = p + vec4f(vec2f(-dir.y, dir.x) / vec2f(aspect, 1.0) * side * width * p.w, 0.0, 0.0);
    return LOut(at, faded(copy), along, near, normal, mix(wa, wb, end).xyz);
}
// the light at normal `n`, eased so a glowing line reads full where a face would be well lit (its key full
// on reads 1, half of it 0.95, Studio's least 0.36; guesses) yet goes to nothing with the light
fn line_light(n: vec3f, view: vec3f) -> vec3f {
    let light = max(shade(n, view), vec3f(0.0));
    return min(light * 1.25 / (light + vec3f(0.15)), vec3f(1.0));
}
// how bright a line is under the Light (0..1 a channel): the light at its made normal, and what that leaves
// dark filled in by the light on a line facing the view. The made normal alone left lines sideways to the
// view dark under Studio (a flat logo's outlines, a model's lines facing away: user, 2026-11-20), so under
// Studio every line is full again, as before it was lit; a coloured made light keeps its colour (Duo's
// sides), and where both are dark it stays dark (Strobe between flashes, Neon rim's and Backlit's front,
// Beam off its strip)
fn lit_line(o: LOut) -> vec3f {
    world_at = o.world;
    let view = normalize(vec3f(0.0, 0.0, 4.0) - o.world);
    var n = normalize(o.normal + vec3f(1e-6));
    if dot(n, view) < 0.0 { n = -n; }
    let made = line_light(n, view);
    let facing = line_light(view, view);
    return min(made + (1.0 - max(made.r, max(made.g, made.b))) * facing, vec3f(1.0));
}
@fragment fn fs(o: LOut) -> @location(0) vec4f {
    // Dash (`surface.z`): six dashes a unit, moved one on per Every (`surface.w` its phase), longer gaps higher
    if m.surface.z > 0.0 && fract(o.along * 6.0 - m.surface.w) > 1.0 - m.surface.z * 0.85 { discard; }
    // see-through where the light leaves it dark, premultiplied as a Trail's fading copy is
    let level = lit_line(o);
    let shows = max(level.r, max(level.g, level.b));
    return vec4f(pow(tint(m.surface.y), vec3f(1.0 / 2.2)) * level, shows) * o.fade * o.near;
}";

/// Particles: glowing dots spread evenly over the surface (`mesh::Mesh::dot_floats`), each a
/// screen quad of its own size, twinkling by itself; fewer where the light does not reach, so the
/// form still reads. Added up (no depth test): where they crowd they glow. Its Glow is a halo per
/// dot, not Bloom's chain, which works on a whole layer and would blur every other dot too.
pub(crate) const DOTS_SHADER: &str = "
struct DOut { @builtin(position) clip: vec4f, @location(0) at: vec2f, @location(1) colour: vec3f,
    @location(2) @interpolate(flat) fade: f32 }
// one instance a dot (`SIn`), six vertices a copy: its quad's corners, the cloners' copies by the vertex number
@vertex fn vs(d: SIn, @builtin(vertex_index) index: u32) -> DOut {
    let copy = index / 6u;
    let corner = index % 6u;
    let at = placed(d.pos, d.node);
    let normal0 = placed_normal(d.normal, d.node);
    let c = copy_of(copy);
    var p = run(at, at, c);
    let e = 0.002;
    let side = select(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 1.0, 0.0), abs(normal0.x) > 0.9);
    let t1 = normalize(cross(normal0, side));
    let across = cross(run(at + t1 * e, at, c) - p, run(at + cross(normal0, t1) * e, at, c) - p);
    let n = outward(across, run(at + normal0 * e, at, c) - p, e);
    // Particles' Shed (`more.x`): that share of the dots (by seed) lifts off along its normal and rises,
    // fading, born again on the surface every 4 beats, each at its own time
    var gone = 0.0;
    if surface_is(SURFACE_PARTICLES) && fract(d.seed * 11.13) < m.more.x {
        gone = fract(m.frame.y * 0.25 + fract(d.seed * 23.7));
        p += normalize(n) * gone * 0.7 + vec3f(0.0, gone * gone * 0.4, 0.0);
    }
    let world = m.model * vec4f(p, 1.0);
    let view = normalize(vec3f(0.0, 0.0, 4.0) - world.xyz);
    var normal = normalize((m.model * vec4f(n, 0.0)).xyz);
    if dot(normal, view) < 0.0 { normal = -normal; }
    world_at = world.xyz;
    let light = shade(normal, view);
    let lit = clamp(dot(light, vec3f(0.333)), 0.0, 1.5);
    // a coloured light colours the dots (their brightness is `lit`)
    let hue = light / max(max(light.r, light.g), max(light.b, 1e-4));
    // the floors below (a few dots in the shade, Points never darker than 0.3) are kept where the light is
    // at least Studio's least (0.06), and go to nothing with it, so a dark light (Strobe between flashes)
    // leaves the dots dark
    let dark = min(max(max(light.r, light.g), light.b) / 0.06, 1.0);
    // Points: every corner (or Density's dots) one dot of one size, lit by the light but never gone
    let points = surface_is(SURFACE_POINTS);
    // sparse in shade: a dot shows where its seed is under the light, and a quarter of them in the shade
    // (0.08 left the shaded side unread, user 2026-11-20; a guess)
    let shows = select(select(0.0, 1.0, fract(d.seed * 7.31) < lit * 1.2 + 0.25 * dark), 1.0, points);
    let offset = vec2f(
        select(-1.0, 1.0, corner == 1u || corner == 2u || corner == 4u),
        select(-1.0, 1.0, corner == 2u || corner == 4u || corner == 5u),
    );
    let aspect = m.clip[1][1] / m.clip[0][0];
    // mixed sizes, a share of the picture's height; the halo makes the quad bigger
    var size = (1.0 + m.surface.y * 10.0) * mix(0.5, 1.5, fract(d.seed * 3.17)) * (1.0 + m.surface.z * 4.0) / 1080.0;
    // up to 31 at Size 1, as before up to the default and a little past it
    if points { size = (1.0 + m.surface.x * 8.0 + pow(m.surface.x, 6.0) * 22.0) / 1080.0; }
    let clip = m.clip * world;
    let twinkle = 0.55 + 0.45 * sin(m.frame.x * mix(1.5, 5.0, fract(d.seed * 5.3)) + d.seed * 40.0);
    // colour runs across the object, not per dot
    var colour = tint(m.surface.w + p.y * 0.08 * select(0.0, 1.0, m.surface.w > 0.0)) * hue * twinkle * shows * dark;
    let level = clamp(lit, 0.3 * dark, 1.0);
    if points { colour = tint(m.surface.y) * hue * level; }
    // Texture: the file's colour at the dot, lit as Points are, twinkling and sparse as Particles are
    let painted = own_at(d.uv, d.layer, d.colour) * hue * level * select(twinkle * shows, 1.0, points);
    colour = mix(colour, painted, texture_amount());
    colour *= 1.0 - gone;
    return DOut(clip + vec4f(offset * size / vec2f(aspect, 1.0) * clip.w * shows, 0.0, 0.0), offset, colour, faded(copy));
}
@fragment fn fs(o: DOut) -> @location(0) vec4f {
    let r = length(o.at);
    // a hard core, and a halo as wide as Glow says
    let halo = 1.0 + m.surface.z * 4.0;
    let core = smoothstep(1.0 / halo, 0.6 / halo, r);
    let glow = exp(-r * r * 6.0) * m.surface.z * 0.6;
    let w = clamp(core + glow, 0.0, 1.0) * select(0.0, 1.0, r < 1.0);
    return vec4f(pow(o.colour, vec3f(1.0 / 2.2)) * w, w) * o.fade;
}";

/// Particles, Points, Beads and Voxels draw one instance per dot of the mesh (`mesh::Mesh::dot_floats`,
/// `DOT_ATTRIBUTES`), and the cloners' copies by the vertex number: the instance number is taken. Each
/// runs the chain once per vertex, on the dot.
pub(crate) const SAMPLES_SHADER: &str = "
struct SIn { @location(0) pos: vec3f, @location(1) normal: vec3f, @location(2) seed: f32, @location(3) node: f32,
    @location(4) uv: vec2f, @location(5) layer: f32, @location(6) colour: vec3f }
// the normal at `at` after the rows, as the other passes find it
fn normal_after(at: vec3f, normal0: vec3f, p: vec3f, c: Copy) -> vec3f {
    let e = 0.002;
    let side = select(vec3f(1.0, 0.0, 0.0), vec3f(0.0, 1.0, 0.0), abs(normal0.x) > 0.9);
    let t1 = normalize(cross(normal0, side));
    let across = cross(run(at + t1 * e, at, c) - p, run(at + cross(normal0, t1) * e, at, c) - p);
    return normalize(outward(across, run(at + normal0 * e, at, c) - p, e));
}";

/// Beads: small balls on the surface where Cover's patch is, the plain white solid (`MESH_SHADER`)
/// drawn under them in the same pass. Each bead is a screen quad drawn as a lit ball, with the ball's
/// depth, so beads and solid hide each other as solids do. The patch is a cap of the object's own
/// directions round a centre that wanders by Drift on a fixed 32-beat round, so Drift is how far it
/// goes, never how fast (no value scales time).
pub(crate) const BEADS_SHADER: &str = "
struct BOut { @builtin(position) clip: vec4f, @location(0) at: vec2f, @location(1) centre: vec3f, @location(2) radius: f32,
    @location(3) @interpolate(flat) fade: f32, @location(4) @interpolate(flat) age: vec2f, @location(5) @interpolate(flat) own: vec3f }
@vertex fn vs(b: SIn, @builtin(vertex_index) index: u32) -> BOut {
    let copy = index / 6u;
    let corner = index % 6u;
    let at = placed(b.pos, b.node);
    // the patch's middle, wandering: half a turn each way and a little up and down at Drift 1
    let lap = TAU * m.frame.y / 32.0;
    let middle = turned(turned(vec3f(0.0, 0.0, 1.0), 1u, m.surface.z * 0.7 * sin(lap * 2.0)), 0u, m.surface.z * 3.14159 * sin(lap));
    // Cover 0 none, 1 the whole object; beads shrink to nothing over the patch's border
    let edge = 1.0 - m.surface.x * 2.3;
    let inside = smoothstep(edge, edge + 0.15, dot(normalize(at + vec3f(1e-5)), middle));
    let c = copy_of(copy);
    let p = run(at, at, c);
    let n = normal_after(at, placed_normal(b.normal, b.node), p, c);
    // a little sunk into the surface, mixed sizes round Size
    let r = m.look.w * mix(0.7, 1.15, b.seed) * inside;
    let centre = (m.model * vec4f(p + n * r * 0.55, 1.0)).xyz;
    let radius = r * length(m.model[0].xyz);
    let offset = vec2f(
        select(-1.0, 1.0, corner == 1u || corner == 2u || corner == 4u),
        select(-1.0, 1.0, corner == 2u || corner == 4u || corner == 5u),
    );
    // the camera does not turn, so a quad facing it is a square in the world
    let clip = m.clip * vec4f(centre + vec3f(offset * radius, 0.0), 1.0);
    // a Trail's copies: older ones further back and fainter, as `aged` and `faded` make the faces
    return BOut(aged(clip, copy), offset, centre, radius, faded(copy), age(copy), own_at(b.uv, b.layer, b.colour));
}
struct BFrag { @location(0) colour: vec4f, @builtin(frag_depth) depth: f32 }
@fragment fn fs(o: BOut) -> BFrag {
    let d = dot(o.at, o.at);
    if d > 1.0 || o.radius <= 0.0 { discard; }
    let n = vec3f(o.at, sqrt(1.0 - d));
    let point = o.centre + n * o.radius;
    let clip = m.clip * vec4f(point, 1.0);
    world_at = point;
    let view = normalize(vec3f(0.0, 0.0, 4.0) - point);
    let lit = shade(n, view) * mix(tint(m.surface.w), o.own, texture_amount());
    let depth = (clip.z / clip.w + o.age.x) / o.age.y;
    return BFrag(vec4f(pow(min(lit, vec3f(1.0)), vec3f(1.0 / 2.2)), 1.0) * o.fade, depth);
}";

/// Voxels: the object rebuilt from cubes on a grid. Each dot of the mesh, after the rows, is snapped to
/// the grid's cell it is in and draws that cell's cube, so as the object moves cubes pop in and out.
/// The grid is the space the rows work in (the unit ball), so the Placement's turn turns it with the
/// object. Dots in one cell draw the same cube; depth keeps one.
pub(crate) const VOXELS_SHADER: &str = "
struct XOut { @builtin(position) clip: vec4f, @location(0) normal: vec3f, @location(1) world: vec3f,
    @location(2) @interpolate(flat) fade: f32, @location(3) @interpolate(flat) own: vec3f }
@vertex fn vs(x: SIn, @builtin(vertex_index) index: u32) -> XOut {
    let copy = index / 36u;
    let k = index % 36u;
    let p = run(placed(x.pos, x.node), placed(x.pos, x.node), copy_of(copy));
    let cell = m.look.w;
    let middle = (floor(p / cell) + 0.5) * cell;
    // face k / 6: an axis and a side; corner k % 6 of its two triangles
    let face = k / 6u;
    let axis = face / 2u;
    let side = select(-1.0, 1.0, face % 2u == 1u);
    let j = k % 6u;
    let u = select(-1.0, 1.0, j == 1u || j == 2u || j == 4u);
    let v = select(-1.0, 1.0, j == 2u || j == 4u || j == 5u);
    var n = vec3f(0.0);
    var corner = vec3f(0.0);
    if axis == 0u { n = vec3f(side, 0.0, 0.0); corner = vec3f(side, u, v); }
    else if axis == 1u { n = vec3f(0.0, side, 0.0); corner = vec3f(u, side, v); }
    else { n = vec3f(0.0, 0.0, side); corner = vec3f(u, v, side); }
    // Build (`more.y` on, `more.x` its phase): rows of cubes grow in from the bottom of the unit ball over
    // the first 80 % of the cycle, hold, then all shrink away over the last 10 %
    var built = 1.0;
    if m.more.y > 0.0 {
        let level = m.more.x / 0.8 * 1.2 - 0.1;
        built = clamp((level - (middle.y + 1.0) * 0.5) / 0.1, 0.0, 1.0) * (1.0 - smoothstep(0.9, 1.0, m.more.x));
    }
    // Gap shrinks each cube in its cell
    let half = cell * 0.5 * (1.0 - m.surface.y * 0.7) * built;
    let world = m.model * vec4f(middle + corner * half, 1.0);
    return XOut(aged(m.clip * world, copy), (m.model * vec4f(n, 0.0)).xyz, world.xyz, faded(copy), own_at(x.uv, x.layer, x.colour));
}
@fragment fn fs(o: XOut) -> @location(0) vec4f {
    let view = normalize(vec3f(0.0, 0.0, 4.0) - o.world);
    world_at = o.world;
    var n = normalize(o.normal);
    if dot(n, view) < 0.0 { n = -n; }
    let lit = shade(n, view) * mix(tint(m.surface.z), o.own, texture_amount());
    return vec4f(pow(min(lit, vec3f(1.0)), vec3f(1.0 / 2.2)), 1.0) * o.fade;
}";

/// `vivid`, the one palette, as `UNIFORM` has it, without a clip's own colours (a preset has none).
pub(crate) fn vivid_wgsl() -> String {
    let from = UNIFORM.find("fn vivid(").expect("UNIFORM defines vivid");
    let to = UNIFORM[from..].find("\n}").expect("vivid ends") + from + 2;
    format!("fn owns() -> bool {{ return false; }}\nfn own_loop(x: f32) -> vec3f {{ return vec3f(x); }}\n{}", &UNIFORM[from..to])
}

/// `spectrum(x)` out of `UNIFORM`, reading the mesh pass's `m.spec`, so 2D passes and meshes hear alike.
pub(crate) fn spectrum_wgsl() -> String {
    let from = UNIFORM.find("fn spectrum(").expect("UNIFORM defines spectrum");
    let to = UNIFORM[from..].find("\n}").expect("spectrum ends") + from + 2;
    format!("{}\n", UNIFORM[from..to].replace("u.spec", "m.spec"))
}

/// A 3D clip's source step: its mesh pass's picture, un-premultiplied (see the module's text), read
/// from the share of it the pass drew (`Values::drawn_share`).
pub(crate) const OBJECT_FRAGMENT: &str = "
@fragment fn fs(v: V) -> @location(0) vec4f {
    let s = textureSample(tex, smp, v.uv * vec2f(u.p.x, u.p.y));
    // dots added up (Particles) go past 1: what crowds glows brighter, still opaque, clipped at white
    // as every source is without HDR boost
    let a = min(s.a, 1.0);
    return vec4f(min(s.rgb / max(a, 1e-4), vec3f(1.0)), a);
}";

/// A copy that keeps alpha, for the scale up of a layer drawn smaller and the Keep of a clip going
/// out: through `BLIT_FRAGMENT` (alpha 1) a 3D clip's see-through parts turned black there.
pub(crate) const KEEP_FRAGMENT: &str = "
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
@fragment fn fs(v: V) -> @location(0) vec4f { return textureSample(tex, smp, v.uv); }";
