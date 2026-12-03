//! The CPU half of every Animate, Deform and Clone preset: its op id and how `Engine::rows` packs it
//! into a row of the mesh pass's values. The GPU half is its branch in `MESH_CHAIN` (`chain.rs`).

use super::*;

/// Declares each id as a Rust constant and lists it with its preset's name, so the WGSL constants
/// (`ids_wgsl`) and the lookup by name (`id_of`) come from the same numbers.
macro_rules! ids {
    ($list:ident: $($id:ident = $number:literal $name:literal),* $(,)?) => {
        // an id only the shaders test (Chrome, X-ray) has no use in Rust, but is listed for them
        $(#[allow(dead_code)]
        pub(super) const $id: f32 = $number as f32;)*
        pub(super) const $list: &[(&str, &str, u32)] = &[$((stringify!($id), $name, $number)),*];
    };
}

// A row's operation (`Row::a.x`, `OP_<id>` in WGSL), one per Animate, Deform and Clone preset built.
// 5 was Bounce, removed (user, 2026-11-20: too silly); a new row takes a number of its own. Ids are
// only on the GPU, never in show files.
ids!(OPS:
    SPIN = 1 "Spin",
    TWIST = 2 "Twist",
    RING = 3 "Ring",
    PULSE = 4 "Pulse",
    EXPLODE = 6 "Explode",
    ORBIT = 7 "Orbit",
    WOBBLE = 8 "Wobble",
    BREATHE = 9 "Breathe",
    BEND = 10 "Bend",
    NOISE = 11 "Noise",
    MELT = 12 "Melt",
    SQUEEZE = 13 "Squeeze",
    TAPER = 14 "Taper",
    GRID = 15 "Grid",
    SCATTER = 16 "Scatter",
    TRAIL = 17 "Trail",
    WAVE = 18 "Wave",
    TURBULENCE = 19 "Turbulence",
    ROLL = 20 "Roll",
    TUMBLE = 21 "Tumble",
    SHAKE = 22 "Shake",
    BURST = 23 "Burst",
    TUNNEL = 24 "Tunnel",
    MIRRORS = 25 "Mirrors",
    SLICES = 26 "Slices",
    RIPPLE = 27 "Ripple",
    MORPH = 33 "Morph",
    SWARM = 28 "Swarm",
    EQUALIZER = 32 "Equalizer",
    MAGNET = 29 "Magnet",
    IMPACT = 30 "Impact",
    BLOW_AWAY = 31 "Blow away",
);

// The surface (`look.x`, `SURFACE_<id>` in WGSL): 0 solid, then one id per Surface preset; the
// shaders test them as `surface_is`.
ids!(SURFACES:
    WIREFRAME = 1 "Wireframe",
    CHROME = 2 "Chrome",
    PARTICLES = 3 "Particles",
    POINTS = 4 "Points",
    TOON = 5 "Toon",
    HOLOGRAM = 6 "Hologram",
    BEADS = 7 "Beads",
    VOXELS = 8 "Voxels",
    DISSOLVE = 9 "Dissolve",
    XRAY = 10 "X-ray",
    IRIDESCENT = 11 "Iridescent",
);

// The light (`look.y`, `LIGHT_<id>` in WGSL): 0 Studio, then one per Light preset (`light_is`).
ids!(LIGHTS:
    NEON_RIM = 1 "Neon rim",
    STROBE = 2 "Strobe",
    BACKLIT = 3 "Backlit",
    BEAM = 4 "Beam",
    DUO = 5 "Duo",
);

/// The id of the preset called `name` in `list`, 0 (solid, Studio) for none.
pub(super) fn id_of(list: &[(&str, &str, u32)], name: Option<&str>) -> f32 {
    list.iter().find(|(_, preset, _)| Some(*preset) == name).map_or(0.0, |(_, _, number)| *number as f32)
}

