fn fx(uv: vec2f) -> vec3f {
    // Axis: left onto right, right onto left, top onto bottom, bottom onto top, four ways, diagonal
    let mode = u32(u.p.x * 5.99);
    // about the frame's middle, or a 3D object's own centre (`effect_centre`); 0 in a clip, so exactly as before
    let shift = effect_centre() - 0.5;
    let at = uv - shift;
    var w = at;
    if mode == 0u || mode == 4u { w.x = 0.5 - abs(at.x - 0.5); }
    if mode == 1u { w.x = 0.5 + abs(at.x - 0.5); }
    if mode == 2u || mode == 4u { w.y = 0.5 - abs(at.y - 0.5); }
    if mode == 3u { w.y = 0.5 + abs(at.y - 0.5); }
    // a true 45° line through the middle: swapping uv's x and y on a wide frame ran the line corner to corner
    // and stretched the mirrored half (2026-11-20); what lands past the frame's edge is folded back in,
    // where the edge would smear into stripes
    let p = (at - 0.5) * vec2f(u.aspect, 1.0);
    if mode == 5u && p.y > p.x { w = 1.0 - abs(1.0 - abs(p.yx / vec2f(u.aspect, 1.0) + 0.5)); }
    return src(w + shift);
}
