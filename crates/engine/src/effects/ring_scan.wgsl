fn luma(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
// Line widths are in 360ths of the picture's height, as Scanlines' (guess)
const UNIT: f32 = 360.0;
fn fx(uv: vec2f) -> vec3f {
    let shape = vec2f(u.aspect, 1.0);
    let c = (uv - 0.5) * shape;
    let r = length(c);
    let th = atan2(c.y, c.x);
    // 10 + floor(p * 60) rings out to three quarters of the height
    let sp = 0.75 / floor(10.0 + u.p.x * 60.0);
    let h = 0.02 + u.p.y * 0.25;
    let w = 0.5 + u.p.z * 2.0;
    // the rings grow out of the middle, 0.29 of their spacing a second: the prototype's Speed at its default
    // (guess: nobody judged another rate)
    let grown = fract(u.time * 0.29);
    let px = 1.0 / UNIT;
    let dir = vec2f(cos(th), sin(th));
    // the same ring a unit further round, for its slope
    let round = th + px / max(r, px);
    let next = vec2f(cos(round), sin(round));
    let first = floor((r - h) / sp - grown) - 1.0;
    // only rings resting inside this pixel's radius can bulge out to it: at most 28 at the most Rings and Height
    let count = i32(h / sp) + 3;
    var col = vec3f(0.0);
    for (var i = 0; i < 32; i++) {
        if i > count { break; }
        let rest = (first + f32(i) + 0.5 + grown) * sp;
        let s = src(0.5 + dir * rest / shape);
        let l = luma(s);
        let ring = rest + l * h;
        let slope = (luma(src(0.5 + next * rest / shape)) - l) * h * UNIT;
        let d = abs(r - ring) * UNIT / sqrt(1.0 + slope * slope);
        // no ring rests inside the middle
        let line = (1.0 - smoothstep(w, w + 1.0, d)) * step(0.0, rest);
        // Colour 0 is white lines, 1 lines in the picture's colour at full strength
        let tint = mix(vec3f(1.0), s / max(max(s.r, max(s.g, s.b)), 0.05), u.p.w);
        col = max(col, line * tint * (0.3 + 0.7 * smoothstep(0.0, 0.4, l)));
    }
    return col * smoothstep(0.0, 0.04, r);
}
