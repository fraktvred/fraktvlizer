fn blob_smin(a: f32, b: f32, k: f32) -> f32 {
    let h = clamp(0.5 + 0.5 * (b - a) / k, 0.0, 1.0);
    return mix(b, a, h) - k * h * (1.0 - h);
}
// A ball rippled by crossing sine waves, melted together with six droplets circling inside it; `out` is how far
// from the middle the droplets ride (0.6 hides them in the ball, above 1.6 they come loose).
fn blob_map(p: vec3f, wobble: f32, out: f32, t: f32) -> f32 {
    let w1 = sin(3.0 * p.x + t * 1.1) * sin(3.0 * p.y + t * 1.3) * sin(3.0 * p.z + t * 0.9);
    let w2 = sin(5.0 * p.x - t * 1.7) * sin(5.0 * p.y + t * 0.8) * sin(5.0 * p.z - t * 1.4);
    var d = length(p) - 1.0 + wobble * (0.22 * w1 + 0.08 * w2);
    for (var i = 0; i < 6; i++) {
        let f = f32(i);
        let a = f * 1.0472 + t * 0.4;
        let dir = normalize(vec3f(cos(a), sin(a * 1.3 + f * 2.1) * 0.8, sin(a)));
        d = blob_smin(d, length(p - dir * out) - 0.28, 0.45);
    }
    return d;
}
// A dark studio for the chrome to mirror: soft light from above, a faint horizon, and bright strip lights round it.
fn blob_env(r: vec3f, shine: f32, colour: f32, t: f32) -> vec3f {
    let a = atan2(r.z, r.x);
    let top = pow(max(r.y, 0.0), 2.0) * 1.1;
    let horizon = exp(-abs(r.y) * 6.0) * 0.35 + 0.1;
    let strips = smoothstep(0.82, 0.96, cos(a * 3.0 + t * 0.3)) * smoothstep(0.6, 0.1, abs(r.y - 0.15));
    let tint = mix(vec3f(1.0), vivid(a * 0.159 + t * 0.01), colour);
    return vec3f(top + horizon) + tint * strips * (0.5 + 2.5 * shine);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let bass = u.audio.x;
    let wobble = u.p.x * (1.0 + 0.8 * bass);
    let kick = u.p.z * exp(-fract(u.beat) * 3.0);
    // the droplets snap out on the beat and drift back
    let out = 0.6 + u.p.y * 1.0 + kick * 0.9;
    let shine = u.p.w;
    let colour = u.q[0].x;

    let a = t * 0.15;
    let ro = vec3f(5.2 * sin(a), 0.8 * sin(t * 0.1), -5.2 * cos(a));
    let fwd = normalize(-ro);
    let right = normalize(cross(vec3f(0.0, 1.0, 0.0), fwd));
    let up = cross(fwd, right);
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let rd = normalize(sp.x * right + sp.y * up + 1.6 * fwd);

    var d = 2.0;
    var hit = false;
    for (var i = 0; i < 90; i++) {
        let s = blob_map(ro + rd * d, wobble, out, t);
        if s < 0.001 { hit = true; break; }
        d += s * 0.7;
        if d > 10.0 { break; }
    }
    if !hit { return vec3f(0.0); }
    let p = ro + rd * d;
    let e = vec2f(0.002, -0.002);
    let n = normalize(e.xyy * blob_map(p + e.xyy, wobble, out, t) + e.yyx * blob_map(p + e.yyx, wobble, out, t)
        + e.yxy * blob_map(p + e.yxy, wobble, out, t) + e.xxx * blob_map(p + e.xxx, wobble, out, t));
    let r = reflect(rd, n);
    let fres = 0.9 + 0.5 * pow(1.0 - max(dot(n, -rd), 0.0), 4.0);
    let col = blob_env(r, shine, colour, t) * fres * (1.0 + 0.6 * kick);
    return clamp(col, vec3f(0.0), vec3f(1.0));
}
