fn ascii_glyph(level: u32) -> u32 {
    // 5 × 5 bitmaps, bit y * 5 + x from the top left, in order of how much they cover: space . : - + = * @ #
    var glyphs = array<u32, 9>(0u, 4194304u, 131200u, 14336u, 145536u, 459200u, 703136u, 15521582u, 11512810u);
    return glyphs[min(level, 8u)];
}
fn fx(uv: vec2f) -> vec3f {
    let rows = floor(mix(90.0, 20.0, u.p.x));
    let grid = vec2f(floor(rows * u.aspect), rows);
    let p = uv * grid;
    let c = src((floor(p) + 0.5) / grid);
    let luma = dot(c, vec3f(0.2126, 0.7152, 0.0722));
    let level = u32(clamp((luma - 0.5) * mix(1.0, 3.0, u.p.z) + 0.5, 0.0, 1.0) * 8.99);
    // a glyph's 5 × 5 dots in a 6 × 6 cell, so neighbours keep a gap
    let spot = vec2u(floor(fract(p) * 6.0));
    let lit = spot.x < 5u && spot.y < 5u && ((ascii_glyph(level) >> (spot.y * 5u + spot.x)) & 1u) == 1u;
    let tint = mix(vec3f(1.0), c / max(max(c.r, max(c.g, c.b)), 1e-3), u.p.y);
    return tint * select(0.0, 1.0, lit);
}