/// The ids as WGSL constants (`OP_SPIN: u32`, `SURFACE_TOON: f32`, `LIGHT_DUO: f32`), put before
/// `MESH_CHAIN` as `vivid_wgsl` is, so the shaders name them and never repeat a number.
pub(super) fn ids_wgsl() -> String {
    let mut wgsl = String::new();
    for (id, _, number) in OPS {
        wgsl += &format!("const OP_{id}: u32 = {number}u;\n");
    }
    for (id, _, number) in SURFACES {
        wgsl += &format!("const SURFACE_{id}: f32 = {number}.0;\n");
    }
    for (id, _, number) in LIGHTS {
        wgsl += &format!("const LIGHT_{id}: f32 = {number}.0;\n");
    }
    wgsl
}

/// What kind of preset a child is; None for a name this build has no preset of.
pub(super) fn kind_of(child: &Child) -> Option<PresetKind> {
    preset(&child.kind).map(|def| def.kind)
}

/// The presets that move each face whole, by its centre at rest (`rest_centre` in `MESH_CHAIN::run`).
pub(super) const BY_FACE: [&str; 4] = ["Explode", "Burst", "Swarm", "Blow away"];

/// Whether a row reads each face's centre, so the faces can't draw from shared corners (`Draw::shared`).
pub(super) fn reads_face_centres(object: &Object) -> bool {
    running(object).take(MOST_ROWS).any(|child| BY_FACE.contains(&child.kind.as_str()))
}

/// The children that run as rows (`Engine::rows`), in order: Animate, Deform, Clone and Clip, on.
fn running(object: &Object) -> impl Iterator<Item = &Child> {
    let row = |kind: PresetKind| !kind.one_only() && kind != PresetKind::Post;
    object.children.iter().filter(move |child| child.enabled && kind_of(child).is_some_and(row))
}

/// The children `Engine::rows` leaves out, by id: rows past `MOST_ROWS`, and cloners held to one
/// copy since the copies would pass `MOST_COPIES`. Read at their stored values (modulation aside).
pub fn not_drawn(object: &Object) -> Vec<u32> {
    let mut dropped = Vec::new();
    let mut copies = 1u32;
    for (row, child) in running(object).enumerate() {
        if row >= MOST_ROWS {
            dropped.push(child.id);
        } else if let Some(def) = preset(&child.kind)
            && let Some(wanted) = copies_wanted(def.name, |index| {
                child.params.get(index).map_or_else(|| def.params.get(index).map_or(0.0, |(_, default)| *default), |param| param.value)
            })
        {
            if copies * wanted > MOST_COPIES {
                dropped.push(child.id);
            } else {
                copies *= wanted;
            }
        }
    }
    dropped
}

/// The copies a cloner preset makes at its values, None for a preset that is not a cloner.
fn copies_wanted(name: &str, value: impl Fn(usize) -> f32) -> Option<u32> {
    let count = || crate::presets::COUNT.index(value(0)) as u32 + 2;
    match name {
        "Ring" | "Scatter" | "Trail" | "Tunnel" => Some(count()),
        "Mirrors" => Some(crate::presets::mirror_copies(value(0))),
        "Grid" => Some(count() * count() * (crate::presets::LAYERS.index(value(2)) as u32 + 1)),
        _ => None,
    }
}

/// An Axis value as the shader's axis number (0 up, 1 across, 2 toward).
fn axis(value: f32) -> f32 {
    crate::presets::AXES.index(value) as f32
}

/// A preset's first four values this frame (defaults where a child has fewer), zeros for none.
pub(super) fn four(child: Option<(Option<&crate::presets::PresetDef>, &[crate::Param])>, signals: &Signals) -> [f32; 4] {
    let Some((Some(def), params)) = child else { return [0.0; 4] };
    std::array::from_fn(|index| if index < def.params.len() { def.value(params, index, signals) } else { 0.0 })
}

