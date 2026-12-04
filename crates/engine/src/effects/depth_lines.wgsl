// Lines where the Kinect's depth crosses each step of Spacing between Near and Far, a contour map that wraps round
// the bodies, in the colours of the picture below; black elsewhere. `u.p` Near, Far, Spacing, Width; `u.q[0]` Scroll,
// Fill, Mirror, People.
fn fx(uv: vec2f) -> vec3f {
    let d = depth_at(uv, u.q[0].y, u.q[0].z);
    let person = u.q[0].w < 0.5 || d.z > 0.5;
    let kept = d.y > 0.5 && d.x >= u.p.x && d.x <= u.p.y && person;
    // a step from 0.3 % to 8 % of the depth's reach (about 2 cm to half a metre); squared, so the fine end has room
    let spacing = 0.003 + 0.08 * u.p.z * u.p.z;
    // Scroll 1 moves the lines one step a beat, away from the camera
    let phase = d.x / spacing - u.beat * u.q[0].x;
    let off = min(fract(phase), 1.0 - fract(phase));
    let half = 0.02 + 0.2 * u.p.w;
    let line = 1.0 - smoothstep(half, half + 0.04, off);
    return select(vec3f(0.0), src(uv) * line, kept);
}
