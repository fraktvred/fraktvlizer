fn fold_map(p: vec3f, ang: f32, tube: f32) -> vec2f {
    var q = p - 3.0 * floor(p / 3.0 + 0.5);
    var scale = 1.0;
    var trap = 100.0;
    let cs = vec2f(cos(ang), sin(ang));
    for (var i = 0; i < 5; i++) {
        q = abs(q);
        if q.x < q.y { q = q.yxz; }
        if q.x < q.z { q = q.zyx; }
        if q.y < q.z { q = q.xzy; }
        q = vec3f(q.x * cs.x - q.y * cs.y, q.x * cs.y + q.y * cs.x, q.z);
        q = q * 3.0 - vec3f(2.0, 2.0, 2.0);
        // the far wedge folds back so the middle of each face stays open, as a Menger sponge's does
        if q.z < -1.0 { q.z += 2.0; }
        scale *= 3.0;
        trap = min(trap, dot(q, q));
    }
    let b = abs(q) - 1.0;
    let solid = (length(max(b, vec3f(0.0))) + min(max(b.x, max(b.y, b.z)), 0.0)) / scale;
    return vec2f(max(solid, tube - length(p.xy)), trap);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let kick = u.p.z * exp(-fract(u.beat) * 5.0);
    let ang = u.p.x * 0.8 + 0.06 * sin(t * 0.11);
    let tube = 0.2 + 0.5 * u.p.y;
    let lurch = u.p.z * 0.4 * (floor(u.beat) + smoothstep(0.0, 0.4, fract(u.beat)));
    let ro = vec3f(0.0, 0.0, t * 0.6 + lurch);
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let roll = t * 0.05;
    let cr = vec2f(cos(roll), sin(roll));
    let rd = normalize(vec3f(vec2f(sp.x * cr.x - sp.y * cr.y, sp.x * cr.y + sp.y * cr.x) * 1.2, 1.0));
    var d = 0.0;
    var hit = vec2f(0.0);
    var found = false;
    var steps = 0.0;
    for (var i = 0; i < 110; i++) {
        hit = fold_map(ro + rd * d, ang, tube);
        if hit.x < 0.0008 * (1.0 + d) { found = true; break; }
        d += hit.x * 0.9;
        steps += 1.0;
        if d > 14.0 { break; }
    }
    if !found { return vec3f(0.0); }
    let p = ro + rd * d;
    let e = vec2f(0.001, -0.001);
    let n = normalize(e.xyy * fold_map(p + e.xyy, ang, tube).x + e.yyx * fold_map(p + e.yyx, ang, tube).x
        + e.yxy * fold_map(p + e.yxy, ang, tube).x + e.xxx * fold_map(p + e.xxx, ang, tube).x);
    let ao = 1.0 - steps / 110.0;
    let lit = 0.04 + 0.96 * max(dot(n, -rd), 0.0);
    let spec = pow(max(dot(reflect(rd, n), -rd), 0.0), 16.0);
    let tint = mix(vec3f(1.0), vivid(sqrt(hit.y) * 0.3), u.p.w);
    return (tint * lit * ao * ao + 0.25 * spec) * exp(-d * 0.3) * (1.0 + 0.7 * kick);
}
