fn fx(uv: vec2f) -> vec3f {
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let r = length(q);
    let a = atan2(q.y, q.x) + u.p.w * 6.2831853 + u.p.y * r * 3.0;
    // seg = pi / (1 + floor(p * 11)): that many mirrored pairs, 2 to 24 wedges, as Kaleido
    let seg = 3.14159265 / (1.0 + floor(u.p.x * 11.0));
    let across = abs(((a % (2.0 * seg)) + 2.0 * seg) % (2.0 * seg) - seg) / seg;
    // outwards the picture's height, mirrored back and forth so the rings never jump
    let out = r * mix(1.0, 6.0, u.p.z);
    return src(vec2f(across, 1.0 - abs(fract(out * 0.5) * 2.0 - 1.0)));
}
