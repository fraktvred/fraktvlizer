fn fx(uv: vec2f) -> vec3f {
    // a zoom hit that settles; Rate: every half beat, beat, 2 beats, bar
    let period = in_bars(exp2(floor(u.p.z * 3.99) - 1.0));
    let hit = exp(-fract(u.beat / period) * mix(2.0, 14.0, u.p.y));
    return src((uv - 0.5) / (1.0 + u.p.x * 0.4 * hit) + 0.5);
}
