fn louvres_rot(v: vec2f, a: f32) -> vec2f {
    let c = cos(a);
    let s = sin(a);
    return vec2f(c * v.x + s * v.y, c * v.y - s * v.x);
}
// A wall of slats `sp` apart in panels `cw` wide, each slat turning on its own long axis: face on it closes
// its row, edge on it nearly vanishes. `turned` is every slat's angle; Phase adds to it from row to row and
// panel to panel.
fn louvres_map(p: vec3f, sp: f32, cw: f32, turned: f32) -> f32 {
    let iy = floor(p.y / sp + 0.5);
    let ix = floor(p.x / cw + 0.5);
    let q = vec3f(p.x - ix * cw, p.y - iy * sp, p.z);
    let b = abs(louvres_rot(q.yz, turned + (iy * 0.5 + ix * 1.3) * u.p.z)) - vec2f(sp * 0.47, sp * 0.05);
    // cut to its panel, a little short of it so the panels stand apart
    return max(length(max(b, vec2f(0.0))) + min(max(b.x, b.y), 0.0), abs(q.x) - cw * 0.47);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let s = (uv - 0.5) * vec2f(u.aspect, -1.0);
    // 4 + floor(p * 28) slats; 1 + floor(p * 9) panels
    let sp = 1.0 / (4.0 + floor(u.p.x * 28.0));
    let cw = u.aspect / (1.0 + floor(u.p.y * 9.0));
    // floor(p * 3 + 0.5): never, or a quarter turn every bar, 2 beats or beat
    let every = floor(u.q[0].x * 3.0 + 0.5);
    let period = select(1.0, in_bars(8.0 / exp2(every)), every > 0.0);
    let quarters = select(0.0, floor(u.beat / period) + smoothstep(0.0, 0.35 / period, fract(u.beat / period)), every > 0.0);
    // Speed: turn_so_far(u.p.w * 0.112) turns
    let turned = turn_so_far(u.p.w * 0.112) * 6.2831853 + quarters * 1.5707963;
    // seen straight on, without perspective, so the wall stays a flat pattern
    var d = 0.0;
    var hit = false;
    for (var i = 0; i < 90; i++) {
        let m = louvres_map(vec3f(s, d - 1.0), sp, cw, turned);
        if m < 0.0015 { hit = true; break; }
        // the map sees only its own row's slat in its own panel
        d += m * 0.6;
        if d > 2.0 { break; }
    }
    if !hit { return vec3f(0.0); }
    let p = vec3f(s, d - 1.0);
    let e = vec2f(0.0015, -0.0015);
    let n = normalize(e.xyy * louvres_map(p + e.xyy, sp, cw, turned) + e.yyx * louvres_map(p + e.yyx, sp, cw, turned)
        + e.yxy * louvres_map(p + e.yxy, sp, cw, turned) + e.xxx * louvres_map(p + e.xxx, sp, cw, turned));
    // one hard light from above and the front: a slat is white face on and goes dark as it turns away
    let v = max(dot(n, normalize(vec3f(-0.3, 0.6, -0.75))), 0.0);
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let place = floor(p.x / cw + 0.5) * 0.13 + floor(p.y / sp + 0.5) * 0.02;
    let tint = mix(vec3f(1.0), vivid(place + u.q[0].y), smoothstep(0.0, 0.1, u.q[0].y));
    return v * v * 1.5 * tint;
}
