fn chains_hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn chains_rot(v: vec2f, a: f32) -> vec2f {
    let c = cos(a);
    let s = sin(a);
    return vec2f(c * v.x + s * v.y, c * v.y - s * v.x);
}
// A link of round wire, long along y, with a thorn `thorn` long out of each long side.
fn chains_link(p: vec3f, thorn: f32) -> f32 {
    let o = vec3f(p.x, max(abs(p.y) - 0.14, 0.0), p.z);
    let wire = length(vec2f(length(o.xy) - 0.19, o.z)) - 0.05;
    let q = vec2f(abs(p.x) - 0.23, length(p.yz));
    return min(wire, max((q.y - (thorn - q.x) * 0.3) * 0.95, -q.x - 0.02));
}
// Chains hanging one unit apart, a link every half unit and every other link turned a quarter, so each
// passes through the next. `run` is how far they have run, every other chain the other way.
fn chains_map(at: vec3f, t: f32, run: f32) -> f32 {
    let ix = floor(at.x + 0.5);
    var p = vec3f(at.x - ix, at.y, at.z);
    let way = select(-1.0, 1.0, ix - 2.0 * floor(ix * 0.5) < 0.5);
    // The run grows into the thousands, where a float steps by more than the march's hit distance: only its
    // fraction moves the point, and the whole links run so far go into sway and twist as a phase.
    // shortcut: the run wraps at 4096 links and sway and twist jump once then, after 45 minutes at the default Speed
    let slide = way * run + chains_hash(vec2f(ix, 2.0));
    let links = floor(slide);
    p.y += slide - links;
    p.z += 0.25 * u.q[0].x * sin((p.y + links) * 0.8 + t * 1.3 + ix);
    let xz = chains_rot(p.xz, (p.y + links) * u.p.y * 1.5 + ix);
    p = vec3f(xz.x, p.y, xz.y);
    let a = vec3f(p.x, fract(p.y) - 0.5, p.z);
    let b = vec3f(p.x, fract(p.y + 0.5) - 0.5, p.z);
    let thorn = u.q[0].y * 0.24;
    return min(chains_link(a, thorn), chains_link(b.zyx, thorn));
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let s = (uv - 0.5) * vec2f(u.aspect, -1.0);
    // Speed: turn_so_far(0.45 * (0.2 + 1.8 * u.p.z)) links' lengths a beat
    let rate = 0.45 * (0.2 + 1.8 * u.p.z);
    // Step moves the beat's share of the run into its first third: at 1 the chains stand, then jump
    let f = fract(u.beat);
    let run = turn_so_far(rate) + u.p.w * rate * (smoothstep(0.0, 0.35, f) - f);
    let back = 1.5 + u.p.x * 7.0;
    let ro = vec3f(0.0, 0.0, -back);
    let rd = normalize(vec3f(s, 1.8));
    // the chains hang within 0.75 of the plane z = 0, sway and thorns included
    var d = (back - 0.75) / rd.z;
    var hit = false;
    for (var i = 0; i < 70; i++) {
        let m = chains_map(ro + rd * d, t, run);
        if m < 0.002 { hit = true; break; }
        // twist and sway bend space, so the map's distances run long
        d += m * 0.7;
        if d * rd.z > back + 0.75 { break; }
    }
    if !hit { return vec3f(0.0); }
    let p = ro + rd * d;
    let e = vec2f(0.002, -0.002);
    let n = normalize(e.xyy * chains_map(p + e.xyy, t, run) + e.yyx * chains_map(p + e.yyx, t, run)
        + e.yxy * chains_map(p + e.yxy, t, run) + e.xxx * chains_map(p + e.xxx, t, run));
    // no fill light and no soft rim (user: the first version looked "too friendly"): steel is lit or it is
    // black, with a small hot glint
    let l = normalize(vec3f(-0.5, 0.7, -0.6));
    let diff = max(dot(n, l), 0.0);
    let v = diff * diff * 1.3 + 2.0 * pow(max(dot(reflect(rd, n), l), 0.0), 60.0);
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let tint = mix(vec3f(1.0), vivid(floor(p.x + 0.5) * 0.09 + u.q[0].z), smoothstep(0.0, 0.1, u.q[0].z));
    return (0.012 + v) * tint;
}
