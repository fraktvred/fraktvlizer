fn fx(uv: vec2f) -> vec3f {
    // X and Y place the picture, wrapping round; each beat moves it on by Jump
    let at = vec2f(u.p.x, u.p.y) + floor(u.beat) * vec2f(u.p.z, u.p.w);
    return src(fract(uv - at));
}
