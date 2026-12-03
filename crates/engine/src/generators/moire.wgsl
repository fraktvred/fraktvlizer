fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let c = vec2f(sin(t * 0.31), cos(t * 0.23)) * (u.p.y * 0.24 + 0.15 * u.p.z * exp(-fract(u.beat) * 5.0));
    let k = 20.0 + u.p.x * 240.0 + 20.0 * sin(t * 0.17);
    return vec3f(smoothstep(-0.15, 0.15, sin(length(p - c) * k) * sin(length(p + c) * k)));
}
