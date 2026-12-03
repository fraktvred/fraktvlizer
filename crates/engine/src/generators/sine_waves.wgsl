fn gen(uv: vec2f, t: f32) -> vec3f {
    // 1 + floor(p * 39) lines
    let n = 1.0 + floor(u.p.x * 39.0);
    let height = u.p.y * 0.25;
    let w = 6.2831853 * mix(0.5, 8.0, u.p.z);
    let bend = u.q[0].x * 0.15;
    let wide = 0.0008 + u.q[0].y * 0.012;
    var out = vec3f(0.0);
    for (var i = 0; i < i32(n); i++) {
        let k = f32(i);
        let roll = w * uv.x - t * 1.2 + k * u.p.w * 3.14159265;
        let sway = 2.7 * uv.x + t * 0.31 + k * 0.05;
        let y = (k + 0.5) / n + height * sin(roll) + bend * sin(sway);
        // the slope in screen units, so the line keeps its width where it is steep
        let slope = (height * w * cos(roll) + bend * 2.7 * cos(sway)) / u.aspect;
        let d = abs(uv.y - y) / sqrt(1.0 + slope * slope);
        let lit = smoothstep(wide + 0.0012, wide, d);
        out = max(out, lit * mix(vec3f(1.0), vivid(k / n), u.q[0].z));
    }
    return out;
}
