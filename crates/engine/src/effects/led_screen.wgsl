// The picture as an LED screen filmed close: each cell of a grid shows the colour at its middle as one
// round dot, black between dots, and with Glow each dot's light spreads into its neighbours' gaps.
fn led_turn(p: vec2f, a: f32) -> vec2f {
    let c = cos(a);
    let s = sin(a);
    return vec2f(c * p.x - s * p.y, s * p.x + c * p.y);
}
fn fx(uv: vec2f) -> vec3f {
    // Pitch: 480 rows of dots (fine, as a panel filmed whole) to 60 (coarse)
    let rows = mix(480.0, 60.0, u.p.x);
    // Turn: 0.5 level, either side up to an eighth of a turn, the grid against the picture
    let ang = (u.p.w - 0.5) * 0.7853982;
    let scale = vec2f(u.aspect, 1.0) * rows;
    let q = led_turn((uv - 0.5) * scale, ang);
    let cell = floor(q);
    let f = q - cell - 0.5;
    // Dot: a fifth to all of a cell across
    let rad = mix(0.1, 0.5, u.p.y);
    // the dots are brighter than the picture, so the screen keeps about its light where gaps are black
    let gain = clamp(0.35 / (rad * rad * 3.1415927), 1.0, 3.0);
    var sum = vec3f(0.0);
    var own = vec3f(0.0);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let o = vec2f(f32(i), f32(j));
            let middle = led_turn(cell + o + 0.5, -ang) / scale + 0.5;
            let c = max(src(middle), vec3f(0.0));
            let d = length(f - o);
            // a soft-edged dot, an eighth of a cell soft
            let dot = 1.0 - smoothstep(rad - 0.12, rad + 0.04, d);
            // Glow: a halo a cell wide round each dot
            let halo = exp(-d * d / (rad * rad + 0.08)) * u.p.z;
            sum = sum + c * (dot * gain + halo * 0.6);
            if i == 0 && j == 0 {
                own = c;
            }
        }
    }
    return min(sum, max(vec3f(1.0), own));
}
