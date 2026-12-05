// Reaction diffusion fed by the depth camera: where a body stands between Near and Far, round drops of B fall now and
// then, so coral, a maze, spots or whorls grow over the dancers and, with Decay, die back behind them. The depth gives
// it room: the pattern is coarser where the body is nearer, as perspective would draw it, and lit from the slope of
// the depth, so it wraps round the body instead of lying flat on its silhouette (user, 2026-12-04).
// `u.p` Near, Far, Pattern, Speed; `u.q[0]` Decay, Grain, Perspective, Kick; `u.q[1]` Colour, Fill, Mirror, People. The state is A, B, the
// light on the body there and how far it is (0 at Near, 1 at Far), the last two kept where no body stands now. Its
// reaction is Reaction diffusion's (`reaction_diffusion.wgsl`); keep the two alike by hand.
fn hash2(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// feed and kill rates of Coral, Maze, Spots and Fingerprint
fn preset() -> vec2f {
    let k = floor(u.p.z * 3.0 + 0.5);
    if k < 0.5 { return vec2f(0.0545, 0.062); }
    if k < 1.5 { return vec2f(0.029, 0.057); }
    if k < 2.5 { return vec2f(0.035, 0.065); }
    return vec2f(0.037, 0.06);
}
// The depth at `uv` as a share of the reach where a body stands there (between Near and Far, and with People on a
// person the people finder found), else -1.
fn body_at(uv: vec2f) -> f32 {
    let d = depth_at(uv, u.q[1].y, u.q[1].z);
    let person = u.q[1].w < 0.5 || d.z > 0.5;
    return select(-1.0, d.x, d.y > 0.5 && d.x >= u.p.x && d.x <= u.p.y && person);
}
// The light on the body at `uv`, whose depth is `centre`: its slope from the depth `e` away each way (a neighbour off
// the body counts as level, so the silhouette's edge is no cliff), lit from the upper left and the front.
fn light_at(uv: vec2f, centre: f32, e: vec2f) -> f32 {
    let l = body_at(uv - vec2f(e.x, 0.0));
    let r = body_at(uv + vec2f(e.x, 0.0));
    let t = body_at(uv - vec2f(0.0, e.y));
    let b = body_at(uv + vec2f(0.0, e.y));
    let dx = select(centre, r, r >= 0.0) - select(centre, l, l >= 0.0);
    let dy = select(centre, b, b >= 0.0) - select(centre, t, t >= 0.0);
    // metres of depth over metres across, the picture's height taken as 2 m (a dancer at 1.5 m); a guess
    let slope = clamp(vec2f(dx / (2.0 * e.x * u.aspect), dy / (2.0 * e.y)) * 3.0, vec2f(-4.0), vec2f(4.0));
    let normal = normalize(vec3f(-slope, 1.0));
    return 0.25 + 0.75 * max(dot(normal, normalize(vec3f(-0.5, -0.6, 0.8))), 0.0);
}
fn sim(uv: vec2f) -> vec4f {
    let px = texel();
    // seeded empty: nothing grows until a body has been seen
    if u.opacity < 0.5 { return vec4f(1.0, 0.0, 1.0, 0.5); }
    let now = state(uv);
    let depth = body_at(uv);
    let fed = depth >= 0.0;
    // how far, 0 at Near to 1 at Far: here now, or as it was where the body has left
    let far = select(now.w, clamp((depth - u.p.x) / max(u.p.y - u.p.x, 1e-4), 0.0, 1.0), fed);
    // the pattern's grain: its neighbours Grain's 1 to 4 state pixels away at Far, up to Perspective's 1 to 3 times
    // that at Near, so nearer parts grow coarser as perspective would draw them
    let grain = mix(1.0, 4.0, u.q[0].y) * mix(mix(1.0, 3.0, u.q[0].z), 1.0, far);
    let k = px * grain;
    let c = now.xy;
    let edges = state(uv + vec2f(k.x, 0.0)).xy + state(uv - vec2f(k.x, 0.0)).xy + state(uv + vec2f(0.0, k.y)).xy
        + state(uv - vec2f(0.0, k.y)).xy;
    let corners = state(uv + k).xy + state(uv - k).xy + state(uv + vec2f(k.x, -k.y)).xy + state(uv + vec2f(-k.x, k.y)).xy;
    let lap = 0.2 * edges + 0.05 * corners - c;
    let fk = preset();
    let abb = c.x * c.y * c.y;
    let a = c.x + lap.x - abb + fk.x * (1.0 - c.x);
    var b = c.y + 0.5 * lap.y + abb - (fk.x + fk.y) * c.y;
    // Drops: four times a second, a sixth of the 24-pixel cells a body covers gets a round drop of B for the first
    // quarter of that time, somewhere new each time, as big as the grain; held for good in fixed cells they showed as
    // squares
    let cell = floor(uv / px / 24.0);
    let slot = floor(u.time * 4.0);
    let middle = (cell + vec2f(hash2(cell + slot * 1.3), hash2(cell + slot * 2.7 + 5.0))) * 24.0 * px;
    // Kick: in the first tenth of each beat up to half the cells more get a drop, a burst of new growth on the beat
    let kicked = fract(u.beat) < 0.1 && hash2(cell + floor(u.beat) * 1.9 + 3.0) < 0.5 * u.q[0].w;
    let dropping = (fract(u.time * 4.0) < 0.25 && hash2(cell + slot * 0.7 + 11.0) < 0.17) || kicked;
    if fed && dropping && length((uv - middle) / px) < 2.5 * grain { b = max(b, 0.5); }
    // away from a body Decay drains B a little every step: a pattern keeps itself alive anywhere, so without this it
    // filled the frame and churned on after the dancers had gone (2026-12-04); near them the growth outpaces it
    if !fed { b -= 0.004 * u.q[0].x; }
    let light = select(now.z, light_at(uv, depth, px * 3.0), fed);
    return vec4f(clamp(a, 0.0, 1.0), clamp(b, 0.0, 1.0), light, far);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let s = state(uv);
    // a crisp edge: a wide one let the faint B round the pattern show as a soft haze in the body's shape
    let v = smoothstep(0.17, 0.23, s.y);
    // above Colour 0 the hue runs with the distance, so nearer and farther parts differ, and a little with the
    // concentration; nearer parts are brighter, a quarter dimmer at Far
    let hue = vivid(s.w * 1.2 + s.y * 0.3 + t * 0.02);
    // Kick: the pattern flares on the beat, up to twice as bright, dying away within the beat
    let kick = u.q[0].w * exp(-fract(u.beat) * 4.0);
    return mix(vec3f(1.0), hue, u.q[1].x) * v * s.z * mix(1.0, 0.75, s.w) * (1.0 + kick);
}
