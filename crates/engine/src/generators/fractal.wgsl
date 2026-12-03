fn gen(uv: vec2f, t: f32) -> vec3f {
    var p = (uv - 0.5) * vec2f(u.aspect, 1.0) * (0.4 + u.p.x * 2.4) * (1.0 - 0.06 * exp(-fract(u.beat) * 4.0));
    let fold = vec2f(0.55 + 0.08 * sin(t * 0.21), 0.45 + 0.08 * cos(t * 0.17)) + (u.p.y - 0.5) * 0.3;
    var trap = 10.0;
    var sum = 0.0;
    for (var i = 0; i < 6; i++) {
        p = abs(p) / max(dot(p, p), 0.001) - fold; // Kali's fold
        trap = min(trap, min(abs(p.x), abs(p.y))); // distance to the axes lights the filaments
        sum += length(p);
    }
    let v = exp(-trap * (5.0 + (1.0 - u.p.w) * 50.0));
    return (0.55 + 0.45 * cos(sum * u.p.z * 0.8 + t * 0.3 + vec3f(0.0, 2.0, 4.0))) * v;
}
