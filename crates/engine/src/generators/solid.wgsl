fn gen(uv: vec2f, t: f32) -> vec3f {
    let hue = wheel(u.p.x);
    return mix(vec3f(1.0), hue, u.p.y) * u.p.z;
}
