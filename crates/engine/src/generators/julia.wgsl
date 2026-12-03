fn gen(uv: vec2f, t: f32) -> vec3f {
    let kick = u.p.w * exp(-fract(u.beat) * 5.0);
    let zoom = mix(1.4, 0.2, u.p.y) * (1.0 - 0.08 * kick);
    let a = t * 0.04;
    let sp = (uv - 0.5) * vec2f(u.aspect, 1.0) * 2.4 * zoom;
    var z = vec2f(sp.x * cos(a) - sp.y * sin(a), sp.x * sin(a) + sp.y * cos(a));
    // c just inside the main cardioid's rim, e/2 - e^2/4, drifting a little along it
    let th = u.p.x * 6.2831853 + 0.2 * sin(t * 0.11) + 0.03 * u.audio.x;
    let e = vec2f(cos(th), sin(th));
    let c = (e * 0.5 - vec2f(e.x * e.x - e.y * e.y, 2.0 * e.x * e.y) * 0.25) * 0.985;
    var dz = vec2f(1.0, 0.0);
    var n = 0.0;
    var m = 0.0;
    for (var i = 0; i < 160; i++) {
        dz = 2.0 * vec2f(z.x * dz.x - z.y * dz.y, z.x * dz.y + z.y * dz.x);
        z = vec2f(z.x * z.x - z.y * z.y, 2.0 * z.x * z.y) + c;
        m = dot(z, z);
        if m > 1024.0 { break; }
        n += 1.0;
    }
    // a point escaping this late has a derivative past f32's range: count it as inside
    if m <= 1024.0 || n > 110.0 { return vec3f(0.0); }
    // distance to the set, in screen heights: the outline is lit within a few pixels of it
    let dist = 0.5 * sqrt(m / max(dot(dz, dz), 1e-30)) * log(m) / (2.4 * zoom);
    let line = pow(clamp(0.0035 / max(dist, 1e-7), 0.0, 1.0), 1.3);
    let s = n - log2(log2(m));
    let hue = vivid(s * 0.03 + t * 0.02);
    return mix(vec3f(1.0), hue, u.p.z) * line * (1.0 + 0.6 * kick);
}
