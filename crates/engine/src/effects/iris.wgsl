// How far `c` lies out in each shape, scaled so the shapes look alike in size: u32(p * 3.99) is
// circle, diamond, slot, hexagon
fn iris_reach(c: vec2f, k: u32) -> f32 {
    let a = abs(c);
    if k == 1u { return (a.x + a.y) * 0.72; }
    if k == 2u { return a.y * 1.7; }
    if k == 3u { return max(a.x * 0.866 + a.y * 0.5, a.y); }
    return length(c);
}
fn fx(uv: vec2f) -> vec3f {
    let c = (uv - 0.5) * vec2f(u.aspect, 1.0);
    // floor(q * 3.99): never, then every in_bars(exp2(k - 1)) beats: 1 beat, 2 beats, a bar
    let k = floor(u.q[0].x * 3.99);
    let period = in_bars(exp2(k - 1.0));
    // Shut: snaps the shape smaller on the beat, opening again over about a beat
    let snap = select(0.0, exp(-fract(u.beat / period) * period * 5.0), k > 0.5);
    let r = (0.04 + u.p.y * 0.8) * (1.0 - u.p.w * 0.85 * snap);
    let soft = 0.003 + u.p.z * 0.35;
    return src(uv) * (1.0 - smoothstep(r, r + soft, iris_reach(c, u32(u.p.x * 3.99))));
}
