
fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn hash2(p: vec2f) -> vec2f {
    var q = fract(vec3f(p.xyx) * vec3f(0.1031, 0.103, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.xx + q.yz) * q.zy);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0) * (1.0 + u.p.x * 8.0) + vec2f(t * 0.1, 0.0);
    let i = floor(p);
    let f = fract(p);
    var d1 = 9.0;
    var d2 = 9.0;
    var id = vec2f(0.0);
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let g = vec2f(f32(x), f32(y));
            let r = g + 0.5 + 0.4 * sin(t * 0.8 + 6.2831853 * hash2(i + g)) - f;
            let d = dot(r, r);
            if (d < d1) { d2 = d1; d1 = d; id = i + g; } else if (d < d2) { d2 = d; }
        }
    }
    let width = 0.005 + u.p.y * 0.05;
    let edge = 1.0 - smoothstep(width, width + 0.04, sqrt(d2) - sqrt(d1));
    // some cells light up on each beat and fade before the next
    let lit = step(1.0 - u.p.z * 0.3, hash(id + floor(u.beat) * 7.13)) * exp(-fract(u.beat) * 3.0);
    return vec3f(max(edge, lit * 0.85));
}
