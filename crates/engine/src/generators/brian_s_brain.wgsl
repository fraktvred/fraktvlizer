
fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// The state is the picture, as Life's: a cell's brightest channel says what it is, on at 1, dying at 0.45,
// off below 0.3, where it is the trail left to fade. Each tint has a channel at 1, so colour never hides it.
fn level_was(cell: vec2f, size: vec2f) -> f32 {
    let c = prev(((cell % size + size) % size + 0.5) / size);
    return max(c.r, max(c.g, c.b));
}
// Colour 0 is white; it fades in over the first tenth, then turns the hue. Own colours are raised to full
// brightness (a black one to white), or a dark colour would read as another state.
fn tinted(x: f32) -> vec3f {
    let v = vivid(x + u.q[0].y);
    let top = max(v.r, max(v.g, v.b));
    return mix(vec3f(1.0), select(vec3f(1.0), v / top, top > 0.02), smoothstep(0.0, 0.1, u.q[0].y));
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    // 54 + floor(p * 162) rows, but never cells under two pixels of the frame kept: a thumbnail's board is coarser
    let rows = max(min(54.0 + floor(u.p.x * 162.0), floor(prev_width() / u.aspect * 0.5)), 4.0);
    let size = vec2f(max(floor(rows * u.aspect), 1.0), rows);
    let cell = floor(uv * size);
    // 2, 4, 8 or 16 steps a beat
    let rate = exp2(1.0 + floor(u.p.y * 3.0 + 0.5));
    if !every_beat(rate) { return prev(uv); }
    let inside = step(max(abs(fract(uv * size).x - 0.5), abs(fract(uv * size).y - 0.5)), 0.42);
    // every_second(0) is true only on the first frame: Seed is how full the board starts
    if every_second(0.0) {
        return tinted(0.0) * step(1.0 - (0.05 + u.q[0].x * 0.4), hash(cell + 31.0)) * inside;
    }
    let was = level_was(cell, size);
    var around = 0;
    for (var y = -1.0; y <= 1.0; y += 1.0) {
        for (var x = -1.0; x <= 1.0; x += 1.0) {
            if x == 0.0 && y == 0.0 { continue; }
            around += i32(level_was(cell + vec2f(x, y), size) > 0.7);
        }
    }
    // Trail: what a cell that went out keeps each step
    let keep = 0.5 + u.p.z * 0.47;
    if was > 0.7 { return tinted(0.25) * 0.45 * inside; }
    var born = was <= 0.3 && around == 2;
    // on each beat sparks come in clumps of 3 x 3 cells, about half of them lit: a lone cell has no neighbours and
    // would just die
    let beat = floor(u.beat);
    if every_beat(1.0) && was <= 0.3 && hash(floor(cell / 3.0) + beat * 17.0) < u.p.w * 0.015 && hash(cell + beat * 7.0) < 0.5 {
        born = true;
    }
    if born { return tinted(0.0) * inside; }
    // a dying cell goes out and leaves a trail; a trail fades by a share and a step, so it reaches black
    let trail = select(max(was * keep - 0.002, 0.0), 0.2 * keep * keep, was > 0.3);
    return tinted(0.5) * trail * inside;
}
