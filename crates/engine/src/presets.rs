//! The presets a 3D source's children are (`Child::kind`, by name): what each is, its values and how
//! they read. Shows store presets by name and values by position: renaming one orphans saved
//! children, and a new value only ever goes on the end. Every value is 0..1, Amount 0 changes
//! nothing, Colour 0 is white (vivid above), time is counted in beats (`EVERY`).

use crate::{Reading, Steps};

/// What a preset does to the object, which also says how many of it an object may have.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PresetKind {
    /// Moves the whole object.
    #[default]
    Animate,
    /// Changes the shape.
    Deform,
    /// Multiplies the object; rows below act on the whole set.
    Clone,
    /// How the object is drawn; one at a time, none = solid white.
    Surface,
    /// What lights it; one at a time, none = Studio.
    Light,
    /// Motion baked into an imported file; comes with the import, not from the drawer.
    Clip,
    /// One of the app's effects (`POST`) on the drawn object's picture, before the clip's own
    /// effects; Post rows run top to bottom among themselves.
    Post,
}

impl PresetKind {
    pub const ALL: [PresetKind; 6] =
        [PresetKind::Animate, PresetKind::Deform, PresetKind::Clone, PresetKind::Surface, PresetKind::Light, PresetKind::Post];

    pub fn name(self) -> &'static str {
        match self {
            PresetKind::Animate => "Animate",
            PresetKind::Deform => "Deform",
            PresetKind::Clone => "Clone",
            PresetKind::Surface => "Surface",
            PresetKind::Light => "Light",
            PresetKind::Clip => "Clip",
            PresetKind::Post => "Post-Processing",
        }
    }

    /// `name` where room is tight (the drawer's tabs, the tree's kind column).
    pub fn short(self) -> &'static str {
        match self {
            PresetKind::Post => "Post",
            _ => self.name(),
        }
    }

    /// Surface and Light are one each: a new one takes the old one's place, and where it sits in
    /// the tree changes nothing.
    pub fn one_only(self) -> bool {
        matches!(self, PresetKind::Surface | PresetKind::Light)
    }
}

pub struct PresetDef {
    pub name: &'static str,
    pub kind: PresetKind,
    /// Its values in order, with their defaults.
    pub params: &'static [(&'static str, f32)],
    /// For people, in the Info View: every `*Name*` is one of its values.
    pub about: &'static str,
    /// For the Agent: what it looks like.
    pub look: &'static str,
}

/// Every's steps: 1 beat to 8 bars, the bar `beats_per_bar()` beats (`every_beats`).
pub const EVERY_STEPS: Steps = Steps::names(&["1 beat", "2 beats", "1 bar", "2 bars", "4 bars", "8 bars"]);

/// The three axes a turn or a twist goes round, by Axis.
pub const AXES: Steps = Steps::names(&["Up", "Across", "Toward"]);

/// Stutter's Step: how long each held position lasts.
pub const STUTTER_STEPS: Steps = Steps::names(&["1/8 beat", "1/4 beat", "1/2 beat", "1 beat"]);

/// Stutter's Step in beats.
pub fn stutter_beats(value: f32) -> f32 {
    [0.125, 0.25, 0.5, 1.0][STUTTER_STEPS.index(value)]
}

/// Which of a file's animations a Clip plays, 1 to 16.
pub const WHICH: Steps = Steps::round(15.0, 1.0, 1.0);

/// Toon's Bands, 2 to 6.
pub const BANDS: Steps = Steps::round(4.0, 2.0, 1.0);

/// Voxels' Build: how many bars a build takes, or Off.
pub const BUILD_STEPS: Steps = Steps::names(&["Off", "1 bar", "2 bars", "4 bars", "8 bars"]);

/// Voxels' Build in beats, None when Off.
pub fn build_beats(value: f32) -> Option<f32> {
    let bars = [0.0, 1.0, 2.0, 4.0, 8.0][BUILD_STEPS.index(value)];
    (bars > 0.0).then(|| bars * crate::beats_per_bar())
}

/// A cloner's copies, 2 to 16 (a Grid's along each row and column).
pub const COUNT: Steps = Steps::round(14.0, 2.0, 1.0);

/// A Grid's layers, 1 to 4.
pub const LAYERS: Steps = Steps::round(3.0, 1.0, 1.0);

/// Every's length in beats.
pub fn every_beats(value: f32) -> f32 {
    let beats = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0][EVERY_STEPS.index(value)];
    // a bar of 4 is `beats_per_bar()` beats, as `in_bars` says in WGSL
    if beats >= 4.0 { beats * 0.25 * crate::beats_per_bar() } else { beats }
}

/// Spin's Back as the warp `spin_angle` takes: 0 for none (Back 0, a steady turn), else c, the
/// square root of its speed past the back over its speed facing the camera. The speed by angle θ
/// (0 facing) is `1 + (r - 1)(1 - cos θ) / 2`; its time integrates to `atan(√r tan(θ / 2))`, so the
/// back half (90° to 270°, where a logo reads mirrored) takes `1 - 2 atan(√r) / π` of the turn, which
/// Back sets from 0.5 down to 0.05 (user, 2026-11-25): √r = cot(π share / 2).
pub fn spin_hurry(back: f32) -> f32 {
    if back.is_nan() || back <= 0.0 {
        return 0.0;
    }
    let share = 0.5 - 0.45 * back.min(1.0);
    1.0 / (std::f32::consts::FRAC_PI_2 * share).tan()
}

/// The angle a Spin shows at `steady` radians of an even turn, warped by `spin_hurry`'s c: slowest
/// facing the camera, quickest past its back, one whole turn as the steady one makes one, the front at
/// whole turns. The closed form of the curve's inverse: θ = 2 atan2(sin(u / 2), c cos(u / 2)). The
/// mesh shader does the same (`OP_SPIN` in `three/chain.rs`), after a Trail's or Offset's shift; this
/// twin is for the tests.
#[cfg(test)]
pub fn spin_angle(steady: f32, hurry: f32) -> f32 {
    if hurry > 0.0 { 2.0 * (steady * 0.5).sin().atan2(hurry * (steady * 0.5).cos()) } else { steady }
}

/// How fast a Spin with a Back is pulled toward the beat (a share of the way a beat, as 1 - e^(-k)):
/// a tap or a modulated Amount drifts back in a few bars rather than jumping (guess).
const SPIN_PULL: f64 = 0.5;

/// A Spin's turns so far moved on from `beat - step` to `beat` at `per_cycle` turns an `every` beats.
/// With a Back (`hurried`) the turns are pulled toward the place within this Every, so the front
/// faces the camera on each Every's start at Amount 0.5 (the steady turn without one is not locked
/// to the bar: user, 2026-11-19). The target is never the whole beat count × the rate: hours in, a
/// modulated Amount or Every moved that by many turns a frame and the object jittered. The pull
/// weakens with the speed below a turn an Every, so Amount 0 holds still.
pub fn spin_turns(turns: f64, step: f32, beat: f32, per_cycle: f32, every: f32, hurried: bool) -> f64 {
    let turns = (turns + (step * per_cycle / every) as f64).rem_euclid(4096.0);
    if !hurried {
        return turns;
    }
    let into = beat.rem_euclid(every) as f64 / every as f64;
    let target = (into * per_cycle as f64).rem_euclid(1.0);
    let mut off = (target - turns).rem_euclid(1.0);
    if off > 0.5 {
        off -= 1.0;
    }
    let pull = (1.0 - (-(step as f64) * SPIN_PULL).exp()) * (per_cycle as f64).clamp(0.0, 1.0);
    (turns + off * pull).rem_euclid(4096.0)
}

