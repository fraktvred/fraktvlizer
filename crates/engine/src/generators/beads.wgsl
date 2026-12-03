fn gen(uv: vec2f, t: f32) -> vec3f {
    // Circles strung along a torus knot in 3D, seen in perspective. A pixel keeps the nearest circle covering it and
    // draws only its rim, so each circle is black inside and hides the ones behind: the stack reads far to near.
    let x = (uv - 0.5) * vec2f(u.aspect, 1.0);
    // floor(p * 3.99): ring, trefoil, cinquefoil, coil
    let kind = floor(u.p.x * 3.99);
    let pq = select(select(select(vec2f(1.0, 7.0), vec2f(2.0, 5.0), kind < 2.5), vec2f(2.0, 3.0), kind < 1.5), vec2f(1.0, 0.0), kind < 0.5);
    let knotted = select(1.0, 0.0, kind < 0.5);
    // 24 + floor(p * 120) circles
    let count = 24.0 + floor(u.p.y * 120.0);
    let turn = spin(t * 0.25);
    let tilt = spin(1.05);
    let kick = exp(-fract(u.beat) * 7.0);
    let swell = u.p.w * 0.6 * kick;
    let size = 0.04 + 0.16 * u.p.z;
    // a pixel of a 1080-line picture, in heights
    let px = 1.5 / 1080.0;
    // the circles sit at even steps round the knot, so each turns the last one's cos and sin on (`spun`) instead of
    // four trig calls a circle a pixel
    let ph = t * 0.05;
    let step = 6.2831853 / count;
    var around = spin(pq.x * ph);
    var wind = spin(pq.y * ph);
    let around_step = spin(pq.x * step);
    let wind_step = spin(pq.y * step);
    var best = 1e9;
    var rim = 0.0;
    var hue = 0.0;
    for (var i = 0.0; i < count; i += 1.0) {
        let r = 2.0 + wind.x * knotted;
        let a = vec3f(r * around, -wind.y * knotted) * 0.24;
        let b = vec2f(a.x * turn.x - a.y * turn.y, a.x * turn.y + a.y * turn.x);
        let z = b.y * tilt.y + a.z * tilt.x + 2.2;
        let at = vec2f(b.x, b.y * tilt.x - a.z * tilt.y) * 1.7 / z;
        let far = length(x - at);
        // only a circle that can reach the pixel at its biggest swell, and is nearer than the one kept, goes on
        if z < best && far < size * 1.7 / z * (1.0 + swell) + px {
            let s = i / count;
            // the beat's swell runs along the knot
            let wave = exp(-abs(fract(s - fract(u.beat)) - 0.5) * 8.0);
            let d = far - size * 1.7 / z * (1.0 + swell * wave);
            if d < px {
                best = z;
                rim = 1.0 - smoothstep(0.0, px * 1.5, abs(d) - px * 0.6);
                hue = s;
            }
        }
        around = spun(around, around_step);
        wind = spun(wind, wind_step);
    }
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let colour = smoothstep(0.0, 0.1, u.q[0].x);
    return rim * mix(vec3f(1.0), vivid(hue + u.q[0].x), colour);
}
