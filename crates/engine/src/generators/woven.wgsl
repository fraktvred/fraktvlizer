fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn woven_cross(a: vec2f, b: vec2f) -> f32 { return a.x * b.y - a.y * b.x; }
// Where x sits in the quad a b c d (Inigo Quilez's inverse bilinear), each part 0..1 inside it.
fn woven_inside(x: vec2f, a: vec2f, b: vec2f, c: vec2f, d: vec2f) -> vec2f {
    let e = b - a;
    let f = d - a;
    let g = a - b + c - d;
    let h = x - a;
    let k2 = woven_cross(g, f);
    let k1 = woven_cross(e, f) + woven_cross(h, g);
    let k0 = woven_cross(h, e);
    if abs(k2) < 1e-4 {
        let v = -k0 / k1;
        return vec2f((h.x - f.x * v) / (e.x + g.x * v), v);
    }
    let disc = k1 * k1 - 4.0 * k0 * k2;
    if disc < 0.0 {
        return vec2f(-1.0);
    }
    var v = (-k1 - sqrt(disc)) / (2.0 * k2);
    var w = (h.x - f.x * v) / (e.x + g.x * v);
    if w < 0.0 || w > 1.0 || v < 0.0 || v > 1.0 {
        v = (-k1 + sqrt(disc)) / (2.0 * k2);
        w = (h.x - f.x * v) / (e.x + g.x * v);
    }
    return vec2f(w, v);
}
// A corner of the coarse grid, wandering less than half a cell, shoved further on the beat.
fn woven_corner(k: vec2f, t: f32) -> vec2f {
    let a = u.p.z * 0.42 * (1.0 + u.p.w * 0.5 * exp(-fract(u.beat) * 7.0));
    return k + a * vec2f(sin(t * 0.5 + 6.2831853 * hash(k)), cos(t * 0.4 + 6.2831853 * hash(k + 17.0)));
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    // The corners of a coarse grid wander, and every warped cell is ruled between its four corners, so the fine
    // lines run straight inside a cell and bend only at its border, like stretched fabric. A corner moves less than
    // half a cell, so the cell a pixel lies in is its own or one of the eight round it.
    // 3 + floor(p * 7) rows
    let n = 3.0 + floor(u.p.x * 7.0);
    let c = (uv - 0.5) * vec2f(u.aspect, 1.0) * n;
    let base = floor(c);
    var f = vec2f(-1.0);
    for (var j = -1.0; j <= 1.0; j += 1.0) {
        for (var i = -1.0; i <= 1.0; i += 1.0) {
            let k = base + vec2f(i, j);
            let g = woven_inside(c, woven_corner(k, t), woven_corner(k + vec2f(1.0, 0.0), t), woven_corner(k + vec2f(1.0, 1.0), t),
                woven_corner(k + vec2f(0.0, 1.0), t));
            if f.x < 0.0 && all(g >= vec2f(0.0)) && all(g <= vec2f(1.0)) {
                f = g;
            }
        }
    }
    if f.x < 0.0 {
        return vec3f(0.0);
    }
    // 4 + floor(p * 12) lines a cell
    let m = 4.0 + floor(u.p.y * 12.0);
    let g = f * m;
    // a pixel of a 1080-line picture, in lines (a cell is about a nth of the height)
    let d = abs(fract(g + 0.5) - 0.5) / (m * n / 1080.0);
    let lit = 1.0 - smoothstep(0.4, 1.4, min(d.x, d.y));
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let colour = smoothstep(0.0, 0.1, u.q[0].x);
    return lit * mix(vec3f(1.0), vivid(length(c) / n + u.q[0].x), colour);
}
