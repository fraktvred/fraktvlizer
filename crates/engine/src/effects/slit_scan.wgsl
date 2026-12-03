fn fx(uv: vec2f) -> vec3f {
    // each part of the picture from another moment: now at one side, Length back at the other
    // Direction: left to right, right to left, top down, bottom up, from the centre out
    let k = u32(u.p.y * 4.99);
    var along = uv.x;
    if k == 1u { along = 1.0 - uv.x; }
    if k == 2u { along = uv.y; }
    if k == 3u { along = 1.0 - uv.y; }
    if k == 4u { along = length((uv - 0.5) * vec2f(u.aspect, 1.0)) * 2.0 / length(vec2f(u.aspect, 1.0)); }
    // Bands steps the time in 2 to 32 bands instead of a smooth smear; its first step is smooth
    let n = 1.0 + floor(u.p.z * 31.99);
    along = select(along, floor(along * n) / (n - 1.0), n > 1.5);
    return past(uv, along * u.p.x);
}
