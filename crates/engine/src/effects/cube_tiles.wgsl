
// v turned round x, then y, then z, by a (radians), and back again
fn ct_turn(v: vec3f, a: vec3f) -> vec3f {
    let x = vec3f(v.x, v.y * cos(a.x) - v.z * sin(a.x), v.y * sin(a.x) + v.z * cos(a.x));
    let y = vec3f(x.x * cos(a.y) + x.z * sin(a.y), x.y, -x.x * sin(a.y) + x.z * cos(a.y));
    return vec3f(y.x * cos(a.z) - y.y * sin(a.z), y.x * sin(a.z) + y.y * cos(a.z), y.z);
}
fn ct_back(v: vec3f, a: vec3f) -> vec3f {
    let z = vec3f(v.x * cos(a.z) + v.y * sin(a.z), -v.x * sin(a.z) + v.y * cos(a.z), v.z);
    let y = vec3f(z.x * cos(a.y) - z.z * sin(a.y), z.y, z.x * sin(a.y) + z.z * cos(a.y));
    return vec3f(y.x, y.y * cos(a.x) + y.z * sin(a.x), -y.y * sin(a.x) + y.z * cos(a.x));
}
fn fx(uv: vec2f) -> vec3f {
    // screen units from the top left, height 1; 1 + floor(p * 15) tiles across
    let s = uv * vec2f(u.aspect, 1.0);
    let across = 1.0 + floor(u.p.x * 15.0);
    let c = u.aspect / across;
    let h = 0.5 * c * mix(1.0 / 3.0, 1.0, u.p.y);
    let home = floor(s / c);
    // a turned cube reaches at most h * sqrt(3) < 1.5 tiles from its middle: this tile and its neighbours
    var nearest = 1e9;
    var at = vec2f(0.0);
    var shade = 0.0;
    for (var dy = -1; dy <= 1; dy++) {
        for (var dx = -1; dx <= 1; dx++) {
            let cell = home + vec2f(f32(dx), f32(dy));
            let middle = (cell + 0.5) * c;
            let wave = (cell.x + cell.y) / (across + 1.0 / c) * u.q[0].y;
            let a = (vec3f(u.p.z, u.p.w, u.q[0].x) + wave) * 6.2831853;
            // a ray straight into the screen, in the cube's own frame
            let o = ct_back(vec3f(s - middle, 2.0), a);
            var d = ct_back(vec3f(0.0, 0.0, -1.0), a);
            d = select(d, vec3f(0.000001), abs(d) < vec3f(0.000001));
            let t1 = (vec3f(-h) - o) / d;
            let t2 = (vec3f(h) - o) / d;
            let near = max(max(min(t1.x, t2.x), min(t1.y, t2.y)), min(t1.z, t2.z));
            let far = min(min(max(t1.x, t2.x), max(t1.y, t2.y)), max(t1.z, t2.z));
            if (near <= far && near > 0.0 && near < nearest) {
                nearest = near;
                let p = o + d * near;
                let q = abs(p);
                // the face it hits, as a place on that face; the front face shows its tile upright
                var face = p.xy;
                var normal = vec3f(0.0, 0.0, sign(p.z));
                if (q.x >= q.y && q.x >= q.z) {
                    face = p.zy;
                    normal = vec3f(sign(p.x), 0.0, 0.0);
                } else if (q.y >= q.z) {
                    face = p.xz;
                    normal = vec3f(0.0, sign(p.y), 0.0);
                }
                at = (middle + face * (0.5 * c / h)) / vec2f(u.aspect, 1.0);
                shade = mix(0.3, 1.0, max(ct_turn(normal, a).z, 0.0));
            }
        }
    }
    // sampled once, after the loop, so it stays in uniform control flow
    return src(at) * shade;
}
