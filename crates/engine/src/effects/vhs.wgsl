fn vhs_hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn fx(uv: vec2f) -> vec3f {
    let kick = u.p.w * exp(-fract(u.beat) * 4.0);
    let line = floor(uv.y * 240.0);
    let frame = floor(u.time * 30.0);
    let jitter = (vhs_hash(vec2f(line, frame)) - 0.5) * 0.004;
    var x = uv.x + u.p.x * (0.006 * sin(uv.y * 12.0 + u.time * 2.0) + jitter);
    // the tracking band rolls up the frame, torn sideways; Kick tears the whole frame
    let band = (1.0 - smoothstep(0.0, 0.05, abs(uv.y - 1.0 + fract(u.time * 0.15)))) * u.p.z + kick;
    x += band * 0.04 * (vhs_hash(vec2f(line, frame + 7.0)) - 0.5);
    let c = src(vec2f(x, uv.y));
    // the tape keeps brightness sharp and smears colour: luma from here, chroma averaged to the left
    let luma = dot(c, vec3f(0.299, 0.587, 0.114));
    var chroma = vec2f(0.0);
    for (var i = 0; i < 6; i++) {
        let s = src(vec2f(x - (f32(i) + 1.0) * u.p.y * 0.004, uv.y));
        chroma += vec2f(dot(s, vec3f(0.596, -0.274, -0.322)), dot(s, vec3f(0.211, -0.523, 0.312)));
    }
    let iq = mix(vec2f(dot(c, vec3f(0.596, -0.274, -0.322)), dot(c, vec3f(0.211, -0.523, 0.312))), chroma / 6.0, min(u.p.y * 4.0, 1.0));
    var rgb = vec3f(luma + 0.956 * iq.x + 0.621 * iq.y, luma - 0.272 * iq.x - 0.647 * iq.y, luma - 1.106 * iq.x + 1.703 * iq.y);
    let snow = vhs_hash(uv * vec2f(640.0, 360.0) + frame);
    rgb += (snow - 0.5) * 0.2 * u.p.z + band * 0.3 * step(0.8, snow);
    return max(rgb, vec3f(0.0));
}
