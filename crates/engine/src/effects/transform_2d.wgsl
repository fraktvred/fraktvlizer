// Where the picture is read for `uv` (xy) and how much of it covers that pixel (z, 0 past its edges)
fn place(uv: vec2f) -> vec3f {
    let frame = vec2f(u.aspect, 1.0);
    let anchor = vec2f(u.q[0].z, u.q[0].w);
    let size = vec2f(u.q[0].x, u.q[0].y) * 2.0 * u.p.z * 4.0;
    // clockwise, so the picture is read turned the other way
    let a = (u.p.w - 0.5) * 6.2831853;
    let d = (uv - anchor - vec2f(u.p.x * 2.0 - 1.0, u.p.y * 2.0 - 1.0)) * frame;
    let turned = vec2f(d.x * cos(a) + d.y * sin(a), d.y * cos(a) - d.x * sin(a)) / frame;
    let at = turned / max(size, vec2f(1e-5)) + anchor;
    // the edge fades over a pixel at 1080 rows, all of it outside the picture, so at rest no pixel changes;
    // thinner than that pixel, the picture fades out whole instead of leaving a line at size 0
    let inside = (0.5 - abs(at - 0.5)) * size * frame * 1080.0;
    let cover = clamp(inside + 1.0, vec2f(0.0), vec2f(1.0)) * min(size * frame * 1080.0, vec2f(1.0));
    return vec3f(at, cover.x * cover.y);
}
fn fx(uv: vec2f) -> vec3f {
    let at = place(uv);
    return src(at.xy) * at.z;
}
