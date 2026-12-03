fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// a point at f (0..1) along figure k, in screen heights around the middle
fn curve(f: f32, k: f32) -> vec2f {
    let a = f * 6.2831853;
    if k < 0.5 { return vec2f(cos(a), sin(a)) * 0.32; }
    if k < 1.5 { return vec2f(sin(a), sin(2.0 * a) * 0.5) * 0.42; }
    if k < 2.5 { return vec2f(cos(a), sin(a)) * (0.22 + 0.14 * cos(5.0 * a)); }
    return vec2f(cos(a * 3.0), sin(a * 3.0)) * (0.05 + 0.33 * f);
}
fn sim(uv: vec2f) -> vec4f {
    let dt = 1.0 / 60.0;
    // the particle's number as whole numbers, which this hash mixes well
    let id = floor(uv / texel());
    if u.opacity < 0.5 { return vec4f(hash(id) * u.aspect, hash(id + 3.1), 0.0, 0.0) - vec4f(0.5 * u.aspect, 0.5, 0.0, 0.0); }
    let s = state(uv);
    let bars = bar_beats() * exp2(floor(u.p.x * 2.0 + 0.5));
    let k = floor(u.beat / bars) % 4.0;
    let spin = u.time * 0.1;
    let c = curve(hash(id + 1.7), k);
    let goal = vec2f(c.x * cos(spin) - c.y * sin(spin), c.x * sin(spin) + c.y * cos(spin));
    var v = s.zw + (goal - s.xy) * (2.0 + 14.0 * u.p.y) * dt;
    v *= 1.0 - 2.5 * dt;
    if fract(u.beat) < 0.05 {
        let a = hash(id + floor(u.beat) * 7.0) * 6.2831853;
        v += vec2f(cos(a), sin(a)) * u.p.z * 0.25 * hash(id + 8.8);
    }
    return vec4f(s.xy + v * dt, v);
}
fn particle(s: vec4f, i: u32) -> Dot {
    // by the angle around the middle, so the figure is coloured along its length
    let hue = vivid(atan2(s.y, s.x) / 6.2831853 + u.time * 0.05);
    let at = vec2f(s.x / u.aspect, s.y) + 0.5;
    return Dot(at, 0.0025, mix(vec3f(1.0), hue, u.p.w) * 0.25);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    return 1.0 - exp(-dots(uv));
}