pub const PRESETS: &[PresetDef] = &[
    PresetDef {
        name: "Spin",
        kind: PresetKind::Animate,
        params: &[("Every", 0.4), ("Amount", 0.5), ("Axis", 0.0), ("Back", 0.0)],
        about: "Turns round its *Axis*: a full turn per *Every* at *Amount* 50, twice as fast at 100. *Back* hurries it past \
                its back.",
        look: "The object turns round one axis, steadily or (with Back) lingering face-on and whipping past its back, \
               face-on at each Every's start; under a cloner each copy turns on its own.",
    },
    PresetDef {
        name: "Clip",
        kind: PresetKind::Clip,
        params: &[("Loop", 0.6), ("Start", 0.0), ("Which", 0.0)],
        about: "Plays the file's own motion, looping in time with the music. Moves parts whole: bones are not played yet.",
        look: "The imported model moving as its file animates it, looping in time with the music.",
    },
    PresetDef {
        name: "Pulse",
        kind: PresetKind::Animate,
        params: &[("Every", 0.0), ("Amount", 0.5), ("Decay", 0.5), ("Stretch", 0.0), ("Axis", 0.0)],
        about: "Jumps bigger on the beat and eases back to its size, like a heartbeat.",
        look: "The object swells on each beat and shrinks back, like a heartbeat.",
    },
    PresetDef {
        name: "Orbit",
        kind: PresetKind::Animate,
        // Radius 0.8: full Radius went from 1.5 to 0.9 of the object's size (2026-11-20, it left the frame),
        // so a new Orbit goes about as far as one did before (0.72 against 0.75)
        params: &[("Every", 0.6), ("Radius", 0.8), ("Tilt", 0.3), ("Figure", 0.0)],
        about: "Travels round a circle about where it stands, always facing the same way. Still at *Radius* 0.",
        look: "The object circles round the middle without turning, coming nearer and going away as it goes round.",
    },
    PresetDef {
        name: "Wobble",
        kind: PresetKind::Animate,
        params: &[("Every", 0.2), ("Amount", 0.5), ("Axis", 1.0)],
        about: "Leans to one side and back to the other round its *Axis*, smoothly, once every *Every*, as far as *Amount*; never \
                a full turn.",
        look: "The object rocks from side to side like a metronome.",
    },
    PresetDef {
        name: "Breathe",
        kind: PresetKind::Animate,
        params: &[("Every", 0.6), ("Amount", 0.5)],
        about: "Grows and shrinks slowly and evenly, once every *Every*, by *Amount*, with no accent on the beat.",
        look: "The object slowly swells and shrinks, like breathing.",
    },
    PresetDef {
        name: "Twist",
        kind: PresetKind::Deform,
        // Axis starts Across (user, 2026-11-20): round Up a Cylinder, Torus or Cone is the same shape twisted
        params: &[("Amount", 0.5), ("Axis", 0.5), ("Falloff", 0.0), ("Centre", 0.5)],
        about: "Wrings one end against the other round its *Axis*, like a towel. A body round about its *Axis* hides it, a \
                Sphere about any.",
        look: "The shape is wrung like a towel along one axis; after a cloner it twists the whole set.",
    },
    PresetDef {
        name: "Explode",
        kind: PresetKind::Deform,
        params: &[("Amount", 0.3), ("Tumble", 0.5), ("Chaos", 0.3), ("Gravity", 0.0)],
        about: "Blows the faces apart into loose turning shards. Heavy on the GPU on big meshes and many copies.",
        look: "The object's faces are blown outward into loose turning shards round where it was.",
    },
    PresetDef {
        name: "Bend",
        kind: PresetKind::Deform,
        params: &[("Amount", 0.5), ("Axis", 0.0), ("Centre", 0.5)],
        about: "Curves the object along its *Axis* into an arc round *Centre*: a quarter circle at *Amount* 50, a half at 100.",
        look: "The shape is bent like a banana along one axis; straight parts become an arc.",
    },
    PresetDef {
        name: "Noise",
        kind: PresetKind::Deform,
        params: &[("Amount", 0.4), ("Scale", 0.4), ("Every", 0.6)],
        about: "The surface ripples with lumps like soft clay, slowly drifting round and back to where they were.",
        look: "The surface is lumpy and wavy like soft clay, the lumps slowly drifting.",
    },
    PresetDef {
        name: "Melt",
        kind: PresetKind::Deform,
        params: &[("Amount", 0.4), ("Spread", 0.5)],
        about: "Sags downward, the top furthest, by *Amount*, and pools flat on the floor at 100; *Spread* is how far the pool \
                runs out.",
        look: "The object slumps down like melting wax, wide and flat at the bottom.",
    },
    PresetDef {
        name: "Squeeze",
        kind: PresetKind::Deform,
        params: &[("Amount", 0.5), ("Axis", 0.0), ("Centre", 0.5)],
        about: "Pinches the object thin round *Centre* along its *Axis*, by *Amount*, leaving both ends full size.",
        look: "The shape is pinched in at a waist like an hourglass.",
    },
    PresetDef {
        name: "Taper",
        kind: PresetKind::Deform,
        params: &[("Amount", 0.5), ("Axis", 0.0)],
        about: "Narrows toward one end of its *Axis*, by *Amount*: down to a point at 100.",
        look: "The shape gets thinner toward one end, like a spike or a cone.",
    },
    PresetDef {
        name: "Ring",
        kind: PresetKind::Clone,
        params: &[("Count", 4.0 / 14.0), ("Radius", 0.5), ("Turn", 0.0), ("Offset", 0.0), ("Rise", 0.0), ("Shrink", 0.0)],
        about: "Copies stand evenly round a circle, facing outward. Rows below act on the whole ring.",
        look: "Copies of the object stand evenly round a circle, each facing out; rows below act on the whole ring.",
    },
    PresetDef {
        name: "Grid",
        kind: PresetKind::Clone,
        params: &[("Count", 1.0 / 14.0), ("Spacing", 0.3), ("Depth", 0.0), ("Offset", 0.0)],
        about: "Copies in rows and columns like a wall of tiles. Rows below act on the whole grid.",
        look: "Copies of the object in rows and columns like a wall of tiles; rows below act on the whole grid.",
    },
    PresetDef {
        name: "Scatter",
        kind: PresetKind::Clone,
        params: &[("Count", 6.0 / 14.0), ("Spread", 0.7), ("Seed", 0.0), ("Offset", 0.0)],
        about: "Copies strewn at random places and turns through a cloud. Heavy on the GPU at a high *Count* on big meshes.",
        look: "Copies of the object strewn at random angles through a cloud; rows below act on the whole cloud.",
    },
    PresetDef {
        name: "Trail",
        kind: PresetKind::Clone,
        // Gap 0.5, a beat (user, 2026-11-20: at 0.1 the ghosts under a slow Orbit merged into one smear)
        params: &[("Count", 4.0 / 14.0), ("Gap", 0.5), ("Fade", 0.7), ("Offset", 0.0), ("Shrink", 0.0), ("Rise", 0.5)],
        about: "Fading ghost copies where the object just was; shows only under an Animate row. Heavy on the GPU at a high \
                *Count*.",
        look: "The moving object followed by fading ghost copies of itself where it just was, like a motion trail.",
    },
    PresetDef {
        name: "Wireframe",
        kind: PresetKind::Surface,
        params: &[("Line", 0.3), ("Colour", 0.0), ("Dash", 0.0), ("Every", 0.0), ("Depth", 0.0)],
        about: "Only the edges, as thin see-through lines. The Light lights them as it would faces.",
        look: "White see-through lines on black where the object's edges are, lit by the Light (dark where it leaves the \
               object dark); no faces.",
    },
    PresetDef {
        name: "Chrome",
        kind: PresetKind::Surface,
        params: &[("Rough", 0.2), ("Colour", 0.0), ("Sheen", 0.0)],
        about: "Mirror metal reflecting the Light preset, never the layers below.",
        look: "A shiny silver object with bright reflected highlights and a darker horizon.",
    },
    PresetDef {
        name: "Particles",
        kind: PresetKind::Surface,
        params: &[("Count", 0.4), ("Size", 0.2), ("Glow", 0.4), ("Colour", 0.0), ("Shed", 0.0)],
        about: "The surface as a cloud of twinkling, glowing dots, dense where the light hits. Heavy on the GPU at a high \
                *Count*.",
        look: "The object's form drawn as a cloud of small glowing white dots, thinner in its shade, on black.",
    },
    PresetDef {
        name: "Points",
        kind: PresetKind::Surface,
        params: &[("Size", 0.4), ("Colour", 0.0), ("Density", 0.5)],
        about: "Dots spread evenly over the surface, brighter where the light falls. Heavy on the GPU at a big *Size* and \
                high *Density*.",
        look: "The object as a see-through cloud of small white dots spread evenly over its surface, on black.",
    },
    PresetDef {
        name: "Toon",
        kind: PresetKind::Surface,
        params: &[("Bands", 0.25), ("Outline", 0.4), ("Colour", 0.0), ("Ink", 0.0)],
        about: "Flat bands of light and shade with a dark outline, as in a cartoon.",
        look: "A cartoon-like object in a few flat steps of white to grey, with a black outline round its silhouette.",
    },
    PresetDef {
        name: "Hologram",
        kind: PresetKind::Surface,
        params: &[("Lines", 0.4), ("Every", 0.4), ("Colour", 0.0), ("Glitch", 0.0)],
        about: "See-through scan lines drifting up the object, brighter toward its edge.",
        look: "A see-through ghost of the object made of thin horizontal lines moving upward, brightest round its outline.",
    },
    PresetDef {
        name: "Studio",
        kind: PresetKind::Light,
        params: &[("Strength", 0.7), ("Turn", 0.5), ("Colour", 0.0)],
        about: "Soft light from the front left with a gentle fill: shows the shape and nothing more.",
        look: "A plain white object lit softly from the front left.",
    },
    PresetDef {
        name: "Neon rim",
        kind: PresetKind::Light,
        params: &[("Strength", 0.7), ("Width", 0.4), ("Colour", 0.0)],
        about: "Dark from the front, a bright edge of light from behind, *Width* wide and *Strength* bright. *Colour* 0 is white.",
        look: "A nearly black object with a glowing outline round its edge.",
    },
    PresetDef {
        name: "Beads",
        kind: PresetKind::Surface,
        params: &[("Cover", 0.35), ("Size", 0.3), ("Drift", 0.5), ("Colour", 0.0), ("Spacing", 0.15), ("Solid", 1.0)],
        about: "Small balls on a patch of the surface, shrinking to nothing at its border. Heavy on the GPU.",
        look: "A white object with a patch of small shiny white balls packed on part of its surface, the patch slowly moving.",
    },
    PresetDef {
        name: "Voxels",
        kind: PresetKind::Surface,
        params: &[("Size", 0.15), ("Gap", 0.2), ("Colour", 0.0), ("Build", 0.0)],
        about: "The object rebuilt from cubes on a grid, like a low-resolution scan. Heavy on the GPU.",
        look: "The object made of white cubes on a grid, blocky like a 3D pixel scan, with small gaps between the cubes.",
    },
    PresetDef {
        name: "Strobe",
        kind: PresetKind::Light,
        params: &[("Every", 0.0), ("Length", 0.3), ("Strength", 0.8), ("Colour", 0.0)],
        about: "Flashes from the front on the beat, dark between. Held to 3 flashes a second: a fast tempo slows *Every*.",
        look: "A dark object that flashes white on the beat and goes black between flashes.",
    },
    PresetDef {
        name: "Backlit",
        kind: PresetKind::Light,
        params: &[("Strength", 0.7), ("Spread", 0.4), ("Colour", 0.0)],
        about: "A silhouette against light from behind: the front stays dark, the light wraps round its edge.",
        look: "A black silhouette of the object with a soft white glow round its edge, brightest along the top.",
    },
    PresetDef {
        name: "Beam",
        kind: PresetKind::Light,
        params: &[("Every", 0.4), ("Width", 0.3), ("Strength", 0.8), ("Colour", 0.0)],
        about: "A narrow spot sweeping across the object from left to right; the rest stays dark.",
        look: "A dark object with one bright spot of light sliding across it from left to right.",
    },
    PresetDef {
        name: "Wave",
        kind: PresetKind::Deform,
        params: &[("Amount", 0.5), ("Every", 0.2), ("Width", 0.4), ("Axis", 0.0)],
        about: "A band sweeps along the object on the beat, pushing the surface out as it passes. Best on particles.",
        look: "A swelling ring travels along the object from bottom to top, the surface bulging out where it passes and \
               rippling flat behind it; best on particles.",
    },
    PresetDef {
        name: "Turbulence",
        kind: PresetKind::Deform,
        params: &[("Amount", 0.4), ("Scale", 0.4), ("Every", 0.6)],
        about: "The surface is carried in swirling eddies like smoke in wind. Heavy on the GPU on big meshes.",
        look: "The object's surface twisted into curling, flowing swirls like smoke; on particles the dots stream in eddies.",
    },
    PresetDef {
        name: "Roll",
        kind: PresetKind::Animate,
        params: &[("Every", 0.2), ("Glide", 0.3)],
        about: "Tips over by a quarter turn on the beat like a rolling die, each time another way, never back.",
        look: "The object tumbles by right-angle steps on the beat, like a die rolling over, each time another way.",
    },
    PresetDef {
        name: "Duo",
        kind: PresetKind::Light,
        params: &[("Every", 0.6), ("Strength", 0.7), ("Colour", 0.0), ("Second", 0.4)],
        about: "Two lights of different colours from opposite sides, circling the object and trading sides halfway.",
        look: "An object lit from the left and right by two lights of different colours (white and magenta at first) that \
               slowly circle round it and trade sides.",
    },
    // Tumble, Stutter and Shake in place of Bounce (user, 2026-11-20: Bounce was too silly)
    PresetDef {
        name: "Tumble",
        kind: PresetKind::Animate,
        params: &[("Every", 0.8), ("Amount", 0.4)],
        about: "Turns slowly round an axis that keeps wandering, so it rolls over every way and never repeats.",
        look: "The object turns slowly and keeps changing the way it turns, rolling over in every direction like a sculpture \
               drifting in space.",
    },
    PresetDef {
        name: "Stutter",
        kind: PresetKind::Animate,
        params: &[("Step", 1.0 / 3.0), ("Amount", 1.0)],
        about: "Moves the rows above it in steps, like a low frame rate locked to the tempo. Needs moving rows above it.",
        look: "The animation above it jerks from pose to pose on the beat grid instead of moving smoothly, like a stop-motion \
               loop.",
    },
    PresetDef {
        name: "Shake",
        kind: PresetKind::Animate,
        params: &[("Every", 0.0), ("Amount", 0.5), ("Decay", 0.5)],
        about: "A short tight tremor on the beat, every *Every*, as hard as *Amount*, dying away as quickly as *Decay* says; \
                still between hits.",
        look: "The object judders hard for a moment on each beat and settles, as if hit.",
    },
    // Burst, Slices, Tunnel, Mirrors and Dissolve (user, 2026-11-20, from a feature review; values guesses, untried)
    PresetDef {
        name: "Burst",
        kind: PresetKind::Deform,
        params: &[("Every", 0.2), ("Amount", 0.5), ("Tumble", 0.5), ("Decay", 0.3), ("Gravity", 0.0)],
        about: "Faces fly apart on the beat and come back together before the next. Heavy on the GPU on big meshes and many \
                copies.",
        look: "The object shatters into shards on the beat and pulls itself back together, again and again.",
    },
    PresetDef {
        name: "Slices",
        kind: PresetKind::Deform,
        params: &[("Amount", 0.4), ("Axis", 0.0), ("Count", 4.0 / 28.0), ("Every", 0.0)],
        about: "Cuts the object into slabs that jump sideways out of line on the beat, like a glitched picture.",
        look: "The object is sliced into bands that jump sideways out of line on the beat, like a glitched picture.",
    },
    PresetDef {
        name: "Tunnel",
        kind: PresetKind::Clone,
        params: &[("Count", 10.0 / 14.0), ("Every", 0.0), ("Radius", 0.5), ("Offset", 0.0)],
        about: "Copies on a spiral running far into the distance, flowing toward you. Heavy on the GPU at a high *Count* on \
                big meshes.",
        look: "Copies of the object lining the walls of a spiral tunnel that stretches far into the depth, flowing toward \
               the viewer and past the edges of the picture.",
    },
    PresetDef {
        name: "Mirrors",
        kind: PresetKind::Clone,
        // Gap 0.45 (user, 2026-11-20: at 0.3 the four copies touched in a 2 × 2 block, not a star)
        params: &[("Count", 1.0 / 3.0), ("Gap", 0.45), ("Turn", 0.0), ("Offset", 0.0)],
        about: "Copies round the middle, every other one mirrored, like a kaleidoscope.",
        look: "The object repeated round a centre, each second copy its mirror image, making a symmetric star or mandala.",
    },
    PresetDef {
        name: "Dissolve",
        kind: PresetKind::Surface,
        params: &[("Amount", 0.4), ("Scale", 0.4), ("Edge", 0.4), ("Colour", 0.0), ("Drift", 0.0)],
        about: "Eats the object away in holes, each with a glowing rim.",
        look: "A solid object with ragged holes burnt through it, each hole's edge glowing.",
    },
    PresetDef {
        name: "X-ray",
        kind: PresetKind::Surface,
        params: &[("Edge", 0.5), ("Fill", 0.1), ("Colour", 0.0)],
        about: "See-through, glowing where the surface turns away from you, so every fold and inner part shows through.",
        look: "A see-through ghost of the object: bright glowing outlines and folds, faint faces, inner parts showing through, on black.",
    },
    PresetDef {
        name: "Ripple",
        kind: PresetKind::Deform,
        params: &[("Amount", 0.4), ("Frequency", 0.4), ("Twist", 0.4), ("Every", 0.6)],
        about: "Stacked waves push the surface out and in like rippling liquid. Best on a Sphere.",
        look: "The surface rises and falls in stacked horizontal waves like rippling liquid, the bands swirling round the object \
               and drifting.",
    },
    PresetDef {
        name: "Iridescent",
        kind: PresetKind::Surface,
        // Mesh 0.7 (user, 2026-11-20: at 0.4 the grid barely showed on a small object; its cells grew too)
        params: &[("Edge", 0.5), ("Mesh", 0.7), ("Shift", 0.5), ("Colour", 0.0)],
        about: "See-through and glowing like a soap film: faint face-on, bright where the surface turns away.",
        look: "A see-through glowing ghost of the object with a bright rim and a fine grid over it, added up; coloured, its hue \
               changes from the faces to the edge like oil on water.",
    },
    // Morph and Swarm (2026-11-20, from a feature review; values guesses, untried)
    PresetDef {
        name: "Morph",
        kind: PresetKind::Deform,
        params: &[("Amount", 0.5), ("Shape", 0.0), ("Every", 0.0), ("Ease", 0.4)],
        about: "Pulls every point toward the same place on another *Shape*: a sphere, cube, ring or disc.",
        look: "The object squashed toward a sphere, a cube, a ring or a flat disc, snapping into that shape on the beat \
               and relaxing back.",
    },
    PresetDef {
        name: "Swarm",
        kind: PresetKind::Deform,
        params: &[("Amount", 0.3), ("Sync", 0.0), ("Every", 0.0)],
        about: "Every face circles its own place on a small orbit, keeping its shape. Heavy on the GPU on big meshes and \
                many copies.",
        look: "The object breaks into a cloud of its own faces, each hovering and circling around where it belongs; \
               synced, they jump outward together on the beat.",
    },
    // Equalizer (2026-11-20; values guesses, untried)
    PresetDef {
        name: "Equalizer",
        kind: PresetKind::Deform,
        params: &[("Amount", 0.5), ("Axis", 0.0), ("Range", 1.0), ("Smooth", 0.3)],
        about: "Pushes the object out in bands with the music, bass at the bottom, highs at the top. Still without sound.",
        look: "The object bulges in bands that pump with the music like an equalizer's bars wrapped round it, bass at \
               the bottom, highs at the top; it rests in its own shape in silence.",
    },
    // Magnet, Impact and Blow away (user, 2026-11-20; values guesses, untried)
    PresetDef {
        name: "Magnet",
        kind: PresetKind::Deform,
        params: &[("Amount", 0.5), ("Reach", 0.4), ("Every", 0.6), ("Push", 1.0)],
        about: "An unseen magnet circles the object, dragging a bulge of its surface along.",
        look: "A bulge pulled out of the object travels round it, as if a magnet were dragging the surface along.",
    },
    PresetDef {
        name: "Impact",
        kind: PresetKind::Deform,
        params: &[("Amount", 0.5), ("Every", 0.0), ("Width", 0.4), ("Decay", 0.5)],
        about: "Strikes the object at a new spot on the beat, ripples spreading from it like drops hitting water.",
        look: "Ripples spread over the object's surface from a different point on each beat, like drops hitting water.",
    },
    PresetDef {
        name: "Blow away",
        kind: PresetKind::Deform,
        params: &[("Amount", 0.5), ("Every", 0.6), ("Axis", 0.0), ("Swirl", 0.5)],
        about: "A front sweeps along the object and blows its pieces away; they fly back so it is whole on the beat.",
        look: "The object crumbles into shards from the bottom up, carried off as if by wind, then reassembles.",
    },
];

