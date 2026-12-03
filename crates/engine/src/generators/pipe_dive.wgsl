fn pipe_hash(p: vec2f) -> f32 {
    var q = fract(vec3f(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
// Which pipe of a family a point belongs to: pipes run at odd coordinates across their axis, 2 apart.
fn pipe_id(q: vec2f) -> vec2f {
    return round((q - 1.0) * 0.5);
}
// One family of pipes along an axis: `q` is the position across it, `along` along it. A pipe is left out where
// its hash is above `many`; there the distance is to the cell's edge plus the least gap to a neighbour's pipe.
fn pipe_one(q: vec2f, along: f32, seed: f32, many: f32, thick: f32) -> f32 {
    let id = pipe_id(q);
    let l = q - 1.0 - 2.0 * id;
    let h = pipe_hash(id + seed);
    if h > many { return 1.0 - max(abs(l.x), abs(l.y)) + 0.5; }
    let r = thick * (0.45 + 0.55 * pipe_hash(id + seed + 17.0));
    // a flange every 4 units
    let flange = 0.04 * smoothstep(0.44, 0.48, abs(fract(along * 0.25 + h) - 0.5));
    return length(l) - r - flange;
}
// The three families: along z at odd x and y, along x at odd y and even z, along y at odd x and odd z.
// The camera's line x = y = 0 crosses none of them.
fn pipe_map(p: vec3f, many: f32, thick: f32) -> vec3f {
    return vec3f(
        pipe_one(p.xy, p.z, 0.0, many, thick),
        pipe_one(p.yz + vec2f(0.0, 1.0), p.x, 41.0, many * 0.6, thick * 0.8),
        pipe_one(p.xz, p.y, 83.0, many * 0.6, thick * 0.8),
    );
}
fn pipe_min(p: vec3f, many: f32, thick: f32) -> f32 {
    let m = pipe_map(p, many, thick);
    return min(m.x, min(m.y, m.z));
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let many = 0.3 + u.p.x * 0.7;
    let thick = 0.12 + u.p.y * 0.28;
    let pulses = u.p.z;
    let kick = u.p.w;

    let ro = vec3f(0.2 * sin(t * 0.37), 0.15 * sin(t * 0.29 + 1.0), t * 2.0);
    let yaw = 0.25 * sin(t * 0.21) + 0.1 * sin(t * 0.53 + 1.3);
    let pitch = 0.15 * sin(t * 0.17 + 2.1) + 0.08 * sin(t * 0.43);
    let fwd = normalize(vec3f(yaw, pitch, 1.0));
    let right = normalize(cross(vec3f(0.0, 1.0, 0.0), fwd));
    let up = cross(fwd, right);
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let rd = normalize(sp.x * right + sp.y * up + 0.75 * fwd);

    var d = 0.0;
    var hit = false;
    for (var i = 0; i < 110; i++) {
        let s = pipe_min(ro + rd * d, many, thick);
        if s < 0.001 * (1.0 + d) { hit = true; break; }
        d += s * 0.9;
        if d > 35.0 { break; }
    }
    if !hit { return vec3f(0.0); }
    let p = ro + rd * d;
    let m = pipe_map(p, many, thick);
    // which family was hit, where along it, and which pipe
    var along = p.z;
    var id = pipe_id(p.xy);
    var seed = 0.0;
    if m.y < m.x && m.y < m.z { along = p.x; id = pipe_id(p.yz + vec2f(0.0, 1.0)); seed = 41.0; }
    if m.z < m.x && m.z < m.y { along = p.y; id = pipe_id(p.xz); seed = 83.0; }
    let h = pipe_hash(id + seed + 5.0);

    let e = vec2f(0.002, -0.002);
    let n = normalize(e.xyy * pipe_min(p + e.xyy, many, thick) + e.yyx * pipe_min(p + e.yyx, many, thick)
        + e.yxy * pipe_min(p + e.yxy, many, thick) + e.xxx * pipe_min(p + e.xxx, many, thick));
    let fog = exp(-d * 0.11);
    // dull metal lit by a lamp at the camera, with a sheen at grazing angles
    let face = max(dot(n, -rd), 0.0);
    let fres = pow(1.0 - face, 4.0);
    let spec = pow(max(dot(reflect(rd, n), -rd), 0.0), 24.0);
    let ao = clamp(pipe_min(p + n * 0.15, many, thick) / 0.15, 0.0, 1.0);
    let metal = vec3f(0.06 + 0.3 * face + 0.35 * fres + 0.6 * spec) * (0.4 + 0.6 * ao);
    // streaks of light running along the pipes, each pipe its own way and pace; all flare on the beat
    let dir = select(-1.0, 1.0, h > 0.5);
    let run = fract(along * 0.08 - dir * t * (0.3 + 0.4 * h) + h * 7.0);
    let streak = smoothstep(0.82, 0.97, run) * smoothstep(1.0, 0.97, run);
    let flare = 1.0 + kick * 3.0 * exp(-fract(u.beat) * 4.0);
    let tint = mix(vec3f(1.0), vivid(h + t * 0.01), u.q[0].x);
    let light = tint * pulses * streak * 1.6 * flare + tint * kick * 0.25 * exp(-fract(u.beat) * 6.0);
    return clamp((metal + light) * fog, vec3f(0.0), vec3f(1.0));
}
