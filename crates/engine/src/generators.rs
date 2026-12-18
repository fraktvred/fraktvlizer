//! Built-in generators. Each is WGSL defining
//! `fn gen(uv: vec2f, t: f32) -> vec3f` (uv 0..1 from the top left, t in
//! seconds, scaled by master speed); it may add helper functions and read
//! `u.aspect`, `u.beat` (beats since the downbeat, not scaled by master
//! speed), `u.audio` (bass, mid, high levels 0..1 in x, y, z: an accent
//! that needs no modulation set up) and its parameters (each 0..1) from `u.p.x` to `u.p.w`, as an
//! effect does. Use each field of `u.p` on its own (never `u.p.xy`): a patch
//! swaps each for a named parameter.
//! Motion follows `t`, accents follow `u.beat`, so a look keeps time with
//! the music at any master speed. No parameter scales `t`: `t` keeps growing,
//! so `t * speed` would jump while the slider moves; master speed integrates.
//! One that calls `prev(uv)` reads its own last frame (`GeneratorDef::memory`);
//! a simulation steps only when `every_second(n)` or `every_beat(n)` says so
//! and returns `prev(uv)` otherwise, so its speed does not follow the frame rate.
//! Each is self-contained: a patch prefixes its helpers per node, so two
//! generators may both define `hash`.
//! No `dpdx`/`fwidth`: a patch may call `gen` from non-uniform control flow,
//! where WGSL forbids derivatives, so line widths are fixed or worked out.
//! Most are white on black, to be tinted by blending or a Tint node.
//! A show file refers to a generator by its name here, so renaming one
//! orphans the clips that use it; parameters are stored by position, so
//! reordering them scrambles shows.
// A generator's first four parameters are `u.p`, its fifth to twelfth `u.q[0]` and `u.q[1]` (free in a plain
// generator pass; in a patch both become the node's named parameters, see `patch::define`).
use crate::{Reading, Steps};

/// The generators `GeneratorDef::half_size` draws at half size.
const HALF_SIZE: &[&str] = &[
    "Spikes",
    "Clouds",
    "Mandelbrot dive",
    "Apollonian",
    "Nebula",
    "Mountains",
    "Mandelbox",
    "Pipe dive",
    "Blob",
    "Cubes",
    "Fold dive",
    "Crystal dive",
    "Ring dive",
    "Lattice dive",
    "Menger dive",
    // user, 2026-11-18: soft enough to get away with it (14.1 ms at 4K at full size)
    "Waves",
];

/// The `HALF_SIZE` generators that draw at two thirds, not half (user, 2026-11-18): hard edges that half
/// size softened most, on looks cheap enough for it. Spikes since it stopped marching (8.5 ms at 4K);
/// the others cost 10 to 14 ms at full size, so 5 to 6 ms here against 3 to 4 at half.
const TWO_THIRDS: &[&str] = &["Spikes", "Menger dive", "Lattice dive", "Ring dive", "Crystal dive", "Cubes"];

pub struct GeneratorDef {
    pub name: &'static str,
    /// Name and default value of each parameter.
    pub params: &'static [(&'static str, f32)],
    /// What it shows and what each parameter does, for the Agent's brief: precise about what goes black or
    /// white-on-dark, since the Agent never sees it. One or two plain sentences.
    pub look: &'static str,
    /// What it shows, for people (the Info View, menus): short, the parameters that matter as `*Name*`.
    pub about: &'static str,
    pub wgsl: &'static str,
}

impl GeneratorDef {
    /// A generator that calls `prev(uv)` reads its own output of the last frame (black on its
    /// first), as a `Memory::Output` effect does: its clip keeps a frame at the composition's size.
    /// In a patch, which keeps no frames, `prev` is always black.
    pub fn memory(&self) -> bool {
        self.wgsl.contains("prev(")
    }

    /// A simulation that steps on its clock. In a patch it would show only its first step, so the
    /// patch library leaves it out.
    pub fn steps(&self) -> bool {
        self.wgsl.contains("every_beat(") || self.wgsl.contains("every_second(")
    }

    /// Drawn at half the composition's size each way and scaled up: a quarter of the GPU time. For
    /// soft 3D and fractal looks that cost the most (`bench_each`: 10 to 240 ms a frame at 4K on an
    /// Apple Silicon Mac, 2026-11-16), where the scaling hardly shows; never line art, which it blurs.
    pub fn half_size(&self) -> bool {
        HALF_SIZE.contains(&self.name)
    }

    /// The size a `half_size` generator draws at, each way: half, but two thirds for `TWO_THIRDS`.
    pub fn heavy_scale(&self) -> f32 {
        if TWO_THIRDS.contains(&self.name) { 2.0 / 3.0 } else { 0.5 }
    }

    /// Its colours come from a palette that `Clip::colours` / `Effect::colours` can replace
    /// (`vivid`, `wheel` or `owns` in the engine's WGSL), so the inspector offers own colours.
    pub fn takes_colours(&self) -> bool {
        ["vivid(", "wheel(", "owns()"].iter().any(|helper| self.wgsl.contains(helper))
    }

    /// Reads the music itself through `u.audio` or `spectrum()`, so it moves (or stays dark) with the input level.
    pub fn hears(&self) -> bool {
        self.wgsl.contains("u.audio") || self.wgsl.contains("spectrum(")
    }

    /// Keeps a float state apart from its picture and steps it with `sim` several times a frame
    /// (`SIM_STATE` in the engine); `gen` draws the picture from it.
    pub fn simulates(&self) -> bool {
        self.wgsl.contains("fn sim(")
    }

    /// A simulation whose steps read the depth camera (`depth_at`): `depth_read` in group 1, which a simulation's
    /// step has free; its picture and dots passes get `DEPTH_STUB`.
    pub fn reads_depth(&self) -> bool {
        self.wgsl.contains("depth_at(")
    }

    /// Where its People switch sits among its values, for one that reads the depth: on, the stream runs the people
    /// finder (`depth::want_people`).
    pub fn people_value(&self) -> Option<usize> {
        self.params.iter().position(|(name, _)| *name == "People").filter(|_| self.reads_depth())
    }

    /// A simulation whose state is particles, one a texel, drawn as dots by `particle` (`PARTICLE_DRAW` in the engine).
    pub fn particles(&self) -> bool {
        self.wgsl.contains("fn particle(")
    }

    /// A particle generator whose dots are drawn as lines from where `particle_from` says each was
    /// (`PARTICLE_STREAK_DRAW` in the engine), so a fast dot leaves an unbroken line (Depth streaks).
    pub fn streaks(&self) -> bool {
        self.wgsl.contains("fn particle_from(")
    }

    /// The height of a simulation's state that is no particles: `SIM_HEIGHT`, but twice that for Depth coral, whose
    /// Grain goes finer than the others' patterns (user, 2026-12-04: too blotchy, no room for detail). Heavier.
    pub(crate) fn sim_height(&self) -> u32 {
        match self.name {
            "Depth coral" => crate::frames::SIM_HEIGHT * 2,
            _ => crate::frames::SIM_HEIGHT,
        }
    }

    /// A particle generator's state, one particle a texel: Depth dust's is twice `PARTICLE_STATE` each way, of which
    /// its Density puts a share in play (`in_play` in its WGSL), so Density can be played without a new state, which
    /// would start every dot afresh (user, 2026-12-04: playable).
    pub(crate) fn particle_state(&self) -> (u32, u32) {
        match self.name {
            "Depth dust" => (crate::frames::PARTICLE_STATE.0 * 2, crate::frames::PARTICLE_STATE.1 * 2),
            _ => crate::frames::PARTICLE_STATE,
        }
    }

    /// Passes in one step of a simulation, each told its place in `u.last.w`: a fluid's step is an
    /// advection, rounds of pressure smoothing and a projection. Mirrors the WGSL (quoted beside it).
    pub fn sim_cycle(&self) -> u32 {
        match self.name {
            // 1 advection + 20 pressure rounds + 1 projection: `FLUID_ROUNDS`
            "Fluid" => 22,
            _ => 1,
        }
    }

    /// A particle generator whose dots are a beam (Scope): drawn brightest-wins over the last frame's dimmed
    /// ones, a tube's phosphor, instead of added up, so a still figure keeps its brightness under any trail.
    /// Its dots must be dense enough to overlap into a line, and say their own brightness.
    pub fn beam(&self) -> bool {
        self.name == "Scope"
    }

    /// Seconds a particle generator's dots take to fade to about a third, leaving trails; 0 draws
    /// them afresh each frame. Read only by the engine, which dims the dots between frames.
    pub fn trail(&self, params: &[f32]) -> f32 {
        match self.name {
            "Flow field" => params[5] * 3.0,
            "Swarm" => 0.08,
            // a tube's phosphor: 1.4 * Trail² seconds
            "Scope" => 1.4 * params[4] * params[4],
            // Trail: 0.2 to 4 seconds
            "Depth streaks" => 0.2 + 3.8 * params[2],
            _ => 0.0,
        }
    }

    /// Steps a second a simulating generator takes at these parameter values, mirroring the line of
    /// its WGSL that says so (quoted beside it): change one, change both.
    pub fn sim_rate(&self, params: &[f32]) -> f32 {
        match self.name {
            // Speed: 120 + 840 * p.y steps a second
            "Reaction diffusion" => 120.0 + 840.0 * params[1],
            // Speed: 120 + 840 * p.w steps a second
            "Depth coral" => 120.0 + 840.0 * params[3],
            // dt = 1.0 / 60.0
            "Flow field" | "Swarm" | "Fluid" | "Depth trails" => 60.0,
            // its state is unused (every dot is a function of its number and the clock)
            "Scope" => 1.0,
            _ => 60.0,
        }
    }

    /// How far a turning generator turns per beat at these parameter values, mirroring the line of
    /// its WGSL that calls `turn_so_far` (quoted beside it): change one, change both. The engine adds it
    /// up per clip, so it turns smoothly through taps and changes of rate.
    pub fn turn_rate(&self, params: &[f32]) -> Option<f32> {
        match self.name {
            // spin = floor(u.q[1].x * 8.0 + 0.5) - 4.0; sign(spin) * exp2(abs(spin) - 4.0)
            "Tunnel lines" => {
                let spin = (params[8] * 8.0 + 0.5).floor() - 4.0;
                Some(if spin == 0.0 { 0.0 } else { spin.signum() * (spin.abs() - 4.0).exp2() })
            }
            // halvings = exp2(floor(u.p.y * 4.0 + 0.5) - 4.0), in loops of log2|ρ| for each Point
            "Mandelbrot dive" => {
                let point = ((params[0] * 4.0 + 0.5).floor() as usize).min(4);
                let halvings = ((params[1] * 4.0 + 0.5).floor() - 4.0).exp2();
                Some(halvings / [0.2056969, 0.4096137, 0.2120699, 2.5, 0.1882609][point])
            }
            // turn_so_far(u.p.z * 0.45)
            "Scope" => Some(params[2] * 0.45),
            // Spin: u.q[0].x * 1.6 radians a beat
            "Depth chrome" => Some(params[4] * 1.6),
            // turn_so_far((u.q[0].y - 0.5) * 0.047) turns
            "Web" => Some((params[5] - 0.5) * 0.047),
            // turn_so_far(u.p.z * 0.0234)
            "Chords" => Some(params[2] * 0.0234),
            // turn_so_far(0.094 + u.q[0].x * 1.17) cells
            "Facet tunnel" => Some(0.094 + params[4] * 1.17),
            // turn_so_far(u.p.w * 0.03) turns
            "Columns" => Some(params[3] * 0.03),
            // turn_so_far(u.p.z * 0.0896) turns
            "Tumblers" => Some(params[2] * 0.0896),
            // turn_so_far(u.p.w * 0.112) turns
            "Louvres" | "Twisted bars" => Some(params[3] * 0.112),
            // turn_so_far(0.45 * (0.2 + 1.8 * u.p.z)) links
            "Chains" => Some(0.45 * (0.2 + 1.8 * params[2])),
            // turn_so_far((0.08 + 0.6 * u.q[0].z) * 0.0746) turns; Glass halo's Speed is u.q[0].y
            "Chrome loop" => Some((0.08 + 0.6 * params[6]) * 0.0746),
            "Glass halo" => Some((0.08 + 0.6 * params[5]) * 0.0746),
            _ => None,
        }
    }

    /// Whether stepped parameter `index` glides to a new step (the engine eases it, the WGSL morphs
    /// between the two steps by its fraction). Only where halfway looks good (user, 2026-11-15): a
    /// polygon's sides, a count that fades its last one in, a palette; never a beat timing (it would
    /// leave the beat), a pick of a kind, or a count round a circle (a seam or a ghosted double).
    pub fn glides(&self, index: usize) -> bool {
        matches!(
            (self.name, index),
            ("Tunnel", 4)
                | ("Tunnel frames", 0 | 2)
                | ("Tunnel bend", 0 | 3)
                | ("Tunnel lines", 4)
                | ("Metaballs", 0)
                | ("Corridor", 1)
                | ("Mandelbrot dive", 3)
                | ("Net", 0)
                | ("Laser room", 0)
        )
    }

    /// Whether parameter `index` changes nothing at these values, because another one switched off
    /// what it shapes (the inspector dims it and takes no drags). Mirrors the WGSL lines quoted
    /// beside each: change one, change both.
    /// Only a mode picker's step counts, never an amount at 0: an effect is set up at 0 and faded in (user, 2026-11-15).
    pub fn idle(&self, index: usize, values: &[f32]) -> bool {
        let p = |i: usize| values.get(i).copied().unwrap_or(1.0);
        match (self.name, index) {
            // kinds = 1 + floor(u.p.x * 5 + 0.5): a circle alone looks the same turned
            ("Shapes", 4) => (p(0) * 5.0 + 0.5).floor() == 0.0,
            _ => false,
        }
    }

