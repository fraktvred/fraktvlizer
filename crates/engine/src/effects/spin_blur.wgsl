fn fx(uv: vec2f) -> vec3f {
    // the picture smeared round a point, as if spinning
    let c = vec2f(u.p.y, u.p.z);
    let q = (uv - c) * vec2f(u.aspect, 1.0);
    var sum = vec3f(0.0);
    for (var i = 0; i < 24; i++) {
        let a = (f32(i) / 23.0 - 0.5) * u.p.x * 0.6;
        sum = sum + src(c + vec2f(q.x * cos(a) - q.y * sin(a), q.x * sin(a) + q.y * cos(a)) / vec2f(u.aspect, 1.0));
    }
    return sum / 24.0;
}
