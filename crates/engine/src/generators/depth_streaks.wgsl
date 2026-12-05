// Dots on whoever the Kinect sees between Near and Far that follow the body as it moves, each drawn as a streak from
// where it was the frame before, so the dots themselves become lines when people dance and fade over Trail (user,
// 2026-12-04: "a lot of lines traced by points on a person"). Each dot has a home on the screen: where a body covers
// it a dot appears there. The depth says nothing of which point went where, so a dot keeps where the middle of the
// body around it lies (within Reach) and each step moves to where that middle is the same way off again: when the
// body moves, so do all the dots on it (user, 2026-12-05: with the edge search alone, 95 % stood still and the rest
// moved in clusters). A dot that ends up off the body looks for it within Reach. Now and then a dot goes back home,
// so they do not drift into heaps. `u.p` Near, Far, Trail, Size; `u.q[0]` Reach, Density, Kick, Colour; `u.q[1]`
// Fill, Mirror, People. A dot is two texels side by side: the even one its place and where it was when this frame's steps
// began (`particle_from`), the odd one the way from it to the middle of the body round it; a place below 0 is no dot.
fn hash(p: vec3f) -> f32 { var q = fract(p * 0.1031); q += dot(q, q.zyx + 31.32); return fract((q.x + q.y) * q.z); }
// As Depth coral's: the depth at `uv` as a share of the reach where a body stands there, else -1.
fn body_at(uv: vec2f) -> f32 {
    let d = depth_at(uv, u.q[1].x, u.q[1].y);
    let person = u.q[1].z < 0.5 || d.z > 0.5;
    return select(-1.0, d.x, d.y > 0.5 && d.x >= u.p.x && d.x <= u.p.y && person);
}
// Density, as Depth dust's `in_play`: a share of the dots from an eighth to all, about a third at 0.5 (at all of 65
// thousand the lines of a move merged into a white wash, 2026-12-04), spread evenly, so a fader brings dots in and out.
fn bayer2(c: vec2u) -> u32 { return ((c.x ^ c.y) << 1u) | c.y; }
fn in_play(id: vec2f) -> bool {
    let c = vec2u(id) % 4u;
    let order = f32(4u * bayer2(c & vec2u(1u)) + bayer2(c >> vec2u(1u)));
    return (order + hash(vec3f(id, 5.0))) / 16.0 < exp2(3.0 * u.q[0].y - 3.0);
}
const NONE: vec4f = vec4f(-1.0);
// Reach: screen heights round a dot it looks at, 0.04 to 0.2; a fast arm moves about 0.05 in one of the Kinect's frames
fn reach() -> f32 { return 0.04 + 0.16 * u.q[0].x; }
// The middle of the body within reach of `at`, counting only what is near `depth` (a share of the reach), so an arm in
// front of the chest or a dancer behind another counts apart; `at` itself where nothing is. 24 places in a sunflower,
// the same ones every time, so a body that stands still gives the same middle and its dots stay put.
fn middle(at: vec2f, depth: f32) -> vec2f {
    var sum = vec2f(0.0);
    var found = 0.0;
    for (var k = 0; k < 24; k++) {
        let a = f32(k) * 2.39996;
        let to = at + vec2f(cos(a) / u.aspect, sin(a)) * reach() * sqrt((f32(k) + 0.5) / 24.0);
        let d = body_at(to);
        // within 0.05 of the reach (30 cm of the 6 m), or anywhere on a body for a dot that has lost it
        if d >= 0.0 && (depth < 0.0 || abs(d - depth) < 0.05) {
            sum += to;
            found += 1.0;
        }
    }
    return select(at, sum / max(found, 1.0), found > 0.0);
}
// Off the body: the nearest ring of 4 within reach where it is, heading for the middle of what it found there.
fn search(at: vec2f, id: vec2f) -> vec2f {
    let turn = hash(vec3f(id, floor(u.time * 60.0) + 3.0)) * 6.2831853;
    for (var ring = 1; ring <= 4; ring++) {
        let r = reach() * f32(ring) / 4.0;
        var sum = vec2f(0.0);
        var first = vec2f(0.0);
        var found = 0;
        for (var k = 0; k < 12; k++) {
            let a = turn + f32(k) * 0.5235988;
            let to = at + vec2f(cos(a) / u.aspect, sin(a)) * r;
            if body_at(to) >= 0.0 {
                if found == 0 { first = to; }
                sum += to;
                found++;
            }
        }
        if found > 0 {
            // the middle of a ring's finds can fall between two arms, off the body: then the first find
            let mid = sum / f32(found);
            return select(first, mid, body_at(mid) >= 0.0);
        }
    }
    return vec2f(-1.0);
}
struct Next { dot: vec4f, way: vec4f }
fn next(id: vec2f, s: vec4f, way: vec2f) -> Next {
    let dt = 1.0 / 60.0;
    // where the line starts: the place at the first of this frame's steps (`u.mode` its number), so the frame's line
    // spans all of them however many there were
    let was = select(s.zw, s.xy, u.mode < 0.5);
    let home = (id + vec2f(hash(vec3f(id, 1.0)), hash(vec3f(id, 2.0)))) * texel();
    let home_depth = body_at(home);
    let gone = s.x < 0.0;
    // about every 4 seconds a dot goes home, without a line, if a body is there
    let homeward = hash(vec3f(id, floor(u.time * 60.0) + u.mode * 0.37)) < dt / 4.0;
    if home_depth >= 0.0 && (gone || homeward) {
        return Next(vec4f(home, home), vec4f(middle(home, home_depth) - home, 0.0, 0.0));
    }
    if gone { return Next(NONE, NONE); }
    // the place whose body middle lies `way` off again; each round closes most of the gap (all of it where the body
    // only slid), and 4 a step, two steps a Kinect frame, catch up with a fast move
    let depth = body_at(s.xy);
    var at = s.xy;
    for (var i = 0; i < 4; i++) {
        at = clamp(middle(at, depth) - way, vec2f(0.0), vec2f(1.0));
    }
    if body_at(at) < 0.0 { at = search(at, id); }
    if at.x < 0.0 { return Next(NONE, NONE); }
    // the way eased towards what it is now, as the body bends: taken whole, the camera's noise in the middle would walk
    // the dots of someone standing still about
    let way_now = mix(way, middle(at, body_at(at)) - at, 0.2);
    // Kick: on the beat each dot is thrown out from the middle of its body, up to 0.1 screen heights, and the next step's
    // rounds pull it back, so every kick draws a burst of lines (user, 2026-12-05: a flare alone barely showed)
    let out = select(vec2f(cos(hash(vec3f(id, 6.0)) * 6.2831853), sin(hash(vec3f(id, 6.0)) * 6.2831853)),
        -normalize(way_now * vec2f(u.aspect, 1.0)), length(way_now) > 1e-4);
    let thrown = out * vec2f(1.0 / u.aspect, 1.0) * 0.1 * u.q[0].z * exp(-fract(u.beat) * 6.0);
    return Next(vec4f(clamp(at + thrown, vec2f(0.0), vec2f(1.0)), was), vec4f(way_now, 0.0, 0.0));
}
fn sim(uv: vec2f) -> vec4f {
    let id = floor(uv / texel());
    // both texels of a dot work it out alike and each keeps its half
    let pair = vec2f(id.x - id.x % 2.0, id.y);
    if u.opacity < 0.5 || !in_play(pair) { return NONE; }
    let n = next(pair, state((pair + 0.5) * texel()), state((pair + vec2f(1.5, 0.5)) * texel()).xy);
    return select(n.dot, n.way, id.x - pair.x > 0.5);
}
// Where the dot's line starts: where it was when this frame's steps began.
fn particle_from(s: vec4f, i: u32) -> vec2f {
    return s.zw;
}
fn particle(s: vec4f, i: u32) -> Dot {
    let hue = vivid(hash(vec3f(f32(i), 4.0, 9.0)) * 0.3 + s.y * 0.5 + u.time * 0.02);
    // Kick: on the beat the dots and lines grow up to twice as thick and flare, dying away within the beat
    let kick = u.q[0].z * exp(-fract(u.beat) * 4.0);
    let colour = mix(vec3f(1.0), hue, u.q[0].w) * 0.5 * (1.0 + kick);
    let size = (0.0008 + 0.004 * u.p.w) * (1.0 + kick);
    // an odd texel is the other half of the dot before it (the state is an even number of texels wide)
    return Dot(s.xy, select(0.0, size, s.x >= 0.0 && s.z >= 0.0 && i % 2u == 0u), colour);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    // squared, as Depth dust's, so faint trails sink to black instead of a grey haze
    let lit = 1.0 - exp(-2.5 * dots(uv));
    return lit * lit;
}
