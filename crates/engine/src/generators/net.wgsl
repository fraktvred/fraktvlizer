fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = (uv - vec2f(u.q[0].y, u.q[0].z)) * vec2f(u.aspect, 1.0) * exp2(2.0 - 4.0 * u.q[0].x);
    // Lines glides: between two counts the pair added fades in
    let n = 1.0 + u.p.x * 39.0;
    let r = u.p.w * 1.4;
    // line k's two angles are t * 0.1 + k * 0.157 * Tilt: turned on from line to line (`spun`)
    var ax = spin(t * 0.1);
    var ay = ax;
    let step_x = spin(0.15707963 * u.p.y);
    let step_y = spin(0.15707963 * u.p.z);
    var c = vec3f(0.0);
    for (var i = 0; i < 40; i++) {
        let k = f32(i);
        if k >= n { break; }
        let d = abs(p.x + ax.x * r) * abs(p.y + ay.y * r);
        ax = spun(ax, step_x);
        ay = spun(ay, step_y);
        // the floor keeps a pixel on a line finite: infinity times a colour's zero channel is NaN
        // a colour keeps a little of every channel, so the flares still burn out to white
        // white (the default) works no colour out: it was 39 % of the time
        var tint = vec3f(1.0);
        if u.q[0].w > 0.0 { tint = mix(vec3f(1.0), vivid(k * 0.0125 + t * 0.02), u.q[0].w * 0.85); }
        c += 0.00015 / max(d, 0.000001) * min(n - k, 1.0) * tint;
    }
    return c;
}
