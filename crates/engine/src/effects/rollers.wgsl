// The picture on a stack of drums seen straight on, each wrapped with its own strip twice round, so half a
// turn brings the whole picture back; every other drum rolls the other way.
fn fx(uv: vec2f) -> vec3f {
    let s = (uv - 0.5) * vec2f(u.aspect, -1.0);
    // 3 + floor(p * 21) drums
    let pitch = 1.0 / (3.0 + floor(u.p.x * 21.0));
    let id = floor((s.y + 0.5) / pitch);
    let cy = (id + 0.5) * pitch - 0.5;
    let ly = clamp((s.y - cy) / (pitch * 0.5), -1.0, 1.0);
    // Round 0 is a flat band, 1 the drum's curve
    let phi = mix(ly * 1.5707963, asin(ly), u.p.y);
    let way = select(-1.0, 1.0, id - 2.0 * floor(id * 0.5) < 0.5);
    // Roll: floor(p * 4.99), still or half a turn every 8 / 4 / 2 / 1 beats: 16 / exp2(k)
    let pace = floor(u.p.z * 4.99);
    let rolled = select(0.0, u.beat / in_bars(16.0 / exp2(pace)), pace > 0.5);
    // Flip: floor(p * 3 + 0.5), never or half a turn every bar, 2 beats or beat; Stagger holds each drum back
    // a quarter beat more than the one below
    let every = floor(u.p.w * 3.0 + 0.5);
    let period = select(1.0, in_bars(8.0 / exp2(every)), every > 0.0);
    let x = (u.beat - id * u.q[0].x * 0.25) / period;
    let flips = select(0.0, floor(x) + smoothstep(0.0, 0.35 / period, fract(x)), every > 0.0);
    // in half turns, each showing the whole strip
    let a = phi / 3.14159265 + way * (rolled + flips);
    let c = sqrt(1.0 - ly * ly);
    let towards = max(ly * 0.6 + c * 0.8, 0.0);
    let lit = min(towards * towards * 1.2, 1.0);
    let colour = src(vec2f(s.x, cy + (fract(a + 0.5) - 0.5) * pitch) / vec2f(u.aspect, -1.0) + 0.5);
    return colour * mix(1.0, lit, u.p.y) + 0.04 * lit * u.p.y;
}
