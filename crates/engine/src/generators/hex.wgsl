
fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn wrap(x: vec2f, y: vec2f) -> vec2f { return x - y * floor(x / y); }
fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0) * (3.0 + u.p.x * 18.0);
    let s = vec2f(1.0, 1.7320508);
    let a = wrap(p, s) - s * 0.5;
    let b = wrap(p - s * 0.5, s) - s * 0.5;
    let g = select(b, a, dot(a, a) < dot(b, b)); // offset from the nearest hexagon's centre
    let id = p - g;
    let q = abs(g);
    let e = max(dot(q, vec2f(0.5, 0.8660254)), q.x); // 0.5 on the hexagon's edge
    // a ring of cells runs out from the centre on every beat
    let wave = exp(-abs(length(id) - fract(u.beat) * 10.0) * 1.2) * (1.0 - fract(u.beat));
    let shimmer = 0.5 + 0.5 * sin(t * 2.0 + hash(id) * 6.2831853);
    let fill = (1.0 - smoothstep(0.36, 0.4, e)) * max(wave, u.p.z * 0.16 * shimmer);
    return vec3f(smoothstep(0.42, 0.47, e) * u.p.y + fill);
}
