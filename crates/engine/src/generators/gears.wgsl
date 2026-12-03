fn gears_hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn gears_line(d: f32) -> f32 { return smoothstep(0.0027, 0.0015, abs(d)); }
// One gear of the square grid, centred in cell `c` of size `s`: its outline (fill 0) or its solid face (fill 1)
// at `p`. Neighbours turn opposite ways, and every other one is set half a tooth on, so with a tooth count
// divisible by four their teeth mesh on all four sides.
fn gears_one(p: vec2f, c: vec2f, s: f32, teeth: f32, turned: f32, fill: f32) -> f32 {
    let odd = c.x + c.y - 2.0 * floor((c.x + c.y) * 0.5);
    let way = select(-1.0, 1.0, odd < 0.5);
    let q = p - (c + 0.5) * s;
    let pitch = s * 0.5;
    let tooth = pitch * 0.11;
    let a = atan2(q.y, q.x) - turned * way - odd * 3.14159265 / teeth;
    let r = length(q);
    let d = r - (pitch + tooth * 0.9 * clamp(cos(a * teeth) * 1.8, -1.0, 1.0));
    // five spokes between windows; `across` is how far round from a spoke's middle, as a length
    let across = abs(fract(a * 5.0 / 6.2831853) - 0.5) * 6.2831853 / 5.0 * r;
    let in_band = step(pitch * 0.32, r) * step(r, pitch * 0.68);
    let window = in_band * step(pitch * 0.09, across);
    let window_edge = (gears_line(r - pitch * 0.32) + gears_line(r - pitch * 0.68)) * step(pitch * 0.09, across)
        + gears_line(across - pitch * 0.09) * in_band;
    let outline = max(gears_line(d), max(gears_line(r - pitch * 0.22), min(window_edge, 1.0) * 0.7));
    let face = (1.0 - smoothstep(-0.0012, 0.0012, d)) * (1.0 - window) * step(pitch * 0.22, r);
    return mix(outline, face * (0.55 + 0.45 * smoothstep(-pitch * 0.25, 0.0, d)), fill);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    // A wall of meshed gears, each moving one tooth on every beat in a quick step and driving its neighbours.
    // 2 + floor(p * 4 + 0.5) gears down the frame
    let s = 1.0 / (2.0 + floor(u.p.x * 4.0 + 0.5));
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    // 4 * (2 + floor(p * 4 + 0.5)) teeth
    let teeth = 4.0 * (2.0 + floor(u.p.y * 4.0 + 0.5));
    // the step takes the first third of the beat, overshooting by Snap (an ease out with a back swing)
    let x = clamp(fract(u.beat) * 3.0, 0.0, 1.0);
    let back = u.p.z * 2.2;
    let eased = 1.0 + (back + 1.0) * pow(x - 1.0, 3.0) + back * pow(x - 1.0, 2.0);
    let turned = (floor(u.beat) + eased) * 6.2831853 / teeth;
    let cell = floor(p / s);
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let colour = smoothstep(0.0, 0.1, u.q[0].x);
    var col = vec3f(0.0);
    // teeth reach over the cell's edge, so the four neighbours are drawn too
    for (var j = 0; j < 5; j++) {
        var o = vec2f(0.0);
        if j == 1 { o = vec2f(1.0, 0.0); }
        if j == 2 { o = vec2f(-1.0, 0.0); }
        if j == 3 { o = vec2f(0.0, 1.0); }
        if j == 4 { o = vec2f(0.0, -1.0); }
        let c = cell + o;
        let v = gears_one(p, c, s, teeth, turned, u.p.w) * (0.65 + 0.35 * gears_hash(c));
        col = max(col, v * mix(vec3f(1.0), vivid(gears_hash(c) * 0.6 + u.q[0].x), colour));
    }
    return col;
}
