fn ring_rot(v: vec2f, a: f32) -> vec2f {
    let c = cos(a);
    let s = sin(a);
    return vec2f(c * v.x - s * v.y, s * v.x + c * v.y);
}
// One ring every 1.5 units along z, each turned Twist further than the one before for 8 rings, then back for 8
// (the index grows forever, so twist * id would jump as the slider moves); every other ring turns
// the other way, slowly and a notch on every beat.
fn ring_map(p: vec3f, width: f32, shape: f32, twist: f32, turn: f32) -> f32 {
    let id = floor(p.z / 1.5);
    let z = p.z - (id + 0.5) * 1.5;
    let dir = select(-1.0, 1.0, fract(id * 0.5) < 0.25);
    let zigzag = abs(fract(id / 16.0) - 0.5) * 16.0;
    let xy = ring_rot(p.xy, zigzag * twist + dir * turn);
    // a superellipse: k = 2 is round, k = 8 nearly square
    let k = 2.0 + shape * 6.0;
    let a = abs(xy) + vec2f(1e-4);
    let r = pow(pow(a.x, k) + pow(a.y, k), 1.0 / k) - 1.3;
    let c = abs(vec2f(r, z)) - vec2f(width, 0.06);
    return length(max(c, vec2f(0.0))) + min(max(c.x, c.y), 0.0) - 0.02;
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let width = 0.03 + u.p.x * 0.3;
    let shape = u.p.y;
    let twist = u.p.z * 0.6;
    let kick = u.p.w;
    // turns at a fixed rate, and a notch of 0.25 rad on every beat, eased in
    let turn = t * 0.15 + 0.25 * (floor(u.beat) + smoothstep(0.0, 0.35, fract(u.beat)));

    let ro = vec3f(0.3 * sin(t * 0.31), 0.25 * sin(t * 0.23 + 1.0), t * 3.0);
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let rd0 = normalize(vec3f(sp, 0.9));
    let rd = vec3f(ring_rot(rd0.xy, 0.2 * sin(t * 0.13)), rd0.z);

    var d = 0.0;
    var hit = false;
    var glow = 0.0;
    for (var i = 0; i < 110; i++) {
        let s = ring_map(ro + rd * d, width, shape, twist, turn);
        glow += exp(-s * 30.0);
        if s < 0.001 * (1.0 + d) { hit = true; break; }
        // the map sees only its own ring, so never step past the next one
        d += min(s * 0.8, 0.5);
        if d > 45.0 { break; }
    }
    let p = ro + rd * d;
    let id = floor(p.z / 1.5);
    let tint = mix(vec3f(1.0), vivid(id * 0.06 + t * 0.01), u.q[0].x);
    let fog = exp(-d * 0.07);
    // a flash runs down the rings on every beat, lighting each as it passes
    let phase = fract(u.beat);
    let ahead = p.z - ro.z - (2.0 + phase * 18.0);
    let flash = kick * 2.0 * exp(-phase * 2.5) * exp(-ahead * ahead * 0.6);
    var col = tint * glow * 0.006 * fog;
    if hit {
        let e = vec2f(0.002, -0.002);
        let n = normalize(e.xyy * ring_map(p + e.xyy, width, shape, twist, turn)
            + e.yyx * ring_map(p + e.yyx, width, shape, twist, turn)
            + e.yxy * ring_map(p + e.yxy, width, shape, twist, turn)
            + e.xxx * ring_map(p + e.xxx, width, shape, twist, turn));
        let face = max(dot(n, -rd), 0.0);
        let rim = pow(1.0 - face, 3.0);
        let lit = 0.12 + 0.6 * face + 0.8 * rim;
        col += tint * (lit * fog + flash);
    }
    return clamp(col, vec3f(0.0), vec3f(1.0));
}
