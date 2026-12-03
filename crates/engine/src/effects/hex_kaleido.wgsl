fn fx(uv: vec2f) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0) * mix(1.0, 8.0, u.p.x);
    // the nearest centre of a grid of hexagons
    let g = vec2f(1.0, 1.7320508);
    let a = p - g * floor(p / g) - g * 0.5;
    let o = p - g * 0.5;
    let b = o - g * floor(o / g) - g * 0.5;
    let h = select(b, a, dot(a, a) < dot(b, b));
    // twelve mirrored slices of each hexagon; their mirror lines are the hexagon's own, so cells meet without a seam
    let seg = 0.5235988;
    let t = atan2(h.y, h.x) + u.p.y * 6.2831853;
    let f = abs(t - 2.0 * seg * floor(t / (2.0 * seg)) - seg);
    let k = vec2f(cos(f), sin(f)) * length(h) * mix(0.3, 1.2, u.p.z);
    let w = k / vec2f(u.aspect, 1.0) + 0.5;
    return src(1.0 - abs(fract(w * 0.5) * 2.0 - 1.0));
}
