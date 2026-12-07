fn studs_rot(v: vec2f, a: f32) -> vec2f {
    let c = cos(a);
    let s = sin(a);
    return vec2f(c * v.x + s * v.y, c * v.y - s * v.x);
}
// The picture seen through a wall of glass pyramids: each of a stud's four sides shifts the picture its own
// way, towards the side it leans to.
fn fx(uv: vec2f) -> vec3f {
    let s = (uv - 0.5) * vec2f(u.aspect, -1.0);
    // 4 + floor(p * 36) studs across
    let n = (4.0 + floor(u.p.x * 36.0)) / u.aspect;
    let kick = exp(-fract(u.beat) * 7.0);
    let height = u.p.y * (1.0 + kick * u.q[0].x);
    // Angle turns the grid up to an eighth of a turn
    let turn = u.p.w * 0.7853982;
    let l = fract(studs_rot(s, turn) * n) - 0.5;
    let al = abs(l);
    let m = max(al.x, al.y);
    // Top: the flat middle, which leaves the picture where it is
    let sloped = step(u.p.z * 0.5, m);
    // which of the four sides, as its lean in the picture
    let lean = studs_rot(select(vec2f(0.0, sign(l.y)), vec2f(sign(l.x), 0.0), al.x > al.y), -turn);
    let lit = 0.5 + 0.5 * dot(lean, normalize(vec2f(-0.6, 0.8)));
    // faded in over the first quarter of Height, so at 0 the picture is as it was
    let amount = min(height * 4.0, 1.0) * sloped;
    // dark seams where studs meet, along a stud's four ridges and round its top
    let seam = smoothstep(0.0, 0.03, min(0.5 - m, min(abs(al.x - al.y) + (1.0 - sloped), abs(m - u.p.z * 0.5))));
    let shade = mix(1.0, (0.3 + 0.9 * lit * lit) * mix(0.45, 1.0, seam), amount);
    return src((s - lean * height * 1.5 / n * sloped) / vec2f(u.aspect, -1.0) + 0.5) * shade + 0.05 * lit * amount;
}
