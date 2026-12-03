fn luma(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
// Line widths are in 360ths of the picture's height, as Scanlines' (guess)
const UNIT: f32 = 360.0;
fn fx(uv: vec2f) -> vec3f {
    // 16 + floor(p * 80) lines
    let sp = 1.0 / floor(16.0 + u.p.x * 80.0);
    let h = 0.03 + u.p.y * 0.35;
    let w = 0.5 + u.p.z * 2.0;
    let first = floor(uv.y / sp) - 1.0;
    // at most 39 at the most Lines and Height
    let count = i32(h / sp) + 3;
    let ex = 1.0 / (UNIT * u.aspect);
    var col = vec3f(0.0);
    // back to front (rest position rising down the screen): each ridge's fill covers the ones drawn before it
    for (var i = 0; i < 44; i++) {
        if i > count { break; }
        let base = (first + f32(i) + 0.5) * sp;
        // ridges resting above the top or more than a line below the bottom are not drawn
        let drawn = step(0.0, base) * step(base, 1.0 + sp);
        let at = clamp(base, 0.0, 1.0);
        let s = src(vec2f(uv.x, at));
        let l = luma(s);
        let y = base - l * h;
        let slope = (luma(src(vec2f(uv.x + ex, at))) - l) * -h * UNIT;
        let d = (uv.y - y) * UNIT / sqrt(1.0 + slope * slope);
        // Fill: black from the ridge down to half a line below its rest
        col *= 1.0 - step(0.0, d) * step(uv.y, base + sp * 0.5) * u.p.w * drawn;
        let line = (1.0 - smoothstep(w, w + 1.0, abs(d))) * drawn;
        // Colour 0 is white lines, 1 lines in the picture's colour at full strength
        let c = mix(vec3f(1.0), s / max(max(s.r, max(s.g, s.b)), 0.05), u.q[0].x);
        col = mix(col, c * (0.3 + 0.7 * smoothstep(0.0, 0.4, l)), line);
    }
    return col;
}
