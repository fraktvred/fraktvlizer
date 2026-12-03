// One 5 × 5 grid read once, each sample counted into every corner square it lies in (3 × 3 each,
// sharing the middle row and column): 25 reads a pixel where four separate 4 × 4 squares took 65
// (2026-11-17: Oil paint was half of a 1080p frame on an M1). Same reach, coarser steps. Plain
// variables, no array: an array indexed in a loop went to memory on the M1 and was twice as slow.
fn fx(uv: vec2f) -> vec3f {
    let reach = mix(0.003, 0.015, u.p.x);
    let gap = vec2f(reach / u.aspect, reach) / 2.0;
    // sums and sums of squares of the corner squares: left-down, right-down, left-up, right-up
    var s0 = vec3f(0.0);
    var s1 = vec3f(0.0);
    var s2 = vec3f(0.0);
    var s3 = vec3f(0.0);
    var q0 = vec3f(0.0);
    var q1 = vec3f(0.0);
    var q2 = vec3f(0.0);
    var q3 = vec3f(0.0);
    for (var j = -2; j <= 2; j++) {
        var left = vec3f(0.0);
        var right = vec3f(0.0);
        var left_q = vec3f(0.0);
        var right_q = vec3f(0.0);
        for (var i = -2; i <= 2; i++) {
            let c = src(uv + vec2f(f32(i), f32(j)) * gap);
            if i <= 0 {
                left += c;
                left_q += c * c;
            }
            if i >= 0 {
                right += c;
                right_q += c * c;
            }
        }
        if j <= 0 {
            s0 += left;
            q0 += left_q;
            s1 += right;
            q1 += right_q;
        }
        if j >= 0 {
            s2 += left;
            q2 += left_q;
            s3 += right;
            q3 += right_q;
        }
    }
    var best = s0 / 9.0;
    var least = oil_varies(s0, q0);
    let v1 = oil_varies(s1, q1);
    if v1 < least {
        least = v1;
        best = s1 / 9.0;
    }
    let v2 = oil_varies(s2, q2);
    if v2 < least {
        least = v2;
        best = s2 / 9.0;
    }
    if oil_varies(s3, q3) < least {
        best = s3 / 9.0;
    }
    return best;
}

// how much a corner square's nine colours vary, from their sum and sum of squares
fn oil_varies(sum: vec3f, squares: vec3f) -> f32 {
    let mean = sum / 9.0;
    let spread = squares / 9.0 - mean * mean;
    return spread.r + spread.g + spread.b;
}
