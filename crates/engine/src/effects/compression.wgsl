fn fx(uv: vec2f) -> vec3f {
    let kick = u.p.z * exp(-fract(u.beat) * 4.0);
    let a = clamp(u.p.x + kick, 0.0, 1.0);
    // exp2(3 + u32(p * 2.99)): 8, 16 or 32 pixel blocks of a 1080-line picture
    let rows = 1080.0 / exp2(3.0 + f32(u32(u.p.y * 2.99)));
    let grid = vec2f(rows * u.aspect, rows);
    let cell = floor(uv * grid);
    let f = fract(uv * grid);
    let s00 = src((cell + vec2f(0.25, 0.25)) / grid);
    let s10 = src((cell + vec2f(0.75, 0.25)) / grid);
    let s01 = src((cell + vec2f(0.25, 0.75)) / grid);
    let s11 = src((cell + vec2f(0.75, 0.75)) / grid);
    let mean = (s00 + s10 + s01 + s11) * 0.25;
    // the harder it squeezes, the flatter each block, so even smooth gradients step at block edges
    let ramp = mix(mix(mix(s00, s10, f.x), mix(s01, s11, f.x), f.y), mean, a * 0.8);
    let c = src(uv);
    let lum = vec3f(0.299, 0.587, 0.114);
    let detail = dot(c, lum) - dot(ramp, lum);
    let levels = mix(48.0, 3.0, a);
    let kept = floor(detail * levels + 0.5) / levels;
    let ring = abs(detail - kept) * a * 2.0 * cos(f.x * 12.566) * cos(f.y * 12.566);
    let y = dot(ramp, lum) + kept + ring;
    // one colour per block: chroma from the block's mean
    let m = mix(c, mean, a);
    let my = dot(m, lum);
    let cb = (m.b - my) * 0.564;
    let cr = (m.r - my) * 0.713;
    let coded = vec3f(y + 1.403 * cr, y - 0.344 * cb - 0.714 * cr, y + 1.773 * cb);
    let top = max(max(c.r, c.g), max(c.b, 1.0));
    return mix(c, clamp(coded, vec3f(0.0), vec3f(top)), min(a * 4.0, 1.0));
}
