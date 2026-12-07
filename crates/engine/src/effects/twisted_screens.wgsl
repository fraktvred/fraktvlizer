fn twisted_screens_rot(v: vec2f, a: f32) -> vec2f {
    let c = cos(a);
    let s = sin(a);
    return vec2f(c * v.x + s * v.y, c * v.y - s * v.x);
}
// The picture cut into upright square bars seen straight on, without perspective, each carrying its strip on
// all four sides. Every row of pixels sees a bar as a square turned by that row's angle, so a face is met
// exactly, with no march.
fn fx(uv: vec2f) -> vec3f {
    let s = (uv - 0.5) * vec2f(u.aspect, -1.0);
    // 4 + floor(p * 36) bars
    let pitch = u.aspect / (4.0 + floor(u.p.x * 36.0));
    let h = pitch * 0.5;
    let col = floor((s.x + u.aspect * 0.5) / pitch);
    // floor(p * 3 + 0.5): never, or a quarter turn every bar, 2 beats or beat
    let every = floor(u.p.w * 3.0 + 0.5);
    let period = select(1.0, in_bars(8.0 / exp2(every)), every > 0.0);
    var best = 1e9;
    var along = 0.0;
    var centre = 0.0;
    var facing = vec2f(0.0, -1.0);
    // a turned bar reaches into its neighbours' strips, so the three nearest are tried and the nearest face wins
    for (var k = -1; k <= 1; k++) {
        let id = col + f32(k);
        let cx = (id + 0.5) * pitch - u.aspect * 0.5;
        // Phase holds each bar's flip back a quarter beat more than the last, and offsets its twist
        let x = (u.beat - id * u.p.z * 0.25) / period;
        let quarters = select(0.0, floor(x) + smoothstep(0.0, 0.35 / period, fract(x)), every > 0.0);
        let a = quarters * 1.5707963 + u.p.y * 3.14159265 * sin(s.y * 2.5 - u.beat * 0.7853982 + id * u.p.z * 1.5);
        let ro = twisted_screens_rot(vec2f(s.x - cx, -4.0), -a);
        let raw = twisted_screens_rot(vec2f(0.0, 1.0), -a);
        // guarded only for the divisions: the place met is taken along `raw`, or a bar standing square would
        // show its strip a hair to the side
        let rd = select(raw, vec2f(0.00001), abs(raw) < vec2f(0.00001));
        let tn = (-h * sign(rd) - ro) / rd;
        let tf = (h * sign(rd) - ro) / rd;
        let t0 = max(tn.x, tn.y);
        if t0 < min(tf.x, tf.y) && t0 < best {
            best = t0;
            let face = select(vec2f(0.0, -sign(rd.y)), vec2f(-sign(rd.x), 0.0), tn.x > tn.y);
            along = dot(ro + raw * t0, vec2f(-face.y, face.x));
            facing = twisted_screens_rot(face, a);
            centre = cx;
        }
    }
    // a face straight on is the picture as it was; turned away it darkens, more so turned to the right, and
    // shows a little of itself where the picture is black
    let f = clamp(-facing.y, 0.0, 1.0);
    let shade = (0.2 + 0.8 * f * f) * (1.0 - 0.5 * step(0.0, facing.x) * (1.0 - f));
    let colour = src((vec2f(centre + clamp(along, -h, h), s.y)) / vec2f(u.aspect, -1.0) + 0.5);
    return select(vec3f(0.0), colour * shade + 0.05 * (1.0 - f * f) * shade, best < 1e8);
}
