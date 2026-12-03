fn mbox(pos: vec3f, scale: f32) -> vec2f {
    var z = pos;
    var dr = 1.0;
    var trap = 100.0;
    for (var i = 0; i < 7; i++) {
        z = clamp(z, vec3f(-1.0), vec3f(1.0)) * 2.0 - z;
        let r2 = dot(z, z);
        trap = min(trap, r2);
        let k = clamp(1.0 / r2, 1.0, 4.0);
        z = z * k * scale + pos;
        dr = dr * k * abs(scale) + 1.0;
    }
    return vec2f(length(z) / abs(dr), trap);
}
fn world(p: vec3f, scale: f32, size: f32, tube: f32) -> vec2f {
    var q = p;
    q.z = q.z - 2.0 * size * floor(q.z / (2.0 * size) + 0.5);
    let m = mbox(q, scale);
    return vec2f(max(m.x, tube - length(p.xy)), m.y);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let scale = 2.0 + u.p.x + 0.03 * sin(t * 0.13);
    // how far a Mandelbox of this scale reaches from its centre
    let size = 2.0 * (scale + 1.0) / (scale - 1.0);
    let tube = size * (0.12 + 0.3 * u.p.y);
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let roll = t * 0.05;
    let cr = vec2f(cos(roll), sin(roll));
    let rd = normalize(vec3f(vec2f(sp.x * cr.x - sp.y * cr.y, sp.x * cr.y + sp.y * cr.x) * 1.2, 1.0));
    let lurch = u.p.z * 0.3 * (floor(u.beat) + smoothstep(0.0, 0.4, fract(u.beat)));
    let ro = vec3f(0.0, 0.0, (t * 0.12 + lurch * 0.15) * size);
    var d = 0.0;
    var hit = vec2f(0.0);
    var steps = 0.0;
    var found = false;
    for (var i = 0; i < 110; i++) {
        hit = world(ro + rd * d, scale, size, tube);
        if hit.x < 0.001 * (1.0 + d) { found = true; break; }
        d += hit.x * 0.9;
        steps += 1.0;
        if d > size * 4.0 { break; }
    }
    if !found { return vec3f(0.0); }
    let p = ro + rd * d;
    let e = vec2f(0.0015, -0.0015) * (1.0 + d * 0.2);
    let n = normalize(e.xyy * world(p + e.xyy, scale, size, tube).x + e.yyx * world(p + e.yyx, scale, size, tube).x
        + e.yxy * world(p + e.yxy, scale, size, tube).x + e.xxx * world(p + e.xxx, scale, size, tube).x);
    let ao = 1.0 - steps / 110.0;
    let lit = 0.04 + 0.96 * max(dot(n, -rd), 0.0);
    let spec = pow(max(dot(reflect(rd, n), -rd), 0.0), 16.0);
    let hue = vivid(sqrt(hit.y) * 0.4);
    let base = mix(vec3f(0.8, 0.78, 0.74), hue, u.p.w);
    let flash = 1.0 + 0.8 * u.p.z * exp(-fract(u.beat) * 6.0);
    return (base * lit * ao * ao + 0.3 * spec) * flash * exp(-d / size * 0.6);
}
