fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// the middle of edge e of a cell: top, right, bottom, left
fn moon_edge(e: f32) -> vec2f {
    return select(select(select(vec2f(0.0, 0.5), vec2f(0.5, 1.0), e < 2.5), vec2f(1.0, 0.5), e < 1.5), vec2f(0.5, 0.0), e < 0.5);
}
// the edge step k's half circle comes in from. Random 0: every cell the same, turning round each step; 1: each its own
fn moon_from(id: vec2f, k: f32) -> f32 {
    return select(k - 4.0 * floor(k / 4.0), floor(hash(id * 1.3 + k * 0.71) * 4.0), hash(id + k * vec2f(1.7, 9.2)) < u.p.w);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    // Every cell is lit or black with a half circle of the other on one edge. On each beat the half circle swells
    // over the cell until the cell is its colour, while the next one comes in from an edge: at the end of a step the
    // cell is exactly the next step's start, so it never jumps.
    // 4 + floor(p * 16) rows
    let n = 4.0 + floor(u.p.x * 16.0);
    let c = (uv - 0.5) * vec2f(u.aspect, 1.0) * n + 0.5 * n;
    let id = floor(c);
    let l = c - id;
    // a soft edge of about a pixel of a 1080-line picture each way, in cells
    let soft = n * 1.2 / 1080.0;
    let s = u.beat - u.p.z * (id.x / (n * u.aspect) + 0.35 * hash(id + 7.0));
    let k = floor(s);
    // Move: how much of the beat is motion, the rest rest
    let m = smoothstep(0.0, max(u.p.y, 0.05), fract(s));
    // lit or black, swapping every step (fract keeps it right before the first beat, where k is negative)
    let b = floor(fract((k + floor(hash(id) * 2.0)) * 0.5) * 2.0 + 0.5);
    var v = mix(b, 1.0 - b, 1.0 - smoothstep(-soft, soft, length(l - moon_edge(moon_from(id, k))) - mix(0.5, 1.12, m)));
    v = mix(v, b, 1.0 - smoothstep(-soft, soft, length(l - moon_edge(moon_from(id, k + 1.0))) - 0.5 * m));
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let colour = smoothstep(0.0, 0.1, u.q[0].x);
    return v * mix(vec3f(1.0), vivid(hash(id) * 0.25 + id.y / n * 0.3 + u.q[0].x), colour);
}
