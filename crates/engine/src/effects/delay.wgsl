fn fx(uv: vec2f) -> vec3f {
    // Delay reaches back over the frames kept, about a second at 1
    return mix(src(uv), past(uv, u.p.x), u.p.y);
}
