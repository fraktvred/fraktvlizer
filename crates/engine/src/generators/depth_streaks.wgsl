// Dots on whoever the Kinect sees between Near and Far that follow the body as it moves, each drawn as a streak from
// where it was the frame before, so the dots themselves become lines when people dance and fade over Trail (user,
// 2026-12-04: "a lot of lines traced by points on a person"). One particle a texel with a home on the screen: where a
// body covers its home a dot appears there; a dot the body has moved off looks for the body within Reach and jumps
// there, drawing its line. The depth says nothing of which point went where, so this is a search, not tracking: dots
// inside a body that stays under them stand still, the ones it uncovers follow its edge. Now and then a dot goes back
// home, so they do not all pile up on the edges. `u.p` Near, Far, Trail, Size; `u.q[0]` Reach, Density, Colour, Fill;
// `u.q[1]` Mirror, People. The state is the dot's place and where it was when this frame's steps began
// (`particle_from`); a place below 0 is no dot.
fn hash(p: vec3f) -> f32 { var q = fract(p * 0.1031); q += dot(q, q.zyx + 31.32); return fract((q.x + q.y) * q.z); }
// As Depth coral's: the depth at `uv` as a share of the reach where a body stands there, else -1.
fn body_at(uv: vec2f) -> f32 {
    let d = depth_at(uv, u.q[0].w, u.q[1].x);
    let person = u.q[1].y < 0.5 || d.z > 0.5;
    return select(-1.0, d.x, d.y > 0.5 && d.x >= u.p.x && d.x <= u.p.y && person);
}
// Density, as Depth dust's `in_play`: a share of the dots from a sixteenth to all, a quarter at 0.5 (at all of them
// the lines of a move merged into a white wash, 2026-12-04), spread evenly, so a fader on it brings dots in and out.
fn bayer2(c: vec2u) -> u32 { return ((c.x ^ c.y) << 1u) | c.y; }
fn in_play(id: vec2f) -> bool {
    let c = vec2u(id) % 4u;
    let order = f32(4u * bayer2(c & vec2u(1u)) + bayer2(c >> vec2u(1u)));
    return (order + hash(vec3f(id, 5.0))) / 16.0 < exp2(4.0 * u.q[0].y - 4.0);
}
const NONE: vec4f = vec4f(-1.0);
fn sim(uv: vec2f) -> vec4f {
    let dt = 1.0 / 60.0;
    let id = floor(uv / texel());
    if u.opacity < 0.5 || !in_play(id) { return NONE; }
    let s = state(uv);
    // where the line starts: the place at the first of this frame's steps (`u.mode` its number), so the frame's line
    // spans all of them however many there were
    let was = select(s.zw, s.xy, u.mode < 0.5);
    let home = (id + vec2f(hash(vec3f(id, 1.0)), hash(vec3f(id, 2.0)))) * texel();
    let home_kept = body_at(home) >= 0.0;
    let gone = s.x < 0.0;
    // about every 2 seconds a dot goes home, without a line, if a body is there
    let homeward = hash(vec3f(id, floor(u.time * 60.0) + u.mode * 0.37)) < dt / 2.0;
    if home_kept && (gone || homeward) { return vec4f(home, home); }
    if gone { return NONE; }
    if body_at(s.xy) >= 0.0 { return vec4f(s.xy, was); }
    // off the body: the nearest ring of 4 within Reach (screen heights a step; 0.02 to 0.14, a fast arm moves about
    // 0.05 in one of the Kinect's frames) where it is, heading for the middle of what it found there
    let reach = 0.02 + 0.12 * u.q[0].x;
    let turn = hash(vec3f(id, floor(u.time * 60.0) + 3.0)) * 6.2831853;
    for (var ring = 1; ring <= 4; ring++) {
        let r = reach * f32(ring) / 4.0;
        var sum = vec2f(0.0);
        var first = vec2f(0.0);
        var found = 0;
        for (var k = 0; k < 12; k++) {
            let a = turn + f32(k) * 0.5235988;
            let to = s.xy + vec2f(cos(a) / u.aspect, sin(a)) * r;
            if body_at(to) >= 0.0 {
                if found == 0 { first = to; }
                sum += to;
                found++;
            }
        }
        if found > 0 {
            // the middle of a ring's finds can fall between two arms, off the body: then the first find
            let middle = sum / f32(found);
            return vec4f(select(first, middle, body_at(middle) >= 0.0), was);
        }
    }
    return NONE;
}
// Where the dot's line starts: where it was when this frame's steps began.
fn particle_from(s: vec4f, i: u32) -> vec2f {
    return s.zw;
}
fn particle(s: vec4f, i: u32) -> Dot {
    let hue = vivid(hash(vec3f(f32(i), 4.0, 9.0)) * 0.3 + s.y * 0.5 + u.time * 0.02);
    let colour = mix(vec3f(1.0), hue, u.q[0].z) * 0.5;
    return Dot(s.xy, select(0.0, 0.0008 + 0.004 * u.p.w, s.x >= 0.0 && s.z >= 0.0), colour);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    // squared, as Depth dust's, so faint trails sink to black instead of a grey haze
    let lit = 1.0 - exp(-2.5 * dots(uv));
    return lit * lit;
}
