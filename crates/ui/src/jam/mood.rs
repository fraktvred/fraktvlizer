//! Light and Colour as a mood: the measured look of every generator, which effects brighten, darken, colour or
//! drain, and how a tile goes lighter or darker.

use super::*;

/// How far a Light of ±1 moves the tone of a tile at most; each tile takes 60 to 100 % of it, so
/// the eight still differ. Guesses until played: Brightness / contrast's Brightness is a gain (0.5
/// is ×1), Exposure's Amount lifts mid tones and leaves black and white where they are.
pub(crate) const LIGHT_GAIN: f32 = 0.3;

pub(crate) const LIGHT_EXPOSURE: f32 = 0.6;

/// A source's values that light more of the picture as they rise: more line, more lit cells. Thin
/// white line art barely changes under a gain (white clips, black stays), so these are how it gets
/// brighter. Not its Glow: Light is the look, not a halo round it.
pub(crate) const LIGHTER_UP: &[&str] = &["Width", "Thickness", "Density", "Fill", "Outline"];

pub(crate) const GAIN: &str = "Brightness / contrast";

/// The darkest Brightness (a gain, 0.5 is ×1) Light takes a look to, and lifts a darker one back to:
/// "Darker" picks one after another took a gain to 0 and every tile came out black (2026-11-17,
/// Autopilot's Breakdown nudges). A guess.
pub(crate) const DARKEST: f32 = 0.25;

pub(crate) const EXPOSURE: &str = "Exposure";

/// `effect`'s parameter `name` moved by `by`, kept in 0..1; padded first if it came from an older show.
pub(crate) fn nudge(effect: &mut Effect, name: &str, by: f32) -> Option<f32> {
    let def = EFFECTS.iter().find(|def| def.name == effect.kind)?;
    let at = def.params.iter().position(|(param, _)| *param == name)?;
    for (_, default) in def.params.iter().skip(effect.params.len()) {
        effect.params.push(Param::new(*default));
    }
    let param = &mut effect.params[at];
    if param.modulation.is_none() {
        param.value = (param.value + by).clamp(0.0, 1.0);
    }
    Some(param.value)
}

/// Take a tile that kept the live source brighter (`light` > 0) or darker than it is, relative to
/// the look it came from, so a pick after a pick keeps going the same way. A tile that brought
/// another source has its light in that source's own look (`Mood::fit`) and is not called. Two
/// levers: the source's lighting values (`LIGHTER_UP`), and the chain's tone (a Brightness /
/// contrast or Exposure already there moves, else one comes in: Exposure to brighten, since it
/// clips nothing, a gain below ×1 to darken). No glow (user, 2026-11-15: Light only changed the
/// tiles' bloom and glow); Bloom comes in only as a brighter effect an Effects tile picks. A tone
/// job taken by Invert or HDR boost is left alone. None at 0, and where nothing could move further.
pub(crate) fn lighten(clip: &mut Clip, light: f32, rng: &mut Rng) -> Option<String> {
    let def = varies(clip)?;
    let lifted = floor_gains(clip);
    if light == 0.0 {
        return lifted.then(|| "Brighter".into());
    }
    let push = light * (0.6 + 0.4 * rng.next());
    pad(clip, def);
    let before = clip.clone();
    for (param, (name, _)) in clip.params.iter_mut().zip(def.params) {
        if LIGHTER_UP.contains(name) && param.modulation.is_none() {
            param.value = (param.value + push * 0.25).clamp(0.0, 1.0);
        }
    }
    let find = |clip: &Clip, kind: &str| clip.effects.iter().position(|effect| effect.kind == kind);
    if let Some(at) = find(clip, GAIN) {
        nudge(&mut clip.effects[at], "Brightness", push * LIGHT_GAIN);
    } else if let Some(at) = find(clip, EXPOSURE) {
        // an Exposure lowered to nothing goes: the tile is as dark as Exposure can take it
        if nudge(&mut clip.effects[at], "Amount", push * LIGHT_EXPOSURE) == Some(0.0) {
            clip.effects.remove(at);
        }
    } else if clip.effects.iter().all(|effect| job(&effect.kind) != Job::Tone) {
        let mut tone = Effect::new(if push > 0.0 { EXPOSURE } else { GAIN })?;
        if push > 0.0 {
            nudge(&mut tone, "Amount", push * LIGHT_EXPOSURE - 0.5);
        } else {
            nudge(&mut tone, "Brightness", push * LIGHT_GAIN);
            // a darker look keeps its punch: a little more contrast, so it reads deep, not grey
            nudge(&mut tone, "Contrast", -push * 0.1);
        }
        insert(&mut clip.effects, tone);
    }
    floor_gains(clip);
    // a look already as bright or as dark as these levers take it says nothing
    if *clip != before { Some(if push > 0.0 { "Brighter" } else { "Darker" }.into()) } else { lifted.then(|| "Brighter".into()) }
}

