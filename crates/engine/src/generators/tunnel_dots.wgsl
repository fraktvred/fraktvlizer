
fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = tunnel_bent((uv - 0.5) * vec2f(u.aspect, 1.0), tunnel_aim(u.q[0].x, u.q[0].y), 3.0, 0.0, 0.0, 0.0);
    let r = tunnel_hole(length(p), u.q[0].w);
    // with a Hole a cell is `length(p) / r` times wider around than deep; measuring the dot by
    // that keeps it round on screen
    let wide = max(length(p), 0.001) / r;
    let n = 8.0 + 2.0 * floor(u.p.x * 20.0 + 0.5);
    // log of the radius makes every cell a square on screen, so the dots are round and
    // grow as they come; Twist shears by the depth without `t`, so it never jumps
    let depth = -log(r) * n / 6.2831853;
    let shear = u.p.z;
    let cell = vec2f((atan2(p.x, p.y) / 6.2831853 + 0.5) * n + depth * shear, depth + t * 1.5);
    let id = floor(cell);
    // a sheared cell is a slanted box on screen: measure the dot without the shear so it
    // stays round, and shrink it to what fits between the slanted sides
    let size = (0.08 + u.p.y * 0.34) / sqrt(1.0 + shear * shear);
    let f = fract(cell) - 0.5;
    let spot = 1.0 - smoothstep(size - 0.06, size, length(vec2f((f.x - shear * f.y) * wide, f.y)));
    // the column wraps at n, so the seam on the left and right of straight down matches
    let who = vec2f(id.x - n * floor(id.x / n), id.y);
    let lit = step(0.75, hash(who + floor(u.beat) * 7.0)) * exp(-fract(u.beat) * 4.0);
    return vec3f(spot * mix(1.0, 0.25 + 0.75 * lit, u.p.w) * tunnel_far(r, 0.02, 0.25, u.q[0].z, u.q[0].w));
}
