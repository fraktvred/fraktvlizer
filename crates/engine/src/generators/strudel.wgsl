fn strudel_hash(p: vec2f) -> vec3f {
    var q = fract(vec3f(p.x, p.y, p.x) * vec3f(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yxz + 33.33);
    return fract((q.xxy + q.yzz) * q.zyx);
}
fn strudel_turn(v: vec2f, a: f32) -> vec2f { return vec2f(v.x * cos(a) - v.y * sin(a), v.x * sin(a) + v.y * cos(a)); }
fn strudel_lum(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
// The floor's colour by ln(radius), cream at the core to near black far out. `core` 0 takes the
// core's own warm colours away: inside r = 0.3 the ramp stays what it is there.
fn strudel_ramp(place: f32, core: f32) -> vec3f {
    var stops = array(vec3f(0.9734, 0.8632, 0.5972), vec3f(0.8879, 0.6654, 0.4342), vec3f(0.7011, 0.3916, 0.3005),
        vec3f(0.3613, 0.1714, 0.1590), vec3f(0.1441, 0.0762, 0.1274), vec3f(0.0331, 0.0222, 0.1070),
        vec3f(0.0176, 0.0137, 0.0762), vec3f(0.0080, 0.0060, 0.0123));
    var places = array(-4.4228, -2.9957, -2.2073, -1.5141, -0.7985, -0.2877, 0.3365, 1.0296);
    let lnr = mix(place, max(place, -1.204), 1.0 - core);
    var c = stops[0];
    for (var i = 1; i < 8; i++) {
        c = mix(c, stops[i], clamp((lnr - places[i - 1]) / (places[i] - places[i - 1]), 0.0, 1.0));
    }
    return c;
}
fn strudel_arm(phase: f32) -> f32 { return pow(0.5 + 0.5 * cos(phase), 1.5); }
// The palette colour whose brightness is nearest `aim`, with some chance per patch.
fn strudel_pick(warm: bool, aim: f32, chance: f32) -> vec3f {
    var warms = array(vec3f(0.2961, 0.0865, 0.2747), vec3f(0.3613, 0.1714, 0.1590), vec3f(0.6308, 0.1441, 0.0648),
        vec3f(0.6172, 0.1470, 0.2122), vec3f(0.8388, 0.4125, 0.1812), vec3f(0.7011, 0.3916, 0.3005),
        vec3f(0.8879, 0.6654, 0.4342), vec3f(0.9734, 0.8632, 0.5972));
    var cools = array(vec3f(0.0080, 0.0060, 0.0123), vec3f(0.0160, 0.0137, 0.0685), vec3f(0.0648, 0.0467, 0.2874),
        vec3f(0.2961, 0.0865, 0.2747), vec3f(0.1779, 0.0953, 0.1356), vec3f(0.1221, 0.2016, 0.4851),
        vec3f(0.5271, 0.3564, 0.4125), vec3f(0.0578, 0.4735, 0.4969));
    var best = vec3f(0.0);
    var gap = 1e9;
    let want = log(aim + 0.01);
    for (var i = 0; i < 8; i++) {
        var c = cools[i];
        if warm { c = warms[i]; }
        let d = abs(log(strudel_lum(c) + 0.01) - want) + 0.45 * fract(chance * f32(i + 3) * 7.31);
        if d < gap {
            gap = d;
            best = c;
        }
    }
    return best;
}
// One patch's colour: `arm` is the arm's brightness under it, z and z2 its random numbers.
fn strudel_patch(arm: f32, z: vec3f, z2: vec3f, lnr: f32, core: f32) -> vec3f {
    let lit = clamp(arm + (z.x - 0.5) * 0.3, 0.0, 1.0);
    let base = strudel_ramp(lnr, core);
    let r = exp(lnr);
    // at the core everything is bright and warm, between the arms too
    let close = (1.0 - smoothstep(0.04, 0.18, r)) * core;
    let aim = strudel_lum(base) * mix(mix(0.25, 0.85, close), 1.9, lit);
    // further out it tips into blue and violet
    var warm = max(smoothstep(0.25, 0.75, lit) * mix(1.0, 0.35, smoothstep(0.45, 1.1, r)), close);
    warm += 0.54 * (1.0 - smoothstep(0.12, 0.3, r)) * core;
    var c = strudel_pick(z.y < warm, aim, z.z);
    c = mix(c, base * mix(0.5, 1.5, lit), 0.15);
    if z2.y < 0.14 {
        // specks: blue or teal out in the cool, cream at the core
        c = vec3f(0.9216, 0.7379, 0.4793);
        if close < 0.5 && z2.z < 0.45 {
            c = vec3f(0.1221, 0.2016, 0.4851);
        } else if close < 0.5 && z2.z < 0.65 {
            c = vec3f(0.0578, 0.4735, 0.4969);
        }
    }
    return c;
}
// One level of the mosaic at (angle, ln r): the colour of the patch under the pixel with its dark
// joint, and in w the patch's random number, which decides when it gives way to the finer level.
// `flow` is how far the patches have turned and streamed in, and where the arms are.
fn strudel_level(k: f32, ang: f32, lnr: f32, px: f32, flow: vec3f, arms: f32, w: f32, core: f32) -> vec4f {
    let n = 6.0 * exp2(k);
    let cell = vec2f(6.2831853 / n, 6.2831853 / n * 0.55);
    let g = vec2f(ang - flow.x, lnr + flow.y) / cell;
    let gi = floor(g);
    let gf = g - gi;
    var f1 = 1e9;
    var f2 = 1e9;
    var middle = vec2f(0.0);
    var key = vec2f(0.0);
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            let o = vec2f(f32(i), f32(j));
            let c = gi + o;
            // whole cells round the circle, and 512 rows before the stream repeats
            let s = vec2f(c.x - n * floor(c.x / n), c.y - 512.0 * floor(c.y / 512.0)) + k * vec2f(37.0, 91.0);
            let spot = o + 0.15 + 0.7 * strudel_hash(s).xy;
            let d = (spot - gf) * cell;
            let dd = dot(d, d);
            if dd < f1 {
                f2 = f1;
                f1 = dd;
                middle = gi + spot;
                key = s;
            } else if dd < f2 {
                f2 = dd;
            }
        }
    }
    let mq = middle * cell;
    let lm = mq.y - flow.y;
    let z = strudel_hash(key + 17.17);
    let z2 = strudel_hash(key + 41.3);
    let c = strudel_patch(strudel_arm(arms * (mq.x + flow.x - w * lm - flow.z)), z, z2, lm, core);
    let joint = sqrt(f2) - sqrt(f1);
    let edge = 0.035 * cell.x;
    return vec4f(c * mix(0.6, 1.0, smoothstep(edge, edge + px, joint)), z2.x);
}
// The floor's strength of colour: more saturated, darker below 0.12, and against the ring's mean
// (the ramp) gaps darker and, only further out, arms brighter.
fn strudel_grade(c: vec3f, mean: f32, rho: f32) -> vec3f {
    let l = max(strudel_lum(c), 1e-4);
    let ratio = clamp(l / mean, 0.2, 3.0);
    var local = 1.44;
    if ratio >= 1.0 { local = 1.44 * smoothstep(0.12, 0.35, rho) * (1.0 - smoothstep(2.0, 3.0, ratio)); }
    return max(mix(vec3f(l), c, 2.62), vec3f(0.0)) * pow(min(l / 0.12, 1.0), 0.9) * pow(ratio, local);
}
// The funnel's height at radius r: 0 at the core, rising to `depth` far out.
fn strudel_height(r: f32, depth: f32) -> f32 { return depth * (1.0 - inverseSqrt(1.0 + r * r / 0.0144)); }
// How far above the funnel the ray from o along d is after `way`.
fn strudel_above(o: vec3f, d: vec3f, way: f32, depth: f32) -> f32 {
    let p = o + d * way;
    return p.z - strudel_height(length(p.xy), depth);
}
// The light on the arms' waves from a point above the core: the floor rises along each arm, and
// its slope comes from the formula, not from neighbours, so it has no facets.
fn strudel_relief(place: vec3f, ang: f32, lnr: f32, px: f32, arms: f32, w: f32, turned: f32, depth: f32) -> f32 {
    let rho = length(place.xy);
    let phase = arms * (ang - w * lnr - turned);
    let c = 0.5 + 0.5 * cos(phase);
    let slope = arms * -0.75 * sqrt(c) * sin(phase);
    let er = place.xy / rho;
    let eu = vec2f(-er.y, er.x);
    let even = er * depth * rho / 0.0144 * pow(1.0 + rho * rho / 0.0144, -1.5);
    let q = rho * rho / 1.44;
    let s = 1.0 / (1.0 + q);
    let waved = even + 0.066 * ((s * s * (1.0 - q) * (pow(c, 1.5) - 0.42441) - s * w * slope) * er + s * slope * eu);
    let l = normalize(vec3f(0.0, 0.0, 0.58) - place);
    let plain = dot(normalize(vec3f(-even, 1.0)), l);
    let lit = dot(normalize(vec3f(-waved, 1.0)), l);
    let gain = clamp(1.0 + 2.5 * (max(lit, 0.0) - plain) / max(plain, 0.15), 0.4, 1.8);
    return mix(gain, 1.0, smoothstep(0.6, 1.6, arms * sqrt(1.0 + w * w) * px));
}
// Sparks racing down the arms into the core, each a streak with a bright head. They live in three
// overlapping rings, so that a ring has as many lanes round the circle as fit at its radius; in a
// ring every lane has its own speed and carries its sparks in a row of cells that moves with it.
fn strudel_sparks(place: vec2f, t: f32, w: f32, amount: f32, dot_size: f32, pulse: f32) -> vec3f {
    var tints = array(vec3f(0.988, 0.937, 0.796), vec3f(0.988, 0.937, 0.796), vec3f(0.965, 0.875, 0.722),
        vec3f(0.949, 0.835, 0.690), vec3f(0.925, 0.675, 0.463), vec3f(0.925, 0.675, 0.463),
        vec3f(0.816, 0.416, 0.282), vec3f(0.808, 0.420, 0.498), vec3f(0.267, 0.718, 0.733));
    var lanes_of = array(160.0, 64.0, 28.0);
    var rows_of = array(30.0, 21.0, 12.0);
    let r = length(place);
    if amount <= 0.0 || r > 0.6 || r < 0.012 { return vec3f(0.0); }
    let ang = atan2(place.y, place.x);
    let lean = sqrt(1.0 + w * w);
    let level = smoothstep(0.012, 0.03, r) * (0.5 + 1.5 * exp(-r / 0.08)) * mix(1.0, pulse, 0.15) * min(1.0, 1.9 / lean);
    var sum = vec3f(0.0);
    for (var k = 0; k < 3; k++) {
        let outer = 0.6 * pow(0.42, f32(k));
        let inner = outer * 0.2;
        if r > outer || r < inner { continue; }
        let span = pow(outer, 1.5) - pow(inner, 1.5);
        // r^1.5 falls evenly, so sparks speed up towards the core as everything in the whirl does
        let life = (pow(outer, 1.5) - pow(r, 1.5)) / span;
        let ends = smoothstep(0.0, 0.15, life) * smoothstep(1.0, 0.7, life);
        let lanes = lanes_of[k];
        let rows = rows_of[k];
        // a lane keeps its place on the arm's own curve
        let lane = (ang - w * log(r / outer)) / 6.2831853 * lanes;
        let across_unit = 6.2831853 / lanes * r / lean;
        let along_unit = span / (1.5 * sqrt(r)) * lean;
        for (var dc = -1; dc <= 1; dc++) {
            let li = floor(lane) + f32(dc);
            let lk = li - lanes * floor(li / lanes);
            let lh = strudel_hash(vec2f(lk, f32(k) * 57.0 + 3.0));
            let rate = 0.0584 / span * (0.7 + 0.6 * lh.x);
            let lf = (life - fract(t * rate) + lh.y + 2.0) * rows;
            for (var dr = 0; dr <= 2; dr++) {
                let ri = floor(lf) + f32(dr);
                let h = strudel_hash(vec2f(lk + 131.0 * (ri - rows * floor(ri / rows)), f32(k) * 57.0 + 11.0));
                if h.x > amount { continue; }
                let half = min((1.65 + 1.65 * h.z * h.z) * dot_size, 0.45 * across_unit);
                let tail = min(0.12 * rate * rows, 1.5) / rows * along_unit;
                // along the lane from the tail's end (0) to the head (tail)
                let along = (lf - (ri + 0.2 + 0.6 * h.y)) / rows * along_unit + tail;
                let across = (lane - (li + 0.3 + 0.4 * h.z)) * across_unit / half;
                let past = max(along - tail, 0.0) / half;
                let before = max(-along, 0.0) / half;
                var trail = pow(clamp(along / max(tail, 1e-5), 0.0, 1.0), 1.5);
                trail = mix(1.0, trail, clamp(tail / (3.0 * half), 0.0, 1.0));
                let a = (0.8 + 1.2 * h.y * h.y) * trail * exp(-3.0 * (across * across + past * past + before * before));
                sum += tints[u32(h.x / max(amount, 1e-3) * 8.99)] * a * ends;
            }
        }
    }
    return sum * level;
}
// Stars on the dark rim, one a cell, twinkling slowly.
fn strudel_stars(place: vec2f, t: f32, amount: f32, dot_size: f32) -> vec3f {
    var tints = array(vec3f(0.988, 0.937, 0.796), vec3f(0.965, 0.875, 0.722), vec3f(0.988, 0.937, 0.796),
        vec3f(0.753, 0.631, 0.675), vec3f(0.384, 0.486, 0.725), vec3f(0.267, 0.718, 0.733));
    let rim = smoothstep(0.2, 0.3, length(place));
    if amount * rim <= 0.0 { return vec3f(0.0); }
    let g = place / 0.0346;
    let h = strudel_hash(floor(g) + 500.0);
    let h2 = strudel_hash(floor(g) + 777.7);
    let size = (2.1 + 1.8 * h.z * h.z * h.z) * dot_size;
    let d = length(g - floor(g) - 0.12 - 0.76 * h.xy) * 0.0346 / size;
    let level = (0.35 + h2.x * h2.x) * amount * 3.0 * (0.7 + 0.3 * sin(t * (0.3 + 0.9 * h2.y) + 6.2831853 * h2.z));
    return tints[u32(h2.z * 5.99)] * level * rim * exp(-d * d * 6.0);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    // 1 + floor(p * 8 + 0.5) arms
    let arms = 1.0 + floor(u.p.x * 8.0 + 0.5);
    // the arms' pitch, 80 degrees (nearly spokes) to 10 (nearly rings)
    let w = 1.0 / tan(radians(mix(80.0, 10.0, u.p.y)));
    let sway = 0.6 * sin(t * 0.2651) + 0.4 * sin(t * 0.1694 + 1.1);
    let tilt = radians(u.p.z * 70.0 + 1.5 * sway);
    let depth = u.p.w * 0.42;
    let glow = u.q[0].y * 2.0;
    let core = min(glow, 1.0);
    let hit = u.q[1].x * exp(-fract(u.beat) * 4.0);
    let pulse = max(0.1, 1.0 + 0.6 * (0.6 * sin(t * 2.4166) + 0.4 * sin(t * 1.5325))) + 1.5 * hit;

    // the camera looks down its z at the disc, which leans back by the tilt and is rolled 24.5
    // degrees; it backs off by the rim's rise, so the rim stays the size it is and the core sinks,
    // and looks at where the core sank to, so the core stays in the middle of the frame
    let lift = strudel_height(0.5, depth);
    let o = vec3f(0.0, -1.3232 * sin(tilt), 1.3232 * cos(tilt) + lift);
    let sunk = strudel_turn(vec2f(0.0, -lift * sin(tilt)), 0.4276) * 1.3232 / (1.3232 + lift * cos(tilt));
    let middle = vec2f((uv.x - 0.5) * u.aspect, 0.5 - uv.y) * 0.5625;
    let screen = middle + sunk;
    var way = 0.0;
    var hits: array<vec3f, 3>;
    for (var i = 0; i < 3; i++) {
        // the pixel, then its neighbours right and below, for the size of a pixel on the floor
        var s = screen;
        if i == 1 { s.x += 0.00052; }
        if i == 2 { s.y -= 0.00052; }
        s = strudel_turn(s, -0.4276);
        let d = vec3f(s.x, s.y * cos(tilt) + 1.3232 * sin(tilt), s.y * sin(tilt) - 1.3232 * cos(tilt));
        if i == 0 {
            // down from the rim's height in steps until under the floor, then halved in: the
            // funnel's near wall can hide its far side
            let top = (depth - o.z) / d.z;
            let stride = (-o.z / d.z - top) / 32.0;
            way = top;
            for (var n = 0; n < 32; n++) {
                if strudel_above(o, d, way + stride, depth) < 0.0 { break; }
                way += stride;
            }
            var lo = way;
            var hi = way + stride;
            for (var n = 0; n < 8; n++) {
                let mid = 0.5 * (lo + hi);
                if strudel_above(o, d, mid, depth) < 0.0 {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            way = 0.5 * (lo + hi);
        }
        var reach = way;
        for (var n = 0; n < 2; n++) {
            let f = strudel_above(o, d, reach, depth);
            reach -= f * 0.0005 / (strudel_above(o, d, reach + 0.0005, depth) - f - 1e-9);
        }
        hits[i] = o + d * reach;
    }
    // the camera circles slowly: the whole disc turns under it
    let spin = -t * 0.0157;
    let place = vec3f(strudel_turn(hits[0].xy, spin), hits[0].z);
    let dx = strudel_turn(hits[1].xy - hits[0].xy, spin);
    let dy = strudel_turn(hits[2].xy - hits[0].xy, spin);
    let rho = max(length(place.xy), 1e-5);
    let ang = atan2(place.y, place.x);
    let lnr = log(rho);
    // a pixel's size in angle and in ln r
    let r2 = rho * rho;
    let px_v = (abs(dot(place.xy, dx)) + abs(dot(place.xy, dy))) / r2;
    let px_u = (abs(place.x * dx.y - place.y * dx.x) + abs(place.x * dy.y - place.y * dy.x)) / r2;
    let px = max(px_v, px_u);
    let dot_size = max(length(dx), length(dy));

    // patches turn and stream inwards, the arms turn on their own, all at fixed rates
    let flow = vec3f(-t * 0.2145, fract(t * 0.45 / 294.886) * 294.886, -t * 0.12566);
    // the level whose cells are the Patches size on screen: 1.5 to 12 thousandths of the width
    let want = 0.0015 * exp2(u.q[0].x * 3.0) * px * 1920.0;
    let level = log2(6.2831853 / want / 6.0);
    let k = clamp(floor(level), 0.0, 10.0);
    let between = clamp(level - k, 0.0, 1.0);
    let coarse = strudel_level(k, ang, lnr, px, flow, arms, w, core);
    let fine = strudel_level(k + 1.0, ang, lnr, px, flow, arms, w, core);
    // each coarse patch breaks up at its own moment, so the levels never switch along a line
    let limit = 0.1 + 0.8 * coarse.w;
    let tile = mix(coarse.rgb, fine.rgb, smoothstep(limit - 0.1, limit + 0.1, between));

    // where patches shrink under 3 pixels they blend into the ring's colour; arms finer than a
    // pixel into the mean of the graded arm, which is not the graded mean
    let x0 = ang - w * lnr - flow.z;
    let thin = smoothstep(0.6, 1.6, arms * sqrt(1.0 + w * w) * px);
    let base = strudel_ramp(lnr, core);
    let mean = strudel_lum(base);
    let even = smoothstep(0.33, 0.66, px / (6.2831853 / (6.0 * exp2(k)) * 0.55));
    var c = vec3f(0.0);
    if even < 1.0 { c = (1.0 - even) * strudel_grade(tile, mean, rho); }
    if even > 0.0 {
        var plain = strudel_grade(base * mix(0.5, 1.5, strudel_arm(arms * x0)), mean, rho);
        if thin > 0.0 {
            var sum = vec3f(0.0);
            for (var i = 0; i < 6; i++) {
                sum += strudel_grade(base * mix(0.5, 1.5, strudel_arm(arms * x0 + f32(i) * 1.0471976)), mean, rho);
            }
            plain = mix(plain, sum / 6.0, thin);
        }
        c += even * plain;
    }
    c *= strudel_relief(place, ang, lnr, px, arms, w, flow.z, depth);
    c += vec3f(0.9734, 0.8632, 0.5972) * pulse * glow * (1.6 * exp(-pow(rho / 0.02, 2.0)) + 0.3 * exp(-rho / 0.03));

    // worked out in linear light; sparks, stars and the halo go on the encoded picture, as on a screen
    c = max(c, vec3f(0.0));
    c = mix(c * 12.92, 1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055, step(vec3f(0.0031308), c));
    c += strudel_sparks(place.xy, t, w, u.q[0].z, dot_size, pulse);
    c += strudel_stars(place.xy, t, u.q[0].w, dot_size);
    // the core's halo, in place of a bloom pass; none while the funnel's near wall hides the core
    var clear = 1.0;
    for (var i = 0; i < 10; i++) {
        clear = min(clear, strudel_above(o, -o, 1.0 - (0.05 + 0.095 * f32(i)) * depth / o.z, depth));
    }
    let off = length(middle);
    let seen = smoothstep(-0.006, 0.0, clear) * glow * (1.0 + 0.12 * (pulse - 1.0));
    let halo = seen * (0.5 * exp(-off / 0.03) + 0.22 * exp(-off / 0.14));
    c = clamp(c, vec3f(0.0), vec3f(1.0));
    c += vec3f(0.988, 0.937, 0.796) * min(halo, 1.0) * (1.0 - c);
    // Colour 0 is the picture in grey; own colours are read by its brightness
    let grey = strudel_lum(c);
    if (owns()) { c = own_ramp(grey); }
    return mix(vec3f(grey), c, u.q[1].y);
}
