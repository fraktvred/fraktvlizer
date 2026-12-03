fn fx(uv: vec2f) -> vec3f {
    let rows = 1080.0 / mix(1.0, 8.0, u.p.y);
    // 30 fields a second, steady whatever the frame rate
    let field = u32(floor(u.time * 30.0)) % 2u;
    let fresh = (u32(floor(uv.y * rows)) + field) % 2u == 0u;
    let c = src(uv);
    return mix(c, select(prev(uv), c, fresh), u.p.x);
}
