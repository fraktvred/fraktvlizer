fn fx(uv: vec2f) -> vec3f {
    // the picture folded over itself again and again (a kaleidoscopic fractal)
    var q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let folds = 1u + u32(u.p.x * 6.99);
    let a = u.p.y * 3.14159265;
    let scale = mix(1.2, 2.0, u.p.z);
    let shift = vec2f(1.0, 0.6) * u.p.w * 0.5;
    for (var i = 0u; i < folds; i++) {
        q = abs(q);
        q = vec2f(q.x * cos(a) - q.y * sin(a), q.x * sin(a) + q.y * cos(a));
        q = q * scale - shift * (scale - 1.0);
    }
    let w = q / pow(scale, f32(folds) * 0.5) / vec2f(u.aspect, 1.0) + 0.5;
    return src(1.0 - abs(fract(w * 0.5) * 2.0 - 1.0));
}