    /// How parameter `index` reads. Each stepped one mirrors the line of the WGSL that makes it
    /// whole (quoted beside it): change one, change both.
    pub fn reading(&self, index: usize) -> Reading {
        let steps = match (self.name, index) {
            // as the Depth mask's: Near and Far in metres, Fill and Mirror off or on
            ("Depth dust", 0 | 1) => return Reading::Range { min: 0.0, max: crate::DEPTH_RANGE_M },
            ("Depth dust", 13..=15) => Steps::names(&["Off", "On"]),
            // u.q[1].y * 2 - 1: rising below 0, falling above
            ("Depth dust", 9) => return Reading::Range { min: -1.0, max: 1.0 },
            ("Depth coral", 0 | 1) => return Reading::Range { min: 0.0, max: crate::DEPTH_RANGE_M },
            ("Depth coral", 2) => Steps::names(&["Coral", "Maze", "Spots", "Fingerprint"]),
            ("Depth coral", 9..=11) => Steps::names(&["Off", "On"]),
            ("Depth trails", 0 | 1) => return Reading::Range { min: 0.0, max: crate::DEPTH_RANGE_M },
            ("Depth trails", 7..=9) => Steps::names(&["Off", "On"]),
            ("Depth streaks", 0 | 1) => return Reading::Range { min: 0.0, max: crate::DEPTH_RANGE_M },
            ("Depth streaks", 8..=10) => Steps::names(&["Off", "On"]),
            ("Depth chrome", 0 | 1) => return Reading::Range { min: 0.0, max: crate::DEPTH_RANGE_M },
            ("Depth chrome", 7..=9) => Steps::names(&["Off", "On"]),
            // 4 + floor(q * 12 + 0.5) at rest; it glides, and the WGSL morphs between steps
            ("Tunnel", 4) => Steps::round(12.0, 4.0, 1.0),
            // 1 + floor(p * 8)
            ("Spiral", 0) => Steps::floor(8.0, 1.0, 1.0),
            // 2 + floor(p * 22) arms, both
            ("Sphere spirals", 0 | 1) => Steps::floor(22.0, 2.0, 1.0),
            // 1 + floor(p * 31) squares
            ("Checker", 0 | 1) => Steps::floor(31.0, 1.0, 1.0),
            // floor(p * 3.99): never, or a swap every 8 / exp2(k) beats
            ("Checker", 2) => Steps::names(&["Never", "Every 4 beats", "Every 2 beats", "Every beat"]).floored(3.99),
            // 1 + floor(p * 39) lines
            ("Sine waves", 0) => Steps::floor(39.0, 1.0, 1.0),
            // floor(p * 3.99): a new one every bar, then sparkle, sweep, rings
            ("LED wall", 1) => Steps::names(&["New every bar", "Sparkle", "Sweep", "Rings"]).floored(3.99),
            // 10 + floor(p * 60)
            ("Ridges", 0) => Steps::floor(60.0, 10.0, 1.0),
            // 8 + floor(p * 24 + 0.5) at rest (it glides)
            ("Tunnel frames", 0) | ("Tunnel bend", 0) => Steps::round(24.0, 8.0, 1.0),
            // 3 + floor(p * 9 + 0.5) at rest (it glides)
            ("Tunnel frames", 2) => Steps::round(9.0, 3.0, 1.0),
            // 3 + floor(p * 9 + 0.5) at rest (it glides), and 12 is round
            ("Tunnel bend", 3) => Steps::names(&["3", "4", "5", "6", "7", "8", "9", "10", "11", "Round"]),
            // 4 + floor(p * 60 + 0.5)
            ("Tunnel lines", 0) => Steps::round(60.0, 4.0, 1.0),
            // floor(q * 8 + 0.5) - 4: a line in that many beats, anticlockwise below, clockwise above
            ("Tunnel lines", 8) => Steps::names(&[
                "Anticlockwise 1 beat",
                "Anticlockwise 2 beats",
                "Anticlockwise 4 beats",
                "Anticlockwise 8 beats",
                "Off",
                "Clockwise 8 beats",
                "Clockwise 4 beats",
                "Clockwise 2 beats",
                "Clockwise 1 beat",
            ]),
            // 3 + floor(q * 9 + 0.5) at rest (it glides), and 12 is round
            ("Tunnel lines", 4) => Steps::names(&["3", "4", "5", "6", "7", "8", "9", "10", "11", "Round"]),
            // 8 + 2 * floor(p * 20 + 0.5)
            ("Tunnel dots", 0) => Steps::round(20.0, 8.0, 2.0),
            // 1 + floor(p * 7 + 0.5) at rest (it glides)
            ("Corridor", 1) => Steps::round(7.0, 1.0, 1.0),
            // 1 + floor(p * 5 + 0.5) kinds, in the order `shape` has them
            ("Shapes", 0) => Steps::names(&["Circle", "+ Square", "+ Triangle", "+ Cross", "+ Hexagon", "+ Bar"]),
            // floor(p * 3 + 0.5)
            ("Wireframe", 0) => Steps::names(&["Cube", "Octahedron", "Icosahedron", "Tesseract"]),
            // 12 + floor(p * 84) rows
            ("Life", 0) => Steps::floor(84.0, 12.0, 1.0),
            // exp2(floor(p * 3 + 0.5)), both
            ("Life", 1) => Steps::names(&["1 a beat", "2 a beat", "4 a beat", "8 a beat"]),
            ("Life", 2) => Steps::names(&["Next bar", "Next 2 bars", "Next 4 bars", "Next 8 bars"]),
            // 3 + floor(p * 5 + 0.5) at rest (it glides)
            ("Metaballs", 0) => Steps::round(5.0, 3.0, 1.0),
            // 2 + floor(p * 8 + 0.5)
            ("Chladni", 0) => Steps::round(8.0, 2.0, 1.0),
            // exp2(floor(q * 4 + 0.5)) beats
            ("Chladni", 3) => Steps::names(&["Every beat", "Every 2 beats", "Every bar", "Every 2 bars", "Every 4 bars"]),
            // 8 + floor(p * 24)
            ("Synapse", 0) => Steps::floor(24.0, 8.0, 1.0),
            // floor(p * 4 + 0.5), in the order of the WGSL's points
            ("Mandelbrot dive", 0) => Steps::names(&["Seahorse spiral", "Triple spiral", "Elephant", "Dendrite", "Whirl"]),
            // floor(p * 5 + 0.5) at rest (it glides), in the order of `dive_palette`
            ("Mandelbrot dive", 3) => Steps::names(&["Classic", "Fire", "Ice", "Sunset", "Rainbow", "Neon"]),
            // exp2(floor(p * 4 + 0.5) - 4) halvings a beat
            ("Mandelbrot dive", 1) => {
                Steps::names(&["×2 every 16 beats", "×2 every 8 beats", "×2 every 4 beats", "×2 every 2 beats", "×2 every beat"])
            }
            // 3 + floor(p * 9 + 0.5)
            ("Helix dive", 0) => Steps::round(9.0, 3.0, 1.0),
            // floor(p * 2 + 0.5)
            ("Crystal dive", 0) => Steps::names(&["Octahedra", "Cubes", "Shards"]),
            // floor(p * 3 + 0.5), in the order `preset` has them
            ("Reaction diffusion", 0) => Steps::names(&["Coral", "Maze", "Spots", "Fingerprint"]),
            // exp2(floor(p * 2 + 0.5)) bars
            ("Swarm", 0) => Steps::names(&["Every bar", "Every 2 bars", "Every 4 bars"]),
            // 1 + floor(p * 39 + 0.5) at rest (it glides)
            ("Net", 0) => Steps::round(39.0, 1.0, 1.0),
            // 1 + floor(p * 39) lines
            ("Panes", 0) => Steps::floor(39.0, 1.0, 1.0),
            // 1 + floor(p * 8 + 0.5) arms
            ("Strudel", 0) => Steps::round(8.0, 1.0, 1.0),
            // floor(p * 5 + 0.5), in the order of the WGSL's `pks` / `qks`
            ("Knot", 0) => Steps::names(&["2 × 3", "2 × 5", "3 × 4", "3 × 5", "2 × 7", "3 × 7"]),
            // floor(p * 3 + 0.5): never, or every 8 / exp2(k) beats
            ("Cubes", 1) => Steps::names(&["Never", "Every 4 beats", "Every 2 beats", "Every beat"]),
            // 2 + p * 14 at rest (it glides, the last one fading in)
            ("Laser room", 0) => Steps::round(14.0, 2.0, 1.0),
            // 8 + floor(p * 32 + 0.5)
            ("Strings", 0) => Steps::round(32.0, 8.0, 1.0),
            // 2 + floor(p * 6 + 0.5)
            ("Drum", 0) | ("Interference", 0) => Steps::round(6.0, 2.0, 1.0),
            // exp2(floor(p * 4 + 0.5)) beats
            ("Drum", 3) => Steps::names(&["Every beat", "Every 2 beats", "Every bar", "Every 2 bars", "Every 4 bars"]),
            // 2 + floor(p * 4 + 0.5); 6 + floor(p * 18 + 0.5)
            ("Field lines", 0) => Steps::round(4.0, 2.0, 1.0),
            ("Field lines", 1) => Steps::round(18.0, 6.0, 1.0),
            // floor(p * 5 + 0.5): never, then every exp2(5 - k) beats
            ("Field lines", 2) => Steps::names(&["Never", "Every 4 bars", "Every 2 bars", "Every bar", "Every 2 beats", "Every beat"]),
            // 6 + floor(p * 24 + 0.5); floor(p * 4 + 0.5) for which lines are bold
            ("Contours", 0) => Steps::round(24.0, 6.0, 1.0),
            ("Contours", 3) => Steps::names(&["None", "Every 10th", "Every 5th", "Every 4th", "Every 2nd"]),
            // 6 + floor(p * 26) tiles round
            ("Tunnel truchet", 0) => Steps::floor(26.0, 6.0, 1.0),
            // 5 + floor(p * 25) spokes
            ("Web", 0) => Steps::floor(25.0, 5.0, 1.0),
            // 20 + floor(p * 100) lines
            ("Chords", 0) => Steps::floor(100.0, 20.0, 1.0),
            // 6 + floor(p * 18) cells round
            ("Facet tunnel", 0) => Steps::floor(18.0, 6.0, 1.0),
            // 3 + floor(p * 14) rows
            ("Tumblers", 0) => Steps::floor(14.0, 3.0, 1.0),
            // 4 + floor(p * 28) slats; 1 + floor(p * 9) panels
            ("Louvres", 0) => Steps::floor(28.0, 4.0, 1.0),
            ("Louvres", 1) => Steps::floor(9.0, 1.0, 1.0),
            // 3 + floor(p * 16) bars
            ("Twisted bars", 0) => Steps::floor(16.0, 3.0, 1.0),
            // floor(p * 3 + 0.5): never, or every in_bars(8 / exp2(k)) beats
            ("Tumblers", 3) | ("Louvres", 4) | ("Twisted bars", 4) => Steps::names(&["Never", "Every bar", "Every 2 beats", "Every beat"]),
            // floor(p * 4 + 0.5) half turns
            ("Chrome loop", 2) => Steps::names(&["None", "Half", "1 turn", "1½ turns", "2 turns"]),
            // floor(p * 2 + 0.5) + 1 ribbons; floor(p * 3 + 0.5) half turns
            ("Chrome ribbons", 0) => Steps::names(&["1", "2", "3"]),
            ("Chrome ribbons", 5) => Steps::names(&["Off", "Half turn", "1 turn", "1½ turns"]),
            // 54 + floor(p * 162) rows
            ("Brian's Brain", 0) => Steps::floor(162.0, 54.0, 1.0),
            // exp2(1 + floor(p * 3 + 0.5))
            ("Brian's Brain", 1) => Steps::names(&["2 a beat", "4 a beat", "8 a beat", "16 a beat"]),
            // 10 + floor(p * 40) rows
            ("Dot grid", 0) => Steps::floor(40.0, 10.0, 1.0),
            // 4 + floor(p * 16) rows
            ("Half moons", 0) => Steps::floor(16.0, 4.0, 1.0),
            // 6 + floor(p * 24) rows
            ("Sun cells", 0) => Steps::floor(24.0, 6.0, 1.0),
            // 4 + floor(p * 14) rows; 2 + 2 * floor(p * 4) stripes a cell
            ("Ribbons", 0) => Steps::floor(14.0, 4.0, 1.0),
            ("Ribbons", 1) => Steps::floor(4.0, 2.0, 2.0),
            // 3 + floor(p * 7) rows; 4 + floor(p * 12) lines a cell
            ("Woven", 0) => Steps::floor(7.0, 3.0, 1.0),
            ("Woven", 1) => Steps::floor(12.0, 4.0, 1.0),
            // 6 + floor(p * 30) rows; select(still, every beat, p >= 0.5)
            ("Pinwheel", 0) => Steps::floor(30.0, 6.0, 1.0),
            ("Pinwheel", 3) => Steps::names(&["Off", "On"]),
            // floor(p * 3.99); 24 + floor(p * 120) circles
            ("Beads", 0) => Steps::names(&["Ring", "Trefoil", "Cinquefoil", "Coil"]).floored(3.99),
            ("Beads", 1) => Steps::floor(120.0, 24.0, 1.0),
            // 2 + floor(p * 4.99) curtains
            ("Aurora", 0) => Steps::floor(4.99, 2.0, 1.0),
            // 4 + floor(p * 12 + 0.5) blocks; floor(p * 4 + 0.5); exp2(floor(p * 3 + 0.5) - 1) steps a beat;
            // floor(p * 6 + 0.5)
            ("Block chase", 0) => Steps::round(12.0, 4.0, 1.0),
            ("Block chase", 1) => Steps::names(&["Run", "Bounce", "Out", "Random", "New every bar"]),
            ("Block chase", 2) => Steps::names(&["Every 2 beats", "1 a beat", "2 a beat", "4 a beat"]),
            ("Block chase", 3) => Steps::round(6.0, 0.0, 1.0),
            // floor(p * 3.99), the first a new one every bar; floor(p * 4 + 0.5), a step every in_bars(exp2(3 - k)) beats
            ("Clovers", 1) => Steps::names(&["New every bar", "Sparkle", "Sweep", "Rings"]).floored(3.99),
            ("Clovers", 5) => Steps::names(&["Every 2 bars", "Every bar", "Every 2 beats", "Every beat", "Every half beat"]),
            // 1 + floor(p * 5 + 0.5) frames; 1 + floor(p * 3 + 0.5) runners
            ("Rim", 0) => Steps::round(5.0, 1.0, 1.0),
            ("Rim", 1) => Steps::round(3.0, 1.0, 1.0),
            // 1 + floor(p * 3 + 0.5) discs; 4 * (4 + floor(p * 8 + 0.5)) segments; floor(p * 3 + 0.5), a turn every
            // in_bars(exp2(3 - k)) beats
            ("Drift", 0) => Steps::round(3.0, 1.0, 1.0),
            ("Drift", 1) => Steps::round(8.0, 16.0, 4.0),
            ("Drift", 2) => Steps::names(&["Still", "Every bar", "Every 2 beats", "Every beat"]),
            // 2 + floor(p * 4 + 0.5) gears; 4 * (2 + floor(p * 4 + 0.5)) teeth
            ("Gears", 0) => Steps::round(4.0, 2.0, 1.0),
            ("Gears", 1) => Steps::round(4.0, 8.0, 4.0),
            // floor(p * 8 + 0.5), in the order of `scope_shape`; floor(p * 3 + 0.5)
            ("Scope", 0) => Steps::names(&["Changes", "Lissajous", "Rose", "Globe", "Knot", "Star", "Harmonograph", "Coil", "Burst"]),
            ("Scope", 1) => Steps::round(3.0, 1.0, 1.0),
            // 1 + floor(p * 4 + 0.5) bolts; floor(p * 2 + 0.5); in_bars(exp2(floor(p * 2 + 0.5))) beats
            ("Arcs", 0) => Steps::round(4.0, 1.0, 1.0),
            ("Arcs", 2) => Steps::names(&["Centre", "Wander", "Across"]),
            ("Arcs", 3) => Steps::names(&["Every beat", "Every 2 beats", "Every bar"]),
            _ => return Reading::Plain,
        };
        Reading::Steps(steps)
    }
}

