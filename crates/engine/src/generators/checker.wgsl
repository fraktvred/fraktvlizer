fn gen(uv: vec2f, t: f32) -> vec3f {
    // 1 + floor(p * 31) squares across and down
    let cell = floor(uv * vec2f(1.0 + floor(u.p.x * 31.0), 1.0 + floor(u.p.y * 31.0)));
    // floor(p * 3.99): never, or a swap every 8 / exp2(k) beats
    let k = floor(u.p.z * 3.99);
    let flips = select(0.0, floor(u.beat / (8.0 / exp2(k))), k > 0.5);
    let white = abs((cell.x + cell.y) % 2.0 - flips % 2.0);
    return white * mix(vec3f(1.0), vivid(fract(cell.x * 0.137 + cell.y * 0.291)), u.p.w);
}
