//! Built-in effects. Each is WGSL defining `fn fx(uv: vec2f) -> vec3f`; it
//! reads the picture it changes with `src(uv)`, its parameters (each 0..1)
//! from `u.p`, and may use `u.time`, `u.beat` and `u.aspect`. An effect that calls `prev(uv)` or
//! `past(uv, age)` reads earlier frames (see `Memory`); motion comes from `u.time` at a fixed rate
//! or from the beat, never from a speed slider (`t * speed` jumps while the slider moves: modulate
//! a position slider with a Saw LFO instead).
//! A show file refers to an effect by its name here, so renaming one orphans
//! it; parameters are stored by position, so reordering them scrambles shows.
// An effect's first four parameters are `u.p`, its fifth to twelfth `u.q[0]` and `u.q[1]`, as a generator's.
use crate::{Reading, Steps};

/// The effects `EffectDef::half_size` draws at half size. Looked at over Truchet at 1080p, full against
/// half (2026-11-17): the blurs show no change, Oil paint's hard edges step a little. Swirl, Displace and
/// Chromatic aberration were left out: as warps of a sharp picture their edges went soft. So was Dilate,
/// the costliest (7.7 ms at 4K): it grows the Lines deck's lines, and at 0 must leave them as they were.
const HALF_SIZE: &[&str] = &["Oil paint", "Spin blur", "Zoom blur"];

pub struct EffectDef {
    pub name: &'static str,
    /// Name and default value of each parameter.
    pub params: &'static [(&'static str, f32)],
    /// What it does to the picture and what each parameter does, for the Agent's brief: precise about values that
    /// switch it off or go black, since the Agent never sees it. One or two plain sentences.
    pub look: &'static str,
    /// What it does, for people (the Info View, menus): short, the parameters that matter as `*Name*`.
    pub about: &'static str,
    pub wgsl: &'static str,
}

/// What an effect keeps of earlier frames, read from its WGSL so no table can disagree with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Memory {
    None,
    /// `prev(uv)`: its own output of the last frame (feedback).
    Output,
    /// `past(uv, age)`: its input, `age` 0 now to 1 for `PAST_FRAMES` frames back.
    Input,
}

/// How many frames `past` reaches back, and the width they are kept at: 64 frames of 640 × 360
/// are 59 MB per effect, a second at 60 fps.
pub const PAST_FRAMES: u32 = 64;
pub const PAST_WIDTH: u32 = 640;

impl EffectDef {
    /// A key effect: it also defines `fn key(uv: vec2f) -> f32`, how much of each pixel stays
    /// (`KEY_FRAGMENT`), so the layers below show through. Not a patch node: a patch has no alpha.
    pub fn keys(&self) -> bool {
        self.wgsl.contains("fn key(")
    }

    /// It moves the whole picture, alpha too, and leaves the rest see-through (`fn place(uv: vec2f) -> vec3f`,
    /// `MOVE_FRAGMENT`). In a patch, which has no alpha, the rest is black.
    pub fn moves(&self) -> bool {
        self.wgsl.contains("fn place(")
    }

    /// It reads the depth camera (`depth_at` in its WGSL, `depth_read`): the depth picture is bound in group 2.
    pub fn reads_depth(&self) -> bool {
        self.wgsl.contains("depth_at(")
    }

    /// Where its People switch sits among its values, for one that reads the depth (`GeneratorDef::people_value`).
    pub fn people_value(&self) -> Option<usize> {
        self.params.iter().position(|(name, _)| *name == "People").filter(|_| self.reads_depth())
    }

    /// A glow: its light spills past what is lit, so it shows over see-through parts (`LIT_FRAGMENT`).
    pub fn lights(&self) -> bool {
        [crate::bloom::NAME, crate::star::NAME, crate::neon::NAME].contains(&self.name)
    }

    /// It works about a middle (`effect_centre()` in its WGSL): on a 3D object (a Post row) the object's own
    /// centre on screen, found on the GPU (`centre.rs`); in a clip, layer or patch the frame's middle.
    pub fn centres(&self) -> bool {
        self.wgsl.contains("effect_centre(")
    }

    /// It lays words or a logo over a ground of its own (`cut` in its WGSL, `CUT`).
    pub fn mattes(&self) -> bool {
        self.wgsl.contains("cut(")
    }

    /// Makes the picture brighter than white, for an HDR output (`BRIGHTEN_FRAGMENT`). Not a patch
    /// node: a patch's output is clipped at white like a generator's.
    pub fn brightens(&self) -> bool {
        self.wgsl.contains("hdr_encode(")
    }

    /// Its colours come from a palette that `Clip::colours` / `Effect::colours` can replace
    /// (`vivid`, `wheel` or `owns` in the engine's WGSL), so the inspector offers own colours.
    pub fn takes_colours(&self) -> bool {
        ["vivid(", "wheel(", "owns()"].iter().any(|helper| self.wgsl.contains(helper))
    }

    pub fn memory(&self) -> Memory {
        if self.wgsl.contains("past(") {
            Memory::Input
        } else if self.wgsl.contains("prev(") {
            Memory::Output
        } else {
            Memory::None
        }
    }

    /// Drawn at half the composition's size each way and scaled up while `Engine::heavy_at_half`, as a
    /// `GeneratorDef::half_size` generator is: for soft looks that cost the most (`bench_each`), where
    /// the scaling hardly shows. Never one that keeps frames (they are at the composition's size), keys,
    /// or draws lines and edges, which it would blur.
    pub fn half_size(&self) -> bool {
        HALF_SIZE.contains(&self.name)
    }

    /// Point-wise: each output pixel depends only on the input pixel at the same place (and its values,
    /// uv, time, beat), read with `src(uv)` alone. A run of these in a chain is drawn as one pass
    /// (`fused.rs`). Never one that samples elsewhere, keeps frames, keys or is a chain of its own.
    pub fn fuses(&self) -> bool {
        const POINT_WISE: &[&str] = &[
            "Invert",
            "Brightness / contrast",
            "Exposure",
            "HDR boost",
            "Hue",
            "Strobe",
            "Thermal",
            "Colourise",
            "Threshold",
            "Film grain",
            "Beat palette",
            "Grade",
        ];
        POINT_WISE.contains(&self.name)
    }

    /// Whether stepped parameter `index` glides to a new step, as `GeneratorDef::glides`.
    pub fn glides(&self, index: usize) -> bool {
        matches!((self.name, index), ("Tunnel wrap", 3) | ("Colourise", 0) | ("Thermal", 0))
    }

    /// Whether parameter `index` changes nothing at these values, because another one switched off
    /// what it shapes (the inspector dims it and takes no drags). Mirrors the WGSL lines quoted
    /// beside each: change one, change both.
    /// Only a mode picker's step counts, never an amount at 0: an effect is set up at 0 and faded in (user, 2026-11-15).
    pub fn idle(&self, index: usize, values: &[f32]) -> bool {
        let p = |i: usize| values.get(i).copied().unwrap_or(1.0);
        match (self.name, index) {
            // Size only scales q, which only the blobs and rings read: k = u32(u.p.y * 3.99)
            ("Time displace", 2) => (p(1) * 3.99).floor() < 2.0,
            // Fan spreads only the ring: if (mode == 0u), mode = u32(u.p.x * 2.99)
            ("Clone", 5) | ("Time clone", 6) => (p(0) * 2.99).floor() >= 1.0,
            // Angle sets only the straight split: if (u.p.z >= 0.5) twists round the middle
            ("RGB split", 1) => p(2) >= 0.5,
            // Sync on sets the delay in beats: select(u.p.x, synced, k >= 1.0 && ...), k = floor(u.p.z * 3.99)
            ("RGB delay", 0) => (p(2) * 3.99).floor() >= 1.0,
            // Burst (kind == 2.0) has one colour on black and no round of its own
            ("Backdrop", 1 | 4 | 5) => (p(0) * 3.99).floor() == 2.0,
            _ => false,
        }
    }

