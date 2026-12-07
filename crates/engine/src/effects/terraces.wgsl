fn terraces_rot(v: vec2f, a: f32) -> vec2f {
    let c = cos(a);
    let s = sin(a);
    return vec2f(c * v.x + s * v.y, c * v.y - s * v.x);
}
// The picture cut into plates stacked like a contour model: plate k of n lies where the picture is bright
// enough for it, k / n of the height towards the camera.
fn fx(uv: vec2f) -> vec3f {
    let s = (uv - 0.5) * vec2f(u.aspect, -1.0);
    // 3 + floor(p * 21) steps
    let n = 3.0 + floor(u.p.x * 21.0);
    let kick = exp(-fract(u.beat) * 7.0);
    let height = u.p.y * 0.5 * (1.0 + 0.5 * kick * u.q[0].x);
    // Tilt leans the camera back; Sway swings it round the model and back every 16 beats
    let tilt = u.p.z;
    let yaw = u.p.w * 0.6 * sin(u.beat / in_bars(16.0) * 6.2831853);
    let rd0 = normalize(vec3f(s, 1.6));
    let ro_yz = terraces_rot(vec2f(0.0, -1.6), tilt);
    let rd_yz = terraces_rot(rd0.yz, tilt);
    let ro_xz = terraces_rot(vec2f(0.0, ro_yz.y), yaw);
    let rd_xz = terraces_rot(vec2f(rd0.x, rd_yz.y), yaw);
    let ro = vec3f(ro_xz.x, ro_yz.x, ro_xz.y);
    let rd = vec3f(rd_xz.x, rd_yz.x, rd_xz.y);
    var col = vec3f(0.0);
    var done = false;
    // From the top plate down to the floor. The walk reads the picture at every plate, which WGSL allows
    // only where every pixel takes the same steps: so the count comes from Steps alone, and a ray that has
    // met its plate walks on without looking.
    let count = i32(n) + 1;
    for (var i = 0; i < 25; i++) {
        if i >= count { break; }
        let k = n - f32(i);
        let at = ro + rd * ((-height * k / n - ro.z) / rd.z);
        let q = at.xy / vec2f(u.aspect, -1.0) + 0.5;
        let inside = q.x >= 0.0 && q.x <= 1.0 && q.y >= 0.0 && q.y <= 1.0;
        let colour = select(vec3f(0.0), src(clamp(q, vec2f(0.0), vec2f(1.0))), inside);
        // the brightest channel, not luma: a saturated blue or red is dark by luma and would stay on the floor
        let level = max(colour.r, max(colour.g, colour.b)) * n;
        if !done && level >= k - 0.5 {
            done = true;
            // a ray that comes to plate k under a higher plate went in through that plate's wall: dark.
            // Every other plate is a little darker, so the steps show on an even colour too.
            col = colour * select(0.8 + 0.2 * (k - 2.0 * floor(k * 0.5)), 0.3, level >= k + 0.5);
        }
    }
    return col;
}
