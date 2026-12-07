fn hall_rot(v: vec2f, a: f32) -> vec2f {
    let c = cos(a);
    let s = sin(a);
    return vec2f(c * v.x + s * v.y, c * v.y - s * v.x);
}
// A flight down a hall of square columns, one in the middle of every cell of the floor's grid, the camera on
// the line between two rows. The ray is walked from cell to cell, so every column is met exactly.
fn fx(uv: vec2f) -> vec3f {
    let s = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let kick = exp(-fract(u.beat) * 7.0);
    // half a column's width, in cells
    let w = min((0.08 + u.p.x * 0.3) * (1.0 + 0.3 * kick * u.q[0].x), 0.46);
    // Pace 0 is its own pace (a cell every 4 seconds); above, floor(p * 4.99) picks a cell every
    // 8 / 4 / 2 / 1 beats: 16 / exp2(k). Every cell is alike, so only the fraction moves the camera.
    let pace = floor(u.p.y * 4.99);
    let travel = fract(select(u.time * 0.25, u.beat / in_bars(16.0 / exp2(pace)), pace > 0.5));
    let ro = vec2f(0.0, travel);
    // Sway: the camera looks left and right and back every 16 beats
    let rd0 = normalize(vec3f(s, 1.1));
    let turned = hall_rot(rd0.xz, u.p.z * 0.8 * sin(u.beat / in_bars(16.0) * 6.2831853));
    let d = select(turned, vec2f(0.00001), abs(turned) < vec2f(0.00001));
    let sg = sign(d);
    let inv = 1.0 / abs(d);
    var cell = floor(ro + vec2f(0.0, 0.0001));
    var side = ((cell + 0.5 + 0.5 * sg) - ro) * sg * inv;
    var th = -1.0;
    var face = vec2f(0.0);
    var c = vec2f(0.0);
    for (var i = 0; i < 48; i++) {
        c = cell + 0.5;
        let tn = (c - w * sg - ro) / d;
        let tf = (c + w * sg - ro) / d;
        let t0 = max(tn.x, tn.y);
        if t0 < min(tf.x, tf.y) && t0 > 0.0 {
            th = t0;
            face = select(vec2f(0.0, -sg.y), vec2f(-sg.x, 0.0), tn.x > tn.y);
            break;
        }
        if side.x < side.y {
            side.x += inv.x;
            cell.x += sg.x;
        } else {
            side.y += inv.y;
            cell.y += sg.y;
        }
    }
    let at = ro + d * th;
    // the whole picture across a face, reading left to right from where the camera stands, and stacked
    // upwards in its own shape, every other copy mirrored so the copies meet without a seam
    let across = select(0.5 - face.y * (at.x - c.x) / (2.0 * w), 0.5 + face.x * (at.y - c.y) / (2.0 * w), abs(face.x) > 0.5);
    let up = 1.0 - abs(fract((rd0.y * th / (w / u.aspect) * 0.5 + 0.5) * 0.5) * 2.0 - 1.0);
    // the faces along the hall darker than those across it, all fading into the dark with distance
    let shade = select(1.0, 0.55, abs(face.x) > 0.5) * exp(-th * (0.04 + u.p.w * 0.45));
    return select(vec3f(0.0), (src(vec2f(across, 1.0 - up)) + 0.04) * shade, th > 0.0);
}
