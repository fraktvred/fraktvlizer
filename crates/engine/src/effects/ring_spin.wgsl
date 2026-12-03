fn fx(uv: vec2f) -> vec3f {
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let rings = 2.0 + floor(u.p.x * 18.0);
    let i = floor(length(q) * 2.0 * rings);
    // neighbouring rings turn opposite ways; Jump turns them on by a step at every beat
    let side = select(-1.0, 1.0, i % 2.0 < 0.5);
    let a = side * (u.p.y + floor(u.beat) * u.p.z * 0.25) * 6.2831853;
    let r = vec2f(q.x * cos(a) - q.y * sin(a), q.x * sin(a) + q.y * cos(a));
    let w = r / vec2f(u.aspect, 1.0) + 0.5;
    return src(1.0 - abs(fract(w * 0.5) * 2.0 - 1.0));
}
