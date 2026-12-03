fn fx(uv: vec2f) -> vec3f {
    // the picture minus itself a moment ago: only what moved stays lit
    let now = src(uv);
    let then = past(uv, mix(1.0 / 63.0, 0.25, u.p.x));
    let moved = length(now - then) / 1.732;
    let low = u.p.y * 0.3;
    let lit = smoothstep(low, low + 0.05, moved);
    return mix(now, vec3f(1.0), u.p.z) * lit;
}
