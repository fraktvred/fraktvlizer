fn fx(uv: vec2f) -> vec3f {
    let c = src(uv);
    // less a step as well as a share: in 8 bits x * 0.97 rounds back up below 16/255, a grey ghost
    let last = max(prev(uv) - 1.0 / 255.0, vec3f(0.0));
    let keep = u.p.x * 0.97;
    // Lighten keeps what was brighter, so moving lights leave tails on any background
    return select(mix(c, last, keep), max(c, last * keep), u.p.y >= 0.5);
}
