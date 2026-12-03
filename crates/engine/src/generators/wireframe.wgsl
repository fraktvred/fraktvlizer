
// corner `i` of solid `kind` (cube, octahedron, icosahedron, tesseract), unturned
fn corner(kind: i32, i: i32) -> vec4f {
    if kind == 0 || kind == 3 {
        return vec4f(f32(i & 1), f32((i >> 1u) & 1), f32((i >> 2u) & 1), f32((i >> 3u) & 1)) * 2.0 - 1.0;
    }
    if kind == 1 { var v = vec4f(0.0); v[i / 2] = f32(i % 2) * 2.0 - 1.0; return v; }
    let a = vec3f(0.0, f32(i & 1) * -2.0 + 1.0, (f32((i >> 1u) & 1) * -2.0 + 1.0) * 1.618034);
    let p = i / 4;
    if p == 1 { return vec4f(a.zxy, 0.0); }
    if p == 2 { return vec4f(a.yzx, 0.0); }
    return vec4f(a, 0.0);
}
fn turn(a: f32) -> mat2x2f { return mat2x2f(cos(a), sin(a), -sin(a), cos(a)); }
// a corner turned and seen in perspective: x and y on screen, z its depth for shading
fn place(v0: vec4f, four: bool, xw: mat2x2f, zw: mat2x2f, xz: mat2x2f, yz: mat2x2f, scale: f32) -> vec3f {
    var v = v0;
    if four {
        let a = xw * v.xw;
        let b = zw * vec2f(v.z, a.y);
        v = vec4f(vec3f(a.x, v.y, b.x) * 1.6 / (3.0 - b.y), 0.0);
    }
    let c = xz * v.xz;
    let d = yz * vec2f(v.y, c.y);
    let z = d.y * scale;
    return vec3f(vec2f(c.x, d.x) * scale * 3.0 / (3.0 + z), z);
}
fn segment(p: vec2f, a: vec3f, b: vec3f, w: f32, scale: f32) -> f32 {
    let ab = b.xy - a.xy;
    let h = clamp(dot(p - a.xy, ab) / max(dot(ab, ab), 1e-6), 0.0, 1.0);
    let dist = length(p - a.xy - ab * h);
    // nearer edges are brighter
    let depth = mix(a.z, b.z, h) / max(scale, 1e-4);
    return (1.0 - smoothstep(w, w + 0.002, dist)) * (0.75 - 0.25 * depth);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let kind = i32(floor(u.p.x * 3.0 + 0.5));
    // corners, the squared length of an edge, and the size that puts the corners on a unit sphere
    var n = 8;
    var edge = 4.0;
    var unit = 0.57735;
    if kind == 1 { n = 6; edge = 2.0; unit = 1.0; }
    if kind == 2 { n = 12; edge = 4.0; unit = 0.525731; }
    if kind == 3 { n = 16; edge = 4.0; unit = 0.75; }
    let scale = (0.1 + u.p.y * 0.3) * unit * (1.0 + u.q[0].x * 0.25 * exp(-fract(u.beat) * 5.0));
    // corners are at most 1.9 scales out (the icosahedron's; the tesseract's 1.43 after its 4D
    // perspective), and the 3D perspective brings them at most 15 % nearer
    if length(p) > scale * 2.2 + 0.02 { return vec3f(0.0); }
    let w = 0.001 + u.p.z * 0.008;
    let four = kind == 3;
    let xw = turn(t * 0.43);
    let zw = turn(t * 0.29);
    let xz = turn(t * 0.37);
    let yz = turn(t * 0.23 + u.p.w * 1.5);
    var at: array<vec3f, 16>;
    var low = vec2f(9.0);
    var high = vec2f(-9.0);
    for (var i = 0; i < n; i++) {
        at[i] = place(corner(kind, i), four, xw, zw, xz, yz, scale);
        low = min(low, at[i].xy);
        high = max(high, at[i].xy);
    }
    // the edges are inside the corners' box: most of the circle above is not
    if any(p < low - w - 0.003) || any(p > high + w + 0.003) { return vec3f(0.0); }
    var c = 0.0;
    for (var i = 0; i < n; i++) {
        if kind == 0 || kind == 3 {
            for (var k = 0u; k < 4u; k++) {
                let bit = 1 << k;
                if bit >= n || (i & bit) != 0 { continue; }
                c = max(c, segment(p, at[i], at[i | bit], w, scale));
            }
        } else {
            let ci = corner(kind, i);
            for (var j = i + 1; j < n; j++) {
                let d = corner(kind, j) - ci;
                if abs(dot(d, d) - edge) > 0.01 { continue; }
                c = max(c, segment(p, at[i], at[j], w, scale));
            }
        }
    }
    return vec3f(c);
}
