fn luma_at(uv: vec2f) -> f32 { return dot(src(uv), vec3f(0.2126, 0.7152, 0.0722)); }
fn fx(uv: vec2f) -> vec3f {
    // Sobel: how fast the brightness changes across a few pixels, each way
    let e = vec2f(1.0 / u.aspect, 1.0) * mix(0.0015, 0.008, u.p.x);
    let tl = luma_at(uv - e);
    let t = luma_at(uv - vec2f(0.0, e.y));
    let tr = luma_at(uv + vec2f(e.x, -e.y));
    let l = luma_at(uv - vec2f(e.x, 0.0));
    let r = luma_at(uv + vec2f(e.x, 0.0));
    let bl = luma_at(uv + vec2f(-e.x, e.y));
    let b = luma_at(uv + vec2f(0.0, e.y));
    let br = luma_at(uv + e);
    let g = vec2f((tr + 2.0 * r + br) - (tl + 2.0 * l + bl), (bl + 2.0 * b + br) - (tl + 2.0 * t + tr));
    // a floor under the gradient, so camera noise and fine texture stay dark
    let edge = clamp((length(g) - 0.1) * mix(1.0, 10.0, u.p.y), 0.0, 1.0);
    let c = src(uv);
    // the picture's colour at full brightness, so dark edges still glow
    let tint = mix(vec3f(1.0), c / max(max(c.r, max(c.g, c.b)), 0.05), u.p.z);
    return max(c * u.p.w, tint * edge);
}
