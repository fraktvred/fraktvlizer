// How far back the last colour is, as `past`'s age: Delay, or with Sync on that many beats, worked out from the
// beats between this frame and the last (`u.last.y`) over the frames kept, so it follows the tempo and frame rate.
// shortcut: a patch node and a picture have no last frame's beat and keep Delay, until their ring carries one.
fn rgb_delay_last() -> f32 {
    // floor(p * 3.99): off, then exp2(k - 3) beats
    let k = floor(u.p.z * 3.99);
    let per_frame = u.beat - u.last.y;
    let synced = clamp(exp2(k - 3.0) / (max(u.opacity - 1.0, 1.0) * per_frame), 0.0, 1.0);
    return select(u.p.x, synced, k >= 1.0 && per_frame > 0.0 && per_frame < 0.5);
}
// The picture `f` of the way back (0 now, the live picture; 1 the last colour), drifted out from the middle by its
// age. At Drift 0 it samples `uv` itself, since `c + (uv - c)` is not always `uv` in floats.
fn rgb_delay_at(uv: vec2f, f: f32, last: f32) -> vec3f {
    if (f <= 0.0) { return src(uv); }
    let c = effect_centre();
    return past(select(uv, c + (uv - c) * (1.0 - u.p.w * 0.1 * f), u.p.w > 0.0), last * f);
}
fn fx(uv: vec2f) -> vec3f {
    let last = rgb_delay_last();
    let now = rgb_delay_at(uv, 0.0, last);
    let half = rgb_delay_at(uv, 0.5, last);
    let back = rgb_delay_at(uv, 1.0, last);
    // select(red first, blue first, p >= 0.5)
    let blue_first = u.p.y >= 0.5;
    var out = select(vec3f(now.r, half.g, back.b), vec3f(back.r, half.g, now.b), blue_first);
    if (u.q[0].x > 0.0) {
        // Echoes: 8 moments, each tinted along red, green, blue by its age; each colour's weights sum to white
        var sum = vec3f(0.0);
        var weights = vec3f(0.0);
        let at = select(vec3f(0.0, 0.5, 1.0), vec3f(1.0, 0.5, 0.0), blue_first);
        for (var i = 0; i < 8; i++) {
            let f = f32(i) / 7.0;
            let w = max(1.0 - abs(f - at) * 2.0, vec3f(0.0));
            sum += rgb_delay_at(uv, f, last) * w;
            weights += w;
        }
        out = mix(out, sum / weights, u.q[0].x);
    }
    return mix(src(uv), out, u.q[0].y);
}
