fn reeded_hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn fx(uv: vec2f) -> vec3f {
    // 6 + floor(p * 58) ribs across
    let n = 6.0 + floor(u.p.x * 58.0);
    // Bend 0.5 is flat glass; either side each rib bends its strip the other way
    let bend = u.p.y * 2.0 - 1.0;
    // Angle: 0 upright ribs, 1 lying across
    let ang = u.p.z * 1.5707963;
    let d = vec2f(cos(ang), sin(ang));
    let c = (uv - 0.5) * vec2f(u.aspect, 1.0);
    // Drift: half a rib along on every beat, eased over its first 30%
    let drift = u.q[0].x * (floor(u.beat) + smoothstep(0.0, 0.3, fract(u.beat))) * 0.5;
    let f = fract(dot(c, d) * n / u.aspect + drift) - 0.5;
    // each rib a cylinder lens: the picture under it shifted by how far across the rib the pixel lies
    let seen = (c + d * f * (u.aspect / n) * bend * 2.5) / vec2f(u.aspect, 1.0) + 0.5;
    // Frost: four reads scattered by a hash of uv, fixed in time so the frost never crawls
    var col = vec3f(0.0);
    for (var i = 0; i < 4; i++) {
        let j = vec2f(reeded_hash(uv * 4096.0 + f32(i) * 3.7), reeded_hash(uv * 4096.0 + f32(i) * 3.7 + 19.19)) - 0.5;
        col = col + src(seen + j * u.p.w * 0.014);
    }
    col = col * 0.25;
    // darker towards a rib's sides, a thin shine where two ribs meet, both only where the glass bends
    let shade = 1.0 - 0.4 * abs(bend) * f * f * 4.0;
    let shine = smoothstep(0.4, 0.5, abs(f)) * 0.14 * abs(bend);
    return min(col * shade + shine, max(vec3f(1.0), col));
}
