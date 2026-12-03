fn fx(uv: vec2f) -> vec3f {
    let c = src(uv);
    let luma = dot(c, vec3f(0.2126, 0.7152, 0.0722));
    let soft = u.p.y * 0.25 + 0.002;
    var on = smoothstep(u.p.x - soft, u.p.x + soft, luma);
    on = select(on, 1.0 - on, u.p.z >= 0.5);
    return mix(vec3f(1.0), c, u.p.w) * on;
}
