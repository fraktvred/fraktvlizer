fn gen(uv: vec2f, t: f32) -> vec3f {
    // Lights running round the frame's edge and round frames nested inside it, for a slice warped onto a box
    // face or a truss: every frame dim, its runners bright, neighbouring frames running opposite ways.
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let half_size = vec2f(u.aspect, 1.0) * 0.5;
    // 1 + floor(p * 5 + 0.5) frames
    let frames = 1.0 + floor(u.p.x * 5.0 + 0.5);
    let margin = 0.03;
    let gap = (0.5 - margin) / (frames + 0.3);
    // how far in from the outer edge, along the nearest side: equal depths are rectangles
    let depth = min(half_size.x - abs(p.x), half_size.y - abs(p.y));
    let k = clamp(floor((depth - margin) / gap + 0.5), 0.0, frames - 1.0);
    let at = margin + k * gap;
    let a = half_size.x - at;
    let b = half_size.y - at;
    // how far round frame k, clockwise from its top left corner (uv runs downwards)
    var round_by = 0.0;
    if a - abs(p.x) < b - abs(p.y) {
        round_by = select(4.0 * a + 2.0 * b + (b - p.y), 2.0 * a + (p.y + b), p.x > 0.0);
    } else {
        round_by = select(2.0 * a + 2.0 * b + (a - p.x), p.x + a, p.y < 0.0);
    }
    let along = round_by / (4.0 * a + 4.0 * b);
    // 1 + floor(p * 3 + 0.5) runners a frame
    let runners = 1.0 + floor(u.p.y * 3.0 + 0.5);
    let way = select(-1.0, 1.0, k - 2.0 * floor(k * 0.5) < 0.5);
    // the outer frame goes round once a bar, each one inside a quarter faster
    let x = fract(u.beat / bar_beats() * (1.0 + k * 0.25) - way * along * runners);
    let tail = 0.05 + u.p.z * 0.6;
    let comet = select(0.0, pow(1.0 - x / tail, 1.5), x < tail);
    let width = 0.0015 + u.p.w * 0.01;
    let line = smoothstep(width + 0.0012, width, abs(depth - at));
    let flash = 0.3 * exp(-fract(u.beat) * 5.0);
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let colour = smoothstep(0.0, 0.1, u.q[0].x);
    let tint = mix(vec3f(1.0), vivid(k / frames * 0.5 + along + u.q[0].x), colour);
    return vec3f(line * max(comet, 0.08 + flash)) * tint;
}
