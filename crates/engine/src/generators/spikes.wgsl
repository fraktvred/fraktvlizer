// how much one shard passed adds to the glow (fitted to the march this replaced, which summed it step by step)
const SPIKE_HALO = 0.9;
fn spike_hash(p: vec2f) -> f32 {
    var q = fract(vec3f(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}
fn spike_tint(c: vec2f) -> vec3f {
    return mix(vec3f(1.0), vivid(spike_hash(c) * 0.5 + 0.1 * spike_hash(c + 4.2)), u.p.w);
}
// shard i of cell c (0 the main one, 1 and 2 the cluster round it): xy its base's middle from the
// cell's, z the base's radius, w its sides
fn spike_base(c: vec2f, i: i32, r: f32) -> vec4f {
    let sides = select(4.0, 3.0, spike_hash(c - 9.7 + f32(i) * 5.3) < 0.5);
    if i == 0 { return vec4f(0.0, 0.0, r, sides); }
    let a = spike_hash(c + 3.1) * 6.2831853 + f32(i) * 2.4;
    let size = (0.05 + 0.15 * spike_hash(c + f32(i) * 31.7)) * (0.3 + 0.7 * u.p.y);
    return vec4f(vec2f(cos(a), sin(a)) * 0.22, size, sides);
}
// how tall cell c's main shard stands before the lane's limit (the part of spike_top every shard of
// the cell shares, so spike_planes works it out once)
fn spike_tall(c: vec2f, t: f32, peak: f32, cam: vec2f) -> f32 {
    let h = spike_hash(c);
    let wave = 0.35 + 0.65 * (0.5 + 0.5 * sin(c.x * 0.6 + c.y * 0.35 - t * 1.4 + h * 2.0));
    // the ring runs 16 cells out within the beat
    let b = fract(u.beat);
    let ring = u.p.z * exp(-abs(length(c + 0.5 - cam) - b * 16.0) * 0.7) * (1.0 - b);
    // mostly short, now and then a towering needle; the lane's sides a little lower
    let side = mix(0.6, 1.0, smoothstep(0.5, 2.5, abs(c.x + 0.5 - cam.x)));
    return peak * (0.15 + 2.5 * h * h * h) * wave * side + 1.8 * ring;
}
// shard i of cell c: xy the apex's lean from its base's middle, z its height (0 none), w its turn
fn spike_top(c: vec2f, i: i32, t: f32, peak: f32, cam: vec2f) -> vec4f {
    return spike_shard(c, i, t, spike_tall(c, t, peak, cam), cam);
}
fn spike_shard(c: vec2f, i: i32, t: f32, main: f32, cam: vec2f) -> vec4f {
    let h = spike_hash(c);
    let h2 = spike_hash(c + 17.31 + f32(i) * 7.7);
    var tall = main;
    // the apex may lean past the base (a pyramid over any apex is convex)
    var a = h2 * 6.2831853;
    var lean = 0.42 * u.q[1].x * fract(h2 * 7.13);
    if i > 0 {
        // the cluster's shards lean outward, lower than the main one
        a = spike_hash(c + 3.1) * 6.2831853 + f32(i) * 2.4;
        lean = 0.18 * u.q[1].x;
        tall = (tall * (0.25 + 0.4 * h2) + 0.12) * u.q[0].z;
    }
    // the camera's lane holds only low shards, well under it
    if c.x == floor(cam.x) { tall = min(tall, 0.22); }
    return vec4f(vec2f(cos(a), sin(a)) * lean, tall, h * 6.2831853 + f32(i) + t * (h2 - 0.5) * 0.8);
}
// the face planes of a shard at q (relative to its base's middle): x the largest plane distance
// (with the base), y the second largest, z the face that gave x (-1 the base)
fn spike_faces(q: vec3f, top: vec4f, base: vec4f) -> vec3f {
    let apex = vec3f(top.x, top.z, top.y);
    let step = 6.2831853 / base.w;
    var best = -q.y;
    var second = -1e9;
    var face = -1.0;
    for (var k = 0; k < i32(base.w); k++) {
        let a0 = top.w + f32(k) * step;
        let v0 = vec3f(cos(a0), 0.0, sin(a0)) * base.z;
        let v1 = vec3f(cos(a0 + step), 0.0, sin(a0 + step)) * base.z;
        let n = normalize(cross(apex - v0, v1 - v0));
        let dd = dot(q - v0, n);
        if dd > best {
            second = best;
            best = dd;
            face = f32(k);
        } else if dd > second {
            second = dd;
        }
    }
    return vec3f(best, second, face);
}
fn spike_normal(top: vec4f, base: vec4f, face: f32) -> vec3f {
    if face < 0.0 { return vec3f(0.0, -1.0, 0.0); }
    let step = 6.2831853 / base.w;
    let a0 = top.w + face * step;
    let v0 = vec3f(cos(a0), 0.0, sin(a0)) * base.z;
    let v1 = vec3f(cos(a0 + step), 0.0, sin(a0 + step)) * base.z;
    return normalize(cross(vec3f(top.x, top.z, top.y) - v0, v1 - v0));
}
// the nearest shard of cell c to p: x its distance, y the gap to its nearest edge, z which shard,
// w its face. k: time, peak, radius, the highest a shard reaches.
fn spike_cell(p: vec3f, c: vec2f, k: vec4f, cam: vec2f) -> vec4f {
    var near = vec4f(1e3, 1.0, 0.0, -1.0);
    let count = select(3, 1, u.q[0].z <= 0.0);
    for (var i = 0; i < count; i++) {
        let top = spike_top(c, i, k.x, k.y, cam);
        if top.z <= 0.0 { continue; }
        let base = spike_base(c, i, k.z);
        let f = spike_faces(vec3f(p.x - c.x - 0.5 - base.x, p.y, p.z - c.y - 0.5 - base.y), top, base);
        if f.x < near.x { near = vec4f(f.x, f.x - f.y, f32(i), f.z); }
    }
    return near;
}
// how far along rd from q (relative to the shard's base middle) the ray enters the shard, or -1: a
// pyramid is where its four face planes agree (a three-sided one goes round once more, so its
// fourth is its first again), so the ray is cut against each, with no steps towards it
fn spike_meets(q: vec3f, rd: vec3f, top: vec4f, base: vec4f) -> f32 {
    let apex = vec3f(top.x, top.z, top.y);
    // corner to corner is a turn by a third or a quarter: rotated, not a cos and sin each
    let turn = select(vec2f(0.0, 1.0), vec2f(-0.5, 0.8660254), base.w < 3.5);
    var v0 = vec3f(cos(top.w), 0.0, sin(top.w)) * base.z;
    var enter = 0.0;
    var leave = 1e9;
    for (var f = 0; f < 4; f++) {
        let v1 = vec3f(v0.x * turn.x - v0.z * turn.y, 0.0, v0.z * turn.x + v0.x * turn.y);
        // not normalised: only where the ray crosses the plane is asked
        let n = cross(apex - v0, v1 - v0);
        let h = dot(q - v0, n);
        let a = dot(rd, n);
        let at = -h / a;
        enter = max(enter, select(-1e9, at, a < 0.0));
        leave = min(leave, select(1e9, at, a > 0.0));
        // along the face and outside it
        if a == 0.0 && h > 0.0 { leave = -1.0; }
        v0 = v1;
    }
    // the floor under it
    if rd.y < 0.0 { leave = min(leave, -q.y / rd.y); }
    return select(-1.0, enter, enter < leave);
}
// follows the ray from ro along rd up to far: x the distance reached, y 1 on a shard; glow gathers
// the light hanging round the shards on the way. Cell by cell (each shard stays in its cell), and
// a cell the ray passes above costs one height; it was a march of up to 200 steps that built
// every cell's planes (41 ms at 4K at half size on the M3).
fn spike_march(ro: vec3f, rd: vec3f, far: f32, k: vec4f, cam: vec2f, glow: ptr<function, vec3f>) -> vec2f {
    let inv = 1.0 / max(abs(rd.xz), vec2f(1e-4));
    let way = sign(rd.xz);
    var c = floor(ro.xz);
    let f = ro.xz - c;
    // how far along the ray the next cell line in x and in z lies
    var side = select(f, 1.0 - f, rd.xz > vec2f(0.0)) * inv;
    var d = 0.0;
    let count = select(3, 1, u.q[0].z <= 0.0);
    let flat = max(dot(rd.xz, rd.xz), 1e-6);
    // 60 along the ray crosses at most 85 cells
    for (var i = 0; i < 90; i++) {
        let next = min(min(side.x, side.y), far);
        let y = ro.y + rd.y * d;
        if y > k.w && rd.y >= 0.0 { break; }
        let low = min(y, ro.y + rd.y * next);
        let main = spike_tall(c, k.x, k.y, cam);
        // the highest any shard of the cell stands (spike_shard's rules)
        var reach = max(main, (main * 0.65 + 0.12) * u.q[0].z);
        var tall = main;
        if c.x == floor(cam.x) {
            reach = min(reach, 0.22);
            tall = min(tall, 0.22);
        }
        if low < reach + 0.5 {
            // the halo of the cell's main shard, by how near the ray comes to its middle line
            let mid = c + 0.5;
            let s = clamp(dot(mid - ro.xz, rd.xz) / flat, d, next);
            let p = ro + rd * s;
            let off = length(p.xz - mid);
            let gap = select(length(vec2f(off, p.y - tall)), max(off - k.z * (1.0 - p.y / max(tall, 1e-3)), 0.0), p.y < tall);
            if gap < 0.5 { *glow += spike_tint(c) * exp(-gap * 10.0) * SPIKE_HALO * (0.2 + 0.4 * p.y) * exp(-s * 0.08); }
        }
        if low < reach {
            // from where the ray enters the cell, so the numbers stay small however far the flight has gone
            let e = ro + rd * d;
            var best = 1e9;
            for (var j = 0; j < count; j++) {
                let top = spike_shard(c, j, k.x, main, cam);
                if top.z <= 0.0 || low > top.z { continue; }
                let base = spike_base(c, j, k.z);
                let met = spike_meets(vec3f(e.x - c.x - 0.5 - base.x, e.y, e.z - c.y - 0.5 - base.y), rd, top, base);
                if met >= 0.0 { best = min(best, met); }
            }
            if d + best <= far { return vec2f(d + best, 1.0); }
        }
        if next >= far { break; }
        if side.x < side.y {
            c.x += way.x;
            side.x += inv.x;
        } else {
            c.y += way.y;
            side.y += inv.y;
        }
        d = next;
    }
    return vec2f(far, 0.0);
}
// a low haze on the horizon, so the tall needles stand against it
fn spike_sky(rd: vec3f, t: f32) -> vec3f {
    let tint = mix(vec3f(1.0), vivid(t * 0.01 + 0.6), u.p.w);
    return tint * exp(-abs(rd.y) * 14.0) * (0.03 + 0.12 * u.q[0].x);
}
// a line sweeping forward through the field within each beat
fn spike_scan(p: vec3f, cam: vec2f) -> f32 {
    let b = fract(u.beat);
    return u.q[0].w * exp(-abs(p.z - cam.y - 2.0 - b * 24.0) * 4.0) * (1.0 - b);
}
// a shard met at p, d along rd
fn spike_shade(p: vec3f, rd: vec3f, d: f32, k: vec4f, cam: vec2f, kick: f32) -> vec3f {
    let c = floor(p.xz);
    let near = spike_cell(p, c, k, cam);
    let i = i32(near.z);
    let top = spike_top(c, i, k.x, k.y, cam);
    let n = spike_normal(top, spike_base(c, i, k.z), near.w);
    // two hard lights: a key from behind the camera on the right, a fill low from the left
    let key = normalize(vec3f(0.7, 0.6, -0.4));
    let fill = normalize(vec3f(-0.9, 0.25, 0.3));
    let diff = 0.75 * max(dot(n, key), 0.0) + 0.25 * max(dot(n, fill), 0.0);
    let r = reflect(rd, n);
    let spec = pow(max(dot(r, key), 0.0), 60.0) + 0.5 * pow(max(dot(r, fill), 0.0), 60.0);
    let fres = pow(1.0 - max(dot(n, -rd), 0.0), 4.0);
    // edges: a white-hot core about a pixel wide and a halo round it
    let width = 0.006 + 0.0018 * d;
    let core = 1.0 - smoothstep(width * 0.4, width, near.y);
    let halo = exp(-near.y / (width * 3.0)) * u.q[0].x;
    let up = clamp(p.y / max(top.z, 1e-3), 0.0, 1.0);
    let lit = (0.4 + 1.1 * up * up) * (1.0 + 1.5 * kick);
    let tip = smoothstep(0.85, 1.0, up) * (0.6 + 1.5 * kick);
    let tint = spike_tint(c);
    let face = tint * (0.01 + 0.4 * diff * diff) + 0.9 * spec * mix(vec3f(1.0), tint, 0.5) + 4.0 * fres * spike_sky(r, k.x);
    let lines = (mix(tint, vec3f(1.0), 0.6) * core + 0.5 * tint * halo) * lit + tint * tip;
    return face + lines + tint * spike_scan(p, cam) * (0.3 + 3.0 * core);
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let kick = u.p.z * exp(-fract(u.beat) * 5.0);
    let peak = 0.4 + 1.6 * u.p.x + 0.4 * u.audio.x;
    // at most 0.42 from the cell's middle, so a shard stays in its cell
    let r = 0.05 + 0.37 * u.p.y;
    let k = vec4f(t, peak, r, peak * 2.7 + 1.8 * u.p.z + 0.3);
    let ro = vec3f(0.5, 0.9 + 0.35 * u.p.x, t * 2.2);
    let cam = ro.xz;
    let sp = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let roll = 0.06 * sin(t * 0.21);
    let cr = vec2f(cos(roll), sin(roll));
    let rp = vec2f(sp.x * cr.x - sp.y * cr.y, sp.x * cr.y + sp.y * cr.x);
    let rd = normalize(vec3f(rp.x * 1.25, rp.y * 1.25 - 0.12, 1.0));
    let floor_at = select(1e3, -ro.y / rd.y, rd.y < 0.0);
    var glow = vec3f(0.0);
    let hit = spike_march(ro, rd, min(floor_at, 60.0), k, cam, &glow);
    let fog = exp(-hit.x * 0.075);
    var col = spike_sky(rd, t);
    if hit.y > 0.5 {
        col = spike_shade(ro + rd * hit.x, rd, hit.x, k, cam, kick) * fog + col * (1.0 - fog);
    } else if floor_at < 60.0 {
        let fp = ro + rd * floor_at;
        let c = floor(fp.xz);
        // light pools under the shards, and the scan crosses the floor
        let pool = exp(-length(fract(fp.xz) - 0.5) * 7.0) * min(spike_top(c, 0, t, peak, cam).z, 2.0) * 0.06 * (0.3 + u.q[0].x);
        var ground = spike_tint(c) * (pool + 2.0 * spike_scan(fp, cam));
        // a wet mirror: a ripple tilts it, and it shows more at a glancing look
        let mirror = u.q[0].y;
        if mirror > 0.0 {
            let w = vec2f(sin(fp.x * 4.0 + t * 1.3) + sin(fp.z * 2.7 - t * 0.9), sin(fp.z * 5.1 + t) + sin(fp.x * 3.3 + fp.z * 1.7));
            let bounce = reflect(rd, normalize(vec3f(w.x * 0.012, 1.0, w.y * 0.012)));
            let rd2 = normalize(vec3f(bounce.x, max(bounce.y, 0.002), bounce.z));
            var glow2 = vec3f(0.0);
            let hit2 = spike_march(fp + vec3f(0.0, 0.002, 0.0), rd2, 30.0, k, cam, &glow2);
            var seen = spike_sky(rd2, t);
            if hit2.y > 0.5 {
                seen = spike_shade(fp + rd2 * hit2.x, rd2, floor_at + hit2.x, k, cam, kick) * exp(-hit2.x * 0.075);
            }
            let fres = 0.45 + 0.55 * pow(1.0 - abs(rd.y), 5.0);
            ground += (seen + glow2 * 0.15 * u.q[0].x) * mirror * fres;
        }
        col = ground * fog + col * (1.0 - fog);
    }
    return col + glow * 0.15 * u.q[0].x * (1.0 + kick);
}
