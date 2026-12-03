
fn nm_hash(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453); }
fn nm_noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    let a = mix(nm_hash(i), nm_hash(i + vec2f(1.0, 0.0)), s.x);
    let b = mix(nm_hash(i + vec2f(0.0, 1.0)), nm_hash(i + vec2f(1.0, 1.0)), s.x);
    return mix(a, b, s.y);
}
// Detail's octaves, the last one faded in by the fraction so moving Detail never jumps; 0..1
fn nm_field(p: vec2f, octaves: f32) -> f32 {
    var sum = 0.0;
    var weight = 0.5;
    var total = 0.0;
    var q = p;
    for (var i = 0; i < 6; i++) {
        let w = weight * clamp(octaves - f32(i), 0.0, 1.0);
        sum += nm_noise(q) * w;
        total += w;
        weight *= 0.5;
        q = q * 2.03 + vec2f(1.7, 9.2);
    }
    return sum / max(total, 0.0001);
}
fn fx(uv: vec2f) -> vec3f {
    let octaves = 1.0 + u.p.z * 5.0;
    let p = vec2f(uv.x * u.aspect, uv.y) * mix(1.5, 12.0, u.p.y);
    // chaos: the field warps itself at fixed rates and half of it jumps somewhere new on every beat
    let jump = floor(u.beat) * vec2f(3.71, 1.93);
    let warp = vec2f(nm_field(p + u.time * 0.21 + jump, octaves), nm_field(p * 1.3 - u.time * 0.17 + 5.2, octaves));
    let field = nm_field(p + warp * 2.5 + u.time * 0.1, octaves);
    // fine speckle, squared so most of it is dim and a few grains sparkle
    let grain = nm_field(p * 14.0 + warp * 1.5 - u.time * 0.6, octaves);
    let fresh = src(uv + (warp - 0.5) * 0.06) * (0.3 + 2.2 * grain * grain);
    // where the field is dense, the last frame drags down in thin columns, each its own speed, new each beat
    let column = floor(uv.x * u.aspect * 240.0);
    let speed = nm_hash(vec2f(column, floor(u.beat)));
    let dense = smoothstep(0.35, 0.6, field) * u.p.w;
    let back = uv - vec2f(0.0, 0.003 + 0.02 * speed * speed);
    // each column a little lighter or darker every frame it drags, so the streaks show as lines
    let tone = 0.99 + 0.02 * nm_hash(vec2f(column, 7.0));
    let last = vec3f(prev(back + vec2f(0.0015, 0.0)).r, prev(back).g, prev(back - vec2f(0.0015, 0.0)).b) * tone;
    // towards the new picture, at least a 255th a frame so a dragged streak never sticks in 8 bits
    let d = fresh - last;
    let hold = dense * 0.97;
    var moshed = last + sign(d) * max(abs(d) * (1.0 - hold), min(abs(d), vec3f(1.0 / 255.0)));
    // Colour 0 grey, 1 the picture's own colours
    moshed = mix(vec3f(dot(moshed, vec3f(0.299, 0.587, 0.114))), moshed, u.q[0].x);
    // the grain may lift it: clip at white unless the picture was already brighter
    let input = src(uv);
    moshed = min(moshed, vec3f(max(1.0, max(input.r, max(input.g, input.b)))));
    return mix(input, moshed, u.p.x);
}
