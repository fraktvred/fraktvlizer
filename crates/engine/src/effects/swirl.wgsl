fn fx(uv: vec2f) -> vec3f {
    // turned most at the centre and not at all at the rim; 0.5 is still, below it turns the other way
    let c = vec2f(u.p.z, u.p.w);
    let q = (uv - c) * vec2f(u.aspect, 1.0);
    let f = max(1.0 - length(q) / (0.05 + u.p.y * 0.95), 0.0);
    let a = (u.p.x - 0.5) * 12.566371 * f * f;
    let r = vec2f(q.x * cos(a) - q.y * sin(a), q.x * sin(a) + q.y * cos(a));
    return src(c + r / vec2f(u.aspect, 1.0));
}
