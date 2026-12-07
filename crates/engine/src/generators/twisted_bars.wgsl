fn twisted_rot(v: vec2f, a: f32) -> vec2f {
    let c = cos(a);
    let s = sin(a);
    return vec2f(c * v.x + s * v.y, c * v.y - s * v.x);
}
// Square bars standing `sp` apart, each twisted along its length: a bar's angle is `turned` plus Twist up the
// bar plus Phase from bar to bar.
fn twisted_map(p: vec3f, sp: f32, turned: f32) -> f32 {
    let ix = floor(p.x / sp + 0.5);
    let ang = p.y * u.p.y * 8.0 + turned + ix * u.p.z * 1.5707963;
    let b = abs(twisted_rot(vec2f(p.x - ix * sp, p.z), ang)) - sp * (0.12 + 0.2 * u.q[0].y);
    return length(max(b, vec2f(0.0))) + min(max(b.x, b.y), 0.0);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let s = (uv - 0.5) * vec2f(u.aspect, -1.0);
    // 3 + floor(p * 16) bars
    let sp = u.aspect / (3.0 + floor(u.p.x * 16.0));
    // floor(p * 3 + 0.5): never, or a quarter turn every bar, 2 beats or beat
    let every = floor(u.q[0].x * 3.0 + 0.5);
    let period = select(1.0, in_bars(8.0 / exp2(every)), every > 0.0);
    let quarters = select(0.0, floor(u.beat / period) + smoothstep(0.0, 0.4 / period, fract(u.beat / period)), every > 0.0);
    // Speed: turn_so_far(u.p.w * 0.112) turns
    let turned = turn_so_far(u.p.w * 0.112) * 6.2831853 + quarters * 1.5707963;
    // seen straight on, without perspective, so the stripes stay a flat pattern
    var d = 0.0;
    var hit = false;
    for (var i = 0; i < 90; i++) {
        let m = twisted_map(vec3f(s, d - 1.0), sp, turned);
        if m < 0.001 { hit = true; break; }
        // the twist bends space, so the map's distances run long
        d += m * 0.6;
        if d > 2.0 { break; }
    }
    if !hit { return vec3f(0.0); }
    let p = vec3f(s, d - 1.0);
    let e = vec2f(0.0015, -0.0015);
    let n = normalize(e.xyy * twisted_map(p + e.xyy, sp, turned) + e.yyx * twisted_map(p + e.yyx, sp, turned)
        + e.yxy * twisted_map(p + e.yxy, sp, turned) + e.xxx * twisted_map(p + e.xxx, sp, turned));
    // one hard light from the side: each face runs up its bar as a white, grey or black stripe
    let v = max(dot(n, normalize(vec3f(-0.55, 0.35, -0.75))), 0.0);
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let tint = mix(vec3f(1.0), vivid(floor(p.x / sp + 0.5) * 0.06 + u.q[0].z), smoothstep(0.0, 0.1, u.q[0].z));
    return v * v * 1.5 * tint;
}
