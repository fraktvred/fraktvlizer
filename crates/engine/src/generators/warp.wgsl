
fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let r = length(p);
    let a = atan2(p.y, p.x) / 6.2831853 + 0.5;
    var c = 0.0;
    // three layers of stars, each one star per angular sector
    for (var l = 0; l < 3; l++) {
        let n = floor((80.0 + f32(l) * 67.0) * (0.3 + u.p.x * 1.4));
        let s = floor(a * n);
        let h = hash(vec2f(s, f32(l) * 13.0));
        let pos = fract(h * 9.7 + t * (0.12 + 0.2 * hash(vec2f(f32(l), s))));
        let head = pos * pos * 1.1; // stars speed up as they near the edge
        let along = smoothstep(head - 0.01 - u.p.y * 0.5 * pos * pos * pos, head, r) * step(r, head);
        // distance across the streak: a sector widens with r, the streak must not
        let across = abs(fract(a * n) - (0.2 + 0.6 * h)) * r * 6.2831853 / n;
        c += along * (1.0 - smoothstep(0.0008, 0.002, across)) * pos;
    }
    return vec3f(c * (1.0 + u.p.z * 2.0 * exp(-fract(u.beat) * 5.0)));
}
