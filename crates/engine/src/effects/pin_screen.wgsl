fn pin_luma(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
// The picture as a pin screen, the toy of sliding pins: a square pin on every cell of a grid, as high as the
// picture is bright there and in its colour, seen from above. The ray is walked from cell to cell, so every
// pin is met exactly.
fn fx(uv: vec2f) -> vec3f {
    // 24 + floor(p * 96) pins across
    let across = floor(24.0 + u.p.x * 96.0);
    let grid = vec2f(across, across / u.aspect);
    let kick = exp(-fract(u.beat) * 7.0);
    // the tallest a pin can be, in pins
    let top = grid.y * (0.02 + 0.3 * u.p.y) * (1.0 + 0.5 * kick * u.q[0].x);
    let s = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let tilt = u.p.z * 1.1;
    let sway = sin(u.time * 0.5) * u.p.w * 0.6;
    // far enough that the grid fills the frame seen straight down
    let ro = grid.y * 1.5 * vec3f(sin(sway) * sin(tilt), cos(tilt), cos(sway) * sin(tilt));
    let fw = normalize(-ro);
    let rt = normalize(cross(fw, vec3f(0.0, 0.0, -1.0)));
    let up = cross(rt, fw);
    // the camera is above the pins at any Tilt, so every ray goes down
    let rd = normalize(fw * 1.5 + rt * s.x + up * s.y);
    let start = ro + rd * ((top - ro.y) / rd.y);
    var cell = floor(start.xz);
    let sgn = vec2f(select(1.0, -1.0, rd.x < 0.0), select(1.0, -1.0, rd.z < 0.0));
    let inv = 1.0 / max(abs(rd.xz), vec2f(0.00001));
    var side = ((cell + 0.5 + 0.5 * sgn) - start.xz) * sgn * inv;
    var along = 0.0;
    // a pin's top is its full colour, its two pairs of sides darker
    var face = 1.0;
    var done = false;
    var col = vec3f(0.0);
    // The walk reads the picture at every step, which WGSL allows only where every pixel takes the same steps:
    // so the count comes from the values alone (the cells the steepest ray crosses under `top`, 0.6 being the
    // widest a ray leans off the camera's axis), and a ray that has met its pin walks on without looking.
    let count = i32(min(top * tan(min(tilt + 0.6, 1.45)) * 1.5 + 4.0, 110.0));
    for (var i = 0; i < 110; i++) {
        if i >= count { break; }
        let q = (cell + 0.5) / grid + 0.5;
        let inside = q.x >= 0.0 && q.x <= 1.0 && q.y >= 0.0 && q.y <= 1.0;
        let colour = src(clamp(q, vec2f(0.0), vec2f(1.0)));
        let h = select(0.0, pin_luma(colour) * top, inside);
        // came into this cell below its pin's top (its side, crossed on the last step), or comes down onto its top
        let enters = start.y + rd.y * along <= h;
        let lands = (h - start.y) / rd.y <= min(side.x, side.y);
        if !done && (enters || lands) {
            done = true;
            col = select(vec3f(0.0), colour * select(1.0, face, enters), inside);
        }
        if !done {
            if side.x < side.y {
                along = side.x;
                side.x += inv.x;
                cell.x += sgn.x;
                face = 0.5;
            } else {
                along = side.y;
                side.y += inv.y;
                cell.y += sgn.y;
                face = 0.25;
            }
        }
    }
    return col;
}
