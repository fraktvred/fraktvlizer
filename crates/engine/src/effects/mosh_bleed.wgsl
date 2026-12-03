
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
    // brightness from now, colour from the last frame: video keeps the two apart, and a broken
    // stream lets the colour fall out of step
    let rows = mix(240.0, 12.0, u.p.y);
    let cells = vec2f(rows * u.aspect, rows);
    let block = (floor(uv * cells) + 0.5) / cells;
    let now = src(uv);
    let then = prev(block - vec2f(0.0, u.p.z * 0.01) + mosh_vector(uv, rows * 0.25) * 4.0);
    let w = vec3f(0.299, 0.587, 0.114);
    let y = dot(now, w);
    let held = then - dot(then, w);
    // Refresh: never, every 4 bars, bar, beat
    let k = floor(u.p.w * 3.99);
    let period = in_bars(exp2(6.0 - 2.0 * k));
    let fresh = k > 0.5 && fract(u.beat / period) * period < 0.08;
    let hold = select(mix(0.7, 0.99, u.p.x), 0.0, fresh);
    let chroma = mix(now - y, held, hold);
    return mosh_crush(clamp(y + chroma, vec3f(0.0), max(vec3f(1.0), now)));
}
