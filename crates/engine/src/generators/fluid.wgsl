fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn sim(uv: vec2f) -> vec4f {
    let px = texel();
    if u.opacity < 0.5 { return vec4f(0.0); }
    let dt = 1.0 / 60.0;
    let phase = u.last.w;
    let c = state(uv);
    let l = state(uv - vec2f(px.x, 0.0));
    let r = state(uv + vec2f(px.x, 0.0));
    let t = state(uv - vec2f(0.0, px.y));
    let b = state(uv + vec2f(0.0, px.y));
    // FLUID_ROUNDS: rounds 1 to 20 smooth the pressure towards what the flow's spread asks for
    if phase > 0.5 && phase < 20.5 {
        let spread = 0.5 * (r.x - l.x + b.y - t.y);
        return vec4f(c.xy, (l.z + r.z + t.z + b.z - spread) * 0.25, c.w);
    }
    // the last takes the pressure's slope off the velocity, leaving a flow with no sources or sinks
    if phase > 20.5 {
        return vec4f(c.xy - 0.5 * vec2f(r.z - l.z, b.z - t.z), c.z, c.w);
    }
    // the first: velocity and ink are carried back along the flow, then the jets and the splash add theirs
    let back = state(uv - c.xy * dt * px);
    var v = back.xy * 0.998;
    var ink = back.w * exp(-dt / (0.5 + 6.0 * u.p.y));
    let at = uv * vec2f(u.aspect, 1.0);
    for (var j = 0.0; j < 3.0; j += 1.0) {
        let a = u.time * 0.3 + j * 2.0944;
        let jet = vec2f(0.5 * u.aspect, 0.5) + 0.25 * vec2f(cos(a), sin(a));
        let heading = vec2f(-sin(a + 0.6), cos(a + 0.6));
        let near = exp(-dot(at - jet, at - jet) / 0.0008);
        v += heading * near * (200.0 + 1600.0 * u.p.x) * (1.0 + 1.5 * u.audio.x) * dt;
        ink += near * 4.0 * dt;
    }
    let beat = floor(u.beat);
    let splash = vec2f((0.15 + 0.7 * hash(vec2f(beat, 3.1))) * u.aspect, 0.15 + 0.7 * hash(vec2f(beat, 8.3)));
    let off = at - splash;
    let hit = exp(-dot(off, off) / (0.002 + 0.004 * u.p.z)) * step(fract(u.beat), 0.08) * u.p.z;
    v += normalize(off + 1e-5) * hit * 3000.0 * dt;
    ink += hit * 20.0 * dt;
    return vec4f(v, c.z, min(ink, 4.0));
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let s = state(uv);
    let a = atan2(s.y, s.x);
    let hue = vivid(a / 6.2831853);
    return mix(vec3f(1.0), hue, u.p.w) * (1.0 - exp(-s.w * 1.5));
}
