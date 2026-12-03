fn fx(uv: vec2f) -> vec3f {
    // above 0.5 the middle swells like a fisheye, below it is pinched; the rim stays put
    let c = vec2f(u.p.z, u.p.w);
    let q = (uv - c) * vec2f(u.aspect, 1.0);
    let r = length(q) / (0.05 + u.p.y * 0.95);
    let s = select(1.0, pow(max(r, 1e-4), (u.p.x - 0.5) * 1.6), r < 1.0);
    return src(c + q * s / vec2f(u.aspect, 1.0));
}
