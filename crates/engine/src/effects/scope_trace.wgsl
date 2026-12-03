// One oscilloscope beam drawing the outlines of the picture coming in. On the main render and in pictures a chain does it
// (`trace.rs`): the outlines are found on the CPU from a small copy of the picture and joined into one path,
// a pen draws a stretch of it onto a phosphor that fades, and this pass shows the phosphor with the pen's
// white-hot head. As one pass (patch nodes) there is no path: every outline glows at once, as at
// Write 0, with no head. The chain swaps `trace_drawn` and `trace_head` (`trace::chain_wgsl`).
fn trace_luma(c: vec3f) -> f32 { return dot(c, vec3f(0.299, 0.587, 0.114)); }
// Level: the brightness the outline follows, 0.08 to 0.92 (as `trace::level`)
fn trace_level() -> f32 { return 0.08 + 0.84 * u.p.x; }
// the beam's colour before Colour's mix: Hue's, or the picture's own at 1
fn trace_tint(own: vec3f) -> vec3f {
    let spread = max(u.q[0].z * 2.0 - 1.0, 0.0);
    return mix(wheel(u.q[0].w), own / max(max(own.r, max(own.g, own.b)), 1e-3), spread);
}
// the drawing's light at uv: rgb the light in the beam's colour, a the light
fn trace_drawn(uv: vec2f) -> vec4f {
    // a pixel of a 540-line picture, the beam's sigma
    let e = 1.0 / 540.0;
    let o = vec2f(e / u.aspect, e);
    let here = src(uv);
    let l = trace_luma(here);
    let g = vec2f(trace_luma(src(uv + vec2f(o.x, 0.0))) - trace_luma(src(uv - vec2f(o.x, 0.0))),
        trace_luma(src(uv + vec2f(0.0, o.y))) - trace_luma(src(uv - vec2f(0.0, o.y)))) * 0.5;
    // the distance to where the brightness crosses Level, in sigmas, from the slope
    let d = abs(l - trace_level()) / max(length(g), 1e-4);
    let lit = exp(-0.5 * d * d) + 0.07 * exp(-d * d / 32.0);
    return vec4f(lit * trace_tint(here), lit);
}
// the pen's head in uv and whether there is one: none in one pass
fn trace_head() -> vec3f { return vec3f(0.0); }
fn fx(uv: vec2f) -> vec3f {
    let a = trace_drawn(uv);
    let c = 1.0 - exp(-a.a * 1.1);
    let tint = a.rgb / max(a.a, 1e-5);
    // Colour 0 white, 0.5 one colour picked by Hue, 1 the picture's own; the hottest parts stay white
    let one = min(u.q[0].z * 2.0, 1.0);
    var col = mix(vec3f(c), tint * c + vec3f(pow(c, 4.0)) * 0.6, one);
    // Mix: the picture underneath
    col += src(uv) * u.q[0].y * 0.8;
    // the head burns white with a halo in the beam's colour
    let head = trace_head();
    if head.z > 0.5 {
        let sigma = 1.0 / 540.0;
        let d = length((uv - head.xy) * vec2f(u.aspect, 1.0));
        let kick = exp(-fract(u.beat) * 6.0);
        let core = exp(-d * d / (2.0 * pow(sigma * 2.3, 2.0))) * (1.6 + 0.8 * kick * u.p.w);
        let halo = exp(-d / (sigma * 8.0)) * 0.45;
        col += vec3f(core) + mix(vec3f(halo), trace_tint(vec3f(1.0)) * halo, one);
    }
    return col;
}