    /// Why parameter `index` changes nothing just now, for a value another one has to wake or stands in for: the
    /// inspector dims it and says so, but it still drags (an effect is set up at 0, see `idle`). `own` is whether the
    /// effect has colours of its own. Mirrors the WGSL; `a_slider_said_to_do_nothing_does_nothing` draws every case.
    /// shortcut: only the four text and logo effects, where the user met it (2026-12-29); add others as they are met.
    pub fn asleep(&self, index: usize, values: &[f32], own: bool) -> Option<&'static str> {
        let p = |i: usize| values.get(i).copied().unwrap_or(1.0);
        let off = |i: usize| p(i) <= 0.0;
        // 1 + floor(p * 23) slices; 2 to 4 glide, more tear
        let slices = 1.0 + (p(3) * 23.0).floor();
        let glides = (2.0..5.0).contains(&slices) && !off(4);
        Some(match (self.name, index) {
            ("Backdrop", 1 | 4) if off(2) => "Does nothing until *Amount* is up.",
            ("Backdrop", 3) if off(2) && (p(0) * 3.99).floor() == 2.0 => "Does nothing until *Amount* is up.",
            ("Backdrop", 3 | 4) if own => "The colours below are used instead.",
            // floor(how * 3.99) == 2.0 draws the light ground itself
            ("Backdrop", 5) if (p(7) * 3.99).floor() == 2.0 => "*Matte* On light sets a light ground.",
            ("Surface", 0 | 1 | 7) if off(2) && off(5) => "Does nothing until *Tint* or *Chrome* is up.",
            ("Surface", 0 | 1) if own => "The colours below are used instead.",
            ("Surface", 2) if p(5) >= 1.0 => "Does nothing while *Chrome* is full.",
            ("Surface", 4) if off(3) => "Does nothing until *Sheen* is up.",
            ("Copies", 2) if off(1) => "Does nothing until *Spread* is up.",
            ("Copies", 6) if p(7) >= 1.0 => "Does nothing while *Rainbow* is full.",
            ("Motion", 1) if off(0) => "Does nothing until *Wave* is up.",
            ("Motion", 2) if off(0) && !glides => "Does nothing until *Wave* is up or 2 to 4 *Slices* move.",
            ("Motion", 3) if off(4) && off(5) => "Does nothing until *Shift* or *Split* is up.",
            ("Motion", 4) if slices < 2.0 => "Does nothing until there are 2 *Slices*.",
            ("Motion", 8) if off(7) => "Does nothing until *Ground* is up.",
            _ => return None,
        })
    }

    /// How parameter `index` reads. Each stepped one mirrors the line of the WGSL that makes it
    /// whole (quoted above it): change one, change both. An on/off switch is `u.p.x >= 0.5`.
    pub fn reading(&self, index: usize) -> Reading {
        const OFF_ON: &[&str] = &["Off", "On"];
        let steps = match (self.name, index) {
            // p * 2 times the light, and p * 2 the contrast
            ("Brightness / contrast", 0 | 1) => return Reading::Range { min: 0.0, max: 2.0 },
            // 1 + p * 15 times the light
            ("HDR boost", 0) => return Reading::Range { min: 1.0, max: 16.0 },
            // shares of DEPTH_RANGE_M; Softness reaches a tenth of it each side
            ("Depth mask", 0 | 1) => return Reading::Range { min: 0.0, max: crate::DEPTH_RANGE_M },
            ("Depth mask", 2) => return Reading::Range { min: 0.0, max: crate::DEPTH_RANGE_M / 10.0 },
            ("Depth lines", 0 | 1) => return Reading::Range { min: 0.0, max: crate::DEPTH_RANGE_M },
            // seg = pi / (1 + floor(p * 11)): that many mirrored pairs, 2 to 24 wedges as the look says
            ("Kaleido", 0) => Steps::floor(11.0, 2.0, 2.0),
            // u32(p * 4.99)
            ("Slit-scan", 1) => Steps::names(&["Left to right", "Right to left", "Top down", "Bottom up", "From the centre"]).floored(4.99),
            // u32(p * 3.99)
            // n = 1 + floor(p * 31.99), smooth below 2
            ("Slit-scan", 2) => Steps { names: &["Smooth"], ..Steps::floor(31.99, 1.0, 1.0) },
            // n = 1 + floor(p * 15.99), smooth below 2
            ("Thermal", 2) => Steps { names: &["Smooth"], ..Steps::floor(15.99, 1.0, 1.0) },
            ("Time displace", 1) => Steps::names(&["Bright parts lag", "Dark parts lag", "Soft blobs", "Rings"]).floored(3.99),
            // 2 + floor(p * 2 + 0.5) lines through a spot
            ("Star flare", 3) => Steps::names(&["4 points", "6 points", "8 points"]),
            // u32(p * 5.99)
            ("Mirror", 0) => {
                Steps::names(&["Left onto right", "Right onto left", "Top onto bottom", "Bottom onto top", "Four ways", "Diagonal"])
                    .floored(5.99)
            }
            // in_bars(exp2(floor(p * 6.99) - 2)) beats
            ("Hold", 0) => Steps::names(&["Quarter beat", "Half beat", "1 beat", "2 beats", "1 bar", "2 bars", "4 bars"]).floored(6.99),
            // pow(2, floor(p * 4.99) - 1) flashes a beat
            ("Strobe", 0) => Steps::names(&["1 every 2 beats", "1 a beat", "2 a beat", "4 a beat", "8 a beat"]).floored(4.99),
            // 1 + floor(p * 7 + 0.5) pairs
            ("Tunnel wrap", 2) | ("Polar", 1) => Steps::round(7.0, 1.0, 1.0),
            // 2 + floor(p * 9 + 0.5) at rest (it glides), and 2 is round
            ("Tunnel wrap", 3) => Steps::names(&["Round", "3", "4", "5", "6", "7", "8", "9", "10", "11"]),
            // floor(p * 4.99): its own pace, or a picture length every 8 / 4 / 2 / 1 beats
            // u32(p * 2.99), and 2 + floor(p * 10) copies
            ("Clone" | "Time clone", 0) => Steps::names(&["Circle", "Line", "Grid"]).floored(2.99),
            ("Clone" | "Time clone", 1) => Steps::floor(10.0, 2.0, 1.0),
            // 1 + floor(p * 15) tiles across
            ("Cube tiles", 0) => Steps::floor(15.0, 1.0, 1.0),
            // seg = pi / (1 + floor(p * 11)), as Kaleido
            ("Bendoscope", 0) => Steps::floor(11.0, 2.0, 2.0),
            // select(own, inverted, p >= 0.5)
            ("Displace", 3) | ("Dilate", 1) => Steps::names(OFF_ON),
            // 2 + floor(p * 30) bands; floor(p * 3.99): every 4 / exp2(k) beats; select(across, upright, p >= 0.5)
            ("Shifty", 1) => Steps::floor(30.0, 2.0, 1.0),
            ("Shifty", 2) => Steps::names(&["Every 4 beats", "Every 2 beats", "Every beat", "Every half beat"]).floored(3.99),
            ("Shifty", 3) => Steps::names(&["Sideways", "Up and down"]),
            // select(red first, blue first, p >= 0.5)
            ("RGB delay", 1) => Steps::names(&["Red first", "Blue first"]),
            // floor(p * 3.99): off, then exp2(k - 3) beats
            ("RGB delay", 2) => Steps::names(&["Off", "Quarter beat", "Half beat", "1 beat"]).floored(3.99),
            // select(straight, twist, p >= 0.5)
            ("RGB split", 2) => Steps::names(&["Straight", "Twist"]),
            ("Tunnel wrap", 9) => Steps::names(&["Own pace", "Every 2 bars", "Every bar", "Every 2 beats", "Every beat"]).floored(4.99),
            // select(ring, wave, p >= 0.5)
            ("Ripple", 2) => Steps::names(&["Rings", "Straight"]),
            // select(ringed, unrolled, p >= 0.5)
            ("Polar", 0) | ("Trails", 1) | ("Threshold", 2) | ("Brightness key", 2) | ("Depth mask", 3..=5) | ("Depth lines", 6..=8) => {
                Steps::names(OFF_ON)
            }
            // select(circles, frames, p >= 0.5)
            ("Droste", 2) => Steps::names(&["Circles", "Frames"]),
            // floor(p * 3.99) arms
            ("Droste", 1) => Steps::floor(3.99, 0.0, 1.0),
            // floor(p * 4.99)
            ("Droste", 3) => Steps::names(&["Still", "Every 4 bars", "Every 2 bars", "Every bar", "Every 2 beats"]).floored(4.99),
            // 2 + floor(p * 18)
            ("Ring spin", 0) => Steps::floor(18.0, 2.0, 1.0),
            // 2 + floor(p * 14) rows
            ("Tile spin", 0) => Steps::floor(14.0, 2.0, 1.0),
            // 3 + floor(p * 12) rows
            ("Slices", 0) => Steps::floor(12.0, 3.0, 1.0),
            // floor(p * 4.99)
            ("Tile spin", 3) | ("Shatter", 3) => {
                Steps::names(&["Never", "Every bar", "Every 2 beats", "Every beat", "Every half beat"]).floored(4.99)
            }
            // exp2(floor(p * 4.99) - 2) changes a beat
            ("Slice glitch", 3) | ("Mosh blocks", 2) | ("RGB split", 4) => {
                Steps::names(&["Every bar", "Every 2 beats", "Every beat", "Every half beat", "Every quarter beat"]).floored(4.99)
            }
            // 1 + floor(p * 23) columns, 1 + floor(p * 31) rows; in_bars(exp2(2 - floor(p * 4.99))) beats
            ("Inverted tiles", 0) => Steps::floor(23.0, 1.0, 1.0),
            ("Inverted tiles", 1) => Steps::floor(31.0, 1.0, 1.0),
            ("Inverted tiles", 4) => {
                Steps::names(&["Every 4 beats", "Every 2 beats", "Every beat", "Every half beat", "Every quarter beat"]).floored(4.99)
            }
            // 8 + floor(p * 112) cells, 2 + floor(p * 10) levels; floor(p * 4.99): still, then exp2(k - 2) copies a beat
            ("Pixel matrix", 0) => Steps::floor(112.0, 8.0, 1.0),
            ("Pixel matrix", 1) => Steps::floor(10.0, 2.0, 1.0),
            ("Pixel matrix", 3) => {
                Steps::names(&["Still", "Every 2 beats", "Every beat", "Every half beat", "Every quarter beat"]).floored(4.99)
            }
            // 24 + floor(p * 96) pins across
            ("Pin screen", 0) => Steps::floor(96.0, 24.0, 1.0),
            // 4 + floor(p * 36) bars across
            ("Twisted screens", 0) => Steps::floor(36.0, 4.0, 1.0),
            // 3 + floor(p * 21) drums or steps
            ("Rollers", 0) | ("Terraces", 0) => Steps::floor(21.0, 3.0, 1.0),
            // 3 + floor(p * 29) folds
            ("Pleats", 0) => Steps::floor(29.0, 3.0, 1.0),
            // floor(p * 3 + 0.5): in_bars(8 / exp2(k)) beats
            ("Twisted screens", 3) | ("Rollers", 3) => Steps::names(&["Never", "Every bar", "Every 2 beats", "Every beat"]),
            // floor(p * 4.99): in_bars(16 / exp2(k)) beats
            ("Rollers", 2) => Steps::names(&["Still", "Every 2 bars", "Every bar", "Every 2 beats", "Every beat"]).floored(4.99),
            ("Hall", 1) | ("Lattice", 2) => {
                Steps::names(&["Own pace", "Every 2 bars", "Every bar", "Every 2 beats", "Every beat"]).floored(4.99)
            }
            // 1 + floor(p * 3.99) pairs of the picture to a cell
            ("Lattice", 3) => Steps::floor(3.99, 1.0, 1.0),
            // 2 + floor(p * 30)
            ("Venetian", 0) => Steps::floor(30.0, 2.0, 1.0),
            // p >= 0.5
            ("Venetian", 3) => Steps::names(&["Horizontal", "Vertical"]),
            // 1 + u32(p * 6.99), 1 + u32(p * 7.99)
            ("Fold", 0) => Steps::floor(6.99, 1.0, 1.0),
            ("Nest", 0) => Steps::floor(7.99, 1.0, 1.0),
            // exp2(floor(p * 3.99) - 1) beats
            ("Bump", 2) | ("Shake", 2) => Steps::names(&["Every half beat", "Every beat", "Every 2 beats", "Every bar"]).floored(3.99),
            // floor(p * 3.99)
            ("Datamosh", 2) | ("Mosh bleed", 3) => Steps::names(&["Never", "Every 4 bars", "Every bar", "Every beat"]).floored(3.99),
            // u32(p * 3.99)
            ("Mosh melt", 3) | ("Pixel sort", 2) => Steps::names(&["Down", "Up", "Left", "Right"]).floored(3.99),
            // exp2(3 + u32(p * 2.99)) pixels
            ("Compression", 1) => Steps::names(&["Small", "Medium", "Large"]).floored(2.99),
            // u32(p * 3.99) at rest (it glides)
            ("Thermal", 0) => Steps::names(&["Thermal", "Night vision", "Duotone", "Rainbow"]).floored(3.99),
            // u32(p * 5.99) at rest (it glides)
            ("Colourise", 0) => Steps::names(&["Neon", "Fire", "Ice", "Acid", "Sunset", "Violet"]).floored(5.99),
            // exp2(floor(p * 4.99)) beats, 4 and up as bars
            ("Beat palette", 0) => {
                Steps::names(&["Every beat", "Every 2 beats", "Every bar", "Every 2 bars", "Every 4 bars"]).floored(4.99)
            }
            // p >= 0.5
            ("Beat palette", 1) => Steps::names(&["Jump", "Glide"]),
            // 20 + floor(p * 120), 16 + floor(p * 80) lines, 10 + floor(p * 60) rings
            ("Scanlines", 0) => Steps::floor(120.0, 20.0, 1.0),
            ("Ridgelines", 0) => Steps::floor(80.0, 16.0, 1.0),
            ("Ring scan", 0) => Steps::floor(60.0, 10.0, 1.0),
            // 0.05 * 6000^p, 0.05 * 3000^p; floor(2 * 127.5^(p / 0.99)) and none from 0.99
            ("FM", 0) => return Reading::Log { min: 0.05, max: 300.0, off: None },
            ("FM", 1) => return Reading::Log { min: 0.05, max: 150.0, off: None },
            ("FM", 2) => return Reading::Log { min: 2.0, max: 255.0, off: Some("Off") },
            // floor(how * 3.99), in `matte`
            ("Backdrop", 7) | ("Surface", 8) | ("Copies" | "Motion", 9) => {
                Steps::names(&["Words", "Logo", "On light", "Lifted"]).floored(3.99)
            }
            // floor(p * 3.99)
            ("Backdrop", 0) => Steps::names(&["Glow", "Lines", "Burst", "Dots"]).floored(3.99),
            // in_bars(32 / exp2(floor(p * 3.99))) beats
            ("Backdrop", 1) | ("Surface", 4) => Steps::names(&["Every 8 bars", "Every 4 bars", "Every 2 bars", "Every bar"]).floored(3.99),
            // 1 + floor(p * 13); a * 2 pi; p >= 0.5, both
            ("Copies", 0) => Steps::floor(13.0, 1.0, 1.0),
            ("Copies", 2) => return Reading::Range { min: 0.0, max: 360.0 },
            ("Copies", 3 | 5) => Steps::names(OFF_ON),
            // in_bars(16 / exp2(floor(p * 3.99))) beats
            ("Motion", 2) => Steps::names(&["Every 4 bars", "Every 2 bars", "Every bar", "Every 2 beats"]).floored(3.99),
            // 1 + floor(p * 23)
            ("Motion", 3) => Steps::floor(23.0, 1.0, 1.0),
            // p >= 0.5
            ("FM", 3) => Steps::names(&["Grey", "RGB"]),
            // floor(p * 145): off, else 15 + that many rows
            ("FM", 4) => Steps { names: &["Off"], ..Steps::floor(145.0, 15.0, 1.0) },
            // floor(p * 2 + 0.5)
            ("FM", 5) => Steps::names(&["Across", "Down", "Round"]),
            // p >= 0.5, both
            ("FM", 6) => Steps::names(&["Off", "Low-pass"]),
            ("FM", 7) => Steps::names(OFF_ON),
            // 3 + floor(p * 13) segments
            ("Kaleido tunnel", 0) => Steps::floor(13.0, 3.0, 1.0),
            // 2 + floor(p * 6.99) shades
            ("Dither", 1) => Steps::floor(6.99, 2.0, 1.0),
            // in_bars(exp2(floor(p * 5 + 0.5) - 2)) beats
            // in_bars(exp2(3 - floor(p * 5 + 0.5))) beats a round (`trace::beats`)
            ("Scope trace", 1) => Steps::names(&["2 bars", "A bar", "2 beats", "A beat", "Half beat", "Quarter beat"]),
            ("Track Sparks" | "Track Field", 3) => {
                Steps::names(&["Every quarter beat", "Every half beat", "Every beat", "Every 2 beats", "Every bar", "Every 2 bars"])
            }
            // 6 + floor(p * 58) ribs; p * 90 degrees
            ("Reeded glass", 0) => Steps::floor(58.0, 6.0, 1.0),
            ("Reeded glass", 2) => return Reading::Range { min: 0.0, max: 90.0 },
            // (p - 0.5) * 180 degrees
            ("Tilt-shift", 4) => return Reading::Range { min: -90.0, max: 90.0 },
            // u32(p * 3.99); floor(p * 3.99): never, then in_bars(exp2(k - 1)) beats
            ("Iris", 0) => Steps::names(&["Circle", "Diamond", "Slot", "Hexagon"]).floored(3.99),
            ("Iris", 4) => Steps::names(&["Never", "Every beat", "Every 2 beats", "Every bar"]).floored(3.99),
            // p * 2 times the colour; p * 2 - 1, 0 as it was (user, 2026-11-24: minus colder, plus warmer)
            ("Grade", 0) => return Reading::Range { min: 0.0, max: 2.0 },
            ("Grade", 1) => return Reading::Range { min: -1.0, max: 1.0 },
            // p * 2 - 1 frames; p * 4 times; (p - 0.5) * 360 degrees; p * 2 times
            ("Transform 2D", 0 | 1) => return Reading::Range { min: -1.0, max: 1.0 },
            ("Transform 2D", 2) => return Reading::Range { min: 0.0, max: 4.0 },
            ("Transform 2D", 3) => return Reading::Range { min: -180.0, max: 180.0 },
            ("Transform 2D", 4 | 5) => return Reading::Range { min: 0.0, max: 2.0 },
            _ => return Reading::Plain,
        };
        Reading::Steps(steps)
    }
}

