fn gen(uv: vec2f, t: f32) -> vec3f {
    let hit = u.p.w * exp(-fract(u.beat) * 5.0);
    let p = ((uv - 0.5) * (1.0 - 0.3 * hit) + 0.5) * (1.0 + u.p.x * 10.0);
    let v = sin(p.x + t) + sin(p.y * 1.3 - t * 0.7) + sin((p.x + p.y) * 0.7 + t * 1.3) + sin(length(p - 3.0) * 1.5 - t);
    var c = 0.5 + 0.5 * cos(v * u.p.y * 3.0 + u.p.z * 6.2831853 + vec3f(0.0, 2.1, 4.2));
    if (owns()) { c = own_loop(v * u.p.y * 0.477 + u.p.z); }
    return mix(c, vec3f(1.0), 0.4 * hit);
}
