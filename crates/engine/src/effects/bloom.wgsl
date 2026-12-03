fn fx(uv: vec2f) -> vec3f {
    let c = src(uv);
    let reach = mix(0.01, 0.15, u.p.z) / vec2f(u.aspect, 1.0);
    // Pictures and patch nodes only: the main render draws Bloom as `bloom.rs`'s chain of passes, smooth
    // and cheaper. Here one pass, no mipmaps: a Vogel disc of taps evenly covers the halo, weighted to fade outwards.
    // The disc turns per pixel (a hash of uv, fixed in time so it never crawls; uv only, as a patch node
    // has no `tex`): a disc shared by every pixel draws a wide halo as stepped copies of the picture, a
    // turning one as fine grain
    var h = fract(vec3f(uv.xyx * 4096.0) * 0.1031);
    h = h + dot(h, h.yzx + 33.33);
    let turn = fract((h.x + h.y) * h.z) * 6.28318;
    var glow = vec3f(0.0);
    var total = 0.0;
    for (var i = 0; i < 64; i++) {
        let r = sqrt((f32(i) + 0.5) / 64.0);
        let a = f32(i) * 2.39996 + turn;
        let w = exp(-3.0 * r * r);
        glow = glow + max(src(uv + vec2f(cos(a), sin(a)) * r * reach) - u.p.y, vec3f(0.0)) * w;
        total = total + w;
    }
    glow = glow / total / max(1.0 - u.p.y, 0.05);
    return min(c + glow * u.p.x * 3.0, max(vec3f(1.0), c));
}
