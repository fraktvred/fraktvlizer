
fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn shape(kind: f32, p: vec2f, r: f32) -> f32 {
    if kind < 0.5 { return length(p) - r; }
    if kind < 1.5 { let d = abs(p) - vec2f(r * 0.8); return length(max(d, vec2f(0.0))) + min(max(d.x, d.y), 0.0); }
    if kind < 2.5 { return max(abs(p.x) * 0.866025 + p.y * 0.5, -p.y) - r * 0.5; }
    if kind < 3.5 {
        let q = abs(p);
        let arm = vec2f(r, r * 0.25);
        let d = min(max(q.x - arm.x, q.y - arm.y), max(q.x - arm.y, q.y - arm.x));
        return d;
    }
    if kind < 4.5 { let q = abs(p); return max(q.x * 0.866025 + q.y * 0.5, q.y) - r * 0.866025; }
    let d = abs(p) - vec2f(r * 1.2, r * 0.15);
    return length(max(d, vec2f(0.0))) + min(max(d.x, d.y), 0.0);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let beat = floor(u.beat);
    let kinds = 1.0 + floor(u.p.x * 5.0 + 0.5);
    let kind = floor(hash(vec2f(beat, 3.7)) * kinds);
    let pop = 1.0 + u.p.z * 0.6 * exp(-fract(u.beat) * 6.0);
    let r = (0.08 + u.p.y * 0.35) * pop * (1.0 + 0.4 * u.audio.x);
    // Turn: each beat lands at a new angle, and the shape drifts round between beats
    let a = (hash(vec2f(beat, 9.1)) * 6.2831853 + t * 0.4) * u.q[0].x;
    let c = cos(a);
    let s = sin(a);
    let flat = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let p = vec2f(c * flat.x - s * flat.y, s * flat.x + c * flat.y);
    var d = shape(kind, p, r);
    if u.p.w > 0.01 { d = abs(d) - u.p.w * 0.04; }
    return vec3f(1.0 - smoothstep(0.0, 0.003, d));
}
