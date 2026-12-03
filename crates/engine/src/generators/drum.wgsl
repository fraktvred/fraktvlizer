fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// A mode of a round plate: J_n(rings · r) · cos(n · angle). J_n is its far-field form cos(x - nπ/2 - π/4)
// without the 1/√x fall-off, so a ring is as bold at the rim as near the middle; x is held at 0.4 or
// more so the middle stays finite.
fn drum_mode(r: f32, a: f32, k: f32, top: f32) -> f32 {
    let n = 1.0 + floor(hash(vec2f(k, 1.0)) * top);
    let rings = (10.0 + floor(hash(vec2f(k, 2.0)) * (top + 1.0)) * 5.0) * 1.7;
    return cos(max(rings * r, 0.4) - n * 1.5707963 - 0.7853982) * cos(n * a);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    // the plate's rim is the frame's corners, so the figure fills the whole frame
    let r = length(q) / (0.5 * length(vec2f(u.aspect, 1.0)));
    let a = atan2(q.y, q.x) + t * 0.05;
    let top = 2.0 + floor(u.p.x * 6.0 + 0.5);
    let every = in_bars(exp2(floor(u.p.w * 4.0 + 0.5)));
    let s = u.beat / every;
    let k = floor(s);
    let morph = smoothstep(0.0, 0.5 / every, fract(s));
    let f = mix(drum_mode(r, a, k - 1.0, top), drum_mode(r, a, k, top), morph);
    let kick = exp(-fract(u.beat) * 5.0);
    let w = (0.02 + 0.13 * u.p.y) * (1.0 + 1.2 * u.q[0].x * kick) * (1.0 + 0.8 * u.audio.x);
    let line = 1.0 - smoothstep(w * 0.4, w, abs(f));
    // grains re-rolled 20 times a second, so the sand shimmers
    let g = hash(floor(uv * vec2f(u.aspect, 1.0) * 420.0) + k * 13.0 + floor(t * 20.0));
    let sand = step(g, line * line) * (0.55 + 0.45 * g);
    return mix(line, sand, u.p.z) * mix(vec3f(1.0), vivid(floor(r * 12.0) * 0.083 + t * 0.02), u.q[0].y);
}
