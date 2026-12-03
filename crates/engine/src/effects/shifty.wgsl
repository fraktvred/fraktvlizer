
// Where band `band` sits at step `step`: two of three bands slide, -1 to 1
fn shifty_at(band: f32, step: f32) -> f32 {
    let s = fract(step / 256.0) * 256.0;
    let h = fract(sin(dot(vec2f(band, s), vec2f(12.9898, 78.233))) * 43758.5453);
    let moves = fract(sin(dot(vec2f(band, s), vec2f(39.346, 11.135))) * 43758.5453) < 0.67;
    return select(0.0, h * 2.0 - 1.0, moves);
}
fn fx(uv: vec2f) -> vec3f {
    // 2 + floor(p * 30) bands
    let n = 2.0 + floor(u.p.y * 30.0);
    // floor(p * 3.99): a new place every 4 / exp2(k) beats
    let every = 4.0 / exp2(floor(u.p.z * 3.99));
    // select(across, upright, p >= 0.5)
    let upright = u.p.w >= 0.5;
    let band = floor(select(uv.y, uv.x, upright) * n);
    let step = floor(u.beat / every);
    let glide = smoothstep(0.0, 1.0, fract(u.beat / every));
    let shift = mix(shifty_at(band, step), shifty_at(band, step + 1.0), glide) * u.p.x * 0.5;
    return src(fract(uv + select(vec2f(shift, 0.0), vec2f(0.0, shift), upright)));
}
