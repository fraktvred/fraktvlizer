fn hue_sat(c: vec3f) -> vec2f {
    let top = max(c.r, max(c.g, c.b));
    let d = top - min(c.r, min(c.g, c.b));
    var h = 0.0;
    if d > 1e-5 {
        if top == c.r {
            h = (c.g - c.b) / d;
        } else if top == c.g {
            h = 2.0 + (c.b - c.r) / d;
        } else {
            h = 4.0 + (c.r - c.g) / d;
        }
    }
    return vec2f(fract(h / 6.0), select(0.0, d / top, top > 0.0));
}
// how far a colour is from the key: 0 on it, 1 far; greys and dark pixels are never the key
fn key_away(c: vec3f) -> f32 {
    let q = hue_sat(c);
    let hue = abs(fract(q.x - u.p.x + 0.5) - 0.5) * 2.0;
    let grey = 1.0 - smoothstep(0.15, 0.35, q.y * smoothstep(0.05, 0.25, max(c.r, max(c.g, c.b))));
    return max(hue, grey);
}
fn key(uv: vec2f) -> f32 {
    let range = u.p.y * 0.5;
    return smoothstep(range, range + 0.02 + u.p.z * 0.3, key_away(src(uv)));
}
fn fx(uv: vec2f) -> vec3f {
    // Spill: what is left near the key colour goes grey, so a green rim does not glow over what is below
    let c = src(uv);
    let near = 1.0 - smoothstep(0.0, u.p.y * 0.5 + 0.3, key_away(c));
    return mix(c, vec3f(dot(c, vec3f(0.2126, 0.7152, 0.0722))), u.p.w * near);
}
