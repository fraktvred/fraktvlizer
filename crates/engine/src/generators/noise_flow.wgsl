
fn hash(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.5453); }
fn vnoise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2f(1.0, 0.0)), s.x), mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), s.x), s.y);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    var p = uv * vec2f(u.aspect, 1.0) * (1.0 + u.p.x * 6.0) + vec2f(t * 0.3, 0.0);
    let falloff = 0.3 + u.p.y * 0.4; // how much each finer octave adds
    var a = 0.5;
    var v = 0.0;
    var total = 0.0;
    for (var i = 0; i < 5; i++) {
        v += a * vnoise(p);
        total += a;
        p = p * 2.0 + vec2f(t * 0.1);
        a *= falloff;
    }
    v = v / total * 0.97; // the same brightness at any detail
    return vec3f(v * v * 1.6, v * 0.9, v) * (1.0 + 0.8 * u.p.z * exp(-fract(u.beat) * 5.0));
}
