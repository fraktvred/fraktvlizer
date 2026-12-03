fn fx(uv: vec2f) -> vec3f {
    // Angle: 0.5 a level band, either side turned up to a quarter turn
    let ang = (u.q[0].x - 0.5) * 3.1415927;
    let c = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let across = vec2f(-sin(ang), cos(ang));
    // Focus: 0 the top, 1 the bottom
    let dist = abs(dot(c - vec2f(0.0, u.p.x - 0.5), across));
    let band = 0.02 + u.p.y * 0.4;
    let reach = u.p.z * 0.035 * smoothstep(band, band + 0.3, dist);
    // a Vogel disc turned per pixel by a hash of uv (fixed in time), as Bloom's one pass: a shared disc
    // draws stepped copies of thin lines, a turning one fine grain
    var h = fract(vec3f(uv.xyx * 4096.0) * 0.1031);
    h = h + dot(h, h.yzx + 33.33);
    let turn = fract((h.x + h.y) * h.z) * 6.28318;
    var sum = vec3f(0.0);
    var total = 0.0;
    for (var i = 0; i < 32; i++) {
        let r = sqrt((f32(i) + 0.5) / 32.0) * reach;
        let a = f32(i) * 2.39996 + turn;
        let s = src(uv + vec2f(cos(a), sin(a)) * r / vec2f(u.aspect, 1.0));
        // Bokeh: bright taps count for more, so a bright spot opens into a disc
        let l = clamp(dot(s, vec3f(0.2126, 0.7152, 0.0722)), 0.0, 1.0);
        let w = 1.0 + u.p.w * 14.0 * l * l * l * l;
        sum = sum + s * w;
        total = total + w;
    }
    return sum / total;
}
