fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn gen(uv: vec2f, t: f32) -> vec3f {
    // Stripes along one diagonal of each cell of a slowly warped grid, every other one lit. An even stripe count puts
    // the split points of a shared edge in the same places for both cells, so stripes run on across the border, or
    // meet in a chevron where the diagonals differ, and diamonds where four cells turn towards each other.
    // 4 + floor(p * 14) rows
    let n = 4.0 + floor(u.p.x * 14.0);
    let c = (uv - 0.5) * vec2f(u.aspect, 1.0) * n;
    let w = c + u.p.z * 0.6 * vec2f(sin(c.y * 0.55 + t * 0.4) + 0.5 * sin(c.x * 0.31 - t * 0.3),
                                    sin(c.x * 0.47 - t * 0.35) + 0.5 * sin(c.y * 0.29 + t * 0.25));
    let id = floor(w);
    let l = w - id;
    // 2 + 2 * floor(p * 4) stripes a cell
    let k = 2.0 + 2.0 * floor(u.p.y * 4.0);
    // Flip: the share of cells that swap their diagonal on each beat
    let flip = hash(id + floor(u.beat) * 1.7) < u.p.w * 0.5;
    let anti = (hash(id) < 0.5) != flip;
    let s = select(l.x + l.y, l.x - l.y + 1.0, anti);
    let x = s * k * 0.5;
    // about a pixel of a 1080-line picture, in stripes (the warp stretches cells by up to 1 + 0.6 * Warp)
    let soft = k * 0.5 * n * (1.0 + u.p.z * 0.6) * 0.75 / 1080.0;
    let lit = smoothstep(0.25 - soft, 0.25 + soft, abs(fract(x) - 0.5));
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let colour = smoothstep(0.0, 0.1, u.q[0].x);
    return lit * mix(vec3f(1.0), vivid(hash(id) * 0.3 + s * 0.1 + u.q[0].x), colour);
}
