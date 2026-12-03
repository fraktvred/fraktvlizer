fn gen(uv: vec2f, t: f32) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let r = max(length(p), 0.0001);
    // each beat pushes the spin on by 0.6, fast right after the beat and easing out; it never
    // jumps (a kick added to the angle snapped it backwards on every beat, which read as judder)
    let push = floor(u.beat) + (1.0 - exp(-fract(u.beat) * 4.0)) / (1.0 - exp(-4.0));
    let arms = 1.0 + floor(u.p.x * 8.0); // whole, or the spiral breaks where the angle wraps
    let v = sin(atan2(p.y, p.x) * arms + log(r) * u.p.y * 18.0 - t * 2.5 - push * 0.6);
    return vec3f(smoothstep(-0.25, 0.25, v) * smoothstep(0.0, 0.06, r));
}
