fn fx(uv: vec2f) -> vec3f {
    // a bulging tube: the picture curves away towards black corners
    let q = uv * 2.0 - 1.0;
    let w = q * (1.0 + u.p.x * 0.3 * dot(q, q)) * 0.5 + 0.5;
    let inside = select(0.0, 1.0, all(w >= vec2f(0.0)) && all(w <= vec2f(1.0)));
    let edge = clamp(w * (1.0 - w), vec2f(0.0), vec2f(1.0));
    let vignette = mix(1.0, clamp(pow(edge.x * edge.y * 16.0, 0.3), 0.0, 1.0), u.p.y);
    let scan = mix(1.0, 0.55 + 0.45 * cos(w.y * 6.2831853 * 180.0), u.p.z);
    return src(w) * inside * vignette * scan;
}
