//! The taste rules: each effect's job in a chain, what clashes with or erases a source, what shows nothing,
//! and which values may move and how.

use super::*;

/// The job an effect does in a chain. A chain holds one effect per job (two kaleidoscopes or two
/// glitches are clutter, not a look), and a new effect goes in at its job's place in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Job {
    /// symmetry, tiling, mapping onto a shape
    Structure,
    Warp,
    /// effects that read earlier frames or smear in time
    Time,
    /// brightness and contrast
    Tone,
    /// what colours the picture: a palette or a hue turn
    Colour,
    Texture,
    Glow,
    Glitch,
    Beat,
    /// marks drawn over the finished picture (a tracker's boxes, a scope's trace): after everything
    /// else in a chain, so nothing bends, tints or glitches them
    Overlay,
    /// an FFGL plugin, of which Jam knows nothing
    Other,
}

pub(crate) fn job(effect: &str) -> Job {
    match effect {
        "Mirror" | "Kaleido" | "Hex kaleido" | "Bendoscope" | "Tile" | "Tile spin" | "Slices" | "Clone" | "Time clone" | "Fold"
        | "Droste" | "Nest" | "Polar" | "Tunnel wrap" | "Cube tiles" | "Sphere" | "Plane" | "Kaleido tunnel" | "Twisted screens"
        | "Rollers" | "Pleats" | "Hall" | "Lattice" | "Terraces" => Job::Structure,
        "Bulge" | "Swirl" | "Ripple" | "Displace" | "Ring spin" | "Zoom rotate" | "Scroll" | "Skew" | "Reeded glass" | "Transform 2D" => {
            Job::Warp
        }
        "Feedback" | "Trails" | "Zoom blur" | "Spin blur" | "Slit-scan" | "Time displace" | "Hold" | "Delay" => Job::Time,
        "Brightness / contrast" | "Exposure" | "Invert" | "HDR boost" => Job::Tone,
        "Hue" | "Colourise" | "Thermal" | "Beat palette" | "Grade" => Job::Colour,
        "Threshold" | "Pixelate" | "LED screen" | "Halftone" | "CRT" | "Venetian" | "ASCII" | "Dither" | "Film grain" | "Oil paint"
        | "Edges" | "Dilate" | "Scanlines" | "Ridgelines" | "Ring scan" | "FM" | "Blur" | "Tilt-shift" | "Pin screen" | "Pixel matrix"
        | "Text backdrop" | "Text copies" | "Text motion" | "Text surface" => Job::Texture,
        "Bloom" | "Star flare" | "Neon" | "God rays" => Job::Glow,
        "RGB split"
        | "Slice glitch"
        | "Shatter"
        | "Signal loss"
        | "Compression"
        | "Chromatic aberration"
        | "Pixel sort"
        | "VHS"
        | "Interlace"
        | "Datamosh"
        | "Mosh melt"
        | "Mosh blocks"
        | "Mosh bleed"
        | "Noise mosh"
        | "Shifty"
        | "RGB delay"
        | "Movement"
        | "Inverted tiles" => Job::Glitch,
        "Strobe" | "Bump" | "Shake" | "Iris" => Job::Beat,
        "Scope trace" | "Track Sparks" | "Track Field" => Job::Overlay,
        _ => Job::Other,
    }
}

/// Effects that send the picture out grey (FM, unless its Channels are RGB): they go in before the
/// tone and colour, so a palette colours their lines instead of being greyed by them (user,
/// 2026-11-18: FM "looks much better colorized").
pub(crate) const GREYS: &[&str] = &["FM"];

/// Where `effect` goes in a chain: its job's place, a `GREYS` one before the tone.
pub(crate) fn place(effect: &str) -> Job {
    if GREYS.contains(&effect) { Job::Time } else { job(effect) }
}

/// Put `effect` in the chain at its job's place, the rest kept in their order.
pub(crate) fn insert(effects: &mut Vec<Effect>, effect: Effect) {
    let rank = place(&effect.kind);
    let at = effects.iter().position(|had| place(&had.kind) > rank).unwrap_or(effects.len());
    effects.insert(at, effect);
}

/// Sources that are already round a middle: a kaleidoscope or polar wrap of them is the centred
/// mandala cliché, and a tunnel wrap of a tunnel adds nothing.
/// Effects Jam never adds (user's marks, 2026-11-16): CRT blacks the frame's border and Signal loss
/// buries the look (the user asked for both gone); Bump, Interlace, Mosh bleed and Film grain show
/// too little to read as a change, and Shake reads as jarring. Strobe is the output's switch, not a
/// look's (user, 2026-11-22; `jam::STROBE`). Blur (2026-11-22) was made for patches and plain softening,
/// not asked of Jam; a soft copy of the live look reads as no change. Transform 2D (2026-12-28) places a clip by
/// hand: at rest it shows nothing, and moved it bares the frame's edges.
/// The Text effects (2026-12-29) take the picture for words on black: over a full one little of them shows.
/// A new effect is offered from the start, tried or not (user, 2026-11-24): only a reason like those above keeps
/// one out.
pub(crate) const NOT_OFFERED: &[&str] = &[
    "CRT",
    "Signal loss",
    "Bump",
    "Shake",
    "Interlace",
    "Mosh bleed",
    "Film grain",
    "Strobe",
    "Blur",
    "Transform 2D",
    "Text backdrop",
    "Text copies",
    "Text motion",
    "Text surface",
];

