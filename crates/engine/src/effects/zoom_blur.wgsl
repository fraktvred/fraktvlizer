fn fx(uv: vec2f) -> vec3f {
    // the picture smeared towards a point, as if rushing at it
    let c = vec2f(u.p.y, u.p.z);
    var sum = vec3f(0.0);
    for (var i = 0; i < 24; i++) {
        sum = sum + src(c + (uv - c) * (1.0 - u.p.x * 0.3 * f32(i) / 23.0));
    }
    return sum / 24.0;
}