/// Where Tumble's axis points `at` its cycles of Every: three sines of unrelated rates, so it wanders
/// every way and never comes round to the same path. The same as `tumble_axis` in `MESH_CHAIN`, which
/// walks a Trail's copies back along it.
fn tumble_axis(at: f64) -> [f64; 3] {
    let tau = std::f64::consts::TAU;
    let a = [(tau * at + 0.3).sin(), 0.8 * (tau * at * 0.618).cos(), (tau * at * 0.382 + 1.7).sin()];
    let length = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(1e-6);
    a.map(|c| c / length)
}

/// `pose` turned further by `angle` round `axis` (world-fixed, applied after it), normalised.
fn tumbled(pose: [f64; 4], axis: [f64; 3], angle: f64) -> [f64; 4] {
    let (s, c) = (angle * 0.5).sin_cos();
    let [ax, ay, az, aw] = [axis[0] * s, axis[1] * s, axis[2] * s, c];
    let [bx, by, bz, bw] = pose;
    let q = [
        aw * bx + bw * ax + ay * bz - az * by,
        aw * by + bw * ay + az * bx - ax * bz,
        aw * bz + bw * az + ax * by - ay * bx,
        aw * bw - ax * bx - ay * by - az * bz,
    ];
    let length = q.iter().map(|c| c * c).sum::<f64>().sqrt().max(1e-12);
    q.map(|c| c / length)
}

/// One row of the mesh pass's values, `struct Row` in `MESH_UNIFORM`: `a` = (op, a cloner's count,
/// its stride in the copy number, the axis: 0 up, 1 across, 2 toward), `v` = its values, `x` = what
/// the CPU works out for it. A row with a count is a cloner, its Offset always in `v.w`. Timed rows
/// keep their phase in `x.x` and their cycles a beat in `x.z`. Each op has one constructor here whose
/// text says what its slots hold; its branch in `MESH_CHAIN::run` reads the same slots.
pub(super) struct Row {
    a: [f32; 4],
    v: [f32; 4],
    x: [f32; 4],
}

impl Row {
    /// Floats a row takes in the mesh pass's values.
    pub(super) const FLOATS: usize = 12;

    pub(super) fn floats(&self) -> [f32; 12] {
        let [a, v, x] = [self.a, self.v, self.x];
        [a[0], a[1], a[2], a[3], v[0], v[1], v[2], v[3], x[0], x[1], x[2], x[3]]
    }

    /// Not a cloner, nothing worked out on the CPU.
    fn still(op: f32, axis: f32, v: [f32; 4]) -> Row {
        Row { a: [op, 0.0, 0.0, axis], v, x: [0.0; 4] }
    }

    /// A timed row: `phase` (of the beat over Every, or cycles so far) in `x.x`, 1 in `x.y`, cycles a beat in `x.z`.
    fn timed(op: f32, axis: f32, v: [f32; 4], phase: f32, every: f32) -> Row {
        Row { a: [op, 0.0, 0.0, axis], v, x: [phase, 1.0, 1.0 / every, 0.0] }
    }

    /// A cloner of `count` copies, `stride` the copies the cloners above it make.
    fn cloner(op: f32, count: f32, stride: f32, v: [f32; 4], x: [f32; 4]) -> Row {
        Row { a: [op, count, stride, 0.0], v, x }
    }

    /// Spin: its steady angle so far in `x.x` (summed on the CPU), its turns a cycle in `x.y`, cycles a
    /// beat in `x.z`, its Back's warp (`presets::spin_hurry`, 0 for none) in `x.w`: the shader warps the
    /// angle after a Trail's or Offset's shift, so ghosts and copies follow the same uneven turn.
    fn spin(axis: f32, angle: f32, per_cycle: f32, every: f32, hurry: f32) -> Row {
        Row { a: [SPIN, 0.0, 0.0, axis], v: [0.0; 4], x: [angle, per_cycle, 1.0 / every, hurry] }
    }

    /// Twist: Amount, Falloff and Centre in `v.x`, `v.z`, `v.w`.
    fn twist(axis: f32, amount: f32, falloff: f32, centre: f32) -> Row {
        Row::still(TWIST, axis, [amount, 0.0, falloff, centre])
    }

