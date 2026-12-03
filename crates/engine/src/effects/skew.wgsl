fn fx(uv: vec2f) -> vec3f {
    // 0.5 leaves each alone
    var q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    q = q + q.yx * (vec2f(u.p.x, u.p.y) - 0.5) * 2.0;
    // Twist turns each row by its height, winding the picture round the centre line
    let a = (u.p.z - 0.5) * 6.2831853 * q.y;
    let r = vec2f(q.x * cos(a) - q.y * sin(a), q.x * sin(a) + q.y * cos(a));
    let w = r / vec2f(u.aspect, 1.0) + 0.5;
    return src(1.0 - abs(fract(w * 0.5) * 2.0 - 1.0));
}
