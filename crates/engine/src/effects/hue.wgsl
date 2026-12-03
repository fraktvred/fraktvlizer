fn fx(uv: vec2f) -> vec3f {
    // rotate the colour around the grey axis
    let c = src(uv);
    let k = vec3f(0.57735);
    let a = u.p.x * 6.28318;
    return c * cos(a) + cross(k, c) * sin(a) + k * dot(k, c) * (1.0 - cos(a));
}
