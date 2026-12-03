fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn gen(uv: vec2f, t: f32) -> vec3f {
    // Half-square triangles in four turns. In order they form pinwheels, where no two lit triangles share an edge,
    // so the grey is even; a share that grows down the frame takes a random turn instead and the field clots. The
    // front between order and noise drifts.
    // 6 + floor(p * 30) rows
    let n = 6.0 + floor(u.p.x * 30.0);
    let c = (uv - 0.5) * vec2f(u.aspect, 1.0) * n;
    let id = floor(c);
    let l = c - id;
    // the pinwheel: (0,0) 0, (1,0) 1, (1,1) 2, (0,1) 3
    let m2 = id - 2.0 * floor(id * 0.5);
    var o = select(3.0 - m2.x, m2.x, m2.y < 0.5);
    let front = uv.y - 0.25 + 0.18 * sin(t * 0.35 + uv.x * 2.5);
    let chaos = clamp(u.p.y + u.p.z * front * 1.4, 0.0, 1.0);
    // Roll on: the cells that break the rule take new turns every beat
    let epoch = select(0.0, floor(u.beat), u.p.w >= 0.5);
    if hash(id + 0.5) < chaos {
        o = floor(hash(id + epoch * 1.37) * 4.0);
    }
    let a = select(select(select(vec2f(l.x, 1.0 - l.y), 1.0 - l, o < 2.5), vec2f(1.0 - l.x, l.y), o < 1.5), l, o < 0.5);
    // a soft edge of about a pixel of a 1080-line picture each way, in cells
    let soft = n * 1.2 / 1080.0;
    let lit = 1.0 - smoothstep(-soft, soft, (a.x + a.y - 1.0) * 0.7071);
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let colour = smoothstep(0.0, 0.1, u.q[0].x);
    return lit * mix(vec3f(1.0), vivid(uv.y * 0.5 + chaos * 0.2 + u.q[0].x), colour);
}
