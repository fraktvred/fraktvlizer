fn fx(uv: vec2f) -> vec3f {
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let freq = mix(60.0, 6.0, u.p.y);
    // Pulse makes every beat a stronger push that settles
    let amp = u.p.x * 0.04 * (1.0 + u.p.w * 3.0 * exp(-fract(u.beat) * 6.0));
    let d = length(q);
    let ring = q / max(d, 1e-4) * sin(d * freq - u.time * 4.0);
    let wave = vec2f(0.0, sin(q.x * freq - u.time * 4.0));
    let push = select(ring, wave, u.p.z >= 0.5) * amp;
    return src(uv + push / vec2f(u.aspect, 1.0));
}
