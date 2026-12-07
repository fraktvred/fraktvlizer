// A gyroid's walls `thick` wide, `k` lattice cells to 2π, with a round shaft bored along z for the camera.
fn lattice_map(p: vec3f, k: f32, thick: f32) -> f32 {
    let q = p * k;
    // the gyroid's value is no distance: it changes up to about 1.8 a unit, hence the 0.55
    let wall = (abs(dot(sin(q), cos(q.yzx))) - thick) / k * 0.55;
    return max(wall, 0.55 - length(p.xy));
}
// A flight through a lattice of curved walls painted with the picture, under one hard light.
fn fx(uv: vec2f) -> vec3f {
    let s = (uv - 0.5) * vec2f(u.aspect, -1.0);
    let kick = exp(-fract(u.beat) * 7.0);
    let k = mix(0.7, 2.6, u.p.x);
    let thick = 0.08 + u.p.y * 0.6 + kick * u.q[0].y * 0.2;
    // Pace 0 is its own pace (a cell every 10 seconds); above, floor(p * 4.99) picks a cell every
    // 8 / 4 / 2 / 1 beats: 16 / exp2(k). The lattice and its paint repeat every cell, so only the
    // fraction moves the camera.
    let pace = floor(u.p.z * 4.99);
    let travel = fract(select(u.time * 0.1, u.beat / in_bars(16.0 / exp2(pace)), pace > 0.5));
    let ro = vec3f(0.0, 0.0, travel * 6.2831853 / k);
    // the camera rolls slowly as it flies
    let roll = u.beat * 0.06;
    let rd = normalize(vec3f(cos(roll) * s.x + sin(roll) * s.y, cos(roll) * s.y - sin(roll) * s.x, 1.0));
    var t = 0.0;
    var hit = false;
    for (var i = 0; i < 90; i++) {
        let m = lattice_map(ro + rd * t, k, thick);
        if m < 0.0015 { hit = true; break; }
        t += m;
        if t > 14.0 { break; }
    }
    let p = ro + rd * t;
    let e = vec2f(0.0015, -0.0015);
    let n = normalize(e.xyy * lattice_map(p + e.xyy, k, thick) + e.yyx * lattice_map(p + e.yyx, k, thick)
        + e.yxy * lattice_map(p + e.yxy, k, thick) + e.xxx * lattice_map(p + e.xxx, k, thick));
    // The picture from the side the wall faces most, 1 + floor(p * 3.99) pairs of it and its mirror image to
    // a cell: a whole number, so the paint is the same in every cell.
    let a = abs(n);
    let cells = p * k / 6.2831853;
    let flat = select(select(cells.xy, cells.zx, a.y > a.z), cells.yz, a.x > a.y && a.x > a.z);
    let q = 1.0 - abs(fract(flat * (1.0 + floor(u.p.w * 3.99))) * 2.0 - 1.0);
    let towards = max(dot(n, normalize(vec3f(-0.5, 0.7, -0.6))), 0.0);
    let lit = towards * towards * 1.5;
    // Body: the lit wall itself, where the picture is black
    let colour = (src(q) * (0.45 + 1.3 * lit) + u.q[0].x * 0.12 * lit) * exp(-t * 0.16);
    return select(vec3f(0.0), colour, hit);
}