/// Every steady Brightness / contrast gain below `DARKEST` raised to it; whether one was.
fn floor_gains(clip: &mut Clip) -> bool {
    let mut lifted = false;
    for effect in clip.effects.iter_mut().filter(|effect| effect.kind == GAIN) {
        if let Some(brightness) = effect.params.first_mut()
            && brightness.modulation.is_none()
            && brightness.value < DARKEST
        {
            brightness.value = DARKEST;
            lifted = true;
        }
    }
    lifted
}

// Light and Colour as a look (user, 2026-11-15: they should not only tint and tone the tiles, but
// bring tiles that have that look: bright stripes or a dark moody dive, a colourful fractal or a
// black and white pattern). Each steers every choice a tile makes, which source, which effect comes
// in or goes, how its values lean, and where the live source is the wrong sort of look other tiles
// change it too. The tint (`colour` / `drain`) and the tone (`lighten`) then finish the way.

/// What Light and Colour ask of the tiles, each -1..1, 0 as they come. Light is against the live
/// look (`from`, its source's light 0..1): up asks for looks brighter than the one playing, down
/// for darker ones (user, 2026-11-15: "comparatively brighter/darker based on their visual identity").
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mood {
    pub light: f32,
    pub colour: f32,
    pub from: f32,
    /// A colour scheme pulls the tiles (Colour from `scheme::SCHEME_WINS` up): no effect that colours on its own comes in.
    pub scheme: bool,
}

/// How hard a mood of 1 pulls a choice: a source of the look is about e^(2 * this) times likelier
/// than one of the opposite look. Guesses until played.
pub(crate) const MOOD_SOURCES: f32 = 2.5;

/// Light pulls the source harder: it is the whole of what Light does to a tile with a new source.
pub(crate) const MOOD_LIGHT: f32 = 4.0;

pub(crate) const MOOD_EFFECTS: f32 = 1.5;