pub const GENERATORS: &[GeneratorDef] = &[
    GeneratorDef {
        name: "Solid",
        params: &[("Hue", 0.0), ("Saturation", 0.0), ("Level", 1.0)],
        look: "The whole frame one flat colour, still, no beat. Hue picks the colour, Saturation 0 is white (the default) and \
         1 full colour; Level is brightness, 0 is black.",
        about: "One flat colour over the whole frame. *Saturation* 0 is white; *Level* 0 is black.",
        wgsl: include_str!("generators/solid.wgsl"),
    },
    GeneratorDef {
        name: "Gradient",
        params: &[("Scale", 0.5), ("Hue", 0.0), ("Kick", 0.0)],
        look: "A full-frame rainbow gradient slowly cycling through colours, bright. Scale is how many colour bands \
         cross the frame (0 is one flat colour changing over time); Hue shifts the palette; Kick flashes it towards white \
         on the beat (0, the default, no beat).",
        about: "A bright rainbow gradient slowly cycling through colours. *Scale* sets how many bands; *Kick* flashes it on the beat.",
        wgsl: include_str!("generators/gradient.wgsl"),
    },
    GeneratorDef {
        name: "Plasma",
        params: &[("Scale", 0.5), ("Colour", 0.5), ("Hue", 0.0), ("Kick", 0.0)],
        look: "Full-frame flowing rainbow plasma blobs, bright and colourful. Scale makes the blobs smaller and \
         busier; Colour is how many colour cycles show (0 is one flat colour); Hue shifts the palette; Kick swells the \
         blobs and flashes them on the beat (0, the default, no beat).",
        about: "Bright, flowing rainbow blobs over the whole frame. *Scale* makes them busier; *Kick* swells them on the beat.",
        wgsl: include_str!("generators/plasma.wgsl"),
    },
    GeneratorDef {
        name: "Rings",
        params: &[("Count", 0.5), ("Width", 0.5), ("Kick", 0.0)],
        look: "White concentric rings on black, flowing steadily out from the centre. Count is how many rings \
         (higher is denser and finer); Width their thickness, and Width 0 is black; Kick throws the rings outwards on the \
         beat (0, the default, no beat).",
        about: "White rings flowing out from the centre on black. *Kick* throws them outwards on the beat; *Width* 0 is black.",
        wgsl: include_str!("generators/rings.wgsl"),
    },
    GeneratorDef {
        name: "Grid",
        params: &[("Size", 0.5), ("Width", 0.5), ("Kick", 0.0)],
        look: "Thin white square grid lines on black, scrolling upwards. Size is how many cells (higher is smaller \
         cells); Width the line thickness (0 is hairlines, dim); Kick zooms the grid in on the beat (0, the default, no \
         beat).",
        about: "Thin white grid lines scrolling upwards on black. *Kick* zooms in on the beat.",
        wgsl: include_str!("generators/grid.wgsl"),
    },
    // Checker (2026-11-15, user: the B&W deck of a Resolume set built half its looks from a checkerboard)
    GeneratorDef {
        name: "Checker",
        params: &[("Columns", 0.23), ("Rows", 0.13), ("Flip", 0.0), ("Colour", 0.0)],
        look: "A hard-edged white and black checkerboard filling the frame, still; half of it is white. Columns is 1 (0) \
         to 32 (1) squares across, Rows 1 to 32 down (1 column or row gives stripes); Flip swaps white and black on the \
         beat: never (0), every 4 beats, every 2 beats or every beat (1); Colour 0 white, up to 1 a colour per \
         square.",
        about: "A white and black checkerboard. *Columns* and *Rows* set the squares, *Flip* swaps them on the \
         beat.",
        wgsl: include_str!("generators/checker.wgsl"),
    },
    GeneratorDef {
        name: "Bars",
        params: &[("Count", 0.5), ("Duty", 0.5), ("Angle", 0.0), ("Kick", 0.0)],
        look: "Hard-edged white stripes on black scrolling sideways. Count is how many stripes (1 to 15); Duty the \
         white share of each (0 black, 1 all white); Angle turns them (0 vertical, 0.5 horizontal); Kick fattens the \
         stripes on the beat (0, the default, no beat).",
        about: "Hard white stripes scrolling sideways on black. *Duty* sets how much is white; *Angle* turns them from upright to flat.",
        wgsl: include_str!("generators/bars.wgsl"),
    },
    GeneratorDef {
        name: "Noise flow",
        params: &[("Scale", 0.5), ("Detail", 0.5), ("Kick", 0.0)],
        look: "Soft full-frame drifting clouds in grey-blue to pale pink, calm. Scale makes the clouds smaller; \
         Detail adds finer grain on top; Kick brightens them on the beat (0, the default, no beat).",
        about: "Soft, calm clouds in grey-blue and pale pink drifting over the whole frame. A quiet base layer.",
        wgsl: include_str!("generators/noise_flow.wgsl"),
    },
    // The ones below follow what VJ tools ship for club shows (Resolume's Tunnelines and
    // Lines generators, laser, LED-wall and glitch packs, Shadertoy classics ported to ISF).
    GeneratorDef {
        name: "Tunnel",
        params: &[
            ("Depth", 0.5),
            ("Kick", 0.6),
            ("Edges", 0.35),
            ("Square", 1.0),
            ("Sides", 0.0),
            ("Bend", 0.5),
            ("Lift", 0.5),
            ("Distance", 0.5),
            ("Hole", 0.25),
        ],
        look: "White rings rushing out of a black centre towards the viewer, flashing on each beat. Depth packs the rings \
         closer; Kick how much they dim between beats (0 steady); Edges brightens and widens the corner lines; Square 0 \
         is round, 1 a polygon; Sides 4 to 16 sides; Bend and Lift curve the tunnel away left or right and down or up like a \
         bent pipe (0.5 straight, 0 or 1 the sharpest turn); Distance how deep the rings show \
         before black; Hole the size of the black far end (0 a point, 0.25 as Distance leaves it, 1 most of the height).",
        about: "White rings rushing at you out of a black centre, flashing on each beat. *Hole* opens the far end.",
        wgsl: include_str!("generators/tunnel.wgsl"),
    },
    GeneratorDef {
        name: "Cells",
        params: &[("Scale", 0.5), ("Lines", 0.5), ("Flash", 0.5)],
        look: "White outlines of drifting organic cells (Voronoi) on black; some cells flash filled on each beat. Scale makes \
         the cells smaller; Lines the outline thickness; Flash how many cells light per beat (0 none).",
        about: "White outlines of drifting cells on black; some light up on each beat.",
        wgsl: include_str!("generators/cells.wgsl"),
    },
    GeneratorDef {
        name: "Truchet",
        params: &[("Scale", 0.5), ("Width", 0.5), ("Flip", 0.5)],
        look: "A maze of white quarter-circle arcs on black drifting diagonally, a brightness wave rolling across; every two \
         beats some tiles turn a quarter over one beat, rewiring the maze. Scale makes tiles smaller; Width the line \
         thickness; Flip the share of tiles that turn (0 none).",
        about: "A white maze of arcs drifting across black; some tiles turn every two beats.",
        wgsl: include_str!("generators/truchet.wgsl"),
    },
    GeneratorDef {
        name: "Warp",
        params: &[("Density", 0.5), ("Length", 0.5), ("Kick", 0.5)],
        look: "Hyperspace: thin white star streaks shooting out from the centre, brighter on each beat. Mostly black. Density \
         is how many streaks; Length their length (0 short dots); Kick the flash on the beat.",
        about: "Hyperspace: white star streaks shooting out from the centre, brighter on the beat. Mostly black.",
        wgsl: include_str!("generators/warp.wgsl"),
    },
    GeneratorDef {
        name: "Moire",
        params: &[("Frequency", 0.5), ("Drift", 0.5), ("Kick", 0.0)],
        look: "Full-frame black and white interference of two ring patterns whose centres drift, high contrast, about half \
         white. Frequency makes the rings finer and busier; Drift how far apart the centres wander (0 is plain \
         rings); Kick throws the centres apart on the beat (0, the default, no beat).",
        about: "Black and white interference rings over the whole frame, high contrast. *Drift* moves the two centres apart.",
        wgsl: include_str!("generators/moire.wgsl"),
    },
    GeneratorDef {
        name: "Glitch",
        params: &[("Amount", 0.5), ("Split", 0.5), ("Flash", 0.5), ("Scanlines", 0.5)],
        look: "Digital glitch: random coloured blocks in horizontal rows with an RGB split, changing every sixteenth note. \
         Amount is the share of rows with blocks (0 none, only scanlines and flashes); Split the colour fringes; Flash the chance of a white \
         flash frame; Scanlines faint grey lines.",
        about: "Digital glitch blocks with colour fringes, changing every sixteenth note. *Amount* 0 leaves only scanlines and flashes.",
        wgsl: include_str!("generators/glitch.wgsl"),
    },
    GeneratorDef {
        name: "Hex",
        params: &[("Scale", 0.5), ("Outline", 0.3), ("Shimmer", 0.5)],
        look: "A honeycomb of white hexagon outlines on black; on each beat a ring of filled cells runs out from the centre. \
         Scale makes cells smaller; Outline the outlines' brightness (0 leaves the beat wave and the shimmer); Shimmer a faint \
         random twinkle in the cells.",
        about: "White honeycomb outlines on black; a ring of lit cells runs out from the centre on each beat.",
        wgsl: include_str!("generators/hex.wgsl"),
    },
    GeneratorDef {
        name: "Spiral",
        params: &[("Arms", 0.5), ("Twist", 0.5)],
        look: "White spiral arms on black, about half white, turning steadily and pushed on each beat. Arms is how many (1 to \
         9); Twist how tightly they curl (0 is straight spokes).",
        about: "White spiral arms turning on black, pushed on each beat. *Twist* 0 gives straight spokes.",
        wgsl: include_str!("generators/spiral.wgsl"),
    },
    // Sphere spirals (user, 2026-11-23; the idea of an ISF equirectangular shader, our own formula): two log spirals
    // round two poles wandering on a sphere, wound opposite ways and multiplied, their product cut into contour bands.
    // The original's rate and turning periods scaled time, so they are fixed here; its flip / flop are Tilt.
    GeneratorDef {
        name: "Sphere spirals",
        params: &[("Arms", 0.273), ("Counter arms", 0.137), ("Twist", 0.5), ("Bands", 0.2), ("Tilt", 0.0), ("Colour", 0.0)],
        look: "White and black contour bands on a sphere unrolled into the frame (equirectangular: across is round the \
         sphere, top and bottom its poles, so it wraps seamlessly on a dome or 360 screen), about half white: two spirals \
         wound opposite ways cross into a lattice of curved diamonds that slides as their centres wander, rippling on \
         each beat. Arms 2 (0) to 24 (1) arms of the first spiral; Counter arms the same for the second; Twist how \
         tightly both curl (0 straight spokes from their centres); Bands 1 (0) to 6 (1) contour lines per crossing \
         (more, finer rings); Tilt turns the sphere a quarter turn, bringing its poles into the middle; Colour 0 white, \
         up to 1 colours along the bands.",
        about: "Two counter-wound spirals crossing on a sphere, cut into bands. Equirectangular, so it wraps on domes and 360 \
         screens.",
        wgsl: include_str!("generators/sphere_spirals.wgsl"),
    },
    GeneratorDef {
        name: "LED wall",
        params: &[("Size", 0.5), ("Pattern", 0.0), ("Base", 0.25)],
        look: "A grid of round white LED dots lit in beat patterns: random sparkle, a diagonal sweep or rings from the \
         centre. Size makes the dots smaller and more; Pattern below 0.25 picks a new pattern every bar, above it \
         sparkle, sweep, rings; Base the glow of unlit dots (0 off).",
        about: "A grid of round white LED dots lit in beat patterns: sparkle, sweep or rings. *Pattern* picks one, or a new one every bar.",
        wgsl: include_str!("generators/led_wall.wgsl"),
    },
    GeneratorDef {
        name: "Ridges",
        params: &[("Lines", 0.5), ("Height", 0.5), ("Width", 0.5), ("Fill", 0.0)],
        look: "Stacked white lines on black like a mountain-range plot, noisy peaks in the middle, swelling on the beat; \
         fills the lower three quarters. Lines is how many (10 to 70); Height the peaks' height (0 flat lines); Width \
         how wide the bumpy middle is; Fill spreads the lines over the whole height (1 top to bottom).",
        about: "Stacked white lines like a mountain-range plot, the peaks swelling on the beat.",
        wgsl: include_str!("generators/ridges.wgsl"),
    },
    GeneratorDef {
        name: "Fractal",
        params: &[("Scale", 0.5), ("Morph", 0.5), ("Colour", 0.5), ("Glow", 0.5)],
        look: "Glowing colourful fractal filaments, slowly morphing, with a small zoom pulse on the beat; mostly dark between \
         filaments. Scale zooms out; Morph changes the shape; Colour how fast colours vary (0 one colour); Glow makes \
         filaments thicker and brighter.",
        about: "Glowing, colourful fractal filaments slowly changing shape on a dark ground.",
        wgsl: include_str!("generators/fractal.wgsl"),
    },
    // More tunnels (user, 2026-11-13: they always look good on projectors). Each is its own
    // generator, not a type of Tunnel: their parameters differ, and a type picker would change
    // what a mapped slider does. The effect `Tunnel wrap` makes a tunnel of any other clip.
    //
    // Frames and Bend are separate outlines flying at the viewer: frame `i` is at depth
    // `(i + 1 - fract(t * 2)) * 16 / count`, so two pass a second whatever Count is (Count must
    // not scale `t`) and the farthest is always 1/16 of the picture's height.
    GeneratorDef {
        name: "Tunnel frames",
        params: &[
            ("Count", 0.5),
            ("Twist", 0.3),
            ("Sides", 0.11),
            ("Width", 0.3),
            ("Kick", 0.6),
            ("Step", 0.5),
            ("Bend", 0.5),
            ("Lift", 0.5),
            ("Distance", 0.5),
            ("Hole", 0.25),
        ],
        look: "White polygon outlines flying at the viewer out of a black centre, rocking on the beat. Count is how close \
         frames follow (8 to 32); Twist spirals them by depth; Sides 3 to 12 (default square); Width the stroke; Kick the beat \
         flash (0 steady); Step how far it rocks each beat; Bend and Lift curve the tunnel away left or right and down or up \
         like a bent pipe (0.5 straight, 0 or 1 the sharpest turn); Distance how deep frames show \
         before black; Hole the size of the black far end (0 a point, 0.25 as Distance leaves it, 1 most of the height).",
        about: "White polygon outlines flying at you out of a black centre, rocking on the beat. *Hole* opens the far end.",
        wgsl: include_str!("generators/tunnel_frames.wgsl"),
    },
    GeneratorDef {
        name: "Tunnel bend",
        params: &[
            ("Count", 0.5),
            ("Bend", 0.5),
            ("Lift", 0.3),
            ("Sides", 1.0),
            ("Width", 0.3),
            ("Kick", 0.6),
            ("Distance", 0.5),
            ("Hole", 0.25),
        ],
        look: "White outline frames flying at the viewer along a curving path, black between, flashing on the beat. Count is \
         how many frames; Bend the sideways curve and Lift the vertical one (0 straight); Sides 1 is round, lower 3 to \
         11 sides; Width the stroke; Kick the beat flash; Distance how deep frames show before black; Hole the size of \
         the black far end (0 a point, 0.25 as Distance leaves it, 1 most of the height).",
        about: "White frames flying at you along a curving path, flashing on the beat. *Bend* and *Lift* curve it; 0 is \
         straight. *Hole* opens the far end.",
        wgsl: include_str!("generators/tunnel_bend.wgsl"),
    },
    GeneratorDef {
        name: "Tunnel dots",
        params: &[
            ("Density", 0.4),
            ("Size", 0.4),
            ("Twist", 0.0),
            ("Flash", 0.6),
            ("Bend", 0.5),
            ("Lift", 0.5),
            ("Distance", 0.5),
            ("Hole", 0.25),
        ],
        look: "Round white dots lining a tunnel, flowing out towards the viewer, black centre; random dots flash on each \
         beat. Density is dots around (8 to 48); Size the dot size; Twist spirals the rows; Flash dims the rest so beat \
         dots stand out (0 all even); Bend and Lift curve the tunnel away left or right and down or up like a bent pipe (0.5 \
         straight, 0 or 1 the sharpest turn); Distance how deep dots show before black; Hole \
         the size of the black far end (0 a point, 0.25 as Distance leaves it, 1 most of the height).",
        about: "Round white dots lining a tunnel and flowing towards you; random dots flash on each beat. *Hole* opens the \
         far end.",
        wgsl: include_str!("generators/tunnel_dots.wgsl"),
    },
    // Tunnel lines runs along the depth where the other tunnels run across it: lines down the
    // walls into the vanishing point, dashed so their motion shows.
    GeneratorDef {
        name: "Tunnel lines",
        params: &[
            // 17 lines: 4 + 13/60
            ("Lines", 13.0 / 60.0),
            ("Length", 0.61),
            ("Twist", 0.0),
            ("Width", 0.52),
            ("Sides", 1.0),
            ("Scatter", 0.02),
            ("Kick", 0.0),
            ("Step", 0.0),
            ("Spin", 0.5),
            ("Bend", 0.82),
            ("Lift", 0.5),
            ("Distance", 0.43),
            ("Hole", 0.265),
        ],
        look: "White lines running down a tunnel's walls into a black centre, dashed, the dashes rushing at the viewer; \
         flashing on the beat. Lines is how many (4 to 64); Length the dash length (1 unbroken lines that show no \
         motion); Twist 0.5 straight, below and above spiral either way; Width the stroke, narrowing with depth; Sides \
         1 is round, lower 3 to 11 sides; Scatter 0 dashes in rings, 1 each line's own; Kick the beat flash (0 \
         steady); Step how far the lines rock each beat (0 still); Spin turns the tunnel with the tempo, 0.5 \
         off, above it clockwise and below anticlockwise, one line on every 8, 4, 2 or 1 beats (the movement for unbroken \
         lines); Bend and Lift curve the tunnel away left or right and down or up like a bent pipe (0.5 straight, 0 or 1 the \
         sharpest turn); Distance how deep the lines show before black; Hole the size of the \
         black far end (0 a point, 0.25 as Distance leaves it, 1 most of the height).",
        about: "White lines down a tunnel's walls, their dashes rushing at you. *Length* 1 draws them unbroken.",
        wgsl: include_str!("generators/tunnel_lines.wgsl"),
    },
    GeneratorDef {
        name: "Corridor",
        params: &[("Height", 0.5), ("Grid", 0.4), ("Walls", 0.0), ("Kick", 0.6)],
        look: "A white grid floor and ceiling rushing at the viewer, optional walls, fading to a black centre; random panels \
         flash on each beat. Height spreads floor and ceiling apart; Grid the lines across (1 to 8); Walls 0 none, \
         higher nearer walls; Kick the panel flashes.",
        about: "A white grid floor and ceiling rushing at you, with walls if you want them; panels flash on the beat.",
        wgsl: include_str!("generators/corridor.wgsl"),
    },
    // Reads its own last frame (`prev`): the trails are the last frame pushed out from the centre and
    // faded. The fade subtracts a step as well, since 8 bits times 0.99 rounds back up and would
    // never reach black. Trails are per frame, so at 120 Hz they last half as long as at 60.
    // One big shape per beat, popping in and shrinking back; the bass swells it. Set is how many
    // kinds the beat picks from, in the order circle, square, triangle, cross, hexagon, bar.
    GeneratorDef {
        name: "Shapes",
        params: &[("Set", 1.0), ("Size", 0.5), ("Pop", 0.5), ("Outline", 0.0), ("Turn", 0.5)],
        look: "One big white shape in the middle, a new one each beat that pops and shrinks back, swelling with the bass. Set \
         is how many kinds it picks from (0 circle only, 1 also square, triangle, cross, hexagon, bar); Size; Pop the \
         beat bounce; Outline 0 filled, higher an outline; Turn the rotation (0 upright).",
        about: "One big white shape in the middle, a new one on every beat that pops and swells with the bass. *Set* adds more kinds.",
        wgsl: include_str!("generators/shapes.wgsl"),
    },
    // A wireframe solid turning in 3D; the tesseract also turns in 4D. Cube and tesseract take each
    // corner's edges to the corners one bit away; octahedron and icosahedron take the pairs of
    // corners at the edge's length. Each corner is turned once per pixel and edge, with the turns'
    // sines worked out once per pixel (per corner they made it 30 ms at 4K).
    GeneratorDef {
        name: "Wireframe",
        params: &[("Shape", 1.0), ("Size", 0.5), ("Width", 0.3), ("Tilt", 0.3), ("Kick", 0.5)],
        look: "A white wireframe solid turning in the middle, nearer edges brighter, mostly black around. Shape 0 cube, 0.33 \
         octahedron, 0.67 icosahedron, 1 tesseract (turning in 4D); Size; Width the line thickness; Tilt the view \
         angle; Kick a size pulse on the beat.",
        about: "A white wireframe solid turning in the middle: cube, octahedron, icosahedron or a tesseract turning in 4D (*Shape*).",
        wgsl: include_str!("generators/wireframe.wgsl"),
    },
    // Stars streaking at the viewer. Streaks lengthen with the bass and on the beat instead of the
    // stars speeding up: speed would have to scale `t`, which jumps.
    GeneratorDef {
        name: "Starfield",
        params: &[("Density", 0.4), ("Streak", 0.2), ("Twinkle", 0.3), ("Kick", 0.5)],
        look: "White stars streaking at the viewer from the centre; streaks lengthen with the bass and on the beat. Mostly \
         black. Density is how many stars; Streak their length; Twinkle how much they flicker; Kick the beat stretch.",
        about: "White stars streaking towards you; the streaks stretch with the bass and on the beat. Mostly black.",
        wgsl: include_str!("generators/starfield.wgsl"),
    },
    // Conway's Game of Life on a grid of cells, kept in its own last frame: a cell is alive while its
    // middle is brighter than a half, and a dead cell keeps a fading glow below that. It steps on the
    // beat (`every_beat`) and is sown afresh only once it has settled: nothing changed for a while
    // but blinkers (a cell differing from two steps before is a change). Deciding that needs the
    // whole board, which a pixel can't read, so each cell carries `quiet`, the steps since a change
    // reached it, spread each step by balanced-ternary hops (1, 3, 9, … in eight directions): the
    // wrapped grid is crossed in `hops` steps, after which every cell holds the same count, so all
    // agree on the step the board went still. `quiet` and "alive two steps ago" are hidden in green
    // and blue as a few 255ths off the visible grey (the frames are 8 bits). In a patch, which keeps
    // no frames, it shows only the seed.
    GeneratorDef {
        name: "Life",
        params: &[("Cells", 0.4), ("Rate", 0.67), ("Reseed", 0.33), ("Seed", 0.35), ("Trail", 0.5), ("Spark", 0.3)],
        look: "Game of Life: white square cells on black stepping on the beat, dead cells fading, sown afresh once it has \
         settled (died out, or only still shapes and blinkers left). Cells is the grid's fineness; Rate steps per beat \
         (1, 2, 4, 8); Reseed sows a settled board on the next line of 1, 2, 4 or 8 bars; Seed the starting density (0 is \
         black unless Spark lets the bass add cells); Trail the fade; Spark lets the bass add cells.",
        about: "The Game of Life: white cells stepping on the beat, sown afresh once nothing moves any more. *Seed* sets how many.",
        wgsl: include_str!("generators/life.wgsl"),
    },
    // Filled blobs that merge where they meet (a field of 1/d² summed per ball); the bass and
    // the beat swell them.
    GeneratorDef {
        name: "Metaballs",
        params: &[("Count", 0.4), ("Size", 0.5), ("Colour", 0.0), ("Kick", 0.5)],
        look: "Big filled white blobs drifting and melting into each other where they meet, with a soft glow, swelling with \
         the bass and on the beat; about a third of the frame lit. Count is how many (3 to 8); Size their size; \
         Colour 0 white, up to 1 a colour cycle across each blob; Kick the beat swell.",
        about: "Big glowing white blobs drifting and melting together, swelling with the bass and on the beat.",
        wgsl: include_str!("generators/metaballs.wgsl"),
    },
    // A Chladni plate: sand gathers where the standing wave of modes (n, m) stays still. A new pair is
    // picked per Change step and morphed into within half a beat; the bass thickens the lines.
    GeneratorDef {
        name: "Chladni",
        params: &[("Modes", 0.4), ("Width", 0.4), ("Sand", 0.6), ("Change", 0.5)],
        look: "White Chladni figures on black: symmetric sand lines where a vibrating plate stays still, filling the frame like \
         lace; a new figure morphs in every Change step and the bass thickens the lines. Modes is how intricate (2 to 10); \
         Width the line width; Sand 0 smooth lines, 1 grainy sand; Change 1, 2, 4, 8 or 16 beats a figure.",
        about: "Sand figures on a vibrating plate, morphing to a new pattern on the beat. *Modes* makes them more intricate, \
         *Sand* grainier.",
        wgsl: include_str!("generators/chladni.wgsl"),
    },
    // Chains of rings pouring out of one point along curling arms; each ring is placed along its arm
    // by its share of the way out, so they flow outwards at a fixed rate and grow as they go.
    // A constellation that gains a node on every beat, worked out from the beat number alone (no last
    // frame). Beat b's node lands in cell (b * 13) mod 32 of an 8 × 4 grid (13 is coprime with 32, so
    // nodes jump about and a cell's node is the latest beat with b = 5 * cell mod 32; at most 32 live,
    // so a cell holds one at a time). Links join live nodes of neighbouring cells, so a pixel looks at
    // its 3 × 3 cells only: a loop over every node and its links cost 12 ms at 4K.
    GeneratorDef {
        name: "Synapse",
        params: &[("Nodes", 0.5), ("Links", 0.5), ("Size", 0.4), ("Kick", 0.5)],
        look: "A white constellation on black: a new glowing node appears somewhere on every beat and thin lines grow out to \
         it from nearby nodes, the oldest fading away; mostly black. Nodes is how many stay (8 to 32); Links how many \
         of the possible lines between neighbours are drawn; Size the nodes' size; Kick how much a new node flashes, and \
         the bass swells them.",
        about: "A constellation that gains a node on every beat, linked by thin lines to its neighbours. *Nodes* is how many \
         stay.",
        wgsl: include_str!("generators/synapse.wgsl"),
    },
    // A flight down a metal hall through gates whose bars rise into the ceiling as each one comes near,
    // raymarched. The frames' inner edges glow, flashing on the beat, and the kick shakes the camera.
    // A Julia set whose c walks along the rim of the Mandelbrot set's main cardioid, where the sets are
    // thin filaments; Shape picks the place on the rim. Glow comes from how long a point takes to escape.
    GeneratorDef {
        name: "Julia",
        params: &[("Shape", 0.3), ("Zoom", 0.4), ("Colour", 0.0), ("Kick", 0.5)],
        look: "A Julia fractal drawn as glowing lines: its crinkled outline of spirals and filaments, slowly turning and \
         changing, on black; thin line art, mostly dark. Shape picks the family of shapes (spirals, dendrites, rabbit-like \
         lobes); Zoom 0 the whole set, 1 close into the filaments; Colour 0 white, up to 1 neon colours along the outline; \
         Kick a zoom pulse and flash on the beat.",
        about: "The outline of a Julia fractal as glowing lines, slowly changing. *Shape* picks the family, *Zoom* goes in.",
        wgsl: include_str!("generators/julia.wgsl"),
    },
    // A dive down a round tunnel carved through a row of Mandelboxes, raymarched. Each box is the same
    // fractal (box fold, sphere fold, scale), one every box length along z; the carved tube keeps the
    // camera's path free whatever the scale.
    GeneratorDef {
        name: "Mandelbox",
        params: &[("Fold", 0.5), ("Tunnel", 0.4), ("Kick", 0.5), ("Colour", 0.0)],
        look: "A flight down a tunnel carved through an endless fractal structure of boxes, struts and nested chambers, like \
         stone or circuitry, lit from the camera and fading to black in the distance; most of the frame is structure, \
         the centre dark. Fold changes the fractal's shape (busier towards 1); Tunnel how wide the free path is; Kick \
         how far the camera lurches forward on the beat and a flash; Colour 0 grey stone, up to 1 colours by depth in \
         the fractal. Heavy on the GPU.",
        about: "A flight through an endless Mandelbox fractal. *Fold* changes its shape, *Tunnel* widens the path. Heavy on \
         the GPU.",
        wgsl: include_str!("generators/mandelbox.wgsl"),
    },
    // A dive down the axis of a tunnel made of glowing strands that spiral both ways, raymarched in
    // cylinder coordinates. On every beat a ring of light runs away from the camera along them.
    GeneratorDef {
        name: "Helix dive",
        params: &[("Strands", 0.3), ("Twist", 0.4), ("Kick", 0.5), ("Colour", 0.0)],
        look: "A flight down a tunnel whose wall is a braid of tubes spiralling both ways around the camera, on black with \
         the gaps dark, fading into the distance; a ring of light runs away along the tubes on each beat. Strands 3 to \
         12 tubes each way; Twist how tightly they spiral; Kick the ring of light and a lurch forward; Colour 0 white, up \
         to 1 one way magenta and the other cyan.",
        about: "A flight down a braid of tubes spiralling both ways; a ring of light runs along them on the beat.",
        wgsl: include_str!("generators/helix_dive.wgsl"),
    },
    // A flight through a grid of spinning crystals with a free channel along the cells' corners,
    // raymarched one cell at a time (a step never passes the next cell's edge by more than the room a
    // crystal leaves, so a turned crystal is never missed). Refraction is faked: the inside shows a
    // made-up sky through the refracted ray, mixed with the reflection by Fresnel.
    GeneratorDef {
        name: "Crystal dive",
        params: &[("Shape", 0.0), ("Size", 0.3), ("Kick", 0.5), ("Colour", 0.0)],
        look: "An endless flight through floating, slowly spinning glass crystals on every side, their facets catching \
         coloured light and their edges glowing, on black; the centre of the frame is dark. Shape octahedra, cubes or \
         long shards; Size how big the crystals are; Kick a lurch forward and an edge flash on the beat; Colour 0 clear \
         white glass, up to 1 magenta and cyan light.",
        about: "A flight through floating, spinning glass crystals whose edges glow. *Shape* picks octahedra, cubes or \
         shards.",
        wgsl: include_str!("generators/crystal_dive.wgsl"),
    },
    // Gray-Scott reaction-diffusion: two chemicals in a float state (`sim`), A feeding in and B
    // eating it, which settle into coral, mazes, spots or worms by their feed and kill rates. Several
    // steps a frame on the engine's clock; new B drops in on the beat.
    GeneratorDef {
        name: "Reaction diffusion",
        params: &[("Pattern", 0.0), ("Speed", 0.5), ("Drops", 0.5), ("Colour", 0.0), ("Decay", 0.0)],
        look: "Organic white patterns growing and creeping on black like coral, a maze, spots or fingerprint whorls, always slowly \
         changing; new blobs drop in on the beat and grow into the pattern; about half the frame lit. Pattern Coral, Maze, \
         Spots or Fingerprint; Speed how fast it grows; Drops how big the beat's blobs are, and the bass makes them bigger (0 \
         none); Colour 0 white, up to 1 neon colours by concentration; Decay 0 grows until the frame is full, higher \
         gives every line a lifetime after which it fades out, oldest first, so the pattern dies behind its growing edge \
         and regrows into the gaps (towards 1 lines live about a second, little more than the beat's blobs).",
        about: "Living coral, maze, spot or whorl patterns that grow and creep; new blobs drop in on the beat. *Decay* gives \
         lines a lifetime.",
        wgsl: include_str!("generators/reaction_diffusion.wgsl"),
    },
    // 65 536 particles drifting along a curl-noise flow (so they never bunch up or thin out), each
    // living a few seconds and fading in and out; the bass speeds them up, the kick throws them outwards.
    GeneratorDef {
        name: "Flow field",
        params: &[("Scale", 0.4), ("Speed", 0.5), ("Size", 0.3), ("Colour", 0.0), ("Kick", 0.5), ("Trail", 0.5)],
        look: "Tens of thousands of fine glowing particles streaming along smooth swirling currents on black, like smoke or \
         ink in water, fading in and out; the frame is evenly filled with faint streams, brighter where they gather. \
         Scale the size of the swirls (bigger towards 0); Speed how fast they flow, and the bass speeds them up; Size of \
         each particle; Colour 0 white, up to 1 neon colours by place; Kick throws them outwards on the beat; Trail how long they \
         leave streaks (0 none, then the frame shows dots like static).",
        about: "Thousands of glowing particles streaming along swirling currents, like smoke. *Trail* draws their streaks.",
        wgsl: include_str!("generators/flow_field.wgsl"),
    },
    // Particles with velocity, each pulled towards its own place on a figure that changes every few
    // bars (circle, figure eight, star, spiral), so the swarm flows from one shape into the next; the
    // kick scatters them on the beat.
    GeneratorDef {
        name: "Swarm",
        params: &[("Change", 0.0), ("Pull", 0.5), ("Kick", 0.5), ("Colour", 0.0)],
        look: "A swarm of glowing particles that gathers into a figure (circle, figure eight, star, spiral) in the middle, \
         flows into the next figure every few bars and is scattered by the beat, on black; the figure is bright, the rest \
         dark. Change every 1, 2 or 4 bars a new figure; Pull how tightly they hold it; Kick how hard the beat scatters \
         them; Colour 0 white, up to 1 neon colours along the figure.",
        about: "A swarm of particles flowing from one figure into the next every few bars; the beat scatters it.",
        wgsl: include_str!("generators/swarm.wgsl"),
    },
    // Stable fluids (Stam) in the simulation's state: velocity in x and y (state pixels a second),
    // pressure in z, ink in w. One step is a cycle of passes told apart by `u.last.w`: advect velocity
    // and ink back along the flow and add the jets and the beat's splash, 20 rounds of Jacobi on the
    // pressure, then take its gradient off the velocity so the flow neither gathers nor thins. Wraps
    // at the edges like every simulation.
    GeneratorDef {
        name: "Fluid",
        params: &[("Force", 0.5), ("Ink", 0.5), ("Kick", 0.5), ("Colour", 0.0)],
        look: "Glowing ink swirling in water on black: three jets circle the middle pouring ink that curls into eddies and \
         vortices, and each beat splashes a new burst somewhere; dark where the ink has faded. Force how hard the jets \
         push, and the bass pushes harder; Ink how long ink lasts before fading; Kick how big the beat's splash is (0 \
         none); Colour 0 white, up to 1 coloured by the flow's direction.",
        about: "Glowing ink swirling in water, poured by circling jets and splashed by the beat. *Ink* sets how long it lasts.",
        wgsl: include_str!("generators/fluid.wgsl"),
    },
    // An endless zoom into the Mandelbrot set, past f32's limits by two tricks. Perturbation: each
    // pixel iterates only its small offset from a reference orbit (with rebasing when the offset
    // outgrows the orbit), so the view can be 2^-14 wide while every number stays an f32. The loop:
    // each Point is a Misiurewicz point, where the set repeats itself scaled by the multiplier ρ of
    // the orbit's cycle, so a zoom by ρ (a scale and a turn) shows the same picture again and the dive
    // wraps there with no seam; escape counts grow by the cycle's length each loop, so colours are
    // shifted back by as much. The reference orbit needs no table: the point's own orbit, iterated in
    // f32 through its preperiod, then the cycle's values (exact constants) round and round.
    GeneratorDef {
        name: "Mandelbrot dive",
        params: &[("Point", 0.0), ("Speed", 0.5), ("Bands", 0.5), ("Palette", 0.0), ("Colour", 0.0), ("Kick", 0.5)],
        look: "An endless zoom into the Mandelbrot set: spirals and filaments that keep opening into more of themselves, \
         turning as they come; glowing outlines on black, the space between filled with smooth colour bands by Bands. \
         Point picks the place (Seahorse spiral, Triple spiral, Elephant, Dendrite, Whirl); Speed doubles the zoom every 16 \
         to 1 beats; Bands 0 outlines only on black, 1 the whole frame filled with bands; Palette Classic (deep blue, white, \
         orange, black: the famous look), Fire, Ice, Sunset, Rainbow, Neon; Colour 0 white outlines and grey bands, 1 the \
         palette's colours; Kick a zoom pulse and flash on the beat. Heavy on the GPU.",
        about: "An endless zoom into the Mandelbrot set, spirals opening into more spirals. *Point* picks where, *Speed* \
         how fast, *Palette* the colours.",
        wgsl: include_str!("generators/mandelbrot_dive.wgsl"),
    },
    // A volume of the Kali set (q = |q| / |q|² - fold, repeated), summed along each ray: how far the
    // length jumps from fold to fold is how much light a point gives, so the stars sit in dust clouds.
    GeneratorDef {
        name: "Nebula",
        params: &[("Shape", 0.5), ("Glow", 0.5), ("Kick", 0.5), ("Colour", 0.0)],
        look: "A slow drift through a deep space nebula: clusters of bright stars and glowing filaments in faint dust \
         clouds, with dark gaps, filling the frame. Shape changes the fractal the clouds are made of (small changes give \
         a different sky); Glow how bright the stars and filaments are; Kick a lurch forward and a flash on the beat; \
         Colour 0 white, up to 1 neon colours by depth. Heavy on the GPU.",
        about: "A slow drift through a fractal nebula of stars and glowing dust. *Shape* gives a different sky, *Glow* \
         brightens it. Heavy on the GPU.",
        wgsl: include_str!("generators/nebula.wgsl"),
    },
    // A flight down a tube carved through a gyroid (the surface sin x cos y + sin y cos z + sin z cos x = 0,
    // thickened), raymarched; the tube's centre line wanders and the camera follows it.
    GeneratorDef {
        name: "Gyroid dive",
        params: &[("Size", 0.4), ("Thickness", 0.4), ("Kick", 0.5), ("Colour", 0.0)],
        look: "A flight down a winding tunnel through an endless curved lattice, smooth holes and saddles on every side, \
         lit from the camera and fading to black in the distance; the centre of the frame is dark. Size how big the \
         holes are; Thickness how thick the lattice's walls (0 thin sheets, 1 heavy); Kick a lurch forward and a flash \
         on the beat; Colour 0 white, up to 1 neon colours along the way. Heavy on the GPU.",
        about: "A flight down a tunnel through an endless curved lattice. *Size* sets the holes, *Thickness* the walls. \
         Heavy on the GPU.",
        wgsl: include_str!("generators/gyroid_dive.wgsl"),
    },
    // A grid floor running to the horizon under a striped sun, as on an 80s record sleeve. Line widths
    // are worked out from the depth (no `fwidth`): a line thinner than a pixel dims instead.
    // A flight low over a sea of rolling waves: a heightfield of sines turned a little each octave,
    // raymarched with half steps (a heightfield's vertical gap overestimates the distance on a slope).
    GeneratorDef {
        name: "Waves",
        params: &[("Height", 0.4), ("Chop", 0.3), ("Kick", 0.5), ("Colour", 0.0)],
        look: "A flight low over an endless sea of rolling 3D waves running to a horizon a little above the middle, lit \
         from the horizon so crests and slopes shine and troughs stay dark, the sky above black. Height how high the \
         waves are (and the bass lifts them); Chop 0 smooth swell, 1 sharp peaked crests; Kick a swell, a lurch forward \
         and a flash on the beat; Colour 0 white, up to 1 neon colours by height. Heavy on the GPU.",
        about: "A flight low over an endless sea of rolling waves. *Height* and *Chop* shape them. Heavy on the GPU.",
        wgsl: include_str!("generators/waves.wgsl"),
    },
    // A flight over ridged mountains (folded value noise), raymarched as a heightfield; contour lines
    // climb the slopes. The camera flies above the highest a peak can reach, so it never hits one.
    GeneratorDef {
        name: "Mountains",
        params: &[("Height", 0.5), ("Rough", 0.5), ("Kick", 0.5), ("Colour", 0.0), ("Lines", 0.5)],
        look: "A flight over an endless range of sharp-ridged mountains lit by a low light ahead, valleys dark, the peaks \
         fading to black towards a horizon a little above the middle; glowing contour lines climb the slopes. Height how \
         tall the peaks are; Rough 0 smooth hills, 1 craggy; Kick a lurch forward and a flash of the lines on the beat; \
         Colour 0 white, up to 1 neon colours by altitude; Lines how bright the contour lines are (0 none). Heavy on the \
         GPU.",
        about: "A flight over sharp-ridged mountains with glowing contour lines. *Lines* 0 leaves them out. Heavy on the \
         GPU.",
        wgsl: include_str!("generators/mountains.wgsl"),
    },
    // A flight low down a lane through a forest of faceted shards: a pyramid (three or four sides,
    // leaning, slowly turning) a grid cell, with up to two smaller ones round it (Cluster), flat-shaded
    // so every facet is one hard tone, with glowing edges, light hanging round them, over a wet mirror
    // floor. A shard is the intersection of its face planes, so the largest plane distance is a lower
    // bound of the distance, the face it belongs to gives the exact normal, and the gap to the second
    // largest is the distance to an edge. The ray is followed a cell at a time and cut against each
    // shard's planes there (`spike_march`, 2026-11-18: no steps, 26.8 to 5.1 ms at 4K at half size on
    // the M3); everything in a cell stays 0.42 from its middle, so a cell holds all it can meet. The
    // floor is met analytically too, and the mirror follows the reflected ray the same way.
    GeneratorDef {
        name: "Spikes",
        params: &[
            ("Height", 0.5),
            ("Width", 0.5),
            ("Kick", 0.5),
            ("Colour", 0.0),
            ("Glow", 0.5),
            ("Mirror", 0.6),
            ("Cluster", 0.5),
            ("Scan", 0.4),
            ("Lean", 0.6),
        ],
        look: "A flight low down a lane through an endless forest of sharp faceted shards (three- and four-sided \
         pyramids, slowly turning) over a black wet floor, most short, a few towering needles standing against a \
         faint haze on the horizon; every facet is flat-shaded so neighbouring faces split hard into light and dark, \
         every edge is a thin white-hot line, the tips burn, glints flash across facets as they turn; a wave rolls \
         their heights; the beat shoots a ring of shards up that runs outward. Height how tall the shards are (and \
         the bass lifts them); Width 0 needles, 1 wide pyramids; Kick the ring and a flash of the edges and glow on \
         the beat; Colour 0 white, up to 1 neon colours per shard; Glow how much light hangs round the shards and \
         their edges (0 none, crisp); Mirror 0 a black floor, 1 a rippling mirror showing the shards upside down; \
         Cluster 0 one shard a spot, up to 1 crystal clusters of three; Scan a bright line sweeping forward through \
         the field on every beat (0 none); Lean 0 upright, 1 shards leaning every way. Heavy on the GPU.",
        about: "A flight through a forest of faceted shards with glowing edges over a wet mirror. Heavy on the GPU.",
        wgsl: include_str!("generators/spikes.wgsl"),
    },
    // A flight down an endless Menger sponge along one of its holes: the line x = y = 0 lies in a hole at
    // every level, so the camera's path is free without carving a tunnel. Twist turns each level about
    // that line, which keeps it free.
    GeneratorDef {
        name: "Menger dive",
        params: &[("Twist", 0.0), ("Glow", 0.4), ("Kick", 0.5), ("Colour", 0.0)],
        look: "A flight down a square shaft through an endless Menger sponge, walls of square holes within square holes \
         on every side, lit from the camera and fading to black in the distance; the centre of the frame is dark. Twist 0 \
         straight square holes, up to 1 each level turned against the next, swirling slowly; Glow how much light hangs \
         in the holes (0 none); Kick a lurch forward and a flash on the beat; Colour 0 white, up to 1 neon colours along \
         the way. Heavy on the GPU.",
        about: "A flight down an endless Menger sponge, square holes in square holes. *Twist* turns its levels. Heavy on \
         the GPU.",
        wgsl: include_str!("generators/menger_dive.wgsl"),
    },
    // A flight through an Apollonian gasket (spheres packed into the gaps between spheres, endlessly), down
    // a winding tube carved through it, raymarched; the fold repeats every 2 units, the tube wanders so
    // the repeat doesn't show.
    GeneratorDef {
        name: "Apollonian",
        params: &[("Shape", 0.3), ("Tunnel", 0.4), ("Kick", 0.5), ("Colour", 0.0)],
        look: "A flight down a winding tunnel carved through an endless packing of spheres and bubbles inside bubbles, \
         lacy and porous like coral or foam, lit from the camera and fading to black in the distance; the centre of the \
         frame is dark. Shape changes how the spheres pack (lacier towards 1); Tunnel how wide the free path is; Kick a \
         lurch forward and a flash on the beat; Colour 0 white, up to 1 neon colours by depth in the fractal. Heavy on \
         the GPU.",
        about: "A flight through an endless packing of spheres inside spheres. *Shape* changes the packing. Heavy on \
         the GPU.",
        wgsl: include_str!("generators/apollonian.wgsl"),
    },
    // A flight down a tube through a kaleidoscopic fractal: space is mirrored into one wedge of a cube,
    // turned, scaled by 3 and moved, five times over (a "KIFS", a Menger sponge when unturned); its distance
    // is a box's at the last point, shrunk back by the scales. Repeated every 3 units, a tube carved along z.
    GeneratorDef {
        name: "Fold dive",
        params: &[("Fold", 0.3), ("Tunnel", 0.4), ("Kick", 0.5), ("Colour", 0.0)],
        look: "A flight down a round tunnel through an endless fractal of nested, mirrored cubes, blocks and stepped \
         facets, symmetrical like a kaleidoscope, dense with detail, lit from the camera and fading to black in the distance; the centre \
         of the frame is dark. Fold turns each mirroring against the next, from orderly cubes (0) to tangled \
         shards (1), drifting slowly; Tunnel how wide the free path is; Kick a lurch forward and a flash on the beat; Colour 0 \
         white, up to 1 neon colours by depth in the fractal. Heavy on the GPU.",
        about: "A flight through an endless kaleidoscopic fractal of mirrored cubes. *Fold* tangles it. Heavy on the \
         GPU.",
        wgsl: include_str!("generators/fold_dive.wgsl"),
    },
    // Sine waves (2026-11-15, user: the Lines deck of a Resolume set): a stack of sine lines rolling sideways,
    // with a long slow wave swaying the whole stack. Each line is drawn by its distance along the slope, so
    // steep parts stay as thick as flat ones.
    GeneratorDef {
        name: "Sine waves",
        params: &[("Lines", 0.3), ("Height", 0.3), ("Waves", 0.3), ("Shift", 0.0), ("Bend", 0.3), ("Width", 0.2), ("Colour", 0.0)],
        look: "Thin white sine lines stacked from top to bottom on black, rolling sideways at a steady pace, with a long \
         slow wave swaying the whole stack. Lines 1 (0) to 40 (1) lines; Height how tall each line's waves are (0 \
         straight lines, 1 a quarter of the frame, so lines cross); Waves 0.5 (0) to 8 (1) waves across; Shift how far \
         each line's waves run ahead of the one above (0 all in step, parallel; 1 half a wave, so neighbours weave); \
         Bend the long wave's height (0 none); Width hairlines (0) to thick bands (1); Colour 0 white, up to 1 a colour \
         per line.",
        about: "A stack of sine lines rolling sideways. *Height* and *Waves* shape them, *Shift* weaves neighbours, \
         *Bend* sways the stack.",
        wgsl: include_str!("generators/sine_waves.wgsl"),
    },
    // A net of light, after "RR Net" (glslsandbox.com/e#40378.0): each line pair is one vertical and one
    // horizontal line whose glows multiply, so the crossing of a pair flares and the crossings trace a
    // circle (Form X = Form Y) or a Lissajous figure.
    GeneratorDef {
        name: "Net",
        params: &[("Lines", 1.0), ("Form X", 1.0), ("Form Y", 0.9), ("Size", 0.5), ("Zoom", 0.5), ("X", 0.5), ("Y", 0.5), ("Colour", 0.0)],
        look: "A net of thin glowing white lines on black, vertical and horizontal, running edge to edge, with bright star \
         flares where a line meets its partner; the flares sit on a slowly turning ring, mostly black between the lines. \
         Lines is how many pairs (1 to 40); Form X and Form Y spread the vertical and the horizontal lines apart (0 puts \
         them all on one line; unequal values bend the ring of flares into a figure); Size the ring's size (above 0.4 \
         it leaves the frame top and bottom); Zoom 0.5 as is, higher closer with thicker glow; X and Y move the centre \
         (0.5 the middle); Colour 0 white, up to 1 a colour per line with white cores.",
        about: "A net of glowing lines with star flares where they cross, slowly turning. *Form X* and *Form Y* bend the ring of flares.",
        wgsl: include_str!("generators/net.wgsl"),
    },
    // Panes (user, 2026-11-23; the look of glslsandbox.com/e#61327.0, our own formula): vertical and horizontal
    // lines wander at rates of their own; per axis the sum of 1 / distance to every line, the light the two sums
    // multiplied, so it flips across each line and rounds off where lines cross. Lines steps, not glides: a line
    // half there would still flip the panes whole.
    GeneratorDef {
        name: "Panes",
        params: &[("Lines", 0.103), ("Wander", 0.5), ("Glow", 0.5), ("Stretch", 0.5), ("Colour", 0.0)],
        look: "The frame split into rectangular panes by vertical and horizontal lines, each pane lit white with a hard \
         edge along some of its lines and fading into black away from them, rounded where lines cross, with black between; \
         the lines drift at different speeds, so panes grow, shrink and flip between lit and black as lines cross. Lines \
         1 (0) to 40 (1) lines each way; Wander how far each line drifts (0 a still, even grid of panes, 1 across half \
         the frame); Glow how far the light reaches into a pane (0 only a rim, 1 mostly white); Stretch more vertical \
         lines (1, tall narrow panes) or horizontal ones (0, wide flat panes), 0.5 as many; Colour 0 white, up to 1 a \
         colour per pane.",
        about: "Lit and black panes between drifting lines, flipping as the lines cross. *Glow* is how far the light \
         reaches in.",
        wgsl: include_str!("generators/panes.wgsl"),
    },
    // Strudel (2026-11-15): the floor of a friend's three.js scene "Raumzeit-Strudel" (../strudel, `seite/boden.js`),
    // without its 3D props, dust, lightning and post passes. A funnel seen at a slant, drawn by a ray per pixel
    // instead of a mesh: a mosaic of patches in log-polar cells streams into the core, picked from measured warm
    // and cool palettes by the brightness of the spiral arm under each patch; the cells halve in size wherever
    // they would grow past the Patches size on screen, so patches are as big at the rim as at the core.
    // The scene's unit is a 16:9 frame's width. Its speeds were sliders; here they are fixed rates (no parameter
    // scales time), and the camera's slow circling is on. The engine gives no pixel size, so joints, sparks
    // and stars are as fine as on a frame 1080 high.
    GeneratorDef {
        name: "Strudel",
        params: &[
            ("Arms", 0.75),
            ("Twist", 0.57),
            ("Tilt", 0.8),
            ("Depth", 0.45),
            ("Patches", 0.25),
            ("Glow", 0.5),
            ("Sparks", 0.6),
            ("Stars", 0.4),
            ("Kick", 0.5),
            ("Colour", 0.0),
        ],
        look: "A whirlpool in space seen at a slant: a wide disc of small mosaic patches streaming in spirals into a \
         glowing core in the middle, bright along its spiral arms and near the core, dark between the arms and towards \
         the corners, which are nearly black; it fills the frame and turns slowly. Arms is how many spiral arms (1 to \
         9); Twist how tightly they wind (0 nearly straight spokes, 1 tight rings); Tilt 0 seen from straight above (a \
         round disc), 1 nearly edge on (a flat ellipse); Depth how far the core sinks into a funnel (0 flat); Patches \
         the size of the mosaic (0 fine grain, 1 coarse tiles); Glow the core's light and its halo (0 none); Sparks \
         short streaks racing down the arms into the core (0 none); Stars twinkling points on the dark rim (0 none); \
         Kick a flash of the core on the beat; Colour 0 grey, up to 1 its own colours: a cream core, pink and orange \
         arms, blue and violet gaps, teal specks. Heavy on the GPU.",
        about: "A whirlpool of mosaic patches streaming into a glowing core. Heavy on the GPU.",
        wgsl: include_str!("generators/strudel.wgsl"),
    },
    // Lattice dive (2026-11-15, user): the "cathedral" preset of the user's OBS DJ visuals (../cathedral), a raymarched
    // lattice of rounded beams flown through. Its orb is gone, but the orb's path stays as the unseen light, so
    // glints still wander over the metal; flight speed, view distance and render scale were sliders there (no
    // parameter scales time here), its build-up on load is left out, and its bass-triggered flares run on the beat.
    GeneratorDef {
        name: "Lattice dive",
        params: &[("Beams", 0.25), ("Nodes", 0.35), ("Glow", 0.4), ("Light", 0.5), ("Kick", 0.5), ("Colour", 0.0)],
        look: "A flight down a corridor through an endless lattice of rounded metal beams along all three axes, a cube \
         at every crossing, glinting and sheened like steel, looking gently around; the far end of the corridor is a \
         blazing white light with shafts of light striped by the beams, the near beams darker grey, the frame's edges \
         mostly dark. Beams thin (0) to thick (1); Nodes how big the cubes at the crossings are; Glow how much the beams \
         glow by themselves (0 none); Light the brightness of the far end and its shafts (0 none, so the end is black); \
         Kick a flare racing down the beams on every beat, and the bass lighting the beams just ahead (0 none); Colour 0 \
         white, up to 1 a neon tint that drifts slowly. Heavy on the GPU.",
        about: "A flight through an endless lattice of metal beams towards a blazing light. Heavy on the GPU.",
        wgsl: include_str!("generators/lattice_dive.wgsl"),
    },
    // Pipe dive (2026-11-15, user): three families of pipes along the axes at odd coordinates, some left out,
    // so the camera's line x = y = 0 stays free without carving a tunnel.
    GeneratorDef {
        name: "Pipe dive",
        params: &[("Pipes", 0.6), ("Thickness", 0.4), ("Pulses", 0.6), ("Kick", 0.5), ("Colour", 0.0)],
        look: "A flight through a dark tangle of grey metal pipes of different widths, running along, across and up and \
         down, with flanges every few units, lit by a lamp at the camera and fading to black in the distance; short \
         streaks of white light run along the pipes, each its own way. Pipes how many there are (0 sparse, 1 a dense \
         tangle); Thickness thin (0) to fat (1) pipes; Pulses how bright the streaks are (0 none, dull metal only); \
         Kick the streaks and pipes flare on every beat; Colour 0 white light, up to 1 a neon colour per pipe. Heavy \
         on the GPU.",
        about: "A flight through a tangle of metal pipes with light running along them. Heavy on the GPU.",
        wgsl: include_str!("generators/pipe_dive.wgsl"),
    },
    // Ring dive (2026-11-15, user): a ring every 1.5 units, squarer with Shape, each turned against the next.
    GeneratorDef {
        name: "Ring dive",
        params: &[("Width", 0.3), ("Shape", 0.6), ("Twist", 0.3), ("Kick", 0.5), ("Colour", 0.0)],
        look: "A flight down an endless row of big flat white rings around the camera, lit bright at their edges and \
         fading to black in the distance, the middle of the frame dark; every other ring turns the other way, ticking \
         round a notch on every beat. Width thin hoops (0) to wide bands (1); Shape 0 round rings, 1 nearly square \
         frames; Twist how far each ring is turned against the next, in a spiral that winds and unwinds (0 all \
         aligned); Kick a flash racing down the rings on every beat (0 none); Colour 0 white, up to 1 a neon colour \
         per ring.",
        about: "A flight through an endless row of turning rings. *Shape* squares them, *Twist* winds them into a \
         spiral, *Kick* flashes down the row.",
        wgsl: include_str!("generators/ring_dive.wgsl"),
    },
    // Blob (2026-11-15, user): a rippled ball melted with six droplets, mirroring an imagined studio.
    GeneratorDef {
        name: "Blob",
        params: &[("Wobble", 0.4), ("Split", 0.3), ("Kick", 0.5), ("Shine", 0.5), ("Colour", 0.0)],
        look: "One big liquid chrome blob in the middle of a black frame, slowly turning into view from all sides, its \
         mirror surface dark grey with bright white streaks of reflected strip lights; it ripples all over and the bass \
         makes it ripple more. Wobble 0 a smooth ball, 1 deep ripples; Split how far droplets bulge out of it (0 \
         hidden, 1 hanging off on threads); Kick the droplets snap out and the blob brightens on every beat; Shine how \
         bright the reflected lights are; Colour 0 white lights, up to 1 neon lights round it.",
        about: "A liquid chrome blob that ripples with the bass and throws droplets on the kick. *Wobble*, *Split*.",
        wgsl: include_str!("generators/blob.wgsl"),
    },
    // Knot (2026-11-15, user): a torus knot, each turn of the strand one copy of its cross-section (no curve search).
    GeneratorDef {
        name: "Knot",
        params: &[("Knot", 0.0), ("Thickness", 0.4), ("Glow", 0.4), ("Kick", 0.5), ("Colour", 0.0)],
        look: "A glowing neon tube tied into a knot, turning slowly in the middle of a black frame, white-hot where the \
         tube faces the camera and dimmer at its edges, with a soft halo. Knot picks the knot (a trefoil, then knots \
         winding more often); Thickness thin wire (0) to a fat tube (1); Glow the halo around it (0 none); Kick a \
         pulse of light runs round the whole knot once a beat and the tube swells on the beat; Colour 0 white, up to \
         1 a neon colour with white cores.",
        about: "A neon knot turning in the dark. *Knot* picks how it winds, *Kick* sends light round it on the beat.",
        wgsl: include_str!("generators/knot.wgsl"),
    },
    // Cubes (2026-11-15, user): a solid in every 2-unit cell, morphing cube, ball, octahedron round a loop.
    GeneratorDef {
        name: "Cubes",
        params: &[("Shape", 0.0), ("Change", 0.67), ("Size", 0.5), ("Kick", 0.5), ("Colour", 0.0)],
        look: "A slow flight through a grid of white solids floating in black, each turning on its own, lit from above \
         with bright rims, fading to black in the distance. Shape 0 cubes, 0.5 balls, 1 octahedra, in between a mix; \
         Change how often they all morph on to the next shape (never, every 4, 2 or 1 beats); Size small (0) to big, \
         nearly touching (1); Kick they swell and flash on every beat; Colour 0 white, up to 1 a neon colour per solid.",
        about: "A flight through a grid of turning solids that morph from cubes to balls to octahedra on the beat. \
         *Shape*, *Change*.",
        wgsl: include_str!("generators/cubes.wgsl"),
    },
    // Clouds (2026-11-15, user): volume marched through four octaves of value noise, the camera's path kept clear.
    GeneratorDef {
        name: "Clouds",
        params: &[("Density", 0.5), ("Glow", 0.4), ("Lightning", 0.5), ("Colour", 0.0)],
        look: "A slow flight through grey-white clouds in the dark, soft and billowing, lit from above, boiling slowly, \
         with a clear path ahead and the distance fading to black; lightning flashes inside the clouds somewhere ahead \
         on every beat. Density 0 thin wisps, 1 thick cloud banks; Glow how much the clouds glow by themselves (0 \
         dimmer, only lit from above); Lightning how bright the flashes are (0 none); Colour 0 white, up to 1 neon \
         colours drifting through the clouds. Heavy on the GPU.",
        about: "A flight through glowing clouds with lightning on the beat. *Density* thickens them. Heavy on the GPU.",
        wgsl: include_str!("generators/clouds.wgsl"),
    },
    // Laser room (2026-11-15, user): beams from two heads, lit by the view ray's closest pass to each, not marched.
    GeneratorDef {
        name: "Laser room",
        params: &[("Beams", 0.43), ("Spread", 0.5), ("Sweep", 0.5), ("Haze", 0.4), ("Kick", 0.5), ("Colour", 0.0)],
        look: "Thin white laser beams fanning out from two bright points high at the back of a black room towards the \
         camera, glowing in drifting haze, sweeping side to side every 4 beats and up and down every 8; mostly black \
         between the beams. Beams 2 (0) to 16 (1); Spread how wide each fan opens; Sweep how far the beams swing (0 \
         still); Haze 0 crisp lines, 1 thick glowing shafts in fog; Kick a flash of every beam on every beat; Colour \
         0 white, up to 1 a colour per beam.",
        about: "Club lasers fanning through haze, sweeping on the beat. *Beams*, *Spread*, *Sweep*, *Haze*.",
        wgsl: include_str!("generators/laser_room.wgsl"),
    },
    // Strings to Contours (2026-11-17): the user's picks from a canvas of line figures after Chladni and Net
    // (the round ones only in their Fill form, the user's word: no circle mode).
    GeneratorDef {
        name: "Strings",
        params: &[("Strings", 0.4), ("Pluck", 0.5), ("Swing", 0.5), ("Wave", 0.5), ("Harmonics", 0.4), ("Colour", 0.0)],
        look: "A harp of thin glowing white vertical strings edge to edge on black, each paired with a horizontal line of \
         light that slides up and down it; where a string meets its line it burns into a white star flare, and the lines \
         glow brightest near their star, mostly black between. On each beat some strings are plucked: they shiver in a \
         standing wave and their stars flare brighter. Strings 8 (0) to 40 (1); Pluck the share plucked a beat (0 none, \
         only a slow sway); Swing how far a pluck throws them; Wave how far the stars travel up and down (0 a row across \
         the middle); Harmonics how many bends a plucked string shows; Colour 0 white, up to 1 a colour per string.",
        about: "Glowing strings with star flares sliding along them, plucked on the beat. *Pluck*, *Swing*, *Wave*.",
        wgsl: include_str!("generators/strings.wgsl"),
    },
    GeneratorDef {
        name: "Drum",
        params: &[("Modes", 0.4), ("Width", 0.4), ("Sand", 0.6), ("Change", 0.5), ("Kick", 0.5), ("Colour", 0.0)],
        look: "White sand figures of a vibrating round drum skin filling the whole frame on black: rings round the middle \
         crossed by spokes, the plate's rim beyond the corners, slowly turning; a new figure morphs in every Change step \
         and the bass and kick thicken the lines. Modes how intricate (more rings and spokes); Width the line width; Sand \
         0 smooth lines, 1 shimmering grains; Change 1, 2, 4, 8 or 16 beats a figure; Kick how much the kick thickens \
         them; Colour 0 white, up to 1 a colour per ring.",
        about: "Sand figures of a round drum skin filling the frame, a new one on the beat. *Modes*, *Sand*, *Change*.",
        wgsl: include_str!("generators/drum.wgsl"),
    },
    GeneratorDef {
        name: "Interference",
        params: &[("Sources", 0.4), ("Spacing", 0.5), ("Waves", 0.5), ("Width", 0.4), ("Kick", 0.5), ("Colour", 0.0)],
        look: "White lines on black where the waves of a few orbiting point sources cancel: a lace of curved fringes \
         filling the frame, flowing outwards and slowly turning. Sources 2 (0) to 8 (1); Spacing how far apart the \
         sources orbit; Waves how many fringes (finer at 1); Width the line width; Kick pushes the sources apart on the \
         beat; Colour 0 white, up to 1 colours by distance from the middle.",
        about: "The lace of lines where waves from orbiting sources cancel. *Sources*, *Spacing*, *Waves*.",
        wgsl: include_str!("generators/interference.wgsl"),
    },
    GeneratorDef {
        name: "Field lines",
        params: &[("Poles", 0.4), ("Lines", 0.5), ("Flip", 0.5), ("Spread", 0.5), ("Width", 0.3), ("Kick", 0.5), ("Colour", 0.0)],
        look: "Thin white magnetic field lines on black, even in width, curving between a few small white poles that \
         orbit the middle; at each Flip step poles change sign and the lines rewire into a new figure. Poles 2 (0) to 6 \
         (1); Lines 6 to 24 per pole; Flip never (0), or every 4 bars, 2 bars, bar, 2 beats or beat (1); Spread how far \
         the poles orbit; Width the line width; Kick thickens the lines on the beat; Colour 0 white, up to 1 a colour \
         per line.",
        about: "Magnetic field lines between orbiting poles, rewiring as poles flip on the beat. *Poles*, *Lines*, *Flip*.",
        wgsl: include_str!("generators/field_lines.wgsl"),
    },
    GeneratorDef {
        name: "Phyllotaxis",
        params: &[("Seeds", 0.5), ("Angle", 0.5), ("Drift", 0.3), ("Size", 0.4), ("Kick", 0.5), ("Colour", 0.0)],
        look: "White dots on black placed like the seeds of a sunflower head, spiralling out from the middle past the \
         frame's corners and slowly turning, the dots growing outwards. Seeds the spacing (0 dense, 1 sparse); Angle \
         0.5 the golden angle (an even spread), either side opens curving spiral arms; Drift a slow wobble of the angle \
         that opens and closes the arms; Size the dot size; Kick blooms the spiral out on the beat; Colour 0 white, up \
         to 1 colours from the middle out.",
        about: "Seeds of a sunflower head filling the frame. *Angle* off 0.5 opens spiral arms; *Kick* blooms it.",
        wgsl: include_str!("generators/phyllotaxis.wgsl"),
    },
    GeneratorDef {
        name: "Contours",
        params: &[("Lines", 0.5), ("Scale", 0.5), ("Flow", 0.5), ("Bold", 0.5), ("Width", 0.3), ("Kick", 0.5), ("Colour", 0.0)],
        look: "Thin white topographic contour lines on black over drifting noise hills, filling the frame, the levels \
         creeping steadily; some lines bolder. Lines 6 (0) to 30 levels; Scale 0 big hills, 1 small busy terrain; Flow \
         the direction the terrain drifts (0 and 1 the same); Bold none (0), or every 10th, 5th, 4th or 2nd line \
         bolder and the rest dimmer; Width the line width; Kick lifts the levels on the beat; Colour 0 white, up to 1 \
         colours by height.",
        about: "Topographic contour lines over drifting hills. *Lines*, *Scale*, *Bold* every few lines.",
        wgsl: include_str!("generators/contours.wgsl"),
    },
    // The ten looks of 2026-11-18 start here: ported from WebGL prototypes the user picked.
    // The prototype's Speed is gone (no parameter scales time); Bend, Lift, Distance and Hole were not in it.
    GeneratorDef {
        name: "Tunnel truchet",
        params: &[("Cells", 0.4), ("Width", 0.3), ("Flip", 0.5), ("Colour", 0.0)],
        look: "A maze of white quarter-circle arcs on black lining the inside of a round tunnel, flying towards the viewer, \
         the middle dark, rings of it pulsing brighter with the beat; every two beats some tiles turn a quarter over one \
         beat, rewiring the maze. Cells 6 (0) to 32 tiles round; Width the line thickness; Flip the share of tiles that \
         turn (0 none); Colour 0 white, above it neon colours by depth, the value turning the hue.",
        about: "Truchet arcs lining a tunnel, flying in; some tiles turn every two beats. *Cells*, *Flip*.",
        wgsl: include_str!("generators/tunnel_truchet.wgsl"),
    },
    GeneratorDef {
        name: "Dot grid",
        params: &[("Dots", 0.4), ("Size", 0.35), ("Wave", 0.5), ("Kick", 0.5), ("Colour", 0.0)],
        look: "A square grid of white dots on black filling the frame; a wave travelling out from the middle pushes them \
         to and fro and swells them, and every beat kicks the ones near the middle outwards. Dots 10 (0) to 50 rows; Size \
         the dots' size (never 0); Wave how far the wave pushes (0 none); Kick how far the beat does (0 no beat; both 0 is a \
         still, dimmer grid); Colour 0 white, above it neon colours from the middle out, the value turning the hue.",
        about: "A grid of dots pushed about by a travelling *Wave*, and kicked out from the middle on every beat (*Kick*).",
        wgsl: include_str!("generators/dot_grid.wgsl"),
    },
    // After Life, its state in the picture too: no hidden counts are needed, it never settles (Spark relights a
    // board that died), so nothing is sown afresh and Seed is only how it starts.
    GeneratorDef {
        name: "Brian's Brain",
        params: &[("Cells", 0.45), ("Rate", 0.5), ("Trail", 0.5), ("Spark", 0.3), ("Seed", 0.3), ("Colour", 0.0)],
        look: "Brian's Brain, a cellular automaton stepping on the beat: small white square cells on black that fire, dim \
         for a step and go out, so the board is full of short streaks travelling in straight lines and never settles; \
         cells that went out leave a faint fading trail. Cells is the board's fineness; Rate 2, 4, 8 or 16 steps a beat; \
         Trail how long the trails last; Spark how many clumps of new cells every beat throws in (at 0 the board can \
         die out to black for good); Seed how full the board starts; Colour 0 white, above it neon colours, firing, \
         dimmed and trail each their own, the value turning the hue.",
        about: "A Life-like rule where cells fire, fade and travel in streaks instead of settling. *Spark* throws new \
         ones in on every beat.",
        wgsl: include_str!("generators/brian_s_brain.wgsl"),
    },
    // Six looks rebuilt from patterns of bookofshapes.com (2026-11-18, user picked them from WebGL studies): still
    // prints there, so what moves with time and what the beat does are ours. Written from the patterns'
    // descriptions, under our own names; the site's licence says a generator built from its patterns counts as
    // redistributing them, which the user was told before choosing.
    GeneratorDef {
        name: "Half moons",
        params: &[("Cells", 0.3), ("Move", 0.45), ("Stagger", 0.5), ("Random", 0.5), ("Colour", 0.0)],
        look: "A grid of square cells, each white or black with a half circle of the other colour on one edge, about half \
         the frame white. On every beat each half circle swells over its cell until the cell is its colour, and a new one \
         comes in from an edge; still between the steps. Cells 4 (0) to 20 rows; Move how much of the beat the swell \
         takes (0 a snap, 1 the whole beat); Stagger spreads the step across the grid from left to right (0 all at once); \
         Random 0 every cell takes the same edge, turning round each beat, 1 each its own; Colour 0 white, above it \
         neon colours per cell, the value turning the hue.",
        about: "Cells of half circles that swell over their cell on every beat while new ones come in. *Stagger* sends \
         the step across the grid.",
        wgsl: include_str!("generators/half_moons.wgsl"),
    },
    GeneratorDef {
        name: "Sun cells",
        params: &[("Cells", 0.3), ("Size", 0.5), ("Rule", 0.0), ("Kick", 0.5), ("Colour", 0.0)],
        look: "A grid of cells each holding the same white circle on black, cut off by its cell; a wave across the grid \
         moves where each circle sits, so they rise and set through the cells like suns (Rule 0) or gather into one \
         big flower round the middle (Rule 1, between them a blend). Cells 6 (0) to 30 rows; Size the circle, a third \
         of a cell (0) to most of it (1); Kick throws every circle further on the beat (0 no beat); Colour 0 white, \
         above it neon colours from the middle out, the value turning the hue.",
        about: "The same circle in every cell, cut off by it, rising like suns or opening into one big flower (*Rule*).",
        wgsl: include_str!("generators/sun_cells.wgsl"),
    },
    GeneratorDef {
        name: "Ribbons",
        params: &[("Cells", 0.3), ("Stripes", 0.35), ("Warp", 0.45), ("Flip", 0.3), ("Colour", 0.0)],
        look: "White diagonal stripes on black filling the frame, about half white: a slowly bending grid whose every cell \
         is striped along one of its diagonals, the stripes running on across cell borders and meeting in chevrons and \
         diamonds. Cells 4 (0) to 18 rows; Stripes 2 (0) to 10 stripes a cell; Warp how much the grid bends (0 straight); \
         Flip the share of cells that swap their diagonal on each beat (0 no beat); Colour 0 white, above it neon \
         colours per cell, the value turning the hue.",
        about: "Diagonal stripes through a bending grid, meeting in chevrons and diamonds. *Flip* swaps diagonals on \
         the beat.",
        wgsl: include_str!("generators/ribbons.wgsl"),
    },
    GeneratorDef {
        name: "Woven",
        params: &[("Grid", 0.3), ("Lines", 0.4), ("Warp", 0.5), ("Kick", 0.4), ("Colour", 0.0)],
        look: "A fine white grid of thin lines on black, mostly black, pulled out of shape like stretched fabric: a coarse \
         grid's corners wander and every coarse cell is ruled straight between its four corners, so the lines bend only \
         at the coarse borders. Grid 3 (0) to 10 coarse rows; Lines 4 (0) to 16 lines across each coarse cell; Warp how \
         far the corners wander (0 a straight grid); Kick shoves them further on the beat (0 no beat); Colour 0 white, \
         above it neon colours from the middle out, the value turning the hue.",
        about: "A fine grid stretched like fabric by wandering corners. *Warp* pulls it, *Kick* shoves it on the beat.",
        wgsl: include_str!("generators/woven.wgsl"),
    },
    GeneratorDef {
        name: "Pinwheel",
        params: &[("Cells", 0.35), ("Noise", 0.1), ("Slope", 0.75), ("Roll", 1.0), ("Colour", 0.0)],
        look: "A grid of white half-square triangles on black, half the frame white: at the top they lock into pinwheels, \
         an even grey; further down more and more turn at random and clot into clusters, along a drifting front. Cells \
         6 (0) to 36 rows; Noise the share of random cells everywhere (1 all random); Slope how fast the random share \
         grows down the frame (0 even); Roll on gives the random cells new turns every beat, off keeps them still; \
         Colour 0 white, above it neon colours from top to bottom, the value turning the hue.",
        about: "Triangles locked in pinwheels at the top, clotting into noise further down. *Roll* re-turns the noisy \
         ones on the beat.",
        wgsl: include_str!("generators/pinwheel.wgsl"),
    },
    GeneratorDef {
        name: "Beads",
        params: &[("Knot", 0.3), ("Beads", 0.5), ("Size", 0.45), ("Kick", 0.5), ("Colour", 0.0)],
        look: "Thin white circle outlines on black, strung along a slowly turning knot in perspective and stacked far to \
         near, each black inside so it hides the ones behind; mostly black. Knot Ring (0), Trefoil, Cinquefoil or Coil \
         (1); Beads 24 (0) to 144 circles; Size the circles' size; Kick swells them on the beat in a wave along the \
         knot (0 no beat); Colour 0 white, above it neon colours along the knot, the value turning the hue. Heavy on \
         the GPU.",
        about: "Circles strung on a turning knot, stacked far to near. *Knot* picks the path, *Kick* swells them on \
         the beat. Heavy on the GPU.",
        wgsl: include_str!("generators/beads.wgsl"),
    },
    // Lightning on the beat: bolts from the edges, each forking (one fork fewer than there are bolts), drawn from
    // the strike's number so every view shows the same strike; sparks crackle on the off-beat.
    GeneratorDef {
        name: "Arcs",
        params: &[
            ("Bolts", 0.5),
            ("Jitter", 0.45),
            ("Aim", 0.0),
            ("Every", 0.0),
            ("Afterglow", 0.3),
            ("Crackle", 0.4),
            ("Colour", 0.0),
            ("Hue", 0.62),
        ],
        look: "Branching white lightning on black that strikes on the beat and goes black between strikes; each strike \
         new. Bolts 1 (0, one clean line) to 5 (1, a forking tangle); Jitter how ragged (0 nearly straight); Aim \
         Centre (bolts from the edges to a point near the middle), Wander (to a point anywhere) or Across (edge to \
         edge); Every strikes every beat, every 2 beats or once a bar; Afterglow 0 one bare flash, up from there a \
         re-strike flicker and a longer glow; Crackle small sparks on the off-beat, louder with the highs (0 none); \
         Colour 0 white, 0.5 one colour picked by Hue, 1 every strike its own colour.",
        about: "Branching lightning striking on the beat, black between. *Afterglow* adds the re-strike flicker, \
         *Crackle* sparks on the hats.",
        wgsl: include_str!("generators/arcs.wgsl"),
    },
    // An oscilloscope in XY mode: 65 536 dots spaced evenly in time along a 3D figure, so where the beam is slow
    // it burns bright, kept brightest-wins under a fading phosphor (`GeneratorDef::beam`).
    GeneratorDef {
        name: "Scope",
        params: &[
            ("Figure", 0.0),
            ("Detail", 0.33),
            ("Spin", 0.35),
            ("React", 0.5),
            ("Trail", 0.5),
            ("Write", 0.0),
            ("Colour", 0.0),
            ("Hue", 0.33),
        ],
        look: "A thin glowing white line on black drawn as an oscilloscope beam: a figure turning in 3D, bright where the \
         beam slows, a faint thread where it races, mostly black. Figure Changes (0: a new figure every 2 bars, \
         morphing over a beat) or one of Lissajous, Rose, Globe, Knot, Star, Harmonograph, Coil, Burst; Detail more \
         loops or petals in four steps; Spin how fast it turns; React how much the spectrum shakes it and the beat pops \
         it (0 still); Trail the phosphor's afterglow (0 none); Write above 0 draws only a short stretch going round \
         every 2 beats; Colour 0 white, 0.5 one colour picked by Hue (0.33 a scope's green), 1 a rainbow along the beam.",
        about: "An oscilloscope beam drawing figures that turn in 3D and morph every 2 bars. *Write* lets you watch it \
         draw.",
        wgsl: include_str!("generators/scope.wgsl"),
    },
    // Aurora and Caustics: picked by the user on 2026-11-24 from a WebGL design canvas of ten (its GLSL is the
    // reference); values are its defaults, untried in the app
    GeneratorDef {
        name: "Aurora",
        params: &[("Curtains", 0.4), ("Height", 0.5), ("Ripple", 0.5), ("Kick", 0.4), ("Colour", 0.0)],
        look: "Soft white curtains of light hanging over black, like the northern lights: each has a wavy lower edge just \
         below the middle and fades upwards, with fine rays running up through it, drifting slowly; the lower third \
         stays mostly black. Curtains 2 (0) to 6; Height how far up they reach; Ripple how much their edges wave; Kick \
         brightens them on the beat (0 steady); Colour 0 white, above it neon colours from the edge up, the value \
         turning the hue.",
        about: "Curtains of light rippling over the dark, rays running up from a wavy edge. *Curtains*, *Height*; *Kick* \
         brightens them on the beat.",
        wgsl: include_str!("generators/aurora.wgsl"),
    },
    GeneratorDef {
        name: "Caustics",
        params: &[("Scale", 0.4), ("Sharp", 0.5), ("Pulse", 0.3), ("Colour", 0.0)],
        look: "A net of thin bright white lines on black filling the frame, always moving, like the light water throws on \
         the floor of a pool: two nets of rounded cells, one finer, bending slowly. Scale 0 a few big cells, 1 many \
         small ones; Sharp thins the lines (0 soft and glowing); Pulse makes the net flare on the beat (0 steady); \
         Colour 0 white, above it neon colours, the value turning the hue.",
        about: "The net of light water throws on a pool's floor, always moving. *Sharp* thins the lines, *Pulse* \
         flares them on the beat.",
        wgsl: include_str!("generators/caustics.wgsl"),
    },
    // Block chase and Rim: picked by the user on 2026-11-24 from a second WebGL page of ten generators for gaps (its
    // GLSL is the reference, where Block chase was "Chase": a name the Shape effect has); Block chase for the Lights
    // tab's pixel map, Rim for slices mapped onto boxes and trusses. Values are its defaults, untried in the app
    GeneratorDef {
        name: "Block chase",
        params: &[("Blocks", 0.3), ("Pattern", 0.0), ("Rate", 0.33), ("Tail", 0.35), ("Colour", 0.0)],
        look: "Upright white blocks side by side across the frame, mostly black: one lit at a time, stepping on the beat \
         with a fading tail behind it, made for a few light heads to sample. Blocks 4 to 16; Pattern runs across, \
         bounces, steps out from the middle, jumps at random, or picks one of those every bar (1); Rate a step every \
         2 beats (0) to 4 a beat (1); Tail 0 only the lit block, up to 6 dimmer ones behind; Colour 0 white, above it \
         neon colours across the blocks, the value turning the hue.",
        about: "Upright blocks lit one after another on the beat, with a fading tail. *Pattern* runs, bounces, steps out \
         from the middle or jumps.",
        wgsl: include_str!("generators/block_chase.wgsl"),
    },
    GeneratorDef {
        name: "Rim",
        params: &[("Frames", 0.2), ("Runners", 0.33), ("Length", 0.4), ("Width", 0.3), ("Colour", 0.0)],
        look: "Thin dim white outlines of the frame's edge and of smaller frames nested inside it, on black, with bright \
         comets running round each, neighbouring frames the opposite way; the outlines flash on the beat. Frames 1 to \
         6; Runners 1 to 4 comets a frame; Length how long each comet's tail is; Width the lines' width; Colour 0 \
         white, above it neon colours round the frames, the value turning the hue.",
        about: "Lights running round the frame's edge and round frames nested inside it, each the other way. *Frames*, \
         *Runners*.",
        wgsl: include_str!("generators/rim.wgsl"),
    },
    // Drift and Gears: picked by the user on 2026-11-24 from the same page; Drift's Turn there scaled the beat
    // (against the time rule), so here it is Step, a stepped beat rate. Values are its defaults, untried in the app
    GeneratorDef {
        name: "Drift",
        params: &[("Discs", 0.33), ("Segments", 0.4), ("Step", 0.0), ("Colour", 0.0)],
        look: "Round discs of rings cut into black, dark grey, white and light grey segments, filling the frame on a \
         grey ground: the peripheral drift illusion, which seems to turn while it stands still, neighbouring discs \
         against each other; high contrast, busy. Discs 1 to 4 down the frame; Segments 16 to 48 round; Step 0 still, \
         above it a segment's real turn every bar, 2 beats or beat; Colour 0 white and greys, above it neon colours \
         per disc, the value turning the hue.",
        about: "Discs of black, grey and white segments that seem to turn while they stand still. *Step* makes them \
         really turn on the beat.",
        wgsl: include_str!("generators/drift.wgsl"),
    },
    GeneratorDef {
        name: "Gears",
        params: &[("Size", 0.25), ("Teeth", 0.25), ("Snap", 0.5), ("Fill", 0.0), ("Colour", 0.0)],
        look: "A wall of meshed gears filling the frame as thin white outlines on black (hub, spokes, toothed rim), \
         each moving one tooth on every beat in a quick step, neighbours turning the other way. Size 2 to 6 gears \
         down the frame; Teeth 8 to 24; Snap how far each step overshoots (0 none); Fill 0 outlines, 1 solid grey \
         faces; Colour 0 white, above it neon colours per gear, the value turning the hue.",
        about: "Meshed gears moving one tooth on every beat, each driving its neighbours. *Snap* overshoots the step, \
         *Fill* makes them solid.",
        wgsl: include_str!("generators/gears.wgsl"),
    },
    // Clovers: the user's reference (2026-11-24) was an LED panel of clover outlines filmed close, tiles lighting in
    // colours with rays off them; with LED screen and God rays after it. Values are guesses, untried in the app
    GeneratorDef {
        name: "Clovers",
        params: &[("Size", 0.4), ("Pattern", 0.0), ("Outline", 0.35), ("Base", 0.3), ("Colour", 0.0), ("Rate", 0.5), ("Ground", 0.3)],
        look: "A wall of four-lobed clover outlines on a dim grey ground, set on a grid turned 45° so the rows sit \
         offset, with hair-thin seams between the tiles; most tiles dim, some lit bright in beat patterns, a lit \
         tile's inside glowing faintly. Size 3 to 12 rows of tiles down the frame; Pattern below 0.25 picks a new \
         pattern every bar, above it random tiles, a diagonal sweep or rings from the middle; Outline thin to thick \
         lines; Base how bright the unlit tiles and seams are (0 black); Colour 0 white, above it each lit tile a \
         neon colour near the value's hue; Rate a step every 2 bars (0), bar, 2 beats, beat or half beat (1); \
         Ground how bright the surface between the tiles is, brighter in the middle (0 black).",
        about: "A wall of clover outlines lighting up on the beat. *Pattern* picks sparkle, sweep or rings; *Base* \
         keeps unlit tiles showing.",
        wgsl: include_str!("generators/clovers.wgsl"),
    },
    // Depth dust (user, 2026-12-04, from a TouchDesigner patch of theirs): values are guesses, untried in the app
    GeneratorDef {
        name: "Depth dust",
        params: &[
            // the depth kit's order: range, the dots, the dust's motion, Colour, then the camera's setup with People last
            // (user, 2026-12-04, on an unreleased branch, so saved clips were not moved over; values are guesses)
            ("Near", crate::DEPTH_PARAMS[2].1),
            ("Far", crate::DEPTH_PARAMS[3].1),
            ("Density", 0.5),
            ("Size", 0.3),
            ("Variety", 0.0),
            ("Perspective", 0.5),
            ("Shrink", 0.0),
            ("Life", 0.5),
            ("Drift", 0.4),
            ("Fall", 0.5),
            ("Shed", 0.3),
            // Kick on every depth generator (user, 2026-12-05; saved clips not moved over, the branch is unreleased)
            ("Kick", 0.3),
            ("Colour", 0.0),
            ("Fill", 1.0),
            ("Mirror", 1.0),
            ("People", 0.0),
        ],
        look: "Glowing white dots on black covering whatever an Azure Kinect depth camera sees between Near and Far (people \
         on a dance floor); where someone moves away, the dots they leave stay behind and drift off as swirling dust, \
         fading. Black without a depth camera or with nobody in range. Near and Far in metres (0 to 6); Density how many \
         dots, 16 thousand at 0 to 260 thousand at 1, smoothly, so it can be played; Size of each dot, nearer ones \
         bigger; Variety how much the dots' sizes differ; Perspective how much bigger nearer dots are, 0 all alike; \
         Shrink how much the dust shrinks as it fades; Life how long the dust lasts, 0.5 to 10 seconds, 1 for ever; \
         Drift how fast the dust swirls, and the bass pushes it; Fall 0.5 none, down to 0 the dust rises like smoke, up \
         to 1 it falls like sand; Shed how much dust comes off people who stand still, more on the beat (0 only when \
         they move); Kick makes the dots swell and flare on the beat (0 none); Colour 0 white, up to 1 neon colours by \
         depth; Fill and Mirror place the depth as a Depth clip with \
         the same values does; People on keeps only people between Near and Far (walls, tables and the booth stay \
         dark), once the people finder runs. Heavy on the GPU, at high Density most of all.",
        about: "Dots on whoever an Azure Kinect sees between *Near* and *Far*, left behind as drifting dust when they \
         move.",
        wgsl: include_str!("generators/depth_dust.wgsl"),
    },
    // Depth coral (user, 2026-12-04): Reaction diffusion grown from the bodies; values are guesses, untried in the app
    GeneratorDef {
        name: "Depth coral",
        params: &[
            ("Near", crate::DEPTH_PARAMS[2].1),
            ("Far", crate::DEPTH_PARAMS[3].1),
            ("Pattern", 0.0),
            ("Speed", 0.5),
            ("Decay", 0.5),
            // Grain and Perspective guesses; People last, as Depth dust (user, 2026-12-04, saved clips not moved over)
            ("Grain", 0.17),
            ("Perspective", 0.5),
            ("Kick", 0.3),
            ("Colour", 0.0),
            ("Fill", 1.0),
            ("Mirror", 1.0),
            ("People", 0.0),
        ],
        look: "Organic white patterns, coral, a maze, spots or fingerprint whorls, growing over whatever an Azure Kinect \
         depth camera sees between Near and Far (people on a dance floor), on black, shaded by the body's shape. Black \
         without a depth camera or until someone is in range. Near and Far in metres (0 to 6); Pattern Coral, Maze, \
         Spots or Fingerprint; Speed how fast it grows; Decay 0 creeps on from the dancers until the frame is full, \
         higher keeps it to them and lets it die back where they have left, within seconds at 0.5; Grain how coarse the \
         pattern is, 0 finest; Perspective how much coarser it is on nearer parts, 0 alike; Kick drops a burst of new \
         growth on the body and flashes the pattern on the beat (0 none); Colour 0 white, up to 1 neon \
         colours by distance, nearer parts brighter; Fill and Mirror place the depth as a Depth clip with the same \
         values does; People on grows only from people, once the people finder runs. Heavy on the GPU.",
        about: "Coral, maze, spot or whorl patterns growing out of whoever an Azure Kinect sees between *Near* and *Far*.",
        wgsl: include_str!("generators/depth_coral.wgsl"),
    },
    // Depth trails (user, 2026-12-04): Depth dust's idea with line trails instead of dots; values are guesses, untried
    GeneratorDef {
        name: "Depth trails",
        params: &[
            ("Near", crate::DEPTH_PARAMS[2].1),
            ("Far", crate::DEPTH_PARAMS[3].1),
            ("Spacing", 0.3),
            ("Life", 0.3),
            ("Drift", 0.4),
            ("Kick", 0.3),
            ("Colour", 0.0),
            ("Fill", 1.0),
            ("Mirror", 1.0),
            ("People", 0.0),
        ],
        look: "Thin white lines on black tracing whatever an Azure Kinect depth camera sees between Near and Far (people \
         on a dance floor): the outline and contour lines round the body's shape; every move leaves streaks of fading \
         lines behind it that drift off, so dancing draws long swirling trails, and a body standing still shows dimmer \
         lines. Black without a depth camera or with nobody in range. Near and Far in metres (0 to 6); Spacing how far \
         apart the contour lines are, about 2 cm to half a metre; Life how long the trails last, 0.2 to 4 seconds; \
         Drift how fast the trails flow away, and the bass pushes them; Kick on the beat draws a still body's lines \
         full and throws the trails off faster (0 none); Colour 0 white, up to 1 neon colours by \
         distance; Fill and Mirror place the depth as a Depth clip with the same values does; People on traces only \
         people, once the people finder runs.",
        about: "Line trails tracing every move of whoever an Azure Kinect sees between *Near* and *Far*.",
        wgsl: include_str!("generators/depth_trails.wgsl"),
    },
    // Depth streaks (user, 2026-12-04): dots on the body that become lines as it moves; values are guesses, untried
    GeneratorDef {
        name: "Depth streaks",
        params: &[
            ("Near", crate::DEPTH_PARAMS[2].1),
            ("Far", crate::DEPTH_PARAMS[3].1),
            ("Trail", 0.25),
            ("Size", 0.3),
            ("Reach", 0.5),
            ("Density", 0.5),
            ("Kick", 0.3),
            ("Colour", 0.0),
            ("Fill", 1.0),
            ("Mirror", 1.0),
            ("People", 0.0),
        ],
        look: "Fine white dots on black covering whatever an Azure Kinect depth camera sees between Near and Far (people \
         on a dance floor); when someone moves, the dots follow them and draw thin lines along the move, so dancing \
         leaves a mass of streaks that fade. Black without a depth camera or with nobody in range. Near and Far in \
         metres (0 to 6); Trail how long the lines last, 0.2 to 4 seconds; Size how thick the dots and lines are; \
         Reach how much of the body round a dot it follows, and how fast a move; Density how many dots, 4 thousand \
         at 0 to 32 thousand at 1, \
         smoothly, so it can be played; Kick throws the dots out from the body on the beat, up to 0.1 screen heights, \
         drawing a burst of lines as they snap back, and thickens them (0 none); \
         Colour 0 white, up to 1 neon colours; Fill and Mirror place the \
         depth as a Depth clip with the same values does; People on keeps only people, once the people finder runs. \
         Heavy on the GPU.",
        about: "Dots on whoever an Azure Kinect sees between *Near* and *Far* that turn into lines as they move.",
        wgsl: include_str!("generators/depth_streaks.wgsl"),
    },
    // Depth chrome (user, 2026-12-05: people chrome, like the Terminator, all shiny); values are guesses, untried
    GeneratorDef {
        name: "Depth chrome",
        params: &[
            ("Near", crate::DEPTH_PARAMS[2].1),
            ("Far", crate::DEPTH_PARAMS[3].1),
            ("Smooth", 0.4),
            ("Shine", 0.6),
            ("Spin", 0.25),
            ("Kick", 0.3),
            ("Colour", 0.0),
            ("Fill", 1.0),
            ("Mirror", 1.0),
            ("People", 0.0),
        ],
        look: "Whoever an Azure Kinect depth camera sees between Near and Far (people on a dance floor) as polished \
         chrome on black, liquid metal like the T-1000: rounded silver bodies mirroring a bright sky, a dark floor, a \
         hard horizon line and softboxes that sweep across them. Black without a depth camera or with nobody in range. \
         Near and Far in metres (0 to 6); Smooth how far the rounding reaches in from the outline, and how much of the \
         camera's noise it smooths away; Shine 0 soft satin, 1 a hard mirror; Spin how fast the reflected room turns, \
         0 still, 1 a quarter turn a beat; Kick sends a ripple through the metal and flares it on the beat (0 none); \
         Colour 0 silver, up to 1 tinted neon metal by distance; Fill and Mirror \
         place the depth as a Depth clip with the same values does; People on keeps only people, once the people \
         finder runs. Heavy on the GPU.",
        about: "Whoever an Azure Kinect sees between *Near* and *Far* as shiny liquid chrome.",
        wgsl: include_str!("generators/depth_chrome.wgsl"),
    },
    // The eight below are the user's picks from the look playground (2026-12-07, WebGL prototypes), with the
    // defaults chosen there. What a prototype's Speed scaled in time is a turn the engine adds up (`turn_rate`),
    // and a Kick that gave a share of a quarter turn each beat is Flip, a picker of how often a whole one comes.
    GeneratorDef {
        name: "Web",
        params: &[("Spokes", 0.25), ("Threads", 0.25), ("Sag", 0.5), ("Tremble", 0.5), ("Pulse", 1.0), ("Spin", 0.5), ("Colour", 0.0)],
        look: "A spider's web of thin glowing white lines on black, filling the frame from its middle: straight spokes and \
         one thread spiralling out across them, brightest as small stars where thread and spoke meet, mostly black between. \
         The thread creeps inwards; every two beats a ring of light runs out from the middle. Spokes 5 (0) to 30; Threads \
         how close the thread's turns lie; Sag how far it hangs towards the middle between two spokes (0 round arcs); \
         Tremble how far the beat shakes it (0 none); Pulse how much the ring of light outshines the rest (0 an even web); \
         Spin 0.5 still, below it turning one way, above it the other; Colour 0 white, above it neon colours from the \
         middle out, the value turning the hue.",
        about: "A spider's web, lit where thread meets spoke; a ring of light runs out with the beat. *Spokes*, *Sag*.",
        wgsl: include_str!("generators/web.wgsl"),
    },
    GeneratorDef {
        name: "Chords",
        params: &[("Lines", 0.5), ("Table", 0.5), ("Drift", 1.0), ("Kick", 0.5), ("Pulse", 0.75), ("Colour", 0.0)],
        look: "Thin white straight lines on black inside one big circle in the middle of the frame, each joining a point \
         on the circle to the point a fixed number of times as far round (a times table on a circle), so curves with \
         one or more lobes burn out white where the lines pile up; black outside the circle. The whole figure turns \
         slowly and once a bar a light goes round the ring. Lines 20 (0) to 120; Table which table, 2 (0, one lobe) to \
         8 (seven lobes), in between the figure folding from one to the next; Drift how fast the table counts on by \
         itself (0 still); Kick how far the circle swells on the beat (0 none); Pulse how much the passing light \
         outshines the rest (0 even); Colour 0 white, above it neon colours round the ring, the value turning the hue. \
         Heavy on the GPU.",
        about: "Straight lines across a circle that pile up into curves. *Table* picks the figure, *Drift* lets it fold on.",
        wgsl: include_str!("generators/chords.wgsl"),
    },
    GeneratorDef {
        name: "Facet tunnel",
        params: &[("Sides", 0.5), ("Height", 0.5), ("Jitter", 0.0), ("Edges", 0.0), ("Speed", 0.5), ("Pulse", 0.75), ("Colour", 0.0)],
        look: "A flight down a round tunnel whose wall is flat triangles, each one flat shade of grey from black to white \
         by how it faces a lamp wandering round, hard edges between them, a black hole in the middle. Every two beats a \
         band of light runs out along the wall. Sides 6 (0) to 24 triangles' cells round; Height how rough the wall is \
         (0 smooth and evenly lit); Jitter 0 an even grid, 1 corners pushed about into uneven triangles; Edges 0 lit \
         faces, 0.5 faces with white outlines, 1 outlines alone on black; Speed slow (0) to fast; Pulse how much the \
         band of light outshines the rest (0 even); Colour 0 white, above it neon colours down the tunnel, the value \
         turning the hue.",
        about: "A flight down a tunnel of flat, hard-lit triangles. *Edges* turns the faces into a wireframe.",
        wgsl: include_str!("generators/facet_tunnel.wgsl"),
    },
    GeneratorDef {
        name: "Columns",
        params: &[("Zoom", 0.5), ("Height", 0.5), ("Ripple", 1.0), ("Turn", 0.0), ("Tilt", 0.5), ("Colour", 0.0)],
        look: "A floor of square columns side by side seen from above at an angle, filling the frame: white tops with a \
         thin dark rim, one pair of sides grey, the other nearly black, low columns dimmer, fading into black far away. \
         The heights rise and fall as rings running out from the middle, a full swing every two beats. Zoom near, few \
         big columns (0) to far, many small (1); Height how tall they get; Ripple 0 every column swinging slowly by \
         itself, 1 all of them in the rings; Turn how fast the camera goes round the middle (0 still); Tilt the camera \
         low, looking along the tops (0), to high, looking down on them (1); Colour 0 white, above it neon colours by \
         height, the value turning the hue.",
        about: "A floor of square columns whose heights ripple out from the middle with the beat. *Ripple*, *Tilt*.",
        wgsl: include_str!("generators/columns.wgsl"),
    },
    GeneratorDef {
        name: "Tumblers",
        params: &[("Cells", 0.0), ("Ripple", 0.5), ("Speed", 1.0), ("Flip", 0.5), ("Size", 0.5), ("Colour", 0.0)],
        look: "A flat wall of cubes on a square grid on black, seen straight on without perspective, all tumbling about \
         two axes at once: under one hard light each face is white, grey or black, so the wall is a pattern of hard \
         shapes that keeps changing. Cells 3 (0) to 17 rows of cubes; Ripple how much later the cubes further from \
         the middle flip, so a flip runs outwards (0 all at once); Speed how fast they tumble by themselves (0 still); \
         Flip how often they all snap a quarter turn on (never, every bar, 2 beats or beat); Size small cubes far \
         apart (0) to big (1); Colour 0 white, above it neon colours in rings from the middle, the value turning the hue.",
        about: "A wall of tumbling cubes under one hard light. *Flip* snaps them a quarter turn on the beat, *Ripple* \
         sends it outwards.",
        wgsl: include_str!("generators/tumblers.wgsl"),
    },
    GeneratorDef {
        name: "Louvres",
        params: &[("Slats", 0.25), ("Panels", 0.5), ("Phase", 0.5), ("Speed", 0.5), ("Flip", 1.0), ("Colour", 0.0)],
        look: "A wall of horizontal slats like window blinds, in panels side by side with thin black gaps, seen straight \
         on: each slat turns on its long axis, white face on, darkening as it turns away, a thin line edge on with black \
         above and below, so bright and dark bands run over the wall. Slats 4 (0) to 32 rows; Panels 1 (0) to 10 across; \
         Phase how far each row and panel is turned on from the last (0 all alike, the wall blinking as one); Speed how \
         fast they turn by themselves (0 still); Flip how often they all snap a quarter turn on (never, every bar, \
         2 beats or beat); Colour 0 white, above it a neon colour per panel, the value turning the hue.",
        about: "A wall of turning slats, like blinds opening and closing in waves. *Phase* sets the wave, *Flip* snaps \
         them on the beat.",
        wgsl: include_str!("generators/louvres.wgsl"),
    },
    GeneratorDef {
        name: "Twisted bars",
        params: &[("Bars", 0.25), ("Twist", 0.25), ("Phase", 0.5), ("Speed", 0.5), ("Flip", 0.5), ("Width", 0.5), ("Colour", 0.0)],
        look: "Upright square bars side by side on black, seen straight on, each twisted along its length like a barley \
         sugar stick: under one hard light from the side its faces are white, grey and black stripes winding up the bar, \
         climbing as the bars turn. Bars 3 (0) to 19; Twist none, plain bars blinking as they turn (0), to tightly \
         wound (1); Phase how far each bar is turned on from the last (0 all alike); Speed how fast they turn by \
         themselves (0 still); Flip how often they all snap a quarter turn on (never, every bar, 2 beats or beat); \
         Width thin bars with black between (0) to bars that touch (1); Colour 0 white, above it a neon colour per bar, \
         the value turning the hue.",
        about: "Square bars twisted like barley sugar, their faces winding up as hard stripes. *Twist*, *Flip*.",
        wgsl: include_str!("generators/twisted_bars.wgsl"),
    },
    GeneratorDef {
        name: "Chains",
        params: &[("Zoom", 0.5), ("Twist", 0.5), ("Speed", 0.75), ("Step", 0.5), ("Sway", 0.5), ("Spikes", 0.75), ("Colour", 0.0)],
        look: "Steel chains hanging side by side from top to bottom on black, round links with a thorn out of each side, \
         under one hard light: lit parts white with small hot glints, the rest black. Every other chain runs up, the \
         others down. Zoom close, a few big chains (0), to far, many thin ones (1); Twist how far each chain is wound \
         about itself; Speed how fast they run; Step 0 an even run, 1 standing still and jumping on every beat; Sway \
         how far they swing towards and away from the camera (0 none); Spikes how long the thorns are (0 plain links); \
         Colour 0 white steel, above it a neon colour per chain, the value turning the hue.",
        about: "Spiked steel chains running up and down under a hard light. *Step* makes them jump on the beat, \
         *Spikes* grows the thorns.",
        wgsl: include_str!("generators/chains.wgsl"),
    },
    // The three below are the user's picks from the chrome loop playground (2026-12-18, WebGL prototypes after a
    // poster's floating chrome ribbon), with the defaults chosen there; they share `generators/chrome.wgsl`.
    GeneratorDef {
        name: "Chrome loop",
        params: &[
            ("Size", 0.4),
            ("Width", 0.45),
            ("Twist", 0.25),
            ("Saddle", 0.55),
            ("Prism", 0.5),
            ("Kick", 0.6),
            ("Speed", 0.25),
            ("Colour", 0.0),
        ],
        look: "One flat band of liquid chrome bent into a closed loop, floating tipped towards the camera in the middle \
         of a black frame and slowly turning and rocking; a mirror of a dark studio, mostly grey with long bright white \
         streaks of light running along its curves, with thin red and blue fringes at its edges. Size small (0) to \
         filling the frame (1); Width a thin wire (0) to a wide band (1); Twist how often the band turns over round the \
         loop (none, half, up to two turns); Saddle a flat ring (0) to lifted in two lobes so it seems to fold over \
         itself (1); Prism how far the colours split at its edges (0 none); Kick how hard a kink of twist shoots round \
         the band on each beat, wringing it over and lifting it as it passes (0 none); Speed how fast it turns; Colour \
         0 silver, above it a neon colour running through the streaks, the value turning the hue. Heavy on the GPU.",
        about: "A floating loop of liquid chrome, streaked with light. *Saddle* folds it, *Kick* wrings a kink round it.",
        wgsl: concat!(include_str!("generators/chrome.wgsl"), include_str!("generators/chrome_loop.wgsl")),
    },
    GeneratorDef {
        name: "Chrome ribbons",
        params: &[("Ribbons", 0.5), ("Width", 0.4), ("Flow", 0.5), ("Twist", 0.35), ("Prism", 0.5), ("Kick", 2.0 / 3.0), ("Colour", 0.0)],
        look: "Long thin ribbons of liquid chrome flowing across a black frame from side to side like satin in water, \
         each turning over along its length; a mirror of a dark studio, grey with bright white streaks of light \
         sliding along them, with thin red and blue fringes at their edges. Ribbons one to three; Width narrow (0) \
         to wide (1); Flow how far they wave up, down and towards the camera (0 nearly straight); Twist how often they \
         turn over along their length; Prism how far the colours split at their edges (0 none); Kick how far a roll \
         runs along each ribbon from left to right on each beat, lifting it (off, a half turn, one or one and a half \
         turns); Colour 0 silver, above it a neon colour running through the streaks, the value turning the hue. \
         Heavy on the GPU.",
        about: "Chrome ribbons flowing like satin; on each beat a roll runs along them. *Flow*, *Kick*.",
        wgsl: concat!(include_str!("generators/chrome.wgsl"), include_str!("generators/chrome_ribbons.wgsl")),
    },
    GeneratorDef {
        name: "Glass halo",
        params: &[("Size", 0.4), ("Thickness", 0.5), ("Saddle", 0.5), ("Prism", 0.6), ("Gloss", 0.5), ("Speed", 0.2), ("Colour", 0.0)],
        look: "A thick loop of clear glass floating tipped towards the camera in the middle of a black frame, slowly \
         turning: the bright bars of a dark studio are bent through it into curved white streaks, its inner edges \
         breaking into rainbow fringes, and its rim mirrors them. Size small (0) to filling the frame (1); Thickness a \
         slim (0) to a fat ring (1); Saddle a flat ring (0) to lifted in two lobes (1); Prism how far the colours part \
         as the light bends through it (0 clear white); Gloss how much its rim mirrors (0 little); Speed how fast it \
         turns; Colour 0 clear, above it a neon colour running through the light, the value turning the hue. Heavy on \
         the GPU.",
        about: "A ring of clear glass that bends the light into rainbows at its edges. *Prism*, *Saddle*.",
        wgsl: concat!(include_str!("generators/chrome.wgsl"), include_str!("generators/glass_halo.wgsl")),
    },
];

