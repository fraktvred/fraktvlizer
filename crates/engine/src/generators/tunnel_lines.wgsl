
fn gen(uv: vec2f, t: f32) -> vec3f {
    // Sides at its top is round; below it the walls are a polygon of 3 to 11 sides, which
    // changes the depth a pixel is at, so the dashes follow the walls. It glides: between two
    // counts (and from 11 to round) the walls morph.
    let sides = 3.0 + u.q[0].x * 9.0;
    let square = 1.0 - clamp(sides - 11.0, 0.0, 1.0);
    // Twist turns the walls with the lines on them: a line's angle moves by `depth * twist / 0.3`
    let twist = 0.6 * (u.p.z - 0.5);
    let at = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let p = tunnel_bent(at, tunnel_aim(u.q[1].y, u.q[1].z), min(sides, 11.0), square, twist, u.q[2].x);
    let len = max(length(p), 0.001);
    let angle = atan2(p.x, p.y) + 62.831853;
    let r = tunnel_hole(tunnel_ring(p, min(sides, 11.0), square, twist, u.q[2].x), u.q[2].x);
    let depth = 0.3 / r;
    let n = 4.0 + floor(u.p.x * 60.0 + 0.5);
    let gap = 6.2831853 / n;
    // Step rocks out on one beat and back on the next, as Tunnel frames does, so the lines
    // hold still between beats at any amount
    let ease = 1.0 - exp(-fract(u.beat) * 6.0);
    let odd = floor(u.beat) % 2.0;
    let turn = mix(1.0 - odd, odd, ease) * u.q[0].w * gap * 0.5;
    // Twist turns a line by its depth, not by time, so it never jumps while it moves
    // Spin: 1/8 to 1 line a beat either way, added up by the engine (`turn_rate` mirrors this),
    // counted in lines so each line keeps its dashes as it turns
    let spin = floor(u.q[1].x * 8.0 + 0.5) - 4.0;
    let spun = turn_so_far(sign(spin) * exp2(abs(spin) - 4.0));
    let lane = (angle + turn + depth * (u.p.z - 0.5) * 2.0) / gap + spun;
    let id = floor(lane + 0.5);
    let off = abs(fract(lane + 0.5) - 0.5) * gap;
    // the width is an angle, so a line narrows into the distance like the walls
    let w = gap * (0.02 + u.p.w * 0.3);
    let line = 1.0 - smoothstep(w, w + 0.0015 / len, off);
    // the lane number wraps at n, so the line on the seam straight down is one line
    let who = id - n * floor(id / n);
    let h = fract(sin(who * 12.9898 + 1.7) * 43758.5453);
    // depth falls as t grows at a fixed dash, so the dashes come out of the tunnel
    let s = fract(depth * 2.0 + t * 3.0 + h * u.q[0].y);
    let half = mix(0.04, 1.0, u.p.y) * 0.5;
    let e = clamp(0.0006 / (r * r), 0.005, half);
    var dash = 1.0 - smoothstep(half - e, half, abs(s - half));
    if (u.p.y >= 0.999) { dash = 1.0; }
    let kick = 1.0 - u.q[0].z + u.q[0].z * exp(-fract(u.beat) * 5.0);
    return vec3f(line * dash * kick * tunnel_far(r, 0.02, 0.3, u.q[1].w, u.q[2].x));
}
