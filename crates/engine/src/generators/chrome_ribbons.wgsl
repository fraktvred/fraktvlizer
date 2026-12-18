// Chrome ribbons: long silver ribbons flowing across the frame (`chrome.wgsl` comes before this file).
// Ribbon `k` (its place from the middle, in ribbons), each a thin band along x that waves and turns over.
fn chrome_ribbons_one(p: vec3f, k: f32) -> f32 {
    let ph = u.time * 0.55 + k * 2.1;
    let flow = 0.3 + 1.4 * u.p.z;
    // the kick: whole half turns, floor(p * 3 + 0.5), run along the ribbon from left to right on each beat, one
    // ribbon a moment after the other; a ribbon a whole half turn over is as it was, so none jumps when it ends
    let f = fract(u.beat - k * 0.12 - 0.12);
    let front = -4.5 + 9.0 * (1.0 - (1.0 - f) * (1.0 - f));
    let halves = floor(u.q[0].y * 3.0 + 0.5);
    let roll = smoothstep(front + 0.8, front - 0.8, p.x) * 3.14159265 * halves;
    let lift = step(0.5, halves) * 0.3 * exp(-(p.x - front) * (p.x - front) * 2.0) * (1.0 - f);
    let y = 0.5 * sin(p.x * 0.9 + ph) * flow + k * 0.6 + lift;
    let z = 0.6 * cos(p.x * 0.7 - ph * 0.8) * flow;
    let q = chrome_rot(vec2f(p.y - y, p.z - z), p.x * (0.2 + 1.6 * u.p.w) + ph * 0.5 + roll);
    // the turning and waving bend space, so the distance is shortened
    return chrome_rbox(q, vec2f(0.18 + 0.45 * u.p.y, 0.02)) * 0.45;
}
fn chrome_map(at: vec3f) -> f32 {
    let yz = chrome_rot(at.yz, 0.25);
    let p = vec3f(at.x, yz);
    // floor(p * 2 + 0.5) + 1 ribbons
    let more = floor(u.p.x * 2.0 + 0.5);
    var d = chrome_ribbons_one(p, -more * 0.5);
    if more > 0.5 { d = min(d, chrome_ribbons_one(p, 1.0 - more * 0.5)); }
    if more > 1.5 { d = min(d, chrome_ribbons_one(p, 1.0)); }
    return d;
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let eye = vec3f(0.0, 0.0, -5.0);
    let rd = chrome_ray(uv);
    let d = chrome_trace(eye, rd, 0.0);
    if d < 0.0 { return vec3f(0.0); }
    return chrome_paint(chrome_tone(chrome_shine(eye + rd * d, rd, u.q[0].x)), u.q[0].z);
}
