fn grade_luma(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
fn fx(uv: vec2f) -> vec3f {
    let s = src(uv);
    // Saturation: 0 grey, 0.5 as it was, 1 twice as colourful
    var col = max(mix(vec3f(grade_luma(s)), s, u.p.x * 2.0), vec3f(0.0));
    // Temperature: 0.5 as it was, below colder (bluer), above warmer (amber)
    let t = u.p.y * 2.0 - 1.0;
    col = col * vec3f(1.0 + 0.2 * t, 1.0 + 0.03 * t, 1.0 - 0.25 * t);
    // Split: shadows towards the first colour, highlights towards the last (teal and amber, or the own
    // colours). Multiplied by each colour against its own light, so black stays black and the light holds.
    var shadows = vec3f(0.25, 0.58, 0.66);
    var lights = vec3f(0.8, 0.56, 0.32);
    if (owns()) {
        shadows = own_ramp(0.0);
        lights = own_ramp(1.0);
    }
    let tone = mix(shadows / max(grade_luma(shadows), 0.05), lights / max(grade_luma(lights), 0.05), smoothstep(0.05, 0.75, grade_luma(col)));
    col = mix(col, col * tone, u.p.z * 0.6);
    // Fade lifts black as faded film does: the one value that does not keep black black
    col = mix(col, vec3f(0.07, 0.065, 0.08) + col * 0.9, u.p.w);
    return clamp(col, vec3f(0.0), max(vec3f(1.0), s));
}
