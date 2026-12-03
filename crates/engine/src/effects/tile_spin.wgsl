fn hash(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453); }
fn fx(uv: vec2f) -> vec3f {
    // square tiles, each showing its own part of the picture turned by quarter turns or flipped
    let rows = 2.0 + floor(u.p.x * 14.0);
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0) * rows;
    let cell = floor(p);
    let local = p - cell - 0.5;
    // Change: never, every bar, 2 beats, beat, half beat
    let k = floor(u.p.w * 4.99);
    let seed = select(0.0, floor(u.beat / in_bars(exp2(3.0 - k))), k > 0.5);
    let turns = select(0.0, floor(hash(cell + seed * 5.7 + 3.1) * 3.0) + 1.0, hash(cell + seed * 17.13) < u.p.y);
    let a = turns * 1.5707963;
    var w = vec2f(local.x * cos(a) - local.y * sin(a), local.x * sin(a) + local.y * cos(a));
    w.x = select(w.x, -w.x, hash(cell + seed * 9.1 + 7.7) < u.p.z);
    return src((cell + 0.5 + w) / rows / vec2f(u.aspect, 1.0) + 0.5);
}
