// What Chrome loop, Chrome ribbons and Glass halo share, joined in before each one's own file, which defines
// `chrome_map`, the distance to its shape.
fn chrome_rot(v: vec2f, a: f32) -> vec2f {
    let c = cos(a);
    let s = sin(a);
    return vec2f(c * v.x + s * v.y, c * v.y - s * v.x);
}
// a rounded rectangle: at its thinnest a lens, which is what makes a band read as silk
fn chrome_rbox(q: vec2f, b: vec2f) -> f32 {
    let r = min(b.x, b.y) * 0.9;
    let d = abs(q) - b + r;
    return length(max(d, vec2f(0.0))) + min(max(d.x, d.y), 0.0) - r;
}
// The floaty pose: tipped towards the camera, turned by `spin`, rocking slowly.
fn chrome_pose(at: vec3f, spin: f32) -> vec3f {
    let t = u.time;
    let yz = chrome_rot(at.yz, 0.55 + 0.12 * sin(t * 0.37));
    let xz = chrome_rot(vec2f(at.x, yz.y), spin);
    let p = vec3f(xz.x, yz.x, xz.y);
    let xy = chrome_rot(p.xy, 0.22 * sin(t * 0.29));
    return vec3f(xy, p.z);
}
// `a` wrapped into -π..π
fn chrome_wrap(a: f32) -> f32 { return a - 6.2831853 * floor((a + 3.14159265) / 6.2831853); }
// The kick's kink at angle `a` round a loop: on each beat a knot of twist shoots round from a new place, slowing
// and fading; it turns the band and lets it go again, so nothing is left changed behind it (0 at rest, 1 at its peak).
fn chrome_kink(a: f32) -> f32 {
    let f = fract(u.beat);
    let start = fract(floor(u.beat) * 0.381966) * 6.2831853;
    let front = start +(1.0 - (1.0 - f) * (1.0 - f)) * 6.2831853;
    let da = chrome_wrap(a - front);
    return exp(-da * da * 2.5) * pow(1.0 - f, 1.2);
}
// A closed band round y: radius `radius`, half size `b` (across the ring, thickness), `twist` in half turns over the
// loop, `saddle` lifts it in two lobes, `wob` runs a wave round it, `kink` is how hard the kick wrings it. The warp
// stretches space, so the distance is shortened.
fn chrome_band(p: vec3f, radius: f32, b: vec2f, twist: f32, saddle: f32, wob: f32, kink: f32) -> f32 {
    let t = u.time;
    let a = atan2(p.z, p.x);
    let k = kink * chrome_kink(a);
    let rr = radius * (1.0 + wob * sin(a * 3.0 + t * 1.3) + 0.08 * k);
    let q = vec2f(length(p.xz) - rr, p.y - radius * saddle * sin(2.0 * a + t * 0.31) - 0.25 * k);
    return chrome_rbox(chrome_rot(q, a * twist * 0.5 + k * 3.6), b) * 0.6;
}
// From `ro` along `rd`, starting `near` along it: how far to the shape, or -1 for none.
fn chrome_trace(ro: vec3f, rd: vec3f, near: f32) -> f32 {
    var t = near;
    for (var i = 0; i < 140; i++) {
        let d = chrome_map(ro + rd * t);
        if d < 0.0012 { return t; }
        t += d;
        if t > 14.0 { break; }
    }
    return -1.0;
}
fn chrome_normal(p: vec3f) -> vec3f {
    let e = vec2f(0.0015, 0.0);
    return normalize(vec3f(chrome_map(p + e.xyy) - chrome_map(p - e.xyy), chrome_map(p + e.yxy) - chrome_map(p - e.yxy),
        chrome_map(p + e.yyx) - chrome_map(p - e.yyx)));
}
// A dark studio of long soft boxes: thin bright bars are what streak across a curved mirror.
fn chrome_env(d: vec3f) -> f32 {
    let az = atan2(d.z, d.x);
    let up = smoothstep(-0.15, 0.9, d.y);
    var c = 0.03 + 0.45 * up * up + 0.12 * (0.5 + 0.5 * sin(az + 1.2));
    c += 2.6 * pow(max(0.0, sin(az * 2.0 + d.y * 3.0 + 0.6)), 10.0) * smoothstep(-0.3, 0.4, d.y);
    c += 1.8 * smoothstep(0.6, 0.95, d.y);
    c += 0.9 * pow(max(0.0, sin(az * 5.0 - d.y * 7.0 + u.time * 0.12)), 18.0);
    c += 0.3 * smoothstep(0.02, -0.08, d.y) * pow(max(0.0, cos(az)), 6.0);
    return c;
}
// The mirror direction, each channel bent a little apart towards the edges: Prism's fringe.
fn chrome_shine(p: vec3f, rd: vec3f, prism: f32) -> vec3f {
    let n = chrome_normal(p);
    let r = reflect(rd, n);
    let f = 1.0 - max(dot(-rd, n), 0.0);
    let k = prism * 0.45 * f * f * f;
    let c = vec3f(chrome_env(normalize(r + n * k)), chrome_env(r), chrome_env(normalize(r - n * k)));
    return c * mix(0.6, 1.0, f);
}
fn chrome_tone(c: vec3f) -> vec3f { return 1.0 - exp(-c * 1.2); }
// x across, y up, looking down z from (0, 0, -5)
fn chrome_ray(uv: vec2f) -> vec3f { return normalize(vec3f((uv - 0.5) * vec2f(u.aspect, -1.0), 1.7)); }
// Colour 0 is white; it fades in over the first tenth, then runs a vivid hue through the streaks by their brightness.
fn chrome_paint(c: vec3f, colour: f32) -> vec3f {
    let l = dot(c, vec3f(0.2126, 0.7152, 0.0722));
    return c * mix(vec3f(1.0), vivid(l * 0.6 + 0.1 + colour), smoothstep(0.0, 0.1, colour));
}
