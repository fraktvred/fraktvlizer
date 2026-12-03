fn god_rays_lit(uv: vec2f) -> vec3f {
    let c = src(uv);
    return c * smoothstep(u.p.y, u.p.y + 0.2, dot(c, vec3f(0.2126, 0.7152, 0.0722)));
}
fn fx(uv: vec2f) -> vec3f {
    let c = src(uv);
    // the rays run away from (X, Y)
    let away = uv - vec2f(u.p.w, u.q[0].x);
    // Kick: the rays reach further on the beat, then settle
    let kick = u.q[0].y * exp(-fract(u.beat) * 4.0);
    let reach = (0.15 + u.p.z * 0.85) * (1.0 + kick * 0.9);
    // each pixel starts its walk a hashed fraction of a step in (fixed in time, so it never crawls): banding
    // becomes fine grain
    var h = fract(vec3f(uv.xyx * 4096.0) * 0.1031);
    h = h + dot(h, h.yzx + 33.33);
    let jitter = fract((h.x + h.y) * h.z);
    var light = vec3f(0.0);
    var w = 1.0;
    var total = 0.0;
    for (var i = 0; i < 48; i++) {
        light = light + god_rays_lit(uv - away * ((f32(i) + jitter) / 48.0) * reach) * w;
        total = total + w;
        w = w * 0.965;
    }
    return min(c + light / total * u.p.x * 3.2, max(vec3f(1.0), c));
}
