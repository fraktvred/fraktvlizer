fn fx(uv: vec2f) -> vec3f {
    let slices = mix(4.0, 60.0, u.p.x);
    let row = floor(uv.y * slices);
    // Change: every bar, 2 beats, beat, half, quarter beat
    let seed = floor(u.beat / in_bars(exp2(2.0 - floor(u.p.w * 4.99))));
    let h = fract(sin(dot(vec2f(row, seed), vec2f(127.1, 311.7))) * 43758.5453);
    let g = fract(sin(dot(vec2f(row, seed), vec2f(269.5, 183.3))) * 43758.5453);
    let shift = select(0.0, (g - 0.5) * u.p.y, h < u.p.z);
    return src(vec2f(fract(uv.x + shift), uv.y));
}
