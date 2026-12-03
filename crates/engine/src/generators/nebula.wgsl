fn nebula_turn(v: vec2f, a: f32) -> vec2f { return vec2f(v.x * cos(a) - v.y * sin(a), v.x * sin(a) + v.y * cos(a)); }
fn gen(uv: vec2f, t: f32) -> vec3f {
    let kick = u.p.z * exp(-fract(u.beat) * 4.0);
    let sp = (uv - 0.5) * vec2f(u.aspect, 1.0);
    var dir = normalize(vec3f(sp * 0.8, 1.0));
    let xz = nebula_turn(dir.xz, t * 0.021);
    dir = vec3f(xz.x, dir.y, xz.y);
    let xy = nebula_turn(dir.xy, t * 0.013);
    dir = vec3f(xy, dir.z);
    let lurch = u.p.z * 0.01 * (floor(u.beat) + smoothstep(0.0, 0.4, fract(u.beat)));
    let origin = vec3f(1.0 + t * 0.003, 0.5 + t * 0.002, 0.5 + t * 0.006 + lurch);
    let fold = mix(0.46, 0.58, u.p.x);
    let glow = mix(0.001, 0.008, u.p.y);
    var light = vec3f(0.0);
    var fade = 1.0;
    for (var k = 0; k < 18; k++) {
        let s = 0.1 + f32(k) * 0.1;
        var q = origin + dir * s * 0.5;
        q = abs(q - 1.7 * floor(q / 1.7) - 0.85);
        var last = 0.0;
        var jumps = 0.0;
        for (var i = 0; i < 16; i++) {
            q = abs(q) / max(dot(q, q), 1e-6) - fold;
            let l = length(q);
            jumps += abs(l - last);
            last = l;
        }
        // dark dust past the nearest steps, so far stars sit behind clouds
        let dust = max(0.0, 0.3 - jumps * jumps * 0.001);
        if k > 5 { fade *= 1.0 - dust; }
        let tint = mix(vec3f(1.0), vivid(s * 0.3 + t * 0.01), u.p.w);
        light += tint * fade * (0.3 + jumps * jumps * jumps * glow * s);
        fade *= 0.75;
    }
    return clamp(light * 0.01 * (1.0 + 0.8 * kick), vec3f(0.0), vec3f(1.0));
}
