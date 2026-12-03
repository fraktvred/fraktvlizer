fn gen(uv: vec2f, t: f32) -> vec3f {
    let d = length((uv - 0.5) * vec2f(u.aspect, 1.0)) * (1.0 - 0.3 * u.p.z * exp(-fract(u.beat) * 5.0));
    let edge0 = 1.0 - u.p.y * 0.5;
    return vec3f(smoothstep(edge0, edge0 + 0.25, sin(d * (4.0 + u.p.x * 72.0) - t * 6.0)));
}
