fn gen(uv: vec2f, t: f32) -> vec3f {
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let n = 2.0 + floor(u.p.x * 6.0 + 0.5);
    let kick = exp(-fract(u.beat) * 5.0);
    let ring = 0.05 + 0.3 * u.p.y + 0.07 * u.q[0].x * kick;
    let k = 30.0 + 110.0 * u.p.z;
    var s = 0.0;
    for (var i = 0; i < 8; i++) {
        let fi = f32(i);
        if fi >= n { break; }
        let a = fi * 6.2831853 / n + t * 0.15;
        let c = vec2f(cos(a), sin(a)) * (ring + 0.04 * sin(t * 0.4 + fi));
        s += cos(length(q - c) * k - t * 3.0);
    }
    // n waves add up to ±n, so the band where they cancel widens with √n to look as thin
    let w = (0.1 + 0.7 * u.p.w) * sqrt(n / 5.0);
    let line = 1.0 - smoothstep(0.0, w, abs(s));
    return line * mix(vec3f(1.0), vivid(length(q) * 1.5 + t * 0.02), u.q[0].y);
}
