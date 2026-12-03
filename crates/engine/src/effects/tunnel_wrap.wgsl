fn hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// How far the box at wall place (`around`, `depth`) stands out of the wall, as a share of its radius: a grid
// of 6 cells per picture across and 8 per picture deep, each a box inset from its cell, some left flat.
fn tunnel_block(around: f32, depth: f32, pairs: f32, tallest: f32) -> f32 {
    let at = vec2f(around * 6.0, depth * 8.0);
    let inside = abs(fract(at) - 0.5);
    // wraps with the ring, so the cell where the angle restarts is the same box on both sides
    let cell = vec2f(floor(at.x) - floor(floor(at.x) / (pairs * 6.0)) * pairs * 6.0, floor(at.y));
    let h = hash(cell);
    return select(0.0, tallest * h, h > 0.35 && max(inside.x, inside.y) < 0.38);
}
fn fx(uv: vec2f) -> vec3f {
    // the picture as the tunnel's wall: its x runs around, its y into the depth
    let screen = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let k = 0.1 + u.p.x * 0.6;
    // Sides at 0 is round, above it a polygon of 3 to 11 sides; it glides, so between two counts
    // (and from round to 3) the walls morph
    let sides = 2.0 + u.p.w * 9.0;
    let square = clamp(sides - 2.0, 0.0, 1.0);
    let pairs = 1.0 + floor(u.p.z * 7.0 + 0.5);
    // Twist turns the walls with the picture on them: the picture moves round by `z * Twist / 2`
    // rings of `pairs`, z = k / r
    let twist = k * u.p.y * 3.14159265 / pairs;
    // Roll turns the cross-section after the bend, so the tunnel spins round its own axis while
    // Bend and Lift keep pointing where they point on screen
    let aim = tunnel_aim(u.q[0].x, u.q[0].y);
    let bent = tunnel_bent(screen, aim, max(sides, 3.0), square, twist, u.q[0].w);
    let p = tunnel_turn(bent, u.q[1].z * 6.2831853);
    // How far it has flown, in picture lengths. Pace 0 is its own pace (half a length a second);
    // above, floor(p * 4.99) picks one length every 8 / 4 / 2 / 1 beats: 16 / exp2(k)
    let pace = floor(u.q[1].y * 4.99);
    let travel = select(u.time * 0.5, u.beat / in_bars(16.0 / exp2(pace)), pace > 0.5);
    let r = tunnel_hole(tunnel_ring(p, max(sides, 3.0), square, twist, u.q[0].w), u.q[0].w);
    let angle = atan2(p.x, p.y);
    let ring = (angle / 6.2831853 + 0.5) * pairs;
    // The wall at depth z shows at radius k / z, a box of height h at k * (1 - h) / z. Blocks marches
    // the eye's ray from where it reaches the tallest tops (radius 1 - tallest) out to the bare wall,
    // so near boxes hide the ones behind them, then halves onto the face it meets.
    let tallest = u.q[1].x * 0.5;
    var z = k / r;
    var lit = 1.0;
    if (tallest > 0.0) {
        var lo = k * (1.0 - tallest) / r;
        var hi = z;
        let dz = (hi - lo) / 32.0;
        for (var i = 1; i <= 32; i++) {
            let at = lo + dz * f32(i);
            if (r * at / k >= 1.0 - tunnel_block(ring + at * u.p.y * 0.5, (at + travel) * 0.5, pairs, tallest)) {
                hi = at;
                lo = at - dz;
                break;
            }
        }
        for (var i = 0; i < 8; i++) {
            let mid = (lo + hi) * 0.5;
            let solid = r * mid / k >= 1.0 - tunnel_block(ring + mid * u.p.y * 0.5, (mid + travel) * 0.5, pairs, tallest);
            if (solid) { hi = mid; } else { lo = mid; }
        }
        z = hi;
        let h = tunnel_block(ring + z * u.p.y * 0.5, (z + travel) * 0.5, pairs, tallest);
        // on a top the ray's radius is 1 - h; on a box's front face it lies between that and 1
        let face = clamp((r * z / k - (1.0 - h)) / max(h, 0.0001), 0.0, 1.0);
        // tops lighter the taller they stand, the bare wall between them darker, faces darkest; faded in
        // over the first quarter of Blocks, so modulating it up from 0 does not flicker the whole tunnel
        let shade = select(mix(0.55, 1.0, h / tallest), 0.3, face > 0.15);
        lit = mix(1.0, shade, min(u.q[1].x * 4.0, 1.0));
    }
    // Repeat is 1 to 8 pairs of the picture and its mirror image around, and it is mirrored
    // on into the depth too, so a picture that does not tile (a video) still has no seam
    let around = ring + z * u.p.y * 0.5;
    let far = tunnel_far(r, 0.02, 0.3, u.q[0].z, u.q[0].w);
    return src(abs(fract(vec2f(around, (z + travel) * 0.5)) * 2.0 - 1.0)) * far * lit;
}
