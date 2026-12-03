fn mount_hash(p: vec2f) -> f32 {
    var q = fract(vec3f(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
fn mount_noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    return mix(mix(mount_hash(i), mount_hash(i + vec2f(1.0, 0.0)), w.x), mix(mount_hash(i + vec2f(0.0, 1.0)),
        mount_hash(i + vec2f(1.0, 1.0)), w.x), w.y);
}
// `octaves` of the six: the march does without the finest two, the shading has them all
fn mount_h(x: vec2f, rough: f32, octaves: i32) -> f32 {
    var h = 0.0;
    var amp = 0.5;
    var sum = 0.0;
    var q = x * 0.07;
    for (var i = 0; i < 6; i++) {
        // folded noise: a sharp ridge where it crosses the middle
        if i < octaves {
            let n = 1.0 - abs(mount_noise(q) * 2.0 - 1.0);
            h += amp * n * n;
        }
        sum += amp;
        q = vec2f(q.x * 0.8 - q.y * 0.6, q.x * 0.6 + q.y * 0.8) * 2.03;
        amp *= 0.3 + 0.35 * rough;
    }
    return h / sum;
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let kick = u.p.z * exp(-fract(u.beat) * 5.0);
    let rough = u.p.y;
    let height = 3.0 + 9.0 * u.p.x;
    let lurch = u.p.z * 1.5 * (floor(u.beat) + smoothstep(0.0, 0.4, fract(u.beat)));
    let at = vec2f(sin(t * 0.03) * 20.0, t * 4.0 + lurch);
    // the camera follows the ground under and ahead of it, clear of both
    let ground = max(mount_h(at, rough, 6), max(mount_h(at + vec2f(0.0, 3.0), rough, 6), mount_h(at + vec2f(0.0, 8.0), rough, 6)));
    let ro = vec3f(at.x, ground * height + 1.2, at.y);
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let rd = normalize(vec3f(sp.x * 1.2, sp.y * 1.2 - 0.3, 1.0));
    var d = 0.1;
    var found = false;
    for (var i = 0; i < 140; i++) {
        let p = ro + rd * d;
        let s = p.y - height * mount_h(p.xz, rough, 4);
        if s < 0.002 * d { found = true; break; }
        d += max(s * 0.4, 0.01 * d);
        // no ground above `height`: a look that has climbed past it meets none
        if d > 120.0 || (rd.y > 0.0 && p.y > height) { break; }
    }
    if !found { return vec3f(0.0); }
    let p = ro + rd * d;
    let e = 0.02 * (1.0 + d * 0.05);
    let hn = mount_h(p.xz, rough, 6);
    let n = normalize(vec3f(height * (mount_h(p.xz - vec2f(e, 0.0), rough, 6) - mount_h(p.xz + vec2f(e, 0.0), rough, 6)), 2.0 * e,
        height * (mount_h(p.xz - vec2f(0.0, e), rough, 6) - mount_h(p.xz + vec2f(0.0, e), rough, 6))));
    let diff = max(dot(n, normalize(vec3f(-0.5, 0.35, 1.0))), 0.0);
    // contour lines climb: a fixed width in altitude, so they thin on steep slopes
    let band = abs(fract(hn * 8.0 - t * 0.2) - 0.5);
    let line = smoothstep(0.05, 0.0, band) * u.q[0].x * (1.0 + 1.5 * kick) * exp(-d * 0.02);
    let tint = mix(vec3f(1.0), vivid(hn * 0.7), u.p.w);
    return tint * (0.03 + 0.9 * diff * (0.3 + 0.7 * hn) + line) * exp(-d * 0.025);
}
