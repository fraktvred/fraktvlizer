fn fx(uv: vec2f) -> vec3f {
    // Zoom 0.5 is the picture's own size, 0 a quarter, 1 four times
    let k = exp2((0.5 - u.p.x) * 4.0);
    let a = u.p.y * 6.2831853;
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0) * k;
    let r = vec2f(q.x * cos(a) - q.y * sin(a), q.x * sin(a) + q.y * cos(a));
    let w = r / vec2f(u.aspect, 1.0) + vec2f(u.p.z, u.p.w);
    return src(1.0 - abs(fract(w * 0.5) * 2.0 - 1.0));
}
