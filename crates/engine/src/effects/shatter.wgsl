fn hash2(p: vec2f) -> vec2f {
    return fract(sin(vec2f(dot(p, vec2f(127.1, 311.7)), dot(p, vec2f(269.5, 183.3)))) * 43758.5453);
}
fn fx(uv: vec2f) -> vec3f {
    let n = mix(3.0, 16.0, u.p.x);
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0) * n;
    // Change: never, every bar, 2 beats, beat, half beat
    let k = floor(u.p.w * 4.99);
    let seed = select(0.0, floor(u.beat / in_bars(exp2(3.0 - k))), k > 0.5);
    // the shard is the cell of the nearest random point
    let base = floor(p);
    var best = 9.0;
    var site = vec2f(0.0);
    var id = vec2f(0.0);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let c = base + vec2f(f32(i), f32(j));
            let s = c + hash2(c);
            let d = dot(p - s, p - s);
            if d < best { best = d; site = s; id = c; }
        }
    }
    // each shard slides and turns about its point by its own random amount
    let r = hash2(id + seed * 13.7) - 0.5;
    let a = r.x * u.p.z * 1.5;
    let l = p - site;
    let w = site + vec2f(l.x * cos(a) - l.y * sin(a), l.x * sin(a) + l.y * cos(a)) + r * u.p.y * 2.0;
    let back = w / n / vec2f(u.aspect, 1.0) + 0.5;
    return src(1.0 - abs(fract(back * 0.5) * 2.0 - 1.0));
}
