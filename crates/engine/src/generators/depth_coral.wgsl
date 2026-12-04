// Reaction diffusion fed by the depth camera: where a body stands between Near and Far it keeps dropping B in
// scattered squares, so coral, a maze, spots or whorls grow over the dancers and, with Decay, die back behind them.
// `u.p` Near, Far, Pattern, Speed; `u.q[0]` Decay, Colour, Fill, Mirror; `u.q[1].x` People. Its step is Reaction
// diffusion's (`reaction_diffusion.wgsl`) with the beat's drops swapped for the bodies; keep the two alike by hand.
fn hash2(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// feed and kill rates of Coral, Maze, Spots and Fingerprint
fn preset() -> vec2f {
    let k = floor(u.p.z * 3.0 + 0.5);
    if k < 0.5 { return vec2f(0.0545, 0.062); }
    if k < 1.5 { return vec2f(0.029, 0.057); }
    if k < 2.5 { return vec2f(0.035, 0.065); }
    return vec2f(0.037, 0.06);
}
// whether a body stands at `uv`: something between Near and Far, and with People on a person the people finder found
fn body_at(uv: vec2f) -> bool {
    let d = depth_at(uv, u.q[0].z, u.q[0].w);
    let person = u.q[1].x < 0.5 || d.z > 0.5;
    return d.y > 0.5 && d.x >= u.p.x && d.x <= u.p.y && person;
}
fn sim(uv: vec2f) -> vec4f {
    let px = texel();
    // seeded empty: nothing grows until a body has been seen
    if u.opacity < 0.5 { return vec4f(1.0, 0.0, 0.0, 0.0); }
    let now = state(uv);
    let c = now.xy;
    let edges = state(uv + vec2f(px.x, 0.0)).xy + state(uv - vec2f(px.x, 0.0)).xy + state(uv + vec2f(0.0, px.y)).xy
        + state(uv - vec2f(0.0, px.y)).xy;
    let corners = state(uv + px).xy + state(uv - px).xy + state(uv + vec2f(px.x, -px.y)).xy + state(uv + vec2f(-px.x, px.y)).xy;
    let lap = 0.2 * edges + 0.05 * corners - c;
    let fk = preset();
    let abb = c.x * c.y * c.y;
    let a = c.x + lap.x - abb + fk.x * (1.0 - c.x);
    var b = c.y + 0.5 * lap.y + abb - (fk.x + fk.y) * c.y;
    // a body feeds B in a tenth of the squares of 10 state pixels it covers, as Reaction diffusion's seed scatters them
    let fed = body_at(uv);
    if fed && hash2(floor(uv / px / 10.0)) < 0.1 { b = max(b, 0.5); }
    // away from a body Decay drains B a little every step: a pattern keeps itself alive anywhere, so without this it
    // filled the frame and churned on after the dancers had gone (2026-12-04); near them the growth outpaces it
    if !fed { b -= 0.004 * u.q[0].x; }
    // Decay, as Reaction diffusion's: a lit pixel's age in seconds, past its lifetime B is drained
    var fine = now.z + 1.0 / (120.0 + 840.0 * u.p.w);
    var age = now.w;
    if fine >= 0.125 { fine -= 0.125; age = min(age + 0.125, 999.0); }
    if u.q[0].x > 0.0 && age + fine > exp2(6.0 * (1.0 - u.q[0].x)) { b -= 0.02; }
    if b < 0.05 { fine = 0.0; age = 0.0; }
    return vec4f(clamp(a, 0.0, 1.0), clamp(b, 0.0, 1.0), fine, age);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let b = state(uv).y;
    let v = smoothstep(0.1, 0.3, b);
    let hue = vivid(b * 1.5 + t * 0.02);
    return mix(vec3f(1.0), hue, u.q[0].y) * v;
}
