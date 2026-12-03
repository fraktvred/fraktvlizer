
fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0) * (2.0 + u.p.x * 14.0) + vec2f(t * 0.25, t * 0.1);
    let cell = floor(p);
    var f = fract(p);
    // a random maze, of which the Flip share of tiles turns every second beat. The two tile kinds are a quarter
    // turn of each other, so a flip rotates the tile there over the first beat instead of jumping.
    let phase = u.beat * 0.5;
    let was = f32(hash(cell + (floor(phase) - 1.0) * 17.0) < u.p.z);
    let now = f32(hash(cell + floor(phase) * 17.0) < u.p.z);
    let turn = (step(0.5, hash(cell)) + mix(was, now, smoothstep(0.0, 0.5, fract(phase)))) * 1.5707963;
    let g = f - 0.5;
    f = vec2f(cos(turn) * g.x - sin(turn) * g.y, sin(turn) * g.x + cos(turn) * g.y) + 0.5;
    let d = min(abs(length(f) - 0.5), abs(length(f - 1.0) - 0.5));
    let width = 0.01 + u.p.y * 0.12;
    let wave = 0.55 + 0.45 * sin((cell.x + cell.y) * 0.7 - t * 3.0);
    return vec3f((1.0 - smoothstep(width, width + 0.03, d)) * wave);
}
