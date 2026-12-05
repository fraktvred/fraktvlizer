// One particle a texel, each with a home on the screen where it reads the depth camera (`depth_at`, placed as a Depth
// clip with the same Fill and Mirror places it). The state is x, y on the screen, the depth as a share of
// `DEPTH_RANGE_M`, and what is left of its life (1 on a body, 0 gone; `HELD` more while loose over a body). Where something stands between Near and Far the
// particle sits on it; once that has moved away it stays behind and drifts on through curl noise, fading over Life, so a
// dancer leaves a trail of dust. `u.p` Near, Far, Density, Size; `u.q[0]` Variety, Perspective, Shrink, Life; `u.q[1]` Drift,
// Fall, Shed, Kick; `u.q[2]` Colour, Fill, Mirror, People. After a TouchDesigner patch of the user's (2026-12-04), which did the same in a feedback.
fn hash(p: vec3f) -> f32 { var q = fract(p * 0.1031); q += dot(q, q.zyx + 31.32); return fract((q.x + q.y) * q.z); }
fn noise(p: vec3f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    // quintic, so the flow has no kinks at the cells' edges
    let w = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let x0 = mix(mix(hash(i), hash(i + vec3f(1.0, 0.0, 0.0)), w.x), mix(hash(i + vec3f(0.0, 1.0, 0.0)), hash(i + vec3f(1.0, 1.0, 0.0)), w.x), w.y);
    let x1 = mix(mix(hash(i + vec3f(0.0, 0.0, 1.0)), hash(i + vec3f(1.0, 0.0, 1.0)), w.x), mix(hash(i + vec3f(0.0, 1.0, 1.0)), hash(i + 1.0), w.x), w.y);
    return mix(x0, x1, w.z);
}
// the curl of three noise fields: a flow with no sources or sinks, so the dust spreads evenly instead of clumping
fn curl(p: vec3f) -> vec3f {
    let e = 0.02;
    let b = vec3f(31.4, 0.0, 0.0);
    let c = vec3f(0.0, 47.1, 0.0);
    let ax = vec2f(noise(p + vec3f(e, 0.0, 0.0)), noise(p - vec3f(e, 0.0, 0.0)));
    let ay = vec2f(noise(p + vec3f(0.0, e, 0.0)), noise(p - vec3f(0.0, e, 0.0)));
    let az = vec2f(noise(p + vec3f(0.0, 0.0, e)), noise(p - vec3f(0.0, 0.0, e)));
    let bx = vec2f(noise(p + b + vec3f(e, 0.0, 0.0)), noise(p + b - vec3f(e, 0.0, 0.0)));
    let by = vec2f(noise(p + b + vec3f(0.0, e, 0.0)), noise(p + b - vec3f(0.0, e, 0.0)));
    let bz = vec2f(noise(p + b + vec3f(0.0, 0.0, e)), noise(p + b - vec3f(0.0, 0.0, e)));
    let cx = vec2f(noise(p + c + vec3f(e, 0.0, 0.0)), noise(p + c - vec3f(e, 0.0, 0.0)));
    let cy = vec2f(noise(p + c + vec3f(0.0, e, 0.0)), noise(p + c - vec3f(0.0, e, 0.0)));
    let cz = vec2f(noise(p + c + vec3f(0.0, 0.0, e)), noise(p + c - vec3f(0.0, 0.0, e)));
    return vec3f(apart(cy) - apart(bz), apart(az) - apart(cx), apart(bx) - apart(ay)) / (2.0 * e);
}
fn apart(v: vec2f) -> f32 { return v.x - v.y; }
// The depth at `home` as a share of the reach where a body stands there (something between Near and Far, and with
// People on a person the people finder found), else -1. The one place that says what counts as a body.
fn body_at(home: vec2f) -> f32 {
    let d = depth_at(home, u.q[2].y, u.q[2].z);
    let person = u.q[2].w < 0.5 || d.z > 0.5;
    return select(-1.0, d.x, d.y > 0.5 && d.x >= u.p.x && d.x <= u.p.y && person);
}
// Density: whether the dot `id` is in play, a share of them from a sixteenth to all (a quarter at 0.5, one in each
// 2 × 2, as many as before Density). Picked in a 4 × 4 Bayer order, so any share is spread evenly, and a dot's own
// hash between the orders' steps, so it moves smoothly: a fader on it brings dots in and out, never starts afresh.
fn bayer2(c: vec2u) -> u32 { return ((c.x ^ c.y) << 1u) | c.y; }
fn in_play(id: vec2f) -> bool {
    let c = vec2u(id) % 4u;
    let order = f32(4u * bayer2(c & vec2u(1u)) + bayer2(c >> vec2u(1u)));
    return (order + hash(vec3f(id, 5.0))) / 16.0 < exp2(4.0 * u.p.z - 4.0);
}
fn sim(uv: vec2f) -> vec4f {
    let dt = 1.0 / 60.0;
    let id = floor(uv / texel());
    // out of play: gone, and it costs next to nothing
    if !in_play(id) {
        return vec4f(0.0);
    }
    // a home of its own anywhere in its 2 × 2 texels, so the dots on a body show no grid
    let home = (id + 2.0 * vec2f(hash(vec3f(id, 1.0)), hash(vec3f(id, 2.0))) - 0.5) * texel();
    let depth = body_at(home);
    let kept = state(uv);
    let s = vec4f(kept.xyz, life(kept.w));
    // With Shed on, a dot that has let go (life under 1) drifts until its life is out over the body it came off,
    // instead of snapping back to it; at Shed 0 every dot snaps back, as before Shed. A body that comes over its home
    // afresh (`held` off: none was there the step before) takes it back: else an arm moved back along its own trail
    // showed no dots, and they came back only as the trail died, the move played again a Life later (user, 2026-12-04).
    let shed = u.q[1].z;
    let loose = shed > 0.0 && u.opacity >= 0.5 && s.w > 0.0 && s.w < 1.0;
    if depth >= 0.0 && !(loose && held(kept.w)) {
        // Shed: up to 3 of a body's dots in ten let go each second (a guess), four times that in the first tenth of a
        // beat, so dust comes off people who dance on the spot too (the TouchDesigner patch's feedback smeared any move)
        let rate = 0.3 * shed * select(1.0, 4.0, fract(u.beat) < 0.1) * (1.0 + u.audio.x);
        let lets_go = hash(vec3f(id, floor(u.time * 60.0))) < rate * dt;
        return vec4f(home, depth, select(1.0, HELD + 0.999, lets_go));
    }
    // seeded gone: nothing shows until a body has been seen
    if u.opacity < 0.5 || s.w <= 0.0 {
        return vec4f(home, 0.0, 0.0);
    }
    // in screen heights a second, the bass pushes harder; depth moves at a third of that (0.15 of the reach at most)
    let speed = (0.02 + 0.3 * u.q[1].x * u.q[1].x) * (1.0 + 1.5 * u.audio.x);
    let at = vec3f(s.x * u.aspect, s.y, s.z * 3.0) * 4.0 + vec3f(0.0, 0.0, u.time * 0.1);
    // Fall: from rising like smoke (0) through none (0.5) to falling like sand (1), up to 0.3 screen heights a
    // second; uv runs downwards
    let v = curl(at) * speed + vec3f(0.0, (u.q[1].y * 2.0 - 1.0) * 0.3, 0.0);
    let moved = s.xyz + vec3f(v.x / u.aspect, v.y, v.z / 3.0) * dt;
    // Life 0.5 to 10 seconds, 1 never fades (as the TouchDesigner patch); a dot loose over a body fades over 10
    // seconds even then, or Shed would leave the body bare for good
    let forever = u.q[0].w >= 0.999;
    let fade = select(dt / (0.5 + 9.5 * u.q[0].w), select(0.0, dt / 10.0, depth >= 0.0), forever);
    // one that drifts well off the screen is gone
    let off = any(moved.xy < vec2f(-0.1)) || any(moved.xy > vec2f(1.1));
    let left = select(max(s.w - fade, 0.0), 0.0, off);
    return vec4f(moved, left + select(0.0, HELD, depth >= 0.0 && left > 0.0));
}
// A loose dot whose home a body covers carries `HELD` on its life, so the next step can tell a body that stayed (the
// dot drifts on) from one that has just come (it takes the dot back).
const HELD: f32 = 2.0;
fn held(w: f32) -> bool { return w >= HELD; }
fn life(w: f32) -> f32 { return select(w, w - HELD, held(w)); }
fn particle(kept: vec4f, i: u32) -> Dot {
    let s = vec4f(kept.xyz, life(kept.w));
    // nearer is bigger, 1 at 1.5 m: at Perspective 0.5 from half to twice that, 0 all alike, 1 a quarter to four times
    let metres = max(s.z * 6.0, 0.1);
    let reach = 2.0 * u.q[0].y;
    let near = clamp(pow(1.5 / metres, reach), pow(0.5, reach), pow(2.0, reach));
    // Variety: each dot a size of its own, a quarter to 1.75 times; Shrink: the dust shrinks with its life
    let own = mix(1.0, 0.25 + 1.5 * hash(vec3f(f32(i), 7.0, 3.0)), u.q[0].x);
    let shrink = mix(1.0, s.w, u.q[0].z);
    let hue = vivid(u.q[2].x + s.z * 2.0 + u.time * 0.02);
    // Kick: on the beat the dots swell to up to twice their size and flare, dying away within the beat
    let kick = u.q[1].w * exp(-fract(u.beat) * 4.0);
    let colour = mix(vec3f(1.0), hue, u.q[2].x) * 0.5 * s.w * (1.0 + kick);
    return Dot(s.xy, select(0.0, (0.001 + 0.005 * u.p.w) * near * own * shrink * (1.0 + kick), s.w > 0.0), colour);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    // squared, as Flow field's, so faint dust sinks to black instead of a grey haze
    let lit = 1.0 - exp(-2.5 * dots(uv));
    return lit * lit;
}
