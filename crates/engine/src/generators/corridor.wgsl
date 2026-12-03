
fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    // floor and ceiling are `half` from the eye, the walls `side`; Walls at 0 has none
    let half = 0.1 + u.p.x * 0.4;
    let side = half * mix(6.0, 0.8, u.p.z);
    let plane = half / max(abs(p.y), 0.0001);
    let wall = select(side / max(abs(p.x), 0.0001), 1e9, u.p.z < 0.01);
    let z = min(plane, wall);
    // across the surface hit, and along the corridor, in grid cells
    // Grid glides: between two counts the grid spreads smoothly
    let lines = 1.0 + u.p.y * 7.0;
    let across = select(p.y * z, p.x * z, plane < wall) * lines;
    let cell = vec2f(across, z * lines + t * 2.0);
    // a line a pixel wide on screen is `z` wide across and `z * z` deep in the distance
    let w = max(vec2f(0.004 * z * lines, 0.004 * z * z * lines / select(side, half, plane < wall)), vec2f(0.01));
    let d = abs(fract(cell + 0.5) - 0.5);
    // lines too close to tell apart fade out, or the distance would be one grey band
    let fine = 1.0 - smoothstep(vec2f(0.08), vec2f(0.3), w);
    let grid = max((1.0 - smoothstep(w.x, w.x * 2.0, d.x)) * fine.x, (1.0 - smoothstep(w.y, w.y * 2.0, d.y)) * fine.y);
    // a new set of panels lights on every beat; a wall's panels are not the floor's
    let who = floor(cell) + select(vec2f(31.0, 0.0), vec2f(0.0), plane < wall) * sign(p.x) + vec2f(0.0, 57.0) * sign(p.y);
    let panel = step(0.8, hash(who + floor(u.beat) * 7.0)) * exp(-fract(u.beat) * 4.0) * u.p.w;
    return vec3f(max(grid, panel) * exp(-z * 0.22));
}
