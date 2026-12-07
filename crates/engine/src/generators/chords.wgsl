// How far p is from the line a to b, squared.
fn chords_to(p: vec2f, a: vec2f, b: vec2f) -> f32 {
    let pa = p - a;
    let ba = b - a;
    // the floor is for the chord that joins a point to itself
    let off = pa - ba * clamp(dot(pa, ba) / max(dot(ba, ba), 0.000001), 0.0, 1.0);
    return dot(off, off);
}
// Points round a circle, point i joined by a straight line to the point k times as far round (a times table
// on a circle). No curve is drawn: where the lines pile up one burns out of them.
fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    // 20 + floor(p * 100) lines
    let n = floor(20.0 + u.p.x * 100.0);
    // Drift: turn_so_far(u.p.z * 0.0234), counted in the table's own number.
    // shortcut: the turn wraps at 4096, which no count of lines divides, so the figure jumps once then: at the
    // fastest Drift after 22 hours of 128 BPM
    let k = 2.0 + u.p.y * 6.0 + turn_so_far(u.p.z * 0.0234);
    let kick = exp(-fract(u.beat) * 7.0);
    let radius = 0.46 * (1.0 + 0.05 * kick * u.p.w);
    let turn = t * 0.05;
    // a line 1.7 pixels of a 1080-line picture wide
    let w2 = 0.0016 * 0.0016;
    var c = vec3f(0.0);
    // Both ends go round by a fixed step a line, so each is turned on from the last, and the light's place
    // against a line's start is a dot product: no cos or sin a line a pixel.
    var from_at = spin(turn);
    var to_at = from_at;
    let from_step = spin(6.2831853 / n);
    let to_step = spin(k / n * 6.2831853);
    // once a bar a light goes round the ring and the chords it starts from flare
    let light_at = spin(turn + u.beat / bar_beats() * 6.2831853);
    for (var i = 0; i < 120; i++) {
        let fi = f32(i);
        if fi >= n { break; }
        let d2 = chords_to(p, radius * from_at, radius * to_at);
        let near = 0.5 + 0.5 * dot(from_at, light_at);
        from_at = spun(from_at, from_step);
        to_at = spun(to_at, to_step);
        let near3 = near * near * near;
        let lit = 1.0 - u.q[0].x + 1.6 * u.q[0].x * near3 * near3;
        // white (the default) works no colour out
        var tint = vec3f(1.0);
        if u.q[0].y > 0.0 { tint = mix(vec3f(1.0), vivid(fi / n + u.q[0].y), smoothstep(0.0, 0.1, u.q[0].y)); }
        // half a line's light on the line, so two crossing burn white, and a faint halo
        c += (0.5 * w2 / (d2 + w2) + 0.00001 / (d2 + 0.0003)) * lit * tint;
    }
    return c;
}