/// Every generator's mean light and colour (0..1) at its defaults; colour with its Colour (or
/// Palette) at 1, so it is how much colour it can show. Measured 2026-11-15 by the engine's
/// ignored render test `measure_the_generators`; a new generator is middling until listed
/// (`every_generator_has_a_measured_look`).
pub(crate) const LOOKS: &[(&str, f32, f32)] = &[
    ("Solid", 1.0, 0.0),
    ("Gradient", 0.37, 0.779),
    ("Plasma", 0.502, 0.826),
    ("Rings", 0.156, 0.0),
    ("Grid", 0.082, 0.0),
    ("Checker", 0.5, 0.5),
    ("Bars", 0.5, 0.0),
    ("Noise flow", 0.455, 0.112),
    ("Tunnel", 0.047, 0.0),
    ("Cells", 0.176, 0.0),
    ("Truchet", 0.155, 0.0),
    ("Warp", 0.012, 0.0),
    ("Moire", 0.484, 0.0),
    ("Glitch", 0.184, 0.241),
    ("Hex", 0.111, 0.0),
    ("Spiral", 0.499, 0.0),
    ("Sphere spirals", 0.549, 0.549),
    ("LED wall", 0.035, 0.0),
    ("Ridges", 0.173, 0.0),
    ("Fractal", 0.189, 0.257),
    ("Tunnel frames", 0.078, 0.0),
    ("Tunnel bend", 0.066, 0.0),
    ("Tunnel dots", 0.059, 0.0),
    ("Tunnel lines", 0.176, 0.0),
    ("Corridor", 0.142, 0.0),
    ("Shapes", 0.09, 0.0),
    ("Wireframe", 0.017, 0.0),
    ("Starfield", 0.008, 0.0),
    ("Life", 0.221, 0.003),
    ("Metaballs", 0.181, 0.181),
    ("Chladni", 0.041, 0.0),
    ("Synapse", 0.006, 0.0),
    ("Julia", 0.044, 0.044),
    ("Mandelbox", 0.241, 0.304),
    ("Helix dive", 0.184, 0.165),
    ("Crystal dive", 0.159, 0.119),
    ("Reaction diffusion", 0.361, 0.456),
    ("Flow field", 0.183, 0.18),
    ("Swarm", 0.086, 0.08),
    ("Fluid", 0.055, 0.105),
    ("Mandelbrot dive", 0.32, 0.246),
    ("Nebula", 0.379, 0.307),
    ("Gyroid dive", 0.175, 0.175),
    ("Waves", 0.118, 0.118),
    ("Mountains", 0.075, 0.075),
    ("Spikes", 0.101, 0.069),
    ("Menger dive", 0.362, 0.347),
    ("Apollonian", 0.103, 0.102),
    ("Fold dive", 0.407, 0.402),
    ("Sine waves", 0.099, 0.099),
    ("Net", 0.279, 0.194),
    ("Panes", 0.288, 0.288),
    ("Strudel", 0.22, 0.44),
    ("Lattice dive", 0.131, 0.076),
    ("Pipe dive", 0.187, 0.067),
    ("Ring dive", 0.25, 0.25),
    ("Blob", 0.083, 0.012),
    ("Knot", 0.108, 0.049),
    ("Cubes", 0.228, 0.228),
    ("Clouds", 0.239, 0.212),
    ("Laser room", 0.059, 0.058),
    ("Strings", 0.289, 0.186),
    ("Drum", 0.109, 0.109),
    ("Interference", 0.091, 0.091),
    ("Field lines", 0.064, 0.064),
    ("Phyllotaxis", 0.128, 0.128),
    ("Contours", 0.083, 0.083),
    ("Tunnel truchet", 0.149, 0.149),
    ("Dot grid", 0.095, 0.095),
    ("Brian's Brain", 0.167, 0.102),
    ("Half moons", 0.499, 0.499),
    ("Sun cells", 0.285, 0.285),
    ("Ribbons", 0.499, 0.499),
    ("Woven", 0.128, 0.128),
    ("Pinwheel", 0.503, 0.503),
    ("Beads", 0.036, 0.036),
    ("Arcs", 0.017, 0.020),
    ("Scope", 0.035, 0.025),
    ("Aurora", 0.192, 0.135),
    ("Caustics", 0.162, 0.162),
    ("Block chase", 0.151, 0.151),
    ("Rim", 0.011, 0.011),
    ("Drift", 0.478, 0.478),
    ("Gears", 0.069, 0.069),
    ("Clovers", 0.077, 0.048),
    // black without a Kinect, as the measuring runs; Jam never offers it (`GeneratorDef::reads_depth`)
    ("Depth dust", 0.0, 0.0),
    ("Depth coral", 0.0, 0.0),
    ("Depth trails", 0.0, 0.0),
    ("Depth streaks", 0.0, 0.0),
    ("Depth chrome", 0.0, 0.0),
    ("Web", 0.157, 0.157),
    ("Chords", 0.055, 0.044),
    ("Facet tunnel", 0.250, 0.248),
    ("Columns", 0.353, 0.353),
    ("Tumblers", 0.108, 0.096),
    ("Louvres", 0.401, 0.403),
    ("Twisted bars", 0.356, 0.356),
    ("Chains", 0.118, 0.117),
    ("Chrome loop", 0.028, 0.029),
    ("Chrome ribbons", 0.101, 0.102),
    ("Glass halo", 0.054, 0.062),
];

