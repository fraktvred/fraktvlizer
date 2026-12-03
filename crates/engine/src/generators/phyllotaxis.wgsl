fn gen(uv: vec2f, t: f32) -> vec3f {
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let kick = exp(-fract(u.beat) * 5.0);
    let spacing = mix(0.012, 0.03, u.p.x) * (1.0 + 0.36 * u.q[0].x * kick);
    // 0.5 is the golden angle exactly, where the spiral arms vanish; a hair either side opens them
    let angle = 2.3999632 * (1.0 + (u.p.y - 0.5) * 0.02 + u.p.z * 0.006 * sin(t * 0.15));
    let size = 0.002 + 0.006 * u.p.w;
    // the seeds reach past the frame's corners
    let last = pow(0.5 * length(vec2f(u.aspect, 1.0)) / spacing + 2.0, 2.0);
    let r = length(q) / spacing;
    let middle = floor(r * r);
    // Seed k sits at radius spacing · √k, so only seeds with k near (r / spacing)² can cover this pixel:
    // a dot of radius s spans about 2 · r · s / spacing of them there. A window, not every seed.
    let widest = ceil(2.0 * r * size * 2.8 / spacing) + 4.0;
    // dots grow outwards (2.8 times at the rim): the window is as wide as the largest dot in it, soft edge included
    let dot_reach = (size * (1.0 + 1.8 * min((middle + widest) / last, 1.0)) + 0.0015) / spacing;
    let reach = min(widest, ceil(2.0 * r * dot_reach + dot_reach * dot_reach) + 1.0);
    var c = vec3f(0.0);
    for (var i = 0; i < 768; i++) {
        let k = middle - reach + f32(i);
        if k > middle + reach || k > last { break; }
        if k < 0.0 { continue; }
        let a = k * angle + t * 0.1;
        let d = length(q - spacing * sqrt(k) * vec2f(cos(a), sin(a)));
        let dot_size = size * (1.0 + 1.8 * min(k / last, 1.0));
        let lit = 1.0 - smoothstep(dot_size, dot_size + 0.0015, d);
        // most seeds in the window miss the pixel: no colour worked out for those
        if lit <= 0.0 { continue; }
        c = max(c, lit * mix(vec3f(1.0), vivid(sqrt(k) * 0.02 + t * 0.02), u.q[0].y));
    }
    return c;
}
