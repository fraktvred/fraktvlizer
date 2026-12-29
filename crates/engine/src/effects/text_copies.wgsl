// The letters' outlines in their own colour: the spread of eight reads round the pixel, 0.0022 of the height out
fn text_copies_edge(uv: vec2f) -> vec3f {
    var hi = vec3f(0.0);
    var lo = vec3f(1.0);
    // turned on by an eighth each read (cos and sin of 2 pi / 8), no trig a read
    var d = vec2f(1.0, 0.0);
    for (var i = 0; i < 8; i++) {
        let s = src(uv + d * 0.0022 / vec2f(u.aspect, 1.0));
        hi = max(hi, s);
        lo = min(lo, s);
        d = vec2f(d.x - d.y, d.x + d.y) * 0.7071068;
    }
    return hi - lo;
}
// A full rainbow (or the own colours round a loop) turning once every in_bars(4) beats
fn text_copies_rainbow(k: f32) -> vec3f {
    return clamp((wheel(k - fract(u.beat / in_bars(4.0))) - 0.5) * 1.5 + 0.5, vec3f(0.0), vec3f(1.0));
}
// Down the picture, a bounce over two beats; copies `late` behind it
fn text_copies_bounce(late: f32) -> vec2f { return vec2f(0.0, u.q[1].x * 0.13 * cos(u.beat * 3.1415927 - late)); }
fn fx(uv: vec2f) -> vec3f {
    // 1 + floor(p * 13)
    let n = 1 + i32(floor(u.p.x * 13.0));
    let outline = u.p.w >= 0.5;
    let mirror = u.q[0].y >= 0.5;
    let rainbow = u.q[0].w;
    let a = u.p.z * 6.2831853;
    // the copies breathe a little, over eight bars
    let reach = u.p.y * u.p.y * 0.25 * (1.0 + 0.06 * sin(fract(u.beat / in_bars(32.0)) * 6.2831853));
    let dir = vec2f(cos(a) / u.aspect, sin(a)) * reach;
    // Colour 0 is the words' own colour, fading to the picked one over the first twentieth
    let tint = smoothstep(0.0, 0.05, u.q[0].z);
    let ink = vivid(u.q[0].z);
    var c = vec3f(0.0);
    for (var i = n; i >= 1; i--) {
        let k = f32(i);
        let shown = pow(1.0 - (k - 0.5) / f32(n + 1), u.q[0].x * 3.0);
        let paint = mix(ink, text_copies_rainbow(k / f32(n) * 0.5), rainbow);
        for (var side = 0; side < 2; side++) {
            if (side == 1 && !mirror) { break; }
            let at = uv - text_copies_bounce(k * 0.2) - dir * k * select(1.0, -1.0, side == 1);
            var s = vec3f(0.0);
            if (outline) { s = text_copies_edge(at); } else { s = src(at); }
            let lit = max(s.r, max(s.g, s.b));
            s = mix(s, paint * lit, max(tint, rainbow)) * shown;
            // outlines lie over the ones behind; filled copies add their light, as a trail does
            if (outline) { c = c * (1.0 - lit * shown) + s; } else { c += s * 0.6 * (1.0 - c); }
        }
    }
    let s = src(uv - text_copies_bounce(0.0));
    let words = max(s.r, max(s.g, s.b));
    return c * (1.0 - words) + mix(s, text_copies_rainbow(0.0) * words, min(rainbow * 2.0, 1.0));
}
