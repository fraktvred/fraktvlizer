fn fx(uv: vec2f) -> vec3f {
    // the picture as a floor (and a ceiling) running to a horizon across the middle;
    // modulate Scroll with a Saw LFO to travel over it
    let y = uv.y - 0.5;
    let ay = max(abs(y), 1e-3);
    let z = mix(0.15, 0.6, u.p.x) / ay;
    let w = vec2f((uv.x - 0.5) * z * 2.0 + 0.5, z + u.p.y * 4.0);
    let fog = smoothstep(0.0, mix(0.02, 0.3, u.p.z), ay);
    return src(1.0 - abs(fract(w * 0.5) * 2.0 - 1.0)) * fog * select(u.p.w, 1.0, y > 0.0);
}
