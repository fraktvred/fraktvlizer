// Glass halo: Chrome loop's band, thick and round, in clear glass (`chrome.wgsl` comes before this file).
fn chrome_map(at: vec3f) -> f32 {
    // Speed: turn_so_far((0.08 + 0.6 * u.q[0].y) * 0.0746) turns a beat
    let p = chrome_pose(at, 6.2831853 * turn_so_far((0.08 + 0.6 * u.q[0].y) * 0.0746));
    let th = 0.12 + 0.22 * u.p.y;
    return chrome_band(p, 1.05 + 0.6 * u.p.x, vec2f(th * 1.3, th), 1.0, u.p.z * 0.45, 0.03, 0.0);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let eye = vec3f(0.0, 0.0, -5.0);
    let rd = chrome_ray(uv);
    let d = chrome_trace(eye, rd, 1.8);
    if d < 0.0 { return vec3f(0.0); }
    let p = eye + rd * d;
    let n = chrome_normal(p);
    let f = pow(1.0 - max(dot(-rd, n), 0.0), 3.0);
    let mirrored = chrome_env(reflect(rd, n));
    // in along one ray, out where the inside ends, each colour bent out by its own index: Prism's rainbows
    let r1 = refract(rd, n, 1.0 / 1.45);
    var s = 0.02;
    for (var i = 0; i < 48; i++) {
        let inside = -chrome_map(p + r1 * s);
        if inside < 0.001 { break; }
        s += max(inside, 0.008);
    }
    let n2 = -chrome_normal(p + r1 * s);
    let spread = 0.12 * u.p.w;
    let through = vec3f(glass_halo_out(r1, n2, 1.45 - spread), glass_halo_out(r1, n2, 1.45), glass_halo_out(r1, n2, 1.45 + spread));
    let c = mix(through * 0.85, vec3f(mirrored), clamp(0.04 + f, 0.0, 1.0) * (0.3 + 0.7 * u.q[0].x));
    return chrome_paint(chrome_tone(c), u.q[0].z);
}
// The studio seen leaving the glass along `r1` through a face of normal `n2` (facing in) with index `ior`; where
// the light cannot leave, what the face mirrors back in.
fn glass_halo_out(r1: vec3f, n2: vec3f, ior: f32) -> f32 {
    var o = refract(r1, n2, ior);
    if dot(o, o) < 0.5 { o = reflect(r1, n2); }
    return chrome_env(o);
}
