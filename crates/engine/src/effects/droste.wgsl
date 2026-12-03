fn fx(uv: vec2f) -> vec3f {
    // the picture inside itself, endlessly: each copy Scale times the one around it
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    // Square nests frames of the picture's shape, else circles
    let r = max(select(length(q), max(abs(q.x) / u.aspect, abs(q.y)), u.p.z >= 0.5), 1e-6);
    let band = -log(mix(0.15, 0.7, u.p.x));
    // Spiral arms (0 to 3; whole numbers, so the arms meet without a seam)
    let arms = floor(u.p.y * 3.99);
    // Speed: still, or in by one copy every 4 bars, 2 bars, bar, 2 beats
    let k = floor(u.p.w * 4.99);
    let travel = select(0.0, fract(u.beat / in_bars(16.0 / exp2(k - 1.0))), k > 0.5);
    let lr = log(r) + arms * band * atan2(q.y, q.x) / 6.2831853 + travel * band;
    // into the band from the frame's edge in to the first copy's edge
    let m = lr - band * floor(lr / band) - band;
    return src(q * 0.5 * exp(m) / r / vec2f(u.aspect, 1.0) + 0.5);
}