/// Effects whose vibe comes from what they are mixed with (source, other effects, colours), not
/// their own (user, 2026-11-18, of FM): every vibe offers them, and with no home to keep them they
/// are as free to go as the other energy's effects. The Track effects only mark what is bright in
/// whatever they are over (2026-11-18, not judged by the user), and Scope trace only draws its outlines (2026-11-19, the same).
pub(crate) const ANY_VIBE: &[&str] = &["FM", "Track Sparks", "Track Field", "Scope trace"];

/// Whether every vibe offers the effect `name` while no retag gave it a home: `ANY_VIBE`, and every
/// FFGL plugin (guess, 2026-12-04: nothing tells a plugin's energy before it is seen; a retag of its
/// tile gives it one, as it moves a built-in effect).
pub(crate) fn any_vibe(name: &str) -> bool {
    ANY_VIBE.contains(&name) || engine::ffgl::parse(name).is_some()
}

/// Effects that made the most liked tiles (user's marks, 2026-11-16): offered twice as often.
pub(crate) const FAVOURED: &[&str] = &["Thermal", "Halftone", "Pixel sort", "RGB delay", "ASCII"];

/// Sources that are a texture rather than a look: alone they are noise or flat stripes, "it needs
/// to be projected onto something" (user's marks, 2026-11-16). No Source tile brings one, and where
/// one is live an Effects tile first wraps it round a form (`SHAPING`).
pub(crate) const TEXTURES: &[&str] = &["Fractal", "Noise flow", "Sine waves", "Flow field", "LED wall"];

/// Effects that take a texture and give it a form: a tunnel, a ball, a mirrored wheel.
pub(crate) const SHAPING: &[&str] = &["Tunnel wrap", "Bendoscope", "Sphere", "Polar", "Kaleido", "Hex kaleido", "Droste"];

pub(crate) const RADIAL: &[&str] = &["Rings", "Spiral", "Strudel"];

pub(crate) const AROUND: &[&str] = &["Kaleido", "Hex kaleido", "Bendoscope", "Polar", "Tunnel wrap", "Droste", "Nest"];

/// Thin white lines and points, which coarse textures erase or leave as they were.
pub(crate) const THIN: &[&str] = &[
    "Grid",
    "Tunnel lines",
    "Tunnel frames",
    "Tunnel dots",
    "Wireframe",
    "Synapse",
    "Net",
    "Starfield",
    "LED wall",
    "Sine waves",
    "Strings",
    "Field lines",
    "Contours",
    "Scope",
    "Arcs",
    "Rim",
    "Gears",
    "Clovers",
];

pub(crate) const COARSE: &[&str] =
    &["Threshold", "Halftone", "Dither", "ASCII", "Pixelate", "Oil paint", "Edges", "Venetian", "Pin screen"];

/// Sources that already repeat a cell, and the effects that would only repeat it again.
pub(crate) const REPEATED: &[&str] = &["Grid", "Checker", "LED wall", "Hex", "Truchet", "Drift", "Gears", "Clovers"];

pub(crate) const REPEATS: &[&str] = &["Tile", "Tile spin", "Slices", "Clone", "Time clone", "Cube tiles", "Hall", "Lattice"];

/// Generators that are no look on their own, so no Source tile offers them.
pub(crate) const PLAIN: &[&str] = &["Solid", "Gradient"];

/// Whether `effect` on `source` repeats or erases what the source already does.
pub(crate) fn clashes(source: &str, effect: &str) -> bool {
    let radial = RADIAL.contains(&source) || (folder(source).is_some() && folder(source) == folder("Tunnel"));
    (radial && AROUND.contains(&effect))
        || (THIN.contains(&source) && COARSE.contains(&effect))
        || (REPEATED.contains(&source) && REPEATS.contains(&effect))
        || (source == "Glitch" && job(effect) == Job::Glitch)
}

/// Sources of hard black and white alone, and the effects that sort a picture into black and
/// white: on those they change nothing.
pub(crate) const HARD: &[&str] = &["Checker", "Bars"];

pub(crate) const FLAT: &[&str] = &["Threshold", "Dither"];

/// Effects that bring colour into a white picture.
pub(crate) const COLOURS: &[&str] = &["Colourise", "Thermal", "RGB split", "Chromatic aberration", "RGB delay"];

/// Whether a `GREYS` effect in the chain sends the source's colours out grey.
pub(crate) fn greyed(clip: &Clip) -> bool {
    clip.effects.iter().any(|effect| GREYS.contains(&effect.kind.as_str()))
}

