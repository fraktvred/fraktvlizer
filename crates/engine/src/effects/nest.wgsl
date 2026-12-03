fn fx(uv: vec2f) -> vec3f {
    // smaller copies of the picture inside itself, each turned a little further
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let copies = 1u + u32(u.p.x * 7.99);
    let scale = mix(0.5, 0.92, u.p.y);
    let a = u.p.z * 1.5707963;
    let half = vec2f(u.aspect, 1.0) * 0.5;
    var w = q;
    var gap = 1.0;
    for (var i = 1u; i <= copies; i++) {
        let s = pow(scale, f32(i));
        let b = -a * f32(i);
        let l = vec2f(q.x * cos(b) - q.y * sin(b), q.x * sin(b) + q.y * cos(b)) / s;
        if all(abs(l) < half) {
            w = l;
            gap = min(half.x - abs(l.x), half.y - abs(l.y)) * s;
        }
    }
    // a dark border round each copy, measured on screen
    let border = u.p.w * 0.02;
    let edge = select(1.0, smoothstep(border, border + 0.003, gap), border > 0.0);
    return src(w / vec2f(u.aspect, 1.0) + 0.5) * edge;
}
