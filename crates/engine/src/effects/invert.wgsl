fn fx(uv: vec2f) -> vec3f {
    let c = src(uv);
    return mix(c, 1.0 - c, u.p.x);
}
