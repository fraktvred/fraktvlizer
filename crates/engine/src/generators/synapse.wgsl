fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// the node of cell c: position, age in beats (1000 outside the grid) and its beat
fn star(c: vec2i, t: f32) -> vec4f {
    if c.x < 0 || c.x > 7 || c.y < 0 || c.y > 3 { return vec4f(0.0, 0.0, 1000.0, 0.0); }
    // float maths: integer modulo is slow on GPUs
    let now = floor(u.beat);
    let first = f32((c.y * 8 + c.x) * 5) % 32.0;
    let since = now - first;
    let b = now - (since - 32.0 * floor(since / 32.0));
    var q = fract(vec3f(b) * vec3f(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    let h = fract((q.xx + q.yz) * q.zy);
    // a slow back-and-forth drift within the cell
    let drift = 0.1 * (abs(fract(t * vec2f(0.07, 0.05) + h.yx) - 0.5) - 0.25);
    let at = (vec2f(c) + 0.2 + 0.6 * h + drift) / vec2f(8.0, 4.0);
    return vec4f((at - 0.5) * vec2f(u.aspect, 1.0), u.beat - b, b);
}
fn segment(p: vec2f, a: vec2f, b: vec2f) -> f32 {
    let pa = p - a;
    let ba = b - a;
    return length(pa - ba * clamp(dot(pa, ba) / max(dot(ba, ba), 0.000001), 0.0, 1.0));
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let n = 8.0 + floor(u.p.x * 24.0);
    let r = (0.004 + 0.012 * u.p.z) * (1.0 + 0.5 * u.audio.x);
    let home = vec2i(floor(uv * vec2f(8.0, 4.0)));
    // the 3 × 3 cells' nodes, worked out once each
    var stars: array<vec4f, 9>;
    for (var i = 0; i < 9; i++) {
        stars[i] = star(home + vec2i(i % 3 - 1, i / 3 - 1), t);
    }
    var c = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let a = stars[(y + 1) * 3 + x + 1];
            if a.z >= n { continue; }
            let fade = 1.0 - smoothstep(n - 4.0, n, a.z);
            let birth = u.p.w * exp(-a.z * 4.0);
            let d = length(p - a.xy);
            if d < 0.12 {
                c += fade * (smoothstep(r * (1.0 + 2.0 * birth), r * 0.3, d) + 0.3 * birth * exp(-d * 40.0));
            }
            // links to the right, down, and both diagonals down, so each pair is met once; a pair
            // whose other end is outside these 3 × 3 cells cannot cross this pixel's cell
            for (var k = 0; k < 4; k++) {
                let step_to = select(select(select(vec2i(-1, 1), vec2i(1, 1), k == 2), vec2i(0, 1), k == 1), vec2i(1, 0), k == 0);
                let to = vec2i(x, y) + step_to;
                if abs(to.x) > 1 || abs(to.y) > 1 { continue; }
                let b = stars[(to.y + 1) * 3 + to.x + 1];
                if any(p < min(a.xy, b.xy) - 0.003) || any(p > max(a.xy, b.xy) + 0.003) { continue; }
                if b.z >= n || hash(vec2f(min(a.w, b.w), max(a.w, b.w))) > 0.2 + 0.8 * u.p.y { continue; }
                let old = select(b, a, a.z > b.z);
                let young = select(a, b, a.z > b.z);
                // the line grows from the older node to the newer one as the newer is born
                let end = mix(old.xy, young.xy, clamp(young.z * 4.0, 0.0, 1.0));
                let lf = 1.0 - smoothstep(n - 4.0, n, old.z);
                c += lf * (0.45 + u.p.w * exp(-young.z * 4.0)) * smoothstep(0.0025, 0.0008, segment(p, old.xy, end));
            }
        }
    }
    return vec3f(c);
}