    /// Ring: its values (Count, Radius, Turn, Offset) in `v`, Rise and Shrink in `x.x` and `x.y`.
    fn ring(count: f32, stride: f32, v: [f32; 4], rise: f32, shrink: f32) -> Row {
        Row::cloner(RING, count, stride, v, [rise, shrink, 0.0, 0.0])
    }

    /// Grid: its values (Count, Spacing, Depth, Offset) in `v`, its copies a side in `x.z`, its layers in `x.w`.
    fn grid(count: f32, stride: f32, v: [f32; 4], side: f32, layers: f32) -> Row {
        Row::cloner(GRID, count, stride, v, [0.0, 0.0, side, layers])
    }

    /// Scatter: its values (Count, Spread, Seed, Offset) in `v`.
    fn scatter(count: f32, stride: f32, v: [f32; 4]) -> Row {
        Row::cloner(SCATTER, count, stride, v, [0.0; 4])
    }

    /// Mirrors: its values (Count, Gap, Turn, Offset) in `v`.
    fn mirrors(count: f32, stride: f32, v: [f32; 4]) -> Row {
        Row::cloner(MIRRORS, count, stride, v, [0.0; 4])
    }

    /// Tunnel: its values (Count, Every, Radius, Offset) in `v`, its places so far (round its count)
    /// in `x.x`, 1 in `x.y`, cycles a beat in `x.z`.
    fn tunnel(count: f32, stride: f32, v: [f32; 4], places: f32, every: f32) -> Row {
        Row::cloner(TUNNEL, count, stride, v, [places, 1.0, 1.0 / every, 0.0])
    }

    /// Trail: its values (Count, Gap, Fade, Offset) in `v`, Shrink and Rise in `x.x` and `x.y`, its Gap in beats in `x.z`.
    fn trail(count: f32, stride: f32, v: [f32; 4], shrink: f32, rise: f32, gap_beats: f32) -> Row {
        Row::cloner(TRAIL, count, stride, v, [shrink, rise, gap_beats, 0.0])
    }

    /// Pulse: Every, Amount, Decay and Stretch in `v`.
    fn pulse(axis: f32, v: [f32; 4], phase: f32, every: f32) -> Row {
        Row::timed(PULSE, axis, v, phase, every)
    }

    /// Orbit: Every, Radius, Tilt and Figure in `v`.
    fn orbit(v: [f32; 4], phase: f32, every: f32) -> Row {
        Row::timed(ORBIT, 0.0, v, phase, every)
    }

    /// Wobble: Every, Amount and its Axis value in `v.x` to `v.z`.
    fn wobble(axis: f32, v: [f32; 4], phase: f32, every: f32) -> Row {
        Row::timed(WOBBLE, axis, v, phase, every)
    }

    /// Breathe: Every and Amount in `v.x` and `v.y`.
    fn breathe(v: [f32; 4], phase: f32, every: f32) -> Row {
        Row::timed(BREATHE, 0.0, v, phase, every)
    }

    /// Shake: Every, Amount and Decay in `v.x` to `v.z`.
    fn shake(v: [f32; 4], phase: f32, every: f32) -> Row {
        Row::timed(SHAKE, 0.0, v, phase, every)
    }

    /// Burst: Amount, Tumble, Decay and Gravity in `v` (Every only sets the phase).
    fn burst(v: [f32; 4], phase: f32, every: f32) -> Row {
        Row::timed(BURST, 0.0, v, phase, every)
    }

    /// Morph: Amount in `v.x`, its Shape's index (`MORPH_SHAPES`) in `v.y`, Ease in `v.z`.
    fn morph(amount: f32, shape: f32, ease: f32, phase: f32, every: f32) -> Row {
        Row::timed(MORPH, 0.0, [amount, shape, ease, 0.0], phase, every)
    }

