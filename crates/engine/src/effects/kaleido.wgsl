fn fx(uv: vec2f) -> vec3f {
    // about the frame's middle, or a 3D object's own centre (`effect_centre`); 0 in a clip, so exactly as before
    let shift = effect_centre() - 0.5;
    let q = (uv - shift - 0.5) * vec2f(u.aspect, 1.0);
    let seg = 3.14159 / (1.0 + floor(u.p.x * 11.0));
    var a = atan2(q.y, q.x) + u.p.y * 6.28318;
    a = abs(((a % (2.0 * seg)) + 2.0 * seg) % (2.0 * seg) - seg);
    return src(vec2f(cos(a), sin(a)) * length(q) / vec2f(u.aspect, 1.0) + 0.5 + shift);
}
