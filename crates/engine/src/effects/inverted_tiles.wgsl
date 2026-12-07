fn itiles_hash(p: vec3f) -> f32 {
    var q = fract(p * vec3f(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.x + q.y) * q.z);
}

// 1 where the tile under uv is inverted at step s. Split halves a cell both ways; Checker leans the roll onto one colour
// of a chessboard that swaps each step, so at 1 the tiles flicker as a strict checkerboard.
fn itiles_on(uv: vec2f, s: f32) -> f32 {
    let grid = vec2f(1.0 + floor(u.p.x * 23.0), 1.0 + floor(u.p.y * 31.0));
    var cell = floor(uv * grid);
    var sub = 0.0;
    if (itiles_hash(vec3f(cell, s + 91.0)) < u.q[0].y) {
        cell = floor(uv * grid * 2.0);
        sub = 1000.0;
    }
    let parity = (cell.x + cell.y + s) - 2.0 * floor((cell.x + cell.y + s) * 0.5);
    let chance = u.p.z * mix(1.0, 2.0 * parity, u.p.w);
    return select(0.0, 1.0, itiles_hash(vec3f(cell + sub, s)) < chance);
}

fn fx(uv: vec2f) -> vec3f {
    let c = src(uv);
    // Every: every 4 beats (in bars), 2 beats, beat, half beat, quarter beat
    let every = in_bars(exp2(2.0 - floor(u.q[0].x * 4.99)));
    let steps = u.beat / every;
    let s = floor(steps);
    let fade = select(smoothstep(0.0, u.q[0].z, fract(steps)), 1.0, u.q[0].z < 0.001);
    let k = mix(itiles_on(uv, s - 1.0), itiles_on(uv, s), fade);
    let lit = clamp(c, vec3f(0.0), vec3f(1.0));
    // adding 1 - 2 * luma to every channel flips the brightness and keeps the colour (blue stays blue);
    // Keep colour 0 is the plain negative
    let luma = dot(lit, vec3f(0.2126, 0.7152, 0.0722));
    let flipped = mix(1.0 - lit, clamp(lit + 1.0 - 2.0 * luma, vec3f(0.0), vec3f(1.0)), u.q[1].x);
    return mix(c, flipped, k * u.q[0].w);
}
