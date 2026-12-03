fn fx(uv: vec2f) -> vec3f {
    let s = src(uv);
    let l = dot(s, vec3f(0.2126, 0.7152, 0.0722));
    // exp2(floor(p * 4.99)) beats: 1 or 2 beats, then 1, 2 or 4 bars
    let b = u.beat / in_bars(exp2(floor(u.p.x * 4.99)));
    // Move: the palette jumps on the line, or glides there over the first third of the step
    let shift = floor(b) + select(0.0, smoothstep(0.0, 0.35, fract(b)), u.p.y >= 0.5);
    // each step lands a golden-ratio turn on, so no two in a row are alike
    let x = shift * 0.381966 + l * (0.1 + u.p.z * 0.9);
    var c = vivid(x);
    // own colours are read dark to bright and back, so a step moves along them without a seam
    if (owns()) { c = own_ramp(abs(fract(x * 0.5) * 2.0 - 1.0)); }
    return mix(s, c * smoothstep(0.0, 0.7, l) * 1.25, u.p.w);
}
