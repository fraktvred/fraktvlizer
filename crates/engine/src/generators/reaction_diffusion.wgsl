fn hash2(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// feed and kill rates of Coral, Maze, Spots and Fingerprint
fn preset() -> vec2f {
    let k = floor(u.p.x * 3.0 + 0.5);
    if k < 0.5 { return vec2f(0.0545, 0.062); }
    if k < 1.5 { return vec2f(0.029, 0.057); }
    if k < 2.5 { return vec2f(0.035, 0.065); }
    return vec2f(0.037, 0.06);
}
// the seed: half A and a quarter B in scattered squares of 10 state pixels, A everywhere else
fn seed(uv: vec2f) -> vec4f {
    let lit = hash2(floor(uv / texel() / 10.0)) < 0.1;
    return select(vec4f(1.0, 0.0, 0.0, 0.0), vec4f(0.5, 0.25, 0.0, 0.0), lit);
}
fn sim(uv: vec2f) -> vec4f {
    let px = texel();
    if u.opacity < 0.5 { return seed(uv); }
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
    // a drop of B at a new place during the first tenth of each beat, bigger with the bass
    let beat = floor(u.beat);
    let at = vec2f(hash2(vec2f(beat, 1.7)), hash2(vec2f(beat, 9.1)));
    let r = (0.015 + 0.04 * u.audio.x) * u.p.z;
    if fract(u.beat) < 0.1 && length((uv - at) * vec2f(u.aspect, 1.0)) < r { b = 1.0; }
    // Decay: a lit pixel's age in seconds (one step is 1 / (120 + 840 * p.y) s), counted fine in z and
    // carried over in eighths into w, since 16-bit floats lose a step's sliver on an age of seconds. Past its
    // lifetime B is drained, so lines die oldest first and the young edge regrows into the gaps; unlit pixels
    // are age 0. Black holes cut on a 32-beat clock looked stamped on; raising the kill rate changed the pattern.
    var fine = now.z + 1.0 / (120.0 + 840.0 * u.p.y);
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
    return mix(vec3f(1.0), hue, u.p.w) * v;
}
