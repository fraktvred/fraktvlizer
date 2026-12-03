fn gen(uv: vec2f, t: f32) -> vec3f {
    var c = 0.5 + 0.5 * cos(t * 0.3 + u.p.y * 6.2831853 + uv.xyx * u.p.x * 4.0 + vec3f(0.0, 2.0, 4.0));
    // own colours run along the diagonal instead, as the rainbow's channels do
    if (owns()) { c = own_loop(t * 0.048 + u.p.y + (uv.x + uv.y) * u.p.x * 0.32); }
    return mix(c, vec3f(1.0), 0.7 * u.p.z * exp(-fract(u.beat) * 5.0));
}
