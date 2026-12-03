
fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// a cell's middle in the last frame, wrapped round the grid
fn cell_was(cell: vec2f, size: vec2f) -> vec3f { return prev(((cell % size + size) % size + 0.5) / size); }
// a count hidden in a channel: 255ths off the visible grey in x
fn hidden(c: vec3f, channel: f32) -> f32 { return round(abs(channel - c.x) * 255.0); }
// away from white or black, so the 8-bit frame keeps the counts exactly
fn coded(v: f32, quiet: f32, before: f32) -> vec3f {
    let away = select(1.0, -1.0, v > 0.5) / 255.0;
    return vec3f(v, v + away * quiet, v + away * before);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let rows = 12.0 + floor(u.p.x * 84.0);
    let size = vec2f(max(floor(rows * u.aspect), 1.0), rows);
    let cell = floor(uv * size);
    // steps per beat 1, 2, 4 or 8; a settled board sown on a line of 1, 2, 4 or 8 bars
    let rate = exp2(floor(u.p.y * 3.0 + 0.5));
    let bars = exp2(floor(u.p.z * 3.0 + 0.5));
    if !every_beat(rate) { return prev(uv); }
    let inside = step(max(abs(fract(uv * size).x - 0.5), abs(fract(uv * size).y - 0.5)), 0.4);
    var hops = 1.0;
    while (pow(3.0, hops) - 1.0) * 0.5 < floor(max(size.x, size.y) * 0.5) { hops += 1.0; }
    let settled = hops + 1.0;
    let here = cell_was(cell, size);
    // every_second(0) is true only on the first frame (always in a patch)
    if every_beat(1.0 / (bar_beats() * bars)) && (hidden(here, here.y) >= settled || every_second(0.0)) {
        let sown = hash(cell + floor(u.beat / (bar_beats() * bars)) * 17.0) < u.p.w * 0.6;
        return coded(select(0.0, 1.0, sown), 0.0, 0.0) * inside;
    }
    var around = 0;
    var near = hidden(here, here.y);
    for (var k = 0.0; k < hops; k += 1.0) {
        let hop = pow(3.0, k);
        for (var y = -1.0; y <= 1.0; y += 1.0) {
            for (var x = -1.0; x <= 1.0; x += 1.0) {
                if x == 0.0 && y == 0.0 { continue; }
                let there = cell_was(cell + vec2f(x, y) * hop, size);
                near = min(near, hidden(there, there.y));
                if k == 0.0 { around += i32(there.x > 0.5); }
            }
        }
    }
    let was = here.x;
    var alive = around == 3 || (around == 2 && was > 0.5);
    alive = alive || hash(cell + u.beat * 3.1) < u.audio.x * u.q[0].y * 0.01;
    let quiet = select(min(near + 1.0, settled), 0.0, alive != (hidden(here, here.z) > 0.5));
    let before = select(0.0, 1.0, was > 0.5);
    if !alive {
        // the glow of a cell that died fades a little each step
        return coded(max(min(was, 0.45) * (0.4 + 0.55 * u.q[0].x) - 0.01, 0.0), quiet, before) * inside;
    }
    return coded(1.0, quiet, before) * inside;
}
