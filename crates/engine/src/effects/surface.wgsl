fn text_surface_rnd(x: f32) -> f32 { return fract(sin(fract(x / 256.0) * 256.0 * 91.345 + 4.7) * 47453.5453); }
fn fx(uv: vec2f) -> vec3f {
    let how = u.q[1].x;
    let s = cut(uv, how);
    let words = s.a;
    // Span: how much of the height, round the middle, the colours run over
    let h = clamp((uv.y - 0.5) / (0.05 + u.q[0].w * 0.95) + 0.5, 0.0, 1.0);
    // own colours: the first in place of Colour, the last of Second
    var first = vivid(u.p.x);
    var second = vivid(u.p.y);
    if (owns()) {
        first = own_ramp(0.0);
        second = own_ramp(1.0);
    }
    let detail = matte_detail(s);
    var c = mix(s.rgb / max(words, 0.001), mix(first, second, h) * detail, u.p.z);
    // light over the top half, a hard horizon, the second colour rising under it
    let sky = mix(first * 0.55, vec3f(1.0), smoothstep(0.0, 0.52, h));
    let floor_ = mix(second * 0.2, mix(second, vec3f(1.0), 0.5), smoothstep(0.52, 1.0, h));
    c = mix(c, select(floor_, sky, h < 0.52) * detail, u.q[0].y);
    // a slanted light crossing the frame every in_bars(32 / exp2(k)) beats, k = floor(p * 3.99); the letters it
    // has left rest a little darker, so it shows on white ones
    let across = uv.x + (0.5 - uv.y) * 0.35;
    let d = (across - (fract(u.beat / in_bars(32.0 / exp2(floor(u.q[0].x * 3.99)))) * 2.4 - 0.7)) / 0.12;
    let light = exp(-d * d) * u.p.w;
    // (a logo's less: its colours are a brand's)
    c = mix(c * (1.0 - select(0.08, 0.24, how * 3.99 < 1.0) * u.p.w), vec3f(1.0), light);
    // eight chances a beat to dip
    let on = 1.0 - u.q[0].z * 0.75 * step(0.72, text_surface_rnd(floor(u.beat * 8.0)));
    return select(vec3f(0.03 * light), vec3f(0.95), matte_light(how)) * (1.0 - words) + c * words * on;
}
