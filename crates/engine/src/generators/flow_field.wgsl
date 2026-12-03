fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    // quintic, so the slope has no kinks at the cells' edges: with the cubic one the flow showed the grid
    let w = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    return mix(mix(hash(i), hash(i + vec2f(1.0, 0.0)), w.x), mix(hash(i + vec2f(0.0, 1.0)), hash(i + 1.0), w.x), w.y);
}
// the curl of the noise (a flow with no sources or sinks, which alone spreads the particles evenly,
// like static) plus a little of its downhill slope, which gathers them into streams
fn flow(p: vec2f) -> vec2f {
    let e = 0.01;
    let dx = noise(p + vec2f(e, 0.0)) - noise(p - vec2f(e, 0.0));
    let dy = noise(p + vec2f(0.0, e)) - noise(p - vec2f(0.0, e));
    return (vec2f(dy, -dx) - 0.6 * vec2f(dx, dy)) / (2.0 * e);
}
fn sim(uv: vec2f) -> vec4f {
    let dt = 1.0 / 60.0;
    var s = state(uv);
    // the particle's number as two whole numbers: this hash mixes those well, small fractions badly (they came out in lines)
    let id = floor(uv / texel());
    let seed = id + vec2f(floor(u.time * 60.0) * 17.0, u.mode * 131.0);
    // a new particle somewhere, at an age of its own so they do not all die together
    if u.opacity < 0.5 || s.z >= 1.0 {
        let age = select(0.0, hash(id + 0.5), u.opacity < 0.5);
        return vec4f(hash(seed), hash(seed + 3.7), age, 0.4 + 0.6 * hash(id + 11.0));
    }
    let at = vec2f(s.x * u.aspect, s.y);
    var v = flow(at * (0.8 + 4.0 * (1.0 - u.p.x)) + vec2f(0.0, u.time * 0.05)) * (0.02 + 0.12 * u.p.y) * (1.0 + 2.0 * u.audio.x);
    // thrown outwards from the middle during the first tenth of each beat
    let outward = at - vec2f(0.5 * u.aspect, 0.5);
    if fract(u.beat) < 0.1 { v += normalize(outward + 1e-4) * u.q[0].x * 0.8; }
    let moved = vec2f((at.x + v.x * dt) / u.aspect, at.y + v.y * dt);
    // one that leaves the screen is born again elsewhere: the noise does not wrap, and wrapped
    // particles were pushed back at the seam and piled up into a bright line there
    let gone = any(moved < vec2f(0.0)) || any(moved > vec2f(1.0));
    return vec4f(moved, select(s.z + dt / (2.0 + 4.0 * s.w), 1.0, gone), s.w);
}
fn particle(s: vec4f, i: u32) -> Dot {
    let fade = sin(clamp(s.z, 0.0, 1.0) * 3.14159265);
    // by place, not by number: neighbours of every colour added up to white
    let hue = vivid(s.x * 0.7 + s.y * 0.5 + u.time * 0.03);
    return Dot(s.xy, 0.0015 + 0.005 * u.p.z, mix(vec3f(1.0), hue, u.p.w) * fade * 0.5);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    // squared, so the faint particles between the streams sink to black instead of a grey haze
    let lit = 1.0 - exp(-2.5 * dots(uv));
    return lit * lit;
}