/// Morph's Shape: what the points are pulled toward.
pub const MORPH_SHAPES: Steps = Steps::names(&["Sphere", "Cube", "Ring", "Disc"]);

/// Slices' Count: 4 to 32 slabs.
pub const SLABS: Steps = Steps::round(28.0, 4.0, 1.0);

/// Mirrors' Count: 2, 4, 6 or 8, a mirrored pair each.
pub const MIRRORS: Steps = Steps::names(&["2", "4", "6", "8"]);

/// Mirrors' copies for its Count value.
pub fn mirror_copies(value: f32) -> u32 {
    2 * (MIRRORS.index(value) as u32 + 1)
}

/// The most flashes a second Strobe may make (user, 2026-11-19: a safety rule, no override).
pub const MOST_FLASHES: f32 = 3.0;

/// Strobe's Every in beats at `bpm`: Every's own step, else the first longer one that keeps to
/// `MOST_FLASHES` a second, else (past 8 bars) as many beats as keep to it. With a tenth to spare:
/// flashes are seen a frame late or early, and a steady tempo right at 3 a second would have
/// `Flashes` drop every other one now and then (172 to 180 BPM at 30 to 60 frames a second).
pub fn strobe_beats(value: f32, bpm: f32) -> f32 {
    // a tempo that is no number flashes as at the fastest: never more often
    let bpm = if bpm.is_finite() { bpm.max(0.0) } else { f32::MAX };
    let fits = |beats: f32| bpm / 60.0 / beats <= MOST_FLASHES * 0.9;
    let mut steps = (EVERY_STEPS.index(value)..EVERY_STEPS.count()).map(|index| every_beats(EVERY_STEPS.value(index)));
    steps.find(|beats| fits(*beats)).unwrap_or_else(|| bpm / 60.0 / MOST_FLASHES)
}

