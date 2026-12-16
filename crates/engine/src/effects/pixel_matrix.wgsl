// Pixel matrix: the picture on a grid of squares with its brightness cut into Levels; a square's side is drawn only where
// the next square is on another level, so alike squares merge into blocks and shapes get stepped outlines. That top layer
// stays flat; behind it copies of those edges keep falling into depth toward the centre, fading, smeared by Blur.

// Grid space: square cells, x stretched by the aspect about the middle, y as uv (down)
fn pmatrix_uv(c: vec2f) -> vec2f {
    return vec2f((c.x - 0.5) / u.aspect + 0.5, c.y);
}

fn pmatrix_luma(c: vec3f) -> f32 {
    return dot(clamp(c, vec3f(0.0), vec3f(1.0)), vec3f(0.2126, 0.7152, 0.0722));
}

// Colour 0: the square's own colour at full brightness (white on a grey picture); above, a tint through vivid
fn pmatrix_tint(c: vec3f) -> vec3f {
    if (u.q[0].w > 0.001) {
        return vivid(u.q[0].w);
    }
    let lit = clamp(c, vec3f(0.0), vec3f(1.0));
    return lit / max(max(lit.r, lit.g), max(lit.b, 0.001));
}

// Fall: still, a new copy every 2 beats, every beat, every half beat, every quarter beat
fn pmatrix_copies_a_beat() -> f32 {
    let k = floor(u.p.w * 4.99);
    return select(exp2(k - 2.0), 0.0, k < 0.5);
}

fn fx(uv: vec2f) -> vec3f {
    let cells = 8.0 + floor(u.p.x * 112.0);
    let levels = 2.0 + floor(u.p.y * 10.0);
    let depth = u.p.z;
    let blur = u.q[0].x;
    let cs = 1.0 / cells;
    let p = vec2f((uv.x - 0.5) * u.aspect + 0.5, uv.y);
    let ctr = vec2f((u.q[0].y - 0.5) * u.aspect + 0.5, u.q[0].z);
    // lines drawn as a pixel at 1080 rows: `struct U` has no picture size, and a patch node has no `tex` to ask
    let px = 1.0 / 1080.0;
    // A copy every 6 steps of the trail; the steps slide one deeper each sixth of a copy, so the copies fall
    let fall = u.beat * pmatrix_copies_a_beat() * 6.0;
    let slide = fract(fall);
    let shift = floor(fall);
    let dz = 1.0 / 48.0;
    var front = vec3f(0.0);
    var front_line = 0.0;
    var trail = vec3f(0.0);
    for (var i = 0; i < 48; i++) {
        let fi = f32(i);
        // step 0 is the flat top grid; the trail's steps shrink toward the centre as they sink
        let z = select((fi - 1.0 + slide) * dz, 0.0, i == 0);
        let g = 1.0 + z * depth * 2.0;
        let q = ctr + (p - ctr) * g;
        let c = (floor(q / cs) + 0.5) * cs;
        let dir = sign(q - c + vec2f(1e-6));
        // `src` samples, so it may not sit in a branch: the reads stay, only what follows them is skipped
        let here = src(pmatrix_uv(c));
        let beside_x = src(pmatrix_uv(c + vec2f(dir.x * cs, 0.0)));
        let beside_y = src(pmatrix_uv(c + vec2f(0.0, dir.y * cs)));
        let e = abs(q - c);
        let w = px * g * 1.4;
        // a line lies only within `w` of a cell's side: elsewhere this step adds exactly nothing
        if (any(cs * 0.5 - e < vec2f(w))) {
            let l = pmatrix_luma(here);
            let lx = pmatrix_luma(beside_x);
            let ly = pmatrix_luma(beside_y);
            let lq = floor(l * levels);
            let step_x = select(0.0, 1.0, floor(lx * levels) != lq);
            let step_y = select(0.0, 1.0, floor(ly * levels) != lq);
            // a merged side stays as a faint grid line
            let line_x = (1.0 - smoothstep(0.0, w, cs * 0.5 - e.x)) * mix(0.12, 1.0, step_x) * max(l, lx * step_x);
            let line_y = (1.0 - smoothstep(0.0, w, cs * 0.5 - e.y)) * mix(0.12, 1.0, step_y) * max(l, ly * step_y);
            let line = max(line_x, line_y);
            let tint = pmatrix_tint(here);
            if (i == 0) {
                front = tint * line;
                front_line = line;
            } else {
                let edge = max(step_x, step_y);
                // a square trails as deep as it is bright; at Depth 0 there is no trail, only the flat grid
                let reaches = select(0.0, 1.0, z <= l && depth > 0.001);
                // the copy's own step, and behind it (toward the top grid it came from) its motion blur
                let back = (shift + 1.0 - fi) - 6.0 * floor((shift + 1.0 - fi) / 6.0);
                let copy = 0.6 + 4.4 * exp(-back * mix(4.0, 0.35, blur));
                let fade = exp(-z * 2.5) * smoothstep(0.0, 0.08, z);
                trail += tint * line * (0.15 + 0.85 * edge) * fade * 0.2 * copy * reaches;
            }
        }
    }
    // the brightest top squares burn toward white
    let col = front * 1.3 + trail + vec3f(front_line * front_line * front_line * 0.4);
    return 1.0 - exp(-col * 1.6);
}
