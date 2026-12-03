fn fx(uv: vec2f) -> vec3f {
    // the last frame, grown (Zoom above 0.5) or shrunk and turned about the centre, fading as it goes: the
    // frame's, or a 3D object's own (`effect_centre`; 0 in a clip, so exactly as before)
    let shift = effect_centre() - 0.5;
    let k = 1.0 - (u.p.y - 0.5) * 0.1;
    let a = (u.p.z - 0.5) * 0.2;
    let q = (uv - shift - 0.5) * vec2f(u.aspect, 1.0) * k;
    let w = vec2f(q.x * cos(a) - q.y * sin(a), q.x * sin(a) + q.y * cos(a)) / vec2f(u.aspect, 1.0) + 0.5 + shift;
    let inside = select(0.0, 1.0, all(w >= vec2f(0.0)) && all(w <= vec2f(1.0)));
    // less a step as well as a share, so echoes reach black in 8 bits too (x * 0.98 rounds back up)
    var last = max(prev(w) - 1.0 / 255.0, vec3f(0.0)) * inside * mix(0.6, 0.98, u.p.x);
    // Key: echoes fainter than Key * 0.8 are dropped, with a short soft edge; 0 keeps them all
    let faint = dot(last, vec3f(0.2126, 0.7152, 0.0722));
    last *= select(smoothstep(u.q[0].x * 0.8, u.q[0].x * 0.8 + 0.04, faint), 1.0, u.q[0].x <= 0.0);
    // Hue turns each echo a little further round the colour wheel
    let h = u.p.w * 0.5;
    let g = vec3f(0.57735);
    let tinted = last * cos(h) + cross(g, last) * sin(h) + g * dot(g, last) * (1.0 - cos(h));
    return max(src(uv), tinted);
}
