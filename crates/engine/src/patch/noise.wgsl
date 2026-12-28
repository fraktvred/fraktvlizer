// New values go at the end: files store them by position. All but the first three are at rest where the node draws
// what it drew before it had them (`Node::mend_noise`).
uniform scale: f32 = 4; // 1..32
uniform octaves: f32 = 4; // 1..6 step 1
uniform speed: f32 = 0.2; // 0..2
uniform kind: f32 = 0; // 0..4 step 1
uniform seed: f32 = 0; // 0..100 step 1
uniform period: f32 = 1; // 0.25..8
uniform spread: f32 = 2; // 1..4
uniform gain: f32 = 0.5; // 0..1
uniform exponent: f32 = 1; // 0.25..4
uniform amplitude: f32 = 1; // 0..4
uniform offset: f32 = 0; // -1..1
uniform colour: f32 = 0; // 0..1 step 1
uniform x: f32 = 0; // -2..2
uniform y: f32 = 0; // -2..2
uniform z: f32 = 0; // 0..10
uniform rotate: f32 = 0; // 0..360
uniform stretch_x: f32 = 1; // 0.1..8
uniform stretch_y: f32 = 1; // 0.1..8
uniform drift_x: f32 = 0; // -4..4
uniform drift_y: f32 = 0; // -4..4
fn hash(p: vec3f) -> f32 {
    let q = fract(p * 0.1031);
    let r = q + dot(q, q.zyx + 31.32);
    return fract((r.x + r.y) * r.z);
}
fn layer(i: vec3f, w: vec3f) -> f32 {
    return mix(mix(hash(i), hash(i + vec3f(1, 0, 0)), w.x), mix(hash(i + vec3f(0, 1, 0)), hash(i + vec3f(1, 1, 0)), w.x), w.y);
}
fn value_noise(p: vec3f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    return mix(layer(i, w), layer(i + vec3f(0, 0, 1), w), w.z);
}
// the slope at a corner of the grid, one of Perlin's twelve directions, times the way there
fn slope(i: vec3f, f: vec3f, corner: vec3f) -> f32 {
    let h = u32(hash(i + corner) * 15.99);
    let d = f - corner;
    let a = select(d.y, d.x, h < 8u);
    let b = select(select(d.z, d.x, h == 12u || h == 14u), d.y, h < 4u);
    return select(a, -a, (h & 1u) == 1u) + select(b, -b, (h & 2u) == 2u);
}
fn slopes(i: vec3f, f: vec3f, w: vec3f, k: f32) -> f32 {
    let near = mix(slope(i, f, vec3f(0, 0, k)), slope(i, f, vec3f(1, 0, k)), w.x);
    let far = mix(slope(i, f, vec3f(0, 1, k)), slope(i, f, vec3f(1, 1, k)), w.x);
    return mix(near, far, w.y);
}
fn perlin(p: vec3f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    return mix(slopes(i, f, w, 0.0), slopes(i, f, w, 1.0), w.z);
}
// how near the closest of the points wandering in each cell is: flat cells, so nine looks and not 27
fn cells(p: vec3f) -> f32 {
    let i = floor(p.xy);
    let f = fract(p.xy);
    var nearest = 2.0;
    for (var row = -1; row <= 1; row++) {
        for (var column = -1; column <= 1; column++) {
            let cell = vec2f(f32(column), f32(row));
            let turn = 6.2831853 * vec2f(hash(vec3f(i + cell, 3.0)), hash(vec3f(i + cell, 11.0)));
            let point = 0.5 + 0.45 * sin(turn + p.z * 2.0);
            nearest = min(nearest, length(cell + point - f));
        }
    }
    return 1.0 - min(nearest, 1.0);
}
fn one_layer(p: vec3f) -> f32 {
    if (kind < 0.5) { return value_noise(p); }
    if (kind < 1.5) { return 0.5 + 0.5 * perlin(p); }
    if (kind < 2.5) { return 1.0 - min(abs(perlin(p)) * 2.0, 1.0); }
    if (kind < 3.5) { return cells(p); }
    // squares that jump eight times for each step of depth
    return hash(vec3f(floor(p.xy), floor(p.z * 8.0)));
}
fn grey(start: vec2f, channel: f32) -> f32 {
    // added to every octave, never scaled up with it, or a high seed would leave the fine ones no fractions in f32
    let place = seed * vec2f(37.0, -59.0) + channel * vec2f(113.0, 71.0);
    var p = start;
    var sum = 0.0;
    var amp = 0.5;
    var total = 0.0;
    for (var k = 0; k < 6; k++) {
        if (f32(k) >= octaves) { break; }
        // time is added, never doubled with the octave: hours in, a doubled time lost its fractions in f32
        sum += amp * one_layer(vec3f(p + place, u.time * speed + z + f32(k) * 7.0));
        total += amp;
        p = p * spread + vec2f(17.0, 9.0);
        amp *= gain;
    }
    // summed octaves gather round the middle grey: spread them back towards black and white
    let level = clamp((sum / total - 0.5) * 2.2 + 0.5, 0.0, 1.0);
    return clamp((pow(level, exponent) - 0.5) * amplitude + 0.5 + offset, 0.0, 1.0);
}
fn node(uv: vec2f) -> vec3f {
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0) - vec2f(x, y);
    let a = radians(rotate);
    let turned = vec2f(q.x * cos(a) + q.y * sin(a), q.y * cos(a) - q.x * sin(a));
    // the drift comes last, in clouds a second, so Scale and Rotate go on working about the same middle
    let p = turned / vec2f(stretch_x, stretch_y) * scale / period - u.time * vec2f(drift_x, drift_y);
    if (colour < 0.5) { return vec3f(grey(p, 0.0)); }
    return vec3f(grey(p, 0.0), grey(p, 1.0), grey(p, 2.0));
}
