fn fx(uv: vec2f) -> vec3f {
    // Rate picks 1/2, 1, 2, 4 or 8 flashes per beat
    let flashes = pow(2.0, floor(u.p.x * 4.99) - 1.0);
    return src(uv) * step(fract(u.beat * flashes), u.p.y);
}
