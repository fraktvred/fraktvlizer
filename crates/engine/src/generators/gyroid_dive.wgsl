fn gyroid_path(z: f32) -> vec2f { return vec2f(sin(z * 0.31) * 0.6, cos(z * 0.23) * 0.45); }
fn gyroid_map(p: vec3f, scale: f32, thick: f32) -> f32 {
    let q = p * scale;
    let wall = abs(dot(sin(q), cos(q.zxy))) / scale - thick;
    let tube = 0.9 - length(p.xy - gyroid_path(p.z));
    return max(wall * 0.6, tube);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let kick = u.p.z * exp(-fract(u.beat) * 4.0);
    let scale = mix(5.0, 1.8, u.p.x);
    let thick = mix(0.02, 0.2, u.p.y);
    let lurch = u.p.z * 0.6 * (floor(u.beat) + smoothstep(0.0, 0.4, fract(u.beat)));
    let z = t * 1.2 + lurch;
    let ro = vec3f(gyroid_path(z), z);
    let fw = normalize(vec3f(gyroid_path(z + 1.0), z + 1.0) - ro);
    let rt = normalize(cross(vec3f(0.0, 1.0, 0.0), fw));
    let up = cross(fw, rt);
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let rd = normalize(fw + (rt * sp.x + up * sp.y) * 1.1);
    var d = 0.0;
    var found = false;
    var steps = 0.0;
    for (var i = 0; i < 96; i++) {
        let s = gyroid_map(ro + rd * d, scale, thick);
        if s < 0.001 * (1.0 + d) { found = true; break; }
        d += s;
        steps += 1.0;
        if d > 14.0 { break; }
    }
    if !found { return vec3f(0.0); }
    let p = ro + rd * d;
    let e = vec2f(0.002, -0.002);
    let n = normalize(e.xyy * gyroid_map(p + e.xyy, scale, thick) + e.yyx * gyroid_map(p + e.yyx, scale, thick)
        + e.yxy * gyroid_map(p + e.yxy, scale, thick) + e.xxx * gyroid_map(p + e.xxx, scale, thick));
    let facing = max(dot(n, -rd), 0.0);
    // many steps means a crease the ray crept along: darken it like ambient occlusion
    let crease = 1.0 - steps / 96.0;
    let tint = mix(vec3f(1.0), vivid(p.z * 0.12 + facing * 0.3), u.p.w);
    return tint * (0.05 + 0.95 * facing * facing * facing) * crease * exp(-d * 0.3) * (1.0 + 0.7 * kick);
}
