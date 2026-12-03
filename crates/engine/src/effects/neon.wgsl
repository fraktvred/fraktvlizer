fn neon_luma(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
// Tint 0 is the picture's own colour at full strength; above it a palette colour (it fades in over the first
// twentieth, then turns the hue), a little further round where the picture is brighter
fn neon_colour(c: vec3f) -> vec3f {
    let own = c / max(max(c.r, max(c.g, c.b)), 0.05);
    return mix(own, vivid(u.p.z + neon_luma(c) * 0.25), smoothstep(0.0, 0.05, u.p.z));
}
// Width: the edge is read 1 to 4 360ths of the picture's height each way. The prototype counted its canvas's
// pixels, and its tiles were about 360 rows on the user's screen (guess: nobody judged the widths at another size)
fn neon_reach() -> vec2f { return vec2f(1.0 / u.aspect, 1.0) * (1.0 + u.p.x * 3.0) / 360.0; }
// The picture's edges, lit: the gradient from 16 reads round a circle of the reach (`neon.rs`'s chain draws with
// this too). A 3 × 3 Sobel read eight places apart lit a dot smaller than the reach once from each of them, as a
// square of eight copies (user, 2026-11-18: FM's dots came out as hollow squares); round a circle a dot gets a ring.
// The sum is scaled to the Sobel's on a smooth slope (8 × the slope × the reach), with Edges' floor under it.
fn neon_edge(uv: vec2f) -> vec3f {
    let e = neon_reach();
    var g = vec2f(0.0);
    // turned on by a sixteenth each read (cos and sin of 2 pi / 16), no trig a read
    var d = vec2f(1.0, 0.0);
    for (var i = 0; i < 16; i++) {
        g += neon_luma(src(uv + d * e)) * d;
        d = vec2f(d.x * 0.9238795 - d.y * 0.3826834, d.x * 0.3826834 + d.y * 0.9238795);
    }
    return neon_colour(src(uv)) * clamp((length(g) - 0.1) * 3.0, 0.0, 1.0);
}
// The same from four reads (a Sobel is four times the plain difference on a smooth slope): for the halo's taps
fn neon_rough(uv: vec2f) -> vec3f {
    let e = neon_reach();
    let x = neon_luma(src(uv + vec2f(e.x, 0.0))) - neon_luma(src(uv - vec2f(e.x, 0.0)));
    let y = neon_luma(src(uv + vec2f(0.0, e.y))) - neon_luma(src(uv - vec2f(0.0, e.y)));
    return neon_colour(src(uv)) * clamp((length(vec2f(x, y)) * 4.0 - 0.1) * 3.0, 0.0, 1.0);
}
fn fx(uv: vec2f) -> vec3f {
    // Pictures and patch nodes only: the main render draws Neon as `neon.rs`'s chain of passes, whose halo is
    // the edge picture at six sizes, each half the one before, the level 2^l 360ths of the height wide counted
    // 1 / l. Here one pass: eight taps over a disc of each of those six sizes, the discs turned per pixel
    // (a hash of uv, fixed in time) as Bloom's one pass does, so the halo is fine grain, not stepped copies.
    var h = fract(vec3f(uv.xyx * 4096.0) * 0.1031);
    h = h + dot(h, h.yzx + 33.33);
    let turn = fract((h.x + h.y) * h.z) * 6.28318;
    var glow = vec3f(0.0);
    for (var i = 0; i < 48; i++) {
        let level = f32(i % 6) + 1.0;
        let r = sqrt((f32(i / 6) + 0.5) / 8.0) * exp2(level) / 360.0;
        let a = f32(i) * 2.39996 + turn;
        glow += neon_rough(uv + vec2f(cos(a), sin(a)) * r / vec2f(u.aspect, 1.0)) / (level * 8.0);
    }
    return src(uv) * u.p.w + neon_edge(uv) + glow * u.p.y * 1.4;
}
