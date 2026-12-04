fn ascii_glyph(level: u32, variant: u32) -> u32 {
    // 5 × 5 bitmaps, bit y * 5 + x from the top left, two of about the same cover per level, in order of how much they
    // cover: (space space) (. `) (, :) (- ;) (~ ^) (+ =) (c x) (* o) (8 %) (H N) (0 @) (# B)
    var glyphs = array<u32, 24>(
        0u, 0u, 4194304u, 130u, 2228224u, 131200u, 14336u, 2228352u, 283712u, 17732u, 145536u, 459200u,
        14714304u, 18157905u, 703136u, 15254976u, 15252014u, 27070835u, 18415153u, 18667121u, 15324974u, 15521582u,
        11512810u, 16301615u,
    );
    return glyphs[min(level, 11u) * 2u + (variant & 1u)];
}
fn fx(uv: vec2f) -> vec3f {
    let rows = floor(mix(90.0, 20.0, u.p.x));
    let grid = vec2f(floor(rows * u.aspect), rows);
    let p = uv * grid;
    let cell = floor(p);
    let c = src((cell + 0.5) / grid);
    let luma = dot(c, vec3f(0.2126, 0.7152, 0.0722));
    let level = u32(clamp((luma - 0.5) * mix(1.0, 3.0, u.p.z) + 0.5, 0.0, 1.0) * 11.99);
    // which of the level's two glyphs a cell shows is fixed per cell, so the text stays steady
    let id = vec2u(cell);
    let variant = ((id.x * 73856093u) ^ (id.y * 19349663u)) >> 7u;
    // a glyph's 5 × 5 dots in a 6 × 6 cell, so neighbours keep a gap
    let spot = vec2u(floor(fract(p) * 6.0));
    let lit = spot.x < 5u && spot.y < 5u && ((ascii_glyph(level, variant) >> (spot.y * 5u + spot.x)) & 1u) == 1u;
    let tint = mix(vec3f(1.0), c / max(max(c.r, max(c.g, c.b)), 1e-3), u.p.y);
    return tint * select(0.0, 1.0, lit);
}
