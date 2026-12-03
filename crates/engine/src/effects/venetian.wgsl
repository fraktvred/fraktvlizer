fn fx(uv: vec2f) -> vec3f {
    // slats that turn about their middle like blinds: narrower as they turn, black between,
    // the picture upside down on their back (Turn past 0.5)
    let count = 2.0 + floor(u.p.x * 30.0);
    let vertical = u.p.w >= 0.5;
    let along = select(uv.y, uv.x, vertical);
    let i = floor(along * count);
    let t = fract(along * count) - 0.5;
    // Wave turns each slat a little further than the one before
    let c = cos((u.p.y + i / count * u.p.z) * 3.14159265);
    let shown = select(0.0, 1.0, abs(t) <= abs(c) * 0.5);
    let s = clamp((i + 0.5 + t / select(c, 1e-3, abs(c) < 1e-3)) / count, 0.0, 1.0);
    return src(select(vec2f(uv.x, s), vec2f(s, uv.y), vertical)) * shown;
}