/// One Strobe's flashes, kept from frame to frame: a flash starts with each cycle of its Every, but
/// only once a third of a second has passed since the last one started (by `Signals::seconds`), so
/// a modulated Every or Length, a jump of the beat or a tempo that is not the beat's own rate never
/// makes more than `MOST_FLASHES` a second.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Flashes {
    /// The cycle the strobe is in (beats over Every, floored), and whether it flashed in it.
    cycle: f32,
    lit: bool,
    /// When the last flash started, in seconds.
    started: f32,
    /// The level shown last: within a flash it only falls, so a Length moving or the beat going
    /// back during it never lights it up again.
    shown: f32,
}

impl Default for Flashes {
    fn default() -> Flashes {
        Flashes { cycle: f32::NAN, lit: false, started: f32::NEG_INFINITY, shown: 0.0 }
    }
}

impl Flashes {
    /// How lit the strobe is now, 0..1, for its values `every` and `length` (0..1 each).
    pub(crate) fn level(&mut self, every: f32, length: f32, signals: &crate::Signals) -> f32 {
        let beats = strobe_beats(every, signals.bpm);
        let at = signals.beat / beats;
        let cycle = at.floor();
        // the clock went back a long way (a restart): what was seen counts no more
        if signals.seconds < self.started - 1.0 {
            self.started = f32::NEG_INFINITY;
        }
        if cycle != self.cycle {
            self.cycle = cycle;
            self.lit = signals.seconds - self.started >= 1.0 / MOST_FLASHES;
            if self.lit {
                (self.started, self.shown) = (signals.seconds, 1.0);
            }
        }
        if !self.lit || !at.is_finite() {
            return 0.0;
        }
        // Length: a flash a 30th of a beat to half a beat long, never past its cycle
        let since = (at - cycle) * beats;
        let long = 0.03 + length.clamp(0.0, 1.0) * 0.47;
        let level = if since < long.min(beats) { 1.0 - since / long } else { 0.0 };
        self.shown = self.shown.min(level);
        self.shown
    }
}

