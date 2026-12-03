fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn plate(p: vec2f, k: f32, top: f32) -> f32 {
    let n = 1.0 + floor(hash(vec2f(k, 1.0)) * top);
    let m = 1.0 + floor(hash(vec2f(k, 2.0)) * top);
    // n = m cancels to nothing everywhere
    let m2 = select(m, m + 1.0, m == n);
    return cos(n * p.x) * cos(m2 * p.y) - cos(m2 * p.x) * cos(n * p.y);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0) * 6.2831853 + vec2f(0.0, 0.2 * u.audio.y * sin(t * 3.0));
    let top = 2.0 + floor(u.p.x * 8.0 + 0.5);
    let every = in_bars(exp2(floor(u.p.w * 4.0 + 0.5)));
    let s = u.beat / every;
    let k = floor(s);
    let morph = smoothstep(0.0, 0.5 / every, fract(s));
    let f = mix(plate(p, k - 1.0, top), plate(p, k, top), morph);
    let w = (0.02 + 0.12 * u.p.y) * (1.0 + 0.8 * u.audio.x);
    let line = 1.0 - smoothstep(0.0, w, abs(f));
    let g = hash(floor(uv * vec2f(u.aspect, 1.0) * 420.0) + k * 13.0);
    let sand = step(g, line * line) * (0.55 + 0.45 * g);
    return vec3f(mix(line, sand, u.p.z));
}