    /// Swarm: Amount and Sync in `v.x` and `v.y`, its cycles so far in `x.x`, its Every in beats in `x.y`.
    fn swarm(amount: f32, sync: f32, at: f32, every: f32) -> Row {
        Row { a: [SWARM, 0.0, 0.0, 0.0], v: [amount, sync, 0.0, 0.0], x: [at, every, 1.0 / every, 0.0] }
    }

    /// Slices: Amount in `v.x`, its slabs in `v.y`, its cycles so far in `x.x`.
    fn slices(axis: f32, amount: f32, slabs: f32, at: f32, every: f32) -> Row {
        Row::timed(SLICES, axis, [amount, slabs, 0.0, 0.0], at, every)
    }

    /// Equalizer: Amount in `v.x`, Range in `v.z`, Smooth in `v.w`; no phase.
    fn equalizer(axis: f32, amount: f32, range: f32, smooth: f32) -> Row {
        Row::still(EQUALIZER, axis, [amount, 0.0, range, smooth])
    }

    /// Magnet: Amount, Reach, Every and Push in `v`.
    fn magnet(v: [f32; 4], phase: f32, every: f32) -> Row {
        Row::timed(MAGNET, 0.0, v, phase, every)
    }

    /// Blow away: Amount, Every, its Axis value and Swirl in `v`.
    fn blow_away(axis: f32, v: [f32; 4], phase: f32, every: f32) -> Row {
        Row::timed(BLOW_AWAY, axis, v, phase, every)
    }

    /// Impact: Amount, Every, Width and Decay in `v`, its hits so far in `x.x`.
    fn impact(v: [f32; 4], at: f32, every: f32) -> Row {
        Row::timed(IMPACT, 0.0, v, at, every)
    }

    /// Explode: Amount, Tumble, Chaos and Gravity in `v`.
    fn explode(v: [f32; 4]) -> Row {
        Row::still(EXPLODE, 0.0, v)
    }

    /// Bend: Amount, its Axis value and Centre in `v.x` to `v.z`.
    fn bend(axis: f32, v: [f32; 4]) -> Row {
        Row::still(BEND, axis, v)
    }

    /// Squeeze: Amount, its Axis value and Centre in `v.x` to `v.z`.
    fn squeeze(axis: f32, v: [f32; 4]) -> Row {
        Row::still(SQUEEZE, axis, v)
    }

    /// Taper: Amount and its Axis value in `v.x` and `v.y`.
    fn taper(axis: f32, v: [f32; 4]) -> Row {
        Row::still(TAPER, axis, v)
    }

    /// Melt: Amount and Spread in `v.x` and `v.y`.
    fn melt(v: [f32; 4]) -> Row {
        Row::still(MELT, 0.0, v)
    }

    /// Noise: Amount, Scale and Every in `v.x` to `v.z`; its drift's phase in `x.x`.
    fn noise(v: [f32; 4], phase: f32, every: f32) -> Row {
        Row::timed(NOISE, 0.0, v, phase, every)
    }

    /// Wave: Amount, Every and Width in `v.x` to `v.z`.
    fn wave(axis: f32, v: [f32; 4], phase: f32, every: f32) -> Row {
        Row::timed(WAVE, axis, v, phase, every)
    }

    /// Ripple: Amount, Frequency and Twist in `v.x` to `v.z`.
    fn ripple(v: [f32; 4], phase: f32, every: f32) -> Row {
        Row::timed(RIPPLE, 0.0, v, phase, every)
    }

    /// Turbulence: Amount, Scale and Every in `v.x` to `v.z`.
    fn turbulence(v: [f32; 4], phase: f32, every: f32) -> Row {
        Row::timed(TURBULENCE, 0.0, v, phase, every)
    }

    /// Roll: its landed pose as a quaternion in `v`, how far into the turn under way in `x.x`, its
    /// Glide in `x.y`, cycles a beat in `x.z`, its step in `x.w`.
    fn roll(pose: [f32; 4], into: f32, glide: f32, every: f32, step: f32) -> Row {
        Row { a: [ROLL, 0.0, 0.0, 0.0], v: pose, x: [into, glide, 1.0 / every, step] }
    }

