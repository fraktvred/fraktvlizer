// A spider's web: spokes from the middle and one thread spiralling out across them. As in Net a pixel gets
// 0.0001 / (distance to the spoke · distance to the thread), so the light is where the two meet.
fn gen(uv: vec2f, t: f32) -> vec3f {
    let c = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let r = length(c);
    // Spin: turn_so_far((u.q[0].y - 0.5) * 0.047) turns
    let a = fract(atan2(c.y, c.x) / 6.2831853 + 0.5 + turn_so_far((u.q[0].y - 0.5) * 0.047));
    // 5 + floor(p * 25) spokes
    let spokes = floor(5.0 + u.p.x * 25.0);
    let threads = 4.0 + u.p.y * 26.0;
    let sa = a * spokes;
    let x = fract(sa) - 0.5;
    // 1 half way between two spokes, 0 on them: where the thread hangs and trembles most
    let span = 1.0 - 4.0 * x * x;
    let to_spoke = (0.5 - abs(x)) / spokes * 6.2831853 * r;
    let kick = exp(-fract(u.beat) * 7.0);
    // the thread hangs towards the middle between two spokes, where it is pinned
    let rho = r / (1.0 - u.p.z * 0.22 * span) + 0.012 * u.p.w * kick * sin(t * 38.0 + floor(sa) * 2.4) * span;
    // `+ a` makes the rings one spiral, a thread's width further out each time round
    let to_thread = abs(fract(rho * threads + a - t * 0.08 + 0.5) - 0.5) / threads;
    // a ring of light running out from the middle over two beats
    let wave = exp(-abs(rho - fract(u.beat * 0.5) * 0.9) * 9.0);
    // the floor keeps a pixel on both lines finite
    let glow = 0.0001 / max(to_spoke * to_thread, 0.000001);
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let tint = mix(vec3f(1.0), vivid(rho * 0.6 + u.q[0].z), smoothstep(0.0, 0.1, u.q[0].z));
    return glow * (1.0 - 0.65 * u.q[0].x + 1.6 * wave * u.q[0].x) * smoothstep(0.0, 0.05, r) * tint;
}
