fn fx(uv: vec2f) -> vec3f {
    // each pixel from another moment, chosen by a map
    let luma = dot(src(uv), vec3f(0.2126, 0.7152, 0.0722));
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0) * mix(2.0, 20.0, u.p.z);
    // Map: bright parts later, dark parts later, soft blobs, rings from the centre
    let k = u32(u.p.y * 3.99);
    var age = luma;
    if k == 1u { age = 1.0 - luma; }
    if k == 2u { age = 0.5 + 0.25 * (sin(q.x + sin(q.y * 1.3)) + sin(q.y * 0.8 - q.x * 0.6 + 1.0)); }
    if k == 3u { age = fract(length(q) * 0.25); }
    return past(uv, age * u.p.x);
}
