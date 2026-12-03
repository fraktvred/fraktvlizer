// The light of spots and crossings alone. Along each of four short lines through the pixel, how lit both
// sides are (the dimmer side's light). A point is dark all round; a crossing of two lines is lit along
// two of the four and dark along the others; a plain line is lit along one, a broad bright area along
// all. So a point keeps its light less the most-lit line, a crossing the second-most less the third, and
// lines and areas give nothing. Without this every bright line grew a haze across it. Matches `star.rs`.
fn star_spot(uv: vec2f) -> vec3f {
    let c = src(uv);
    if max(c.r, max(c.g, c.b)) <= u.p.y { return vec3f(0.0); }
    let d = 0.015 / vec2f(u.aspect, 1.0);
    let luma = vec3f(0.2126, 0.7152, 0.0722);
    var lit = vec4f(0.0);
    for (var k = 0; k < 4; k++) {
        let a = f32(k) * 0.78539816;
        let off = vec2f(cos(a), sin(a)) * d;
        lit[k] = dot(min(src(uv + off), src(uv - off)), luma);
    }
    // the four sorted: most, second, third
    let hi = max(lit.x, lit.y);
    let lo = min(lit.x, lit.y);
    let hi2 = max(lit.z, lit.w);
    let lo2 = min(lit.z, lit.w);
    let most = max(hi, hi2);
    let second = max(min(hi, hi2), max(lo, lo2));
    let third = min(min(hi, hi2), max(lo, lo2));
    let own = dot(c, luma);
    let keep = clamp((max(own - most, 0.0) + max(second - third, 0.0)) / max(own, 0.001), 0.0, 1.0);
    return max(c * keep - u.p.y, vec3f(0.0)) / max(1.0 - u.p.y, 0.05);
}
// The light a spot sends `r` frame heights along an arm, per frame height of spot: Net's flares fall off as
// 1 / distance, so arms add up from spots (never averaged, which left a crossing's arms a few percent of
// its light); 10 makes a crossing of 2-pixel lines at 720 about white 0.02 out. Tapers to 0 at the tip.
// Matches `star.rs`.
fn star_arm(r: f32, x: f32) -> f32 { return 10.0 / (r + 0.01) * (1.0 - x) * (1.0 - x); }
fn fx(uv: vec2f) -> vec3f {
    let c = src(uv);
    let kick = exp(-fract(u.beat) * 5.0);
    let reach = mix(0.02, 0.45, u.p.z) * (1.0 + u.q[0].y * kick);
    // 2 + floor(p * 2 + 0.5): 4, 6 or 8 points, as 2, 3 or 4 lines through each bright spot
    let lines = 2.0 + floor(u.p.w * 2.0 + 0.5);
    // Pictures and patch nodes only: the main render draws Star flare as `star.rs`'s chain of passes,
    // continuous where these taps skip most of a small spot. The taps slide along the arm by a per-pixel
    // hash, fixed in time as Bloom's turn is, so a long arm shows as fine grain, not stepped copies.
    var h = fract(vec3f(uv.xyx * 4096.0) * 0.1031);
    h = h + dot(h, h.yzx + 33.33);
    let jitter = fract((h.x + h.y) * h.z);
    var glow = vec3f(0.0);
    for (var l = 0; l < 4; l++) {
        if f32(l) >= lines { break; }
        // Angle turns the star through one gap between its arms
        let a = (u.q[0].x + f32(l)) * 3.14159265 / lines;
        let along = vec2f(cos(a), sin(a)) * reach / vec2f(u.aspect, 1.0);
        for (var i = 0; i < 16; i++) {
            let x = (f32(i) + jitter) / 16.0;
            // taps crowd towards the spot (x²), where the arm is brightest; each adds the light of the
            // stretch of arm it stands for (2x · reach / 16 frame heights) times star_arm
            let r = x * x * reach;
            let off = along * x * x;
            glow += (star_spot(uv + off) + star_spot(uv - off)) * star_arm(r, x) * 2.0 * x * reach / 16.0;
        }
    }
    return min(c + glow * u.p.x * 2.0, max(vec3f(1.0), c));
}
