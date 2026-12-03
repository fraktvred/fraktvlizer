// Laser beams fanning out from two heads at the back of a hazy room towards the camera. Nothing is raymarched:
// each beam's light is worked out from how close the view ray passes it, so sixteen beams cost little.
fn gen(uv: vec2f, t: f32) -> vec3f {
    // 2 + p * 14 beams at rest (it glides: the last one fades in)
    let count = 2.0 + u.p.x * 14.0;
    let spread = 0.15 + u.p.y * 0.9;
    let sweep = u.p.z;
    let haze = u.p.w;
    let kick = u.q[0].x;
    let colour = u.q[0].y;

    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let ro = vec3f(0.15 * sin(t * 0.21), 0.1 * sin(t * 0.17), 0.0);
    let rd = normalize(vec3f(sp.x, sp.y + 0.12, 1.1));
    let flash = 1.0 + kick * 2.5 * exp(-fract(u.beat) * 5.0);
    // a swing every 4 beats from side to side, and up and down every 8
    let swing = sin(u.beat * 1.5707963);
    let bob = sin(u.beat * 0.7853982);
    let w2 = 0.00015 + haze * 0.002;

    var col = vec3f(0.0);
    for (var i = 0; i < 16; i++) {
        let f = f32(i);
        let here = clamp(count - f, 0.0, 1.0);
        if here <= 0.0 { break; }
        // even beams from the left head, odd from the right, each head fanning its half
        let side = select(-1.0, 1.0, (i & 1) == 1);
        let head = vec3f(side * 2.5, 2.2, 12.0);
        let k = floor(f * 0.5);
        let per_head = max(ceil(count * 0.5) - 1.0, 1.0);
        let a = (k / per_head - 0.5) * spread * 2.0 - side * 0.2 + sweep * 0.7 * swing * side;
        // every other beam of a head over the crowd, the rest down to the floor: each passes at least half a unit
        // above or below the camera, never into it
        let low = fract(k * 0.5) > 0.25;
        let tilt = select(-0.09, -0.27, low) + sweep * 0.04 * (bob + 0.5 * sin(u.beat * 0.3926991 + f));
        let dir = normalize(vec3f(sin(a), tilt, -cos(a)));
        // the closest pass between the view ray and the beam, both only forwards
        let w0 = ro - head;
        let b = dot(rd, dir);
        let dd = dot(rd, w0);
        let ee = dot(dir, w0);
        let den = max(1.0 - b * b, 1e-5);
        let s = max((b * ee - dd) / den, 0.0);
        let along = max((ee - b * dd) / den, 0.0);
        let gap = w0 + rd * s - dir * along;
        let dist2 = dot(gap, gap);
        let at = ro + rd * s;
        // the haze is thicker in slow-drifting patches
        let drift = 0.6 + 0.4 * sin(at.x * 1.3 + t * 0.7) * sin(at.y * 2.1 - t * 0.5) * sin(at.z * 0.9 + t * 0.3);
        let core = w2 / (dist2 + w2);
        let halo = haze * 0.06 / (1.0 + dist2 * 40.0);
        let beam = (core + halo) * (0.4 + 0.6 * drift) * exp(-along * 0.04);
        let tint = mix(vec3f(1.0), vivid(f / 16.0 * 0.5 + t * 0.01), colour);
        col += tint * beam * here * flash;
    }
    // the two heads glow where the beams leave them
    for (var j = 0; j < 2; j++) {
        let head = vec3f(select(-2.5, 2.5, j == 1), 2.2, 12.0) - ro;
        let s = max(dot(head, rd), 0.0);
        let gap = head - rd * s;
        col += vec3f(0.004 / (dot(gap, gap) + 0.004)) * flash;
    }
    // a soft roll-off, so beams crossing near the camera do not clip hard
    return clamp(1.0 - exp(-col * 1.2), vec3f(0.0), vec3f(1.0));
}
