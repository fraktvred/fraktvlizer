// How far Blur reaches, in heights: the main render's chain (`blur.rs`) and this one pass both read it.
fn blur_reach() -> f32 { return 0.06 * u.p.x * u.p.x; }

// Pictures and patch nodes only: the main render draws Blur as `blur.rs`'s chain of passes, which stays
// smooth at any reach. Here one pass, no mipmaps: a Vogel disc of taps weighted as a bell, turned per pixel
// (a hash of uv, fixed in time so it never crawls; uv only, as a patch node has no texture to ask its size)
// so a wide reach shows as fine grain instead of stepped copies. The disc is 3.5 × the reach, which puts its
// softness near the chain's (`the_chain_and_the_one_pass_blur_alike`).
// shortcut: a patch's Blur on the output at a high Amount grains over line art; a pass of its own, as the
// chain's, if that shows.
fn fx(uv: vec2f) -> vec3f {
    let reach = blur_reach() * 3.5;
    if reach <= 0.0 {
        return src(uv);
    }
    var h = fract(vec3f(uv.xyx * 4096.0) * 0.1031);
    h = h + dot(h, h.yzx + 33.33);
    let turn = fract((h.x + h.y) * h.z) * 6.28318;
    var sum = vec3f(0.0);
    var weights = 0.0;
    for (var i = 0; i < 48; i++) {
        let r = sqrt((f32(i) + 0.5) / 48.0);
        let a = f32(i) * 2.39996 + turn;
        let w = exp(-3.0 * r * r);
        sum += src(uv + vec2f(cos(a) / u.aspect, sin(a)) * r * reach) * w;
        weights += w;
    }
    return sum / weights;
}
