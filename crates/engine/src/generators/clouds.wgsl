fn clouds_hash(p: vec3f) -> f32 {
    var q = fract(p * 0.1031);
    q += dot(q, q.zyx + 31.32);
    return fract((q.x + q.y) * q.z);
}
fn clouds_noise(p: vec3f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let e = vec2f(1.0, 0.0);
    return mix(
        mix(mix(clouds_hash(i), clouds_hash(i + e.xyy), w.x), mix(clouds_hash(i + e.yxy), clouds_hash(i + e.xxy), w.x), w.y),
        mix(mix(clouds_hash(i + e.yyx), clouds_hash(i + e.xyx), w.x), mix(clouds_hash(i + e.yxx), clouds_hash(i + e.xxx), w.x), w.y),
        w.z,
    );
}
// How thick the cloud is at `p`: four octaves of value noise (0 to about 0.94, drifting slowly so the
// clouds boil) must pass a threshold Density lowers; the camera's path stays clear.
fn clouds_density(p: vec3f, cover: f32, t: f32, path: vec2f, octaves: i32) -> f32 {
    let clear = smoothstep(1.6, 0.4, length(p.xy - path));
    let need = 0.68 - cover * 0.28;
    var s = 0.0;
    var a = 0.5;
    var q = p * 0.45 + vec3f(0.0, t * 0.05, 0.0);
    for (var i = 0; i < octaves; i++) {
        // the octaves still to come add 0 to 2a - 1/16: once that settles the clamp below, stop
        // (most of the sky after one or two octaves, the thick of a cloud likewise)
        let low = (s - need) * 5.0 - clear;
        if low >= 1.0 { return 1.0; }
        if low + (2.0 * a - 0.0625) * 5.0 <= 0.0 { return 0.0; }
        s += a * clouds_noise(q);
        q = q * 2.03 + vec3f(1.7, 9.2, 3.1) + vec3f(t * 0.03);
        a *= 0.5;
    }
    // octaves left out count as their mean (nothing at all four)
    return clamp((s + a - 0.03125 - need) * 5.0 - clear, 0.0, 1.0);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let cover = u.p.x;
    let glow_amount = u.p.y;
    let lightning = u.p.z;
    let colour = u.p.w;

    let path = vec2f(0.5 * sin(t * 0.13), 0.3 * sin(t * 0.17 + 1.0));
    let ro = vec3f(path, t * 1.0);
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let yaw = 0.2 * sin(t * 0.11);
    let fwd = normalize(vec3f(yaw, 0.08 * sin(t * 0.09), 1.0));
    let right = normalize(cross(vec3f(0.0, 1.0, 0.0), fwd));
    let up = cross(fwd, right);
    let rd = normalize(sp.x * right + sp.y * up + 0.9 * fwd);

    // a bolt somewhere ahead on every beat, flickering as it fades
    let beat = floor(u.beat);
    let phase = fract(u.beat);
    let bolt = ro + vec3f((clouds_hash(vec3f(beat, 1.0, 7.0)) - 0.5) * 8.0, (clouds_hash(vec3f(beat, 3.0, 2.0)) - 0.4) * 4.0,
        5.0 + clouds_hash(vec3f(beat, 9.0, 4.0)) * 8.0);
    let flash = lightning * 3.0 * exp(-phase * 5.0) * (0.6 + 0.4 * sin(phase * 70.0));

    var col = vec3f(0.0);
    var through = 1.0;
    var s = 0.3;
    // 40 steps growing by 5 % reach as far as the 64 by 3 % they replaced
    var step_len = 0.34;
    for (var i = 0; i < 40; i++) {
        let p = ro + rd * s;
        let den = clouds_density(p, cover, t, path, 4);
        if den > 0.01 {
            // lit from above: thinner cloud just above means more light
            // the light needs the cloud's shape above, not its finest detail: two octaves
            let lit = exp(-clouds_density(p + vec3f(0.0, 0.6, 0.0), cover, t, path, 2) * 1.8);
            let tint = mix(vec3f(1.0), vivid(p.z * 0.02 + den * 0.3 + t * 0.01), colour);
            let to_bolt = p - bolt;
            let struck = flash * 6.0 / (1.0 + dot(to_bolt, to_bolt));
            let c = tint * (0.03 + 0.7 * lit + glow_amount * 0.8 * den) + mix(tint, vec3f(1.0), 0.6) * struck;
            // the far clouds fade into black
            // what the step adds before it hides itself, so longer steps come out no brighter
            col += through * (1.0 - exp(-den * step_len * 1.8)) * c * 1.07 * exp(-s * 0.11);
            through *= exp(-den * step_len * 1.8);
            if through < 0.02 { break; }
        }
        s += step_len;
        step_len *= 1.05;
    }
    return clamp(col, vec3f(0.0), vec3f(1.0));
}
