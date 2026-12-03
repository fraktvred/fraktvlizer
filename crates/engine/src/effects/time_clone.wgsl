
// One copy centred at `at` (screen units, height 1), turned by `a`, `size` high, `age` back: the picture
// then, black outside it. It always samples, so the sample stays in uniform control flow.
fn time_copy(s: vec2f, at: vec2f, a: f32, size: f32, age: f32) -> vec3f {
    let local = tunnel_turn(s - at, a) / size;
    let uv = local / vec2f(u.aspect, 1.0) + 0.5;
    let inside = all(uv >= vec2f(0.0)) && all(uv <= vec2f(1.0));
    return past(uv, age) * select(0.0, 1.0, inside);
}
fn fx(uv: vec2f) -> vec3f {
    let s = tunnel_turn((uv - 0.5) * vec2f(u.aspect, 1.0), u.q[0].y * 6.2831853);
    // u32(p * 2.99): Circle, Line, Grid; 2 + floor(p * 10) copies, as Clone
    let mode = u32(u.p.x * 2.99);
    let n = 2.0 + floor(u.p.y * 10.0);
    let size = 0.1 + u.p.w * 0.9;
    let taper = u.q[0].w * 0.9;
    let reach = u.p.z * 0.5 * vec2f(u.aspect, 1.0);
    var out = vec3f(0.0);
    if (mode == 0u) {
        for (var i = 0; i < i32(n); i++) {
            let a = f32(i) / n * 6.2831853 * u.q[0].z;
            let along = f32(i) / (n - 1.0);
            let at = vec2f(sin(a), cos(a)) * reach.y;
            out = max(out, time_copy(s, at, a, size * (1.0 - taper * along), u.q[0].x * along));
        }
    } else if (mode == 1u) {
        for (var i = 0; i < i32(n); i++) {
            let along = f32(i) / (n - 1.0);
            let at = vec2f((along * 2.0 - 1.0) * reach.x, 0.0);
            out = max(out, time_copy(s, at, 0.0, size * (1.0 - taper * along), u.q[0].x * along));
        }
    } else {
        // shortcut: as Clone's grid, a copy bigger than one and a half cells is cut at its neighbours
        let cell = round((s / max(reach, vec2f(0.0001)) + 1.0) * 0.5 * (n - 1.0));
        for (var dy = -1; dy <= 1; dy++) {
            for (var dx = -1; dx <= 1; dx++) {
                let at = clamp(cell + vec2f(f32(dx), f32(dy)), vec2f(0.0), vec2f(n - 1.0));
                let along = (at.y * n + at.x) / (n * n - 1.0);
                let centre = (at / (n - 1.0) * 2.0 - 1.0) * reach;
                out = max(out, time_copy(s, centre, 0.0, size * (1.0 - taper * along), u.q[0].x * along));
            }
        }
    }
    return out;
}
