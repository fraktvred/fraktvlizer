fn chase_hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// Which block step `s` lights, of `n`; for Out, how far from the middle the lit pair is.
fn chase_at(s: f32, n: f32, pattern: f32) -> f32 {
    if pattern < 0.5 { return s - n * floor(s / n); }
    if pattern < 1.5 {
        let m = max(1.0, 2.0 * n - 2.0);
        let q = s - m * floor(s / m);
        return select(m - q, q, q < n);
    }
    if pattern < 2.5 {
        let h = ceil(n * 0.5);
        return s - h * floor(s / h);
    }
    return floor(chase_hash(vec2f(s, 3.1)) * n);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    // Upright blocks, one per light head on a pixel-mapped rig (the Lights tab samples a few spots of the
    // frame), lit one after another on the beat with a tail that halves each step back.
    // 4 + floor(p * 12 + 0.5) blocks
    let n = 4.0 + floor(u.p.x * 12.0 + 0.5);
    // floor(p * 4 + 0.5): run, bounce, out from the middle, random, a new one of those every bar
    var pattern = floor(u.p.y * 4.0 + 0.5);
    if pattern > 3.5 { pattern = floor(chase_hash(vec2f(floor(u.beat / bar_beats()), 7.0)) * 4.0); }
    // exp2(floor(p * 3 + 0.5) - 1) steps a beat
    let rate = exp2(floor(u.p.z * 3.0 + 0.5) - 1.0);
    // floor(p * 6 + 0.5) steps of tail
    let tail = floor(u.p.w * 6.0 + 0.5);
    let s = floor(u.beat * rate);
    let i = min(floor(uv.x * n), n - 1.0);
    let me = select(i, floor(abs(i - (n - 1.0) * 0.5)), pattern > 1.5 && pattern < 2.5);
    var lit = 0.0;
    for (var k = 0; k < 7; k++) {
        let fk = f32(k);
        if fk > tail { break; }
        let on = select(0.0, 1.0, abs(chase_at(s - fk, n, pattern) - me) < 0.5);
        lit = max(lit, on * exp2(-fk));
    }
    lit *= 0.7 + 0.3 * exp(-fract(u.beat * rate) * 5.0);
    // a thin black gap between blocks, so neighbouring heads read apart
    let f = fract(uv.x * n);
    let soft = 0.004 * n;
    let block = smoothstep(0.03, 0.03 + soft, f) * smoothstep(0.97, 0.97 - soft, f);
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let colour = smoothstep(0.0, 0.1, u.q[0].x);
    return vec3f(lit * block) * mix(vec3f(1.0), vivid(i / n + u.q[0].x), colour);
}
