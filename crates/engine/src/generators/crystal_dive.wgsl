fn hash3(c: vec3f) -> vec3f {
    return fract(sin(vec3f(dot(c, vec3f(127.1, 311.7, 74.7)), dot(c, vec3f(269.5, 183.3, 246.1)),
        dot(c, vec3f(113.5, 271.9, 124.6)))) * 43758.5453);
}
fn turned(p: vec3f, t: f32) -> vec3f {
    let h = hash3(floor(p));
    let axis = normalize(h - 0.5 + vec3f(0.001));
    let ang = t * 0.5 + h.x * 6.2831853;
    let q = fract(p) - 0.5;
    let c = cos(ang);
    return q * c + cross(axis, q) * sin(ang) + axis * dot(axis, q) * (1.0 - c);
}
fn crystal(q: vec3f, kind: f32, r: f32) -> f32 {
    let a = abs(q);
    if kind < 0.5 { return (a.x + a.y + a.z - r) * 0.57735; }
    if kind < 1.5 {
        let b = a - vec3f(r * 0.57735);
        return length(max(b, vec3f(0.0))) + min(max(b.x, max(b.y, b.z)), 0.0);
    }
    return (a.x + a.z + 0.5 * a.y - 0.5 * r) * 0.6667;
}
fn sky(dir: vec3f, tint: f32) -> vec3f {
    let ca = mix(vec3f(1.0), vec3f(1.0, 0.05, 0.55), tint);
    let cb = mix(vec3f(0.8), vec3f(0.0, 0.7, 1.0), tint);
    return ca * pow(max(dot(dir, normalize(vec3f(0.6, 0.5, 1.0))), 0.0), 6.0)
        + cb * pow(max(dot(dir, normalize(vec3f(-0.7, -0.3, 0.8))), 0.0), 4.0) + vec3f(0.02);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let kind = floor(u.p.x * 2.0 + 0.5);
    // at most 0.45 from the cell's middle, so a crystal never reaches the channel or a neighbour
    let r = 0.2 + 0.25 * u.p.y;
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let roll = t * 0.05;
    let cr = vec2f(cos(roll), sin(roll));
    let rd = normalize(vec3f(vec2f(sp.x * cr.x - sp.y * cr.y, sp.x * cr.y + sp.y * cr.x) * 1.2, 1.0));
    let lurch = u.p.z * 0.5 * (floor(u.beat) + smoothstep(0.0, 0.4, fract(u.beat)));
    let ro = vec3f(0.0, 0.0, t * 1.0 + lurch);
    let inv = 1.0 / max(abs(rd), vec3f(1e-4));
    var d = 0.0;
    var found = false;
    for (var i = 0; i < 100; i++) {
        let p = ro + rd * d;
        // the crystal's bounding sphere first: the hash and the turn only near it
        var s = length(fract(p) - 0.5) - r;
        if s < 0.05 {
            s = crystal(turned(p, t), kind, r);
            if s < 0.001 * (1.0 + d) { found = true; break; }
        }
        let f = fract(p);
        let exit = min(min(select(f.x, 1.0 - f.x, rd.x > 0.0) * inv.x, select(f.y, 1.0 - f.y, rd.y > 0.0) * inv.y),
            select(f.z, 1.0 - f.z, rd.z > 0.0) * inv.z);
        d += min(s, exit + 0.05);
        if d > 22.0 { break; }
    }
    if !found { return vec3f(0.0); }
    let p = ro + rd * d;
    let e = vec2f(0.001, -0.001);
    let n = normalize(e.xyy * crystal(turned(p + e.xyy, t), kind, r) + e.yyx * crystal(turned(p + e.yyx, t), kind, r)
        + e.yxy * crystal(turned(p + e.yxy, t), kind, r) + e.xxx * crystal(turned(p + e.xxx, t), kind, r));
    let facing = max(dot(n, -rd), 0.0);
    let fres = 0.08 + 0.92 * pow(1.0 - facing, 3.0);
    let inside = sky(refract(rd, n, 0.67), u.p.w) * 0.8;
    var c = mix(inside, sky(reflect(rd, n), u.p.w), fres);
    // edges: where an octahedron's or shard's coordinate nears 0, where a cube's middle one nears its half size
    let a = abs(turned(p, t));
    let lo = min(a.x, min(a.y, a.z));
    let mid = a.x + a.y + a.z - lo - max(a.x, max(a.y, a.z));
    let edge = select(smoothstep(0.012, 0.0, lo), smoothstep(0.012, 0.0, r * 0.57735 - mid), kind > 0.5 && kind < 1.5);
    c += vec3f(edge * (0.35 + 1.5 * u.p.z * exp(-fract(u.beat) * 6.0) + 0.3 * u.audio.x));
    return c * exp(-d * 0.22);
}