/// Every generator's fine detail and motion at its defaults, as Jam's tiles are measured
/// (`engine::Look`). Measured 2026-11-17 by the engine's ignored render test
/// `measure_how_busy_the_generators_are`; a new generator is middling until listed
/// (`every_generator_has_a_measured_look`).
// measured numbers: Strudel's detail only looks like 1/π
#[allow(clippy::approx_constant)]
pub(crate) const BUSY: &[(&str, f32, f32)] = &[
    ("Solid", 0.000, 0.000),
    ("Gradient", 0.003, 0.009),
    ("Plasma", 0.012, 0.046),
    ("Rings", 0.090, 0.188),
    ("Grid", 0.129, 0.076),
    ("Checker", 0.044, 0.000),
    ("Bars", 0.049, 0.400),
    ("Noise flow", 0.016, 0.014),
    ("Tunnel", 0.027, 0.082),
    ("Cells", 0.120, 0.089),
    ("Truchet", 0.119, 0.079),
    ("Warp", 0.037, 0.012),
    ("Moire", 0.512, 0.143),
    ("Glitch", 0.074, 0.382),
    ("Hex", 0.103, 0.044),
    ("Spiral", 0.057, 0.119),
    ("Sphere spirals", 0.248, 0.133),
    ("LED wall", 0.036, 0.043),
    ("Ridges", 0.358, 0.070),
    ("Fractal", 0.229, 0.096),
    ("Tunnel frames", 0.055, 0.128),
    ("Tunnel bend", 0.044, 0.125),
    ("Tunnel dots", 0.037, 0.060),
    ("Tunnel lines", 0.084, 0.217),
    ("Corridor", 0.165, 0.142),
    ("Shapes", 0.006, 0.037),
    ("Wireframe", 0.020, 0.013),
    ("Starfield", 0.024, 0.009),
    ("Life", 0.073, 0.076),
    ("Metaballs", 0.012, 0.062),
    ("Chladni", 0.094, 0.040),
    ("Synapse", 0.016, 0.001),
    ("Julia", 0.056, 0.024),
    ("Mandelbox", 0.080, 0.093),
    ("Helix dive", 0.030, 0.129),
    ("Crystal dive", 0.045, 0.087),
    ("Reaction diffusion", 0.253, 0.018),
    ("Flow field", 0.210, 0.017),
    ("Swarm", 0.036, 0.038),
    ("Fluid", 0.006, 0.005),
    ("Mandelbrot dive", 0.084, 0.132),
    ("Nebula", 0.052, 0.063),
    ("Gyroid dive", 0.022, 0.076),
    ("Waves", 0.018, 0.041),
    ("Mountains", 0.028, 0.060),
    ("Spikes", 0.051, 0.086),
    ("Menger dive", 0.057, 0.083),
    ("Apollonian", 0.022, 0.042),
    ("Fold dive", 0.093, 0.130),
    ("Sine waves", 0.187, 0.132),
    ("Net", 0.138, 0.119),
    ("Panes", 0.062, 0.046),
    ("Strudel", 0.318, 0.167),
    ("Lattice dive", 0.057, 0.120),
    ("Pipe dive", 0.032, 0.076),
    ("Ring dive", 0.033, 0.229),
    ("Blob", 0.013, 0.024),
    ("Knot", 0.031, 0.026),
    ("Cubes", 0.029, 0.049),
    ("Clouds", 0.013, 0.016),
    ("Laser room", 0.026, 0.053),
    ("Strings", 0.120, 0.086),
    ("Drum", 0.161, 0.052),
    ("Interference", 0.240, 0.145),
    ("Field lines", 0.142, 0.073),
    ("Phyllotaxis", 0.154, 0.200),
    ("Contours", 0.216, 0.127),
    ("Tunnel truchet", 0.078, 0.165),
    ("Dot grid", 0.161, 0.030),
    ("Brian's Brain", 0.104, 0.123),
    ("Half moons", 0.120, 0.159),
    ("Sun cells", 0.175, 0.061),
    ("Ribbons", 0.357, 0.060),
    ("Woven", 0.340, 0.138),
    ("Pinwheel", 0.217, 0.044),
    ("Beads", 0.104, 0.057),
    ("Arcs", 0.003, 0.019),
    ("Scope", 0.078, 0.028),
    ("Aurora", 0.020, 0.014),
    ("Caustics", 0.183, 0.068),
    ("Block chase", 0.008, 0.040),
    ("Rim", 0.013, 0.007),
    ("Drift", 0.187, 0.000),
    ("Gears", 0.208, 0.030),
    ("Clovers", 0.029, 0.005),
    ("Depth dust", 0.0, 0.0),
    ("Depth coral", 0.0, 0.0),
    ("Depth trails", 0.0, 0.0),
    ("Depth streaks", 0.0, 0.0),
    ("Depth chrome", 0.0, 0.0),
    ("Web", 0.147, 0.047),
    ("Chords", 0.048, 0.025),
    ("Facet tunnel", 0.021, 0.155),
    ("Columns", 0.193, 0.207),
    ("Tumblers", 0.024, 0.047),
    ("Louvres", 0.121, 0.212),
    ("Twisted bars", 0.051, 0.073),
    ("Chains", 0.086, 0.130),
    ("Chrome loop", 0.024, 0.025),
    ("Chrome ribbons", 0.038, 0.052),
    ("Glass halo", 0.026, 0.006),
];

