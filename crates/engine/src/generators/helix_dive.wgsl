fn braid(p: vec3f, n: f32, twist: f32) -> vec2f {
    let r = length(p.xy);
    let a = atan2(p.y, p.x);
    let cell = 6.2831853 / n;
    let a1 = a - p.z * twist;
    let a2 = a + p.z * twist;
    let d1 = a1 - cell * floor(a1 / cell + 0.5);
    let d2 = a2 - cell * floor(a2 / cell + 0.5);
    // across a strand that leans by its twist the angle is a shorter distance
    let lean = inverseSqrt(1.0 + twist * twist);
    let s1 = length(vec2f(r - 1.0, d1 * lean)) - 0.1;
    let s2 = length(vec2f(r - 1.12, d2 * lean)) - 0.1;
    // a dark wall behind the braid, so the gaps have depth
    let wall = 1.7 - r;
    let id = select(select(0.0, 1.0, s2 < s1), 2.0, wall < min(s1, s2));
    return vec2f(min(wall, min(s1, s2)) * 0.8, id);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let n = 3.0 + floor(u.p.x * 9.0 + 0.5);
    let twist = 0.1 + 0.7 * u.p.y;
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let roll = t * 0.06;
    let cr = vec2f(cos(roll), sin(roll));
    let rd = normalize(vec3f(vec2f(sp.x * cr.x - sp.y * cr.y, sp.x * cr.y + sp.y * cr.x) * 1.3, 1.0));
    let lurch = u.p.z * 0.4 * (floor(u.beat) + smoothstep(0.0, 0.4, fract(u.beat)));
    let cam = t * 1.5 + lurch;
    let ro = vec3f(0.0, 0.0, cam);
    var d = 0.0;
    var hit = vec2f(0.0);
    var found = false;
    for (var i = 0; i < 80; i++) {
        hit = braid(ro + rd * d, n, twist);
        if hit.x < 0.001 * (1.0 + d) { found = true; break; }
        d += hit.x;
        if d > 30.0 { break; }
    }
    if !found { return vec3f(0.0); }
    let p = ro + rd * d;
    let e = vec2f(0.002, -0.002);
    let nn = normalize(e.xyy * braid(p + e.xyy, n, twist).x + e.yyx * braid(p + e.yyx, n, twist).x
        + e.yxy * braid(p + e.yxy, n, twist).x + e.xxx * braid(p + e.xxx, n, twist).x);
    let lit = 0.03 + 0.8 * max(dot(nn, -rd), 0.0) + 0.4 * pow(max(dot(reflect(rd, nn), -rd), 0.0), 20.0);
    let tint = mix(vec3f(1.0), mix(vec3f(1.0, 0.05, 0.55), vec3f(0.0, 0.75, 1.0), min(hit.y, 1.0)), u.p.w);
    // the ring runs 24 ahead within the beat
    let ring = u.p.z * exp(-abs(p.z - cam - fract(u.beat) * 24.0) * 1.2) * (1.0 - fract(u.beat));
    let strand = tint * (lit + 2.0 * ring + 0.2 * u.audio.x);
    let wall = vec3f(0.06 * max(dot(nn, -rd), 0.0));
    return select(strand, wall, hit.y > 1.5) * exp(-d * 0.1);
}