/// The mesh shader's integer hash (`pcg` in `three::MESH_CHAIN`), which Roll's turns must agree with.
fn pcg(v: u32) -> u32 {
    let s = v.wrapping_mul(747796405).wrapping_add(2891336453);
    let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277803737);
    (w >> 22) ^ w
}

/// Roll's turn number `step`: its axis (0 up, 1 across, 2 toward) and direction (1 or -1). Turns come
/// in blocks of three, each axis once in an order hashed from the block's number; where a block's first
/// axis is the block before's last its first two swap (its last never moves), so no turn is about the
/// axis of the one before, and none undoes it. A function of the step alone, so a restart or a tempo
/// change gives the same turns. Must stay the same as `roll_turn` in `three::MESH_CHAIN`.
pub fn roll_turn(step: u32) -> (u32, f64) {
    let hashed = |block: u32| {
        let h = pcg(block);
        let first = h % 3;
        let second = (first + 1 + (h / 3) % 2) % 3;
        [first, second, 3 - first - second]
    };
    let block = step / 3;
    let mut order = hashed(block);
    if block > 0 && order[0] == hashed(block - 1)[2] {
        order.swap(0, 1);
    }
    let sign = if pcg(step ^ 0x5bd1e995) & 1 == 0 { 1.0 } else { -1.0 };
    (order[(step % 3) as usize], sign)
}

/// A quarter turn the way Roll's turn `step` goes, as a quaternion (x, y, z, w); backwards if `back`.
fn quarter(step: u32, back: bool) -> [f64; 4] {
    let (axis, sign) = roll_turn(step);
    let s = std::f64::consts::FRAC_1_SQRT_2 * if back { -sign } else { sign };
    let mut q = [0.0, 0.0, 0.0, std::f64::consts::FRAC_1_SQRT_2];
    q[[1, 0, 2][axis as usize]] = s;
    q
}

/// `b` then `a`, put back on the values a pose of quarter turns has (0, ±1/2, ±1/√2, ±1), so summing
/// thousands never drifts off square.
fn then(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    let q = [
        aw * bx + bw * ax + ay * bz - az * by,
        aw * by + bw * ay + az * bx - ax * bz,
        aw * bz + bw * az + ax * by - ay * bx,
        aw * bw - ax * bx - ay * by - az * bz,
    ];
    let square = [0.0, 0.5, std::f64::consts::FRAC_1_SQRT_2, 1.0];
    q.map(|c| {
        let near = square.iter().min_by(|x, y| (c.abs() - **x).abs().total_cmp(&(c.abs() - **y).abs())).copied().unwrap_or(0.0);
        near.copysign(c)
    })
}

/// One Roll's landed pose, kept from frame to frame so it is not summed from the first step each
/// frame (the pose at a step is the product of the turns before it, whatever came before), and how
/// far its steps are moved from the beat's, so a new Every goes on from the pose it had.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rolled {
    step: u32,
    pose: [f64; 4],
    /// The Every (beats) it last rolled at, NaN before the first.
    every: f32,
    /// Added to the beat's step: set where Every changed, so the step shown stays where it was.
    moved: i64,
    /// The step it showed last.
    shown: u32,
    /// The Every before this one, what was added to its steps and when it was left (seconds): a clip
    /// going out and one coming in share this (by layer and child id), so through a fade between two
    /// Everys each call goes back to its own instead of moving the steps again every frame, which
    /// held the step still.
    before: (f32, i64, f32),
}

impl Default for Rolled {
    fn default() -> Rolled {
        Rolled { step: 0, pose: [0.0, 0.0, 0.0, 1.0], every: f32::NAN, moved: 0, shown: 0, before: (f32::NAN, 0, f32::NEG_INFINITY) }
    }
}

impl Rolled {
    /// The step to show for the beat's `step` at `every` beats: the same as the last one shown where
    /// Every just changed (user, 2026-11-20: a new Every jumped the pose), so the turns go on from
    /// there, still landing on the beat. The Every before this one, left under half a second ago
    /// (`seconds`), takes back its own steps (`before`). A step that would fall below 0 (the clock
    /// started over) drops what was moved.
    pub(crate) fn continued(&mut self, step: u32, every: f32, seconds: f32) -> u32 {
        if self.every.is_finite() && every != self.every {
            let left = (self.every, self.moved, seconds);
            let (was, moved, when) = self.before;
            self.moved = if was == every && (0.0..0.5).contains(&(seconds - when)) { moved } else { self.shown as i64 - step as i64 };
            self.before = left;
        }
        self.every = every;
        if step as i64 + self.moved < 0 {
            self.moved = 0;
        }
        self.shown = (step as i64 + self.moved) as u32;
        self.shown
    }

    /// The pose after turns 0 to `step - 1` (x, y, z, w).
    pub(crate) fn landed(&mut self, step: u32) -> [f64; 4] {
        // far back, summing from the start is the shorter way
        if step < self.step.saturating_sub(step) {
            *self = Rolled::default();
        }
        while self.step < step {
            self.pose = then(quarter(self.step, false), self.pose);
            self.step += 1;
        }
        while self.step > step {
            self.step -= 1;
            self.pose = then(quarter(self.step, true), self.pose);
        }
        self.pose
    }
}

