//! The GPU half of every Animate, Deform and Clone preset: the mesh pass's uniform and the chain of
//! rows (`run`) and lights its shaders share.

/// The mesh pass's values, `MESH_FLOATS` long, each part's offset a `*_AT` in `three.rs`. `rows`:
/// the children as rows (`a`, `v`, `x`, see `rows::Row`, whose constructors say what each op's slots
/// hold). `frame` = (time, beat, rows, the object's Texture). `look` = (surface, light, the
/// light's level or phase worked out on the CPU (Strobe's flash, Beam's sweep, Duo's turn), a number
/// the surface's values make on the CPU: Toon's bands, Hologram's lines, a bead's radius, a voxel's size);
/// `surface` and `light` their values. A surface with three values gets a fourth worked out on the
/// CPU in `surface.w`: Toon the copies (its outline is a second set of instances), Hologram its phase.
/// Beads has Solid in `surface.y` (its Size is the radius in `look.w`); Points has no Glow (`surface.z` 0);
/// Wireframe has its dashes' phase in `surface.w` in place of Every. `more` holds what a surface has past
/// those four: Wireframe's Depth, Particles' Shed, Toon's Ink, Hologram's Glitch, Dissolve's Drift (all
/// `more.x`); Voxels' Build its phase in `more.x` and 1 in `more.y` when on; on every surface `more.w`
/// is how far the mesh's shards fly (`mesh::Mesh::shard_reach`, Explode, Burst, Swarm). `spec` is
/// `Signals::spectrum`, read by `spectrum(x)` as in 2D passes. Op, surface and light ids are WGSL
/// constants generated from the lists in `rows.rs` (`ids_wgsl`).
pub(crate) const MESH_UNIFORM: &str = "
struct Row { a: vec4f, v: vec4f, x: vec4f }
struct M { clip: mat4x4f, model: mat4x4f, frame: vec4f, look: vec4f, surface: vec4f, light: vec4f, more: vec4f,
    rows: array<Row, 16>,
    nodes: array<mat4x4f, 16>, spec: array<vec4f, 16> }
@group(0) @binding(0) var<uniform> m: M;";