///How busy a generator is next to the others, 0 (the calmest) to 1: the mean of its rank by
/// detail and its rank by motion in `BUSY`; 0.5 for one not measured.
pub(crate) fn busy(name: &str) -> f32 {
    let Some((_, detail, motion)) = BUSY.iter().find(|(busy, ..)| *busy == name) else { return 0.5 };
    let below = |of: fn(&(&str, f32, f32)) -> f32, than: f32| BUSY.iter().filter(|row| of(row) < than).count() as f32;
    (below(|row| row.1, *detail) + below(|row| row.2, *motion)) / (2.0 * BUSY.len() as f32)
}

/// How hard a Breakdown's Source choice leans to calm generators: the calmest weighs e^3 (20×) the
/// busiest. A guess.
pub(crate) const CALM_PULL: f32 = 3.0;

/// Effects that light more of the picture (glows, trails, filling symmetries) and that darken it
/// (fewer copies on black, scan lines, outlines), by the same render test on Plasma and on Tunnel
/// lines, sorted by hand where an effect's defaults showed nothing.
pub(crate) const BRIGHTER: &[&str] = &[
    "Bloom",
    "Star flare",
    "Feedback",
    "Slit-scan",
    "Dilate",
    "Hex kaleido",
    "Mosh melt",
    "Trails",
    "Kaleido",
    "Droste",
    "Zoom rotate",
    "Mirror",
    "God rays",
];

pub(crate) const DARKER: &[&str] = &[
    "Clone",
    "Time clone",
    "Sphere",
    "Strobe",
    "CRT",
    "Venetian",
    "ASCII",
    "Cube tiles",
    "Time displace",
    "Displace",
    "Plane",
    "Nest",
    "Edges",
    "Halftone",
    "Film grain",
    "VHS",
    "Iris",
    // its black gaps between the dots: light -0.31 on Plasma, -0.11 on line art (`measure_the_generators`, 2026-11-24)
    "LED screen",
];

