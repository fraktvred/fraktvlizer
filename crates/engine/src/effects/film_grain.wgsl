fn grain_hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// smooth between cells so coarse grain is soft, not square
fn grain_noise(q: vec2f, seed: vec2f) -> f32 {
    let i = floor(q) + seed;
    let f = fract(q);
    let s = f * f * (3.0 - 2.0 * f);
    let top = mix(grain_hash(i), grain_hash(i + vec2f(1.0, 0.0)), s.x);
    return mix(top, mix(grain_hash(i + vec2f(0.0, 1.0)), grain_hash(i + 1.0), s.x), s.y);
}
fn fx(uv: vec2f) -> vec3f {
    let c = src(uv);
    // grains of 1 to 4 pixels of a 1080-line picture
    let rows = 1080.0 / mix(1.0, 4.0, u.p.y);
    let q = uv * vec2f(rows * u.aspect, rows);
    // 24 new grains a second, the pattern repeating after 64 so the hash keeps its precision
    let frame = floor(fract(u.time * 24.0 / 64.0) * 64.0);
    let seed = vec2f(frame * 17.0, frame * 31.0);
    let g = vec3f(grain_noise(q, seed), grain_noise(q, seed + 211.0), grain_noise(q, seed + 419.0)) - 0.5;
    let grain = mix(vec3f(g.x), g, u.p.z);
    let l = clamp(dot(c, vec3f(0.2126, 0.7152, 0.0722)), 0.0, 1.0);
    let grained = c + grain * u.p.x * 0.6 * min(4.0 * l * (1.0 - l) + 0.15 * l, 1.0);
    return clamp(grained, vec3f(0.0), max(c, vec3f(1.0)));
}
