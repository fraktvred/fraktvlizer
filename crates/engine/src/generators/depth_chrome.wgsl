// A chrome skin on whoever the Kinect sees between Near and Far, liquid metal as the T-1000's (user, 2026-12-05): the
// body's depth, rounded off towards its outline, is a mirror's surface, and each pixel shows what it would reflect of a
// studio round it (a bright sky, a dark floor, a hard horizon, softboxes that Spin turns round). `u.p` Near, Far,
// Smooth, Shine; `u.q[0]` Spin, Kick, Colour, Fill; `u.q[1]` Mirror, People. The step only keeps the body, since the
// picture pass binds no depth: x the depth (0 at Near, 1 at Far), y 1 on a body and 0 off it, eased against the
// camera's noise.
// The depth at `uv` as a share of the reach where a body stands there (between Near and Far, and with People on a
// person the people finder found), else -1. As Depth trails'.
fn body_at(uv: vec2f) -> f32 {
    let d = depth_at(uv, u.q[0].w, u.q[1].x);
    let person = u.q[1].y < 0.5 || d.z > 0.5;
    return select(-1.0, d.x, d.y > 0.5 && d.x >= u.p.x && d.x <= u.p.y && person);
}
fn hash2(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn noise2(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash2(i), hash2(i + vec2f(1.0, 0.0)), w.x), mix(hash2(i + vec2f(0.0, 1.0)), hash2(i + 1.0), w.x), w.y);
}
fn sim(uv: vec2f) -> vec4f {
    // seeded empty: nothing shows until a body has been seen
    if u.opacity < 0.5 { return vec4f(0.0); }
    let depth = body_at(uv);
    let on = depth >= 0.0;
    let far = clamp((depth - u.p.x) / max(u.p.y - u.p.x, 1e-4), 0.0, 1.0);
    let old = state(uv);
    // halfway each step (60 a second, the camera's 30 frames twice): calms the depth's flicker without trailing a move;
    // a body that just came takes its depth at once, else its edge would rise out of Far
    let d = select(old.x, select(mix(old.x, far, 0.5), far, old.y < 0.5), on);
    return vec4f(d, mix(old.y, select(0.0, 1.0, on), 0.5), 0.0, 0.0);
}
// The surface's height round `uv`: 1 on a body, a little more nearer the camera, blurred over `reach` (screen heights)
// so the outline rounds off and the camera's noise smooths away; 0 off bodies.
fn height(uv: vec2f, reach: f32) -> f32 {
    var h = 0.0;
    // the point and 12 more in a sunflower spiral out to `reach`, an even blur
    for (var i = 0; i < 13; i++) {
        let a = f32(i) * 2.39996;
        let at = vec2f(cos(a), sin(a)) * reach * sqrt(f32(i) / 12.0) * vec2f(1.0 / u.aspect, 1.0);
        // kept on the screen: `state` wraps round
        let s = state(clamp(uv + at, vec2f(0.0), vec2f(1.0)));
        h += s.y * (1.0 + 3.0 * (1.0 - s.x));
    }
    return h / 13.0;
}
// What a mirror facing `r` sees: a sky brightening upwards, a dark floor, a hard horizon with a bright line on it, and
// three softboxes round the room `turn` radians on. Shine sharpens all of it, from satin to a hard mirror.
fn studio(r: vec3f, turn: f32) -> f32 {
    let sharp = mix(0.25, 0.015, u.p.w);
    // the horizon just below the eye, so the ripples on a body facing the camera cross it: chrome's bands of sky and floor
    let up = r.y + 0.05;
    let sky = mix(0.45, 1.0, smoothstep(0.0, 0.9, up));
    let ground = 0.02 + 0.13 * smoothstep(0.0, -0.9, up);
    var light = mix(ground, sky, smoothstep(-sharp, sharp, up));
    light += 0.5 * exp(-pow((up - sharp) / (sharp + 0.02), 2.0));
    let around = atan2(r.x, r.z) + turn;
    // at rest the camera looks between two boxes, else a body facing it would be one white glare
    let boxes = pow(max(-cos(around * 3.0), 0.0), mix(3.0, 80.0, u.p.w)) * smoothstep(-0.3, 0.0, up) * smoothstep(1.0, 0.5, up);
    return light + boxes;
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let s = state(uv);
    let cover = smoothstep(0.3, 0.7, s.y);
    if cover <= 0.0 { return vec3f(0.0); }
    // Smooth: the outline's rounding reaches 1 % to 6 % of the height in
    let reach = 0.01 + 0.05 * u.p.z;
    let e = reach * 0.5;
    let ex = vec2f(e / u.aspect, 0.0);
    let ey = vec2f(0.0, e);
    let slope = vec2f(height(uv + ex, reach) - height(uv - ex, reach), height(uv + ey, reach) - height(uv - ey, reach)) / (2.0 * e);
    // slope × reach is about 1 at the outline, so the edges turn nearly side-on; uv's y runs down, the room's up
    // and a slow ripple over it, liquid metal: the depth alone leaves a body facing the camera one flat mirror
    let at = vec2f(uv.x * u.aspect, uv.y) * 4.0 + vec2f(0.0, u.time * 0.15);
    // Kick: on the beat the ripple surges up to 3 times as deep and the metal flares, dying away within the beat
    let kick = u.q[0].y * exp(-fract(u.beat) * 4.0);
    let ripple = vec2f(noise2(at) - noise2(at + vec2f(0.5, 0.0)), noise2(at + vec2f(0.0, 0.5)) - noise2(at)) * 0.6 * (1.0 + 2.0 * kick);
    let n = normalize(vec3f(-slope.x * reach * 2.5 + ripple.x, slope.y * reach * 2.5 + ripple.y, 1.0));
    let r = reflect(vec3f(0.0, 0.0, -1.0), n);
    // Spin: u.q[0].x * 1.6 radians a beat, a quarter turn at 1, added up by the engine into `u.last.z` (what
    // `turn_so_far` reads, which a simulation's step pass does not define, though it compiles this too)
    let turn = u.last.z;
    // metal reflects a little more side-on
    let light = studio(r, turn) * (0.85 + 0.25 * pow(1.0 - n.z, 3.0)) * (1.0 + 0.5 * kick);
    // above Colour 0 tinted metal, the hue running with the distance
    let tint = mix(vec3f(1.0), vivid(u.q[0].z + s.x * 0.5), u.q[0].z);
    return tint * light * cover;
}
