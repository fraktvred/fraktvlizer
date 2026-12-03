
// where the tunnel's middle is at frame `f` (counted from the start, so it never jumps), and
// which way it heads there
fn path(f: f32) -> vec2f { return vec2f(sin(f * 0.17) + 0.5 * sin(f * 0.071 + 1.3), cos(f * 0.13) + 0.5 * sin(f * 0.053)); }
fn heading(f: f32) -> vec2f {
    return vec2f(0.17 * cos(f * 0.17) + 0.0355 * cos(f * 0.071 + 1.3), -0.13 * sin(f * 0.13) + 0.0265 * cos(f * 0.053));
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    // Count and Sides glide: between two counts the frames spread, between two side counts the
    // shapes morph. Sides at its top is round; below it a polygon of 3 to 11 sides.
    let count = 8.0 + u.p.x * 24.0;
    let sides = 3.0 + u.p.w * 9.0;
    let eye = t * 2.0;
    let amount = vec2f(u.p.y, u.p.z) * 4.0;
    let here = path(eye);
    let ahead = heading(eye);
    var c = 0.0;
    // the farthest frame fades in, so one that `tunnel_frames` caps short of black does not pop
    let frames = tunnel_frames(count, u.q[0].z, u.q[0].w);
    // frame i is at `path(floor(eye) + 1 + i)`: path's four angles turned on from frame to frame (`spun`)
    let first = floor(eye) + 1.0;
    var wide = spin(first * 0.17);
    var wide_too = spin(first * 0.071 + 1.3);
    var high = spin(first * 0.13);
    var high_too = spin(first * 0.053);
    for (var i = 0.0; i < frames; i += 1.0) {
        let depth = i + 1.0 - fract(eye);
        let there = vec2f(wide.y + 0.5 * wide_too.y, high.x + 0.5 * high_too.y);
        wide = spun(wide, spin(0.17));
        wide_too = spun(wide_too, spin(0.071));
        high = spun(high, spin(0.13));
        high_too = spun(high_too, spin(0.053));
        // Hole: frames shrink onto the far end's edge, as in Tunnel frames
        let open = count / (16.0 * depth);
        let radius = open + tunnel_open(u.q[0].w);
        // the eye looks along the path, so near frames stay in the middle and far ones drift
        let q = p - amount * ((there - here) / depth - ahead);
        let w = open * (0.006 + u.q[0].x * 0.06);
        // `d` lies between |q| cos(pi / n) and |q| (round is |q|), so outside that band the stroke is 0
        let len = length(q);
        if (len * cos(3.1415927 / floor(max(min(sides, 11.0), 3.0))) > radius + w + 0.003 || len < radius - w - 0.003) { continue; }
        let d = mix(tunnel_shape(q, min(sides, 11.0)), len, clamp(sides - 11.0, 0.0, 1.0));
        let stroke = 1.0 - smoothstep(w, w + 0.003, abs(d - radius));
        c = max(c, stroke * min(frames - depth, 1.0) * tunnel_far(open, 0.03, 0.3, u.q[0].z, u.q[0].w));
    }
    return vec3f(c * (1.0 - u.q[0].y + u.q[0].y * exp(-fract(u.beat) * 5.0)));
}
