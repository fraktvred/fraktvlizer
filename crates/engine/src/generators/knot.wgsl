fn knot_rot(v: vec2f, a: f32) -> vec2f {
    let c = cos(a);
    let s = sin(a);
    return vec2f(c * v.x - s * v.y, s * v.x + c * v.y);
}
// A (pk, qk) torus knot: a strand that goes pk times round a ring of radius 1 and qk times round its tube.
// Each of the pk turns round the ring is one copy of the strand's cross-section, turned by qk / pk of the angle.
// Returns the distance and how far along the knot (0..1) the nearest point is.
fn knot_map(p: vec3f, pk: f32, qk: f32, thick: f32) -> vec2f {
    let a = atan2(p.z, p.x);
    let c0 = vec2f(length(p.xz) - 1.0, p.y);
    var best = 1e9;
    var along = 0.0;
    for (var i = 0; i < 3; i++) {
        if f32(i) >= pk { break; }
        let ai = a + 6.2831853 * f32(i);
        let c = knot_rot(c0, ai * qk / pk) - vec2f(0.42, 0.0);
        let d = length(c) - thick;
        if d < best {
            best = d;
            along = ai / (6.2831853 * pk);
        }
    }
    return vec2f(best, along);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    // floor(p * 5 + 0.5): 2 × 3 (trefoil), 2 × 5, 3 × 4, 3 × 5, 2 × 7, 3 × 7
    let k = i32(floor(u.p.x * 5.0 + 0.5));
    var pks = array<f32, 6>(2.0, 2.0, 3.0, 3.0, 2.0, 3.0);
    var qks = array<f32, 6>(3.0, 5.0, 4.0, 5.0, 7.0, 7.0);
    let pk = pks[k];
    let qk = qks[k];
    let beat = exp(-fract(u.beat) * 4.0);
    let kick = u.p.w;
    let thick = (0.04 + u.p.y * 0.12) * (1.0 + 0.35 * kick * beat);
    let glow_amount = u.p.z;
    let tint = mix(vec3f(1.0), vivid(t * 0.01 + 0.3), u.q[0].x);

    let ro = vec3f(0.0, 0.0, -4.4);
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let rd = normalize(vec3f(sp, 1.5));
    // the knot turns, not the camera
    let spin = t * 0.25;
    let tilt = 0.9 + 0.3 * sin(t * 0.13);

    var d = 1.5;
    var hit = false;
    var glow = 0.0;
    var m = vec2f(0.0);
    var q = vec3f(0.0);
    for (var i = 0; i < 90; i++) {
        let p = ro + rd * d;
        let py = knot_rot(p.yz, tilt);
        let pxz = knot_rot(vec2f(p.x, py.y), spin);
        q = vec3f(pxz.x, py.x, pxz.y);
        m = knot_map(q, pk, qk, thick);
        glow += exp(-max(m.x, 0.0) * 10.0);
        if m.x < 0.001 { hit = true; break; }
        d += m.x * 0.6;
        if d > 7.5 { break; }
    }
    var col = tint * glow * 0.012 * glow_amount;
    if hit {
        let e = vec2f(0.002, -0.002);
        let n = normalize(e.xyy * knot_map(q + e.xyy, pk, qk, thick).x + e.yyx * knot_map(q + e.yyx, pk, qk, thick).x
            + e.yxy * knot_map(q + e.yxy, pk, qk, thick).x + e.xxx * knot_map(q + e.xxx, pk, qk, thick).x);
        // the normal is in the knot's turned space; facing is judged against the ray turned the same way
        let ry = knot_rot(rd.yz, tilt);
        let rxz = knot_rot(vec2f(rd.x, ry.y), spin);
        let rq = vec3f(rxz.x, ry.x, rxz.y);
        let face = max(dot(n, -rq), 0.0);
        // a neon tube: white-hot where it faces us, its colour towards the edges
        let neon = mix(tint * 0.5, vec3f(1.0), pow(face, 3.0)) * (0.35 + 0.65 * face);
        // a pulse of light runs round the whole knot once a beat
        let gap = abs(fract(m.y - fract(u.beat)) - 0.5);
        let pulse = kick * 1.5 * exp(-(0.5 - gap) * (0.5 - gap) * 300.0);
        col += neon * (1.0 + 0.5 * kick * beat) + tint * pulse;
    }
    return clamp(col, vec3f(0.0), vec3f(1.0));
}
