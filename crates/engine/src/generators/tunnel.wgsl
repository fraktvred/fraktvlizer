fn gen(uv: vec2f, t: f32) -> vec3f {
    // Sides makes the tunnel's shape a polygon of 4 to 16 sides, so its rings and its corner
    // lines both follow; between two counts (it glides) both morph. Measured from straight up
    // so every count is the same left and right; 4 sides is max(|x|, |y|).
    let n = 4.0 + u.q[0].x * 12.0;
    let p = tunnel_bent((uv - 0.5) * vec2f(u.aspect, 1.0), tunnel_aim(u.q[0].y, u.q[0].z), n, u.p.w, 0.0, 0.0);
    let r = tunnel_hole(mix(length(p), tunnel_shape(p, n), u.p.w), u.q[1].x);
    let k = 0.1 + u.p.x * 1.0;
    let z = k / r + t * 2.0;
    // rings crowd towards the centre, so their soft edge widens with depth to stay smooth
    let w = clamp(k * 0.002 / (r * r), 0.01, 0.46);
    let ring = smoothstep(0.46 - w, 0.46, abs(fract(z) - 0.5));
    // past its default the corner lines also widen: as hairlines only their brightness
    // changed, which read as a slider that does nothing
    let ew = 0.004 * (1.0 + max(u.p.z - 0.35, 0.0) * 8.0);
    // distance to the nearest corner's line, times sqrt 2 as |x| - |y| measured it; `a` is the
    // angle from the nearest side's middle. Between two counts both sets of lines cross-fade.
    var edge = 0.0;
    for (var more = 0.0; more < 2.0; more += 1.0) {
        let sector = 6.2831853 / (floor(n) + more);
        let a = abs(fract((atan2(p.x, p.y) + 6.2831853) / sector + 0.5) - 0.5) * sector;
        let corner = length(p) * sin(sector * 0.5 - a) * 1.41421;
        edge += (1.0 - smoothstep(ew * 0.375, ew, corner)) * abs(1.0 - more - fract(n));
    }
    edge *= u.p.w;
    let kick = exp(-fract(u.beat) * 5.0);
    return vec3f((ring * (1.0 - u.p.y + u.p.y * kick) + edge * u.p.z) * tunnel_far(r, 0.01, 0.3, u.q[0].w, u.q[1].x));
}