/// The rows run on a point (`run`), and the lights. Shared by the solid and the wire pass.
pub(crate) const MESH_CHAIN: &str = "
const TAU: f32 = 6.2831853;
// `p` turned by `angle` round axis 0 up (y), 1 across (x), 2 toward the camera (z)
fn turned(p: vec3f, axis: u32, angle: f32) -> vec3f {
    let s = sin(angle);
    let c = cos(angle);
    if axis == 1u { return vec3f(p.x, c * p.y - s * p.z, s * p.y + c * p.z); }
    if axis == 2u { return vec3f(c * p.x - s * p.y, s * p.x + c * p.y, p.z); }
    return vec3f(c * p.x + s * p.z, p.y, -s * p.x + c * p.z);
}
fn along(p: vec3f, axis: u32) -> f32 { return select(select(p.y, p.x, axis == 1u), p.z, axis == 2u); }
// which copy of cloner row `k` this instance is
fn digit(k: u32, copy: u32) -> u32 {
    let row = m.rows[k];
    return (copy / max(u32(row.a.z + 0.5), 1u)) % max(u32(row.a.y + 0.5), 1u);
}
// how far into its cycle the copies below row `k` move it: each cloner below spreads its copies over
// Offset of one cycle (user, 2026-11-19), and a Trail puts each of its copies Gap further back in time
fn shift(k: u32, copy: u32) -> f32 {
    var s = 0.0;
    for (var j = k + 1u; j < u32(m.frame.z + 0.5); j++) {
        let row = m.rows[j];
        if row.a.y > 0.5 {
            let trail = u32(row.a.x + 0.5) == OP_TRAIL;
            let d = select(f32(digit(j, copy)), back(j, copy), trail);
            s += row.v.w * d / row.a.y;
            if trail { s -= d * row.x.z * m.rows[k].x.z; }
        }
    }
    return s;
}
// how many steps back in time Trail row `k` puts this copy: its last copy is the newest, so it draws
// last and wins where the see-through Wireframe's copies cross
fn back(k: u32, copy: u32) -> f32 { return max(m.rows[k].a.y, 1.0) - 1.0 - f32(digit(k, copy)); }
// which step back in time the Trail rows put this copy, and how many steps they make together
fn age(copy: u32) -> vec2f {
    var at = 0.0;
    var steps = 1.0;
    for (var k = 0u; k < u32(m.frame.z + 0.5); k++) {
        let row = m.rows[k];
        if u32(row.a.x + 0.5) == OP_TRAIL {
            at = at * max(row.a.y, 1.0) + back(k, copy);
            steps *= max(row.a.y, 1.0);
        }
        // a Tunnel's copy fading out at the front goes behind the others, as an older Trail copy does
        if u32(row.a.x + 0.5) == OP_TUNNEL {
            at = at * 2.0 + select(0.0, 1.0, tunnel_shows(k, copy) < 1.0);
            steps *= 2.0;
        }
    }
    return vec2f(at, steps);
}
// how far along Tunnel row `k` this copy is, 0 at the back, 1 at the front
fn tunnel_at(k: u32, copy: u32) -> f32 {
    let row = m.rows[k];
    return fract((f32(digit(k, copy)) + row.x.x + shift(k, copy)) / max(row.a.y, 1.0));
}
// how much of a Tunnel's copy shows: the front one fades out over its last place, near the camera
fn tunnel_shows(k: u32, copy: u32) -> f32 {
    let n = max(m.rows[k].a.y, 1.0);
    return 1.0 - smoothstep(1.0 - 1.0 / n, 1.0, tunnel_at(k, copy));
}
// how much of this copy shows: each Trail fades its copies further back by Fade
fn faded(copy: u32) -> f32 {
    var shows = 1.0;
    for (var k = 0u; k < u32(m.frame.z + 0.5); k++) {
        let row = m.rows[k];
        if u32(row.a.x + 0.5) == OP_TRAIL { shows *= 1.0 - row.v.z * back(k, copy) / max(row.a.y, 1.0); }
        if u32(row.a.x + 0.5) == OP_TUNNEL { shows *= tunnel_shows(k, copy); }
    }
    return shows;
}
// a point's place on screen with a Trail copy in a depth range of its own behind every newer copy: the
// pass is opaque, so a fading copy in front would cover the object instead of showing it through
fn aged(clip: vec4f, copy: u32) -> vec4f {
    let a = age(copy);
    return vec4f(clip.xy, (clip.z + a.x * clip.w) / a.y, clip.w);
}
// a number 0..1, the same for the same seed and index in every pipeline
fn chance(seed: u32, index: u32) -> f32 { return f32(pcg(seed ^ pcg(index))) / 4294967295.0; }
// a point of node slot `node` where its node is this frame (a model's part; a shape's slot 0 is as it is)
fn placed(p: vec3f, node: f32) -> vec3f { return (m.nodes[u32(node + 0.5)] * vec4f(p, 1.0)).xyz; }
// a normal through the node's inverse transpose (its columns' cross products, the determinant's sign kept),
// so one squashed unevenly (text and an SVG's Depth, a model's part scaled) still faces off its surface
fn placed_normal(n: vec3f, node: f32) -> vec3f {
    let at = m.nodes[u32(node + 0.5)];
    let a = at[0].xyz;
    let b = at[1].xyz;
    let c = at[2].xyz;
    let turned = cross(b, c) * n.x + cross(c, a) * n.y + cross(a, b) * n.z;
    // flattened to nothing (Depth 0) a side's cofactor normal is zero: it faces the way the matrix turns it
    if dot(turned, turned) < 1e-12 { return normalize(a * n.x + b * n.y + c * n.z); }
    return normalize(turned * select(1.0, -1.0, dot(a, cross(b, c)) < 0.0));
}
// the normal `n` found across the surface after the rows, turned the way a point a hair (`e`) along the
// normal at rest went (`probe`, from the point): flipped only where the probe clearly says so (a row that
// mirrors). Where the rows flatten the surface onto a shape (Morph at 1) the probe barely moves off it,
// its sign was rounding, and a sign per corner speckled the faces; then the cross product's own way is kept
fn outward(n: vec3f, probe: vec3f, e: f32) -> vec3f {
    if dot(n, probe) < -length(n) * e * 0.01 { return -n; }
    return n;
}
// a number 0..1 for a place, the same every frame
fn hash3(p: vec3f) -> f32 { return fract(sin(dot(p, vec3f(12.9898, 78.233, 37.719))) * 43758.5453); }
// an integer hash: a float one may land elsewhere once the same lines are compiled into another of
// the three pipelines
fn pcg(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}
// a number -1..1 for a corner of the lattice
fn lattice(c: vec3f) -> f32 {
    let h = pcg(bitcast<u32>(i32(c.x)) ^ pcg(bitcast<u32>(i32(c.y)) ^ pcg(bitcast<u32>(i32(c.z)))));
    return f32(h) / 2147483647.5 - 1.0;
}
// one slice of `noise3`'s cell
fn lattice_plane(i: vec3f, u: vec2f) -> f32 {
    let a = mix(lattice(i), lattice(i + vec3f(1.0, 0.0, 0.0)), u.x);
    let b = mix(lattice(i + vec3f(0.0, 1.0, 0.0)), lattice(i + vec3f(1.0, 1.0, 0.0)), u.x);
    return mix(a, b, u.y);
}
// smooth value noise, -1..1
fn noise3(p: vec3f) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    return mix(lattice_plane(i, u.xy), lattice_plane(i + vec3f(0.0, 0.0, 1.0), u.xy), u.z);
}
// `p` with `axis` first: (along it, the side a Bend curves toward, the rest); `unframed` puts it back
fn framed(p: vec3f, axis: u32) -> vec3f {
    if axis == 1u { return p; }
    if axis == 2u { return vec3f(p.z, p.x, p.y); }
    return vec3f(p.y, p.x, p.z);
}
fn unframed(f: vec3f, axis: u32) -> vec3f {
    if axis == 1u { return f; }
    if axis == 2u { return vec3f(f.y, f.z, f.x); }
    return vec3f(f.y, f.x, f.z);
}
// a curl of three `noise3` fields at `q`: a flow with no sources or sinks, so points carried by it swirl
fn swirl(q: vec3f) -> vec3f {
    let e = 0.05;
    let o1 = vec3f(31.4, 0.0, 0.0);
    let o2 = vec3f(0.0, 47.3, 0.0);
    let a = noise3(q);
    let b = noise3(q + o1);
    let c = noise3(q + o2);
    let dc_dy = noise3(q + o2 + vec3f(0.0, e, 0.0)) - c;
    let db_dz = noise3(q + o1 + vec3f(0.0, 0.0, e)) - b;
    let da_dz = noise3(q + vec3f(0.0, 0.0, e)) - a;
    let dc_dx = noise3(q + o2 + vec3f(e, 0.0, 0.0)) - c;
    let db_dx = noise3(q + o1 + vec3f(e, 0.0, 0.0)) - b;
    let da_dy = noise3(q + vec3f(0.0, e, 0.0)) - a;
    return vec3f(dc_dy - db_dz, da_dz - dc_dx, db_dx - da_dy) / e;
}
// Roll's turn number `step`: its axis (0 up, 1 across, 2 toward) and direction (+1 or -1). Must stay
// the same as `presets::roll_turn`, which sums the landed pose on the CPU.
fn roll_turn(step: u32) -> vec2f {
    let order = roll_order(step / 3u);
    var axis = order.z;
    if step % 3u == 0u { axis = order.x; } else if step % 3u == 1u { axis = order.y; }
    return vec2f(f32(axis), select(-1.0, 1.0, (pcg(step ^ 0x5bd1e995u) & 1u) == 0u));
}
// the three axes of Roll's block `block` in their order, the first two swapped where the first is
// the block before's last (which no swap moves), so no turn is about the axis of the one before
fn roll_order(block: u32) -> vec3u {
    let order = roll_hashed(block);
    if block > 0u && order.x == roll_hashed(block - 1u).z { return order.yxz; }
    return order;
}
fn roll_hashed(block: u32) -> vec3u {
    let h = pcg(block);
    let first = h % 3u;
    let second = (first + 1u + (h / 3u) % 2u) % 3u;
    return vec3u(first, second, 3u - first - second);
}
// quaternions: `b` then `a`; a turn of `angle` the way Roll's turn `step` goes; `p` turned by `q`
fn qmul(a: vec4f, b: vec4f) -> vec4f {
    return vec4f(a.w * b.xyz + b.w * a.xyz + cross(a.xyz, b.xyz), a.w * b.w - dot(a.xyz, b.xyz));
}
fn qturn(step: u32, angle: f32) -> vec4f {
    let turn = roll_turn(step);
    let axis = select(select(vec3f(0.0, 0.0, 1.0), vec3f(1.0, 0.0, 0.0), turn.x < 1.5), vec3f(0.0, 1.0, 0.0), turn.x < 0.5);
    let half = turn.y * angle * 0.5;
    return vec4f(axis * sin(half), cos(half));
}
fn qrotate(q: vec4f, p: vec3f) -> vec3f { return p + 2.0 * cross(q.xyz, cross(q.xyz, p) + q.w * p); }
// where Tumble's axis points `at` its cycles of Every; must stay the same as `three::tumble_axis`
fn tumble_axis(at: f32) -> vec3f {
    let a = vec3f(sin(TAU * at + 0.3), 0.8 * cos(TAU * at * 0.618), sin(TAU * at * 0.382 + 1.7));
    return a / max(length(a), 1e-6);
}
// Explode's shards: each face flown out along its centre by `amount`, tumbling about it; `gravity`
// drops a shard by the square of how far it flew, so the shards' paths are a fountain's arcs. The face's
// centre at rest picks its tumble and chaos, so a Trail's shrunk copy (`size`) breaks the same way. The
// flight is the mesh's shard reach (`more.w`) of it, so a fine mesh's small shards stay near its shape.
fn exploded(p: vec3f, rest: vec3f, size: f32, amount: f32, tumble: f32, chaos: f32, gravity: f32) -> vec3f {
    let centre = rest * size;
    let h = hash3(rest);
    let out = normalize(centre + vec3f(1e-4)) * amount * 1.6 * (1.0 + (h - 0.5) * chaos * 1.6) * m.more.w;
    let spun = turned(p - centre, u32(h * 3.0), amount * tumble * 3.14159265 * (h * 2.0 - 1.0) * 2.0) + centre;
    return spun + out - vec3f(0.0, gravity * dot(out, out) * 0.8, 0.0);
}
// how much smaller the Trail rows make this copy (Shrink, the oldest smallest): applied to the point
// at rest, before any row, so a copy shrinks about its own middle wherever the rows above take it
fn trail_size(copy: u32) -> f32 {
    var s = 1.0;
    for (var k = 0u; k < u32(m.frame.z + 0.5); k++) {
        let row = m.rows[k];
        if u32(row.a.x + 0.5) == OP_TRAIL { s *= 1.0 - row.x.x * 0.85 * back(k, copy) / max(row.a.y - 1.0, 1.0); }
    }
    return s;
}
// what depends only on the copy, worked out once a vertex and handed to each `run` on it (a point runs
// the chain four times: once, then three times for its normal): its Trail size and each row's `shift`
struct Copy { index: u32, size: f32, shifts: array<f32, 16> }
fn copy_of(copy: u32) -> Copy {
    var c: Copy;
    c.index = copy;
    c.size = trail_size(copy);
    for (var k = 0u; k < u32(m.frame.z + 0.5); k++) { c.shifts[k] = shift(k, copy); }
    return c;
}
// the children top to bottom on the point `q` of the face whose centre is `rest_centre`, in the
// unit ball every preset works in
fn run(q: vec3f, rest_centre: vec3f, c: Copy) -> vec3f {
    let copy = c.index;
    let size = c.size;
    var shifts = c.shifts;
    var p = q * size;
    for (var k = 0u; k < u32(m.frame.z + 0.5); k++) {
        let row = m.rows[k];
        let op = u32(row.a.x + 0.5);
        let axis = u32(row.a.w + 0.5);
        if op == OP_SPIN {
            var angle = row.x.x + shifts[k] * row.x.y * TAU;
            // Back: slow facing the camera, quick past the back (`presets::spin_angle`)
            if row.x.w > 0.0 {
                angle = 2.0 * atan2(sin(angle * 0.5), row.x.w * cos(angle * 0.5));
            }
            p = turned(p, axis, angle);
        } else if op == OP_TWIST {
            let centre = row.v.w * 2.0 - 1.0;
            let h = along(p, axis) - centre;
            let reach = mix(4.0, 0.15, row.v.z);
            let weight = select(1.0, exp(-(h * h) / (reach * reach)), row.v.z > 0.0);
            p = turned(p, axis, row.v.x * 3.14159265 * h * weight);
        } else if op == OP_RING {
            // Ring: Rise (`x.x`) lifts each copy a step up, the middle one where the ring was, so with the
            // turn round it is a helix; Shrink (`x.y`) makes each smaller than the one before
            let n = max(row.a.y, 1.0);
            let d = f32(digit(k, copy));
            let span = max(n - 1.0, 1.0);
            let radius = 1.0 + row.v.y * 3.0;
            let rise = row.x.x * 3.0;
            let small = 1.0 / max(radius + 1.0, rise * 0.5 + 1.0);
            let height = (d - (n - 1.0) * 0.5) / span * rise;
            let shrunk = 1.0 - row.x.y * 0.85 * d / span;
            let angle = TAU * (d / n + row.v.z);
            p = turned(p * shrunk * small + vec3f(radius * small, height * small, 0.0), 0u, angle);
        } else if op == OP_PULSE {
            // Pulse: bigger on the beat, easing back by Decay
            // Stretch (`v.w`) grows it along Axis only and thins it across, its volume kept
            let t = fract(row.x.x + shifts[k]);
            let g = 1.0 + row.v.y * 0.6 * exp(-t * mix(2.0, 14.0, row.v.z));
            let f = framed(p, axis);
            p = unframed(vec3f(f.x * g, f.yz * mix(g, inverseSqrt(g), row.v.w)), axis);
        } else if op == OP_EXPLODE {
            p = exploded(p, rest_centre, size, row.v.x, row.v.y, row.v.z, row.v.w);
        } else if op == OP_ORBIT {
            // Orbit: round a circle tilted from lying flat toward facing the camera, never turning; Figure
            // (`v.w`) goes across twice a cycle, a figure of eight crossing where it stands. Full Radius is 0.9
            // of the object's size (2026-11-20, user: at 1.5 a Cube grazed the top of the frame as it came near)
            let a = (row.x.x + shifts[k]) * TAU;
            let tilt = row.v.z * 1.5707963;
            let b = mix(sin(a), sin(2.0 * a), row.v.w);
            p = p + row.v.y * 0.9 * vec3f(cos(a), b * sin(tilt), b * cos(tilt));
        } else if op == OP_WOBBLE {
            // Wobble: leaning furthest one way at the cycle's start, the other way halfway
            p = turned(p, axis, row.v.y * cos((row.x.x + shifts[k]) * TAU));
        } else if op == OP_BREATHE {
            // Breathe: smallest at the cycle's start, a smooth swell with no accent
            p = p * (1.0 - row.v.y * 0.3 * cos((row.x.x + shifts[k]) * TAU));
        } else if op == OP_BEND {
            // Bend: the axis laid on an arc round Centre, curving toward the side; Amount 1 a half circle
            let bend = row.v.x * 1.5707963;
            if bend > 1e-4 {
                var f = framed(p, axis);
                let centre = row.v.z * 2.0 - 1.0;
                let angle = (f.x - centre) * bend;
                let side = f.y;
                f.y = side * cos(angle) + (1.0 - cos(angle)) / bend;
                f.x = centre + sin(angle) / bend - side * sin(angle);
                p = unframed(f, axis);
            }
        } else if op == OP_NOISE {
            // Noise: the field slides round a closed loop over Every, so the drift wraps without a seam
            let a = (row.x.x + shifts[k]) * TAU;
            let q = p * mix(1.0, 5.0, row.v.y) + vec3f(cos(a), sin(a), 0.0) * 1.2;
            p = p + vec3f(noise3(q), noise3(q + vec3f(31.4, 0.0, 0.0)), noise3(q + vec3f(0.0, 47.3, 0.0))) * row.v.x * 0.45;
        } else if op == OP_MELT {
            // Melt: the floor is the unit ball's bottom; higher parts sink further, a sliver stays at 1,
            // and the lower a part ends up the further it pools out
            // (clamped only in the factors: a row above may have moved a point out of the ball, and Amount 0
            // must leave it there)
            let h = (p.y + 1.0) * 0.5;
            let low = h * (1.0 - row.v.x * (0.5 + 0.47 * clamp(h, 0.0, 1.0)));
            let up = 1.0 - clamp(low, 0.0, 1.0);
            let pool = 1.0 + row.v.y * row.v.x * 3.0 * up * up * up * up;
            p = vec3f(p.x * pool, low * 2.0 - 1.0, p.z * pool);
        } else if op == OP_SQUEEZE {
            // Squeeze: thinnest at Centre, back to full size toward the ends
            let f = framed(p, axis);
            let h = f.x - (row.v.z * 2.0 - 1.0);
            let s = 1.0 - row.v.x * 0.92 * exp(-h * h * 5.0);
            p = unframed(vec3f(f.x, f.yz * s), axis);
        } else if op == OP_TAPER {
            // Taper: full size at the axis' low end, narrowing to (nearly) a point at its high end
            let f = framed(p, axis);
            let s = max(1.0 - row.v.x * clamp((f.x + 1.0) * 0.5, 0.0, 1.0), 0.02);
            p = unframed(vec3f(f.x, f.yz * s), axis);
        } else if op == OP_GRID {
            // Grid: rows and columns facing the camera, Depth's layers behind, the whole fitted into the unit square
            let d = digit(k, copy);
            let side = max(u32(row.x.z + 0.5), 1u);
            let layers = max(u32(row.x.w + 0.5), 1u);
            let pitch = 2.0 + row.v.y * 4.0;
            let at = vec3f(f32(d % side), f32((d / side) % side), f32(d / (side * side)));
            let middle = vec3f(f32(side - 1u), f32(side - 1u), f32(layers - 1u)) * 0.5;
            let small = 2.0 / (f32(max(side, layers) - 1u) * pitch + 2.0);
            p = (p + (at - middle) * vec3f(pitch, -pitch, -pitch)) * small;
        } else if op == OP_SCATTER {
            // Scatter: each copy turned at random somewhere in a ball Spread wide, all inside the unit ball.
            // Its direction is its own place on a spiral round the ball (evenly apart, so no seed bunches
            // the copies along a line into each other, as fully random ones did at Seed 0, user 2026-11-20),
            // nudged by a seeded jitter, the whole spiral turned by the seed; its distance random from two
            // thirds of the ball's radius out to its edge, evenly by volume
            let seed = pcg(u32(row.v.z * 1000.0 + 0.5));
            let d = digit(k, copy);
            let base = d * 5u;
            let n = max(row.a.y, 1.0);
            let reach = row.v.y * 5.0;
            let z = clamp(1.0 - (f32(d) + 0.2 + chance(seed, base) * 0.6) * 2.0 / n, -1.0, 1.0);
            let around = f32(d) * 2.3999632 + (chance(seed, base + 1u) - 0.5) * 0.8;
            let spiral = vec3f(sqrt(1.0 - z * z) * vec2f(cos(around), sin(around)), z);
            let turn = turned(turned(spiral, 0u, chance(seed, 4096u) * TAU), 1u, chance(seed, 4097u) * TAU);
            let out = turn * pow(mix(0.3, 1.0, chance(seed, base + 2u)), 1.0 / 3.0);
            let spun = turned(turned(p, 0u, chance(seed, base + 3u) * TAU), 1u, chance(seed, base + 4u) * TAU);
            p = (spun + out * reach) / (reach + 1.0);
        } else if op == OP_TRAIL {
            // Trail: Rise (`x.y`, 0.5 none) lifts the older copies, the oldest most, or sinks them
            p.y += (row.x.y - 0.5) * 3.0 * back(k, copy) / max(row.a.y - 1.0, 1.0);
        } else if op == OP_WAVE {
            // Wave: a band starts below the object on the beat and sweeps along Axis past its top by the
            // cycle's end, swelling the points it reaches outward; behind it they ripple back to rest
            let t = fract(row.x.x + shifts[k]);
            let w = mix(0.08, 0.6, row.v.z);
            let h = along(p, axis) - mix(-1.0 - 3.0 * w, 1.0 + 7.0 * w, t);
            let swell = select(exp(h / w) * cos(h / w * 2.5), exp(-h * h / (w * w)), h > 0.0);
            p = p * (1.0 + row.v.x * 0.6 * swell);
        } else if op == OP_TURBULENCE {
            // Turbulence: carried two steps along a curl of the noise (one step only bulges, two curl), its
            // field sliding round Noise's closed circle
            let a = (row.x.x + shifts[k]) * TAU;
            let f = mix(1.0, 4.0, row.v.y);
            let drift = vec3f(cos(a), sin(a), 0.0) * 1.2;
            let reach = row.v.x * 0.35 / f;
            let half = p + swirl(p * f + drift) * reach;
            p = half + swirl(half * f + drift) * reach;
        } else if op == OP_ROLL {
            // Roll: the landed pose (`v`, at step `x.w`) walked to the step the rows below ask for (a
            // Trail's copies back, an Offset's on), then that step's turn over its last Glide share
            var at = row.x.x + shifts[k];
            var q = row.v;
            var step = u32(row.x.w + 0.5);
            for (var n = 0; n < 64 && at < 0.0 && step > 0u; n++) {
                step -= 1u;
                at += 1.0;
                let back = qturn(step, 1.5707963);
                q = qmul(vec4f(-back.xyz, back.w), q);
            }
            for (var n = 0; n < 64 && at >= 1.0; n++) {
                q = qmul(qturn(step, 1.5707963), q);
                step += 1u;
                at -= 1.0;
            }
            let glide = row.x.y;
            let s = clamp((at - (1.0 - glide)) / glide, 0.0, 1.0);
            p = qrotate(qmul(qturn(step, s * s * (3.0 - 2.0 * s) * 1.5707963), q), p);
        } else if op == OP_TUMBLE {
            // Tumble: the turn summed on the CPU round its wandering axis (`v`, a quaternion), walked
            // along the axis' path back for a Trail's copies or on for an Offset's, in eight steps
            var q = row.v;
            let d = shifts[k];
            if abs(d) > 1e-5 {
                for (var i = 0; i < 8; i++) {
                    let half = row.x.y * d / 16.0;
                    let a = tumble_axis(row.x.x + d * (f32(i) + 0.5) / 8.0);
                    q = qmul(vec4f(a * sin(half), cos(half)), q);
                }
            }
            p = qrotate(q, p);
        } else if op == OP_SHAKE {
            // Shake: on the beat a tremor of unrelated sines, dying away by Decay. Counted in beats since the
            // hit (about six swings a beat), so a hit carries several swings at any tempo and a Trail or Offset
            // shows them (sines of the seconds died within one); gone by the cycle's end, so each hit starts still
            let t = fract(row.x.x + shifts[k]);
            let b = t / max(row.x.z, 1e-4);
            let hit = row.v.y * exp(-b * mix(0.8, 7.0, row.v.z)) * (1.0 - smoothstep(0.85, 1.0, t));
            let s = b * TAU;
            let jolt = vec3f(sin(s * 6.0), sin(s * 5.0 + 1.3), sin(s * 7.0 + 2.1) * 0.5) * 0.3 * hit;
            p = turned(p, 2u, sin(s * 5.5 + 0.7) * 0.25 * hit) + jolt;
        } else if op == OP_BURST {
            // Burst: Explode's shards, out on the beat (a 40th of a cycle's attack) and back by Decay
            let t = fract(row.x.x + shifts[k]);
            let hit = exp(-t * mix(3.0, 16.0, row.v.z)) * min(t * 40.0, 1.0);
            p = exploded(p, rest_centre, size, row.v.x * hit, row.v.y, 0.3, row.v.w);
        } else if op == OP_TUNNEL {
            // Tunnel: copies on a spiral two turns long round the line from far behind to just before the
            // camera (on the line itself the nearest would hide the rest), each turned to face out as Ring's;
            // worked out in world units the way the placement turns, so Size and Depth never stop it
            // reaching the front; a copy grows in over its first place at the back and fades over its last
            // (`tunnel_shows`)
            let n = max(row.a.y, 1.0);
            let t = tunnel_at(k, copy);
            let s = max(length(m.model[0].xyz), 1e-4);
            let across = vec3f(m.model[0].x, m.model[1].x, m.model[2].x) / s;
            let up = vec3f(m.model[0].y, m.model[1].y, m.model[2].y) / s;
            let toward = vec3f(m.model[0].z, m.model[1].z, m.model[2].z) / s;
            let a = TAU * 2.0 * t;
            let wall = (across * cos(a) + up * sin(a)) * (0.2 + row.v.z * 2.4);
            let along = toward * mix(-14.0 - m.model[3].z, 3.0 - m.model[3].z, t);
            p = turned(p, 2u, a) * smoothstep(0.0, 1.0 / n, t) + (wall + along) / s;
        } else if op == OP_MIRRORS {
            // Mirrors: pairs round the middle, the second of each mirrored, the object kept upright and
            // moved out by Gap to the middle of its wedge, the whole fitted into the unit ball
            let n = max(row.a.y, 1.0);
            let d = digit(k, copy);
            let r = row.v.y * 4.0;
            let half = 3.14159265 / n;
            var q = (p + vec3f(cos(half), sin(half), 0.0) * r) / (r + 1.0);
            if d % 2u == 1u { q.y = -q.y; }
            p = turned(q, 2u, TAU * (f32(d / 2u) * 2.0 / n + row.v.z));
        } else if op == OP_SLICES {
            // Slices: slabs across Axis, each slid sideways by its own hashed amount for the step, some left
            let f = framed(p, axis);
            let slab = u32(floor(clamp((f.x + 1.0) * 0.5, 0.0, 0.9999) * row.v.y));
            let step = pcg(bitcast<u32>(i32(floor(row.x.x + shifts[k]))));
            let moves = chance(step ^ 0x9e3779b9u, slab) > 0.3;
            let slide = select(0.0, chance(step, slab) * 2.0 - 1.0, moves) * row.v.x * 0.8;
            p = unframed(vec3f(f.x, f.y + slide, f.z), axis);
        } else if op == OP_RIPPLE {
            // Ripple: bands up the object pushed out from its middle (a sphere's normal). Twist tilts a band's
            // height by the sine of the angle round Up (no seam), faded toward the poles where the angle has none;
            // the drift turns that tilt round and moves the bands up, so a cycle wraps
            let a = (row.x.x + shifts[k]) * TAU;
            let r = length(p.xz);
            let around = p.xz / max(r, 1e-4) * smoothstep(0.0, 0.3, r);
            let h = p.y + row.v.z * 0.6 * (around.y * cos(a) + around.x * sin(a));
            let rate = mix(1.0, 12.0, row.v.y) * 3.14159265;
            let wave = sin(h * rate - a);
            let s = 1.0 + row.v.x * 0.3 * wave;
            // the push up and down held so the bands never fold over each other where it runs along the surface (a
            // Cylinder's straight side: its change up the object, |y| × Amount × 0.3 × rate, was 1.2 at the
            // defaults, past 1, and the bands tore through each other; user, 2026-11-20): at most 0.4 (0.7 still
            // left creases). Out from the middle sideways it stays whole, so a Sphere's equator, a Cylinder's side
            // and its caps ripple as before
            let g = min(1.0, 0.4 / max(abs(p.y) * row.v.x * 0.3 * rate, 1e-4));
            p = vec3f(p.x * s, p.y * (1.0 + (s - 1.0) * g), p.z * s);
        } else if op == OP_MORPH {
            // Morph: toward the same point on a shape in the unit ball (Sphere, Cube, a Ring round Up, a Disc),
            // all the way on the beat; Ease 0 holds it there, above it eases back by the cycle's end, sooner
            // the higher (no branch, so a modulated Ease never pops)
            let t = fract(row.x.x + shifts[k]);
            let w = row.v.x * pow(1.0 - t, row.v.z * 6.0);
            let shape = u32(row.v.y + 0.5);
            var aim = p / max(length(p), 1e-5) * 0.8;
            if shape == 1u {
                aim = p / max(max(abs(p.x), max(abs(p.y), abs(p.z))), 1e-5) * 0.6;
            } else if shape == 2u {
                let r = length(p.xz);
                let dir = select(vec2f(1.0, 0.0), p.xz / max(r, 1e-5), r > 1e-5);
                let middle = vec3f(dir.x, 0.0, dir.y) * 0.75;
                let off = p - middle;
                aim = middle + off / max(length(off), 1e-5) * 0.15;
            } else if shape == 3u {
                aim = vec3f(p.x, p.y * 0.04, p.z);
            }
            p = mix(p, aim, w);
        } else if op == OP_SWARM {
            // Swarm: each face (hashed by its centre at rest, so it moves whole) or dot circles its own place
            // on three sines of hashed phases, at sixteenths of a cycle a beat so the 4096-cycle wrap has no
            // seam; Sync draws the phases together and trades the orbit for a leap out on the beat; as far as
            // the mesh's shard reach (`more.w`) of Amount, as Explode's
            let at = row.x.x + shifts[k];
            let beats = at * row.x.y;
            let sync = row.v.y;
            let h = vec3f(hash3(rest_centre), hash3(rest_centre + vec3f(7.1, 0.0, 0.0)), hash3(rest_centre + vec3f(0.0, 3.7, 0.0)));
            let orbit = sin(TAU * (beats * vec3f(0.25, 0.1875, 0.3125) + h * (1.0 - sync)));
            let leap = normalize(rest_centre + vec3f(1e-4)) * exp(-fract(at) * 6.0);
            p = p + (orbit * (1.0 - sync) + leap * sync) * row.v.x * 0.5 * m.more.w;
        } else if op == OP_EQUALIZER {
            // Equalizer: each height along Axis pushed out from it by the spectrum there, low at the bottom,
            // Range of the spectrum over the height; Smooth averages five reads over neighbouring heights.
            // shortcut: height is read in the unit ball (-0.7..0.7 the whole scale), so a small object hears
            // only the middle of the range; measure the object's extent if that shows
            let f = framed(p, axis);
            let h = f.x * 0.7 + 0.5;
            let reach = row.v.w * 0.08;
            let span = mix(0.12, 1.0, row.v.z);
            var level = 0.0;
            for (var n = -2; n <= 2; n++) {
                level += spectrum(clamp(h + f32(n) * reach, 0.0, 1.0) * span) * f32(3 - abs(n));
            }
            p = unframed(vec3f(f.x, f.yz * (1.0 + row.v.x * 1.2 * level / 9.0)), axis);
        } else if op == OP_MAGNET {
            // Magnet: an unseen point going round the object once a cycle, a circle just outside the ball
            // rising and falling twice; points within Reach drawn toward it by Amount but never past it, or
            // pushed off it (Push 1 pulls, 0 pushes, 0.5 neither)
            let a = (row.x.x + shifts[k]) * TAU;
            let d = vec3f(cos(a), 0.35 * sin(2.0 * a), sin(a)) * 1.1 - p;
            let reach = mix(0.3, 2.0, row.v.y);
            let pull = row.v.x * exp(-dot(d, d) / (reach * reach)) * (row.v.w * 2.0 - 1.0);
            p = p + select(normalize(d + vec3f(1e-5)) * pull * 0.6, d * min(pull * 1.5, 0.95), pull > 0.0);
        } else if op == OP_IMPACT {
            // Impact: on the beat a spot hashed from the hit number is struck and a ring of ripples (Wave's
            // swell) spreads from it round the object by the angle from the spot, reaching the far side by about
            // 0.65 of the cycle, dying by Decay (slowly enough at its default to be seen all the way) and gone
            // by the cycle's end, so the next hit starts from rest
            let at = row.x.x + shifts[k];
            let hit = pcg(bitcast<u32>(i32(floor(at))));
            let t = fract(at);
            let z = chance(hit, 0u) * 2.0 - 1.0;
            let around = chance(hit, 1u) * TAU;
            let spot = vec3f(sqrt(1.0 - z * z) * vec2f(cos(around), sin(around)), z);
            let angle = acos(clamp(dot(normalize(p + vec3f(1e-5)), spot), -1.0, 1.0)) / 3.14159265;
            let w = mix(0.04, 0.3, row.v.z);
            let h = angle - t * 1.55;
            let swell = select(exp(h / w) * cos(h / w * 2.5), exp(-h * h / (w * w)), h > 0.0);
            let strength = exp(-t * mix(0.3, 6.0, row.v.w)) * min(t * 40.0, 1.0) * (1.0 - smoothstep(0.8, 1.0, t));
            p = p * (1.0 + row.v.x * 0.8 * swell * strength);
        } else if op == OP_BLOW_AWAY {
            // Blow away: a front sweeps along Axis from below the object past its top over the first 70 % of
            // the cycle; each face it has passed lets go a little later at its own time and is carried off
            // whole (by its centre at rest, so a mesh breaks into shards), outward, along Axis, its own hashed
            // way and along the curl of `swirl`, tumbling about its centre as Explode's shards do, the further
            // the longer since; over the last quarter they fly back, whole on the beat. The hashes are of the
            // centre at rest, so a Trail's shrunk copy breaks the same way
            let t = fract(row.x.x + shifts[k]);
            let c = rest_centre * size;
            let h = vec3f(hash3(rest_centre), hash3(rest_centre + vec3f(7.1, 0.0, 0.0)), hash3(rest_centre + vec3f(0.0, 3.7, 0.0)));
            let front = mix(-1.3, 1.3, t / 0.7);
            let gone = max(front - along(c, axis) - h.x * 0.25, 0.0) * (1.0 - smoothstep(0.75, 1.0, t)) * row.v.x;
            let own = normalize(h - vec3f(0.5) + vec3f(1e-4)) * 0.7;
            let away = normalize(c + vec3f(1e-4)) * 0.5 + unframed(vec3f(1.0, 0.0, 0.0), axis) * 0.8 + own;
            let curl = swirl(c * 1.5 + vec3f(5.3)) * row.v.w * 0.35;
            let spun = turned(p - c, u32(h.y * 2.999), gone * (h.z * 2.0 - 1.0) * 6.0) + c;
            p = spun + (away + curl) * gone * 1.5 * mix(0.6, 1.4, h.x);
        }
    }
    return p;
}
// the shaded point's place in the world, set before `shade` (Beam lights a place, not a direction)
var<private> world_at: vec3f;
fn surface_is(id: f32) -> bool { return abs(m.look.x - id) < 0.5; }
fn light_is(id: f32) -> bool { return abs(m.look.y - id) < 0.5; }
// white at 0, the vivid colour above
fn tint(colour: f32) -> vec3f { return mix(vec3f(1.0), vivid(colour), min(colour * 8.0, 1.0)); }
// a light's Strength as it lights: as it was up to 0.7, rising to twice as bright at 1 (user, 2026-11-19)
fn strong(strength: f32) -> f32 { return strength * (1.0 + smoothstep(0.7, 1.0, strength)); }
// Duo's two lights, from opposite sides, once round per Every (`look.z` its phase), trading sides halfway
fn duo_a() -> vec3f { return normalize(turned(vec3f(-0.9, 0.35, 0.45), 0u, m.look.z * TAU)); }
fn duo_b() -> vec3f { return normalize(turned(vec3f(0.9, 0.35, 0.45), 0u, m.look.z * TAU)); }
// one is Colour, the other Colour moved round the wheel by Second
fn duo_second() -> vec3f { return tint(fract(m.light.z + m.light.w)); }
// what Chrome reflects in direction `r`: only the Light preset, as a surround it shapes (user,
// 2026-11-19: never the layers below). Rough blurs it.
fn surround(r: vec3f) -> vec3f { return surround_at(r, m.surface.x); }
// the same, blurred by `rough` 0..1 (a model's glossy materials reflect it too, by their own gloss)
fn surround_at(r: vec3f, rough: f32) -> vec3f {
    if light_is(LIGHT_NEON_RIM) {
        let behind = pow(max(-r.z * 0.5 + 0.5, 0.0), mix(24.0, 3.0, rough)) * strong(m.light.x) * 3.0;
        return vec3f(0.02) + tint(m.light.z) * behind;
    }
    if light_is(LIGHT_STROBE) {
        // Strobe: the room flashes with it
        let spot = pow(max(dot(r, normalize(vec3f(-0.3, 0.4, 1.0))), 0.0), mix(200.0, 6.0, rough)) * mix(4.0, 1.2, rough);
        let sky = mix(0.1, 0.5, smoothstep(-0.3, 0.6, r.y));
        return vec3f(0.01) + tint(m.light.w) * (spot + sky) * m.look.z * strong(m.light.z) * 1.5;
    }
    if light_is(LIGHT_BACKLIT) {
        // Backlit: a bright wall behind, wider with Spread
        let behind = pow(max(-r.z * 0.5 + 0.5, 0.0), mix(mix(30.0, 6.0, m.light.y), 3.0, rough)) * strong(m.light.x) * 3.0;
        return vec3f(0.02) + tint(m.light.z) * behind;
    }
    if light_is(LIGHT_BEAM) {
        // Beam: one narrow light in front swung across with the sweep, a tall strip as the lit oval is (a
        // round spot was a speck on a mirror ball and missed a flat face)
        let towards = normalize(vec2f(mix(-1.2, 1.2, m.look.z), 1.0));
        let heading = r.xz / max(length(r.xz), 1e-4);
        let off = acos(clamp(dot(heading, towards), -1.0, 1.0));
        let width = mix(0.05, 0.3, m.light.y) + rough * 0.4;
        let strip = exp(-off * off / (width * width)) * (1.0 - smoothstep(0.35, 0.85, abs(r.y)));
        return vec3f(0.02) + tint(m.light.w) * strip * mix(3.0, 1.2, rough) * strong(m.light.z) / 0.8;
    }
    if light_is(LIGHT_DUO) {
        // Duo: its two lights' spots and a soft glow of each round them
        let sharp = mix(200.0, 6.0, rough);
        let gain = mix(4.0, 1.2, rough) * strong(m.light.y) / 0.7;
        let a = pow(max(dot(r, duo_a()), 0.0), sharp) * gain + pow(max(dot(r, duo_a()), 0.0), 2.0) * 0.25;
        let b = pow(max(dot(r, duo_b()), 0.0), sharp) * gain + pow(max(dot(r, duo_b()), 0.0), 2.0) * 0.25;
        return vec3f(0.02) + tint(m.light.z) * a + duo_second() * b;
    }
    let swing = (m.light.y - 0.5) * TAU;
    let key = normalize(turned(vec3f(-0.55, 0.5, 0.7), 0u, swing));
    let spot = pow(max(dot(r, key), 0.0), mix(300.0, 6.0, rough)) * mix(4.0, 1.2, rough);
    // Studio's room: a sky over a dark floor meeting at a sharp horizon, and six tall strip lights round it
    // (the first behind the key), each edge softened by Rough (by its square, so the default 0.2 stays a
    // mirror). A flat face shows a narrow fan of directions (about 15 degrees across), so a soft sky alone
    // left a Cube's faces an even grey; turning, a face now crosses the horizon and strips
    let soft = 0.015 + 0.5 * rough * rough;
    let horizon = smoothstep(-soft, soft, r.y + 0.05);
    let sky = mix(0.08, 0.3, horizon) + horizon * 0.15 * smoothstep(0.0, 0.8, r.y);
    let heading = r.xz / max(length(r.xz), 1e-4);
    let wide = 0.04 + 0.45 * rough * rough;
    var strips = 0.0;
    for (var i = 0; i < 6; i++) {
        let at = turned(normalize(vec3f(-0.55, 0.0, 0.7)), 0u, swing + f32(i) * TAU / 6.0);
        let off = acos(clamp(dot(heading, at.xz), -1.0, 1.0));
        strips += exp(-off * off / (wide * wide));
    }
    strips *= (1.0 - smoothstep(0.45, 0.85, abs(r.y + 0.1))) * mix(1.4, 0.35, rough);
    return tint(m.light.z) * (spot + sky + strips) * strong(m.light.x) / 0.7;
}
fn shade(n: vec3f, view: vec3f) -> vec3f {
    if surface_is(SURFACE_CHROME) {
        let r = reflect(-view, n);
        let glance = 1.0 - max(dot(n, view), 0.0);
        let fresnel = 0.6 + 0.4 * pow(glance, 5.0);
        // Sheen (`surface.z`) moves Colour round the wheel toward the edges; how far from silver stays
        // Colour's own (as `tint`), so it fades in with Colour from 0 instead of jumping
        let hue = m.surface.y + m.surface.z * glance * 0.7;
        return surround(r) * fresnel * mix(vec3f(1.0), vivid(hue), min(m.surface.y * 8.0, 1.0));
    }
    if light_is(LIGHT_NEON_RIM) {
        // Neon rim: dark from the front, light from behind round the edge
        let edge = 1.0 - abs(dot(n, view));
        let rim = pow(edge, mix(6.0, 0.8, m.light.y)) * strong(m.light.x) * 2.5;
        return vec3f(0.004) + tint(m.light.z) * rim;
    }
    if light_is(LIGHT_STROBE) {
        // Strobe: lit from the front by the flash (`look.z`, held on the CPU to 3 a second), dark between
        let key = normalize(vec3f(-0.3, 0.4, 1.0));
        let lit = (max(dot(n, key), 0.0) * 0.9 + 0.2) * m.look.z * strong(m.light.z) * 1.6;
        return vec3f(0.004) + tint(m.light.w) * lit;
    }
    if light_is(LIGHT_BACKLIT) {
        // Backlit: light from behind and above wraps round the edge by Spread; the front stays dark
        let behind = normalize(vec3f(0.0, 0.45, -1.0));
        let spread = m.light.y;
        let wrap = max((dot(n, behind) + spread) / (1.0 + spread), 0.0);
        let rim = pow(1.0 - abs(dot(n, view)), mix(9.0, 2.0, spread)) * max(n.y * 0.5 + 0.6, 0.0);
        return vec3f(0.005) + tint(m.light.z) * (wrap * 0.3 + rim * 1.8) * strong(m.light.x) / 0.7;
    }
    if light_is(LIGHT_BEAM) {
        // Beam: a narrow spot from the front, a tall oval, swept from beyond the object's left to beyond its
        // right once a cycle (`look.z` its phase), so the jump back happens off the object
        let size = length(m.model[0].xyz);
        let width = mix(0.06, 0.5, m.light.y) * size;
        let reach = size + width * 3.0;
        let across = m.model[3].x + mix(-reach, reach, m.look.z);
        let d = vec2f((world_at.x - across) / width, (world_at.y - m.model[3].y) / (width * 2.5));
        let spot = exp(-dot(d, d));
        return vec3f(0.006) + tint(m.light.w) * (max(n.z, 0.0) * 0.8 + 0.25) * spot * strong(m.light.z) * 1.6;
    }
    if light_is(LIGHT_DUO) {
        // Duo: two lights from opposite sides, each wrapping a little round the edge, with a gloss
        let s = strong(m.light.y) / 0.7;
        let a = (max((dot(n, duo_a()) + 0.15) / 1.15, 0.0) + pow(max(dot(reflect(-duo_a(), n), view), 0.0), 30.0) * 0.4) * s;
        let b = (max((dot(n, duo_b()) + 0.15) / 1.15, 0.0) + pow(max(dot(reflect(-duo_b(), n), view), 0.0), 30.0) * 0.4) * s;
        return vec3f(0.01) + tint(m.light.z) * a + duo_second() * b;
    }
    // Studio: soft light from the front left with a gentle fill, swung round by Turn
    let swing = (m.light.y - 0.5) * TAU;
    let key = normalize(turned(vec3f(-0.55, 0.5, 0.7), 0u, swing));
    let fill = normalize(turned(vec3f(0.7, -0.15, 0.5), 0u, swing));
    let strength = strong(m.light.x) / 0.7;
    let diffuse = (max(dot(n, key), 0.0) * 0.85 + max(dot(n, fill), 0.0) * 0.25) * strength + 0.06;
    let shine = pow(max(dot(reflect(-key, n), view), 0.0), 40.0) * 0.3 * strength;
    return tint(m.light.z) * (diffuse + shine);
}";