#[cfg(test)]
mod tests {
    use super::GENERATORS;
    use crate::effects::EFFECTS;

    /// Show files name generators and effects by name and their values by position, so every name
    /// in `tests/saved_names.txt` must stay, its values in the same order (new ones may follow). A
    /// rename or a value moved needs a step at `show.rs` `FORMAT`; only then bless the list again
    /// with `FRAKTVLIZER_BLESS=1`. New generators and effects join it at a bless.
    #[test]
    fn saved_names_and_value_orders_stay() {
        let current: Vec<String> = GENERATORS
            .iter()
            .map(|def| ("generator", def.name, def.params))
            .chain(EFFECTS.iter().map(|def| ("effect", def.name, def.params)))
            .map(|(kind, name, params)| format!("{kind}\t{name}\t{}", params.iter().map(|p| p.0).collect::<Vec<_>>().join("|")))
            .collect();
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/saved_names.txt");
        if std::env::var_os("FRAKTVLIZER_BLESS").is_some() {
            std::fs::write(path, current.join("\n") + "\n").unwrap();
        }
        let mut lost = Vec::new();
        for saved in include_str!("../tests/saved_names.txt").lines() {
            let (head, params) = saved.rsplit_once('\t').unwrap();
            let kept = current.iter().any(|now| {
                now.rsplit_once('\t').is_some_and(|(now_head, now_params)| {
                    now_head == head && (params.is_empty() || now_params == params || now_params.starts_with(&format!("{params}|")))
                })
            });
            if !kept {
                lost.push(saved);
            }
        }
        assert!(lost.is_empty(), "saved clips would lose these (renamed, removed or values moved):\n{}", lost.join("\n"));
    }

