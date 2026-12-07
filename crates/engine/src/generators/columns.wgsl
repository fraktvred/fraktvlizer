fn columns_hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// How high the column on `cell` stands, up to `top`: a ripple running out from the middle, a full swing every
// two beats, mixed by Ripple with a slow swing of the column's own.
fn columns_height(cell: vec2f, t: f32, top: f32) -> f32 {
    let wave = 0.5 + 0.5 * sin(length(cell + 0.5) * 0.55 - u.beat * 3.14159265);
    let own = 0.5 + 0.5 * sin(t * (0.4 + 1.6 * columns_hash(cell.yx)) + columns_hash(cell) * 6.2831853);
    return (0.08 + 0.92 * mix(own, wave, u.p.z)) * top;
}
// A floor of square columns, one on every cell of a grid, seen from above at an angle. The ray is walked from
// cell to cell, so every column is met exactly: no march steps to tune, no soft edges.
fn gen(uv: vec2f, t: f32) -> vec3f {
    let top = 0.5 + u.p.y * 6.0;
    let s = (uv - 0.5) * vec2f(u.aspect, -1.0);
    // Turn: turn_so_far(u.p.w * 0.03) turns round the middle
    let a = turn_so_far(u.p.w * 0.03) * 6.2831853;
    let dist = 8.0 + u.p.x * 40.0;
    let ro = vec3f(cos(a) * dist, top + dist * (0.25 + u.q[0].x * 1.2), sin(a) * dist);
    let fw = normalize(vec3f(0.0, top * 0.5, 0.0) - ro);
    let rt = normalize(cross(fw, vec3f(0.0, 1.0, 0.0)));
    let up = cross(rt, fw);
    let rd = normalize(fw * 1.5 + rt * s.x + up * s.y);
    // the camera is above the columns: a ray that does not go down meets none
    if rd.y >= 0.0 { return vec3f(0.0); }
    // from where the ray comes down to the tallest a column can be
    let before = (top - ro.y) / rd.y;
    let start = ro + rd * before;
    var cell = floor(start.xz);
    let sgn = vec2f(select(1.0, -1.0, rd.x < 0.0), select(1.0, -1.0, rd.z < 0.0));
    let inv = 1.0 / max(abs(rd.xz), vec2f(0.00001));
    // how far along the ray the next wall across x and across z lies
    var side = ((cell + 0.5 + 0.5 * sgn) - start.xz) * sgn * inv;
    var along = 0.0;
    var nrm = vec3f(0.0, 1.0, 0.0);
    var hit = -1.0;
    var h = 0.0;
    for (var i = 0; i < 110; i++) {
        h = columns_height(cell, t, top);
        // came into this cell below its column's top: its side, crossed on the last step
        if start.y + rd.y * along <= h {
            hit = along;
            break;
        }
        let onto = (h - start.y) / rd.y;
        if onto <= min(side.x, side.y) {
            hit = onto;
            nrm = vec3f(0.0, 1.0, 0.0);
            break;
        }
        if side.x < side.y {
            along = side.x;
            side.x += inv.x;
            cell.x += sgn.x;
            nrm = vec3f(-sgn.x, 0.0, 0.0);
        } else {
            along = side.y;
            side.y += inv.y;
            cell.y += sgn.y;
            nrm = vec3f(0.0, 0.0, -sgn.y);
        }
    }
    if hit < 0.0 { return vec3f(0.0); }
    let at = start + rd * hit;
    let rel = h / top;
    // tops white, one pair of sides grey, the other nearly black
    var v = select(select(0.14, 0.42, abs(nrm.x) > 0.5), 1.0, nrm.y > 0.5);
    if nrm.y > 0.5 {
        // a dark rim round each top keeps neighbours of one height apart
        let f = fract(at.xz);
        v *= smoothstep(0.0, 0.07, min(min(f.x, 1.0 - f.x), min(f.y, 1.0 - f.y)));
    }
    // Colour 0 is white; it fades in over the first tenth, then turns the hue
    let tint = mix(vec3f(1.0), vivid(rel * 0.35 + u.q[0].y), smoothstep(0.0, 0.1, u.q[0].y));
    return v * (0.25 + 0.75 * rel) * exp(-(before + hit) / (dist * 4.0)) * tint;
}
