fn pleats_rot(v: vec2f, a: f32) -> vec2f {
    let c = cos(a);
    let s = sin(a);
    return vec2f(c * v.x + s * v.y, c * v.y - s * v.x);
}
// The picture printed on a sheet folded like an accordion: a zigzag `amp` deep, with `folds` zigs to a unit.
// The camera stands where a flat sheet fills the frame exactly.
fn fx(uv: vec2f) -> vec3f {
    let s = (uv - 0.5) * vec2f(u.aspect, -1.0);
    // 3 + floor(p * 29) folds across the frame
    let folds = (3.0 + floor(u.p.x * 29.0)) / u.aspect;
    let kick = exp(-fract(u.beat) * 7.0);
    let amp = u.p.y * 1.5 / folds * (1.0 + kick * u.q[0].x);
    let slope = amp * 2.0 * folds;
    // Angle: 0 upright folds, 1 lying
    let turn = u.p.w * 1.5707963;
    // Sway: the camera swings round the sheet and back every 16 beats
    let yaw = u.p.z * 0.7 * sin(u.beat / in_bars(16.0) * 6.2831853);
    let ro_xz = pleats_rot(vec2f(0.0, -1.6), yaw);
    let rd0 = normalize(vec3f(s, 1.6));
    let rd_xz = pleats_rot(rd0.xz, yaw);
    let ro = vec3f(ro_xz.x, 0.0, ro_xz.y);
    let rd = vec3f(rd_xz.x, rd0.y, rd_xz.y);
    // from where the ray meets the folds' front edges
    var t = (-amp * 0.5 - ro.z) / rd.z;
    var p = ro + rd * t;
    for (var i = 0; i < 64; i++) {
        p = ro + rd * t;
        let gap = amp * (abs(fract(pleats_rot(p.xy, turn).x * folds) - 0.5) * 2.0 - 0.5) - p.z;
        if gap < 0.0005 { break; }
        // the zigzag's faces lean, so the gap along z runs longer than the distance to them
        t += gap / sqrt(1.0 + slope * slope) * 0.8;
    }
    // one side of every fold in the dark, faded in with Depth so a flat sheet is the picture as it was
    let dark = select(0.0, 1.0, fract(pleats_rot(p.xy, turn).x * folds) < 0.5);
    let fold = clamp(slope / 0.6, 0.0, 1.0);
    let shade = mix(1.0, 0.28, dark * fold);
    let q = p.xy / vec2f(u.aspect, -1.0) + 0.5;
    let inside = q.x >= 0.0 && q.x <= 1.0 && q.y >= 0.0 && q.y <= 1.0;
    return select(vec3f(0.0), src(q) * shade + 0.04 * fold * shade, inside);
}
