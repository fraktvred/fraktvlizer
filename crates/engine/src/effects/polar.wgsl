fn fx(uv: vec2f) -> vec3f {
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let pairs = 1.0 + floor(u.p.y * 7.0 + 0.5);
    // to polar: the picture's x runs round the centre and its y outwards, rows becoming rings;
    // mirrored every other copy round, so there is no seam
    let turn = atan2(q.y, q.x) / 6.2831853 + 0.5;
    let around = abs(fract(turn * pairs + length(q) * u.p.z * 2.0) * 2.0 - 1.0);
    let ringed = vec2f(around, clamp(length(q) * 2.0, 0.0, 1.0));
    // Inverse: the centre of the picture unrolled, x as the angle and y as the distance
    let a = (uv.x - 0.5) * 6.2831853 / pairs + u.p.z * 6.2831853;
    let unrolled = vec2f(cos(a), sin(a)) * uv.y * 0.5 / vec2f(u.aspect, 1.0) + 0.5;
    return src(select(ringed, unrolled, u.p.x >= 0.5));
}
