fn key(uv: vec2f) -> f32 {
    let luma = dot(src(uv), vec3f(0.2126, 0.7152, 0.0722));
    let soft = u.p.y * 0.25 + 0.002;
    let kept = smoothstep(u.p.x - soft, u.p.x + soft, luma);
    return select(kept, 1.0 - kept, u.p.z >= 0.5);
}
fn fx(uv: vec2f) -> vec3f { return src(uv); }