/// Roll's step and how far into it `beat` is, for its Every (beats); a beat that is no number or before
/// the start is step 0. shortcut: steps past 2^24 lose their f32 in the mesh row, about 4 days at 1 beat a step and 180 BPM.
pub(crate) fn roll_step(beat: f32, every: f32) -> (u32, f32) {
    let at = if beat.is_finite() { beat.max(0.0) as f64 / every as f64 } else { 0.0 };
    (at.floor() as u32, at.fract() as f32)
}

/// The effects a Post child may be, by their engine names (`EFFECTS`), with the drawer's category, in
/// the drawer's order: a small choice for a quick 3D look (user, 2026-11-19), more may come. A Post
/// child is that effect with its values by position, so it looks as it does in Perform.
pub const POST: &[(&str, &str)] = &[
    ("Bloom", "Glow"),
    ("Star flare", "Glow"),
    ("Neon", "Glow"),
    ("Chromatic aberration", "Lens"),
    ("Film grain", "Lens"),
    ("Exposure", "Lens"),
    ("RGB split", "Lens"),
    ("Kaleido", "Mirror"),
    ("Mirror", "Mirror"),
    ("VHS", "Retro"),
    ("Scanlines", "Retro"),
    ("Slice glitch", "Retro"),
    ("Threshold", "Graphic"),
    ("Edges", "Graphic"),
    ("Halftone", "Graphic"),
    ("Dither", "Graphic"),
    ("Pixelate", "Graphic"),
    ("Trails", "Motion"),
    ("RGB delay", "Motion"),
    ("Feedback", "Motion"),
];

/// The Post presets, made once from their effects' defs, so their values, texts and readings are
/// the effects' own and never copies.
static POST_DEFS: std::sync::LazyLock<Vec<PresetDef>> = std::sync::LazyLock::new(|| {
    POST.iter()
        .filter_map(|(name, _)| crate::EFFECTS.iter().find(|def| def.name == *name))
        .map(|def| PresetDef { name: def.name, kind: PresetKind::Post, params: def.params, about: def.about, look: def.look })
        .collect()
});

/// Every preset: `PRESETS`, then the Post ones in `POST`'s order.
pub fn presets() -> impl Iterator<Item = &'static PresetDef> {
    PRESETS.iter().chain(POST_DEFS.iter())
}

/// The drawer's category of the Post preset `name`.
pub fn post_category(name: &str) -> Option<&'static str> {
    POST.iter().find(|(post, _)| *post == name).map(|(_, category)| *category)
}

impl PresetDef {
    /// How value `index` reads.
    pub fn reading(&self, index: usize) -> Reading {
        if self.kind == PresetKind::Post {
            return crate::EFFECTS.iter().find(|def| def.name == self.name).map_or(Reading::Plain, |def| def.reading(index));
        }
        let Some((name, _)) = self.params.get(index) else { return Reading::Plain };
        match (self.name, *name) {
            (_, "Every") | ("Clip", "Loop") => Reading::Steps(EVERY_STEPS),
            ("Clip", "Which") => Reading::Steps(WHICH),
            ("Stutter", "Step") => Reading::Steps(STUTTER_STEPS),
            (_, "Axis") => Reading::Steps(AXES),
            ("Ring" | "Grid" | "Scatter" | "Trail" | "Tunnel", "Count") => Reading::Steps(COUNT),
            ("Slices", "Count") => Reading::Steps(SLABS),
            ("Mirrors", "Count") => Reading::Steps(MIRRORS),
            ("Morph", "Shape") => Reading::Steps(MORPH_SHAPES),
            ("Grid", "Depth") => Reading::Steps(LAYERS),
            ("Toon", "Bands") => Reading::Steps(BANDS),
            ("Voxels", "Build") => Reading::Steps(BUILD_STEPS),
            ("Twist", "Amount") => Reading::Range { min: 0.0, max: 360.0 },
            (_, "Turn") => Reading::Range { min: 0.0, max: 360.0 },
            ("Orbit", "Tilt") => Reading::Range { min: 0.0, max: 90.0 },
            _ => Reading::Plain,
        }
    }

    /// Value `index` of `params` as stored, else its default, as the engine reads it this frame.
    pub fn value(&self, params: &[crate::Param], index: usize, signals: &crate::Signals) -> f32 {
        params.get(index).map_or_else(|| self.params.get(index).map_or(0.0, |(_, default)| *default), |param| param.at(signals))
    }
}

/// The preset named `name`.
pub fn preset(name: &str) -> Option<&'static PresetDef> {
    presets().find(|def| def.name == name)
}

impl crate::Child {
    /// A child of the preset `name` at its defaults, with a new id; None for a name no preset has.
    pub fn new(name: &str) -> Option<crate::Child> {
        crate::Child::with_id(name, crate::Show::fresh_id())
    }

    /// `new` with the id `id`: for a copy only drawn (a drawer tile), which must keep one id from
    /// frame to frame (its Spin's turn is kept by it) and never use up the show's.
    pub fn with_id(name: &str, id: u32) -> Option<crate::Child> {
        let def = preset(name)?;
        Some(crate::Child {
            id,
            kind: name.into(),
            params: def.params.iter().map(|(_, default)| crate::Param::new(*default)).collect(),
            enabled: true,
            shown: Vec::new(),
        })
    }
}

impl crate::Object {
    /// Add `child` at row `at` (clamped): a Surface or Light takes the place of the one there was.
    /// Returns the row it went to.
    pub fn attach(&mut self, child: crate::Child, at: usize) -> usize {
        let kind = preset(&child.kind).map(|def| def.kind);
        if let Some(kind) = kind.filter(|kind| kind.one_only())
            && let Some(old) = self.children.iter().position(|old| preset(&old.kind).is_some_and(|def| def.kind == kind))
        {
            self.children[old] = child;
            return old;
        }
        let at = at.min(self.children.len());
        self.children.insert(at, child);
        at
    }

    /// How far through one pass of its file's animation its Clip child is at `signals` (0..1), as
    /// the engine plays it; None without a Clip child that is on.
    pub fn clip_phase(&self, signals: &crate::Signals) -> Option<f32> {
        let child = self.children.iter().find(|child| child.enabled && child.kind == "Clip")?;
        let def = preset("Clip")?;
        let value = |index: usize| def.value(&child.params, index, signals);
        Some((signals.beat / every_beats(value(0)) + value(1)).rem_euclid(1.0))
    }

