fn loss_hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn fx(uv: vec2f) -> vec3f {
    let kick = u.p.w * exp(-fract(u.beat) * 4.0);
    // each second it may roll one whole frame up, the chance set by Roll
    let second = floor(u.time);
    let rolls = loss_hash(vec2f(fract(second / 256.0) * 256.0, 3.0)) < u.p.x * 0.8;
    let roll = select(0.0, smoothstep(0.0, 1.0, fract(u.time)), rolls);
    let y = fract(uv.y + roll);
    // torn lines: bands shifted sideways, new 15 times a second
    let frame = floor(fract(u.time * 15.0 / 256.0) * 256.0);
    let band = floor(y * 60.0);
    let torn = step(1.0 - u.p.y * 0.4 - kick * 0.4, loss_hash(vec2f(band, frame)));
    let pull = u.p.y * 0.03 * exp(-y * 6.0) * sin(u.time * 7.0);
    let x = uv.x + torn * (loss_hash(vec2f(band, frame + 99.0)) - 0.5) * 0.2 * (u.p.y + kick) + pull;
    var c = src(vec2f(x, y));
    // the gap between frames rolls past as a black bar
    c *= select(1.0, smoothstep(0.0, 0.03, y) * smoothstep(1.0, 0.97, y), rolls);
    // a slow bright bar drifting down and a fine crosshatch
    let bar = smoothstep(0.12, 0.0, abs(fract(uv.y - u.time * 0.1) - 0.5));
    let hatch = sin(uv.x * 900.0 + uv.y * 1400.0 + u.time * 40.0);
    c += u.p.z * (bar * 0.25 + hatch * 0.06);
    let snow = loss_hash(uv * vec2f(640.0, 360.0) + frame * 7.0);
    c = mix(c, vec3f(snow), clamp(kick * 0.9 + u.p.z * 0.05, 0.0, 1.0));
    return max(c, vec3f(0.0));
}
