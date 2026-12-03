fn fx(uv: vec2f) -> vec3f {
    // a curve on the brightest channel, the colour scaled along: 1 - (1 - m)^k keeps 0 and 1 and lifts
    // between, so nothing clips and hues stay; past white (a boost) is left alone. The toe eases the lift
    // in over the darkest fifth: the bare curve is steepest at black and turned faint trails, glows and
    // video noise into a grey haze on a projector (at most 5 % to 8 % now, was 23 %).
    let c = max(src(uv), vec3f(0.0));
    let m = max(c.r, max(c.g, c.b));
    let curve = 1.0 - pow(1.0 - min(m, 1.0), 1.0 + u.p.x * 4.0);
    let lifted = mix(m, curve, smoothstep(0.0, 0.2, m));
    return c * select(lifted / max(m, 1e-5), 1.0, m >= 1.0);
}
