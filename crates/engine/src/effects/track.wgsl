// Blob track, shared by Track Sparks and Track Field (each file defines `track_look`): 32 trackers find the
// bright parts of the picture and mark them with boxes, labels and lines. A tracker starts from the brightest
// of four random spots (a new set every Hold, staggered so they never all move on one beat) and takes two
// mean-shift steps onto the light; its box is the spread of what it found. One that finds nothing above Level
// hides, so the boxes gather where the light is.
// On the main render `track.rs` works the trackers out once a frame in a pass of its own and the drawing reads
// them back: it swaps `track_at` and `track_rows` below for its own lines. Pictures and patch nodes run this as
// one pass, where every pixel works out all 32 (about 700 reads): fine for a thumbnail, too much for an output.
struct TrackLook { amount: f32, size: f32, level: f32, hold: f32, labels: f32, links: f32, reach: f32, diagonals: f32, colour: f32 }
struct Tracker { c: vec2f, half_size: vec2f, on: f32, epoch: f32 }

// The picture's rows: one pass has no size to read, so its lines are drawn as at 540 rows (about a pixel in a
// thumbnail); the chain's own line reads the layer's.
fn track_rows() -> f32 { return 540.0; }
fn track_at(i: i32) -> Tracker { return track(i); }

// PCG, an integer hash: the same bits in every shader and on every GPU, so the chain's two passes pick the same
// spots (a float hash came out differently once the same lines were compiled into another shader)
fn track_pcg(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}
// 0..1 for tracker i in hold period e; salt says which number
fn track_rnd(i: i32, e: i32, salt: u32) -> f32 {
    return f32(track_pcg(u32(i) + track_pcg(u32(e) + track_pcg(salt))) >> 8u) / 16777216.0;
}
// brightness at a point measured in heights (x 0..aspect, y 0..1 downwards)
fn track_luma(q: vec2f) -> f32 {
    return dot(src(clamp(vec2f(q.x / u.aspect, q.y), vec2f(0.0), vec2f(1.0))), vec3f(0.2126, 0.7152, 0.0722));
}

fn track(i: i32) -> Tracker {
    let look = track_look();
    // Hold: a new spot every quarter beat to 2 bars, in_bars(exp2(floor(p * 5 + 0.5) - 2)) beats
    let hold = in_bars(exp2(floor(look.hold * 5.0 + 0.5) - 2.0));
    let e = i32(floor(u.beat / hold + track_rnd(i, 0, 0u)));
    var c = vec2f(0.0);
    var best = -1.0;
    for (var k = 0u; k < 4u; k++) {
        let p = vec2f(0.05 * u.aspect, 0.05) + vec2f(track_rnd(i, e, 1u + k * 7u) * u.aspect, track_rnd(i, e, 2u + k * 7u)) * 0.9;
        let b = track_luma(p);
        if b > best {
            best = b;
            c = p;
        }
    }
    let level = mix(0.05, 0.85, look.level);
    var spread = vec2f(0.0);
    var mass = 0.0;
    // a wide look round the spot, then a tighter one round what it found
    for (var k = 0; k < 2; k++) {
        let r = select(0.025, 0.06, k == 0);
        var sum = vec2f(0.0);
        var sum2 = vec2f(0.0);
        var w = 0.0;
        for (var y = -1; y <= 1; y++) {
            for (var x = -1; x <= 1; x++) {
                let p = c + vec2f(f32(x), f32(y)) * r;
                let s = max(track_luma(p) - level, 0.0);
                sum += s * p;
                sum2 += s * p * p;
                w += s;
            }
        }
        mass = w / 9.0;
        if w > 1e-4 {
            c = sum / w;
            spread = sqrt(max(sum2 / w - c * c, vec2f(0.0)));
        }
    }
    let big = track_rnd(i, e, 4u);
    var h = (spread * 1.3 + 0.012) * mix(0.6, 3.0, big * big * big) * mix(0.3, 1.8, look.size);
    h = min(mix(h, vec2f(max(h.x, h.y)), 0.5), vec2f(0.42));
    let on = step(track_rnd(i, e, 3u), look.amount) * step(0.003, mass);
    // on whole pixels, so the one-pixel lines stay sharp
    let rows = track_rows();
    c = (floor(c * rows) + 0.5) / rows;
    h = max(floor(h * rows), vec2f(3.0)) / rows;
    return Tracker(c, h, on, f32(e));
}

