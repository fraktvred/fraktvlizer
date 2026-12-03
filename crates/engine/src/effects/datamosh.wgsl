fn fx(uv: vec2f) -> vec3f {
    // the last frame pushed along by the picture's own motion, block by block, the way a video
    // with its key frames cut out smears
    let rows = mix(90.0, 9.0, u.p.y);
    let cells = vec2f(rows * u.aspect, rows);
    let block = (floor(uv * cells) + 0.5) / cells;
    let e = 1.0 / cells;
    let w = vec3f(0.299, 0.587, 0.114);
    // the motion in each block, guessed from how its brightness changed since the last frame
    let change = dot(src(block), w) - dot(prev(block), w);
    let gx = dot(src(block + vec2f(e.x, 0.0)), w) - dot(src(block - vec2f(e.x, 0.0)), w);
    let gy = dot(src(block + vec2f(0.0, e.y)), w) - dot(src(block - vec2f(0.0, e.y)), w);
    let g = vec2f(gx, gy);
    let flow = -change * g / (dot(g, g) + 0.02) * e * mix(1.0, 12.0, u.p.w);
    // Refresh: never, every 4 bars, bar, beat; right after one the picture shows whole again
    let k = floor(u.p.z * 3.99);
    let period = in_bars(exp2(6.0 - 2.0 * k));
    let fresh = k > 0.5 && fract(u.beat / period) * period < 0.08;
    let hold = select(mix(0.8, 0.995, u.p.x), 0.0, fresh);
    return mix(src(uv), prev(uv - flow), hold);
}
