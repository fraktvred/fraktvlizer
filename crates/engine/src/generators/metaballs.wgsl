fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    // Count glides: between two counts the ball added grows in
    let n = 3.0 + u.p.x * 5.0;
    let hit = u.p.w * exp(-fract(u.beat) * 5.0);
    let r = (0.05 + u.p.y * 0.1) * (1.0 + 0.5 * u.audio.x + 0.35 * hit);
    var f = 0.0;
    for (var i = 0; i < 8; i++) {
        let k = f32(i);
        if k >= n { break; }
        let at = vec2f(0.45 * u.aspect * sin(t * (0.31 + 0.07 * k) + k * 2.1), 0.32 * cos(t * (0.27 + 0.05 * k) + k * 1.3));
        let d = p - at;
        f += r * r / max(dot(d, d), 0.00001) * min(n - k, 1.0);
    }
    let fill = smoothstep(0.9, 1.05, f);
    let tone = mix(vec3f(1.0), vivid(min(f, 4.0) * 0.12 + t * 0.03), u.p.z);
    return tone * max(fill, 0.25 * min(f, 1.0) * (1.0 - fill));
}
