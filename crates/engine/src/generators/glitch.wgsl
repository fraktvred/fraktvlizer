
fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn blocks(x: f32, row: f32, tick: f32, scale: f32) -> f32 { return step(0.55, hash(vec2f(floor(x * scale), row * 3.1 + tick))); }
fn gen(uv: vec2f, t: f32) -> vec3f {
    let tick = floor(u.beat * 4.0); // changes on every sixteenth note
    let row = floor(uv.y * 28.0);
    let h = hash(vec2f(row, tick));
    let x = uv.x + (hash(vec2f(row + 0.5, tick)) - 0.5) * 0.3;
    let scale = 4.0 + floor(h * 4.0) * 12.0;
    let split = u.p.y * 0.008 * (1.0 + h * 6.0); // the channels drift apart: a smeared RGB split
    let c = vec3f(blocks(x - split, row, tick, scale), blocks(x, row, tick, scale), blocks(x + split, row, tick, scale));
    let scan = u.p.w * 0.08 * step(0.5, fract(uv.y * 90.0));
    let flash = step(1.0 - u.p.z * 0.08, hash(vec2f(tick, 7.7)));
    return c * step(1.0 - u.p.x * 0.76, h) + scan + flash;
}
