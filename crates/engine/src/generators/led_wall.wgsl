
fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn gen(uv: vec2f, t: f32) -> vec3f {
    let g = (uv - 0.5) * vec2f(u.aspect, 1.0) * (4.0 + u.p.x * 32.0);
    let cell = floor(g);
    let led = 1.0 - smoothstep(0.28, 0.36, length(fract(g) - 0.5));
    let beat = fract(u.beat);
    let sparkle = step(0.82, hash(cell + floor(u.beat * 4.0) * 11.3)) * (1.0 - fract(u.beat * 4.0));
    let sweep = exp(-abs(fract((cell.x - cell.y) * 0.04 - u.beat * 0.5) - 0.5) * 18.0);
    let ring = exp(-abs(length(cell + 0.5) - beat * 16.0) * 0.8) * (1.0 - beat);
    // Pattern: the first quarter picks a new one every bar, then sparkle, sweep, rings
    let picked = floor(u.p.y * 3.99);
    let mode = select(picked - 1.0, floor(hash(vec2f(floor(u.beat / bar_beats()), 3.0)) * 3.0), picked < 0.5);
    let v = select(select(ring, sweep, mode < 1.5), sparkle, mode < 0.5);
    return vec3f(led * max(v, u.p.z * 0.2));
}