/// Effects that bring colour to a white look, and those that take a look to black and white.
pub(crate) const COLOURFUL: &[&str] = &["RGB split", "RGB delay", "Colourise", "Mosh melt", "Hue", "Thermal", "Chromatic aberration"];

pub(crate) const MONO: &[&str] = &["Threshold", "Edges", "Halftone", "ASCII", "Dither", "Noise mosh", "Mosh bleed"];

impl Mood {
    /// `light` and `colour` against a live look of `source`.
    pub fn new(light: f32, colour: f32, source: &str) -> Self {
        Self { light: light.clamp(-1.0, 1.0), colour: colour.clamp(-1.0, 1.0), from: Self::look(source).0, scheme: false }
    }

    pub(crate) fn strength(self) -> f32 {
        self.light.abs().max(self.colour.abs())
    }

    /// How far a Source choice may leave the vibe's lists and the folder for the mood's look, a
    /// strict tile (a vibe's first) less far. Light reaches further: its look is the source's.
    pub(crate) fn pull(self, strict: bool) -> f32 {
        let (light, colour) = if strict { (0.5, 0.3) } else { (0.8, 0.6) };
        (self.light.abs() * light).max(self.colour.abs() * colour)
    }

    /// A generator's look as light and colour 0..1, middling for one not measured. Square roots,
    /// since most looks are mostly black: a third lit is already a bright look.
    pub(crate) fn look(name: &str) -> (f32, f32) {
        (LOOKS.iter().find(|(look, _, _)| *look == name))
            .map_or((0.5, 0.5), |(_, light, colour)| ((light / 0.5).min(1.0).sqrt(), (colour / 0.5).min(1.0).sqrt()))
    }

    /// How well a look answers the mood, light and colour: up to 1 each at the end of its slider's
    /// way, below 0 against it. Light by how much brighter or darker than the live look it is: 0.4
    /// apart is all the way.
    pub(crate) fn fit(self, (light, colour): (f32, f32)) -> (f32, f32) {
        (self.light * ((light - self.from) * 2.5).clamp(-1.0, 1.0), self.colour * (2.0 * colour - 1.0))
    }

    pub(crate) fn source_weight(self, name: &str) -> f32 {
        let (light, colour) = self.fit(Self::look(name));
        (MOOD_LIGHT * light + MOOD_SOURCES * colour).exp()
    }

    /// How far `effect` goes the mood's way, -2..2.
    pub(crate) fn effect_fit(self, effect: &str) -> f32 {
        let sign = |up: &[&str], down: &[&str]| f32::from(u8::from(up.contains(&effect))) - f32::from(u8::from(down.contains(&effect)));
        self.light * sign(BRIGHTER, DARKER) + self.colour * sign(COLOURFUL, MONO)
    }

    pub(crate) fn effect_weight(self, effect: &str) -> f32 {
        (MOOD_EFFECTS * self.effect_fit(effect)).exp()
    }

    /// How likely a tile of another kind brings a new source too, for the mood's look. Light: as
    /// strong as the slider where there is room that way (nothing is brighter than Plasma, little
    /// darker than Starfield). Colour: where the live source is the wrong sort of look.
    pub(crate) fn gives_way(self, source: &str) -> f32 {
        let room = if self.light > 0.0 { 1.0 - self.from } else { self.from - 0.15 };
        let light = self.light.abs() * 0.9 * (room * 4.0).clamp(0.0, 1.0);
        let colour = Self::look(source).1;
        let colour = self.colour.abs() * ((1.0 - self.colour.signum() * (2.0 * colour - 1.0)) / 2.0).clamp(0.0, 1.0);
        light.max(colour)
    }
}
