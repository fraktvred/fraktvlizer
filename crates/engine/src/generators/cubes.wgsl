fn cubes_hash(p: vec3f) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}
fn cubes_rot(v: vec2f, a: f32) -> vec2f {
    let c = cos(a);
    let s = sin(a);
    return vec2f(c * v.x - s * v.y, s * v.x + c * v.y);
}
// One solid of half-size `s` along the loop cube (0), ball (1), octahedron (2), cube again (3), mixed between.
fn cubes_solid(q: vec3f, s: f32, v: f32) -> f32 {
    let b = abs(q) - vec3f(s);
    let cube = length(max(b, vec3f(0.0))) + min(max(b.x, max(b.y, b.z)), 0.0) - 0.02;
    let ball = length(q) - s * 1.15;
    let octa = (abs(q.x) + abs(q.y) + abs(q.z) - s * 1.6) * 0.57735;
    let w = v - 3.0 * floor(v / 3.0);
    if w < 1.0 { return mix(cube, ball, w); }
    if w < 2.0 { return mix(ball, octa, w - 1.0); }
    return mix(octa, cube, w - 2.0);
}
// A solid at the middle of every 2-unit cell (odd coordinates), each turning about its own axis at its own pace.
// The camera flies along x = y = 0, between four columns of them.
fn cubes_map(p: vec3f, s: f32, v: f32, t: f32) -> f32 {
    let id = floor(p * 0.5);
    var q = p - (id + 0.5) * 2.0;
    let h = cubes_hash(id);
    let a = t * (0.3 + 0.5 * h) + h * 6.2831853;
    let xz = cubes_rot(q.xz, a);
    q = vec3f(xz.x, q.y, xz.y);
    let yz = cubes_rot(q.yz, a * 0.7 + h * 3.0);
    q = vec3f(q.x, yz.x, yz.y);
    return cubes_solid(q, s, v);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    // floor(p * 3 + 0.5): never, or a change every 4, 2 or 1 beats
    let every = floor(u.p.y * 3.0 + 0.5);
    let period = 8.0 / exp2(every);
    let changes = select(0.0, floor(u.beat / period) + smoothstep(0.0, 0.4 / period, fract(u.beat / period)), every > 0.0);
    let v = u.p.x * 2.0 + changes;
    let beat = exp(-fract(u.beat) * 4.0);
    let kick = u.p.w;
    let s = (0.18 + u.p.z * 0.34) * (1.0 + 0.2 * kick * beat);

    let ro = vec3f(0.2 * sin(t * 0.31), 0.2 * sin(t * 0.27 + 1.0), t * 1.2);
    let yaw = 0.3 * sin(t * 0.19) + 0.12 * sin(t * 0.47 + 1.3);
    let pitch = 0.2 * sin(t * 0.15 + 2.1) + 0.1 * sin(t * 0.41);
    let fwd = normalize(vec3f(yaw, pitch, 1.0));
    let right = normalize(cross(vec3f(0.0, 1.0, 0.0), fwd));
    let up = cross(fwd, right);
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let rd = normalize(sp.x * right + sp.y * up + 0.9 * fwd);

    var d = 0.0;
    var hit = false;
    var steps = 0.0;
    for (var i = 0; i < 100; i++) {
        let m = cubes_map(ro + rd * d, s, v, t);
        if m < 0.001 * (1.0 + d) { hit = true; break; }
        // the map sees only its own cell's solid, which can lean a little over its edge
        d += min(m * 0.8, 0.6);
        steps += 1.0;
        if d > 40.0 { break; }
    }
    if !hit { return vec3f(0.0); }
    let p = ro + rd * d;
    let e = vec2f(0.002, -0.002);
    let n = normalize(e.xyy * cubes_map(p + e.xyy, s, v, t) + e.yyx * cubes_map(p + e.yyx, s, v, t)
        + e.yxy * cubes_map(p + e.yxy, s, v, t) + e.xxx * cubes_map(p + e.xxx, s, v, t));
    let h = cubes_hash(floor(p * 0.5));
    let tint = mix(vec3f(1.0), vivid(h + t * 0.01), u.q[0].x);
    // a key light from above and the front, a rim, and the camera's lamp
    let key = max(dot(n, normalize(vec3f(0.4, 0.8, -0.5))), 0.0);
    let face = max(dot(n, -rd), 0.0);
    let rim = pow(1.0 - face, 3.0);
    let ao = 1.0 - steps / 100.0;
    let lit = (0.08 + 0.55 * key + 0.35 * face + 0.5 * rim) * ao;
    let fog = exp(-d * 0.09);
    return clamp(tint * lit * fog * (1.0 + 0.8 * kick * beat), vec3f(0.0), vec3f(1.0));
}
