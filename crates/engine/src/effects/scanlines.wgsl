fn luma(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
// Line widths are in 360ths of the picture's height, where the prototype counted its canvas's pixels: its
// tiles were about 360 rows on the user's screen (guess: nobody judged the widths at another size)
const UNIT: f32 = 360.0;
fn fx(uv: vec2f) -> vec3f {
    // 20 + floor(p * 120) lines
    let sp = 1.0 / floor(20.0 + u.p.x * 120.0);
    let h = 0.02 + u.p.y * 0.3;
    let w = 0.5 + u.p.z * 2.5;
    let first = floor(uv.y / sp);
    // only lines resting at or below this pixel can rise to it: at most 46 at the most Lines and Height
    let count = i32(h / sp) + 2;
    let ex = 1.0 / (UNIT * u.aspect);
    var col = vec3f(0.0);
    for (var i = 0; i < 48; i++) {
        if i > count { break; }
        let base = (first + f32(i) + 0.5) * sp;
        let s = src(vec2f(uv.x, base));
        let l = luma(s);
        let y = base - l * h;
        let slope = (luma(src(vec2f(uv.x + ex, base))) - l) * -h * UNIT;
        // the distance across the line, not straight down, so steep parts stay unbroken
        let d = abs(uv.y - y) * UNIT / sqrt(1.0 + slope * slope);
        // a line resting below the picture's bottom edge is not drawn
        let line = (1.0 - smoothstep(w, w + 1.0, d)) * step(base, 1.0);
        // Colour 0 is white lines, 1 lines in the picture's colour at full strength
        let c = mix(vec3f(1.0), s / max(max(s.r, max(s.g, s.b)), 0.05), u.p.w);
        col = max(col, line * c * (0.25 + 0.75 * smoothstep(0.0, 0.5, l)));
    }
    return col;
}
