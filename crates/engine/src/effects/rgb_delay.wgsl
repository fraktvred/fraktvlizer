fn fx(uv: vec2f) -> vec3f {
    let now = src(uv);
    let half = past(uv, u.p.x * 0.5);
    let last = past(uv, u.p.x);
    // select(red first, blue first, p >= 0.5)
    return select(vec3f(now.r, half.g, last.b), vec3f(last.r, half.g, now.b), u.p.y >= 0.5);
}
