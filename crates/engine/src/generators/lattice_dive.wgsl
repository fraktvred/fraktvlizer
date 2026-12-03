// Smooth minimum: melts two distances into a rounded joint instead of a hard edge.
fn lattice_smin(a: f32, b: f32, k: f32) -> f32 {
    let h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return mix(b, a, h) - k * h * (1.0 - h);
}
// Rounded beams along all three axes through every unit cell, melted into a cube at each crossing.
// The camera flies along x = y = 0, half a cell from every beam.
fn lattice_map(p: vec3f, th: f32, knot: f32) -> f32 {
    let q = fract(p) - 0.5;
    let bx = length(max(abs(q.yz) - th, vec2f(0.0))) - th;
    let by = length(max(abs(q.xz) - th, vec2f(0.0))) - th;
    let bz = length(max(abs(q.xy) - th, vec2f(0.0))) - th;
    let beams = lattice_smin(bx, lattice_smin(by, bz, 0.04), 0.04);
    let cube = length(max(abs(q) - vec3f(knot), vec3f(0.0))) - 0.025;
    return lattice_smin(beams, cube, 0.05);
}
// Soft shadow towards the light, its penumbra from the closest pass (k * h / t).
fn lattice_shadow(ro: vec3f, rd: vec3f, maxt: f32, th: f32, knot: f32) -> f32 {
    var res = 1.0;
    var s = 0.05;
    for (var i = 0; i < 28; i++) {
        let h = lattice_map(ro + rd * s, th, knot);
        if h < 0.001 { return 0.0; }
        res = min(res, 9.0 * h / s);
        s += clamp(h, 0.02, 0.4);
        if s > maxt { break; }
    }
    return clamp(res, 0.0, 1.0);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    // Beams 0.01..0.06 thick, Nodes 0.03..0.2, Glow 0..0.02, Light 0..8
    let th = 0.01 + u.p.x * 0.05;
    let knot = 0.03 + u.p.y * 0.17;
    let glow_amount = u.p.z * 0.02;
    let light = u.p.w * 8.0;
    let kick = u.q[0].x * 2.0;
    let base = mix(vec3f(1.0), vivid(0.1 + t * 0.01), u.q[0].y);

    // flying forward at a fixed pace, looking gently around
    let ro = vec3f(0.0, 0.0, t * 2.4);
    let yaw = 0.34 * sin(t * 0.29) + 0.16 * sin(t * 0.71 + 1.3);
    let pitch = 0.2 * sin(t * 0.23 + 2.1) + 0.11 * sin(t * 0.55);
    let fwd = normalize(vec3f(yaw, pitch, 1.0));
    let right = normalize(cross(vec3f(0.0, 1.0, 0.0), fwd));
    let up = cross(fwd, right);
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let rd = normalize(sp.x * right + sp.y * up + 0.3 * fwd);
    // the light circles the camera unseen (the source's orb, not drawn), so highlights wander over the metal
    let a = t * 0.5;
    let lamp = ro + right * 2.2 * cos(a) + up * 1.5 * sin(a) + fwd * (1.9 + 1.4 * sin(a));

    var d = 0.0;
    var glow = 0.0;
    var hit = 0.0;
    var hp = ro;
    for (var i = 0; i < 100; i++) {
        let p = ro + rd * d;
        let s = lattice_map(p, th, knot);
        glow += 0.013 / (0.006 + s * s);
        if s < 0.0018 { hit = 1.0; hp = p; break; }
        d += max(s, 0.018);
        if d > 95.0 { break; }
    }
    let fog = exp(-d * 0.075);
    var col = base * glow * glow_amount * fog;
    if hit > 0.5 {
        // metal: diffuse and a sharp glint from the light (shadowed), a fresnel sheen of the corridor (not)
        let d0 = lattice_map(hp, th, knot);
        let e = vec2f(0.005, 0.0);
        let n = normalize(vec3f(
            lattice_map(hp + e.xyy, th, knot) - d0,
            lattice_map(hp + e.yxy, th, knot) - d0,
            lattice_map(hp + e.yyx, th, knot) - d0,
        ));
        let to_lamp = lamp - hp;
        let ldir = normalize(to_lamp);
        let diff = max(dot(n, ldir), 0.0);
        let atten = 1.0 / (1.0 + dot(to_lamp, to_lamp) * 0.6);
        var ao = 0.0;
        var sca = 1.0;
        for (var k = 0; k < 3; k++) {
            let hd = 0.06 + 0.13 * f32(k);
            ao += (hd - lattice_map(hp + n * hd, th, knot)) * sca;
            sca *= 0.6;
        }
        ao = clamp(1.0 - 2.0 * ao, 0.0, 1.0);
        let sh = lattice_shadow(hp + n * 0.03, ldir, length(to_lamp) - 0.15, th, knot);
        let rr = reflect(rd, n);
        let fres = pow(1.0 - max(dot(n, -rd), 0.0), 4.0);
        let spec = pow(max(dot(n, normalize(ldir - rd)), 0.0), 48.0) * atten;
        let toward = max(dot(rr, ldir), 0.0);
        // reflections pointing down the corridor, towards its light, are brighter
        let env = mix(base * 0.5, vec3f(1.0), toward * toward) * (0.3 + 0.7 * max(rr.z, 0.0));
        let calm = 0.9 + 0.1 * sin(t * 0.9);
        let metal = base * (0.05 + 0.3 * diff * atten * sh) * ao + env * (0.2 + 0.8 * fres) * ao * calm
            + mix(base, vec3f(1.0), 0.7) * spec * 2.2 * sh;
        col += metal * fog;
    }
    // the bass lights the beams two to four units ahead, low on the left and right
    let ahead = dot(hp - ro, fwd);
    let band = smoothstep(1.2, 2.2, ahead) * (1.0 - smoothstep(3.2, 4.3, ahead));
    let sides = smoothstep(0.35, 0.95, abs(sp.x)) * smoothstep(0.05, -0.45, sp.y);
    col += mix(base, vec3f(1.0), 0.4) * hit * band * sides * (0.6 * u.audio.x + 0.15 * u.audio.y) * kick;
    // on every beat a flare races down the corridor along the beams, fading as it goes
    let phase = fract(u.beat);
    let dd = hp.z - ro.z - (2.5 + phase * 16.0);
    let pulse = kick * exp(-phase * 2.2) * exp(-dd * dd * 1.5);
    col += mix(base, vec3f(1.0), 0.85) * hit * pulse * 2.6;
    // shafts of light from the far end, cut into stripes by the beams in between
    var rays = 0.0;
    var rt = 0.5;
    var rstep = 0.35;
    for (var i = 0; i < 26; i++) {
        if rt > d { break; }
        let open = smoothstep(0.02, 0.15, lattice_map(ro + rd * rt, th, knot));
        rays += open * open * smoothstep(4.0, 30.0, rt) * rstep;
        rt += rstep;
        rstep *= 1.11;
    }
    // looking along one of the lattice's corridors gathers the shafts to its vanishing point
    let axis = max(max(abs(rd.x), abs(rd.y)), abs(rd.z));
    rays *= 0.22 * smoothstep(0.4, 0.88, axis);
    let end_glow = smoothstep(4.0, 32.0, d);
    col += mix(base, vec3f(1.0), 0.95) * (pow(end_glow, 1.25) + rays) * light;
    col += vec3f(glow * 0.001 * u.audio.z);
    // contrast, then a soft roll-off to white
    col = col * col * 1.5;
    return clamp(col / (1.0 + col), vec3f(0.0), vec3f(1.0));
}
