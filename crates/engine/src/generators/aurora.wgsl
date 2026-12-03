fn aurora_hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn aurora_noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let top = mix(aurora_hash(i), aurora_hash(i + vec2f(1.0, 0.0)), w.x);
    return mix(top, mix(aurora_hash(i + vec2f(0.0, 1.0)), aurora_hash(i + 1.0), w.x), w.y);
}
fn aurora_fbm(p: vec2f) -> f32 {
    var s = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 5; i++) {
        s += a * aurora_noise(q);
        q = q * 2.03 + 7.1;
        a *= 0.5;
    }
    return s;
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    // Curtains of light hanging from a wavy lower edge, fading upwards, with fine rays running up through them;
    // each curtain a little higher and wider than the one before, drifting at its own pace.
    let c = (uv - 0.5) * vec2f(u.aspect, 1.0);
    // 2 + floor(p * 4.99) curtains
    let n = 2.0 + floor(u.p.x * 4.99);
    let reach = 0.12 + u.p.y * 0.45;
    let kick = 1.0 + u.p.w * 0.9 * exp(-fract(u.beat) * 7.0);
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let colour = smoothstep(0.0, 0.1, u.q[0].x);
    var col = vec3f(0.0);
    for (var i = 0; i < 6; i++) {
        let fi = f32(i);
        if fi >= n { break; }
        let x = c.x * (1.1 + fi * 0.25) + fi * 1.7;
        let wave = (aurora_fbm(vec2f(x * 1.3 + t * 0.04 * (1.0 + fi * 0.3), fi * 3.1)) - 0.5) * 0.5
            + sin(x * 2.5 + t * 0.25 + fi * 1.3) * 0.06 * (0.3 + u.p.z * 1.4);
        // the curtain's lower edge; uv runs downwards, so above the edge is a smaller y
        let above = -0.03 + fi * 0.05 + wave - c.y;
        let curtain = smoothstep(-0.015, 0.01, above) * exp(-max(above, 0.0) / reach * 2.2);
        let rays = 0.45 + 0.55 * aurora_noise(vec2f(x * 38.0 + t * 0.3, fi * 7.0 + t * 0.2));
        col += curtain * rays * 0.55 * kick * mix(vec3f(1.0), vivid(fi * 0.17 + above * 1.2 + u.q[0].x), colour);
    }
    return min(col, vec3f(1.0));
}
