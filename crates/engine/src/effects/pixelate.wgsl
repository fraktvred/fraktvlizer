fn fx(uv: vec2f) -> vec3f {
    let rows = mix(200.0, 4.0, u.p.x);
    let cells = vec2f(rows * u.aspect, rows);
    return src((floor(uv * cells) + 0.5) / cells);
}