/// Whether the look shows any colour: its source's Colour is up, or an effect brings some.
pub(crate) fn coloured(clip: &Clip) -> bool {
    let Some(def) = generator(clip) else { return true };
    let slider = def.params.iter().position(|(name, _)| matches!(*name, "Colour" | "Palette"));
    let own = match slider {
        Some(at) => clip.params.get(at).map_or(def.params[at].1 > 0.1, |param| param.modulation.is_some() || param.value > 0.1),
        None => def.takes_colours(),
    };
    (own && !greyed(clip)) || clip.effects.iter().any(|effect| COLOURS.contains(&effect.kind.as_str()))
}

/// Whether `effect` would show no change on `clip`: a hue turn of a white picture, a threshold of
/// one that is black and white already. Such a tile would look like the live one.
pub(crate) fn dead(clip: &Clip, effect: &str) -> bool {
    (effect == "Hue" && !coloured(clip)) || (HARD.contains(&clip.generator.as_str()) && FLAT.contains(&effect))
}

/// Whether an effect is part of the look's body, which a chain's length counts: not its tone,
/// colour or glow, which Colour and Light bring and move.
pub(crate) fn in_body(effect: &str) -> bool {
    !matches!(job(effect), Job::Tone | Job::Colour | Job::Glow)
}

/// The most effects a chain grows to with everything counted (three body effects, a tone, a colour); from
/// there an Effects tile may take a tone or glow off too (`change::effects_step`).
pub(crate) const LONGEST: usize = 5;

/// The most values a look has moving (one more when hot): past it a Motion tile swaps one
/// for another, so a long jam does not end with everything moving.
pub(crate) const MOST_MOVING: usize = 3;

/// `of` without what another tile already offered, unless that leaves nothing: eight tiles that
/// each bring something else.
pub(crate) fn unused<'a>(of: Vec<&'a str>, used: &[&str]) -> Vec<&'a str> {
    let fresh: Vec<&str> = of.iter().copied().filter(|name| !used.contains(name)).collect();
    if fresh.is_empty() { of } else { fresh }
}

/// What a modulation does to a parameter: a hit with the drums, a slow drift, or a cut to another
/// step every few bars.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Move {
    Hit,
    Drift,
    Step,
}

/// Whether a parameter named `name` suits `how`. Colour never hits on the drums (a palette that
/// flickers with the kick is the cheap version); time and seed values never move at all.
pub(crate) fn suits(how: Move, name: &str) -> bool {
    match how {
        Move::Hit => matches!(
            name,
            "Size"
                | "Width"
                | "Scale"
                | "Glow"
                | "Flash"
                | "Zoom"
                | "Thickness"
                | "Density"
                | "Pop"
                | "Spark"
                | "Amount"
                | "Level"
                | "Fill"
                | "Length"
                | "Depth"
                | "Height"
                | "Pull"
                | "Force"
                | "Streak"
                | "Shimmer"
                | "Scatter"
                | "Outline"
                | "Trail"
                | "Rough"
        ),
        Move::Drift => matches!(
            name,
            "Twist"
                | "Bend"
                | "Lift"
                | "Turn"
                | "Turn X"
                | "Turn Y"
                | "Turn Z"
                | "Stagger"
                | "Fan"
                | "Shift"
                | "Tilt"
                | "Angle"
                | "Spin"
                | "Morph"
                | "Hue"
                | "Colour"
                | "Palette"
                | "Drift"
                | "Lean"
                | "X"
                | "Y"
                | "Form X"
                | "Form Y"
                | "Frequency"
                | "Detail"
                | "Saturation"
                | "Rotate"
                | "Spiral"
        ),
        Move::Step => matches!(
            name,
            "Sides"
                | "Shape"
                | "Shapes"
                | "Count"
                | "Pattern"
                | "Set"
                | "Modes"
                | "Arms"
                | "Bands"
                | "Rows"
                | "Columns"
                | "Lines"
                | "Divisions"
                | "Strands"
                | "Nodes"
                | "Fold"
                | "Mirror"
                | "Flip"
                | "Split"
                | "Segments"
                | "Tiles"
                | "Shards"
                | "Slices"
                | "Slats"
                | "Folds"
                | "Copies"
        ),
    }
}

/// Parameters no modulation should move: the generator's own kick response, beat rates (a moving
/// rate jumps the motion) and seeds.
pub(crate) fn never_moves(name: &str) -> bool {
    matches!(name, "Kick" | "Seed" | "Reseed" | "Speed" | "Rate" | "Step" | "Change")
}

/// Whether value `index` of the generator or effect `owner` jumps from step to step (the engine reads
/// it in whole steps, `Reading::Steps`, and does not glide between them): a modulation on it cuts the
/// picture to another look on every step. The user's log (2026-12-04) had Helix dive's Strands, Synapse's
/// Nodes, Brian's Brain's Cells and Mandelbrot dive's Point voted down 5 to 15 times as often as a tile is.
pub(crate) fn jumps(owner: &str, index: usize) -> bool {
    let (reading, glides) = match GENERATORS.iter().find(|def| def.name == owner) {
        Some(def) => (def.reading(index), def.glides(index)),
        None => match EFFECTS.iter().find(|def| def.name == owner) {
            Some(def) => (def.reading(index), def.glides(index)),
            None => return crate::plugins::jumps(owner, index),
        },
    };
    matches!(reading, engine::Reading::Steps(_)) && !glides
}
