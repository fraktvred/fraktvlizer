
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
    // Direction: down, up, left, right; columns run along it
    let k = u32(u.p.w * 3.99);
    var dir = vec2f(0.0, 1.0);
    if k == 1u { dir = vec2f(0.0, -1.0); }
    if k == 2u { dir = vec2f(-1.0, 0.0); }
    if k == 3u { dir = vec2f(1.0, 0.0); }
    let across = select(uv.x * u.aspect, uv.y, k >= 2u);
    let col = floor(across * mix(160.0, 8.0, u.p.z));
    // each column its own speed, so the picture tears into drips instead of scrolling whole
    let speed = 0.25 + 0.75 * fract(sin(col * 127.1) * 43758.5453);
    let back = uv - dir * speed * u.p.y * 0.012;
    let hold = mix(0.8, 0.995, u.p.x);
    let v = mosh_vector(uv, 18.0);
    let last = vec3f(prev(back + v * 1.5).r, prev(back + v).g, prev(back + v * 0.5).b);
    return mosh_crush(mix(src(uv), last, hold));
}
