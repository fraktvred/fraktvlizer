// An oscilloscope in XY mode. The beam is the particles: dot i sits at point i / count along this frame's
// stretch of the figure, so the dots are spaced evenly in time, as a beam's are. They are drawn brightest-wins
// over the last frame's, dimmed by the trail (`GeneratorDef::beam`), which is a tube's phosphor: a still
// figure keeps its brightness, a moving one leaves fading ghosts. The state is not used: every dot is a
// function of its number and the clock.
fn sim(uv: vec2f) -> vec4f { return vec4f(0.0); }
fn scope_liss(t: f32, q: i32) -> vec3f {
    var fs = array(vec3f(2.0, 3.0, 4.0), vec3f(3.0, 4.0, 5.0), vec3f(3.0, 5.0, 7.0), vec3f(5.0, 6.0, 7.0));
    let f = fs[q];
    return vec3f(sin(f.x * t), sin(f.y * t + 0.6), sin(f.z * t + 1.1)) * 0.8;
}
fn scope_rose(t: f32, q: i32) -> vec3f {
    let k = 3.0 + 2.0 * f32(q);
    let r = cos(k * t) * (0.7 + 0.3 * cos(3.0 * k * t));
    return vec3f(r * cos(t), r * sin(t), 0.35 * sin(2.0 * k * t)) * 0.95;
}
fn scope_globe(s: f32, q: i32) -> vec3f {
    var ws = array(8.0, 14.0, 22.0, 34.0);
    let th = 3.14159265 * (1.0 - abs(2.0 * s - 1.0));
    let ph = s * 6.2831853 * ws[q];
    return vec3f(sin(th) * cos(ph), cos(th), sin(th) * sin(ph)) * 0.85;
}
fn scope_knot(t: f32, q: i32) -> vec3f {
    var ks = array(vec2f(2.0, 3.0), vec2f(3.0, 5.0), vec2f(2.0, 7.0), vec2f(3.0, 8.0));
    let k = ks[q];
    let r = 0.55 + 0.28 * cos(k.y * t);
    return vec3f(r * cos(k.x * t), 0.28 * sin(k.y * t), r * sin(k.x * t));
}
fn scope_star(t: f32, q: i32) -> vec3f {
    var ms = array(4.0, 6.0, 9.0, 12.0);
    let m = ms[q];
    let z = 0.55 * vec2f(cos(t), sin(t)) + 0.3 * vec2f(cos(-m * t), sin(-m * t))
        + 0.15 * vec2f(cos((2.0 * m + 1.0) * t), sin((2.0 * m + 1.0) * t));
    return vec3f(z, 0.25 * sin(m * t));
}
// decays inwards, then the beam flies back out along the same spiral, faint since it is fast
fn scope_harmonograph(s: f32, q: i32) -> vec3f {
    let n = 8.0 + f32(q) * 6.0;
    let v = select(1.0 - (s - 0.94) / 0.06, s / 0.94, s < 0.94);
    let t = v * 6.2831853 * n;
    let a = exp(-2.5 * v);
    let drift = u.time;
    return vec3f(
        sin(2.01 * t + drift * 0.4) * a + 0.3 * sin(3.0 * t) * a * a,
        sin(3.003 * t) * a + 0.3 * sin(2.0 * t + drift * 0.3) * a * a,
        sin(1.5 * t) * a * 0.5,
    ) * 0.8;
}
fn scope_coil(s: f32, q: i32) -> vec3f {
    var ws = array(10.0, 16.0, 24.0, 36.0);
    let v = 1.0 - abs(2.0 * s - 1.0);
    let t = s * 6.2831853 * ws[q];
    return vec3f((v * 2.0 - 1.0) * 1.1, cos(t) * 0.38, sin(t) * 0.38);
}
// a superformula star whose spikes sharpen with the bass
fn scope_burst(t: f32, q: i32) -> vec3f {
    var ms = array(5.0, 7.0, 9.0, 12.0);
    let m = ms[q];
    let n1 = 0.25 + 0.6 * (1.0 - spectrum(0.06));
    let a = pow(abs(cos(m * t / 4.0)), 0.35) + pow(abs(sin(m * t / 4.0)), 0.35);
    let r = pow(a, -1.0 / n1);
    return vec3f(r * cos(t), r * sin(t), 0.3 * cos(m * t) * r) * 0.92;
}
fn scope_shape(id: i32, s: f32, q: i32) -> vec3f {
    let t = s * 6.2831853;
    switch id {
        case 0: { return scope_liss(t, q); }
        case 1: { return scope_rose(t, q); }
        case 2: { return scope_globe(s, q); }
        case 3: { return scope_knot(t, q); }
        case 4: { return scope_star(t, q); }
        case 5: { return scope_harmonograph(s, q); }
        case 6: { return scope_coil(s, q); }
        default: { return scope_burst(t, q); }
    }
}
fn scope_kick() -> f32 { return exp(-fract(u.beat) * 6.0); }
// the figure at s (0..1 round it), turned in 3D and projected, in uv
fn scope_at(s0: f32) -> vec2f {
    let s = fract(s0);
    // Figure: floor(p * 8 + 0.5); 0 changes to the next every 2 bars, morphing over a beat
    let span = 2.0 * bar_beats();
    let k = floor(u.beat / span);
    let figure = i32(floor(u.p.x * 8.0 + 0.5));
    var now = figure - 1;
    var before = now;
    if figure == 0 {
        now = i32(k % 8.0);
        before = i32((k + 7.0) % 8.0);
    }
    // Detail: floor(p * 3 + 0.5)
    let q = i32(floor(u.p.y * 3.0 + 0.5));
    var p = mix(scope_shape(before, s, q), scope_shape(now, s, q), smoothstep(0.0, 1.0, u.beat - k * span));
    // React: the spectrum shakes it along its length, the kick pops it
    p *= 1.0 + u.p.w * 0.35 * (spectrum(0.5 + 0.5 * sin(s * 6.2831853 * 3.0)) - 0.3);
    p *= 1.0 + 0.07 * scope_kick() * u.p.w;
    // Spin: turn_so_far(u.p.z * 0.45) radians round the upright, with a slow nod
    let turn = turn_so_far(u.p.z * 0.45);
    let ay = spin(turn);
    let ax = spin(0.35 + 0.4 * sin(turn * 0.33));
    p = vec3f(ay.x * p.x - ay.y * p.z, p.y, ay.y * p.x + ay.x * p.z);
    p = vec3f(p.x, ax.x * p.y - ax.y * p.z, ax.y * p.y + ax.x * p.z);
    let f = 2.6 / (2.6 + p.z) * 0.41;
    return vec2f(0.5 + p.x * f / u.aspect, 0.5 - p.y * f);
}
// Write: above 0 the beam draws only a stretch of the figure at a time, going round every 2 beats
fn scope_window() -> f32 { return mix(1.0, 0.035, u.q[0].y); }
fn scope_start() -> f32 { return select(0.0, fract(u.beat * 0.5), u.q[0].y > 0.001); }
fn particle(state: vec4f, i: u32) -> Dot {
    // `PARTICLE_STATE`, 256 × 256 (a constant, not the texture's size: a patch node has no texture)
    let count = 65536.0;
    let win = scope_window();
    let s = scope_start() + f32(i) / count * win;
    let at = scope_at(s);
    // A beam spends the same time on every stretch, so where it moves slowly it burns bright. Measured over the
    // stretch a 3000-segment drawing would give a segment, in pixels of a 540-line picture: about 1 at a
    // usual speed, more where the beam is slow, a faint thread where it races.
    let seg = length((scope_at(s + win / 3000.0) - at) * vec2f(u.aspect, 1.0)) * 540.0;
    let lit = pow(max(seg, 0.25) / 3.0, -0.9) * (1.0 + 0.8 * scope_kick() * u.p.w);
    // Brightest-wins, a dot closer to its neighbours than half the beam's sigma adds nothing: every 2^k-th dot is
    // kept, k as large as keeps them that close, so the kept ones nest as the beam speeds up (1.7 to 1.1 ms at 4K).
    let gap = seg / 540.0 * 3000.0 / count;
    let sigma = 1.5 / 540.0;
    let stride = u32(exp2(clamp(floor(log2(0.5 * sigma / max(gap, 1e-9))), 0.0, 6.0)));
    // a dot of radius 2 sigma; green carries the place round the figure for the rainbow (`gen`)
    return Dot(at, select(0.0, 2.0 * sigma, i % stride == 0u), vec3f(lit, lit * fract(s), 0.0));
}
fn gen(uv: vec2f, t: f32) -> vec3f {
    let a = dots(uv);
    let c = 1.0 - exp(-a.r * 1.1);
    let along = a.g / max(a.r, 1e-5);
    // Colour 0 white, 0.5 one colour picked by Hue, 1 a rainbow along the beam; the hottest parts stay white
    let one = min(u.q[0].z * 2.0, 1.0);
    let spread = max(u.q[0].z * 2.0 - 1.0, 0.0);
    let tint = mix(wheel(u.q[0].w), vivid(u.q[0].w + along + t * 0.02), spread);
    return mix(vec3f(c), tint * c + vec3f(pow(c, 4.0)) * 0.6, one);
}