    /// Values past the twelfth land in `u.q[2]`, which a patch node rewrites (`named_params`) but a fused chain does
    /// not: a generator may have up to `MOST_VALUES`, an effect 12.
    #[test]
    fn only_generators_use_q2() {
        for def in GENERATORS {
            assert!(def.params.len() <= crate::MOST_VALUES, "{} has too many values", def.name);
        }
        for def in EFFECTS {
            assert!(def.params.len() <= 12 && !def.wgsl.contains("u.q[2]"), "{} reads past 12 values", def.name);
        }
    }

    // a rename would silently draw it at full size again; one that keeps frames keeps them at full size
    #[test]
    fn the_half_size_generators_exist_and_keep_no_frames() {
        for name in super::HALF_SIZE {
            let def = GENERATORS.iter().find(|def| def.name == *name).unwrap_or_else(|| panic!("{name} is no generator"));
            assert!(!def.memory() && !def.simulates(), "{name} keeps frames");
        }
    }

    // the idle rules name a generator or effect and a parameter by position: a rename or a new
    // parameter in front would silently dim the wrong slider, or none
    #[test]
    fn idle_follows_its_mode_picker() {
        let shapes = GENERATORS.iter().find(|def| def.name == "Shapes").unwrap();
        assert_eq!(shapes.params[4].0, "Turn");
        assert!(shapes.idle(4, &[0.0, 0.5, 0.5, 0.0, 0.5]));
        assert!(!shapes.idle(4, &[0.2, 0.5, 0.5, 0.0, 0.5]));
        let lag = EFFECTS.iter().find(|def| def.name == "Time displace").unwrap();
        assert_eq!(lag.params[2].0, "Size");
        assert!(lag.idle(2, &[0.8, 0.33, 0.3]));
        assert!(!lag.idle(2, &[0.8, 0.67, 0.3]));
        assert!(!lag.idle(2, &[0.0, 0.67, 0.3]), "an amount at 0 never dims a slider");
    }
}
