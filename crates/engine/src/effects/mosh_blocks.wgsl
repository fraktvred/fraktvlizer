
// Distort: wrong motion vectors per macroblock, new each beat, the way a stream that lost its key frames guesses them
fn mosh_vector(uv: vec2f, rows: f32) -> vec2f {
    let cell = floor(uv * vec2f(rows * u.aspect, rows)) + floor(u.beat) * vec2f(7.0, 13.0);
    let h = fract(sin(dot(cell, vec2f(127.1, 311.7))) * 43758.5453);
    let g = fract(sin(dot(cell, vec2f(269.5, 183.3))) * 43758.5453);
    return (vec2f(h, g) - 0.5) * u.q[0].x * u.q[0].x * 0.04;
}
// and colours crushed to a few levels, as a starved encoder does
fn mosh_crush(c: vec3f) -> vec3f {
    let levels = mix(48.0, 3.0, u.q[0].x);
    return select(c, floor(c * levels + 0.5) / levels, u.q[0].x > 0.0);
}
fn fx(uv: vec2f) -> vec3f {
    let rows = mix(40.0, 5.0, u.p.y);
    let cells = vec2f(rows * u.aspect, rows);
    let cell = floor(uv * cells);
    // Change: every bar, 2 beats, beat, half, quarter beat
    let seed = floor(u.beat / in_bars(exp2(2.0 - floor(u.p.z * 4.99))));
    let h = fract(sin(dot(cell + seed * vec2f(17.0, 31.0), vec2f(127.1, 311.7))) * 43758.5453);
    let g = fract(sin(dot(cell + seed * vec2f(17.0, 31.0), vec2f(269.5, 183.3))) * 43758.5453);
    if h >= u.p.x { return src(uv); }
    // a broken block keeps reading its own last frame, so it stays broken until the next change
    let v = mosh_vector(uv, rows);
    if g < 0.4 { return mosh_crush(prev(uv + v)); }
    if g < 0.8 {
        // a garbage motion vector: the block's last frame pushed one of four ways, wrapped inside the block
        let a = floor(g * 40.0) * 1.5708;
        let push = vec2f(cos(a), sin(a)) * u.p.w * 0.25;
        let inside = fract(uv * cells - push);
        return mosh_crush(prev((cell + inside) / cells + v));
    }
    // a lost block: its colour flattened and posterised, the way a starved encoder fills it
    let flat = src((cell + 0.5) / cells);
    let levels = mix(6.0, 2.0, u.q[0].x);
    return floor(flat * levels + 0.5) / levels;
}
