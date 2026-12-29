fn text_backdrop_rnd(x: f32) -> f32 { return fract(sin(fract(x / 256.0) * 256.0 * 91.345 + 4.7) * 47453.5453); }
fn text_backdrop_pool(uv: vec2f, at: vec2f, size: f32) -> f32 {
    let d = (uv - at) * vec2f(u.aspect, 1.0) / size;
    return exp(-dot(d, d));
}
fn fx(uv: vec2f) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    // Speed: floor(p * 3.99): a round every in_bars(32 / exp2(k)) beats
    let t = fract(u.beat / in_bars(32.0 / exp2(floor(u.p.y * 3.99)))) * 6.2831853;
    // Pattern: floor(p * 3.99): glow, lines, burst, dots
    let kind = floor(u.p.x * 3.99);
    let burst = kind == 2.0;
    let hit = exp(-fract(u.beat) * 4.0);
    let pulse = u.q[0].z;
    // the words jump up, lean and shake off each beat
    let beat = floor(u.beat);
    let lean = (text_backdrop_rnd(beat + 7.0) - 0.5) * 0.25 * pulse * hit;
    let turned = vec2f(p.x * cos(lean) - p.y * sin(lean), p.x * sin(lean) + p.y * cos(lean)) / vec2f(u.aspect, 1.0);
    let jolt = (vec2f(text_backdrop_rnd(beat), text_backdrop_rnd(beat + 31.0)) - 0.5) * 0.09 * pulse * hit * cos(fract(u.beat) * 25.0);
    let at = turned / (1.0 + 0.3 * pulse * hit) + 0.5 + jolt;
    // own colours: the first in place of Colour, the last of Second
    var first = vivid(u.p.w);
    var second = vivid(u.q[0].x);
    if (owns()) {
        first = own_ramp(0.0);
        second = own_ramp(1.0);
    }
    let how = u.q[0].w;
    let on_light = matte_light(how);
    // Burst is light on black, whatever Ground says
    let ground = select(select(u.q[0].y, 1.0, on_light), 0.0, burst);
    let k = u.p.z * mix(1.0, 0.45 + 0.55 * hit, pulse);
    var c = mix(first * 0.1, mix(vec3f(0.95), first, 0.1), ground);
    let a = mix(first * 0.6, mix(vec3f(1.0), first, 0.4), ground);
    let b = mix(second * 0.75, mix(vec3f(1.0), second, 0.4), ground);
    if (burst) {
        var streak = 0.0;
        for (var i = 0; i < 48; i++) {
            let f = (f32(i) + 0.5) / 48.0;
            let from_ = 0.5 + (at - 0.5) * (1.0 - f * 0.34 * k);
            streak += cut(from_, how).a * (1.0 - f);
        }
        streak = min(streak / 20.0, 1.0) * k;
        c = select(mix(first, vec3f(1.0), 0.35) * streak, mix(vec3f(0.95), first, streak), on_light);
    } else if (kind == 0.0) {
        c = mix(c, a, k * text_backdrop_pool(uv, vec2f(0.22 + 0.16 * cos(t), 0.95 + 0.12 * sin(t)), 0.75));
        c = mix(c, b, k * 0.8 * text_backdrop_pool(uv, vec2f(0.85 + 0.12 * sin(t), 0.1 + 0.14 * cos(t)), 0.6));
    } else if (kind == 1.0) {
        var lit = 0.0;
        for (var i = 0; i < 16; i++) {
            let f = f32(i) / 15.0;
            let y = 0.04 + 0.92 * f + 0.06 * sin(uv.x * 4.2 + t + f * 5.0) + 0.03 * sin(uv.x * 9.0 - t + f * 9.0);
            lit += 1.0 - smoothstep(0.0015, 0.005, abs(uv.y - y));
        }
        c = mix(c, mix(a, b, uv.x), min(lit, 1.0) * k);
    } else {
        let q = p * 22.0;
        let cell = floor(q) + 0.5;
        let r = 0.28 + 0.24 * sin(cell.x * 0.35 + cell.y * 0.5 + t);
        c = mix(c, mix(a, b, uv.y), k * (1.0 - smoothstep(r - 0.06, r + 0.06, length(q - cell))));
    }
    // a dark ground's soft colours would band on a projector: a fixed grain under a step of 8 bits
    let grain = (fract(sin(dot(floor(uv * vec2f(1920.0, 1080.0)), vec2f(12.9898, 78.233))) * 43758.5453) - 0.5) / 170.0;
    c = max(c + select(grain, 0.0, burst), vec3f(0.0));
    let s = cut(at, how);
    // past the middle of Ground the words turn dark, or they would drown; a logo keeps its colours
    return c * (1.0 - s.a) + select(s.rgb, vec3f(0.06, 0.07, 0.11) * s.a, ground > 0.5 && how * 3.99 < 1.0);
}
