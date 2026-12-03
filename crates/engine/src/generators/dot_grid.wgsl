fn gen(uv: vec2f, t: f32) -> vec3f {
    // 10 + floor(p * 40) rows of dots
    let n = floor(10.0 + u.p.x * 40.0);
    let c = (uv - 0.5) * vec2f(u.aspect, 1.0) * n;
    let base = floor(c);
    let rad = 0.08 + u.p.y * 0.32;
    // a soft edge of about a pixel of a 1080-line picture each way, in cells
    let soft = n * 1.2 / 1080.0;
    let kick = exp(-fract(u.beat) * 7.0);
    let colour = smoothstep(0.0, 0.1, u.q[0].x);
    var col = vec3f(0.0);
    // a dot is pushed less than a cell, so only the nine cells round the pixel can reach it
    for (var j = -1.0; j <= 1.0; j += 1.0) {
        for (var i = -1.0; i <= 1.0; i += 1.0) {
            let cc = base + vec2f(i, j) + 0.5;
            let q = cc / n;
            let r = length(q);
            let dir = q / max(r, 1e-4);
            // along its direction from the middle: a travelling wave, and the beat's push, strongest in the middle
            let w = clamp(sin(r * 16.0 - t * 3.0) * u.p.z * 0.45 + kick * u.p.w * 0.6 * exp(-r * 2.5), -0.85, 0.85);
            let d = length(c - (cc + dir * w));
            let rr = rad * (1.0 + 0.6 * abs(w));
            let lit = (1.0 - smoothstep(rr - soft, rr + soft, d)) * (0.55 + 0.45 * clamp(abs(w) * 2.0, 0.0, 1.0));
            // Colour 0 is white; it fades in over the first tenth, then turns the hue
            col = max(col, lit * mix(vec3f(1.0), vivid(r * 0.8 - t * 0.05 + u.q[0].x), colour));
        }
    }
    return col;
}
