fn clover_hash(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
// Distance to a four-lobed clover's outline (negative inside), in a cell of side 1: four overlapping
// discs round the middle and one in it, so the waist between lobes is a soft notch, not a hole.
fn clover_dist(p: vec2f) -> f32 {
    // lobes only just overlapping their neighbours (0.25 apart, 0.28 across), so the notches between them are deep
    let a = 0.18;
    let r = 0.14;
    var d = length(p) - 0.12;
    d = min(d, length(p - vec2f(a, 0.0)) - r);
    d = min(d, length(p + vec2f(a, 0.0)) - r);
    d = min(d, length(p - vec2f(0.0, a)) - r);
    d = min(d, length(p + vec2f(0.0, a)) - r);
    return d;
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    // Size: 3 to 12 rows of tiles down the frame, on a lattice turned 45°, so the rows sit offset like bricks
    // (two rows of tiles to each unit of p)
    let n = 1.5 + u.p.x * 4.5;
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0) * n;
    let k = 0.70710678;
    let g = vec2f(p.x + p.y, p.y - p.x) * k * 1.41421356;
    let cell = floor(g) + 0.5;
    // the cell's middle back on screen; the clover stands upright about it
    let mid = vec2f(cell.x - cell.y, cell.x + cell.y) * 0.5;
    // in cell units (a cell's side is 1 / √2 on screen)
    let local = (p - mid) * 1.41421356;
    // about 1.5 pixels of a 1080-line picture, in cell units, for the edges
    let aa = n * 2.1 / 1080.0;
    let d = clover_dist(local);
    // Outline: 0.012 to 0.06 of a cell
    let w = 0.012 + u.p.z * 0.048;
    let line = 1.0 - smoothstep(w - aa, w + aa, abs(d));
    let inside = 1.0 - smoothstep(-aa, aa, d + w);
    // the seams between cells, a hair wide
    let f = abs(fract(g) - 0.5);
    let seam = smoothstep(0.5 - aa * 1.2, 0.5, max(f.x, f.y));

    // Pattern: the first quarter picks a new one every bar, then sparkle, sweep, rings
    let picked = floor(u.p.y * 3.99);
    let mode = select(picked - 1.0, floor(clover_hash(vec2f(floor(u.beat / bar_beats()), 5.0)) * 3.0), picked < 0.5);
    // Rate: floor(p * 4 + 0.5), a step every in_bars(exp2(3 - k)) beats: 2 bars, a bar, 2 beats, a beat, half a beat
    let every = in_bars(exp2(3.0 - floor(u.q[0].y * 4.0 + 0.5)));
    let b = u.beat / every;
    let beat = fract(b);
    let sparkle = step(0.8, clover_hash(cell + floor(b) * 13.7)) * (1.0 - 0.6 * beat);
    let sweep = exp(-abs(fract((cell.x - cell.y) * 0.06 - b * 0.25) - 0.5) * 14.0);
    let ring = exp(-abs(length(mid) - beat * n) * 1.2) * (1.0 - beat * 0.7);
    let lit = select(select(ring, sweep, mode < 1.5), sparkle, mode < 0.5);

    // Colour 0 is white; it fades in over the first tenth, then each tile takes a hue near the value's
    let colour = smoothstep(0.0, 0.1, u.q[0].x);
    let tint = mix(vec3f(1.0), vivid(u.q[0].x + clover_hash(cell * 1.7 + 3.0) * 0.35), colour);
    // Base: the unlit tiles' outlines and the seams glow dimly
    let base = u.p.w * 0.35;
    let shape = line + inside * 0.35 * lit;
    // Ground: the surface between the tiles, barely lit and a little brighter towards the middle (0 black); a
    // tile's inside only a little darker than it, so a tile reads by its outline and not as a black shape on grey
    // (user, 2026-11-24: at 0.45 with black insides it was a clubs wallpaper, not the reference)
    let c = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let ground = u.q[0].z * 0.16 * (1.0 - 0.6 * min(dot(c, c) * 2.0, 1.0));
    return tint * (shape * max(lit, base) + seam * base * 0.25) + vec3f(ground * (1.0 - 0.45 * inside));
}
