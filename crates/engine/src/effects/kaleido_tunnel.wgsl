fn fx(uv: vec2f) -> vec3f {
    let c = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let r = max(length(c), 1e-4);
    // 3 + floor(p * 13) segments round
    let seg = 6.2831853 / floor(3.0 + u.p.x * 13.0);
    let z = -log(r);
    // Twist shears by the depth, never by time, so it does not jump
    let a = atan2(c.y, c.x) + 3.1415927 + z * u.p.y * 2.0;
    var across = a - seg * floor(a / seg);
    across = min(across, seg - across) / seg * 2.0;
    // a segment is as deep as it is wide (log of the radius), so the copies stay square. 0.52 segments a
    // second is the prototype's Speed at its default (guess: nobody judged another rate)
    let along = abs(fract(z / seg - u.time * 0.52) * 2.0 - 1.0);
    let col = src(vec2f(0.5) + (vec2f(across, along) - 0.5) * vec2f(1.0 / u.aspect, 1.0) * 0.9);
    return col * mix(1.0, smoothstep(0.0, 0.35, r), u.p.z);
}
