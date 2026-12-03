fn fx(uv: vec2f) -> vec3f {
    let kick = u.p.z * exp(-fract(u.beat) * 4.0);
    // a lens about the frame's middle; on a 3D object (a Post row) about its own centre, measured against its own
    // size, so the fringe grows towards its rim as a frame's does towards the corners (user, 2026-11-20); in a
    // clip `shift` is 0 and `scale` 1, so exactly as before
    let shift = effect_centre() - 0.5;
    let frame = length(vec2f(u.aspect, 1.0) * 0.5);
    let scale = frame / effect_reach();
    let d = uv - shift - 0.5;
    let r = min(length(d * vec2f(u.aspect, 1.0)) / effect_reach(), 1.5);
    let spread = (u.p.x + kick) * 0.08 * pow(r, mix(1.0, 4.0, u.p.y)) * scale;
    var sum = vec3f(0.0);
    var weights = vec3f(0.0);
    for (var i = 0; i < 8; i++) {
        let t = f32(i) / 7.0;
        // red at the outside of the smear, green in its middle, blue inside; the weights sum to white
        let w = max(1.0 - abs(t - vec3f(0.0, 0.5, 1.0)) * 2.0, vec3f(0.0));
        sum += src(0.5 + shift + d * (1.0 - spread * (t - 0.5))) * w;
        weights += w;
    }
    return sum / weights;
}
