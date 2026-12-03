// A log spiral on the sphere round `pole`: the angle round the pole times `arms`, plus the log of the distance
// from it times `twist`. Arms are whole, or the spiral breaks where the angle wraps.
fn sphere_spiral(s: vec3f, pole: vec3f, arms: f32, twist: f32, phase: f32) -> f32 {
    let side = normalize(cross(pole, vec3f(0.0, 1.0, 0.0)));
    let up = cross(side, pole);
    let turn = atan2(dot(s, up), dot(s, side));
    let away = acos(clamp(dot(s, pole), -1.0, 1.0));
    // the log is held off the pole, where its rings would grow finer than a pixel
    return cos(arms * turn + twist * log(away + 0.15) + phase);
}

fn gen(uv: vec2f, t: f32) -> vec3f {
    // the frame is an equirectangular sphere: across is longitude, down is latitude, pole to pole
    let lon = (uv.x - 0.5) * 6.2831853;
    let lat = (0.5 - uv.y) * 3.14159265;
    var s = vec3f(cos(lat) * sin(lon), sin(lat), cos(lat) * cos(lon));
    // Tilt turns the sphere about the left-right axis, up to a quarter turn, bringing the poles into the middle
    let tilt = u.q[0].x * 1.5707963;
    s = vec3f(s.x, s.y * cos(tilt) - s.z * sin(tilt), s.y * sin(tilt) + s.z * cos(tilt));
    // two poles wander the sphere on slow figures of their own, never through the up axis the frame is built from
    let a = normalize(vec3f(sin(t * 0.13), 0.55 * sin(t * 0.07), cos(t * 0.13)));
    let b = normalize(vec3f(-cos(t * 0.11), -0.5 * cos(t * 0.05), sin(t * 0.11)));
    let arms = 2.0 + floor(u.p.x * 22.0);
    let counter = 2.0 + floor(u.p.y * 22.0);
    let twist = mix(0.0, 8.0, u.p.z);
    // the two spirals wind opposite ways; where they cross they make a lattice of diamonds that slides as the
    // poles move, and their product sweeps on each beat
    let push = floor(u.beat) + (1.0 - exp(-fract(u.beat) * 4.0)) / (1.0 - exp(-4.0));
    let f = sphere_spiral(s, a, arms, twist, -t * 0.8) * sphere_spiral(s, b, -counter, twist, t * 0.6);
    // Bands rings the crossings into 1 to 6 contour lines, which ripple outward on the beat
    let bands = 1.0 + u.p.w * 5.0;
    let v = cos(3.14159265 * bands * f - push * 1.2);
    let light = smoothstep(-0.2, 0.2, v);
    return light * mix(vec3f(1.0), vivid(f * 0.5 + t * 0.02), u.q[0].y);
}
