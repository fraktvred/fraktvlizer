fn fx(uv: vec2f) -> vec3f {
    let c = src(uv);
    let lum = vec3f(0.2126, 0.7152, 0.0722);
    if dot(c, lum) < u.p.x { return c; }
    // Direction: down, up, left, right; the streak comes from the opposite side
    let k = u32(u.p.z * 3.99);
    var up = vec2f(0.0, -1.0);
    if k == 1u { up = vec2f(0.0, 1.0); }
    if k == 2u { up = vec2f(1.0, 0.0); }
    if k == 3u { up = vec2f(-1.0, 0.0); }
    let kick = u.p.w * exp(-fract(u.beat) * 4.0);
    // each line across the streaks its own length, so they stripe the way sorted runs do
    let line = floor(dot(uv * vec2f(u.aspect, 1.0), abs(up.yx)) * 540.0);
    let ragged = 0.3 + 0.7 * fract(sin(line * 127.1) * 43758.5453);
    let stride = up * vec2f(1.0 / u.aspect, 1.0) * min(u.p.y + kick, 1.0) * ragged * 0.4 / 48.0;
    var best = c;
    var most = dot(c, lum);
    for (var i = 1; i <= 48; i++) {
        let s = src(uv + stride * f32(i));
        let l = dot(s, lum);
        if l < u.p.x { break; }
        if l > most { most = l; best = s; }
    }
    return best;
}
