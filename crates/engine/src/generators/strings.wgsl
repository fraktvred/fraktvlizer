fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// Net's glow on a harp: each vertical string has a partner, a horizontal line sliding up and down, and
// a pixel gets 0.00015 / (distance to the string · distance to its partner), so the two meet in a star.
fn gen(uv: vec2f, t: f32) -> vec3f {
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let n = 8.0 + floor(u.p.x * 32.0 + 0.5);
    let kick = exp(-fract(u.beat) * 5.0);
    // each string's four angles grow by a fixed step from string to string: turned on (`spun`)
    var ring = spin(t * 15.0);
    var sway = spin(t * 0.6);
    var slide = spin(t * 0.35);
    var drift = spin(t * 0.13);
    var c = vec3f(0.0);
    for (var i = 0; i < 40; i++) {
        let fi = f32(i);
        if fi >= n { break; }
        let x0 = ((fi + 0.5) / n - 0.5) * u.aspect;
        // a share Pluck of the strings is plucked on each beat; √kick, so it rings on through the beat
        let pluck = step(1.0 - u.p.y, hash(vec2f(floor(u.beat), fi))) * sqrt(kick);
        let m = 1.0 + floor(hash(vec2f(fi, 3.0)) * (1.0 + 4.0 * u.q[0].x));
        // standing waves, pinned at the top and bottom of the frame like a string at its ends
        let dx = 0.06 * u.p.z * pluck * sin(m * 3.14159265 * uv.y) * ring.x
            + 0.005 * sway.y * sin(3.14159265 * uv.y);
        let partner = 0.76 * u.p.w * slide.y * drift.x;
        ring = spun(ring, spin(1.0));
        sway = spun(sway, spin(0.7));
        slide = spun(slide, spin(0.32));
        drift = spun(drift, spin(0.11));
        // the floor keeps a pixel on both lines finite; a colour keeps a little of every channel, so stars burn out to white
        let glow = 0.00015 / max(abs(q.x - x0 - dx) * abs(q.y - partner), 0.000001);
        // white (the default) works no colour out
        var tint = vec3f(1.0);
        if u.q[0].y > 0.0 { tint = mix(vec3f(1.0), vivid(fi / n + t * 0.02), u.q[0].y * 0.85); }
        c += glow * (1.0 + pluck) * tint;
    }
    return c;
}
