fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    var f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    let bottom = mix(hash(i), hash(i + vec2f(1.0, 0.0)), f.x);
    let top = mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), f.x);
    return mix(bottom, top, f.y);
}
fn contour_height(q: vec2f, t: f32, kick: f32) -> f32 {
    let flow = vec2f(cos(u.p.z * 6.2831853), sin(u.p.z * 6.2831853));
    var p = q * (0.8 + 4.2 * u.p.y) + flow * t * 0.05;
    var h = 0.0;
    var a = 0.5;
    for (var i = 0; i < 4; i++) {
        h += a * noise(p);
        p = p * 2.03 + 1.7;
        a *= 0.5;
    }
    return h + 0.15 * u.q[0].y * kick;
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let kick = exp(-fract(u.beat) * 5.0);
    let h = contour_height(q, t, kick);
    // the slope from two more samples (no fwidth), so every line is as thin on a steep slope as a flat one
    let e = 0.002;
    let g = vec2f(contour_height(q + vec2f(e, 0.0), t, kick) - h, contour_height(q + vec2f(0.0, e), t, kick) - h) / e;
    let lines = 6.0 + floor(u.p.x * 24.0 + 0.5);
    let v = h * lines - t * 0.15;
    let d = abs(fract(v + 0.5) - 0.5) / max(length(g) * lines, 0.001);
    // floor(p * 4 + 0.5): none, then every 10th, 5th, 4th or 2nd line bold
    let pick = floor(u.p.w * 4.0 + 0.5);
    let every = select(select(select(2.0, 4.0, pick < 3.5), 5.0, pick < 2.5), 10.0, pick < 1.5);
    let level = floor(v + 0.5);
    let major = pick > 0.5 && abs(level - every * floor(level / every + 0.5)) < 0.5;
    let w = (0.0004 + 0.0025 * u.q[0].x) * select(1.0, 2.3, major);
    let bright = select(select(0.55, 1.0, pick < 0.5), 1.0, major);
    let line = (1.0 - smoothstep(w, w + 0.0015, d)) * bright;
    let tint = select(vivid(h * 2.0), own_ramp(clamp(h, 0.0, 1.0)), owns());
    return line * mix(vec3f(1.0), tint, u.q[0].z);
}
