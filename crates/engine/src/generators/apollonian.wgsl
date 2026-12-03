fn apollo_path(z: f32) -> vec2f { return vec2f(sin(z * 0.37) * 0.35, cos(z * 0.29) * 0.3); }
fn apollo_map(p: vec3f, shape: f32, tube: f32) -> vec2f {
    var q = p;
    var scale = 1.0;
    var trap = 100.0;
    for (var i = 0; i < 8; i++) {
        q = q - 2.0 * floor(0.5 * q + 0.5);
        let r2 = max(dot(q, q), 1e-6);
        trap = min(trap, r2);
        let k = shape / r2;
        q *= k;
        scale *= k;
    }
    let solid = 0.25 * abs(q.y) / scale;
    return vec2f(max(solid, tube - length(p.xy - apollo_path(p.z))), trap);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let kick = u.p.z * exp(-fract(u.beat) * 5.0);
    let shape = 1.0 + 0.3 * u.p.x;
    let tube = 0.12 + 0.3 * u.p.y;
    let lurch = u.p.z * 0.3 * (floor(u.beat) + smoothstep(0.0, 0.4, fract(u.beat)));
    let z = t * 0.4 + lurch;
    let ro = vec3f(apollo_path(z), z);
    let fw = normalize(vec3f(apollo_path(z + 0.5), z + 0.5) - ro);
    let rt = normalize(cross(vec3f(0.0, 1.0, 0.0), fw));
    let up = cross(fw, rt);
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let rd = normalize(fw + (rt * sp.x + up * sp.y) * 1.2);
    var d = 0.0;
    var found = false;
    var steps = 0.0;
    // past 72 steps a point was under an eighth as bright (`ao`): left black
    for (var i = 0; i < 72; i++) {
        let near = apollo_map(ro + rd * d, shape, tube).x;
        if near < 0.0004 + 0.0011 * d { found = true; break; }
        d += near;
        steps += 1.0;
        if d > 8.0 { break; }
    }
    if !found { return vec3f(0.0); }
    let p = ro + rd * d;
    // the trap only colours the point met: worked out there, not on every step
    let hit = apollo_map(p, shape, tube);
    let e = vec2f(0.0007, -0.0007);
    let n = normalize(e.xyy * apollo_map(p + e.xyy, shape, tube).x + e.yyx * apollo_map(p + e.yyx, shape, tube).x
        + e.yxy * apollo_map(p + e.yxy, shape, tube).x + e.xxx * apollo_map(p + e.xxx, shape, tube).x);
    let ao = 1.0 - steps / 110.0;
    let lit = 0.04 + 0.96 * max(dot(n, -rd), 0.0);
    let spec = pow(max(dot(reflect(rd, n), -rd), 0.0), 16.0);
    let tint = mix(vec3f(1.0), vivid(sqrt(hit.y) * 0.6), u.p.w);
    return (tint * lit * ao * ao + 0.25 * spec) * exp(-d * 0.45) * (1.0 + 0.7 * kick);
}
