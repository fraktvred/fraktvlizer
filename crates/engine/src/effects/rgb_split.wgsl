fn fx(uv: vec2f) -> vec3f {
    let d = vec2f(u.p.x * 0.05, 0.0);
    return vec3f(src(uv + d).r, src(uv).g, src(uv - d).b);
}
