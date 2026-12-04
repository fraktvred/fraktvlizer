// kept where the depth camera measured something between Near and Far, fading in over Softness at both ends, and
// with People on only where the people finder found a person
fn key(uv: vec2f) -> f32 {
    let d = depth_at(uv, u.p.w, u.q[0].x);
    // up to a tenth of the depth's reach (0.6 m) each side
    let soft = u.p.z * 0.1 + 0.002;
    let kept = smoothstep(u.p.x - soft, u.p.x + soft, d.x) * (1.0 - smoothstep(u.p.y - soft, u.p.y + soft, d.x));
    let person = u.q[0].y < 0.5 || d.z > 0.5;
    return select(0.0, kept, d.y > 0.5 && person);
}
fn fx(uv: vec2f) -> vec3f { return src(uv); }
