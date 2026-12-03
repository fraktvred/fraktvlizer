fn gen(uv: vec2f, t: f32) -> vec3f {
    let zoom = 1.0 - 0.25 * u.p.z * exp(-fract(u.beat) * 5.0);
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0) * (2.0 + u.p.x * 12.0) * zoom + vec2f(0.0, t);
    let g = abs(fract(p) - 0.5);
    let edge0 = 0.49 - u.p.y * 0.06;
    return vec3f(smoothstep(edge0, edge0 + 0.04, max(g.x, g.y)));
}
