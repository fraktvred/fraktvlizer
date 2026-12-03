// the 8 × 8 Bayer matrix's threshold for a pixel: each bit pair of the position adds a finer 2 × 2 step
fn dither_bayer(p: vec2u) -> f32 {
    var v = 0u;
    for (var i = 0u; i < 3u; i++) {
        let x = (p.x >> i) & 1u;
        let y = (p.y >> i) & 1u;
        v += (2u * (x ^ y) + y) << (2u * (2u - i));
    }
    return (f32(v) + 0.5) / 64.0;
}
fn fx(uv: vec2f) -> vec3f {
    let rows = floor(mix(540.0, 90.0, u.p.x));
    let grid = vec2f(floor(rows * u.aspect), rows);
    let cell = floor(uv * grid);
    let c = clamp(src((cell + 0.5) / grid), vec3f(0.0), vec3f(1.0));
    // 2 + floor(p * 6.99) shades
    let steps = 1.0 + floor(u.p.y * 6.99);
    let threshold = dither_bayer(vec2u(cell) % 8u);
    let mono = floor(dot(c, vec3f(0.2126, 0.7152, 0.0722)) * steps + threshold) / steps;
    let each = floor(c * steps + threshold) / steps;
    return mix(vec3f(mono), each, u.p.z);
}
