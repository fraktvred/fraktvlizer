fn rgb_split_turn(v: vec2f, a: f32) -> vec2f { return vec2f(v.x * cos(a) - v.y * sin(a), v.x * sin(a) + v.y * cos(a)); }
// Where colour `k` samples: 1 red, 0 green, -1 blue.
fn rgb_split_at(uv: vec2f, k: f32) -> vec2f {
    // select(straight, twist, p >= 0.5)
    if (u.p.z >= 0.5) {
        // colours turned round the middle, 5% of the height at the top and bottom edges
        let c = effect_centre();
        let s = rgb_split_turn((uv - c) * vec2f(u.aspect, 1.0), u.p.x * 0.1 * k);
        return c + s / vec2f(u.aspect, 1.0);
    }
    let a = u.p.y * 6.2831853;
    // 5% of the width at Amount 1, the same length on screen at any Angle
    let d = vec2f(cos(a), sin(a) * u.aspect) * (u.p.x * 0.05);
    return uv + d * k;
}
// Colour `k`'s jump at beat step `step`: up to 5% of the width each way.
fn rgb_split_jump(k: f32, step: f32) -> vec2f {
    let s = fract(step / 256.0) * 256.0;
    let h = fract(sin(vec2f(dot(vec2f(k, s), vec2f(127.1, 311.7)), dot(vec2f(k, s), vec2f(269.5, 183.3)))) * 43758.5453);
    return (h * 2.0 - 1.0) * vec2f(1.0, u.aspect) * (u.p.w * 0.05);
}
fn fx(uv: vec2f) -> vec3f {
    // a new jump every bar, 2 beats, beat, half, quarter beat
    let step = floor(u.beat / in_bars(exp2(2.0 - floor(u.q[0].x * 4.99))));
    let r = src(rgb_split_at(uv, 1.0) + rgb_split_jump(1.0, step)).r;
    let g = src(rgb_split_at(uv, 0.0) + rgb_split_jump(0.0, step)).g;
    let b = src(rgb_split_at(uv, -1.0) + rgb_split_jump(-1.0, step)).b;
    return vec3f(r, g, b);
}
