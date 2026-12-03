fn gen(uv: vec2f, t: f32) -> vec3f {
    // The same circle in every cell, cut off by the cell. One wave across the grid sets where it sits: Rule 0 moves
    // it up and down along a slant, so suns rise through the cells; Rule 1 towards the middle, one big flower.
    // 6 + floor(p * 24) rows
    let n = 6.0 + floor(u.p.x * 24.0);
    let c = (uv - 0.5) * vec2f(u.aspect, 1.0) * n;
    let id = floor(c);
    let l = c - id - 0.5;
    let cc = (id + 0.5) / n;
    let r = length(cc);
    let kick = exp(-fract(u.beat) * 7.0);
    let rise = vec2f(0.0, -0.6 * sin(dot(cc, vec2f(1.6, 4.0)) - t * 1.3));
    let bloom = -cc / max(r, 1e-3) * 0.6 * sin(r * 7.0 - t * 1.3);
    let o = mix(rise, bloom, u.p.z) * (1.0 + u.p.w * 0.7 * kick);
    // a soft edge of about a pixel of a 1080-line picture each way, in cells
    let soft = n * 1.2 / 1080.0;
    let lit = 1.0 - smoothstep(-soft, soft, length(l - o) - (0.18 + 0.4 * u.p.y));
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let colour = smoothstep(0.0, 0.1, u.q[0].x);
    return lit * mix(vec3f(1.0), vivid(r * 0.9 - t * 0.03 + u.q[0].x), colour);
}
