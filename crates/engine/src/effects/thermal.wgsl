fn thermal(t: f32) -> vec3f {
    var stops = array(
        vec3f(0.0), vec3f(0.1, 0.0, 0.5), vec3f(0.8, 0.0, 0.6), vec3f(1.0, 0.45, 0.0), vec3f(1.0, 0.9, 0.1), vec3f(1.0)
    );
    let x = clamp(t, 0.0, 1.0) * 5.0;
    let i = u32(min(floor(x), 4.0));
    return mix(stops[i], stops[i + 1u], x - f32(i));
}
fn fx(uv: vec2f) -> vec3f {
    var t = dot(src(uv), vec3f(0.2126, 0.7152, 0.0722));
    // Steps: smooth, or 2 to 16 flat bands
    let n = 1.0 + floor(u.p.z * 15.99);
    t = select(t, min(floor(t * n) / (n - 1.0), 1.0), n > 1.5);
    t = select(t, fract(t + u.p.y), u.p.y > 0.0);
    // Palette glides: at rest u32(p * 3.99) picks one (its value is a step's middle), between
    // two the colours cross-fade
    let at = clamp(u.p.x * 3.99 - 0.5, 0.0, 3.0);
    let k = u32(at);
    if (owns()) { return own_ramp(t); }
    return mix(thermal_palette(t, k), thermal_palette(t, min(k + 1u, 3u)), at - f32(k));
}
fn thermal_palette(t: f32, k: u32) -> vec3f {
    if k == 1u { return vec3f(0.15, 1.0, 0.25) * t; }
    if k == 2u {
        let violet = mix(vec3f(0.02, 0.0, 0.06), vec3f(0.278, 0.059, 0.957), min(t * 2.0, 1.0));
        return mix(violet, vec3f(1.0, 0.62, 0.4), max(t * 2.0 - 1.0, 0.0));
    }
    if k == 3u { return 0.5 + 0.5 * cos(6.28318 * (t + vec3f(0.0, 0.33, 0.67))); }
    return thermal(t);
}
