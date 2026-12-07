fn tumblers_rot(v: vec2f, a: f32) -> vec2f {
    let c = cos(a);
    let s = sin(a);
    return vec2f(c * v.x + s * v.y, c * v.y - s * v.x);
}
// A cube on every cell of a grid `sp` wide, turned by `a0` about two axes at once, so a quarter turn brings it
// back square; `period` > 0 adds a quarter turn every that many beats.
fn tumblers_map(p: vec3f, sp: f32, a0: f32, period: f32) -> f32 {
    let id = floor(p.xy / sp + 0.5);
    var q = vec3f(p.xy - id * sp, p.z);
    var a = a0;
    if period > 0.0 {
        // the further out, the later a cube hears the beat: by up to 0.2 beats a cell
        let b = (u.beat - length(id) * u.p.y * 0.2) / period;
        a += (floor(b) + smoothstep(0.0, 0.35 / period, fract(b))) * 1.5707963;
    }
    let xz = tumblers_rot(q.xz, a);
    q = vec3f(xz.x, q.y, xz.y);
    let yz = tumblers_rot(q.yz, a);
    q = vec3f(q.x, yz.x, yz.y);
    let e = abs(q) - sp * (0.12 + 0.16 * u.q[0].x);
    return length(max(e, vec3f(0.0))) + min(max(e.x, max(e.y, e.z)), 0.0);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let s = (uv - 0.5) * vec2f(u.aspect, -1.0);
    // 3 + floor(p * 14) rows
    let sp = 1.0 / (3.0 + floor(u.p.x * 14.0));
    // Speed: turn_so_far(u.p.z * 0.0896) turns
    let a0 = turn_so_far(u.p.z * 0.0896) * 6.2831853;
    // floor(p * 3 + 0.5): never, or a quarter turn every bar, 2 beats or beat
    let every = floor(u.p.w * 3.0 + 0.5);
    let period = select(0.0, in_bars(8.0 / exp2(every)), every > 0.0);
    // seen straight on, without perspective, so the wall stays a flat pattern
    var d = 0.0;
    var hit = false;
    for (var i = 0; i < 90; i++) {
        let m = tumblers_map(vec3f(s, d - 1.0), sp, a0, period);
        if m < 0.0015 { hit = true; break; }
        // the map sees only its own cell's cube
        d += m * 0.6;
        if d > 2.0 { break; }
    }
    if !hit { return vec3f(0.0); }
    let p = vec3f(s, d - 1.0);
    let e = vec2f(0.0015, -0.0015);
    let n = normalize(e.xyy * tumblers_map(p + e.xyy, sp, a0, period) + e.yyx * tumblers_map(p + e.yyx, sp, a0, period)
        + e.yxy * tumblers_map(p + e.yxy, sp, a0, period) + e.xxx * tumblers_map(p + e.xxx, sp, a0, period));
    // one hard light and nothing else: a face is lit or it is black
    let v = max(dot(n, normalize(vec3f(-0.5, 0.6, -0.62))), 0.0);
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let tint = mix(vec3f(1.0), vivid(length(floor(p.xy / sp + 0.5)) * 0.06 + u.q[0].y), smoothstep(0.0, 0.1, u.q[0].y));
    return v * v * 1.5 * tint;
}
