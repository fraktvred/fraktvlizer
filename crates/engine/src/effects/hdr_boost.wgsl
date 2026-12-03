
// the composition holds sRGB-encoded values; light is boosted in linear terms, then encoded
// again, extended past 1 with the same curve
fn hdr_decode(c: vec3f) -> vec3f { return select(c / 12.92, pow((c + 0.055) / 1.055, vec3f(2.4)), c > vec3f(0.04045)); }
fn hdr_encode(l: vec3f) -> vec3f { return select(l * 12.92, 1.055 * pow(l, vec3f(1.0 / 2.4)) - 0.055, l > vec3f(0.0031308)); }
fn fx(uv: vec2f) -> vec3f {
    let c = max(src(uv), vec3f(0.0));
    // the brightest channel, not luma: a full blue or magenta is as lit as white (luma 0.07 / 0.28 left
    // the vivid palette's colours below any useful Threshold)
    let lit = max(c.r, max(c.g, c.b));
    let gain = mix(1.0, 1.0 + u.p.x * 15.0, smoothstep(u.p.y - 0.05, u.p.y + 0.05, lit));
    return hdr_encode(hdr_decode(c) * gain);
}
