
fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn gen(uv: vec2f, t: f32) -> vec3f {
    let c = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let r = max(length(c), 1e-4);
    // 6 + floor(p * 26) tiles round
    let n = floor(6.0 + u.p.x * 26.0);
    // log of the radius keeps the tiles square from the rim to the vanishing point. 1.075 tiles a second is
    // the prototype's Speed at its default (guess: nobody judged another rate)
    let g = vec2f((atan2(c.y, c.x) / 6.2831853 + 0.5) * n, -log(r) * n / 6.2831853 + t * 1.075);
    var cell = floor(g);
    cell.x = cell.x - n * floor(cell.x / n);
    var f = fract(g);
    // Truchet's flip: the Flip share of tiles turns a quarter over the first of every two beats
    let phase = u.beat * 0.5;
    let was = f32(hash(cell + (floor(phase) - 1.0) * 17.0) < u.p.z);
    let now = f32(hash(cell + floor(phase) * 17.0) < u.p.z);
    let turn = (step(0.5, hash(cell)) + mix(was, now, smoothstep(0.0, 0.5, fract(phase)))) * 1.5707963;
    let h = f - 0.5;
    f = vec2f(cos(turn) * h.x - sin(turn) * h.y, sin(turn) * h.x + cos(turn) * h.y) + 0.5;
    let d = min(abs(length(f) - 0.5), abs(length(f - 1.0) - 0.5));
    let w = 0.02 + u.p.y * 0.16;
    // a pixel and a half of a 1080-line picture, in tiles: a tile is 2 pi r / n high on screen
    let soft = min(1.5 * n / (6.2831853 * r * 1080.0), 0.5);
    let line = 1.0 - smoothstep(w, w + soft, d);
    let pulse = 0.5 + 0.5 * pow(0.5 + 0.5 * cos(cell.y * 0.35 - u.beat * 3.14159265), 4.0);
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let tint = mix(vec3f(1.0), vivid(cell.y * 0.04 + u.p.w), smoothstep(0.0, 0.1, u.p.w));
    // the family's dark middle at Distance 0.5 and no Hole: smoothstep(0.02, 0.35, r)
    return line * pulse * tunnel_far(r, 0.02, 0.35, 0.5, 0.25) * tint;
}
