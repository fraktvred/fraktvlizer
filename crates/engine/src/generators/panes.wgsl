// Line k of `count` across 0..1 (uv along it), wandering from its even place at a rate of its own, so lines
// overtake each other and the panes between them flip.
fn panes_line(k: f32, count: f32, salt: f32, t: f32) -> f32 {
    let rate = 0.15 + 0.2 * fract(k * 0.618034 + salt);
    return (k + 0.5) / count + u.p.y * 0.5 * sin(t * rate + k * 2.39996 + salt * 6.0);
}

// The sum of 1 / distance to every line, in pane widths: it flips sign across each line, so a pane is lit on one
// side of a line and dark on the other, and fades towards where the sum crosses 0 between two lines.
fn panes_field(at: f32, count: f32, salt: f32, t: f32) -> f32 {
    var sum = 0.0;
    for (var i = 0; i < 40; i++) {
        let k = f32(i);
        if k >= count { break; }
        let d = (at - panes_line(k, count, salt, t)) * count;
        // the floor keeps a pixel on a line finite, so 0 × its sum is never NaN
        sum += 1.0 / select(d, 0.00001, abs(d) < 0.00001);
    }
    return sum;
}

fn gen(uv: vec2f, t: f32) -> vec3f {
    // 1 + floor(p * 39) lines; Stretch trades vertical for horizontal ones, 1/2 to 2 each way
    let n = 1.0 + floor(u.p.x * 39.0);
    let s = exp2(u.p.w * 2.0 - 1.0);
    let across = clamp(round(n * s), 1.0, 40.0);
    let down = clamp(round(n / s), 1.0, 40.0);
    // the two axes' fields multiplied: lit where they agree in sign, the glow rounding off where lines cross;
    // Glow scales it, 1/8 to 8 times
    let gain = 0.06 * exp2(u.p.z * 6.0 - 3.0);
    let f = panes_field(uv.x, across, 0.0, t) * panes_field(uv.y, down, 0.5, t) * gain;
    let light = clamp(f, 0.0, 1.0);
    // a colour per pane, by its place (how many lines lie left of and above it)
    var place = 0.0;
    if u.q[0].x > 0.0 {
        for (var i = 0; i < 40; i++) {
            let k = f32(i);
            if k >= max(across, down) { break; }
            place += step(panes_line(k, across, 0.0, t), uv.x) * 0.37 * step(k, across - 1.0);
            place += step(panes_line(k, down, 0.5, t), uv.y) * 0.61 * step(k, down - 1.0);
        }
    }
    return light * mix(vec3f(1.0), vivid(place + t * 0.02), u.q[0].x);
}
