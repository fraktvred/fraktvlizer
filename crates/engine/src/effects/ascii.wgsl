// 7 × 7 bitmaps, bit y * 7 + x from the top left, bits 0..31 in x and 32..48 in y. First 14 shades of two glyphs of
// about the same cover, in order of how much they cover: (space space) (. `) (: ,) (; ^) (~ +) (v =) (r x) (c *) (% o)
// (a e) (H N) (S $) (B 0) (# @); then the edge glyphs - \ | /, in the order of `ascii_edge`'s turn, each the whole
// cell long so an outline joins up. # sits in the top shade, where white lands (user, 2026-12-04: one shade lower it
// never showed). ^ where - was, since a dash in every dim cell read as outline (user, 2026-12-06).
fn ascii_glyph(i: u32) -> vec2u {
    var glyphs = array<vec2u, 32>(
        vec2u(0u, 0u), vec2u(0u, 0u), vec2u(0u, 64u), vec2u(1028u, 0u),
        vec2u(1024u, 64u), vec2u(2147483648u, 4160u), vec2u(2147484672u, 4160u), vec2u(71631872u, 0u),
        vec2u(422674432u, 3u), vec2u(2277639168u, 64u), vec2u(674250752u, 8354u), vec2u(3759112192u, 3u),
        vec2u(342310912u, 1032u), vec2u(3293593600u, 66833u), vec2u(338132992u, 30984u), vec2u(2547139584u, 68u),
        vec2u(1090785731u, 100112u), vec2u(405766144u, 64012u), vec2u(3825696768u, 63755u), vec2u(4096229376u, 63499u),
        vec2u(535847105u, 67084u), vec2u(422666689u, 67341u), vec2u(130048190u, 64012u), vec2u(2277662472u, 8692u),
        vec2u(401629375u, 65036u), vec2u(1496608958u, 64028u), vec2u(4099920162u, 35095u), vec2u(3669450942u, 129035u),
        vec2u(266338304u, 0u), vec2u(16843009u, 65793u), vec2u(2164392968u, 8256u), vec2u(1090785344u, 1040u),
    );
    return glyphs[min(i, 31u)];
}
fn ascii_luma(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
// How brightness rises across cell `cell` of `grid` (rightwards, downwards), from four reads in it.
fn ascii_slope(cell: vec2f, grid: vec2f) -> vec2f {
    let l = vec4f(
        ascii_luma(src((cell + vec2f(0.25, 0.25)) / grid)),
        ascii_luma(src((cell + vec2f(0.75, 0.25)) / grid)),
        ascii_luma(src((cell + vec2f(0.25, 0.75)) / grid)),
        ascii_luma(src((cell + vec2f(0.75, 0.75)) / grid)),
    );
    return vec2f(l.y + l.w - l.x - l.z, l.z + l.w - l.x - l.y);
}
// The edge glyph along a cell's outline (28 + one of four turns), or 0 where the cell holds no edge. The outline runs
// across `slope`. 1.6 is 0.8 of the most a sharp edge gives (2), so only near black-to-white outlines draw one (user,
// 2026-12-06: at 1.3 there were too many - / | \); and only the cell whose slope is steepest of it and its neighbours
// across the outline draws it (user, 2026-12-04: every cell a band's edge touched drew one, so thin bands turned to all
// / | \).
fn ascii_edge(cell: vec2f, grid: vec2f, slope: vec2f) -> u32 {
    let steep = length(slope);
    if steep < 1.6 { return 0u; }
    let step = round(slope / steep);
    if length(ascii_slope(cell + step, grid)) > steep || length(ascii_slope(cell - step, grid)) >= steep { return 0u; }
    let turn = atan2(slope.x, -slope.y);
    return 28u + u32(round((turn + 3.14159265) / 0.78539816)) % 4u;
}
fn fx(uv: vec2f) -> vec3f {
    let rows = floor(mix(90.0, 20.0, u.p.x));
    let grid = vec2f(floor(rows * u.aspect), rows);
    let p = uv * grid;
    let cell = floor(p);
    // four reads a cell, so fine detail moving through it changes its shade gently and its slope shows
    let tl = src((cell + vec2f(0.25, 0.25)) / grid);
    let tr = src((cell + vec2f(0.75, 0.25)) / grid);
    let bl = src((cell + vec2f(0.25, 0.75)) / grid);
    let br = src((cell + vec2f(0.75, 0.75)) / grid);
    let c = (tl + tr + bl + br) * 0.25;
    let l = vec4f(ascii_luma(tl), ascii_luma(tr), ascii_luma(bl), ascii_luma(br));
    let edge = ascii_edge(cell, grid, vec2f(l.y + l.w - l.x - l.z, l.z + l.w - l.x - l.y));
    let level = u32(clamp((ascii_luma(c) - 0.5) * mix(1.0, 3.0, u.p.z) + 0.5, 0.0, 1.0) * 13.99);
    // which of the shade's two glyphs a cell shows is fixed per cell, so the text stays steady
    let id = vec2u(cell);
    let variant = (((id.x * 73856093u) ^ (id.y * 19349663u)) >> 7u) & 1u;
    let glyph = ascii_glyph(select(level * 2u + variant, edge, edge > 0u));
    // a glyph's 7 × 7 dots in an 8 × 8 cell, so neighbours keep a gap
    let spot = vec2u(floor(fract(p) * 8.0));
    let bit = spot.y * 7u + spot.x;
    let word = select(glyph.x, glyph.y, bit >= 32u);
    let lit = spot.x < 7u && spot.y < 7u && ((word >> (bit & 31u)) & 1u) == 1u;
    let tint = mix(vec3f(1.0), c / max(max(c.r, max(c.g, c.b)), 1e-3), u.p.y);
    return tint * select(0.0, 1.0, lit);
}
