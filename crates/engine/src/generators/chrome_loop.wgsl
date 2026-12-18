// Chrome loop: a flat silver band round a tipped ring (`chrome.wgsl` comes before this file).
fn chrome_map(at: vec3f) -> f32 {
    // Speed: turn_so_far((0.08 + 0.6 * u.q[0].z) * 0.0746) turns a beat
    let p = chrome_pose(at, 6.2831853 * turn_so_far((0.08 + 0.6 * u.q[0].z) * 0.0746));
    // floor(p * 4 + 0.5) half turns
    let twist = floor(u.p.z * 4.0 + 0.5);
    return chrome_band(p, 1.0 + 0.7 * u.p.x, vec2f(0.06 + 0.36 * u.p.y, 0.06), twist, u.p.w * 0.5, 0.03, u.q[0].y);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let eye = vec3f(0.0, 0.0, -5.0);
    let rd = chrome_ray(uv);
    // the band stays within 3 of the middle
    let d = chrome_trace(eye, rd, 1.8);
    if d < 0.0 { return vec3f(0.0); }
    return chrome_paint(chrome_tone(chrome_shine(eye + rd * d, rd, u.q[0].x)), u.q[0].w);
}
