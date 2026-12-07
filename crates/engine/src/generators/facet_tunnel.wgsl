fn facet_hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// A corner's id with x brought back into the `round` cells that go round the tunnel, so the wall closes.
fn facet_wrapped(id: vec2f, round: f32) -> vec2f { return vec2f(id.x - round * floor(id.x / round), id.y); }
// Where corner `id` of the grid sits: pushed off its place by up to `jit` / 2 each way.
fn facet_corner(id: vec2f, jit: f32, round: f32) -> vec2f {
    let k = facet_wrapped(id, round);
    return id + (vec2f(facet_hash(k + 3.1), facet_hash(k.yx + 7.7)) - 0.5) * jit;
}
fn facet_height(id: vec2f, round: f32) -> f32 { return facet_hash(facet_wrapped(id, round) * 1.3 + 9.0); }
// p's weights to the corners a, b, c: all at least 0 inside the triangle.
fn facet_weights(p: vec2f, a: vec2f, b: vec2f, c: vec2f) -> vec3f {
    let v0 = b - a;
    let v1 = c - a;
    let v2 = p - a;
    let d = v0.x * v1.y - v1.x * v0.y;
    let s = (v2.x * v1.y - v1.x * v2.y) / d;
    let v = (v0.x * v2.y - v2.x * v0.y) / d;
    return vec3f(1.0 - s - v, s, v);
}
// A tunnel walled with flat triangles: a square grid in the tunnel's own coordinates (round it, down it), each
// cell cut along one diagonal, every corner at a height of its own, each triangle lit as one flat face.
fn gen(uv: vec2f, t: f32) -> vec3f {
    let c = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let r = max(length(c), 1e-4);
    // 6 + floor(p * 18) cells round
    let n = floor(6.0 + u.p.x * 18.0);
    let jit = u.p.z * 0.7;
    // Speed: turn_so_far(0.094 + u.q[0].x * 1.17) cells flown.
    // shortcut: the turn wraps at 4096 cells and the wall's heights are other ones then, a jump once in 50 minutes
    // at the fastest Speed and 128 BPM
    let flown = turn_so_far(0.094 + u.q[0].x * 1.17);
    // log of the radius keeps the triangles the same shape from the rim to the vanishing point
    let g = vec2f((atan2(c.y, c.x) / 6.2831853 + 0.5) * n, -log(r) * n / 6.2831853 + flown);
    // the triangle holding g: a corner pushed about can reach into the cells next to its own, so those are tried too
    let base = floor(g);
    var found = false;
    var ia = vec2f(0.0);
    var ib = vec2f(0.0);
    var ic = vec2f(0.0);
    var w = vec3f(0.0);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            if found { break; }
            let id = base + vec2f(f32(i), f32(j));
            let v00 = facet_corner(id, jit, n);
            let v11 = facet_corner(id + vec2f(1.0, 1.0), jit, n);
            let lower = facet_weights(g, v00, facet_corner(id + vec2f(1.0, 0.0), jit, n), v11);
            let upper = facet_weights(g, v00, v11, facet_corner(id + vec2f(0.0, 1.0), jit, n));
            if min(lower.x, min(lower.y, lower.z)) >= 0.0 {
                found = true;
                ia = id;
                ib = id + vec2f(1.0, 0.0);
                ic = id + vec2f(1.0, 1.0);
                w = lower;
            } else if min(upper.x, min(upper.y, upper.z)) >= 0.0 {
                found = true;
                ia = id;
                ib = id + vec2f(1.0, 1.0);
                ic = id + vec2f(0.0, 1.0);
                w = upper;
            }
        }
    }
    if !found { return vec3f(0.0); }
    let hs = u.p.y * 1.6;
    let pa = vec3f(facet_corner(ia, jit, n), facet_height(ia, n) * hs);
    let pb = vec3f(facet_corner(ib, jit, n), facet_height(ib, n) * hs);
    let pc = vec3f(facet_corner(ic, jit, n), facet_height(ic, n) * hs);
    var nrm = normalize(cross(pb - pa, pc - pa));
    if nrm.z < 0.0 { nrm = -nrm; }
    // a lamp wandering round the tunnel's axis
    let la = t * 0.5;
    let facing = max(dot(nrm, normalize(vec3f(cos(la), 0.7, 0.45 + 0.4 * sin(la * 0.7)))), 0.0);
    // how deep the triangle's middle is on screen: a band of light runs out along it every two beats, and a
    // whole face catches it at once
    let depth = (ia.y + ib.y + ic.y) / 3.0 - flown;
    let band = pow(0.5 + 0.5 * cos(depth * 0.9 + u.beat * 3.14159265), 5.0);
    let lit = facing * (1.0 - u.q[0].y + 2.2 * u.q[0].y * band);
    // the outline: a pixel and a half of a 1080-line picture soft, in cells (a cell is 2 pi r / n high on screen)
    let soft = min(1.5 * n / (6.2831853 * r * 1080.0), 0.5);
    let line = 1.0 - smoothstep(0.03, 0.03 + soft, min(w.x, min(w.y, w.z)));
    // Edges up to 0.5 brings the outlines in over the faces, above it takes the faces away
    let v = max(lit * (1.0 - smoothstep(0.5, 1.0, u.p.w)), line * smoothstep(0.0, 0.5, u.p.w));
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let tint = mix(vec3f(1.0), vivid(depth * 0.05 + u.q[0].z), smoothstep(0.0, 0.1, u.q[0].z));
    // the family's dark middle, as Tunnel truchet's
    return v * tunnel_far(r, 0.015, 0.3, 0.5, 0.25) * tint;
}