pub const EFFECTS: &[EffectDef] = &[
    EffectDef {
        name: "Invert",
        params: &[("Amount", 1.0)],
        look: "Turns the picture into its negative, steady. Amount fades from the original (0, off) to the full negative (1); \
                0.5 is flat grey.",
        about: "Turns the picture into its negative. *Amount* 0.5 is flat grey.",
        wgsl: include_str!("effects/invert.wgsl"),
    },
    EffectDef {
        name: "Brightness / contrast",
        params: &[("Brightness", 0.5), ("Contrast", 0.5)],
        look: "Brightens or darkens and spreads or flattens the picture, steady; both at 0.5 leave it as it is. Brightness \
                multiplies the light, so black stays black: 0 is black, 1 twice as bright (bright parts clip at white); \
                Contrast 0 is flat grey, 1 twice the contrast (darks to black, lights to white).",
        about: "Brightens or darkens the picture, black kept black, and spreads or flattens its tones. Both at the middle \
                leave it as it is.",
        wgsl: include_str!("effects/brightness_contrast.wgsl"),
    },
    EffectDef {
        name: "Exposure",
        params: &[("Amount", 0.5)],
        look: "Brightens the whole picture without clipping, steady: black stays black, white stays white, everything \
                between is lifted towards white and keeps its hue; mid tones gain the most, near-black stays near black. Amount 0 leaves the \
                picture as it is, 1 is strongest. The way to make a show brighter on SDR screens and projectors.",
        about: "Lifts mid tones towards white without clipping, keeping the colours; near-black stays dark. *Amount* 0 \
                changes nothing.",
        wgsl: include_str!("effects/exposure.wgsl"),
    },
    EffectDef {
        name: "Bloom",
        params: &[("Amount", 0.5), ("Threshold", 0.6), ("Size", 0.4)],
        look: "Makes the bright parts of the picture glow, a soft halo spilling onto what is around them, steady; dark \
                parts and black stay as they are. Amount the strength of the glow (0 off); Threshold how bright a part must \
                be to glow (0 everything that is lit, 1 only light brighter than white, HDR); Size the halo's reach, small (0) to wide (1).",
        about: "Makes the bright parts glow with a soft halo. *Threshold* picks which parts, *Size* how far the glow \
                spreads.",
        wgsl: include_str!("effects/bloom.wgsl"),
    },
    // Star flare (2026-11-17, user): Net's star flares for any picture. An effect sees only pixels, not
    // crossings, so it flares spots (points, small blobs) and leaves lines and broad bright areas out;
    // line art keeps the stars its generator draws. The main render draws it as `star.rs`'s chain.
    // shortcut: as a patch node each tap reads its input up to 9 times (the spot test), up to ~1100 reads
    // a pixel at 8 points; cap the taps in patches if one is ever slow.
    EffectDef {
        name: "Star flare",
        // Angle 0.5 by default: an X. On a grid a + lies along the white lines and does not show (2026-11-17).
        params: &[("Amount", 0.6), ("Threshold", 0.7), ("Length", 0.3), ("Points", 0.0), ("Angle", 0.5), ("Kick", 0.0)],
        look: "Bright points and the crossings of bright lines grow star-shaped flares: thin arms of their own light \
                reaching out in straight lines, brightest at the spot and fading to the tips, like a camera's star filter; \
                plain lines, broad bright areas, dark parts and black stay as they are. Amount the strength (0 off); \
                Threshold how bright a spot must be (1 only light brighter than white, HDR); Length how far the arms reach; \
                Points 4, 6 or 8 arms; Angle turns the star (0 a +, 0.5 an X at 4 points); Kick stretches the arms on the \
                beat (0 steady).",
        about: "Star flares on bright points and where lines cross, like a camera's star filter. *Length*, *Points*, *Angle*.",
        wgsl: include_str!("effects/star_flare.wgsl"),
    },
    EffectDef {
        name: "HDR boost",
        params: &[("Boost", 0.2), ("Threshold", 0.6)],
        look: "On an HDR output (File > Settings > HDR output, on an HDR or EDR display) makes the bright parts of the \
                picture brighter than white, up to 16 times the light; blacks stay black. On SDR screens, previews and \
                projectors it shows as plain white, no change. Boost 0 is off, 1 is 16 times; Threshold is how bright a \
                part must be to be boosted (0 everything that is not black). Put it after geometry effects.",
        about: "On an HDR display, pushes the bright parts past white, up to 16 times the light. *Threshold* picks which \
                parts. Elsewhere it shows as white.",
        wgsl: include_str!("effects/hdr_boost.wgsl"),
    },
    EffectDef {
        name: "Hue",
        params: &[("Shift", 0.5)],
        look: "Turns every colour round the colour wheel, greys kept, steady. Shift is the turn: 0 and 1 leave the picture \
                alone, 0.33 makes red green, 0.5 gives roughly the opposite colours.",
        about: "Turns every colour round the colour wheel; greys stay grey. *Shift* 0.5 gives the opposite colours.",
        wgsl: include_str!("effects/hue.wgsl"),
    },
    EffectDef {
        name: "Kaleido",
        params: &[("Segments", 0.3), ("Rotate", 0.0)],
        look: "Mirrors a wedge of the picture round the centre into a kaleidoscope, steady; as Post-Processing on a 3D source, \
                round the object's own centre on screen wherever it moves. Segments sets 2 (0) to 24 (1) \
                mirrored wedges; Rotate turns which part of the picture the wedge shows, a whole turn over 0..1.",
        about: "Mirrors a wedge of the picture round the centre into a kaleidoscope of 2 to 24 *Segments*.",
        wgsl: include_str!("effects/kaleido.wgsl"),
    },
    EffectDef {
        name: "Mirror",
        // Axis 0 is the left half on the right, as Mirror was before it had the parameter
        params: &[("Axis", 0.0)],
        look: "Mirrors one half of the picture onto the other, steady; there is no off value. As Post-Processing on a 3D \
                source the halves meet at the object's own centre on screen, so it never mirrors away wherever it moves. \
                Axis picks: 0 left onto right, \
                0.2 right onto left, 0.4 top onto bottom, 0.6 bottom onto top, 0.8 four ways, 1 diagonal.",
        about: "Mirrors one half of the picture onto the other: left, right, top, bottom, four ways or diagonally (*Axis*).",
        wgsl: include_str!("effects/mirror.wgsl"),
    },
    EffectDef {
        name: "Pixelate",
        params: &[("Size", 0.5)],
        look: "Turns the picture into square blocks, steady. Size 0 is about 200 rows (barely visible), 0.5 about 100, 1 only \
                4 rows (harsh, the picture is lost).",
        about: "Turns the picture into square blocks. A high *Size* loses the picture.",
        wgsl: include_str!("effects/pixelate.wgsl"),
    },
    EffectDef {
        name: "RGB split",
        params: &[("Amount", 0.3), ("Angle", 0.0), ("Mode", 0.0), ("Glitch", 0.0), ("Rate", 0.5)],
        look: "Shifts red one way and blue the other for a glitchy colour fringe, steady unless Glitch is up. Amount is the \
                split width, up to 5% of the picture (0 is off, above 0.6 is harsh); Angle which way, a whole turn over 0..1 \
                (0 sideways with red to the left, 0.25 up and down; a Saw LFO spins it without a jump); Mode Straight (0) \
                splits along Angle, Twist (1) turns red and blue opposite ways round the middle, so the centre stays clean \
                and the fringe grows to the edges (Angle unused); Glitch makes red, green and blue each jump to a random \
                offset on the beat, hard cuts, up to 5% each way (0 off); Rate how often they jump: every bar (0), \
                2 beats, beat (0.5), half beat, quarter beat (1).",
        about: "Pulls red and blue apart for a glitchy colour fringe. *Glitch* makes the colours jump on the beat.",
        wgsl: include_str!("effects/rgb_split.wgsl"),
    },
    EffectDef {
        name: "Tile",
        params: &[("Count", 0.3)],
        look: "Repeats the picture in a grid round the centre, steady. Count is 1 copy (0, off) to 8 across (1); counts \
                between whole numbers cut the outer copies.",
        about: "Repeats the picture in a grid, up to 8 across.",
        wgsl: include_str!("effects/tile.wgsl"),
    },
    // Clone (2026-11-15, user: the cloners a Resolume set built most of its looks from): copies of
    // the picture round a circle, along a line or in a grid, the lighter of overlapping copies kept.
    EffectDef {
        name: "Clone",
        params: &[("Mode", 0.0), ("Count", 0.2), ("Spread", 0.7), ("Scale", 0.15), ("Turn", 0.0), ("Fan", 1.0), ("Taper", 0.0)],
        look: "Shrinks the picture and repeats it as copies on black, steady; where copies overlap the lighter shows. Mode: \
                Circle (0) puts the copies round a ring, each turned to face out like spokes; Line (0.5) in a row across; \
                Grid (1) in rows and columns. Count is 2 (0) to 12 (1) copies, across and down in a grid. Spread is how far \
                the outer copies sit from the centre (0 all on top of each other, 1 at the frame's edges); Scale each copy's \
                height (0 a tenth of the frame, 1 the whole frame); Turn turns the whole arrangement, a whole turn over 0..1 \
                (a Saw LFO spins it without a jump); Fan how much of the ring the copies fill (1 all round, 0.5 half, \
                0 all on one spot; Circle only); Taper shrinks each copy after the first (0 all alike, 1 the last a tenth \
                of the first).",
        about: "Repeats a smaller picture round a ring, along a line or in a grid. *Spread* moves the copies apart.",
        wgsl: include_str!("effects/clone.wgsl"),
    },
    // Cube tiles, Bendoscope and Displace (2026-11-15, user: the B&W and Lines decks of a Resolume set, made
    // from their settings): the picture on turning cubes, a kaleidoscope that bends it round, and a
    // push by its own brightness.
    EffectDef {
        name: "Cube tiles",
        params: &[("Count", 0.25), ("Size", 0.8), ("Turn X", 0.1), ("Turn Y", 0.15), ("Turn Z", 0.0), ("Stagger", 0.0)],
        look: "Cuts the picture into square tiles and puts each on a cube that turns in 3D, on black, steady: \
                every face of a cube shows its tile, the faces turned away from the viewer darker. Count is 1 (0) to 16 (1) \
                tiles across; Size each cube's side, 0 a third of its tile to 1 the whole tile (black gaps between the cubes \
                below 1); Turn X, Turn Y and Turn Z turn every cube round that axis, a whole turn over 0..1 (0 all three \
                shows the picture flat; a Saw LFO tumbles them without a jump); Stagger turns each cube further than the one \
                before it, across and down, so a wave runs through the grid (0 all alike).",
        about: "Puts the picture on a grid of turning cubes. *Turn X*, *Turn Y* and *Turn Z* tumble them, *Stagger* sends \
                a wave through the grid.",
        wgsl: include_str!("effects/cube_tiles.wgsl"),
    },
    EffectDef {
        name: "Bendoscope",
        params: &[("Divisions", 0.1), ("Bend", 0.5), ("Zoom", 0.5), ("Turn", 0.0)],
        look: "A kaleidoscope that wraps the picture round the centre instead of copying a slice of it, steady: in each \
                mirrored wedge the picture's width runs across the wedge and its height runs outwards, mirrored back and \
                forth, so straight stripes come out as spokes, rings, arcs and petals. Divisions is 2 (0) to 24 (1) wedges; \
                Bend curves the wedges into a spiral, more further out (0 straight); Zoom how many times the picture's \
                height repeats outwards (0 about once, 1 six times); Turn turns it round the centre, a whole turn over \
                0..1.",
        about: "A kaleidoscope that wraps the picture round the centre, so stripes turn into rings and petals. *Bend* \
                curves the wedges into a spiral.",
        wgsl: include_str!("effects/bendoscope.wgsl"),
    },
    EffectDef {
        name: "Displace",
        params: &[("Amount", 0.3), ("Angle", 0.25), ("Smooth", 0.3), ("Invert", 0.0)],
        look: "Pushes the picture by its own brightness, steady: bright parts slide one way and drag a smear behind \
                them, dark parts stay where they are, so lines push themselves out of shape. Amount 0 leaves the picture \
                untouched, 1 pushes white a quarter of the frame; Angle the direction, a whole turn over 0..1 (0 right, 0.25 \
                down, 0.5 left, 0.75 up); Smooth 0 pushes each pixel by its own brightness (sharp, torn), 1 by the \
                brightness around it (soft, bent); Invert on pushes the dark parts instead.",
        about: "Pushes the picture by its own brightness, so bright lines bend and smear themselves. *Invert* pushes the \
                dark parts.",
        wgsl: include_str!("effects/displace.wgsl"),
    },
    // Dilate, Shifty, RGB delay and Time clone (2026-11-15, user: the rest of the B&W and Lines decks of a
    // Resolume set): lines that swell, bands that slide, colours from different moments, and Clone whose
    // copies run behind each other (an effect of its own, since `past` keeps it out of patches).
    EffectDef {
        name: "Dilate",
        params: &[("Amount", 0.3), ("Erode", 0.0)],
        look: "Thickens bright lines and shapes by spreading each bright pixel round itself, steady, so thin white line \
                art swells into bold strokes and dark gaps close up. Amount 0 leaves the picture untouched, 1 grows lines \
                by 2% of the frame's height each side (a Sine LFO swells and thins them); Erode on does the opposite: \
                bright lines thin and vanish, dark parts grow.",
        about: "Thickens bright lines into bold strokes. *Amount* sets how much, *Erode* thins them instead.",
        wgsl: include_str!("effects/dilate.wgsl"),
    },
    EffectDef {
        name: "Shifty",
        params: &[("Amount", 0.3), ("Bands", 0.3), ("Rate", 0.5), ("Direction", 0.0)],
        look: "Cuts the picture into bands and slides some of them along, gliding smoothly to a new place on the beat, \
                a soft glitch; the picture wraps round where it leaves the frame. Amount how far bands slide (0 off, 1 up \
                to half the frame); Bands 2 (0) to 32 (1) bands; Rate a new place every 4 beats (0), 2 beats, beat or half \
                beat (1); Direction 0 bands across sliding sideways, 1 upright bands sliding up and down.",
        about: "Slides bands of the picture to new places on the beat, smoothly. *Bands* sets how many, *Rate* how \
                often.",
        wgsl: include_str!("effects/shifty.wgsl"),
    },
    EffectDef {
        name: "RGB delay",
        params: &[("Delay", 0.15), ("Order", 0.0), ("Sync", 0.0), ("Drift", 0.0), ("Echoes", 0.0), ("Mix", 1.0)],
        look: "Takes red, green and blue from different moments, so anything that moves splits into red, green and \
                blue fringes trailing each other; a still picture stays as it was (a little softer) unless Drift is up. \
                Delay how far apart the moments are (0 off, 1 about a second from the first colour to the last); Order 0 \
                red now and blue last, 1 blue now and red last; Sync Off (0) uses Delay, else the last colour is a quarter \
                beat, half beat or 1 beat (1) back, so the fringes land on the beat (at most about a second); Drift grows \
                each later colour out from the middle, up to 10% for the last, so even a still picture gets colour fringes \
                towards the edges (0 off); Echoes from three moments (0) to a rainbow trail of eight (1) behind anything \
                moving; Mix blends from the plain picture (0) to the whole effect (1).",
        about: "Takes red, green and blue from different moments, so moving things split into colour fringes. *Sync* \
                sets the gap in beats.",
        wgsl: include_str!("effects/rgb_delay.wgsl"),
    },
    EffectDef {
        name: "Time clone",
        params: &[
            ("Mode", 0.0),
            ("Count", 0.2),
            ("Spread", 0.7),
            ("Scale", 0.15),
            ("Delay", 0.3),
            ("Turn", 0.0),
            ("Fan", 1.0),
            ("Taper", 0.0),
        ],
        look: "Clone whose copies each show an earlier moment: the first copy is now, each next one further back, so \
                motion runs from copy to copy round the ring like a chase; a still picture shows alike copies. Shrinks \
                the picture and repeats it as copies on black; where copies overlap the lighter shows. Mode: Circle (0) \
                round a ring, each turned to face out; Line (0.5) in a row across; Grid (1) in rows and columns. Count 2 \
                (0) to 12 (1) copies; Spread how far apart (0 on top of each other, 1 at the frame's edges); Scale each \
                copy's height (0 a tenth of the frame, 1 the whole frame); Delay how far back the last copy is (0 all \
                now, 1 about a second); Turn turns the arrangement, a whole turn over 0..1; Fan how much of the ring the \
                copies fill (Circle only); Taper shrinks each copy after the first.",
        about: "Clone whose copies each show an earlier moment, so motion chases from copy to copy. *Delay* sets how \
                far back the last one is.",
        wgsl: include_str!("effects/time_clone.wgsl"),
    },
    EffectDef {
        name: "Strobe",
        params: &[("Rate", 0.5), ("Duty", 0.5)],
        look: "Blinks the picture to black in time with the beat. Rate steps through 1/2, 1, 2, 4, 8 flashes a beat (0, 0.25, \
                0.5, 0.75, 1); Duty is the share of each flash the picture shows (1 is always on, near 0 short harsh blips).",
        about: "Blinks the picture to black in time with the beat. *Rate* sets the flashes per beat; a low *Duty* gives short, harsh blips.",
        wgsl: include_str!("effects/strobe.wgsl"),
    },
    // Not `Tunnel`: generators and effects share one set of names as patch nodes.
    EffectDef {
        name: "Tunnel wrap",
        params: &[
            ("Depth", 0.5),
            ("Twist", 0.0),
            ("Repeat", 0.15),
            ("Sides", 0.0),
            ("Bend", 0.5),
            ("Lift", 0.5),
            ("Distance", 0.5),
            ("Hole", 0.25),
            ("Blocks", 0.0),
            ("Pace", 0.0),
            ("Roll", 0.0),
        ],
        look: "Wraps the picture onto the walls of a tunnel that flies towards the viewer by itself, black at the centre; \
                always a strong look. Depth stretches the walls deeper; Twist spirals them (0 straight); Repeat is 1 to 8 \
                mirrored pairs round; Sides 0 is round, above it 3 to 11 sides; Bend and Lift curve the tunnel away left or \
                right and down or up like a bent pipe (0.5 straight, 0 or 1 the sharpest turn); \
                Distance is how far down it you see before it goes black (1 eight times as deep, 0 an eighth); Hole the \
                size of the black far end (0 a point, 0.25 as Distance leaves it, 1 most of the height); Blocks raises boxes of random height out of \
                the walls, the picture on their tops, their sides darker (0 flat walls, 1 up to half way to the middle); \
                Pace is how fast it flies: its own pace (0), or locked to the beat with one picture length every 2 bars, \
                bar, 2 beats or beat; Roll turns the whole tunnel round its axis, a whole turn over 0..1 (a Saw LFO spins \
                it without a jump).",
        about: "Wraps the picture onto a tunnel flying towards you. *Pace* locks the flight to the beat.",
        wgsl: include_str!("effects/tunnel_wrap.wgsl"),
    },
    // Geometry (2026-11-13). Positions outside the picture are mirrored back into it
    // (`1 - abs(fract(w / 2) * 2 - 1)`), so zooming out or turning never smears the edge pixels.
    EffectDef {
        name: "Zoom rotate",
        params: &[("Zoom", 0.5), ("Rotate", 0.125), ("X", 0.5), ("Y", 0.5)],
        look: "Zooms and turns the picture, steady; past its edges it is mirrored. Zoom 0.5 is actual size, 1 four times \
                closer, 0 a quarter (mirrored copies); Rotate is a whole turn over 0..1 (0 straight, the default 45 degrees); \
                X and Y pick the centred point (0.5 the middle).",
        about: "Zooms and turns the picture, mirroring it past its edges. *Zoom* 0.5 is actual size.",
        wgsl: include_str!("effects/zoom_rotate.wgsl"),
    },
    EffectDef {
        name: "Scroll",
        params: &[("X", 0.0), ("Y", 0.0), ("Jump X", 0.25), ("Jump Y", 0.0)],
        look: "Slides the picture with wrap-around, stepping on at every beat. X and Y set the offset (0 is unmoved); Jump X \
                and Jump Y move it on by that much each beat (0 still, 1 a whole width, so no visible jump; the default steps \
                a quarter width a beat).",
        about: "Slides the picture round with wrap-around, stepping on at every beat by *Jump X* and *Jump Y*.",
        wgsl: include_str!("effects/scroll.wgsl"),
    },
    EffectDef {
        name: "Skew",
        params: &[("Horizontal", 0.65), ("Vertical", 0.5), ("Twist", 0.5)],
        look: "Slants the picture, steady; past its edges it is mirrored. Horizontal and Vertical shear it sideways and up- \
                down (0.5 straight, 0 and 1 a 45-degree slant; the default leans a little); Twist winds the rows round the \
                centre line (0.5 off).",
        about: "Slants the picture; 0.5 is straight. *Twist* winds the rows round the centre.",
        wgsl: include_str!("effects/skew.wgsl"),
    },
    EffectDef {
        name: "Bulge",
        params: &[("Amount", 0.75), ("Radius", 0.5), ("X", 0.5), ("Y", 0.5)],
        look: "Swells or pinches a round area of the picture, steady. Amount above 0.5 swells it like a fisheye, below 0.5 \
                pinches it, 0.5 is off; Radius is the area's size; X and Y its centre (0.5 the middle).",
        about: "Swells a round area like a fisheye, or pinches it. *Amount* 0.5 is off.",
        wgsl: include_str!("effects/bulge.wgsl"),
    },
    EffectDef {
        name: "Swirl",
        params: &[("Amount", 0.75), ("Radius", 0.5), ("X", 0.5), ("Y", 0.5)],
        look: "Twists a round area of the picture, most at its centre, steady. Amount 0.5 is off, above turns one way, below \
                the other (0 and 1 strong, two turns); Radius is the area's size; X and Y its centre.",
        about: "Twists a round area, most at its centre. *Amount* 0.5 is off; either side turns the other way.",
        wgsl: include_str!("effects/swirl.wgsl"),
    },
    EffectDef {
        name: "Ripple",
        params: &[("Amount", 0.4), ("Size", 0.5), ("Straight", 0.0), ("Pulse", 0.0)],
        look: "Wobbles the picture with waves running out from the centre, moving by itself. Amount is the strength (0 off, \
                above 0.7 harsh); Size the wavelength (0 fine, 1 broad); Straight above 0.5 makes straight waves instead of \
                rings; Pulse adds a push on every beat (0 none).",
        about: "Waves running out from the centre wobble the picture. *Pulse* adds a push on every beat.",
        wgsl: include_str!("effects/ripple.wgsl"),
    },
    EffectDef {
        name: "CRT",
        params: &[("Curve", 0.5), ("Vignette", 0.5), ("Scanlines", 0.3)],
        look: "Looks like an old TV tube, steady. Curve bulges the picture with black corners (0 flat); Vignette darkens the \
                edges (0 off); Scanlines adds fine dark lines (0 off, 1 strong).",
        about: "Makes the picture look like an old TV: curved glass, dark edges and scanlines.",
        wgsl: include_str!("effects/crt.wgsl"),
    },
    EffectDef {
        name: "Polar",
        params: &[("Inverse", 0.0), ("Repeat", 0.0), ("Twist", 0.0)],
        look: "Bends the picture into rings round the centre (its rows become circles), steady; no off value. Inverse above \
                0.5 unrolls the centre into a band instead; Repeat is 1 to 8 mirrored copies round; Twist spirals it (0 \
                straight).",
        about: "Bends the picture into rings round the centre. *Inverse* unrolls it into a band instead.",
        wgsl: include_str!("effects/polar.wgsl"),
    },
    EffectDef {
        name: "Droste",
        params: &[("Scale", 0.5), ("Spiral", 0.0), ("Square", 1.0), ("Speed", 0.0)],
        look: "Puts the picture inside itself endlessly, smaller copies nested in the middle. Scale is each copy's size \
                against the one round it (0 small, 1 close); Spiral 0 none, 0.3, 0.6, 1 one to three arms; Square above 0.5 \
                frames, else circles; Speed 0 still, 0.25/0.5/0.75/1 fly in one copy per 4 bars/2 bars/bar/2 beats.",
        about: "Puts the picture inside itself, endlessly. *Speed* flies into it in time with the music.",
        wgsl: include_str!("effects/droste.wgsl"),
    },
    EffectDef {
        name: "Ring spin",
        params: &[("Rings", 0.3), ("Turn", 0.05), ("Jump", 0.0)],
        look: "Cuts the picture into rings round the centre, neighbours turned opposite ways; still unless Jump. Rings is 2 \
                to 20; Turn the angle (0 none, the default 18 degrees, 0.5 half a turn); Jump turns them on at every beat, up \
                to a quarter turn (0 still).",
        about: "Cuts the picture into rings, neighbours turned opposite ways. *Jump* turns them on at every beat.",
        wgsl: include_str!("effects/ring_spin.wgsl"),
    },
    EffectDef {
        name: "Hex kaleido",
        params: &[("Cells", 0.2), ("Rotate", 0.0), ("Zoom", 0.5)],
        look: "Turns the picture into a honeycomb of hexagonal kaleidoscopes, steady; no off value. Cells is 1 (0) to 8 (1) \
                across; Rotate turns what each cell shows; Zoom is how much of the picture a cell takes in (0 a little, 1 \
                more).",
        about: "Turns the picture into a honeycomb of hexagonal kaleidoscopes.",
        wgsl: include_str!("effects/hex_kaleido.wgsl"),
    },
    EffectDef {
        name: "Tile spin",
        params: &[("Tiles", 0.3), ("Turn", 0.5), ("Flip", 0.2), ("Change", 0.75)],
        look: "Cuts the picture into square tiles, some turned by quarter turns or flipped. Tiles is 2 to 16 rows; Turn and \
                Flip are the share turned and flipped (both 0 is off); Change picks new ones: 0 never, 0.25 every bar, 0.5 two \
                beats, 0.75 beat, 1 half beat.",
        about: "Cuts the picture into tiles and turns or flips some of them; *Change* picks new ones in time.",
        wgsl: include_str!("effects/tile_spin.wgsl"),
    },
    // After Book of Shapes' Sliced Word (2026-11-18, user), which cuts a word; here any picture.
    EffectDef {
        name: "Slices",
        params: &[("Cells", 0.3), ("Slide", 0.4), ("Turn", 0.2), ("Kick", 0.6)],
        look: "Cuts the picture into square cells, each its own window onto it: row by row the windows slide sideways in a \
                slow wave, and a few cells turn by a quarter, new ones every beat, so the picture comes apart along the \
                grid while it can still be read; it wraps round where a window slides off it. Cells 3 (0) to 15 rows; Slide \
                how far the rows slide (0 none); Turn the share of cells turned (0 none); Kick jolts every row to its own \
                offset on the beat and back by the next (0 no beat; all three 0 leaves the picture untouched).",
        about: "Cuts the picture into windows that slide row by row, a few turned. *Kick* jolts the rows on the beat.",
        wgsl: include_str!("effects/slices.wgsl"),
    },
    EffectDef {
        name: "Shatter",
        params: &[("Shards", 0.4), ("Spread", 0.3), ("Turn", 0.3), ("Change", 0.75)],
        look: "Breaks the picture into random shards that slide and turn, new ones on the beat. Shards is 3 to 16 across; \
                Spread how far they slide and Turn how far they turn (both 0 is off, Spread above 0.6 harsh); Change: 0 never, \
                0.25 bar, 0.5 two beats, 0.75 beat, 1 half beat.",
        about: "Breaks the picture into shards that slide and turn, new ones on the beat.",
        wgsl: include_str!("effects/shatter.wgsl"),
    },
    EffectDef {
        name: "Slice glitch",
        params: &[("Slices", 0.3), ("Amount", 0.3), ("Chance", 0.4), ("Change", 0.25)],
        look: "Shoves random horizontal bands sideways with wrap-around, new ones on the beat. Slices is 4 to 60 bands; \
                Amount the shove (0 off, up to half the width); Chance the share of bands shoved; Change: 0 every bar, 0.25 \
                two beats, 0.5 beat, 0.75 half, 1 quarter beat.",
        about: "Shoves random horizontal bands sideways, new ones on the beat.",
        wgsl: include_str!("effects/slice_glitch.wgsl"),
    },
    EffectDef {
        name: "Venetian",
        params: &[("Slats", 0.3), ("Turn", 0.25), ("Wave", 0.0), ("Vertical", 0.0)],
        look: "Shows the picture on slats that turn like blinds, black between them, steady. Slats is 2 to 32; Turn 0 is flat \
                (off), 0.5 edge-on (black), past it the picture upside down; Wave turns each slat further than the last; \
                Vertical above 0.5 makes upright slats.",
        about: "Shows the picture on slats that turn like blinds. *Turn* 0.5 is edge-on, so black.",
        wgsl: include_str!("effects/venetian.wgsl"),
    },
    EffectDef {
        name: "Halftone",
        params: &[("Size", 0.5), ("Colour", 1.0), ("Angle", 0.25)],
        look: "Redraws the picture as a grid of dots on black, bigger where it is bright, steady; no off value. Size is 120 \
                rows of dots (0) to 12 (1); Colour 0 white dots, 1 dots in the picture's colours; Angle turns the grid up to \
                90 degrees.",
        about: "Redraws the picture as dots on black, bigger where it is bright, like newspaper print.",
        wgsl: include_str!("effects/halftone.wgsl"),
    },
    EffectDef {
        name: "Fold",
        params: &[("Folds", 0.3), ("Angle", 0.2), ("Scale", 0.4), ("Shift", 0.5)],
        look: "Folds the picture over itself again and again into a kaleidoscopic fractal, steady; a strong look with no off \
                value. Folds is 1 to 7 (more is busier); Angle turns each fold; Scale grows each fold; Shift moves the fold \
                point off the centre.",
        about: "Folds the picture over itself again and again into a kaleidoscopic fractal. A strong look.",
        wgsl: include_str!("effects/fold.wgsl"),
    },
    EffectDef {
        name: "Plane",
        params: &[("Depth", 0.5), ("Scroll", 0.0), ("Fog", 0.5), ("Ceiling", 1.0)],
        look: "Lays the picture as a floor and ceiling running to a horizon across the middle, still unless Scroll moves \
                (modulate it with a Saw LFO to travel). Depth how far it reaches; Fog darkens towards the horizon; Ceiling 1 \
                shows the upper half, 0 leaves it black.",
        about: "Lays the picture as a floor and ceiling running to a horizon. A Saw LFO on *Scroll* makes it travel.",
        wgsl: include_str!("effects/plane.wgsl"),
    },
    EffectDef {
        name: "Sphere",
        params: &[("Size", 0.6), ("Spin", 0.0), ("Tilt", 0.5), ("Shade", 0.5)],
        look: "Wraps the picture round a ball on black, steady (modulate Spin with a Saw LFO to turn it). Size is the ball's \
                size (1 fills most of the height); Spin turns it about its axis; Tilt leans it (0.5 upright); Shade darkens \
                its edge (0 flat).",
        about: "Wraps the picture round a ball on black. A Saw LFO on *Spin* turns it.",
        wgsl: include_str!("effects/sphere.wgsl"),
    },
    EffectDef {
        name: "Nest",
        params: &[("Copies", 0.4), ("Scale", 0.6), ("Turn", 0.1), ("Border", 0.3)],
        look: "Puts smaller copies of the picture inside itself, each turned further, steady. Copies is 1 to 8; Scale each \
                copy's size against the last (0 half, 1 nearly the same); Turn up to a quarter turn per copy (0 none); Border \
                a dark edge round each (0 none).",
        about: "Puts smaller copies of the picture inside itself, each turned a little further.",
        wgsl: include_str!("effects/nest.wgsl"),
    },
    EffectDef {
        name: "Bump",
        params: &[("Amount", 0.4), ("Decay", 0.5), ("Rate", 0.4)],
        look: "Zooms in with a hit on the beat that settles back. Amount is the hit (0 off, 1 strong); Decay how fast it \
                settles (0 slow, 1 snappy); Rate 0 every half beat, 0.33 beat, 0.67 two beats, 1 bar.",
        about: "Punches the picture in on the beat, then settles back.",
        wgsl: include_str!("effects/bump.wgsl"),
    },
    EffectDef {
        name: "Shake",
        params: &[("Amount", 0.4), ("Decay", 0.5), ("Rate", 0.4), ("Turn", 0.3)],
        look: "Jolts the picture in a random direction on the beat, settling back. Amount the jolt (0 off, above 0.7 harsh); \
                Decay how fast it settles (0 slow, 1 snappy); Rate 0 every half beat, 0.33 beat, 0.67 two beats, 1 bar; Turn \
                adds a random twist (0 none).",
        about: "Jolts the picture on the beat, then settles back. A high *Amount* is harsh.",
        wgsl: include_str!("effects/shake.wgsl"),
    },
    EffectDef {
        name: "Zoom blur",
        params: &[("Amount", 0.4), ("X", 0.5), ("Y", 0.5)],
        look: "Smears the picture towards a point as if rushing at it, steady. Amount is the smear (0 off, 1 heavy); X and Y \
                the point (0.5 the middle).",
        about: "Smears the picture towards a point, as if rushing at it.",
        wgsl: include_str!("effects/zoom_blur.wgsl"),
    },
    EffectDef {
        name: "Spin blur",
        params: &[("Amount", 0.3), ("X", 0.5), ("Y", 0.5)],
        look: "Smears the picture round a point as if spinning, steady. Amount is the smear (0 off, 1 heavy); X and Y the \
                point (0.5 the middle).",
        about: "Smears the picture round a point, as if spinning.",
        wgsl: include_str!("effects/spin_blur.wgsl"),
    },
    // Motion: these read earlier frames (`Memory`). Their strength is per frame, so a 120 Hz output
    // makes trails half as long in time as a 60 Hz one.
    EffectDef {
        name: "Feedback",
        params: &[("Amount", 0.7), ("Zoom", 0.6), ("Rotate", 0.55), ("Hue", 0.0), ("Key", 0.0)],
        look: "Echoes the last frames behind the picture, grown or shrunk and turned about the middle (as Post-Processing on \
                a 3D source, about the object's own centre on screen), only ever brightening it. Amount how \
                long echoes last (0 short, 1 very long and smeary); Zoom 0.5 still, above grows outwards, below shrinks \
                inwards; Rotate 0.5 no turn; Hue tints each echo further (0 none); Key drops echoes once they have faded \
                below it, so trails end in a hard edge instead of fading out into grey (0 off, 1 only the brightest \
                part of each trail).",
        about: "Echoes earlier frames behind the picture, growing or shrinking and turning. A high *Amount* gets long and smeary.",
        wgsl: include_str!("effects/feedback.wgsl"),
    },
    EffectDef {
        name: "Trails",
        params: &[("Length", 0.6), ("Lighten", 0.0)],
        look: "Leaves fading copies of earlier frames behind moving things. Length 0 is off, 1 long smears; Lighten above 0.5 \
                keeps only what was brighter (light tails on any background), below it mixes the frames (ghosting).",
        about: "Leaves fading copies behind anything that moves. *Lighten* keeps only the light tails.",
        wgsl: include_str!("effects/trails.wgsl"),
    },
    EffectDef {
        name: "Slit-scan",
        params: &[("Length", 0.8), ("Direction", 0.0), ("Bands", 0.0)],
        look: "Shows each part of the picture from another moment, so motion smears and bends. Length how far back, up to \
                about a second (0 off); Direction 0 left to right, 0.25 right to left, 0.5 top down, 0.75 bottom up, 1 from \
                the centre out; Bands 0 smooth, higher steps it in 2 to 32 bands.",
        about: "Shows each part of the picture from a different moment, so motion smears and bends.",
        wgsl: include_str!("effects/slit_scan.wgsl"),
    },
    EffectDef {
        name: "Time displace",
        params: &[("Length", 0.8), ("Map", 0.0), ("Size", 0.3)],
        look: "Shows each pixel from another moment chosen by a map, so moving parts lag and warp. Length how far back, up to \
                about a second (0 off); Map 0 bright parts lag, 0.33 dark parts lag, 0.67 soft blobs, 1 rings; Size scales the \
                blobs and rings.",
        about: "Moving parts lag behind and warp; *Map* chooses which parts lag.",
        wgsl: include_str!("effects/time_displace.wgsl"),
    },
    EffectDef {
        name: "Datamosh",
        params: &[("Hold", 0.8), ("Block", 0.5), ("Refresh", 0.6), ("Drift", 0.3)],
        look: "Smears the last frame along the picture's own motion in blocks, like broken video; a still picture stays \
                clean. Hold how long smears last (0 short, 1 nearly for good); Block 0 small, 1 big; Refresh clears it 0 \
                never, 0.33 every 4 bars, 0.67 bar, 1 beat; Drift how far it pushes.",
        about: "Smears the picture along its own motion in blocks, like broken video. *Refresh* clears it in time.",
        wgsl: include_str!("effects/datamosh.wgsl"),
    },
    EffectDef {
        name: "Mosh melt",
        params: &[("Hold", 0.85), ("Drip", 0.4), ("Width", 0.5), ("Direction", 0.0), ("Distort", 0.5)],
        look: "The last frame slides off in columns at uneven speeds, so the picture melts and drips like broken video, \
                the new picture showing through as it fades. Hold how long the melt lasts (0 short, 1 nearly for good); \
                Drip how fast it slides (0 still, so it only ghosts); Width thin (0) to wide (1) columns; Direction 0 down, \
                0.33 up, 0.67 left, 1 right; Distort 0 as described, up to blocks crawling the wrong ways with colours split and crushed to a few levels.",
        about: "The picture melts and drips off in columns, like broken video. *Drip* sets how fast, *Direction* where to.",
        wgsl: include_str!("effects/mosh_melt.wgsl"),
    },
    // Noise mosh (2026-11-15, user: the "AbstractFieldFX" Wire effect of a Resolume set, whose patch is not
    // on disk; made from its settings, Gain, Octaves, Amplitude, Density, Frequency, and a screenshot): a
    // fractal noise field that warps itself chaotically, textures the picture and drags the last frame
    // down in torn columns where it is dense, mostly grey.
    EffectDef {
        name: "Noise mosh",
        params: &[("Amount", 0.7), ("Scale", 0.4), ("Detail", 1.0), ("Streaks", 0.6), ("Colour", 0.0)],
        look: "A chaotic fractal noise field moshes the picture: it is pushed around and grained by the field, and where \
                the field is dense the last frame drags down in thin torn columns at uneven speeds, with faint red and \
                blue fringes, like a broken grey video stream; the field warps by itself and jumps on every beat. Never \
                black unless the picture is. Amount 0 leaves the picture untouched, 1 is all mosh; Scale large (0) to \
                small (1) blotches; Detail 1 (0) to 6 (1) octaves of noise, finer grain the higher; Streaks how much \
                drags down (0 none, only the grain); Colour 0 grey, 1 the picture's own colours.",
        about: "A chaotic noise field moshes the picture into grey grain and torn, dragging columns. *Colour* brings its \
                colours back.",
        wgsl: include_str!("effects/noise_mosh.wgsl"),
    },
    EffectDef {
        name: "Mosh blocks",
        params: &[("Amount", 0.3), ("Block", 0.4), ("Change", 0.5), ("Slide", 0.4), ("Distort", 0.5)],
        look: "Random square blocks break like a corrupt video stream, new ones on the beat: some freeze, some slide off \
                inside themselves, some flatten to one blocky colour; the rest of the picture stays clean. Amount the share \
                of blocks broken (0 off); Block small (0) to big (1); Change: 0 every bar, 0.25 two beats, 0.5 beat, 0.75 \
                half, 1 quarter beat; Slide how fast sliding blocks move; Distort 0 as described, up to blocks crawling the wrong ways with colours split and crushed to a few levels.",
        about: "Random blocks break like a corrupt video stream: freezing, sliding or going blocky. New ones on the beat.",
        wgsl: include_str!("effects/mosh_blocks.wgsl"),
    },
    EffectDef {
        name: "Mosh bleed",
        params: &[("Hold", 0.85), ("Block", 0.3), ("Drift", 0.3), ("Refresh", 0.0), ("Distort", 0.5)],
        look: "Keeps the picture's shapes sharp but lets its colours lag and smear behind in blocks, like a video stream \
                whose colour went out of step; a still picture stays clean. Hold how long colours linger (0 short, 1 nearly \
                for good); Block fine (0) to coarse (1) colour blocks; Drift how far colours wander down; Refresh clears it \
                0 never, 0.33 every 4 bars, 0.67 bar, 1 beat; Distort 0 as described, up to blocks crawling the wrong ways with colours split and crushed to a few levels.",
        about: "Shapes stay sharp while their colours lag and smear behind in blocks. *Refresh* clears it in time.",
        wgsl: include_str!("effects/mosh_bleed.wgsl"),
    },
    // Camera effects (2026-11-13): made for a live camera, useful on anything.
    EffectDef {
        name: "Movement",
        params: &[("Delay", 0.1), ("Threshold", 0.25), ("White", 0.0)],
        look: "Shows only what moves: the picture minus itself a moment ago, black where nothing changed, so dancers become \
                light and a still room goes dark. Delay how long a moment (a frame at 0, a quarter second at 1; longer \
                leaves thicker shapes); Threshold how much change counts (0 shows camera noise, 1 only big moves); White 0 \
                keeps the picture's colours, 1 lights movement white.",
        about: "Shows only what moves: dancers turn to light, a still room goes dark. Made for the camera.",
        wgsl: include_str!("effects/movement.wgsl"),
    },
    EffectDef {
        name: "Edges",
        params: &[("Thickness", 0.3), ("Gain", 0.3), ("Colour", 0.0), ("Picture", 0.0)],
        look: "Draws the outlines of people and things as glowing lines on black, steady. Thickness thin (0) to thick (1) \
                lines; Gain how faint an edge still shows; Colour 0 white lines, 1 lines in the picture's colours; Picture \
                how much of the picture shows under the lines (0 none).",
        about: "Draws the outlines of people and things as glowing lines on black.",
        wgsl: include_str!("effects/edges.wgsl"),
    },
    EffectDef {
        name: "Thermal",
        params: &[("Palette", 0.0), ("Shift", 0.0), ("Steps", 0.0)],
        look: "Recolours the picture by its brightness, steady. Palette 0 thermal camera (black, blue, magenta, orange, \
                yellow, white), 0.33 night vision green, 0.67 duotone violet to peach, 1 rainbow; Shift turns the colours \
                round (modulate it with a Saw LFO to cycle them); Steps 0 smooth, higher flat bands, 2 to 16.",
        about: "Recolours the picture by brightness: thermal camera, night vision, duotone or rainbow.",
        wgsl: include_str!("effects/thermal.wgsl"),
    },
    EffectDef {
        name: "Colourise",
        params: &[("Palette", 0.0), ("Shift", 0.0), ("Mix", 1.0)],
        look: "Colours the picture by its brightness with a three-colour palette, black kept black, so white line art becomes \
                coloured line art; steady. Palette 0 Neon (violet to cyan), 0.2 Fire (red to yellow), 0.4 Ice (blue to white), \
                0.6 Acid (green to magenta), 0.8 Sunset (magenta to orange), 1 Violet (violet to white); Shift turns \
                the palette round the colour wheel (modulate it with a Saw LFO to cycle); Mix 0 the original, 1 all palette.",
        about: "Colours the picture by brightness with a palette, black kept black: white line art becomes coloured line art.",
        wgsl: include_str!("effects/colourise.wgsl"),
    },
    EffectDef {
        name: "Threshold",
        params: &[("Level", 0.5), ("Softness", 0.1), ("Invert", 0.0), ("Colour", 0.0)],
        look: "Turns the picture into a hard black-and-white silhouette, steady. Level the brightness that turns white; \
                Softness 0 a hard edge, 1 a soft one; Invert above 0.5 swaps black and white; Colour 0 white, 1 the \
                picture's own colours where it is on.",
        about: "Turns the picture into a hard black-and-white silhouette.",
        wgsl: include_str!("effects/threshold.wgsl"),
    },
    EffectDef {
        name: "Chroma key",
        params: &[("Hue", 0.33), ("Range", 0.5), ("Softness", 0.3), ("Spill", 0.5)],
        look: "Makes one colour see-through (a green or blue screen), so the layers below show there; put it last in the \
                chain. Hue the colour (0.33 green, 0.67 blue, 0 red); Range how wide a band of hues goes; Softness how \
                gently the edge fades; Spill greys what is left near the key colour so edges do not glow green. Greys and \
                dark parts are never keyed.",
        about: "Makes one colour see-through, like a green screen, so the layers below show. Put it last in the chain.",
        wgsl: include_str!("effects/chroma_key.wgsl"),
    },
    EffectDef {
        name: "Brightness key",
        params: &[("Level", 0.15), ("Softness", 0.2), ("Invert", 0.0)],
        look: "Makes the dark parts see-through, so the layers below show there (a person lit in a dark room, white text); \
                put it last in the chain. Level how bright a part must be to stay; Softness how gently it fades; Invert \
                above 0.5 makes the bright parts see-through instead.",
        about: "Makes the dark parts see-through, so the layers below show. Put it last in the chain.",
        wgsl: include_str!("effects/brightness_key.wgsl"),
    },
    EffectDef {
        name: "Depth mask",
        params: &[
            ("Near", crate::DEPTH_PARAMS[2].1),
            ("Far", crate::DEPTH_PARAMS[3].1),
            ("Softness", 0.2),
            ("Fill", 1.0),
            ("Mirror", 1.0),
            ("People", 0.0),
        ],
        look: "Keeps the picture only where an Azure Kinect depth camera sees something between Near and Far (people on a \
                dance floor), and makes the rest see-through so the layers below show; put it last in the chain. Near and \
                Far in metres (0 to 6); Softness how gently the edges at Near and Far fade; Fill and Mirror place the depth \
                as a Depth clip with the same values does; People on keeps only people, once the people finder runs. \
                Without a depth camera the whole layer is see-through.",
        about: "Keeps the picture only where an Azure Kinect sees something between *Near* and *Far*; the layers below \
                show round it.",
        wgsl: include_str!("effects/depth_mask.wgsl"),
    },
    // Depth lines (user, 2026-12-04): values are guesses, untried in the app
    EffectDef {
        name: "Depth lines",
        params: &[
            ("Near", crate::DEPTH_PARAMS[2].1),
            ("Far", crate::DEPTH_PARAMS[3].1),
            ("Spacing", 0.3),
            ("Width", 0.2),
            ("Scroll", 0.25),
            // user, 2026-12-05, with every depth generator's; saved effects not moved over (unreleased branch)
            ("Kick", 0.3),
            ("Fill", 1.0),
            ("Mirror", 1.0),
            ("People", 0.0),
        ],
        look: "Contour lines of what an Azure Kinect depth camera sees between Near and Far, like a topographic map \
                wrapping round the people on a dance floor, in the colours of the picture below; black elsewhere, and \
                all black without a depth camera. Near and Far in metres (0 to 6); Spacing how far apart in depth the \
                lines are, about 2 cm to half a metre; Width how thick they are; Scroll how fast they travel away from \
                the camera, up to a step a beat; Kick makes them thicker and brighter on the beat (0 none); Fill and \
                Mirror place the depth as a Depth clip with the same values \
                does; People on draws lines only on people, once the people finder runs.",
        about: "Contour lines round whatever an Azure Kinect sees between *Near* and *Far*, in the colours of the picture \
                below, travelling on the beat.",
        wgsl: include_str!("effects/depth_lines.wgsl"),
    },
    EffectDef {
        name: "ASCII",
        params: &[("Size", 0.4), ("Colour", 1.0), ("Contrast", 0.5)],
        look: "Redraws the picture as a grid of text characters on black, denser characters (. : ; ^ ~ + = x * o a e H N $ # 0 \
                B @, two alike per shade, mixed cell by cell) where it is bright and - / | \\ along near black-to-white outlines, steady; no off value. Size is 90 rows of characters (0) to 20 (1); Colour 0 white characters, 1 \
                characters in the picture's colours; Contrast pushes more cells to blank or full.",
        about: "Redraws the picture as text characters on black, denser where it is bright. *Size* sets how big.",
        wgsl: include_str!("effects/ascii.wgsl"),
    },
    EffectDef {
        name: "Dither",
        params: &[("Size", 0.3), ("Levels", 0.0), ("Colour", 1.0)],
        look: "Redraws the picture in big pixels with only a few shades, made up with a fine checker pattern like an old \
                computer screen, steady; no off value. Size is 540 rows of pixels (0) to 90 (1); Levels 2 shades a colour \
                (0) to 8 (1); Colour 0 black and white only, 1 each colour on its own.",
        about: "Redraws the picture in a few shades made up with a checker pattern, like an old computer. *Levels* sets \
                how many.",
        wgsl: include_str!("effects/dither.wgsl"),
    },
    EffectDef {
        name: "VHS",
        params: &[("Wobble", 0.4), ("Bleed", 0.5), ("Noise", 0.3), ("Kick", 0.3)],
        look: "Looks like a worn video tape: lines of the picture wobble sideways, colours smear to the right of edges, \
                snow and a rolling band of tracking noise; Wobble, Bleed and Noise all 0 is the picture as it was. Wobble \
                how far lines shake; Bleed how far colour smears; Noise snow and the tracking band; Kick a tracking \
                glitch on the beat (0 none).",
        about: "Makes the picture look like a worn video tape: wobbling lines, smeared colour and snow.",
        wgsl: include_str!("effects/vhs.wgsl"),
    },
    // The Kuwahara filter: each pixel takes the mean of whichever of its four corner squares varies
    // least, which flattens areas into strokes and keeps edges hard.
    EffectDef {
        name: "Oil paint",
        params: &[("Size", 0.4)],
        look: "Repaints the picture in flat brush strokes with hard edges, like an oil painting, steady; Size how big the \
                strokes, 0 smallest but never off. Heavy on the GPU.",
        about: "Repaints the picture in flat strokes with hard edges, like an oil painting. Heavy on the GPU.",
        wgsl: include_str!("effects/oil_paint.wgsl"),
    },
    // A lens bends each wavelength by a different amount, so the fringe grows from nothing at the
    // centre towards the edges, and eight samples across the spectrum smear it instead of three copies.
    EffectDef {
        name: "Chromatic aberration",
        params: &[("Amount", 0.3), ("Falloff", 0.5), ("Kick", 0.0)],
        look: "A lens colour fringe: the picture splits into a rainbow smear pointing out from the centre, none in the middle \
                and widest in the corners, steady. Amount how wide (0 off, above 0.7 harsh); Falloff 0 grows evenly from the \
                centre, 1 only the far edges fringe; Kick widens it on the beat (0 none). As a 3D source's \
                Post-Processing the lens sits on the object: the fringe grows from its centre on screen to its rim \
                and spills past its outline.",
        about: "A lens colour fringe that grows towards the edges. *Falloff* keeps the middle clean. On a 3D object \
                the lens sits on the object.",
        wgsl: include_str!("effects/chromatic_aberration.wgsl"),
    },
    EffectDef {
        name: "Film grain",
        params: &[("Amount", 0.4), ("Size", 0.2), ("Colour", 0.0)],
        look: "Film grain over the picture, new 24 times a second, strongest in the mid-tones, none in pure black. Amount how \
                strong (0 off); Size fine (0) to coarse (1) grain; Colour 0 grey grain, 1 grain in each colour.",
        about: "Film grain, strongest in the mid-tones; black stays black. *Colour* tints the grain.",
        wgsl: include_str!("effects/film_grain.wgsl"),
    },
    // A real sort needs every pixel of a run at once; one pass fakes it: each bright pixel takes the
    // brightest pixel up its run, so runs fill with steps of falling brightness like sorted streaks.
    EffectDef {
        name: "Pixel sort",
        params: &[("Threshold", 0.5), ("Length", 0.4), ("Direction", 0.0), ("Kick", 0.0)],
        look: "Bright parts of the picture drip into streaks, the way pixel sorting glitches look; dark parts stay. Threshold \
                how bright a pixel must be to drip (0 everything streaks, 1 only pixels brighter than white, HDR); Length how long the streaks, up to 40% of \
                the picture (0 off); Direction 0 down, 0.33 up, 0.67 left, 1 right; Kick stretches them on the beat (0 none). \
                Heavy on the GPU.",
        about: "Bright parts drip into streaks like pixel sorting. *Threshold* sets what drips. Heavy on the GPU.",
        wgsl: include_str!("effects/pixel_sort.wgsl"),
    },
    // What a starved encoder keeps of each block: a smooth ramp, a few steps of its detail, one colour
    // per block; the detail it threw away rings as mosquito noise.
    EffectDef {
        name: "Compression",
        params: &[("Amount", 0.5), ("Block", 0.0), ("Kick", 0.0)],
        look: "Looks like a badly compressed video stream: square blocks, colour bleeding across them, crushed detail and \
                ringing at edges, steady. Amount how badly (0 off); Block 0 small, 0.5 medium, 1 large blocks; Kick breaks \
                it up harder on the beat (0 none).",
        about: "Looks like a badly compressed video: blocks, bled colour and ringing at edges.",
        wgsl: include_str!("effects/compression.wgsl"),
    },
    EffectDef {
        name: "Signal loss",
        params: &[("Roll", 0.3), ("Tear", 0.3), ("Interference", 0.3), ("Kick", 0.3)],
        look: "An analogue picture losing its signal: now and then the picture rolls up through a black bar, lines tear \
                sideways, bars of interference drift through. Roll how often it rolls (0 never, 1 nearly every second); \
                Tear how much the lines tear (0 none); Interference the bars and fine crosshatch (0 none); Kick drops the \
                picture into snow on the beat (0 none). All 0 is the picture as it was.",
        about: "An analogue picture losing its signal: rolling, torn lines, interference and snow on the kick.",
        wgsl: include_str!("effects/signal_loss.wgsl"),
    },
    // `prev` holds the last frame's output, so the lines this field skips still show the last field:
    // anything moving gets combed, like interlaced video on a progressive screen.
    EffectDef {
        name: "Interlace",
        params: &[("Amount", 1.0), ("Lines", 0.2)],
        look: "Every other line of the picture is a moment behind, so anything moving gets combed edges, like interlaced \
                video; still parts look unchanged. Amount 0 off, 1 full; Lines thin (0, 1 pixel) to thick (1, 8 pixels).",
        about: "Every other line lags a moment, so moving things get combed edges.",
        wgsl: include_str!("effects/interlace.wgsl"),
    },
    // The effects of the ten looks of 2026-11-18 start here, ported from WebGL prototypes the
    // user picked. The prototype's Colours (vivid, or four fixed hues) is gone: own colours do that.
    EffectDef {
        name: "Beat palette",
        params: &[("Step", 0.4), ("Move", 0.0), ("Spread", 0.5), ("Mix", 1.0)],
        look: "Recolours the picture by its brightness with a neon palette that changes on the beat: black stays black, \
                dark parts dim, each brightness its own colour, and on every step all colours move on to new ones. Step \
                every 1 or 2 beats, every bar, 2 or 4 bars; Move 0 the colours jump on the line, 1 they glide there over \
                the first third of the step; Spread how many colours show at once from dark to bright (0 nearly one \
                colour); Mix 0 leaves the picture as it is, 1 only the palette.",
        about: "Colours the picture by its brightness with a palette that jumps, or glides, to new colours every *Step*.",
        wgsl: include_str!("effects/beat_palette.wgsl"),
    },
    // The prototype's Speed is gone (no parameter scales time): it flies at its default rate.
    EffectDef {
        name: "Kaleido tunnel",
        params: &[("Segments", 0.35), ("Twist", 0.15), ("Fog", 0.6)],
        look: "Lays mirrored copies of the picture down the wall of a round tunnel flying towards the viewer: 3 to 16 \
                mirrored segments round, ring after ring of them growing out of the middle, each copy square; there is no \
                off value. Segments the count round; Twist winds the rings round with depth (0 straight); Fog darkens \
                the middle (0 none, 1 the far end black).",
        about: "Kaleidoscope *Segments* laid out down a tunnel, so the symmetry flies towards you. *Twist* winds it.",
        wgsl: include_str!("effects/kaleido_tunnel.wgsl"),
    },
    // Scanlines, Ridgelines and Ring scan loop over the lines that can reach a pixel, two reads of the picture
    // each. Line art: never half size.
    EffectDef {
        name: "Scanlines",
        params: &[("Lines", 0.35), ("Height", 0.45), ("Width", 0.2), ("Colour", 0.0)],
        look: "Redraws the picture as thin horizontal lines on black that rise where the picture is bright, the Rutt-Etra \
                video synthesizer look: flat lines over black parts, hills over bright ones, the lines dimmer where the \
                picture is dark; the picture itself is gone, there is no off value. Lines 20 (0) to 140 lines; Height \
                how far brightness lifts a line (0 nearly flat); Width the line thickness; Colour 0 white lines, 1 lines \
                in the picture's own colour.",
        about: "Redraws the picture as horizontal lines that rise where it is bright, the Rutt-Etra look. *Lines*, *Height*.",
        wgsl: include_str!("effects/scanlines.wgsl"),
    },
    EffectDef {
        name: "Ridgelines",
        params: &[("Lines", 0.3), ("Height", 0.5), ("Width", 0.2), ("Fill", 1.0), ("Colour", 0.0)],
        look: "Redraws the picture as horizontal lines on black that rise where the picture is bright, each line a solid \
                ridge filled black underneath, so nearer ridges hide the ones behind them, like the pulsar plot of the \
                Unknown Pleasures cover; the picture itself is gone, there is no off value. Lines 16 (0) to 96 lines; \
                Height how far brightness lifts a line; Width the line thickness; Fill 1 ridges hide what is behind, 0 \
                see-through (lines cross); Colour 0 white lines, 1 lines in the picture's own colour.",
        about: "Scanlines as solid ridges: each hides the ridges behind it, like a pulsar plot. *Fill* 0 lets them cross.",
        wgsl: include_str!("effects/ridgelines.wgsl"),
    },
    // The prototype's Speed is gone (no parameter scales time): the rings grow at its default rate.
    EffectDef {
        name: "Ring scan",
        params: &[("Rings", 0.35), ("Height", 0.4), ("Width", 0.2), ("Colour", 0.0)],
        look: "Redraws the picture as thin concentric rings on black that grow slowly out of the middle and bulge outwards \
                where the picture under them is bright, the lines dimmer where it is dark; the picture itself is gone, \
                there is no off value. Rings 10 (0) to 70 rings; Height how far brightness pushes a ring out; Width the \
                line thickness; Colour 0 white lines, 1 lines in the picture's own colour.",
        about: "Scanlines bent into rings that grow out of the middle and bulge where the picture is bright.",
        wgsl: include_str!("effects/ring_scan.wgsl"),
    },
    // Edges, glow and colour in one. The main render draws it as `neon.rs`'s chain (Bloom's filter over the
    // edge picture); this one pass is for pictures and patch nodes.
    // shortcut: as a patch node each halo tap reads its input 5 times, about 250 reads a pixel; cap the taps in
    // patches if one is ever slow.
    EffectDef {
        name: "Neon",
        params: &[("Width", 0.25), ("Glow", 0.6), ("Tint", 0.35), ("Keep", 0.15)],
        look: "Turns the picture into neon outlines: its edges drawn as bright lines in one neon colour with a wide soft \
                halo of that colour round them, on black; flat areas, bright or dark, go black but for what Keep leaves. \
                Width the lines' thickness; Glow the halo's strength (0 none); Tint the colour, 0 the picture's own \
                colours, above it a palette colour the value picks; Keep how much of the picture stays under the \
                lines (0 none, 1 all of it).",
        about: "Edges, glow and colour in one move: outlines lit in a neon *Tint* with a wide soft halo. *Keep* leaves \
                some of the picture.",
        wgsl: include_str!("effects/neon.wgsl"),
    },
    // FM (2026-11-18): from modulate.kopanko.com, which is Tomasz Sulej's GenerateMe fm.pde (Unlicense). The main
    // render draws it as `fm.rs`'s chain on a fixed grid of lines; this one pass is for pictures and patch nodes.
    // Carrier, Depth and Levels are the site's opf, pm and quantize value, over its ranges, at its defaults.
    // The prototype's Levels was 2 + p² × 253; here it grows by a factor, as Carrier and Depth do (`Reading::Log`).
    EffectDef {
        name: "FM",
        params: &[
            ("Carrier", 0.126),
            ("Depth", 0.288),
            ("Levels", 0.337),
            ("Channels", 0.0),
            ("Rows", 0.0),
            ("Direction", 0.0),
            ("Filter", 0.0),
            ("Negate", 0.0),
        ],
        look: "Sends every line of the picture as an FM radio signal and receives it again: the picture comes back as \
                thin bright flowing lines on black, close together and sharp where it is bright, wide apart where it is \
                dark, like a moire or wood grain following its shapes; grey unless Channels is RGB; there is no off \
                value. Carrier the carrier's pitch (low: fine dense lines; high: few broad bands); Depth how far \
                brightness bends it (0 plain even stripes); Levels how coarsely the signal is quantized, 2 to 255, \
                which draws the lines (fewer levels, fewer and harder lines; Off at 1: a soft grey picture, no lines); \
                Channels grey (0) or red, green and blue each sent alone (1: coloured fringes); Rows off (0), or the \
                picture cut into 16 to 160 rows, each one line stretched, with dark gaps; Direction the lines run \
                across (0), down (0.5) or from the middle outward (1, rings); Filter Off (0) the thin lines, Low-pass \
                (1) the original's smooth result; Negate 1 inverts it.",
        about: "Each line of the picture is sent as an FM radio signal and received again, coming back as flowing lines \
                that follow it.",
        wgsl: include_str!("effects/fm.wgsl"),
    },
    // One oscilloscope beam drawing the picture's outlines; on the main render a chain with a CPU readback (`trace.rs`)
    EffectDef {
        name: "Scope trace",
        params: &[
            ("Level", 0.4),
            ("Draw", 0.5),
            ("Write", 0.7),
            ("React", 0.3),
            ("Trail", 0.75),
            ("Mix", 0.0),
            ("Colour", 0.0),
            ("Hue", 0.33),
        ],
        look: "Replaces the picture with one thin glowing white line on black, an oscilloscope beam drawing the outlines \
                of its shapes like a pen on a plotter, round one outline then a faint jump to the next, with a white-hot \
                spot at the pen's head and the drawn line fading behind it; a dark or flat picture leaves black. Level \
                which brightness counts as the edge (low the outer shapes, high only the brightest parts); Draw how long \
                one round of all the outlines takes, 2 bars to a quarter beat; Write 0 draws every outline at once like a vector \
                display, up from there only the pen's stretch; React how much the spectrum shivers the line and the beat \
                burns it; Trail how long the line glows; Mix the picture underneath (0 none); Colour 0 white, 0.5 one \
                colour picked by Hue (0.33 a scope's green), 1 the picture's own colours.",
        about: "One beam drawing the picture's outlines, like a pen on a plotter. *Write* lets you watch it go round, \
                *Trail* is the glow it leaves.",
        wgsl: include_str!("effects/scope_trace.wgsl"),
    },
    // Blob track: both are `effects/track.wgsl` with their own values; on the main
    // render a chain of two passes (`track.rs`)
    EffectDef {
        name: "Track Sparks",
        params: &[("Amount", 0.9), ("Size", 0.3), ("Level", 0.12), ("Hold", 0.35), ("Labels", 0.34), ("Colour", 0.0)],
        look: "Marks the bright parts of the picture as a computer-vision tracker would: up to 32 thin one-pixel boxes \
                on whatever is bright, each with its place in pixels written over its top left corner (X: 873 Y: 242), \
                over the picture as it is; on a dark picture nothing is marked. Amount the share of trackers shown (0 \
                none, the picture untouched); Size how large the boxes are round what they found; Level how bright a \
                spot must be to be marked (high: only the brightest); Hold how often the trackers pick new spots, every \
                quarter beat to every 2 bars, staggered; Labels the text's size (0 no text); Colour 0 white, above it a \
                neon colour.",
        about: "Boxes on whatever is bright, each with its place in pixels. *Level* says how bright, *Hold* how often they \
                move on.",
        wgsl: concat!(include_str!("effects/track.wgsl"), include_str!("effects/track_sparks.wgsl")),
    },
    EffectDef {
        name: "Track Field",
        params: &[
            ("Amount", 0.6),
            ("Size", 0.55),
            ("Level", 0.2),
            ("Hold", 0.6),
            ("Links", 0.35),
            ("Reach", 0.6),
            ("Diagonals", 0.6),
            ("Colour", 0.0),
        ],
        look: "Marks the bright parts of the picture as a computer-vision tracker would: up to 32 thin one-pixel boxes \
                on whatever is bright, some crossed corner to corner, some joined by straight lines, and dotted lines \
                thrown across the whole frame through pairs of them, over the picture as it is; on a dark picture \
                nothing is marked. Amount the share of trackers shown (0 none, the picture untouched); Size how large the \
                boxes are; Level how bright a spot must be to be marked; Hold how often the trackers pick new spots, \
                every quarter beat to every 2 bars, staggered; Links the share joined to the box before (0 none); Reach \
                the share with a dotted line across the frame (0 none); Diagonals the share of boxes crossed (0 none); \
                Colour 0 white, above it a neon colour.",
        about: "Boxes on whatever is bright, crossed, joined and with dotted lines across the frame. *Hold* says how \
                often they move on.",
        wgsl: concat!(include_str!("effects/track.wgsl"), include_str!("effects/track_field.wgsl")),
    },
    EffectDef {
        name: "Blur",
        params: &[("Amount", 0.4)],
        look: "Softens the whole picture evenly in every direction, steady, keeping its overall light. Amount is how far (0 off, \
                the picture untouched; below 0.2 barely; 0.5 thin lines become soft glows; 1 about 6% of the height, only \
                broad shapes are left).",
        about: "Softens the picture evenly. *Amount* says how far.",
        wgsl: include_str!("effects/blur.wgsl"),
    },
    EffectDef {
        name: "Hold",
        params: &[("Every", 0.33), ("Amount", 1.0)],
        look: "Freezes the picture on the beat: at the start of each step of Every (a quarter beat, half, 1 beat at 0.33, \
                2 beats, 1, 2 or 4 bars) it takes a still and holds it; Amount is how much of the step it holds before \
                playing live again (0 off, the picture untouched; 1 the whole step, stepped stop-motion).",
        about: "Freezes the picture on the beat for stop-motion. *Every* sets how often, *Amount* how long each still holds.",
        wgsl: include_str!("effects/hold.wgsl"),
    },
    EffectDef {
        name: "Delay",
        params: &[("Delay", 0.5), ("Mix", 0.5)],
        look: "Shows the picture from a moment ago over now: Delay how far back (0 now, 1 about a second); Mix how much \
                of the delayed picture (0 off, the picture untouched; 0.5 an echo of anything moving; 1 only the delayed \
                one). A still picture stays as it was.",
        about: "The picture from a moment ago over now, an echo of whatever moves. *Delay* sets how far back, *Mix* how much.",
        wgsl: include_str!("effects/delay.wgsl"),
    },
    // Reeded glass, God rays, Iris, Tilt-shift and Grade: picked by the user on 2026-11-24 from a WebGL design canvas
    // of ten (the canvas's GLSL is the reference); values are its defaults, untried in the app
    EffectDef {
        name: "Reeded glass",
        params: &[("Ribs", 0.3), ("Bend", 0.75), ("Angle", 0.0), ("Frost", 0.15), ("Drift", 0.3)],
        look: "Shows the picture through ribbed (fluted) glass: the frame is cut into parallel strips, each bending what is \
                behind it like a cylinder lens, darker at its sides with a thin shine where two ribs meet. Ribs 6 (0) to 64 \
                across; Bend 0.5 flat glass (the picture unbent, only Frost still shows), either side bends the other way; \
                Angle 0 upright ribs, 1 lying across; Frost clouds the glass (0 clear); Drift slides the ribs half a rib on \
                every beat (0 still).",
        about: "Shows the picture through ribbed glass, each rib bending its own strip. *Drift* slides the ribs on the beat; \
                *Frost* clouds the glass.",
        wgsl: include_str!("effects/reeded_glass.wgsl"),
    },
    EffectDef {
        name: "God rays",
        params: &[("Amount", 0.6), ("Threshold", 0.45), ("Length", 0.55), ("X", 0.5), ("Y", 0.5), ("Kick", 0.5)],
        look: "Throws beams of light out of the bright parts of the picture, streaming away from a point, as light through \
                haze; the picture stays under them. Amount how strong (0 off, the picture untouched); Threshold which parts \
                shine (0 all that is lit, 1 only near white); Length how far the beams reach; X and Y the point they stream \
                away from (0.5, 0.5 the middle); Kick lengthens them on every beat (0 steady).",
        about: "Throws beams of light from the bright parts. *Threshold* picks what shines, *Length* how far, *Kick* \
                surges them.",
        wgsl: include_str!("effects/god_rays.wgsl"),
    },
    EffectDef {
        name: "Iris",
        params: &[("Shape", 0.0), ("Size", 0.5), ("Soft", 0.12), ("Shut", 0.7), ("Every", 0.3)],
        look: "Shows the picture only inside a shape in the middle, black round it, snapping smaller on the beat and \
                opening again. Shape a circle, diamond, slot or hexagon; Size from a dot to past the frame's sides; Soft \
                blurs its edge into a vignette; Shut how far it snaps closed on the beat (0 steady); Every never, every \
                beat (0.3), every 2 beats or every bar.",
        about: "Shows the picture only inside a shape. *Shut* snaps it closed on the beat, *Every* says which beats; *Soft* \
                blurs its edge into a vignette.",
        wgsl: include_str!("effects/iris.wgsl"),
    },
    EffectDef {
        name: "Tilt-shift",
        params: &[("Focus", 0.5), ("Band", 0.2), ("Amount", 0.7), ("Bokeh", 0.6), ("Angle", 0.5)],
        look: "Keeps one band across the picture sharp and blurs the rest, more the further it lies, bright spots opening \
                into soft discs, like a miniature photo. Focus where the band lies (0 the top, 1 the bottom); Band how wide \
                it is; Amount how strong the blur (0 off, the picture untouched); Bokeh how much bright spots open into \
                discs; Angle turns the band (0.5 level).",
        about: "Keeps one band sharp and blurs the rest, bright spots opening into discs. *Focus* moves the band, *Band* \
                widens it, *Bokeh* makes the discs.",
        wgsl: include_str!("effects/tilt_shift.wgsl"),
    },
    EffectDef {
        name: "Grade",
        // neutral at rest (user, 2026-12-18): a Grade added is a correction that starts as no change
        params: &[("Saturation", 0.5), ("Temperature", 0.5), ("Split", 0.0), ("Fade", 0.0)],
        look: "Grades the picture's colours without replacing them, black kept black. Saturation 0 grey, 0.5 as it was, \
                1 twice as colourful; Temperature 0.5 as it was, below colder (bluer), above warmer (amber); Split tints \
                the shadows teal and the highlights amber, or with the effect's own colours, first for shadows and last \
                for highlights (0 off); Fade lifts black to a faded film grey (0 off). Saturation 0.5, Temperature 0.5, \
                Split 0 and Fade 0 leave the picture untouched.",
        about: "Grades the colours without replacing them. *Temperature* below 0 is colder, above warmer; *Split* tints \
                shadows and highlights.",
        wgsl: include_str!("effects/grade.wgsl"),
    },
    // LED screen: from the user's reference (2026-11-24), a panel filmed close, whose fixed dot grid read as grain.
    // Values are guesses, untried in the app
    EffectDef {
        name: "LED screen",
        params: &[("Pitch", 0.3), ("Dot", 0.6), ("Glow", 0.3), ("Turn", 0.5)],
        look: "Shows the picture as an LED screen seen close: a fixed grid of round dots, each the colour of the \
                picture at its place, black gaps between them, brighter dots where the picture is bright; black stays \
                black. Pitch fine (0, about 480 rows of dots) to coarse (1, 60 rows); Dot small dots with wide gaps (0) \
                to dots touching (1); Glow how far each dot's light spreads into the gaps (0 none); Turn turns the grid \
                against the picture (0.5 level).",
        about: "The picture as a close-up LED screen: round dots with black gaps. *Pitch* sets how many, *Glow* \
                lets them bleed.",
        wgsl: include_str!("effects/led_screen.wgsl"),
    },
    // Inverted tiles: from the user's reference (2026-12-07), tuned on the "Inverted Tiles effect" design canvas
    EffectDef {
        name: "Inverted tiles",
        params: &[
            ("Columns", 0.14),
            ("Rows", 0.2),
            ("Amount", 0.3),
            ("Checker", 0.6),
            ("Every", 0.5),
            ("Split", 0.35),
            ("Fade", 0.0),
            ("Mix", 1.0),
            ("Keep colour", 1.0),
        ],
        look: "Cuts the picture into a grid and inverts some tiles, picked anew on the beat, so tiles flicker over it \
                like a checkerboard. Columns 1 to 24, Rows 1 to 32; Amount the share of tiles inverted (0 off); Checker \
                0 any tile, 1 only one colour of a chessboard that swaps each step; Every how often the tiles change, \
                0 every 4 beats, 0.5 every beat, 1 every quarter beat; Split the chance a cell splits into four smaller \
                tiles; Fade 0 cuts on the step, 1 fades over it; Mix how far a tile goes to inverted (0 off); Keep \
                colour 1 flips only brightness (dark blue turns light blue, white dark), 0 the plain negative.",
        about: "Inverts tiles of a grid, flickering on the beat. *Checker* makes it a strict checkerboard, *Keep colour* \
                flips only brightness.",
        wgsl: include_str!("effects/inverted_tiles.wgsl"),
    },
    // Pin screen: the user's pick from the look playground (2026-12-07, a WebGL prototype), with the defaults chosen there
    EffectDef {
        name: "Pin screen",
        params: &[("Pins", 0.5), ("Depth", 0.5), ("Tilt", 0.0), ("Sway", 0.0), ("Kick", 0.0)],
        look: "The picture as a pin screen, the toy of sliding pins: a grid of square pins, each in the picture's colour \
                there and as high as it is bright, seen from above, so bright parts stand up as blocks with darker \
                sides and lean outwards towards the frame's edges, hiding what is behind them. Black stays flat. Pins \
                24 (0) to 120 across; Depth how high the brightest pins stand; Tilt 0 seen straight down, up to 1 from \
                low at the front, the relief as a landscape with black beyond its far edge; Sway how far the camera \
                swings from side to side (0 none; shows only with Tilt); Kick how much higher the pins jump on the \
                beat (0 none). Heavy on the GPU with Tilt and Depth up.",
        about: "The picture pressed into a screen of pins, bright parts standing up as blocks. *Tilt* looks across \
                the relief.",
        wgsl: include_str!("effects/pin_screen.wgsl"),
    },
    // The six below: the user's picks from the raymarch effect playground (2026-12-07, WebGL prototypes), at the
    // values shown there. What a prototype's Speed or Roll scaled in time is a picker of beat paces here.
    EffectDef {
        name: "Twisted screens",
        params: &[("Bars", 0.3), ("Twist", 0.25), ("Phase", 0.5), ("Flip", 0.667)],
        look: "Cuts the picture into upright square bars seen straight on, each carrying its own strip of the picture on \
                all four sides: a twist runs up and down every bar in a slow wave, so strips lean, narrow and show their \
                darker side faces, and Flip turns the bars a quarter, one after another from left to right. Faces turned \
                away are darker. Bars 4 (0) to 40; Twist how far the bars twist (0 none); Phase how far each bar runs \
                behind its neighbour, in the twist and in the flip (0 all together); Flip never (0), or every bar, 2 \
                beats or beat (1). Twist 0 with Flip on never is the picture as it was.",
        about: "The picture on upright square bars that twist and turn. *Flip* turns them a quarter on the beat, *Phase* \
                one after another.",
        wgsl: include_str!("effects/twisted_screens.wgsl"),
    },
    EffectDef {
        name: "Rollers",
        params: &[("Rows", 0.35), ("Round", 1.0), ("Roll", 0.25), ("Flip", 0.667), ("Stagger", 0.5)],
        look: "Shows the picture on a stack of horizontal drums seen straight on, each wrapped with its own strip of the \
                picture twice round, so the strip scrolls up or down within its row and half a turn brings the whole \
                picture back; every other drum rolls the other way. Each drum is lit from above and dark at its lower \
                edge. Rows 3 (0) to 24; Round 0 flat bands with no shading, 1 the drum's curve; Roll still (0), or half a \
                turn every 2 bars, bar, 2 beats or beat (1), running evenly; Flip never (0), or half a turn in a third \
                of a beat every bar, 2 beats or beat (1); Stagger how far each drum's flip runs behind the one below.",
        about: "The picture on a stack of drums, every other one rolling the other way. *Flip* rolls them half a turn on \
                the beat.",
        wgsl: include_str!("effects/rollers.wgsl"),
    },
    EffectDef {
        name: "Pleats",
        params: &[("Folds", 0.3), ("Depth", 0.5), ("Sway", 0.5), ("Angle", 0.0), ("Kick", 0.5)],
        look: "Shows the picture printed on a sheet folded like an accordion: one side of every fold is the picture as it \
                was, the other in the dark, and the camera swings slowly from side to side so the folds hide and show \
                each other. Black beyond the sheet's edges. Folds 3 (0) to 32 across; Depth how deep the folds are; Sway \
                how far the camera swings (0 none); Angle 0 upright folds, 1 lying; Kick how much deeper the folds jump \
                on the beat (0 none). Depth 0 with Sway 0 is the picture as it was.",
        about: "The picture on an accordion-folded sheet, one side of each fold in the dark. *Sway* swings the camera \
                past it.",
        wgsl: include_str!("effects/pleats.wgsl"),
    },
    EffectDef {
        name: "Hall",
        params: &[("Width", 0.6), ("Pace", 0.5), ("Sway", 0.4), ("Fog", 0.4), ("Kick", 0.3)],
        look: "A flight straight down an endless hall of square columns on black: every face of every column shows the \
                whole picture, stacked upwards with every other copy mirrored, the faces along the hall darker than those \
                across it, all fading into black with distance. The picture is repeated many times and small in the \
                distance. Width how wide the columns are (1 nearly touching); Pace its own pace (0), or a row of columns \
                every 2 bars, bar, 2 beats or beat (1); Sway how far the camera looks from side to side (0 straight \
                ahead); Fog how soon the columns fade (0 far); Kick how much the columns swell on the beat (0 none).",
        about: "A flight down an endless hall of columns, the picture on every face. *Pace* ties the flight to the beat.",
        wgsl: include_str!("effects/hall.wgsl"),
    },
    EffectDef {
        name: "Lattice",
        params: &[("Zoom", 0.4), ("Thick", 0.4), ("Pace", 0.25), ("Tile", 0.0), ("Body", 0.5), ("Kick", 0.3)],
        look: "A flight through an endless lattice of curved walls (a gyroid) with a round shaft bored through it, the \
                camera rolling slowly: the picture is wrapped over every wall as its paint, mirrored where it repeats, \
                under one hard light, black where the walls face away from it and fading into black with distance. The \
                picture is bent and repeated beyond recognition; its lines and colours are what show. Zoom coarse walls \
                (0) to fine; Thick thin walls (0) to nearly solid; Pace its own pace (0), or a cell every 2 bars, bar, 2 \
                beats or beat (1); Tile 1 (0) to 4 copies of the picture and its mirror image to a cell; Body how much \
                the lit walls show where the picture is black (0 not at all); Kick how much the walls thicken on the \
                beat (0 none).",
        about: "A flight through a lattice of curved walls painted with the picture. *Body* shows the walls where the \
                picture is black.",
        wgsl: include_str!("effects/lattice.wgsl"),
    },
    EffectDef {
        name: "Terraces",
        params: &[("Steps", 0.35), ("Height", 0.5), ("Tilt", 0.5), ("Sway", 0.5), ("Kick", 0.3)],
        look: "Cuts the picture into flat plates stacked like a contour model, a plate higher for every step in \
                brightness (of the brightest colour channel), each in the picture's own colours, seen from a camera \
                leaning back and swinging slowly from side to side, so bright parts stand out towards the viewer with \
                dark walls at their edges and hide what is behind them. Black stays on the floor; black beyond the \
                picture's edges. Steps 3 (0) to 24 plates; Height how high the brightest plate stands (0 flat); Tilt 0 \
                seen straight on, 1 from far below; Sway how far the camera swings (0 none); Kick how much higher the \
                plates jump on the beat (0 none).",
        about: "The picture as a stack of plates, brighter parts standing higher. *Tilt* looks along them.",
        wgsl: include_str!("effects/terraces.wgsl"),
    },
    // Pixel matrix: from the user's reference video (2026-12-16), version A of the "Pixel Matrix" design canvas
    EffectDef {
        name: "Pixel matrix",
        params: &[
            ("Cells", 0.25),
            ("Levels", 0.35),
            ("Depth", 0.6),
            ("Fall", 0.5),
            ("Blur", 0.8),
            ("Centre X", 0.5),
            ("Centre Y", 0.5),
            ("Colour", 0.0),
        ],
        look: "Replaces the picture with glowing square outlines on black: a grid of squares, its brightness cut into \
                steps, a line drawn only where the next square is on another step, so alike squares merge into blocks \
                and shapes get stepped outlines, as bright as the picture there. Behind that flat top grid, copies of \
                those outlines keep falling into depth toward a centre, shrinking and fading to black, each with a \
                smear behind it. Dark parts show only a faint grid. Cells 8 (0) to 120 squares down; Levels 2 (0) to \
                12 brightness steps, fewer merging more; Depth how far the copies fall (0 the flat grid alone); Fall \
                still (0), a new copy every 2 beats, every beat (0.5), every half beat or quarter beat (1); Blur sharp \
                copies (0) to a long smear; Centre X, Centre Y where they fall to; Colour 0 the picture's own colours \
                (white on grey), above a tint. Heavy on the GPU.",
        about: "Stepped square outlines whose copies keep falling into depth. *Fall* ties them to the beat. Heavy on the \
                GPU.",
        wgsl: include_str!("effects/pixel_matrix.wgsl"),
    },
    // named apart from the patch operator Transform: effects and operators share one name space there
    EffectDef {
        name: "Transform 2D",
        params: &[
            ("X", 0.5),
            ("Y", 0.5),
            ("Scale", 0.25),
            ("Rotate", 0.5),
            ("Width", 0.5),
            ("Height", 0.5),
            ("Anchor X", 0.5),
            ("Anchor Y", 0.5),
        ],
        look: "Moves, scales and turns the whole picture once, with nothing past its edges: the layers below show there \
                (black with none), so it places a clip as a picture in picture. The defaults change nothing. X and Y move it \
                by up to a whole frame (0.5 unmoved, 0 left or up, 1 right or down); Scale 0 is gone, 0.25 actual size, 0.5 \
                twice, 1 four times; Rotate 0.5 is straight, 0 and 1 half a turn either way, so a Saw LFO over all of it \
                spins without a jump; Width and Height stretch one side (0 gone, 0.5 as it is, 1 double); Anchor X, Anchor Y \
                the point it scales and turns about (0.5 the middle). Put it last in a chain: effects after it work inside \
                the area it left.",
        about: "Moves, scales and turns the picture; the layers below show round it. *Anchor X* and *Anchor Y* set the point \
                it turns about.",
        wgsl: include_str!("effects/transform_2d.wgsl"),
    },
    // The four text looks (user, 2026-12-29: enough control to reach from corporate to cheesy), each made for words
    // on black: a Text clip with one of them is a source of its own in the browser (`text_looks.rs` in the UI).
    // Defaults are the plain end, which can stay on screen for hours. Their glow is a Bloom after them.
    EffectDef {
        name: "Backdrop",
        params: &[
            ("Pattern", 0.125),
            ("Speed", 0.125),
            ("Amount", 0.75),
            ("Colour", 0.15),
            ("Second", 0.0),
            ("Ground", 0.0),
            ("Pulse", 0.0),
            ("Matte", 0.0),
        ],
        look: "Made for a Text clip: lays a moving ground behind the words, filling the frame, the picture's bright parts \
                staying on top. Pattern Glow (0, two soft pools of light drifting), Lines (0.4, thin waving lines), Burst \
                (0.6, streaks of light thrown out from the words, on black) or Dots (1, a grid of dots swelling in waves); \
                Speed a round every 8 bars (0), 4 bars, 2 bars or bar (1); Amount how strong the pattern is (0 the plain \
                ground); Colour and Second its two colours (own colours: the first and the last); Ground dark (0) to near \
                white (1), the words turning dark past 0.5; Pulse 0 the words stand still, 1 they jump, lean and shake on \
                each beat and the pattern flashes with them. Matte Words (0) for white words on black; for an Image clip's \
                see-through logo Logo (0.4, its own colours), On light (0.6, on a light ground, for a dark logo) or Lifted \
                (1, dark colours raised to show on black).",
        about: "Puts a moving ground behind the words. *Pattern* picks it; *Pulse* makes the words hit on the beat.",
        wgsl: include_str!("effects/backdrop.wgsl"),
    },
    EffectDef {
        name: "Surface",
        params: &[
            ("Colour", 0.15),
            ("Second", 0.5),
            ("Tint", 0.0),
            ("Sheen", 0.8),
            ("Every", 0.125),
            ("Chrome", 0.0),
            ("Flicker", 0.0),
            ("Span", 0.13),
            ("Matte", 0.0),
        ],
        look: "Made for a Text clip: paints the letters themselves, black round them. Tint 0 keeps the words' own colour, 1 \
                runs from Colour at the top to Second below (own colours: the first and the last); Sheen a slanted light \
                crossing the words, the rest a little darker (0 none); Every how often it crosses, every 8 bars (0), 4 bars, \
                2 bars or bar (1); Chrome turns them to metal with a hard horizon in the two colours; Flicker dips the light \
                at random like a faulty sign (0 steady); Span how much of the frame's height, round the middle, the colours \
                run over: match it to the text's size. For a neon sign put Bloom after it. Matte as Backdrop's.",
        about: "Lights the letters: a passing *Sheen*, two colours, *Chrome* or a sign's *Flicker*. Bloom after it makes neon.",
        wgsl: include_str!("effects/surface.wgsl"),
    },
    EffectDef {
        name: "Copies",
        params: &[
            ("Count", 0.1),
            ("Spread", 0.78),
            ("Angle", 0.25),
            ("Outline", 1.0),
            ("Fade", 0.45),
            ("Mirror", 1.0),
            ("Colour", 0.0),
            ("Rainbow", 0.0),
            ("Bounce", 0.0),
            ("Matte", 0.0),
        ],
        look: "Made for a Text clip: draws copies of the words behind them on black. Count 1 (0) to 14 copies; Spread how far \
                apart (0 on top of each other, 1 a quarter of the height each); Angle the way they go, 0 right, 0.25 down, \
                0.5 left, 0.75 up; Outline 1 thin outlines, 0 filled; Fade how fast they dim with distance (0 all alike); \
                Mirror 1 copies the other way too; Colour 0 the words' own colour, above a tint; Rainbow colours words and \
                copies round the wheel, turning every bar; Bounce moves the words up and down over two beats, the copies \
                late behind them. Matte as Backdrop's. Heavy on the GPU with many outlined copies.",
        about: "Draws copies behind the words. *Bounce* moves the words, the copies trailing late. Heavy on the GPU with many outlines.",
        wgsl: include_str!("effects/copies.wgsl"),
    },
    EffectDef {
        name: "Motion",
        params: &[
            ("Wave", 0.06),
            ("Length", 0.0),
            ("Speed", 0.125),
            ("Slices", 0.0),
            ("Shift", 0.3),
            ("Split", 0.0),
            ("Punch", 0.0),
            ("Ground", 0.3),
            ("Colour", 0.3),
            ("Matte", 0.0),
        ],
        look: "Made for a Text clip: moves the words themselves. Wave how far they ride up and down on a wave (0 still), \
                Length one long wave (0) to many short ones; Speed a round every 4 bars (0), 2 bars, bar or 2 beats (1); \
                Slices 1 (0, uncut) to 24 bands: up to 4 glide apart and back, from 5 they tear to new places every \
                half beat, a glitch; Shift how far slices go; Split red and blue parting on each beat; Punch a jump in \
                size on each beat; Ground a plain colour behind the words (0 black), Colour which; Matte as \
                Backdrop's.",
        about: "Moves the words. 2 to 4 *Slices* glide apart, 5 or more tear on the beat; *Shift* sets how far.",
        wgsl: include_str!("effects/motion.wgsl"),
    },
];

// a rename would silently draw it at full size again; one that keeps frames keeps them at full size
#[cfg(test)]
#[test]
fn the_half_size_effects_exist_and_keep_no_frames() {
    for name in HALF_SIZE {
        let def = EFFECTS.iter().find(|def| def.name == *name).unwrap_or_else(|| panic!("{name} is no effect"));
        assert!(def.memory() == Memory::None && !def.keys() && !def.fuses(), "{name} keeps frames, keys or is fused");
    }
}
