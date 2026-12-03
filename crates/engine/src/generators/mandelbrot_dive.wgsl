fn dive_mul(a: vec2f, b: vec2f) -> vec2f { return vec2f(a.x * b.x - a.y * b.y, a.x * b.y + a.y * b.x); }
// five stops round a loop at 0, 0.2 … 0.8, smoothly blended; x wraps at 1
fn dive_stops(x: f32, a: vec3f, b: vec3f, c: vec3f, d: vec3f, e: vec3f) -> vec3f {
    let f = fract(x) * 5.0;
    let i = floor(f);
    let w = smoothstep(0.0, 1.0, f - i);
    var from_ = a;
    var to = b;
    if i == 1.0 {
        from_ = b;
        to = c;
    } else if i == 2.0 {
        from_ = c;
        to = d;
    } else if i == 3.0 {
        from_ = d;
        to = e;
    } else if i >= 4.0 {
        from_ = e;
        to = a;
    }
    return mix(from_, to, w);
}
// Palette glides: between two palettes their colours cross-fade
fn dive_blend(x: f32, scheme: f32) -> vec3f {
    let one = floor(scheme);
    return mix(dive_palette(x, i32(one)), dive_palette(x, i32(min(one + 1.0, 5.0))), scheme - one);
}
fn dive_palette(x: f32, scheme: i32) -> vec3f {
    if (owns()) { return own_loop(x); }
    // Classic: Ultra Fractal's default gradient, the one most dive videos use
    if scheme == 0 {
        return dive_stops(
            x,
            vec3f(0.0, 0.03, 0.39),
            vec3f(0.13, 0.42, 0.8),
            vec3f(0.93, 1.0, 1.0),
            vec3f(1.0, 0.67, 0.0),
            vec3f(0.0, 0.01, 0.0),
        );
    }
    if scheme == 1 {
        return dive_stops(
            x,
            vec3f(0.02, 0.0, 0.0),
            vec3f(0.55, 0.06, 0.0),
            vec3f(1.0, 0.45, 0.03),
            vec3f(1.0, 0.9, 0.55),
            vec3f(0.6, 0.15, 0.0),
        );
    }
    if scheme == 2 {
        return dive_stops(
            x,
            vec3f(0.0, 0.01, 0.06),
            vec3f(0.04, 0.16, 0.43),
            vec3f(0.3, 0.67, 0.9),
            vec3f(0.9, 0.98, 1.0),
            vec3f(0.12, 0.35, 0.63),
        );
    }
    if scheme == 3 {
        return dive_stops(
            x,
            vec3f(0.08, 0.0, 0.12),
            vec3f(0.47, 0.08, 0.35),
            vec3f(0.94, 0.35, 0.24),
            vec3f(1.0, 0.78, 0.47),
            vec3f(0.35, 0.12, 0.43),
        );
    }
    if scheme == 4 { return 0.5 + 0.5 * cos(6.2831853 * (x + vec3f(0.0, 0.33, 0.67))); }
    return vivid(x * 0.7);
}
// the palette's colour at full brightness, for outlines on black (a dark stop would vanish)
fn dive_bright(c: vec3f) -> vec3f { return c / max(max(c.r, max(c.g, c.b)), 0.05); }
fn gen(uv: vec2f, t: f32) -> vec3f {
    // Point: floor(p * 4 + 0.5); c0, preperiod k, cycle (per 1 or 2), log2|ρ| in `turn_rate`
    let spot = i32(floor(u.p.x * 4.0 + 0.5));
    var c0 = vec2f(-0.7432918909, 0.1312405523);
    var k = 24;
    var per = 2;
    var y0 = vec2f(-0.7497035917, 0.2627926804);
    var y1 = vec2f(-0.2502964083, -0.2627926804);
    if spot == 1 {
        c0 = vec2f(-0.1010963638, 0.9562865108);
        k = 4;
        per = 1;
        y0 = vec2f(-0.3275861787, 0.5777564533);
    } else if spot == 2 {
        c0 = vec2f(0.2944755236, 0.01631644173);
        k = 15;
        per = 1;
        y0 = vec2f(0.5380690411, -0.2143006662);
    } else if spot == 3 {
        c0 = vec2f(0.0, 1.0);
        k = 2;
        y0 = vec2f(-1.0, 1.0);
        y1 = vec2f(0.0, -1.0);
    } else if spot == 4 {
        c0 = vec2f(-0.5622026215, 0.6428171491);
        k = 6;
        per = 1;
        y0 = vec2f(-0.4612505402, 0.3343650392);
    }
    if per == 1 { y1 = y0; }
    // ρ from the f32 cycle itself, so the loop matches the orbit the pixels follow
    let rho = select(2.0 * y0, 4.0 * dive_mul(y0, y1), per == 2);
    let ln_rho = vec2f(log(length(rho)), atan2(rho.y, rho.x));
    // Speed: the zoom doubles every 16, 8, 4, 2 or 1 beats, added up by the engine in loops
    // (`turn_rate` mirrors this), so a tap or a new speed never jumps
    let halvings = exp2(floor(u.p.y * 4.0 + 0.5) - 4.0);
    let phase = fract(turn_so_far(halvings * 0.6931472 / ln_rho.x));
    let kick = u.q[0].y * exp(-fract(u.beat) * 5.0);
    // the view is 2^-14 high and shrinks by ρ^-phase, a scale and a turn
    let s = exp(-phase * ln_rho.x) * 0.00006103516 * (1.0 - 0.06 * kick);
    let a = -phase * ln_rho.y;
    let turn = vec2f(cos(a), sin(a)) * s;
    let at = (uv - 0.5) * vec2f(u.aspect, 1.0);
    // Palette: p * 5, gliding between the palettes in the order of `dive_palette`
    let scheme = u.p.w * 5.0;
    let first = dive_at(dive_mul(turn, at), s, c0, k, per, y0, y1, phase, scheme, t);
    var colour = first.rgb;
    // near the set the escape count changes from pixel to pixel and one sample is noise: two more
    // a third of a 1080-line pixel (0.00093 high) either side; open bands cost nothing extra.
    // shortcut: 3 samples (4K: ~2× a single one; 5 were ~4×), raise the count if the hair still sparkles
    if first.w < 0.0009 {
        let h = 0.00031;
        colour += dive_at(dive_mul(turn, at + vec2f(h, h * 0.5)), s, c0, k, per, y0, y1, phase, scheme, t).rgb;
        colour += dive_at(dive_mul(turn, at - vec2f(h * 0.5, h)), s, c0, k, per, y0, y1, phase, scheme, t).rgb;
        colour /= 3.0;
    }
    return colour * (1.0 + 0.6 * kick);
}
// One sample at offset `dc` from the Point: its colour, and in w its distance to the set in screen heights.
fn dive_at(dc: vec2f, s: f32, c0: vec2f, k: i32, per: i32, y0: vec2f, y1: vec2f, phase: f32, scheme: f32, t: f32) -> vec4f {
    var zr = vec2f(0.0);
    var m = 0;
    var d = vec2f(0.0);
    var z = vec2f(0.0);
    // the derivative by screen heights, for the distance to the set
    var dz = vec2f(0.0);
    var n = 0.0;
    var mag = 0.0;
    var escaped = false;
    for (var i = 0; i < 400; i++) {
        dz = 2.0 * dive_mul(z, dz) + vec2f(s, 0.0);
        d = dive_mul(2.0 * zr + d, d) + dc;
        m += 1;
        if m < k {
            zr = dive_mul(zr, zr) + c0;
        } else if m == k || all(zr == y1) {
            // round the cycle y0, y1 (y0 again when per is 1, where y1 is y0); no `%` in the loop
            zr = y0;
        } else {
            zr = y1;
        }
        z = zr + d;
        mag = dot(z, z);
        if mag > 1024.0 {
            escaped = true;
            break;
        }
        // rebase: nearer 0 than to the reference, the pixel's orbit starts over as its own
        if mag < dot(d, d) {
            d = z;
            zr = vec2f(0.0);
            m = 0;
        }
        n += 1.0;
    }
    // still going after 400: inside a minibrot, or so close to the set it is drawn as one
    if !escaped { return vec4f(0.0); }
    let dist = 0.5 * sqrt(mag / max(dot(dz, dz), 1e-30)) * log(mag);
    // a loop deeper takes `per` more steps to escape: take them off, so the bands loop too
    let level = n - log2(log2(mag)) - f32(per) * phase;
    // colour by escape count everywhere, also in the dense hair near the set where the counts
    // change from pixel to pixel: that is the detail, a flat colour there was mud
    let pal = dive_blend(level * 0.09 + t * 0.01, scheme);
    // 0 on the set, 1 about a pixel (at 1080 lines) away: a thin sharp outline, no wide glow
    let near = 1.0 - smoothstep(0.0, 0.0012, dist);
    let grey = vec3f(dot(pal, vec3f(0.3, 0.59, 0.11)));
    let fill = mix(grey, pal, u.q[0].x) * u.p.z * (1.0 - near);
    let edge = mix(vec3f(1.0), dive_bright(pal), u.q[0].x) * near * near;
    return vec4f(max(edge, fill), dist);
}
