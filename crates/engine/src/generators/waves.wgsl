fn waves_h(x: vec2f, t: f32, chop: f32) -> f32 {
    var h = 0.0;
    var amp = 0.5;
    var sum = 0.0;
    var q = x * 0.35;
    for (var i = 0; i < 5; i++) {
        let w = sin(q.x + t * (0.9 + 0.25 * f32(i)) + sin(q.y * 0.7));
        // Chop pushes each sine towards a peak
        h += amp * pow(0.5 + 0.5 * w, 1.0 + 3.0 * chop);
        sum += amp;
        q = vec2f(q.x * 0.8 - q.y * 0.6, q.x * 0.6 + q.y * 0.8) * 1.9;
        amp *= 0.5;
    }
    return h / sum;
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let kick = u.p.z * exp(-fract(u.beat) * 4.0);
    let chop = u.p.y;
    let height = 0.3 + 1.7 * u.p.x + 0.4 * u.audio.x + 0.5 * kick;
    let lurch = u.p.z * 0.6 * (floor(u.beat) + smoothstep(0.0, 0.4, fract(u.beat)));
    let ro = vec3f(0.0, 2.2, t * 2.5 + lurch);
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let rd = normalize(vec3f(sp.x * 1.2, sp.y * 1.2 - 0.25, 1.0));
    // the water never rises above `height` (waves_h is 0..1): from above it, a look up meets none
    if ro.y > height && rd.y >= 0.0 { return vec3f(0.0); }
    var d = 0.1;
    // and a look down starts where it comes under `height`, not at the eye
    if ro.y > height { d = max(0.1, (ro.y - height) / -rd.y); }
    var found = false;
    for (var i = 0; i < 120; i++) {
        let p = ro + rd * d;
        let s = p.y - height * waves_h(p.xz, t, chop);
        if s < 0.002 * d { found = true; break; }
        d += max(s * 0.5, 0.01 * d);
        if d > 60.0 { break; }
    }
    if !found { return vec3f(0.0); }
    let p = ro + rd * d;
    let e = 0.02 * (1.0 + d * 0.05);
    let hn = waves_h(p.xz, t, chop);
    let n = normalize(vec3f(height * (waves_h(p.xz - vec2f(e, 0.0), t, chop) - waves_h(p.xz + vec2f(e, 0.0), t, chop)), 2.0 * e,
        height * (waves_h(p.xz - vec2f(0.0, e), t, chop) - waves_h(p.xz + vec2f(0.0, e), t, chop))));
    let light = normalize(vec3f(0.0, 0.4, 1.0));
    let diff = max(dot(n, light), 0.0);
    let spec = pow(max(dot(reflect(rd, n), light), 0.0), 30.0);
    let rim = pow(1.0 - max(dot(n, -rd), 0.0), 4.0);
    let tint = mix(vec3f(1.0), vivid(hn * 0.6 + 0.1), u.p.w);
    return tint * (0.03 + 0.5 * diff * hn + 0.8 * spec + 0.3 * rim) * exp(-d * 0.05) * (1.0 + 0.6 * kick);
}
