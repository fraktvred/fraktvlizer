fn menger_map(p: vec3f, twist: f32) -> f32 {
    var d = -1e9;
    var s = 1.0;
    var q = p;
    let cs = vec2f(cos(twist), sin(twist));
    for (var i = 0; i < 5; i++) {
        let a = q * s - 2.0 * floor(q * s * 0.5) - 1.0;
        s *= 3.0;
        // r > 1 on two axes is a hole of this level
        let r = abs(1.0 - 3.0 * abs(a));
        d = max(d, (min(max(r.x, r.y), min(max(r.y, r.z), max(r.z, r.x))) - 1.0) / s);
        q = vec3f(q.x * cs.x - q.y * cs.y, q.x * cs.y + q.y * cs.x, q.z);
    }
    return d;
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let kick = u.p.z * exp(-fract(u.beat) * 5.0);
    let twist = u.p.x * (0.4 + 0.3 * sin(t * 0.07));
    let lurch = u.p.z * 0.15 * (floor(u.beat) + smoothstep(0.0, 0.4, fract(u.beat)));
    let ro = vec3f(0.0, 0.0, t * 0.35 + lurch);
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let roll = t * 0.04;
    let cr = vec2f(cos(roll), sin(roll));
    let rd = normalize(vec3f(vec2f(sp.x * cr.x - sp.y * cr.y, sp.x * cr.y + sp.y * cr.x) * 1.2, 1.0));
    var d = 0.0;
    var found = false;
    var steps = 0.0;
    var glow = 0.0;
    for (var i = 0; i < 110; i++) {
        let s = menger_map(ro + rd * d, twist);
        glow += exp(-s * 80.0);
        if s < 0.0005 * (1.0 + d) { found = true; break; }
        d += s;
        steps += 1.0;
        if d > 8.0 { break; }
    }
    let haze = mix(vec3f(1.0), vivid(t * 0.02 + 0.5), u.p.w) * glow * 0.012 * u.p.y * (1.0 + kick);
    if !found { return haze; }
    let p = ro + rd * d;
    let e = vec2f(0.0007, -0.0007);
    let n = normalize(e.xyy * menger_map(p + e.xyy, twist) + e.yyx * menger_map(p + e.yyx, twist)
        + e.yxy * menger_map(p + e.yxy, twist) + e.xxx * menger_map(p + e.xxx, twist));
    let ao = 1.0 - steps / 110.0;
    let lit = 0.04 + 0.96 * max(dot(n, -rd), 0.0);
    let tint = mix(vec3f(1.0), vivid(p.z * 0.15 + length(p.xy)), u.p.w);
    return tint * lit * ao * ao * exp(-d * 0.5) * (1.0 + 0.7 * kick) + haze;
}
