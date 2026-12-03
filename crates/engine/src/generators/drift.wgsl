fn gen(uv: vec2f, t: f32) -> vec3f {
    // The peripheral drift illusion: discs of rings cut into black, dark grey, white and light grey segments in
    // that order, which the eye reads as turning (black towards dark grey) while they stand still; neighbouring
    // discs run the other way round, so they seem to turn against each other. Step makes them really turn.
    // 1 + floor(p * 3 + 0.5) discs down the frame
    let discs = 1.0 + floor(u.p.x * 3.0 + 0.5);
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0) * discs;
    let cell = floor(p + 0.5);
    let q = p - cell;
    let way = select(-1.0, 1.0, cell.x + cell.y - 2.0 * floor((cell.x + cell.y) * 0.5) < 0.5);
    let r = length(q) * 2.0;
    // 4 * (4 + floor(p * 8 + 0.5)) segments round, each group of four one black, grey, white, grey run
    let segments = 4.0 * (4.0 + floor(u.p.y * 8.0 + 0.5));
    let ring = floor(r * 5.0);
    // floor(p * 3 + 0.5): still, or a segment's turn every in_bars(exp2(3 - k)) beats
    let step_kind = floor(u.p.z * 3.0 + 0.5);
    let every = in_bars(exp2(3.0 - step_kind));
    let stepped = select(0.0, floor(u.beat / every) + smoothstep(0.0, 0.3, fract(u.beat / every)), step_kind > 0.5);
    let a = atan2(q.y, q.x) / 6.2831853 * way;
    let f = fract(a * segments * 0.25 + ring * 0.5 + stepped * 0.25);
    // soft edges about a pixel wide at 1080 rows, in runs: a pixel is discs / 540 of a disc's radius, so
    // segments * discs / (13572 r) of a run; wider near the middle where segments are thin
    let soft = clamp(0.0001 * segments * discs / max(r, 0.02), 0.001, 0.2);
    // levels over one run, wrapped so the step from light grey back to black is soft too
    let g = select(f, f - 1.0, f > 0.93);
    let level = 0.68 - 0.68 * smoothstep(-soft, soft, g) + 0.28 * smoothstep(0.36 - soft, 0.36 + soft, g)
        + 0.72 * smoothstep(0.5 - soft, 0.5 + soft, g) - 0.32 * smoothstep(0.86 - soft, 0.86 + soft, g);
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let colour = smoothstep(0.0, 0.1, u.p.w);
    let tint = mix(vec3f(1.0), vivid(cell.x * 0.17 + cell.y * 0.11 + ring * 0.05 + u.p.w), colour);
    let inside = smoothstep(1.0 + 0.01 * discs, 1.0, r);
    return mix(vec3f(0.42), vec3f(level), inside) * tint;
}
