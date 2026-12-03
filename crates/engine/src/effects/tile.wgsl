fn fx(uv: vec2f) -> vec3f {
    return src(fract((uv - 0.5) * mix(1.0, 8.0, u.p.x) + 0.5));
}
