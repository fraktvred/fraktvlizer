fn fx(uv: vec2f) -> vec3f {
    // the brightness around this point: nine taps, Smooth apart
    let spread = 0.001 + u.p.z * 0.03;
    var light = 0.0;
    for (var i = 0; i < 9; i++) {
        let tap = vec2f(f32(i % 3) - 1.0, f32(i / 3) - 1.0) * spread / vec2f(u.aspect, 1.0);
        light += dot(src(uv + tap), vec3f(0.2126, 0.7152, 0.0722));
    }
    light = clamp(light / 9.0, 0.0, 1.0);
    // select(own, inverted, p >= 0.5)
    light = select(light, 1.0 - light, u.p.w >= 0.5);
    let a = u.p.y * 6.2831853;
    return src(uv - vec2f(cos(a), sin(a)) / vec2f(u.aspect, 1.0) * light * u.p.x * 0.25);
}
