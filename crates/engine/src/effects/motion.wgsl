fn text_motion_rnd(x: f32) -> f32 { return fract(sin(x * 91.345 + 4.7) * 47453.5453); }
fn fx(uv: vec2f) -> vec3f {
    // Speed: floor(p * 3.99): a round every in_bars(16 / exp2(k)) beats
    let t = fract(u.beat / in_bars(16.0 / exp2(floor(u.p.z * 3.99)))) * 6.2831853;
    let hit = exp(-fract(u.beat) * 4.0);
    var q = (uv - 0.5) / (1.0 + 0.28 * u.q[0].z * hit) + 0.5;
    q.y += u.p.x * 0.14 * sin(q.x * mix(2.0, 26.0, u.p.y) - t);
    // 1 + floor(p * 23) bands to a quarter of the height, one cut through the middle at 2; 1 is uncut
    let n = 1.0 + floor(u.p.w * 23.0);
    let place = ((q.y - 0.5) / 0.24 + 0.5) * n;
    // up to 4 bands glide apart and back; from 5 on they are torn, unevenly, to new places every half beat
    let torn = n > 4.5;
    let step = fract(floor(u.beat * 2.0) / 128.0) * 128.0;
    let band = floor(place + select(0.0, 0.8 * sin(q.y * 23.0 + step * 2.0), torn));
    let jump = (text_motion_rnd(band * 3.1 + step * 7.7) - 0.5) * (0.12 + 0.88 * exp(-fract(u.beat) * 3.5));
    let glide = (fract(band * 0.5) * 4.0 - 1.0) * (0.35 + 0.35 * sin(t)) * 0.35;
    q.x += u.q[0].x * 0.22 * select(glide, jump, torn) * select(0.0, 1.0, n > 1.5);
    // colours part on the beat, each torn band by its own amount
    let apart = u.q[0].y * 0.022 * (0.3 + 0.7 * hit) * select(1.0, 0.4 + 1.2 * text_motion_rnd(band + step), torn);
    let how = u.q[1].y;
    let r = cut(q - vec2f(apart, 0.0), how);
    let g = cut(q, how);
    let b = cut(q + vec2f(apart, 0.0), how);
    let w = vec3f(r.r, g.g, b.b);
    // words hide the ground by their brightest channel, a logo by each channel's own cover
    let hidden = select(vec3f(r.a, g.a, b.a), vec3f(max(w.r, max(w.g, w.b))), how * 3.99 < 1.0);
    let colour = vivid(u.q[1].x);
    let dark = colour * u.q[0].w * mix(0.35, 0.2, uv.y);
    let back = select(dark, mix(vec3f(0.96), colour, u.q[0].w * mix(0.25, 0.4, uv.y)), matte_light(how));
    return back * (1.0 - hidden) + w;
}
