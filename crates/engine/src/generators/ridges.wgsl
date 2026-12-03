
fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn vnoise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2f(1.0, 0.0)), s.x), mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), s.x), s.y);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let x = (uv.x - 0.5) * u.aspect;
    let env = exp(-x * x * (1.0 + (1.0 - u.p.z) * 16.0));
    let kick = exp(-fract(u.beat) * 4.0);
    let lines = 10.0 + floor(u.p.x * 60.0);
    // Fill 0: lines rest from 0.18 to 0.88 (the classic look); 1: from the top edge to the bottom
    let top = 0.18 * (1.0 - u.p.w);
    let gap = (0.7 + 0.3 * u.p.w) / lines;
    let rise = env * u.p.y * (0.24 + 0.1 * kick); // the most a line climbs above its resting height here
    // Front to back: each line blacks out what lies below it, so the nearest line that reaches
    // the pixel is the picture. Lines resting more than `rise` below the pixel cannot reach it
    // and are skipped; walking all of them cost a whole 60 fps frame at 4K.
    let nearest = min(lines - 1.0, floor((uv.y + 0.009 + rise - top) / gap));
    for (var i = i32(nearest); i >= 0; i--) {
        let n = vnoise(vec2f(x * 7.0, f32(i) * 1.7 + t * 0.6)) * 0.7 + vnoise(vec2f(x * 19.0, f32(i) * 3.1 - t)) * 0.3;
        let d = uv.y - (top + f32(i) * gap - env * n * n * u.p.y * (0.24 + 0.1 * kick) - 0.004 * n);
        if (d > -0.004) { return vec3f(1.0 - smoothstep(0.0015, 0.0035, abs(d))); }
    }
    return vec3f(0.0);
}