    /// Tumble: its pose as a quaternion in `v`, its cycles so far in `x.x`, its turn a cycle in `x.y`.
    fn tumble(pose: [f32; 4], at: f32, per_cycle: f32, every: f32) -> Row {
        Row { a: [TUMBLE, 0.0, 0.0, 0.0], v: pose, x: [at, per_cycle, 1.0 / every, 0.0] }
    }
}

impl Engine {
    /// The Animate, Deform and Clone children that are on, as rows (`MESH_UNIFORM`) into `rows`:
    /// how many, and how many copies the cloners make together. A Spin's turn is summed here.
    pub(super) fn rows(&mut self, object: &Object, layer: usize, signals: &Signals, rows: &mut [f32]) -> (usize, u32) {
        let running: Vec<&Child> = running(object).take(MOST_ROWS).collect();
        let mut copies = 1u32;
        if self.three.spins.len() > 256 {
            self.three.spins.clear();
        }
        if self.three.rolls.len() > 256 {
            self.three.rolls.clear();
        }
        if self.three.tumbles.len() > 256 {
            self.three.tumbles.clear();
        }
        // the beat each row moves by: a Stutter below a row steps it (the nearest one), so the row holds a
        // pose for a Step; Amount mixes the stepped beat with the smooth one
        let stuttered: Vec<Signals> = (0..running.len())
            .map(|at| {
                let Some(child) = running[at + 1..].iter().find(|child| child.kind == "Stutter") else { return *signals };
                let Some(def) = preset(&child.kind) else { return *signals };
                let step = crate::presets::stutter_beats(def.value(&child.params, 0, signals));
                let amount = def.value(&child.params, 1, signals);
                let held = (signals.beat / step).floor() * step;
                Signals { beat: signals.beat + (held - signals.beat) * amount, ..*signals }
            })
            .collect();
        let mut count = 0;
        for (at, child) in running.into_iter().enumerate() {
            let signals = &stuttered[at];
            let Some(def) = preset(&child.kind) else { continue };
            let value = |index: usize| def.value(&child.params, index, signals);
            let row = match def.name {
                "Spin" => {
                    let every = crate::presets::every_beats(value(0));
                    let per_cycle = value(1) * 2.0;
                    let hurry = crate::presets::spin_hurry(value(3));
                    let spun = self.three.spins.entry((layer, child.id)).or_insert(Spun { turns: 0.0, beat: signals.beat });
                    // a beat that went back (a tap) or a clip drawn twice in a frame moves it nothing; a
                    // clip not drawn for a while at most a beat's worth
                    let step = (signals.beat - spun.beat).clamp(0.0, 1.0);
                    spun.turns = crate::presets::spin_turns(spun.turns, step, signals.beat, per_cycle, every, hurry > 0.0);
                    spun.beat = signals.beat;
                    let angle = (spun.turns.fract() * std::f64::consts::TAU) as f32;
                    Row::spin(axis(value(2)), angle, per_cycle, every, hurry)
                }
                "Twist" => Row::twist(axis(value(1)), value(0), value(2), value(3)),
                "Ring" | "Grid" | "Scatter" | "Trail" | "Tunnel" | "Mirrors" => {
                    let wanted = copies_wanted(def.name, value).unwrap_or(1);
                    // past `MOST_COPIES` this cloner makes one: the rest stay as they are
                    let held = copies * wanted > MOST_COPIES;
                    let count_here = if held { 1 } else { wanted };
                    let (count_f, copies_f) = (count_here as f32, copies as f32);
                    let values = [value(0), value(1), value(2), value(3)];
                    let row = match def.name {
                        "Ring" => Row::ring(count_f, copies_f, values, value(4), value(5)),
                        "Grid" if held => Row::grid(count_f, copies_f, values, 1.0, 1.0),
                        "Grid" => {
                            let side = crate::presets::COUNT.index(value(0)) + 2;
                            Row::grid(count_f, copies_f, values, side as f32, (crate::presets::LAYERS.index(value(2)) + 1) as f32)
                        }
                        "Scatter" => Row::scatter(count_f, copies_f, values),
                        "Mirrors" => Row::mirrors(count_f, copies_f, values),
                        // a timed row: a place a cycle, counted round the line (not just 0..1), so a copy
                        // keeps its own Offset phase as it comes round to the back
                        "Tunnel" => {
                            let every = crate::presets::every_beats(value(1));
                            Row::tunnel(count_f, copies_f, values, (signals.beat / every).rem_euclid(count_here as f32), every)
                        }
                        // Gap in beats (up to 2)
                        _ => Row::trail(count_f, copies_f, values, value(4), value(5), value(1) * 2.0),
                    };
                    copies *= count_here;
                    row
                }
                "Pulse" | "Orbit" | "Wobble" | "Breathe" | "Shake" => {
                    // Pulse's Stretch, Orbit's Figure
                    let fourth = if matches!(def.name, "Pulse" | "Orbit") { value(3) } else { 0.0 };
                    let values = [value(0), value(1), value(2), fourth];
                    // a phase of the beat: it lands on the beat whatever Every was before
                    let every = crate::presets::every_beats(value(0));
                    let phase = (signals.beat / every).rem_euclid(1.0);
                    match def.name {
                        "Pulse" => Row::pulse(axis(value(4)), values, phase, every),
                        "Orbit" => Row::orbit(values, phase, every),
                        "Wobble" => Row::wobble(axis(value(2)), values, phase, every),
                        "Shake" => Row::shake(values, phase, every),
                        _ => Row::breathe(values, phase, every),
                    }
                }
                "Burst" => {
                    // Pulse's phase of the beat, Explode's shards
                    let every = crate::presets::every_beats(value(0));
                    let phase = (signals.beat / every).rem_euclid(1.0);
                    Row::burst([value(1), value(2), value(3), value(4)], phase, every)
                }
                "Morph" => {
                    // Pulse's phase of the beat; Shape goes over as its index
                    let every = crate::presets::every_beats(value(2));
                    let phase = (signals.beat / every).rem_euclid(1.0);
                    let shape = crate::presets::MORPH_SHAPES.index(value(1)) as f32;
                    Row::morph(value(0), shape, value(3), phase, every)
                }
                "Swarm" => {
                    // its cycles so far, not wrapped to one, so the orbit runs on across cycles. shortcut: wrapped
                    // at 4096 cycles as Slices', seamless since the orbit's rates are sixteenths of a beat
                    let every = crate::presets::every_beats(value(2));
                    let at = (signals.beat / every).rem_euclid(4096.0);
                    Row::swarm(value(0), value(1), at, every)
                }
                "Slices" => {
                    // its cycles so far, not wrapped to one: each step is another pattern. shortcut: wrapped at
                    // 4096 cycles to keep the f32 exact (a pattern repeats after 4096 steps), fine for a night
                    let every = crate::presets::every_beats(value(3));
                    let at = (signals.beat / every).rem_euclid(4096.0);
                    let slabs = crate::presets::SLABS.index(value(2)) as f32 + 4.0;
                    Row::slices(axis(value(1)), value(0), slabs, at, every)
                }
                // no phase: it follows the spectrum (`m.spec`), not the beat
                "Equalizer" => Row::equalizer(axis(value(1)), value(0), value(2), value(3)),
                "Magnet" | "Blow away" => {
                    // a phase of the beat over Every, as Pulse's
                    let every_at = if def.name == "Magnet" { 2 } else { 1 };
                    let every = crate::presets::every_beats(value(every_at));
                    let phase = (signals.beat / every).rem_euclid(1.0);
                    let values = [value(0), value(1), value(2), value(3)];
                    match def.name {
                        "Magnet" => Row::magnet(values, phase, every),
                        _ => Row::blow_away(axis(value(2)), values, phase, every),
                    }
                }
                "Impact" => {
                    // its hits so far and the phase of this one, as Slices' cycles: each hit strikes another
                    // spot. shortcut: wrapped at 4096 hits to keep the f32 exact, fine for a night
                    let every = crate::presets::every_beats(value(1));
                    let at = (signals.beat / every).rem_euclid(4096.0);
                    Row::impact([value(0), value(1), value(2), value(3)], at, every)
                }
                "Explode" => Row::explode([value(0), value(1), value(2), value(3)]),
                "Bend" | "Squeeze" | "Taper" | "Melt" => {
                    let values = [value(0), value(1), value(2), 0.0];
                    match def.name {
                        "Bend" => Row::bend(axis(value(1)), values),
                        "Squeeze" => Row::squeeze(axis(value(1)), values),
                        "Taper" => Row::taper(axis(value(1)), values),
                        _ => Row::melt(values),
                    }
                }
                "Noise" | "Wave" | "Ripple" | "Turbulence" => {
                    // a drift or band that is a phase of the beat over Every, as Pulse's
                    let every_at = match def.name {
                        "Wave" => 1,
                        "Ripple" => 3,
                        _ => 2,
                    };
                    let every = crate::presets::every_beats(value(every_at));
                    let phase = (signals.beat / every).rem_euclid(1.0);
                    let values = [value(0), value(1), value(2), 0.0];
                    match def.name {
                        "Noise" => Row::noise(values, phase, every),
                        "Wave" => Row::wave(axis(value(3)), values, phase, every),
                        "Ripple" => Row::ripple(values, phase, every),
                        _ => Row::turbulence(values, phase, every),
                    }
                }
                "Roll" => {
                    // the landed pose is summed here, the turn under way and any step a Trail or Offset
                    // asks for are the shader's (`run`)
                    let every = crate::presets::every_beats(value(0));
                    let (step, into) = crate::presets::roll_step(signals.beat, every);
                    let rolled = self.three.rolls.entry((layer, child.id)).or_default();
                    let step = rolled.continued(step, every, signals.seconds);
                    let pose = rolled.landed(step).map(|c| c as f32);
                    let glide = 0.05 + value(1).clamp(0.0, 1.0) * 0.95;
                    Row::roll(pose, into, glide, every, step as f32)
                }
                "Tumble" => {
                    // summed as Spin's turn: a quarter turn a beat at Amount 1 (a full turn a bar), round the
                    // axis where it has wandered to; a beat that went back moves it nothing
                    let every = crate::presets::every_beats(value(0));
                    let per_beat = value(1) as f64 * std::f64::consts::FRAC_PI_2;
                    // where the axis has wandered to, in cycles of Every; the shader walks the same path
                    // back for a Trail or on for an Offset (`tumble_axis` in `run`). shortcut: wrapped at 4096
                    // cycles to keep the f32 exact, where the axis turns sharply once (hours at 1 beat)
                    let at = (signals.beat / every).rem_euclid(4096.0);
                    let tumble =
                        self.three.tumbles.entry((layer, child.id)).or_insert(Tumbled { pose: [0.0, 0.0, 0.0, 1.0], beat: signals.beat });
                    let step = (signals.beat - tumble.beat).clamp(0.0, 1.0) as f64;
                    if step > 0.0 {
                        tumble.pose = tumbled(tumble.pose, tumble_axis(at as f64), step * per_beat);
                    }
                    tumble.beat = signals.beat;
                    let pose = tumble.pose.map(|c| c as f32);
                    let per_cycle = (per_beat * every as f64) as f32;
                    Row::tumble(pose, at, per_cycle, every)
                }
                // no row of its own: it steps the beat of the rows above it (`stuttered`)
                "Stutter" => continue,
                _ => continue,
            };
            rows[count * Row::FLOATS..(count + 1) * Row::FLOATS].copy_from_slice(&row.floats());
            count += 1;
        }
        (count, copies)
    }
}