    /// Hold its Clip child at `phase` of its pass at `signals`, by setting Start: the 3D tab's
    /// Pause, on the view's copy only, so the audience never sees it held.
    pub fn hold_clip(&mut self, phase: f32, signals: &crate::Signals) {
        let Some(def) = preset("Clip") else { return };
        let Some(child) = self.children.iter_mut().find(|child| child.enabled && child.kind == "Clip") else { return };
        let every = every_beats(def.value(&child.params, 0, signals));
        while child.params.len() < def.params.len() {
            child.params.push(crate::Param::new(def.params[child.params.len()].1));
        }
        child.params[1] = crate::Param::new((phase - signals.beat / every).rem_euclid(1.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every preset has at most four values, its texts, an about naming only its values, and a Colour
    /// starting white. Beads has six (the user's exception, 2026-11-19); Pulse and Burst five, Ring and Trail
    /// six since the user asked for all of the 2026-11-20 feature review's values, Wireframe, Particles and Dissolve
    /// five since the user asked for all of the Surfaces review's (the limit itself unconfirmed).
    #[test]
    fn every_preset_follows_the_rules() {
        for def in PRESETS {
            let most = match def.name {
                "Beads" | "Ring" | "Trail" => 6,
                "Pulse" | "Burst" | "Wireframe" | "Particles" | "Dissolve" => 5,
                _ => 4,
            };
            assert!(def.params.len() <= most, "{}", def.name);
            assert!(!def.about.is_empty() && !def.look.is_empty());
            for named in def.about.split('*').skip(1).step_by(2) {
                assert!(def.params.iter().any(|(name, _)| *name == named), "{}: *{named}*", def.name);
            }
            if let Some((_, colour)) = def.params.iter().find(|(name, _)| *name == "Colour") {
                assert_eq!(*colour, 0.0, "{} starts white", def.name);
            }
        }
        assert_eq!(COUNT.label(COUNT.index(preset("Ring").unwrap().params[0].1)), "6");
        assert_eq!((every_beats(0.4), every_beats(1.0)), (4.0, 32.0));
    }

    /// A new Every goes on from the pose Roll had (user, 2026-11-20): the step shown stays, then counts
    /// on with the beat; a clock started over goes back to the beat's own steps.
    #[test]
    fn a_new_every_keeps_rolls_pose() {
        let mut rolled = Rolled::default();
        assert_eq!(rolled.continued(10, 1.0, 0.0), 10);
        assert_eq!(rolled.continued(11, 1.0, 1.0), 11);
        // Every 1 beat to 1 bar at beat 11: the beat's step is 2, the shown one stays 11
        assert_eq!(rolled.continued(2, 4.0, 2.0), 11);
        assert_eq!(rolled.continued(3, 4.0, 3.0), 12);
        // and back to a beat at beat 12, a while later: the beat's step 12 is shown as 12
        assert_eq!(rolled.continued(12, 1.0, 4.0), 12);
        // Every 1 bar from beat 40 (step 40 shown, beat's step 10), then the clock starts over
        rolled.continued(40, 1.0, 5.0);
        assert_eq!(rolled.continued(10, 4.0, 6.0), 40);
        assert_eq!(rolled.continued(0, 4.0, 7.0), 30);
        let mut fresh = Rolled::default();
        fresh.continued(5, 1.0, 0.0);
        assert_eq!(fresh.continued(1, 4.0, 1.0), 5);
        assert_eq!(fresh.continued(0, 4.0, 2.0), 4);
    }

    /// Two pictures of one Roll through a fade, one at Every 1 beat and one at 1 bar, drawn in turn
    /// each frame: both go on rolling with the beat, neither held still.
    #[test]
    fn a_fade_between_two_everys_keeps_both_rolling() {
        let mut rolled = Rolled::default();
        rolled.continued(8, 1.0, 0.0);
        let (mut beat_steps, mut bar_steps) = (Vec::new(), Vec::new());
        for frame in 0..240 {
            let beat = 8.0 + frame as f32 * 0.05;
            let seconds = frame as f32 / 60.0;
            beat_steps.push(rolled.continued(beat as u32, 1.0, seconds));
            bar_steps.push(rolled.continued((beat / 4.0) as u32, 4.0, seconds));
        }
        assert_eq!(beat_steps.last().unwrap() - beat_steps[0], 11, "a step a beat: {beat_steps:?}");
        assert_eq!(bar_steps.last().unwrap() - bar_steps[0], 2, "a step a bar: {bar_steps:?}");
    }

    /// Strobe flashes at most 3 times in any second: at 200 BPM with Every 1 beat (Every is
    /// slowed to 2 beats), at an absurd tempo, with no tempo at all, and with Every and Length
    /// jumping about every frame.
    #[test]
    fn strobe_never_flashes_more_than_three_times_a_second() {
        assert_eq!(strobe_beats(0.0, 120.0), 1.0, "2 a second at 120: as asked");
        assert_eq!(strobe_beats(0.0, 174.0), 2.0, "2.9 a second at 174: too near 3, slowed a step");
        assert_eq!(strobe_beats(0.0, 200.0), 2.0, "3.3 a second at 200: slowed a step");
        assert!(200.0 / 60.0 / strobe_beats(0.0, 200.0) <= MOST_FLASHES);
        assert!(100_000.0 / 60.0 / strobe_beats(0.0, 100_000.0) <= MOST_FLASHES + 1e-3, "past 8 bars");
        // when flashes started over 20 s at `fps` frames a second, each frame a millisecond or so off
        let at_fps = |fps: f32, bpm: f32, every: &dyn Fn(usize) -> f32, length: &dyn Fn(usize) -> f32, beat_rate: f32| {
            let mut strobe = Flashes::default();
            let mut starts = Vec::new();
            let mut last = 0.0;
            for frame in 0..(fps * 20.0) as usize {
                let seconds = frame as f32 / fps + ((frame * 7919) % 13) as f32 * 0.00015;
                let signals = crate::Signals { beat: seconds * beat_rate, seconds, bpm, ..crate::Signals::default() };
                let level = strobe.level(every(frame), length(frame), &signals);
                if level > last + 0.01 {
                    starts.push(seconds);
                }
                last = level;
            }
            starts
        };
        let flashes = |bpm: f32, every: &dyn Fn(usize) -> f32, length: &dyn Fn(usize) -> f32, beat_rate: f32| {
            at_fps(120.0, bpm, every, length, beat_rate)
        };
        // a steady tempo near the limit flashes on every (slowed) Every, none dropped
        for (bpm, fps) in [(160.0, 60.0), (160.0, 30.0), (174.0, 60.0), (180.0, 60.0), (179.0, 30.0)] {
            let starts = at_fps(fps, bpm, &|_| 0.0, &|_| 0.3, bpm / 60.0);
            let expected = 20.0 * bpm / 60.0 / strobe_beats(0.0, bpm);
            assert!((starts.len() as f32 - expected).abs() <= 1.0, "{bpm} BPM at {fps} fps: {} of {expected}", starts.len());
        }
        let most_in_a_second = |starts: &[f32]| {
            starts.iter().map(|at| starts.iter().filter(|other| (*at..*at + 1.0).contains(*other)).count()).max().unwrap_or(0)
        };
        let fixed = |value: f32| move |_: usize| value;
        let jumping = |frame: usize| [0.0, 0.2, 0.4, 0.6, 1.0][frame * 7 % 5];
        for (bpm, beat_rate, what) in [
            (200.0, 200.0 / 60.0, "200 BPM"),
            (100_000.0, 100_000.0 / 60.0, "an absurd tempo"),
            (f32::NAN, 10.0, "no tempo, a fast beat"),
            (120.0, 40.0, "a tempo that is not the beat's rate"),
        ] {
            let starts = flashes(bpm, &fixed(0.0), &fixed(0.3), beat_rate);
            assert!(most_in_a_second(&starts) <= 3, "{what}: {}", most_in_a_second(&starts));
            let starts = flashes(bpm, &jumping, &jumping, beat_rate);
            assert!(most_in_a_second(&starts) <= 3, "{what}, Every jumping: {}", most_in_a_second(&starts));
        }
        let starts = flashes(200.0, &fixed(0.0), &fixed(0.3), 200.0 / 60.0);
        assert!(most_in_a_second(&starts) >= 1, "it flashes at all");
    }

    /// A Clip held at a phase stays there whatever the beat; the phase reads back.
    #[test]
    fn a_held_clip_stands_still() {
        let mut object = crate::Object::shape("Cube");
        object.children.push(crate::Child::new("Clip").unwrap());
        for beat in [0.0, 3.3, 17.9] {
            let signals = crate::Signals { beat, ..crate::Signals::default() };
            object.hold_clip(0.25, &signals);
            assert!((object.clip_phase(&signals).unwrap() - 0.25).abs() < 1e-4);
        }
    }

    /// Every Post preset is an effect of that name, named by no other preset, with the effect's
    /// values and texts; its readings are the effect's.
    #[test]
    fn post_presets_are_the_effects_themselves() {
        assert_eq!(POST_DEFS.len(), POST.len(), "every POST name is an effect");
        for def in POST_DEFS.iter() {
            assert!(PRESETS.iter().all(|other| other.name != def.name), "{} is a preset already", def.name);
            let effect = crate::EFFECTS.iter().find(|effect| effect.name == def.name).unwrap();
            assert_eq!((def.params, def.look), (effect.params, effect.look));
            assert_eq!(preset(def.name).unwrap().kind, PresetKind::Post);
            assert!(post_category(def.name).is_some());
            for index in 0..def.params.len() {
                assert_eq!(def.reading(index), effect.reading(index), "{}", def.name);
            }
        }
    }

    /// A second Surface or Light takes the first one's place; other kinds are inserted.
    #[test]
    fn surface_and_light_are_one_each() {
        let mut object = crate::Object::shape("Cube");
        object.attach(crate::Child::new("Spin").unwrap(), 0);
        object.attach(crate::Child::new("Neon rim").unwrap(), 9);
        assert_eq!(object.attach(crate::Child::new("Studio").unwrap(), 0), 1);
        object.attach(crate::Child::new("Twist").unwrap(), 0);
        let kinds: Vec<&str> = object.children.iter().map(|child| child.kind.as_str()).collect();
        assert_eq!(kinds, ["Twist", "Spin", "Studio"]);
    }

    /// Roll never turns back the way it came (each turn is about another axis than the one before),
    /// uses every axis and both ways, lands square at every whole step, and its pose at a step is the
    /// same however it got there: summed from the start (a restart), walked on, or walked back.
    #[test]
    fn roll_turns_another_way_each_time_and_lands_square() {
        let mut seen = std::collections::HashSet::new();
        for step in 1..20_000 {
            let (axis, sign) = roll_turn(step);
            assert_ne!(axis, roll_turn(step - 1).0, "turn {step} shares its axis with the one before");
            assert_ne!(then(quarter(step, false), quarter(step - 1, false)), [0.0, 0.0, 0.0, 1.0], "turn {step} undoes the last");
            seen.insert((axis, sign as i32));
        }
        assert_eq!(seen.len(), 6, "every axis both ways");
        let turned = |q: [f64; 4], p: [f64; 3]| {
            let [x, y, z, w] = q;
            let c = [y * p[2] - z * p[1] + w * p[0], z * p[0] - x * p[2] + w * p[1], x * p[1] - y * p[0] + w * p[2]];
            [p[0] + 2.0 * (y * c[2] - z * c[1]), p[1] + 2.0 * (z * c[0] - x * c[2]), p[2] + 2.0 * (x * c[1] - y * c[0])]
        };
        let mut walked = Rolled::default();
        let mut poses = std::collections::HashSet::new();
        for step in 0..3000 {
            let pose = walked.landed(step);
            for basis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
                for c in turned(pose, basis) {
                    assert!(c.abs() < 1e-9 || (c.abs() - 1.0).abs() < 1e-9, "step {step} lands off square: {c}");
                }
            }
            poses.insert(turned(pose, [1.0, 2.0, 3.0]).map(|c| c.round() as i32));
        }
        assert_eq!(poses.len(), 24, "it reaches every way a cube can sit");
        for step in [0, 1, 7, 2999, 1500, 12, 5000] {
            assert_eq!(walked.landed(step), Rolled::default().landed(step), "step {step} after a restart");
        }
        assert_eq!(roll_step(7.0, 2.0), (3, 0.5));
        assert_eq!(roll_step(f32::NAN, 2.0), (0, 0.0));
    }

    /// Spin's Back 0 turns exactly as before it had one: the same turns summed, the angle unwarped.
    #[test]
    fn spin_without_a_back_turns_as_it_did() {
        assert_eq!(spin_hurry(0.0), 0.0);
        assert_eq!(spin_hurry(f32::NAN), 0.0);
        let mut turns = 0.37;
        let mut before = 0.37_f64;
        for frame in 1..2000 {
            let (beat, step) = (frame as f32 / 37.0, 1.0 / 37.0);
            turns = spin_turns(turns, step, beat, 1.3, 4.0, false);
            before = (before + (step * 1.3 / 4.0) as f64).rem_euclid(4096.0);
            assert_eq!(turns.to_bits(), before.to_bits());
            let angle = (turns.fract() * std::f64::consts::TAU) as f32;
            assert_eq!(spin_angle(angle, spin_hurry(0.0)).to_bits(), angle.to_bits());
        }
    }

    /// At Back b the back half (90° to 270°) takes 0.5 - 0.45 b of the turn; the angle only ever goes
    /// forward and makes exactly one turn as the steady one does.
    #[test]
    fn spin_s_back_hurries_the_back_half() {
        use std::f32::consts::{PI, TAU};
        for back in [0.0, 0.1, 0.3, 0.5, 0.78, 1.0] {
            let hurry = spin_hurry(back);
            let samples = 100_000;
            let (mut behind, mut walked, mut last) = (0, 0.0_f32, 0.0_f32);
            for n in 1..=samples {
                let angle = spin_angle(n as f32 / samples as f32 * TAU, hurry);
                let at = angle.rem_euclid(TAU);
                if (PI / 2.0..1.5 * PI).contains(&at) {
                    behind += 1;
                }
                let moved = (angle - last).rem_euclid(TAU);
                assert!(moved < PI, "Back {back}: it went back at sample {n}");
                walked += moved;
                last = angle;
            }
            let share = behind as f32 / samples as f32;
            let wanted = 0.5 - 0.45 * back;
            assert!((share - wanted).abs() < 0.01, "Back {back}: the back half took {share}, not {wanted}");
            assert!((walked - TAU).abs() < 1e-3, "Back {back}: it turned {walked} radians in a turn");
        }
    }

    /// With a Back, a Spin at Amount 0.5 that started anywhere faces the camera on each Every's start
    /// once the pull has settled, and still turns once an Every.
    #[test]
    fn spin_with_a_back_faces_front_on_each_every() {
        let every = every_beats(0.4);
        let per_cycle = 0.5 * 2.0;
        let (mut turns, step) = (0.43, 1.0 / 30.0);
        let mut checked = 0;
        // 64 beats to settle from a start anywhere, then 16 more checked at each Every's start
        for frame in 0..(30 * 80) {
            let beat = 0.29 + frame as f32 * step;
            turns = spin_turns(turns, step, beat, per_cycle, every, true);
            let into = beat / every;
            if beat < 64.0 {
                continue;
            }
            if (into - into.round()).abs() < step / every * 0.5 {
                let off = turns.fract().min(1.0 - turns.fract());
                assert!(off < 0.01, "at beat {beat} the front is {off} of a turn off");
                checked += 1;
            }
        }
        assert!(checked >= 2, "{checked} Every starts checked");
    }

    /// Hours into a set, a Back's Spin whose Amount wobbles a hair each frame turns on smoothly, and
    /// at Amount 0 it holds still wherever it was.
    #[test]
    fn spin_with_a_back_stays_smooth_late_and_still_at_zero() {
        let (every, step) = (every_beats(0.4), 1.0 / 30.0);
        let mut turns = 0.2;
        // 64 beats to settle, then 20 beats checked
        for frame in 0..(30 * 84) {
            let beat = 5000.0 + frame as f32 * step;
            let per_cycle = if frame % 2 == 0 { 1.0 } else { 1.001 };
            let before = turns;
            turns = spin_turns(turns, step, beat, per_cycle, every, true);
            let moved = (turns - before).rem_euclid(1.0);
            let steady = (step * per_cycle / every) as f64;
            if frame >= 30 * 64 {
                assert!((moved - steady).abs() < 0.001, "frame {frame} moved {moved} of a turn, steady {steady}");
            }
        }
        let still = spin_turns(0.3, step, 5000.5, 0.0, every, true);
        assert_eq!(still, 0.3);
    }
}
