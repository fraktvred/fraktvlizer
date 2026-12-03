fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    // Count and Sides glide: between two counts the frames spread, between two side counts the
    // shapes morph
    let count = 8.0 + u.p.x * 24.0;
    let sides = 3.0 + u.p.z * 9.0;
    let sector = 6.2831853 / sides;
    let aim = tunnel_aim(u.q[0].z, u.q[0].w);
    // Step: the whole tunnel turns out on one beat and back on the next, so it holds still
    // between beats at any amount (a turn that kept adding up would jump with the slider)
    let ease = 1.0 - exp(-fract(u.beat) * 6.0);
    let odd = floor(u.beat) % 2.0;
    let turn = mix(1.0 - odd, odd, ease) * u.q[0].y * sector * 0.5;
    var c = 0.0;
    // the farthest frame fades in, so one that `tunnel_frames` caps short of black does not pop
    let frames = tunnel_frames(count, u.q[1].x, u.q[1].y);
    for (var i = 0.0; i < frames; i += 1.0) {
        let depth = i + 1.0 - fract(t * 2.0);
        // Hole: frames shrink onto the far end's edge, not into a point; the stroke still thins with depth
        let open = count / (16.0 * depth);
        let radius = open + tunnel_open(u.q[1].y);
        // a frame is drawn round its own middle, so Bend and Lift need no search here
        let f = p - tunnel_middle(radius, aim);
        let w = open * (0.006 + u.p.w * 0.06);
        // `tunnel_shape` lies between |f| cos(pi / n) and |f|, so outside that band the stroke is 0:
        // only a frame or two reach a pixel, however many are drawn
        let len = length(f);
        if (len * cos(3.1415927 / floor(max(sides, 3.0))) > radius + w + 0.003 || len < radius - w - 0.003) { continue; }
        // Twist turns a frame by its depth, not by which frame it is: it straightens as it nears
        let spin = turn + depth * u.p.y * 0.3;
        let g = vec2f(f.x * cos(spin) + f.y * sin(spin), f.y * cos(spin) - f.x * sin(spin));
        let stroke = 1.0 - smoothstep(w, w + 0.003, abs(tunnel_shape(g, sides) - radius));
        c = max(c, stroke * min(frames - depth, 1.0) * tunnel_far(open, 0.03, 0.3, u.q[1].x, u.q[1].y));
    }
    return vec3f(c * (1.0 - u.q[0].x + u.q[0].x * exp(-fract(u.beat) * 5.0)));
}
