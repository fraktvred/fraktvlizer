fn fx(uv: vec2f) -> vec3f {
    // a jolt in a random direction that settles; Rate: every half beat, beat, 2 beats, bar
    let period = in_bars(exp2(floor(u.p.z * 3.99) - 1.0));
    let n = floor(u.beat / period);
    let hit = exp(-fract(u.beat / period) * mix(2.0, 14.0, u.p.y));
    let r = fract(sin(vec3f(n, n + 1.7, n + 3.3) * vec3f(127.1, 311.7, 74.7)) * 43758.5453) - 0.5;
    let a = r.z * u.p.w * 0.6 * hit;
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let turned = vec2f(q.x * cos(a) - q.y * sin(a), q.x * sin(a) + q.y * cos(a));
    let w = turned / vec2f(u.aspect, 1.0) + 0.5 + r.xy * u.p.x * 0.2 * hit;
    return src(1.0 - abs(fract(w * 0.5) * 2.0 - 1.0));
}
