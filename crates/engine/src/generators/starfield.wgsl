
fn hash2(p: vec2f) -> vec2f {
    var q = fract(vec3f(p.xyx) * vec3f(0.1031, 0.103, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.xx + q.yz) * q.zy);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let chance = 0.1 + u.p.x * 0.8;
    let streak = (0.01 + u.p.y * 0.15) * (1.0 + 2.0 * u.audio.x + u.p.w * 3.0 * exp(-fract(u.beat) * 4.0));
    var c = 0.0;
    // each layer of stars comes from far (z 1) to the eye (z 0), then starts again with new stars
    for (var l = 0.0; l < 4.0; l += 1.0) {
        let run = l / 4.0 - t * 0.12;
        let z = fract(run);
        let seed = floor(run) * 13.7 + l * 3.1;
        let q = p * z * 12.0;
        let home = floor(q);
        // a streak runs from its star towards the middle, so only this cell and the three
        // beside it on the side away from the middle can reach here
        let out = select(vec2f(-1.0), vec2f(1.0), q >= vec2f(0.0));
        for (var y = 0.0; y <= 1.0; y += 1.0) {
            for (var x = 0.0; x <= 1.0; x += 1.0) {
                let cell = home + vec2f(x, y) * out;
                let h = hash2(cell + seed);
                if fract(h.x * 7.13 + h.y * 3.71) > chance { continue; }
                let star = cell + h;
                // where it is now, and where it was a moment ago, further away
                let a = star / (z * 12.0);
                let b = star / ((z + streak) * 12.0);
                let ab = a - b;
                let along = clamp(dot(p - b, ab) / max(dot(ab, ab), 1e-8), 0.0, 1.0);
                let d = length(p - b - ab * along);
                let w = 0.0015 / max(z, 0.15);
                let twinkle = 1.0 - u.p.z * (0.5 + 0.5 * sin(t * 9.0 + h.x * 40.0));
                let fade = smoothstep(1.0, 0.6, z) * smoothstep(0.0, 0.08, z);
                c += (1.0 - smoothstep(w * 0.5, w, d)) * fade * twinkle * (0.4 + 0.6 * along);
            }
        }
    }
    return vec3f(min(c, 1.0));
}
