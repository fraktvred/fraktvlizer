fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// The lines are contours of the stream function psi = Σ charge · angle around each pole.
fn gen(uv: vec2f, t: f32) -> vec3f {
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let n = 2.0 + floor(u.p.x * 4.0 + 0.5);
    // a whole number of lines per pole, or they tear where atan2 jumps
    let lines = 6.0 + floor(u.p.y * 18.0 + 0.5);
    // floor(p * 5 + 0.5): never, then a flip every 16, 8, 4, 2 or 1 beats
    let pace = floor(u.p.z * 5.0 + 0.5);
    let flips = select(0.0, floor(u.beat / in_bars(exp2(5.0 - pace))), pace > 0.0);
    let kick = exp(-fract(u.beat) * 5.0);
    var psi = 0.0;
    var g = vec2f(0.0);
    var dots = 0.0;
    for (var i = 0; i < 6; i++) {
        let fi = f32(i);
        if fi >= n { break; }
        let a = fi * 6.2831853 / n + t * 0.2;
        let c = vec2f(cos(a), sin(a)) * (0.08 + 0.27 * u.p.w) * (1.0 + 0.25 * sin(t * 0.7 + fi * 1.9));
        let charge = select(-1.0, 1.0, hash(vec2f(flips, fi)) > 0.5);
        let d = q - c;
        psi += charge * atan2(d.y, d.x);
        g += charge * vec2f(-d.y, d.x) / max(dot(d, d), 0.00000001);
        dots = max(dots, 1.0 - smoothstep(0.006, 0.009, length(d)));
    }
    let v = psi * lines / 6.2831853;
    // the distance to the nearest line in v, turned into frame heights by psi's gradient, so the lines
    // are as thin beside a pole as far from it
    let d = abs(fract(v + 0.5) - 0.5) / max(length(g) * lines / 6.2831853, 0.0001);
    let w = (0.0008 + 0.003 * u.q[0].x) * (1.0 + 1.5 * u.q[0].y * kick);
    let line = 1.0 - smoothstep(w, w + 0.0015, d);
    return max(line * mix(vec3f(1.0), vivid(floor(v + 0.5) / lines), u.q[0].z), vec3f(dots));
}
