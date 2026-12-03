fn fx(uv: vec2f) -> vec3f {
    // a dot per cell of a turned grid, as big as the picture is bright there
    let rows = mix(120.0, 12.0, u.p.x);
    let a = u.p.z * 1.5707963;
    let q = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let p = vec2f(q.x * cos(a) + q.y * sin(a), -q.x * sin(a) + q.y * cos(a)) * rows;
    let cell = floor(p) + 0.5;
    let back = cell / rows;
    let centre = vec2f(back.x * cos(a) - back.y * sin(a), back.x * sin(a) + back.y * cos(a)) / vec2f(u.aspect, 1.0) + 0.5;
    let c = src(centre);
    let luma = dot(c, vec3f(0.2126, 0.7152, 0.0722));
    let radius = sqrt(luma) * 0.7;
    let ink = 1.0 - smoothstep(radius - 0.08, radius + 0.08, length(p - cell));
    // Colour 0 is white dots, 1 dots in the picture's colour at full strength
    let tint = mix(vec3f(1.0), c / max(max(c.r, max(c.g, c.b)), 1e-3), u.p.y);
    return tint * ink;
}