// 5 × 5 glyphs, bit y * 5 + x from the top left (as ASCII's): 0 to 9, X, Y, ':', space
fn track_glyph(code: u32) -> u32 {
    var glyphs = array<u32, 14>(
        15324974u, 14815428u, 32553487u, 16267791u, 8682793u, 16268351u, 15252526u, 4334111u, 15252014u, 15235630u,
        18157905u, 4329809u, 131200u, 0u
    );
    return glyphs[min(code, 13u)];
}
// digit k from the left of a 4-digit number, leading zeros as spaces
fn track_digit(v: f32, k: i32) -> u32 {
    let place = pow(10.0, f32(3 - k));
    if k < 3 && v < place {
        return 13u;
    }
    return u32(floor(v / place) % 10.0);
}
// "X:dddd Y:dddd", the tracker's place in pixels at 1080 rows
fn track_label(i: i32, c: vec2f) -> u32 {
    let v = floor(c * 1080.0);
    if i == 0 {
        return 10u;
    }
    if i == 1 || i == 8 {
        return 12u;
    }
    if i < 6 {
        return track_digit(v.x, i - 2);
    }
    if i == 6 {
        return 13u;
    }
    if i == 7 {
        return 11u;
    }
    return track_digit(v.y, i - 9);
}

fn track_segment(p: vec2f, a: vec2f, b: vec2f) -> f32 {
    let pa = p - a;
    let ba = b - a;
    return length(pa - ba * clamp(dot(pa, ba) / max(dot(ba, ba), 1e-9), 0.0, 1.0));
}

fn fx(uv: vec2f) -> vec3f {
    let look = track_look();
    let rows = track_rows();
    let px = 1.0 / rows;
    let q = vec2f(uv.x * u.aspect, uv.y);
    // Colour 0 is white, above it vivid's
    let ink = select(vivid(look.colour), vec3f(1.0), look.colour < 0.005);
    var col = src(uv);
    // a glyph's dot is 1 to 4 pixels at 1080 rows, whole pixels at any size
    let dot_size = max(floor(mix(1.0, 4.0, look.labels) * rows / 1080.0 + 0.5), 1.0) * px;
    var before = Tracker(vec2f(0.0), vec2f(0.0), 0.0, 0.0);
    var had = false;
    // no `continue` before the next tracker is read: one pass samples the picture in `track`, and must do it
    // in uniform control flow
    for (var i = 0; i < 32; i++) {
        let t = track_at(i);
        if t.on > 0.5 {
            let e = i32(t.epoch);
            let d = q - t.c;
            let ad = abs(d);
            let box_edge = max(ad.x - t.half_size.x, ad.y - t.half_size.y);
            // Links join it to the tracker shown before; Reach draws the whole line through both, dotted
            if had {
                let ab = t.c - before.c;
                let len = length(ab);
                if len > 1e-4 && track_rnd(i, 0, 21u) < look.links {
                    col = mix(col, ink, (1.0 - smoothstep(0.1 * px, 0.7 * px, track_segment(q, before.c, t.c))) * 0.85);
                }
                if len > 1e-4 && track_rnd(i, 0, 22u) < look.reach {
                    let n = ab / len;
                    let off = abs(dot(q - before.c, vec2f(-n.y, n.x)));
                    let dots = step(fract(dot(q - before.c, n) / (px * 7.0)), 0.3);
                    col = mix(col, ink, (1.0 - smoothstep(0.1 * px, 0.6 * px, off)) * dots * 0.75);
                }
            }
            before = t;
            had = true;
            // the box's outline, and on a share of them (Diagonals) its corners joined
            var line = 1.0 - smoothstep(0.1 * px, 0.7 * px, abs(box_edge));
            if box_edge < 0.0 && track_rnd(i, e, 5u) < look.diagonals {
                let hs = t.half_size;
                let diagonal = min(abs(d.x * hs.y - d.y * hs.x), abs(d.x * hs.y + d.y * hs.x)) / length(hs);
                line = max(line, (1.0 - smoothstep(0.1 * px, 0.6 * px, diagonal)) * 0.8);
            }
            col = mix(col, ink, line);
            // the label over the box's top left corner
            if look.labels > 0.0 {
                let size = vec2f(13.0 * 6.0 - 1.0, 5.0) * dot_size;
                let at = floor((t.c - t.half_size - vec2f(0.0, size.y + 3.0 * px)) * rows) / rows;
                let g = vec2i(floor((q - at) / dot_size));
                let ch = g.x / 6;
                let gx = g.x - ch * 6;
                if g.x >= 0 && g.y >= 0 && g.y < 5 && ch < 13 && gx < 5 {
                    if ((track_glyph(track_label(ch, t.c)) >> u32(g.y * 5 + gx)) & 1u) == 1u {
                        col = ink;
                    }
                }
            }
        }
    }
    return col;
}
