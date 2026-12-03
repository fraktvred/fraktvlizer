fn fx(uv: vec2f) -> vec3f {
    // contrast round mid grey first, then Brightness as a gain, so it lifts what is lit and leaves black alone
    let c = src(uv);
    let lit = ((c - 0.5) * u.p.y * 2.0 + 0.5) * u.p.x * 2.0;
    return clamp(lit, vec3f(0.0), max(vec3f(1.0), c));
}
