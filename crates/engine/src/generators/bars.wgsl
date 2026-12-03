fn gen(uv: vec2f, t: f32) -> vec3f {
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let a = u.p.z * 3.14159265;
    let x = (q.x * cos(a) + q.y * sin(a)) / u.aspect;
    let duty = min(u.p.y + 0.4 * u.p.w * exp(-fract(u.beat) * 5.0), 1.0);
    return vec3f(step(1.0 - duty, fract(x * (1.0 + u.p.x * 14.0) - t * 2.0)));
}
