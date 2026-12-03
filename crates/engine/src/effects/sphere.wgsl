fn fx(uv: vec2f) -> vec3f {
    // the picture wrapped round a ball (mirrored once round, so it has no seam)
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0) / mix(0.15, 0.6, u.p.x);
    let d = dot(q, q);
    let n = vec3f(q.x, -q.y, sqrt(max(1.0 - d, 0.0)));
    // Tilt leans the ball towards the viewer, Spin turns it about its axis
    let t = (u.p.z - 0.5) * 3.14159265;
    let n1 = vec3f(n.x, n.y * cos(t) - n.z * sin(t), n.y * sin(t) + n.z * cos(t));
    let s = u.p.y * 6.2831853;
    let n2 = vec3f(n1.x * cos(s) + n1.z * sin(s), n1.y, -n1.x * sin(s) + n1.z * cos(s));
    let lon = atan2(n2.x, n2.z) / 6.2831853 + 0.5;
    let lat = 0.5 - asin(clamp(n2.y, -1.0, 1.0)) / 3.14159265;
    let inside = 1.0 - smoothstep(0.97, 1.0, d);
    return src(vec2f(abs(fract(lon) * 2.0 - 1.0), lat)) * inside * mix(1.0, n.z, u.p.w);
}
