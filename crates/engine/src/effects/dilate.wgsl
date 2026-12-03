fn fx(uv: vec2f) -> vec3f {
    // the lightest (or darkest) of 64 taps spread evenly over a disc Amount wide
    let reach = u.p.x * 0.02;
    var most = src(uv);
    var least = most;
    for (var i = 1; i < 64; i++) {
        let a = f32(i) * 2.3999632;
        let at = uv + vec2f(cos(a), sin(a)) * sqrt(f32(i) / 63.0) * reach / vec2f(u.aspect, 1.0);
        let c = src(at);
        most = max(most, c);
        least = min(least, c);
    }
    // select(grown, thinned, p >= 0.5)
    return select(most, least, u.p.y >= 0.5);
}
