fn fx(uv: vec2f) -> vec3f {
    let c = src(uv);
    let t = clamp(dot(c, vec3f(0.2126, 0.7152, 0.0722)), 0.0, 1.0);
    // dark-to-bright stop pairs per palette; black under them keeps the darks black
    var lo = array(vec3f(0.35, 0.0, 0.9), vec3f(0.8, 0.05, 0.0), vec3f(0.0, 0.15, 0.8), vec3f(0.1, 0.9, 0.0),
        vec3f(0.85, 0.0, 0.5), vec3f(0.278, 0.059, 0.957));
    var hi = array(vec3f(0.0, 1.0, 0.95), vec3f(1.0, 0.9, 0.2), vec3f(0.85, 0.97, 1.0), vec3f(1.0, 0.1, 0.9),
        vec3f(1.0, 0.6, 0.15), vec3f(1.0));
    // Palette glides: at rest u32(p * 5.99) picks one (its value is a step's middle), between two
    // the stops cross-fade
    let at = clamp(u.p.x * 5.99 - 0.5, 0.0, 5.0);
    let k = u32(at);
    let next = min(k + 1u, 5u);
    let dark = mix(lo[k], lo[next], at - f32(k));
    let bright = mix(hi[k], hi[next], at - f32(k));
    var p = mix(dark * min(t * 2.0, 1.0), bright, max(t * 2.0 - 1.0, 0.0));
    // own colours run dark to bright, faded to black below the middle as the built-in ones are
    if (owns()) { p = own_ramp(t) * min(t * 2.0, 1.0); }
    // turn round the grey axis, as Hue does, so black stays black
    let g = vec3f(0.57735);
    let a = u.p.y * 6.28318;
    p = max(p * cos(a) + cross(g, p) * sin(a) + g * dot(g, p) * (1.0 - cos(a)), vec3f(0.0));
    return mix(c, p, u.p.z);
}
