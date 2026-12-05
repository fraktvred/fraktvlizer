// Lines on whoever the Kinect sees between Near and Far, the depth's contours every Spacing and the body's outline,
// drawn into a picture that fades over Life and drifts on a curl of noise, so every move leaves streaks of lines
// behind it (user, 2026-12-04: Depth dust's idea with line trails instead of dots). `u.p` Near, Far, Spacing, Life;
// `u.q[0]` Drift, Kick, Colour, Fill; `u.q[1]` Mirror, People. The state is the trail's brightness, its hue (how far it was
// drawn, 0 at Near to 1 at Far), the depth here the step before (-1 where no body stood) and nothing.
fn hash2(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn noise2(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    // quintic, so the flow has no kinks at the cells' edges
    let w = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    return mix(mix(hash2(i), hash2(i + vec2f(1.0, 0.0)), w.x), mix(hash2(i + vec2f(0.0, 1.0)), hash2(i + 1.0), w.x), w.y);
}
// The depth at `uv` as a share of the reach where a body stands there (between Near and Far, and with People on a
// person the people finder found), else -1. As Depth coral's.
fn body_at(uv: vec2f) -> f32 {
    let d = depth_at(uv, u.q[0].w, u.q[1].x);
    let person = u.q[1].y < 0.5 || d.z > 0.5;
    return select(-1.0, d.x, d.y > 0.5 && d.x >= u.p.x && d.x <= u.p.y && person);
}
// Which step of the contours a depth falls in, -1 off a body: a line is drawn where a neighbour's differs, so the
// outline is one of the lines too.
fn band(depth: f32, spacing: f32) -> f32 {
    return select(-1.0, floor(depth / spacing), depth >= 0.0);
}
fn sim(uv: vec2f) -> vec4f {
    // seeded empty: nothing shows until a body has been seen
    if u.opacity < 0.5 { return vec4f(0.0, 0.0, -1.0, 0.0); }
    let px = texel();
    // dt = 1.0 / 60.0, as `GeneratorDef::sim_rate`
    let dt = 1.0 / 60.0;
    // Drift: the old lines flow along the curl of a noise field (no sources or sinks, so they streak instead of
    // clumping), up to about 0.3 screen heights a second; the bass pushes harder
    // Kick: on the beat the trails are thrown off up to 3 times as fast, and a still body's lines are drawn full
    let kick = u.q[0].y * exp(-fract(u.beat) * 4.0);
    let speed = (0.02 + 0.3 * u.q[0].x * u.q[0].x) * (1.0 + 1.5 * u.audio.x) * (1.0 + 2.0 * kick);
    let at = vec2f(uv.x * u.aspect, uv.y) * 3.0 + vec2f(u.time * 0.1, 0.0);
    let e = 0.01;
    let flow = vec2f(noise2(at + vec2f(0.0, e)) - noise2(at - vec2f(0.0, e)), noise2(at - vec2f(e, 0.0)) - noise2(at + vec2f(e, 0.0))) / (2.0 * e);
    // what flows in from off the screen is nothing: `state` wraps round, which carried one edge's lines to the other
    let came = uv - flow * speed * dt * vec2f(1.0 / u.aspect, 1.0);
    let old = select(vec4f(0.0), state(came), all(came >= vec2f(0.0)) && all(came <= vec2f(1.0)));
    // Life: a trail fades to a third in 0.2 to 4 seconds
    let left = old.x * exp(-dt / (0.2 + 3.8 * u.p.w));
    // Spacing as Depth lines': 0.3 % to 8 % of the reach, squared so the fine end has room
    let spacing = 0.003 + 0.08 * u.p.z * u.p.z;
    let depth = body_at(uv);
    let here = band(depth, spacing);
    // neighbours kept on the screen, so a body the frame cuts gets no line along the screen's edge
    let l = band(body_at(clamp(uv - vec2f(px.x, 0.0), vec2f(0.0), vec2f(1.0))), spacing);
    let r = band(body_at(clamp(uv + vec2f(px.x, 0.0), vec2f(0.0), vec2f(1.0))), spacing);
    let t = band(body_at(clamp(uv - vec2f(0.0, px.y), vec2f(0.0), vec2f(1.0))), spacing);
    let b = band(body_at(clamp(uv + vec2f(0.0, px.y), vec2f(0.0), vec2f(1.0))), spacing);
    let line = depth >= 0.0 && (l != here || r != here || t != here || b != here);
    // a line where the body moved since the last step (it came, or its depth changed by half a step) is drawn full,
    // one on a body standing still at half, so the moves stand out from the figure
    let before = state(uv).z;
    let moved = before < 0.0 || abs(depth - before) > spacing * 0.5;
    let drawn = select(0.0, select(min(0.5 + kick, 1.0), 1.0, moved), line);
    let far = clamp((depth - u.p.x) / max(u.p.y - u.p.x, 1e-4), 0.0, 1.0);
    let hue = select(old.y, far, drawn > 0.0 && drawn >= left);
    return vec4f(max(left, drawn), hue, depth, 0.0);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let s = state(uv);
    // above Colour 0 the hue runs with the distance it was drawn at and turns a little as the trail fades
    let hue = vivid(s.y * 1.2 + (1.0 - s.x) * 0.25 + t * 0.02);
    return mix(vec3f(1.0), hue, u.q[0].z) * clamp(s.x, 0.0, 1.0);
}
