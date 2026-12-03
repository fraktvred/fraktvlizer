// Branching lightning that strikes on the beat. Every strike's bolts, forks and aim come from the strike's
// number (`k`), so a thumbnail, a preview and the output show the same strike. Coordinates are heights of 2,
// y up, the middle at 0.
fn arcs_pcg(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}
// an integer hash of the float's bits: a sin hash of a large strike number repeats on some GPUs
fn arcs_hash(n: f32) -> f32 { return f32(arcs_pcg(bitcast<u32>(n)) >> 8u) / 16777216.0; }
fn arcs_noise(x: f32) -> f32 {
    let i = floor(x);
    let f = fract(x);
    return mix(arcs_hash(i), arcs_hash(i + 1.0), f * f * (3.0 - 2.0 * f));
}
// the bolt's sideways jag: up to five octaves of noise, `octaves` of them (fractional: the last fades in)
fn arcs_jag(x0: f32, octaves: f32) -> f32 {
    var x = x0;
    var s = 0.0;
    var a = 0.5;
    for (var i = 0.0; i < octaves; i += 1.0) {
        s += (arcs_noise(x) - 0.5) * a * min(octaves - i, 1.0);
        x *= 2.1;
        a *= 0.5;
    }
    return s;
}
// Octaves of jag worth working out `away` from a bolt's straight line, where the jag reaches at most `reach`
// (half its amp · len · sine there). Far from a bolt only its soft glow reaches, which the jag hardly moves, so
// the octaves fade out over 0.25 past that, to a straight line: the glow changes smoothly. Most pixels are far
// from most bolts (10.0 ms at 4K with all five everywhere, Apple M-series, 2026-11-19).
fn arcs_detail(away: f32, reach: f32) -> f32 { return mix(5.0, 0.0, clamp((away - reach) / 0.25, 0.0, 1.0)); }
// distance from p to a jagged bolt from a to b, pinned at both ends
fn arcs_bolt(p: vec2f, a: vec2f, b: vec2f, seed: f32, amp: f32) -> f32 {
    let d = b - a;
    let len = length(d);
    let dr = d / len;
    let nr = vec2f(-dr.y, dr.x);
    let q = p - a;
    let s = dot(q, dr) / len;
    if s < 0.0 || s > 1.0 {
        return min(length(p - a), length(p - b)) + 0.05;
    }
    let across = dot(q, nr);
    let swing = amp * sin(s * 3.14159265) * len;
    return abs(across - arcs_jag(s * len * 5.0 + seed, arcs_detail(abs(across), 0.5 * swing)) * swing);
}
fn arcs_point(a: vec2f, b: vec2f, s: f32, seed: f32, amp: f32, octaves: f32) -> vec2f {
    let d = b - a;
    let len = length(d);
    let dr = d / len;
    return a + d * s + vec2f(-dr.y, dr.x) * arcs_jag(s * len * 5.0 + seed, octaves) * amp * sin(s * 3.14159265) * len;
}
// a sharp core a pixel or two wide (of a 1080-line picture) and a soft glow round it
fn arcs_light(d: f32, env: f32, w: f32) -> f32 {
    let px = 2.0 / 1080.0;
    return env * (smoothstep(px * 1.2, 0.0, d - 0.0015 * w) + 0.003 * w / (d + 0.004));
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = vec2f((uv.x - 0.5) * 2.0 * u.aspect, (0.5 - uv.y) * 2.0);
    // in_bars(exp2(floor(p * 2 + 0.5))): every beat, every 2 beats, every bar
    let every = in_bars(exp2(floor(u.p.w * 2.0 + 0.5)));
    let k = floor(u.beat / every);
    let f = u.beat - k * every;
    // Afterglow: a longer decay, and from 0 to 0.3 the re-strike flicker comes in
    let decay = mix(12.0, 1.6, u.q[0].x);
    let rs = smoothstep(0.0, 0.3, u.q[0].x);
    var env = exp(-f * decay) + rs * 0.8 * exp(-abs(f - 0.16) * 40.0) + rs * 0.5 * exp(-abs(f - 0.31) * 50.0);
    env *= 1.0 - rs * 0.35 * step(0.55, arcs_hash(floor(f * 40.0) + k * 7.0));
    let amp = mix(0.08, 0.5, u.p.y);
    // floor(p * 2 + 0.5): centre, wander, across
    let aim = floor(u.p.z * 2.0 + 0.5);
    let spread = select(vec2f(0.8, 0.4), vec2f(2.6, 1.4), aim > 0.5);
    let aim_at = (vec2f(arcs_hash(k * 3.1), arcs_hash(k * 5.7)) - 0.5) * spread;
    // 1 + floor(p * 4 + 0.5) bolts, each with one fork fewer than there are bolts
    let n = 1.0 + floor(u.p.x * 4.0 + 0.5);
    var c = 0.0;
    // between strikes nothing is lit: skip the bolts (the same for every pixel, so no divergence)
    if env > 0.002 {
        for (var i = 0.0; i < n; i += 1.0) {
            let sd = k * 17.0 + i * 31.0;
            let an = arcs_hash(k * 9.0) * 6.2832 + i * 6.2832 / n + (arcs_hash(sd) - 0.5) * 0.8;
            let a = vec2f(cos(an) * 2.0, sin(an) * 1.15);
            var b = aim_at;
            if aim > 1.5 {
                b = -a + (vec2f(arcs_hash(sd + 3.0), arcs_hash(sd + 4.0)) - 0.5) * vec2f(1.2, 0.8);
            }
            var d = arcs_bolt(p, a, b, sd, amp);
            for (var j = 0.0; j < n - 1.0; j += 1.0) {
                let s0 = 0.15 + 0.6 * arcs_hash(sd + j * 1.7);
                let ba = atan2(b.y - a.y, b.x - a.x) + (arcs_hash(sd + j + 5.0) - 0.5) * 2.4;
                let reach = vec2f(cos(ba), sin(ba)) * (0.2 + 0.45 * arcs_hash(sd + j + 9.0));
                // A fork starts on the bolt, so its start takes the jag too, but only as exactly as this pixel can
                // tell: judged from the fork as if it started on the straight line, which is at most `off` away
                let straight = a + (b - a) * s0;
                let off = 0.5 * amp * sin(s0 * 3.14159265) * length(b - a);
                let h = clamp(dot(p - straight, reach) / dot(reach, reach), 0.0, 1.0);
                let from_at = arcs_point(a, b, s0, sd, amp, arcs_detail(length(p - straight - reach * h), off));
                let to = from_at + reach;
                d = min(d, arcs_bolt(p, from_at, to, sd + j * 7.0, amp * 1.2) * 1.7);
            }
            c += arcs_light(d, env, 1.0);
            if aim < 1.5 {
                c += env * 0.025 / (length(p - b) + 0.05);
            }
        }
    }
    // Crackle: short sparks on the off-beat (where the hats sit), louder with the top of the spectrum
    let hats = exp(-fract(u.beat + 0.5) * 7.0) * u.q[0].y * (0.4 + spectrum(0.85));
    if hats > 0.002 {
        let kh = floor(u.beat + 0.5);
        for (var j = 0.0; j < 3.0; j += 1.0) {
            let sd = kh * 13.0 + j * 5.0;
            let a = (vec2f(arcs_hash(sd), arcs_hash(sd + 1.0)) - 0.5) * vec2f(3.0, 1.7);
            let an = arcs_hash(sd + 2.0) * 6.2832;
            let b = a + vec2f(cos(an), sin(an)) * (0.12 + 0.2 * arcs_hash(sd + 3.0));
            c += arcs_light(arcs_bolt(p, a, b, sd, 0.5) * 1.4, hats, 0.6);
        }
    }
    // Colour 0 white, 0.5 one colour (Hue), 1 every strike its own
    let colour = u.q[0].z;
    let one = min(colour * 2.0, 1.0);
    let spread_hue = max(colour * 2.0 - 1.0, 0.0);
    let tint = mix(wheel(u.q[0].w), vivid(u.q[0].w + arcs_hash(k * 2.3) + t * 0.02), spread_hue);
    return mix(vec3f(c), tint * c * 1.15, one);
}
