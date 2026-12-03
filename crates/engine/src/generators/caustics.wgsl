fn caustics_hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn caustics_noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let top = mix(caustics_hash(i), caustics_hash(i + vec2f(1.0, 0.0)), w.x);
    return mix(top, mix(caustics_hash(i + vec2f(0.0, 1.0)), caustics_hash(i + 1.0), w.x), w.y);
}
fn caustics_fbm(p: vec2f) -> f32 {
    var s = 0.0;
    var a = 0.5;
    var q = p;
    for (var i = 0; i < 4; i++) {
        s += a * caustics_noise(q);
        q = q * 2.03 + 7.1;
        a *= 0.5;
    }
    return s;
}
// How far `p` lies from the edge between its two nearest wandering points: 0 on the edge. The edges of these
// cells are the bright net light makes through water.
fn caustics_edge(p: vec2f, t: f32) -> f32 {
    let id = floor(p);
    let f = fract(p);
    var d1 = 8.0;
    var d2 = 8.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let o = vec2f(f32(x), f32(y));
            let h = vec2f(caustics_hash(id + o), caustics_hash(id + o + 19.19));
            let q = o + 0.5 + 0.4 * sin(t + 6.2831853 * h) - f;
            let d = dot(q, q);
            if d < d1 {
                d2 = d1;
                d1 = d;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    return sqrt(d2) - sqrt(d1);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    // Two nets of moving cells, one finer and faster, their edges lit: the light water throws on a pool's floor
    var p = (uv - 0.5) * vec2f(u.aspect, 1.0) * (3.0 + u.p.x * 9.0);
    // a slow warp, so the net bends as light through moving water does
    p += 0.35 * vec2f(caustics_fbm(p * 0.5 + t * 0.1), caustics_fbm(p * 0.5 - t * 0.1 + 5.0));
    let sharp = 6.0 + u.p.y * 24.0;
    var v = exp(-caustics_edge(p, t * 0.8) * sharp) + 0.6 * exp(-caustics_edge(p * 1.7 + 3.3, t * 1.1) * sharp * 1.3);
    // Pulse: the net flares on the beat
    v *= 0.8 * (1.0 + u.p.z * 1.2 * exp(-fract(u.beat) * 7.0));
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let colour = smoothstep(0.0, 0.1, u.p.w);
    return min(v * mix(vec3f(1.0), vivid(v * 0.3 + u.p.w), colour), vec3f(1.0));
}
