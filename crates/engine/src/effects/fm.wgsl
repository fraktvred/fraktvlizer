// After Tomasz Sulej's GenerateMe fm.pde (Unlicense) as modulate.kopanko.com runs it: every line of the picture
// is sent as an FM signal and received again. `fm.rs` draws it on the main render and includes this file, so
// the lines, the carrier and the rows are one piece of code; `fx` below is the one pass for pictures and patch nodes.
fn fm_luma(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
// Direction: floor(p * 2 + 0.5), lines across, down, or from the middle outward round the circle
fn fm_mode() -> i32 { return i32(floor(u.q[0].y * 2.0 + 0.5)); }
// the middle to a corner: how far a line of Round reaches
fn fm_reach() -> f32 { return 0.5 * length(vec2f(u.aspect, 1.0)); }
// Where in the picture the point `s` along line `t` is (both 0..1), and back
fn fm_to_uv(s: f32, t: f32) -> vec2f {
    let mode = fm_mode();
    if mode == 0 { return vec2f(s, t); }
    if mode == 1 { return vec2f(t, s); }
    let a = t * 6.2831853;
    return 0.5 + vec2f(cos(a), sin(a)) * s * fm_reach() / vec2f(u.aspect, 1.0);
}
fn fm_from_uv(uv: vec2f) -> vec2f {
    let mode = fm_mode();
    if mode == 0 { return uv; }
    if mode == 1 { return uv.yx; }
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    return vec2f(length(p) / fm_reach(), fract(atan2(p.y, p.x) / 6.2831853));
}
// What a line sends of the picture at `uv`: its brightness, or (Channels RGB, p >= 0.5) each channel; nothing
// outside the picture (the corners' lines of Round run past its edges)
fn fm_signal(c: vec3f, uv: vec2f) -> vec3f {
    let inside = all(uv >= vec2f(0.0)) && all(uv <= vec2f(1.0));
    let sent = clamp(select(vec3f(fm_luma(c)), c, u.p.w >= 0.5), vec3f(0.0), vec3f(1.0));
    return select(vec3f(0.0), sent, inside);
}
// The carrier's turn per sample of a line of `n` samples: Carrier is the site's opf, 0.05 * 6000^p
fn fm_omega(n: f32) -> f32 { return 6.2831853 / (0.05 * pow(6000.0, u.p.x) * n); }
// Depth is the site's pm, 0.05 * 3000^p: the signal swings the carrier by up to pm * omega a sample
fn fm_depth() -> f32 { return 0.05 * pow(3000.0, u.p.y); }
// Levels: floor(2 * 127.5^(p / 0.99)), 2 to 255, and none (0) from p 0.99 up
fn fm_levels() -> f32 { return select(floor(2.0 * pow(127.5, u.p.z / 0.99)), 0.0, u.p.z >= 0.99); }
// The modulated carrier at sample `j` of a line, `sum` the signal added up from the line's start to j: the
// signal is maxp * (2 I - 1), so its running sum is maxp * (2 sum - (j + 1)). Then quantized.
fn fm_carrier(j: f32, sum: vec3f, omega: f32, maxp: f32, q: f32) -> vec3f {
    let m = cos(omega * j + maxp * (2.0 * sum - (j + 1.0)));
    return select(m, floor((m + 1.0) * 0.5 * q) / q * 2.0 - 1.0, q > 0.0);
}
// Filter Off (p < 0.5; the site): the carrier's change from the sample before, over the most it can be
fn fm_plain(dem: vec3f, omega: f32, maxp: f32) -> vec3f { return clamp(dem / (omega + maxp), vec3f(0.0), vec3f(1.0)); }
// Filter Low-pass (fm.pde): `y` is that change after its three low-pass filters
fn fm_filtered(y: vec3f, omega: f32, maxp: f32) -> vec3f {
    return clamp((2.0 * (y - omega) + maxp) / (2.0 * maxp), vec3f(0.0), vec3f(1.0));
}
// fm.pde's three filters (rate 100000; cut-offs 25000, 10000, 5000 Hz) for a line of `n` samples: they are
// 0.6110, 0.3859 and 0.2391 a sample of 1024, so a coarser line's sample takes several of those steps
fn fm_filters(n: f32) -> vec3f { return 1.0 - pow(vec3f(0.3890, 0.6141, 0.7609), vec3f(1024.0 / n)); }
// Rows: floor(p * 145), 0 off, else 15 + that many rows, each reading its middle line, with a dark gap between.
// x the line to read, y how lit the pixel is.
fn fm_rows(uv: vec2f, line: f32) -> vec2f {
    let rows = floor(u.q[0].x * 145.0);
    if rows < 1.0 { return vec2f(line, 1.0); }
    let b = line * (15.0 + rows);
    // a pixel and a half of a 1080-line picture, in rows: a line is a pixel apart across, round the circle further in
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    var apart = 1.0;
    if fm_mode() == 1 { apart = u.aspect; }
    if fm_mode() == 2 { apart = 6.2831853 * max(length(p), 0.001); }
    let soft = min((15.0 + rows) * 1.5 / (1080.0 * apart), 0.4);
    let gap = smoothstep(0.0, soft, fract(b) - 0.12) * smoothstep(0.0, soft, 0.88 - fract(b));
    return vec2f((floor(b) + 0.5) / (15.0 + rows), gap);
}
// Negate: p >= 0.5
fn fm_shown(v: vec3f, gap: f32) -> vec3f { return select(v, 1.0 - v, u.q[0].w >= 0.5) * gap; }
fn fx(uv: vec2f) -> vec3f {
    // Pictures and patch nodes only: the main render draws FM as `fm.rs`'s chain on a grid of 512 lines of 1024
    // samples. Here a pixel adds up its own line in 256 reads, each standing for four of the chain's samples,
    // then works out the carrier at those four from the sum, so the lines are as fine as the chain's.
    // shortcut: the signal counts as steady across the last 64 samples (Low-pass's filters), and a line is as
    // the pixel's own row, not one of 512; give patches the chain if FM in a patch ever shows the difference.
    let n = 1024.0;
    let st = fm_from_uv(uv);
    let row = fm_rows(uv, st.y);
    let at = min(floor(st.x * 256.0), 255.0);
    let omega = fm_omega(n);
    let maxp = fm_depth() * omega;
    let q = fm_levels();
    // the signal added up to the four samples at this pixel, and the signal there
    var sum = vec3f(0.0);
    var here = vec3f(0.0);
    for (var j = 0; j < 256; j++) {
        let to = fm_to_uv((f32(j) + 0.5) / 256.0, row.x);
        let sent = fm_signal(src(clamp(to, vec2f(0.0), vec2f(1.0))), to);
        // every sample is read (a read may not sit in a branch); those past the pixel's count nothing
        sum += sent * 4.0 * step(f32(j) + 0.5, at);
        here += sent * step(abs(f32(j) - at), 0.5);
    }
    // sample `at * 4 + k` has the sum `sum + here * (k + 1)`, also for the samples before these four
    let last = at * 4.0 + 3.0;
    // Filter: p >= 0.5
    if u.q[0].z < 0.5 {
        var v = vec3f(0.0);
        for (var k = 0.0; k < 4.0; k += 1.0) {
            // a line's first sample has none before it: it shows as its second
            let j = max(at * 4.0 + k, 1.0);
            let ahead = here * (j - at * 4.0);
            v += fm_plain(abs(fm_carrier(j, sum + ahead + here, omega, maxp, q) - fm_carrier(j - 1.0, sum + ahead, omega, maxp, q)), omega, maxp);
        }
        return fm_shown(v * 0.25, row.y);
    }
    let a = fm_filters(n);
    let first = max(last - 64.0, 1.0);
    var before = fm_carrier(first - 1.0, sum + here * (first - at * 4.0), omega, maxp, q);
    // from the line's start the filters begin as if it had always been at its first sample; from further on at
    // 0, forgotten by the time they reach the pixel
    var y1 = select(vec3f(0.0), vec3f(omega) + maxp * (2.0 * here - 1.0), first == 1.0);
    var y2 = y1;
    var y3 = y1;
    for (var j = first; j <= last; j += 1.0) {
        let m = fm_carrier(j, sum + here * (j - at * 4.0 + 1.0), omega, maxp, q);
        y1 = mix(y1, abs(m - before), a.x);
        y2 = mix(y2, y1, a.y);
        y3 = mix(y3, y2, a.z);
        before = m;
    }
    return fm_shown(fm_filtered(y3, omega, maxp), row.y);
}
