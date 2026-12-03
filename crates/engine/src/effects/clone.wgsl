
// One copy centred at `at` (screen units, height 1), turned by `a`, `size` high: the picture there, black
// outside it. It always samples, so the sample stays in uniform control flow.
fn clone_copy(s: vec2f, at: vec2f, a: f32, size: f32) -> vec3f {
    let local = tunnel_turn(s - at, a) / size;
    let uv = local / vec2f(u.aspect, 1.0) + 0.5;
    let inside = all(uv >= vec2f(0.0)) && all(uv <= vec2f(1.0));
    return src(uv) * select(0.0, 1.0, inside);
}
fn fx(uv: vec2f) -> vec3f {
    // Turn turns everything round the centre
    let s = tunnel_turn((uv - 0.5) * vec2f(u.aspect, 1.0), u.q[0].x * 6.2831853);
    // u32(p * 2.99): Circle, Line, Grid; 2 + floor(p * 10) copies
    let mode = u32(u.p.x * 2.99);
    let n = 2.0 + floor(u.p.y * 10.0);
    let size = 0.1 + u.p.w * 0.9;
    // Taper: copy i of `last` is (1 - Taper * 0.9 * i / last) of the first
    let taper = u.q[0].z * 0.9;
    // where the outermost copies sit: 1 is the frame's edges
    let reach = u.p.z * 0.5 * vec2f(u.aspect, 1.0);
    var out = vec3f(0.0);
    if (mode == 0u) {
        for (var i = 0; i < i32(n); i++) {
            let a = f32(i) / n * 6.2831853 * u.q[0].y;
            let shrink = 1.0 - taper * f32(i) / (n - 1.0);
            out = max(out, clone_copy(s, vec2f(sin(a), cos(a)) * reach.y, a, size * shrink));
        }
    } else if (mode == 1u) {
        for (var i = 0; i < i32(n); i++) {
            let shrink = 1.0 - taper * f32(i) / (n - 1.0);
            out = max(out, clone_copy(s, vec2f((f32(i) / (n - 1.0) * 2.0 - 1.0) * reach.x, 0.0), 0.0, size * shrink));
        }
    } else {
        // n by n copies: only the nearest one and its neighbours can reach this point
        // shortcut: a copy bigger than one and a half cells is cut at its neighbours, upgrade if that shows
        let cell = round((s / max(reach, vec2f(0.0001)) + 1.0) * 0.5 * (n - 1.0));
        for (var dy = -1; dy <= 1; dy++) {
            for (var dx = -1; dx <= 1; dx++) {
                let at = clamp(cell + vec2f(f32(dx), f32(dy)), vec2f(0.0), vec2f(n - 1.0));
                let shrink = 1.0 - taper * (at.y * n + at.x) / (n * n - 1.0);
                out = max(out, clone_copy(s, (at / (n - 1.0) * 2.0 - 1.0) * reach, 0.0, size * shrink));
            }
        }
    }
    return out;
}
