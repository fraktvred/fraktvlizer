fn fx(uv: vec2f) -> vec3f {
    // Every: a quarter beat, half, 1, 2, then 1, 2 and 4 bars; floor(p * 6.99)
    let beats = in_bars(exp2(floor(u.p.x * 6.99) - 2.0));
    // the step's first frame takes the picture; it is held for the first Amount of the step, then plays live
    let live = every_beat(1.0 / beats) || fract(u.beat / beats) > u.p.y;
    return select(prev(uv), src(uv), live);
}
