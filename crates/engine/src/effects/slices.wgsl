fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn fx(uv: vec2f) -> vec3f {
    // Every cell of a square grid is a window onto the picture. Row by row the windows slide sideways, and a few
    // cells turn by a quarter, so the picture comes apart along the grid while it can still be read.
    // 3 + floor(p * 12) rows
    let n = 3.0 + floor(u.p.x * 12.0);
    let c = (uv - 0.5) * vec2f(u.aspect, 1.0) * n;
    let id = floor(c);
    var l = c - id - 0.5;
    let f = fract(u.beat);
    // Kick: each row jolts to its own offset on the beat and is back by the next one
    let jolt = (hash(vec2f(id.y, floor(u.beat))) - 0.5) * 2.0 * u.p.w * smoothstep(0.0, 0.15, f) * (1.0 - smoothstep(0.5, 1.0, f));
    let off = u.p.y * 1.5 * sin(id.y * 1.3 + u.time * 0.6) + jolt;
    if hash(id + floor(u.beat) * 0.77) < u.p.z {
        l = vec2f(-l.y, l.x);
    }
    let at = (id + 0.5 + l + vec2f(off, 0.0)) / n / vec2f(u.aspect, 1.0) + 0.5;
    // the picture wraps round where a window slides off it
    return src(vec2f(fract(at.x), at.y));
}
