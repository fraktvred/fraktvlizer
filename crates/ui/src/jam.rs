//! Jam: Perform's other mode. Where Classic fires the clips of a prepared deck, Jam plays the
//! selected layer by picking: eight tiles show the look that is live with one thing changed
//! (its source, its effects, its values or what moves it), a pick comes in with the layer's
//! transition and eight new tiles appear around it.
//!
//! Nothing here points into the deck by position. The tiles are worked out again every frame
//! from the clip the layer plays, a seed, Heat and the locks, so they follow a value changed by
//! hand and need no cache to keep right. A pick never touches a prepared clip: it lands in the
//! layer's first empty slot as a Jam clip (`NAME`, then "Jam 2", "Jam 3"…), and later picks replace that
//! clip in place until Keep gives it its own name.
use engine::{Clip, EFFECTS, Effect, Fade, GENERATORS, GeneratorDef, Modulation, Param, Show, Signals, Source};

use crate::benchmark::Room;
use crate::clips::{self, Launch};
use crate::controls::{JamControl, Target};
use crate::graph::Rng;
use crate::info::{self, Hint, Info};
use crate::structure;
use crate::style::*;
use crate::view::{Drag, SOURCE_FOLDERS, dashed};
use crate::widgets::{Button, Value, reachable, thumbnail};
use crate::{App, icons::Icon};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo};

mod change;
mod colour;
mod combos;
mod features;
pub mod log;
mod mood;
mod night;
pub mod profile;
pub mod scheme;
pub(crate) mod shape;
mod strength;
mod taste;
mod tiles;
pub(crate) mod words;

/// A redrawn tile that may still change (`Jam::redraw`): the round's seed, the tile, its draws with
/// their steering scores, and when.
pub type Redraw = (u64, usize, Vec<(Variant, f32)>, std::time::Instant);
use change::*;
pub(crate) use change::{MORE_CHANGES, WRAP, settled};
use colour::*;
pub use combos::Combos;
pub use features::*;
pub use mood::*;
use strength::*;
pub(crate) use strength::{WEAK, strength as value_strength};
use taste::*;
pub(crate) use taste::{NOT_OFFERED, in_body};
pub(crate) use tiles::{generated, tag, vibe_colours};

/// The name of the clip Jam's picks land in. A clip with another name is never replaced.
pub const NAME: &str = "Jam";

/// Looks to go back through.
const TRAIL: usize = 64;

/// Colour's start: a little colourful, so a white live look still gets tiles with colours.
const COLOUR: f32 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Source,
    Effects,
    Shape,
    Motion,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Source, Kind::Effects, Kind::Shape, Kind::Motion];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Source => "Source",
            Kind::Effects => "Effects",
            Kind::Shape => "Shape",
            Kind::Motion => "Motion",
        }
    }

    fn colour(self) -> Color32 {
        match self {
            Kind::Source => GEN,
            Kind::Effects => FX,
            Kind::Shape => OUT,
            Kind::Motion => focus(),
        }
    }

    pub(crate) fn about(self) -> &'static str {
        match self {
            Kind::Source => "Another source, same effects; now and then the show’s camera or a file. The edge tile leaves the folder.",
            Kind::Effects => "Adds an effect, or swaps or drops one of the chain.",
            Kind::Shape => "Moves the source’s or the effects’ values: Mutate a little, Dice all the way.",
            Kind::Motion => "Lets the music or an LFO move one value.",
        }
    }
}

/// What each tile changes, in reading order without the middle one: a kind has a corner and the
/// edge beside it, so a hand learns where to reach. The flag is the bolder of the kind's two.
pub(crate) const TILES: [(Kind, bool); 8] = [
    (Kind::Source, false),
    (Kind::Source, true),
    (Kind::Effects, false),
    (Kind::Shape, true),
    (Kind::Effects, true),
    (Kind::Shape, false),
    (Kind::Motion, true),
    (Kind::Motion, false),
];

/// The energy a tile leans towards, shown as a tag on it. Every kind's two tiles get one of the
/// high vibes and one of the low, and each vibe two tiles, so any eight offer a way up and a way
/// down; which tile gets which turns with the seed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vibe {
    Drop,
    Build,
    Chill,
    Breakdown,
}

impl Vibe {
    pub const ALL: [Vibe; 4] = [Vibe::Drop, Vibe::Build, Vibe::Chill, Vibe::Breakdown];

    pub fn name(self) -> &'static str {
        match self {
            Vibe::Drop => "Drop",
            Vibe::Build => "Build",
            Vibe::Chill => "Chill",
            Vibe::Breakdown => "Breakdown",
        }
    }

    /// Bars lit of four in its tag.
    fn energy(self) -> usize {
        match self {
            Vibe::Drop => 4,
            Vibe::Build => 3,
            Vibe::Chill => 2,
            Vibe::Breakdown => 1,
        }
    }

    pub(crate) fn about(self) -> &'static str {
        match self {
            Vibe::Drop => "Hard, on the kick.",
            Vibe::Build => "Rising, pulled forward.",
            Vibe::Chill => "Soft, slow, flowing.",
            Vibe::Breakdown => "Stripped back, for a break or an interlude.",
        }
    }

    /// The generators a Source tile of this vibe prefers. shortcut: hand-sorted by name, a new
    /// generator joins no vibe until it is listed here (`every_vibe_names_real_sources_and_effects`).
    fn sources(self) -> &'static [&'static str] {
        match self {
            Vibe::Drop => &[
                "Bars",
                "Grid",
                "Rings",
                "Tunnel frames",
                "Tunnel lines",
                "Corridor",
                "Warp",
                "Starfield",
                "Spikes",
                "LED wall",
                "Wireframe",
                "Shapes",
                "Glitch",
                "Ring dive",
                "Pipe dive",
                "Laser room",
                "Strings",
                "Life",
                "Reaction diffusion",
                "Mandelbox",
                "Arcs",
                "Block chase",
                "Gears",
                "Clovers",
                "Chains",
                "Louvres",
                "Columns",
                "Half moons",
                "Pinwheel",
                "Ribbons",
            ],
            Vibe::Build => &[
                "Tunnel",
                "Tunnel dots",
                "Tunnel bend",
                "Net",
                "Helix dive",
                "Crystal dive",
                "Mandelbrot dive",
                "Menger dive",
                "Fold dive",
                "Spiral",
                "Moire",
                "Strudel",
                "Lattice dive",
                "Drum",
                "Field lines",
                "Hex",
                "Fractal",
                "Ridges",
                "Contours",
                "Truchet",
                "Cells",
                "Drift",
                "Facet tunnel",
                "Twisted bars",
                "Web",
                "Tunnel truchet",
                "Sphere spirals",
                "Woven",
            ],
            Vibe::Chill => &[
                "Gyroid dive",
                "Plasma",
                "Metaballs",
                "Waves",
                "Mountains",
                "Julia",
                "Nebula",
                "Chladni",
                "Fluid",
                "Flow field",
                "Sine waves",
                "Blob",
                "Clouds",
                "Interference",
                "Phyllotaxis",
                "Aurora",
                "Caustics",
                "Chrome ribbons",
                "Glass halo",
                "Panes",
                "Sun cells",
                "Dot grid",
            ],
            // calm and sparse by measure (`BUSY`), not intricate: its fractals and textures were the busiest
            // tiles of any vibe in the log (user, 2026-11-17: "almost always as chaotic as drop")
            Vibe::Breakdown => &[
                "Apollonian",
                "Synapse",
                "Swarm",
                "Cubes",
                "Knot",
                "Noise flow",
                "Checker",
                "Scope",
                "Rim",
                "Chords",
                "Tumblers",
                "Chrome loop",
                "Beads",
                "Brian's Brain",
            ],
        }
    }

    /// The effects an Effects tile of this vibe prefers to add.
    fn effects(self) -> &'static [&'static str] {
        match self {
            // no Invert: a steady negative turns the black canvas white
            Vibe::Drop => &[
                "RGB split",
                "Slice glitch",
                "Shatter",
                "Chromatic aberration",
                "Pixel sort",
                "Kaleido",
                "Hex kaleido",
                "Ring spin",
                "Zoom blur",
                "Mosh blocks",
                "Noise mosh",
                "Shifty",
                "Slices",
                "RGB delay",
                "Datamosh",
                "Halftone",
                "ASCII",
                "Dither",
                "Displace",
                "Movement",
                "Hold",
                "Inverted tiles",
                "Twisted screens",
            ],
            Vibe::Build => &[
                "Pixelate",
                "LED screen",
                "Venetian",
                "Droste",
                "Nest",
                "Tile spin",
                "Clone",
                "Time clone",
                "Cube tiles",
                "Bendoscope",
                "Zoom rotate",
                "Tunnel wrap",
                "Swirl",
                "Polar",
                "Feedback",
                "Spin blur",
                "Slit-scan",
                "Tile",
                "Scroll",
                "Plane",
                "Star flare",
                "VHS",
                "Compression",
                "Scanlines",
                "Ridgelines",
                "Ring scan",
                "Kaleido tunnel",
                "Beat palette",
                "Iris",
                "Delay",
                "Pin screen",
                "Pixel matrix",
                "Rollers",
                "Pleats",
                "Hall",
                "Lattice",
                "Terraces",
            ],
            Vibe::Chill => &[
                "Hue",
                "Colourise",
                "Bloom",
                "Oil paint",
                "Mirror",
                "Fold",
                "Sphere",
                "Bulge",
                "Ripple",
                "Trails",
                "Mosh melt",
                "Dilate",
                "Skew",
                "Time displace",
                "Neon",
                "Reeded glass",
                "Tilt-shift",
            ],
            // stark, not textured: the glitch and print textures went to Build and Drop (user, 2026-11-17)
            Vibe::Breakdown => &["Threshold", "Edges", "Thermal"],
        }
    }

    /// Effects a tile of this vibe never offers or keeps: no vibe a Strobe, which is the output's
    /// switch now (user, 2026-11-22; before, only Chill never strobed).
    fn never(self) -> &'static [&'static str] {
        &[STROBE]
    }

    /// How likely an Effects tile that could add or drop drops.
    fn drops(self) -> f32 {
        match self {
            Vibe::Drop => 0.15,
            Vibe::Build => 0.3,
            Vibe::Chill => 0.45,
            Vibe::Breakdown => 0.75,
        }
    }

    /// The vibe whose hand-sorted list holds generator or effect `name` (no name is both).
    pub(crate) fn hand(name: &str) -> Option<Vibe> {
        Vibe::ALL.into_iter().find(|vibe| vibe.sources().contains(&name) || vibe.effects().contains(&name))
    }
}

/// Which vibe each generator and effect is a tile of: as sorted by hand (`Vibe::sources`,
/// `Vibe::effects`), but for those the user's retags moved (`profile::Profile::homes`; user,
/// 2026-11-16: "a lot of vibe tags simply don't match").
/// Also what the user has refused for good (`Profile::refused`: "source:Synapse", "fx+:Mosh melt",
/// "mod.target:Helix dive.Twist"), which no tile brings. Snapshotted with the vibes at each new seed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Homes(pub std::collections::BTreeMap<String, Vibe>, pub std::collections::BTreeSet<String>);

impl Homes {
    pub fn of(&self, name: &str) -> Option<Vibe> {
        self.0.get(name).copied().or_else(|| Vibe::hand(name))
    }

    /// Whether the feature `kind` + `name` ("source:" and "Synapse") is refused.
    pub fn refuses(&self, kind: &str, name: &str) -> bool {
        !self.1.is_empty() && self.1.contains(&format!("{kind}{name}"))
    }
}

/// The vibe of each tile at `seed`: per kind (by `TILES`) one high and one low, every vibe twice.
fn vibes(seed: u64) -> [Vibe; 8] {
    let mut out = [Vibe::Drop; 8];
    for (k, kind) in Kind::ALL.into_iter().enumerate() {
        let k = k as u64;
        let high = [Vibe::Drop, Vibe::Build][((seed + k) % 2) as usize];
        let low = [Vibe::Chill, Vibe::Breakdown][((seed / 2 + k) % 2) as usize];
        // which of the kind's two tiles goes up flips with the seed too, so a place has no fixed energy
        let flip = (seed / 4 + k) % 2 == 1;
        let mut pair = TILES.iter().enumerate().filter(|(_, (other, _))| *other == kind).map(|(tile, _)| tile);
        let (first, second) = (pair.next().unwrap_or(0), pair.next().unwrap_or(0));
        (out[first], out[second]) = if flip { (low, high) } else { (high, low) };
    }
    out
}

/// The picture number (under `output::CLIP_SLOT`) of the look a running transition takes off the
/// middle tile; the eight tiles are 0..8.
const OUTGOING: usize = 8;

#[derive(Clone)]
pub struct Variant {
    pub kind: Kind,
    pub vibe: Vibe,
    pub clip: Clip,
    /// Everything that changed, "; " between the changes (a change may hold commas itself).
    pub label: String,
    /// The tile's own change alone, which is what its label row has room for.
    pub short: String,
}

impl Variant {
    /// What a tile's label row says: its own change, and how many more came with it ("Dice +1"),
    /// since the row has room for one; the Info View lists them.
    pub(crate) fn label_row(&self) -> String {
        let more = self.label.split("; ").count().saturating_sub(self.short.split("; ").count());
        if more > 0 { format!("{} +{more}", self.short) } else { self.short.clone() }
    }
}

/// The kind and vibe of the round's tile a picked look is; None for a look the round did not offer.
pub type Offered = Option<(Kind, Vibe)>;

/// Jam's state. None of it is in the show: Heat and the locks are how this night is played.
pub struct Jam {
    pub on: bool,
    /// The id of the layer Jam played on while last shown: Jam autopilot plays on there while Classic
    /// shows, whatever layer is picked (user, 2026-12-18). By id, so a layer moved meanwhile is followed.
    pub layer: Option<u32>,
    /// How far the tiles stray from the live look, 0..1.
    pub heat: f32,
    /// How colourful a look the tiles go for, -1..1: below 0 black and white patterns and paler
    /// looks, above colourful sources with their tiles' colours further apart round the wheel, 0 the
    /// live colours (`Mood`).
    pub colour: f32,
    /// How bright a look the tiles go for, -1..1: below 0 dark and moody, above bright and full, 0
    /// as they come (user, 2026-11-15; `Mood`).
    pub light: f32,
    /// The kinds that stay as they are, by `Kind::ALL`.
    pub locks: [bool; 4],
    /// Counts up with every pick and Reroll: the same seed gives the same tiles.
    pub seed: u64,
    /// The energy every tile takes, when one is picked in the bar; None gives each vibe two tiles.
    pub focus: Option<Vibe>,
    /// The highest seed handed out, so a pick after Back gets a seed no tiles had yet.
    pub top: u64,
    /// What Back (Undo) goes back to, oldest first: the round before each pick, Reroll and tile
    /// voted down (user, 2026-11-16: Undo must revert those too), so Back shows the same eight again.
    pub trail: Vec<Been>,
    /// What Back left, for Forward; a new pick, Reroll or vote down empties it.
    pub ahead: Vec<Been>,
    /// Tiles held as they are through picks and Rerolls, until picked or let go.
    pub held: Vec<(usize, Variant)>,
    /// A picked look waiting for its beat (Launch): the beat, the tile, the look, its label, and
    /// which of the round's tiles it is.
    pub queued: Option<(f64, usize, Clip, String, Offered)>,
    /// Tiles a generator or an effect was dropped on, under the seed they were dropped at: such a
    /// tile shows its look with that added until the next pick or Reroll.
    pub added: Vec<(u64, usize, Variant)>,
    /// The last pick, for a favourite of the look it put live (`favourites::Pick`).
    pub last: Option<crate::favourites::Pick>,
    /// The votes of this session: the round's seed, the tile and 1 (more like this) or -1 (less).
    pub votes: Vec<(u64, usize, i8)>,
    /// A vote button pressed this frame, for `jam_view` to apply: the tile and the way.
    pub voting: Option<(usize, i8)>,
    /// A tile's star pressed this frame, for `jam_view` to make its look a favourite.
    pub starring: Option<usize>,
    /// Draws handed out to tiles voted down (`App::jam_redraw`), past the two steering uses, so a
    /// redrawn tile never comes back as one shown before.
    pub redrawn: u64,
    /// The last tile voted down and redrawn (`App::jam_redraw`): the round's seed, the tile, every
    /// fresh draw it chose among with its steering score, and when. Until `tiles::SWAPS_FOR` after,
    /// the tile goes to the draw whose look the shape likes best once all are measured (`App::jam_steer`).
    pub redraw: Option<Redraw>,
    /// The tiles of this session the user retagged: the round's seed, the tile and the vibe it feels like.
    pub retagged: Vec<(u64, usize, Vibe)>,
    /// A vibe chosen in a tile's tag menu this frame, for `jam_view` to apply.
    pub retagging: Option<(usize, Vibe)>,
    /// The profile's choice for round `seed` (`tiles::steer`): for each tile, whether it is the
    /// second draw, and the chance the draw shown had.
    pub steered: Option<(u64, Vec<(bool, f32)>)>,
    /// When the round of seed `seed` was first steered, while its tiles may still swap to the
    /// other draw (`tiles::SWAPS_FOR`); None for a round brought back by Back or Forward, which stays.
    pub steer_since: Option<(u64, Option<std::time::Instant>)>,
    /// The tile under the pointer last frame, which never swaps under it.
    pub hovered: Option<usize>,
    /// The profile's steering score of each draw scored this round (`App::jam_steer`), kept so
    /// the draws aren't scored again every frame while they may swap: 0.9 ms a frame for 16.
    pub steer_scores: Vec<(Clip, f32)>,
    /// Where the retags had put the generators and effects when this round was made: a retag moves
    /// them for the next round, not the eight on offer.
    pub homes: Homes,
    /// What a pick may still cost the frame when this round was made (Settings › Benchmark): taken
    /// with the seed, so a frame time wobbling about the limit never changes the eight on offer.
    pub room: Room,
    /// The round written to the log last (`log::Event::Round`), so the same tiles are written once.
    pub logged: Option<log::Event>,
    /// The log could not be written, which is said once.
    pub log_failed: bool,
    /// This run's `log::Event::Start` is written.
    pub started: bool,
    /// What the hand does beside the tiles, on its way to the log (`night.rs`).
    pub night: night::Night,
    /// The colour scheme Colour pulls the tiles towards (`scheme.rs`), 0 to `OWN_COLOURS` colours; empty, none.
    pub scheme: Vec<scheme::Rgb>,
    /// A Steal on its way.
    pub stealing: Option<scheme::Stealing>,
    /// Where a mapped Hue fader turns the scheme from, and what it made of it last (`App::jam_hue`).
    pub hue_base: Option<(Vec<scheme::Rgb>, Vec<scheme::Rgb>)>,
    /// When the last hand Reroll was, while no pick came after it: a Reroll soon after another goes
    /// on a run (`App::jam_reroll`).
    pub rerolled: Option<std::time::Instant>,
    /// Rounds made by a Reroll or a run of them, by seed: the Heat they add and the sources and effects they
    /// leave out, those the rounds turned down brought (user's log, 2026-11-16..18: 1.5 Rerolls a
    /// pick, runs of 15 to 25 in under 40 s). Kept by seed so Back shows a round's tiles as they were.
    pub strays: Vec<(u64, f32, Vec<&'static str>)>,
    /// The last generator look Jam worked from on each layer (by `Layer::id`): where the tiles start
    /// once the layer plays a clip Jam can't vary, such as a picked 3D tile (`App::jam_start`).
    pub played: Vec<(u32, Clip)>,
    /// The cameras, Kinect feeds and files the show's clips play (`media_in`), which Source tiles may swap
    /// to: taken with the seed, so a pick landing never changes the eight on offer.
    pub media: Vec<Clip>,
}

/// A round as Back or Forward brings it again: the look the tiles were around, their seed, the
/// tiles changed by hand (`Jam::added`) and the profile's choice among the draws (`Jam::steered`).
#[derive(Clone)]
pub struct Been {
    pub look: Clip,
    pub seed: u64,
    pub added: Vec<(usize, Variant)>,
    pub steered: Option<(u64, Vec<(bool, f32)>)>,
    /// The tile voted down to leave this round: going back to it takes that vote back.
    pub voted_down: Option<usize>,
}

impl Default for Jam {
    fn default() -> Self {
        Jam {
            on: false,
            layer: None,
            heat: 0.35,
            colour: COLOUR,
            light: 0.0,
            locks: [false; 4],
            seed: 1,
            focus: None,
            top: 1,
            trail: Vec::new(),
            ahead: Vec::new(),
            held: Vec::new(),
            queued: None,
            added: Vec::new(),
            last: None,
            votes: Vec::new(),
            voting: None,
            starring: None,
            redrawn: 0,
            redraw: None,
            retagged: Vec::new(),
            retagging: None,
            homes: Homes::default(),
            room: Room::default(),
            steered: None,
            steer_since: None,
            hovered: None,
            steer_scores: Vec::new(),
            logged: None,
            log_failed: false,
            started: false,
            night: night::Night::default(),
            scheme: Vec::new(),
            stealing: None,
            hue_base: None,
            rerolled: None,
            strays: Vec::new(),
            played: Vec::new(),
            media: Vec::new(),
        }
    }
}

impl Jam {
    /// The tiles of the round on offer, draw `draw` around `base`, with every vibe when `focus` is
    /// None, and with a Reroll run's stray (`strays`) where the round has one.
    pub fn variants(&self, draw: u64, base: &Clip, focus: Option<Vibe>) -> Vec<Variant> {
        self.variants_at(draw, base, focus, [self.heat, self.colour, self.light])
    }

    /// `variants` as they would be at Heat, Colour and Light `mood`: Autopilot measures the round its
    /// next plan will draw before it moves them (`autopilot_to_measure`).
    pub fn variants_at(&self, draw: u64, base: &Clip, focus: Option<Vibe>, [heat, colour, light]: [f32; 3]) -> Vec<Variant> {
        let (bump, avoid) =
            self.strays.iter().find(|(seed, ..)| *seed == self.seed).map_or((0.0, &[][..]), |(_, bump, avoid)| (*bump, &avoid[..]));
        let heat = (heat + bump).min(1.0);
        variants_in(
            &self.homes,
            draw,
            base,
            self.seed,
            heat,
            colour,
            light,
            self.locks,
            focus,
            &self.scheme,
            avoid,
            &self.room,
            &self.media,
        )
    }

    /// The vote tile `tile` has in the round on offer: 1, -1 or 0 for none.
    pub fn vote(&self, tile: usize) -> i8 {
        self.votes.iter().find(|(seed, voted, _)| *seed == self.seed && *voted == tile).map_or(0, |(.., way)| *way)
    }

    /// The vibe tile `tile` of the round on offer was retagged as, if it was.
    pub fn retagged(&self, tile: usize) -> Option<Vibe> {
        self.retagged.iter().find(|(seed, retagged, _)| *seed == self.seed && *retagged == tile).map(|(.., vibe)| *vibe)
    }

    /// The round on offer as Back would bring it again, around `look`.
    pub fn been(&self, look: Clip) -> Been {
        let added = self.added.iter().filter(|(seed, ..)| *seed == self.seed).map(|(_, tile, variant)| (*tile, variant.clone())).collect();
        let steered = self.steered.clone().filter(|(seed, ..)| *seed == self.seed);
        Been { look, seed: self.seed, added, steered, voted_down: None }
    }

    /// Leave the round on offer for good (`been`): Back can bring it again, Forward has nothing left.
    pub fn leave(&mut self, been: Been) {
        self.trail.push(been);
        let extra = self.trail.len().saturating_sub(TRAIL);
        self.trail.drain(..extra);
        self.ahead.clear();
    }

    /// A seed no tiles had yet, made with the generators and effects where `homes` puts them, what
    /// fits in `room` and the media `show` plays.
    pub(crate) fn turn(&mut self, homes: Homes, room: Room, show: &Show) {
        self.top = self.top.max(self.seed) + 1;
        self.seed = self.top;
        self.homes = homes;
        self.room = room;
        self.media = media_in(show);
    }
}

fn generator(clip: &Clip) -> Option<&'static GeneratorDef> {
    // a 3D clip is labelled with its source's name, which may be a generator's
    let plain = clip.patch.is_none()
        && clip.video.is_none()
        && clip.text.is_none()
        && clip.feed.is_none()
        && clip.shape.is_none()
        && clip.object.is_none();
    // an FFGL source too, made a generator (`plugins::generator`), so Jam moves its own values
    crate::plugins::generator(&clip.generator).filter(|_| plain && !clip.fx)
}

/// What a media look has in place of a generator: no values for Jam to move, so its Shape and
/// Motion tiles move the chain's (user, 2026-12-04).
static MEDIA: GeneratorDef = GeneratorDef { name: "", params: &[], look: "", about: "", wgsl: "" };

/// Whether `clip` plays a camera, a Kinect feed, a video, an image or a folder of images: a look Jam
/// varies though no generator draws it (user, 2026-12-04). Its label is the file's name, so it is
/// never looked up among the generators.
pub(crate) fn plays_media(clip: &Clip) -> bool {
    (clip.feed.is_some() || clip.video.is_some())
        && clip.patch.is_none()
        && clip.text.is_none()
        && clip.shape.is_none()
        && clip.object.is_none()
        && !clip.fx
}

/// What Jam varies `clip` as: its generator, or `MEDIA`; None for a look it can't vary.
fn varies(clip: &Clip) -> Option<&'static GeneratorDef> {
    generator(clip).or_else(|| plays_media(clip).then_some(&MEDIA))
}

/// Whether two looks play the same source: the same generator, or the same feed or file.
fn same_source(a: &Clip, b: &Clip) -> bool {
    (&a.generator, &a.video, a.feed, &a.device) == (&b.generator, &b.video, b.feed, &b.device)
}

/// Each camera, Kinect feed and file the deck shown plays, once, in the deck's order.
fn media_in(show: &Show) -> Vec<Clip> {
    let mut media: Vec<Clip> = Vec::new();
    for clip in show.layers.iter().flat_map(|layer| layer.clips.iter().flatten()).filter(|clip| plays_media(clip)) {
        if !media.iter().any(|had| same_source(had, clip)) {
            media.push(clip.clone());
        }
    }
    media
}

/// `clip` playing `from`'s source with its own chain: the feed or file, its values and how it moves through
/// it. Values are kept by position, so none go along from the source before.
fn take_source(clip: &mut Clip, from: &Clip) {
    clip.generator = from.generator.clone();
    clip.video = from.video.clone();
    clip.feed = from.feed;
    clip.device = from.device.clone();
    clip.transport = from.transport.clone();
    clip.params = from.params.clone();
}

/// Where Jam starts on a layer with nothing to vary, no favourite to start from and Solid or
/// Gradient armed (`App::jam_start`).
pub(crate) const START: &str = "Tunnel";

/// The sources and effects `tiles` brought that `base` doesn't have: what a Reroll turned down.
pub(crate) fn brought(base: &Clip, tiles: &[Variant]) -> Vec<&'static str> {
    let mut names = Vec::new();
    for clip in tiles.iter().map(|tile| &tile.clip) {
        let source = generator(clip).filter(|_| clip.generator != base.generator).map(|def| def.name);
        let effects = (clip.effects.iter()).filter(|effect| base.effects.iter().all(|had| had.kind != effect.kind)).filter_map(|effect| {
            let plugin = || engine::ffgl::parse(&effect.kind).map(|_| crate::plugins::interned(&effect.kind));
            EFFECTS.iter().find(|def| def.name == effect.kind).map(|def| def.name).or_else(plugin)
        });
        for name in source.into_iter().chain(effects) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    names
}

impl crate::App {
    /// The layer Jam plays on: the selected one, but while Jam autopilot plays unseen the one it
    /// played on last (`Jam::layer`), so it never moves to a layer picked in Classic.
    pub(crate) fn jam_layer(&self, show: &Show) -> usize {
        let unseen = self.jam_plays_unseen().then(|| self.jam_last_layer(show)).flatten();
        unseen.unwrap_or(self.selected)
    }

    /// Where `Jam::layer` is in the show, if it still is.
    pub(crate) fn jam_last_layer(&self, show: &Show) -> Option<usize> {
        self.jam.layer.and_then(|id| show.layers.iter().position(|layer| layer.id == id))
    }
}

/// The look Jam works from: the generator or media clip the layer plays, if it plays one.
pub fn base(show: &Show, layer: usize) -> Option<&Clip> {
    show.layers.get(layer)?.live().filter(|clip| varies(clip).is_some())
}

fn folder(name: &str) -> Option<usize> {
    SOURCE_FOLDERS.iter().position(|(_, _, names)| names.contains(&name))
}

fn one<T: Copy>(rng: &mut Rng, of: &[T]) -> Option<T> {
    of.get(((rng.next() * of.len() as f32) as usize).min(of.len().saturating_sub(1))).copied()
}

fn source_name(source: Source) -> String {
    match source {
        Source::Lfo => "LFO".into(),
        // its Debug form carries its times, which would make every tuning a feature of its own
        Source::Envelope(_) => "Envelope".into(),
        _ => format!("{source:?}"),
    }
}

// Taste (user, 2026-11-15: "more tasteful & interesting combos"). The rules below are the Agent
// brief's TASTE section made mechanical: one effect per job in a chain, in an order that builds,
// no effect that repeats or erases what its source already does, one hit on the kick and the rest
// drifting or changing every few bars, palettes of one or two hues that run dark to light.

/// `look` with what was dragged onto it from the browser: a generator takes the source's place
/// and keeps the effects, an effect goes into the chain at its job's place. None for anything else.
pub fn dropped(look: &Clip, drag: &Drag) -> Option<(Clip, String)> {
    match drag {
        Drag::Source(index) => {
            let def = GENERATORS.get(*index)?;
            let clip = Clip { effects: look.effects.clone(), colours: look.colours.clone(), ..Clip::new(def.name) };
            Some((clip, format!("{} → {}", crate::plugins::shown(&look.generator), def.name)))
        }
        Drag::PluginSource(kind) => {
            let clip = Clip { effects: look.effects.clone(), colours: look.colours.clone(), ..Clip::new(kind) };
            Some((clip, format!("{} → {}", crate::plugins::shown(&look.generator), crate::plugins::shown(kind))))
        }
        Drag::Effect(name) if name == STROBE => None,
        Drag::Effect(name) => {
            let mut clip = Clip { name: None, ..look.clone() };
            insert(&mut clip.effects, Effect::new(name)?);
            Some((clip, format!("+ {name}")))
        }
        _ => None,
    }
}

/// The eight tiles around `base`. A locked kind's tiles go to the kinds still free. With a
/// `focus` every tile takes that vibe, else each vibe gets two. `colours` and `light` (each -1..1)
/// are the mood: what sort of look the tiles go for (`Mood`), then their tint and tone. With the
/// vibes' lists as sorted by hand; `variants_in` with the user's retags, and another `draw` of
/// the same seed: other tiles of the same kinds and vibes, for the profile to choose among (0 is these).
#[cfg(test)]
pub fn variants(base: &Clip, seed: u64, heat: f32, colours: f32, light: f32, locks: [bool; 4], focus: Option<Vibe>) -> Vec<Variant> {
    variants_in(&Homes::default(), 0, base, seed, heat, colours, light, locks, focus, &[], &[], &Room::default(), &[])
}

#[allow(clippy::too_many_arguments)]
pub fn variants_in(
    homes: &Homes,
    draw: u64,
    base: &Clip,
    seed: u64,
    heat: f32,
    colours: f32,
    light: f32,
    locks: [bool; 4],
    focus: Option<Vibe>,
    scheme: &[scheme::Rgb],
    avoid: &[&'static str],
    room: &Room,
    media: &[Clip],
) -> Vec<Variant> {
    let free: Vec<Kind> = Kind::ALL.into_iter().zip(locks).filter(|(_, locked)| !locked).map(|(kind, _)| kind).collect();
    let free = if free.is_empty() { Kind::ALL.to_vec() } else { free };
    let vibes = focus.map_or_else(|| vibes(seed), |vibe| [vibe; 8]);
    let moves = !locks[3];
    let anchor = anchor(base, seed);
    // a scheme pulling hard keeps out the effects that colour on their own
    let mood = Mood { scheme: !scheme.is_empty() && colours >= scheme::SCHEME_WINS, ..Mood::new(light, colours, &base.generator) };
    // what the tiles before offered, so the next brings something else, and what a Reroll run turned down
    let mut used: Vec<&'static str> = avoid.to_vec();
    // a camera or a file is left only by a Source tile, never as another kind's extra change, or most of the
    // eight swapped it away (2026-12-04: 167 of 312 tiles)
    let also_swaps = !plays_media(base);
    (TILES.iter().enumerate())
        .map(|(tile, (kind, bold))| {
            let vibe = vibes[tile];
            // the first tile of each vibe keeps to it however hot, so every energy is offered (user,
            // 2026-11-15); the second may stray with Heat
            let strict = !vibes[..tile].contains(&vibe);
            // xorshift's first numbers of neighbouring seeds are close: run it in before use
            let mut rng = Rng((seed.wrapping_mul(0x9e37_79b9_7f4a_7c15)
                ^ (tile as u64 + 1).wrapping_mul(0xd1b5_4a32_d192_ed03)
                ^ draw.wrapping_mul(0x94d0_49bb_1331_11eb))
                | 1);
            (0..4).for_each(|_| _ = rng.next());
            let (kind, bold) = if free.contains(kind) { (*kind, *bold) } else { (free[tile % free.len()], rng.next() < 0.5) };
            let mut clip = Clip { name: None, ..base.clone() };
            settle_jumps(&mut clip);
            // the mood brings other sources in other kinds' tiles too (Light: brighter or darker looks than the live
            // one), on numbers of its own so that the mood at 0 leaves every tile as it was
            let mut swap = Rng(rng.0 ^ 0x6a09_e667_f3bc_c909);
            let gives_way =
                kind != Kind::Source && also_swaps && free.contains(&Kind::Source) && swap.next() < mood.gives_way(&base.generator);
            let swapped = gives_way
                .then(|| {
                    change(&mut clip, Kind::Source, swap.next() < 0.5, vibe, heat, strict, mood, homes, room, media, &mut used, &mut swap)
                })
                .flatten();
            // a kind with nothing left to change (nothing strong to reshape, every value moving) hands the tile to
            // another free kind, a new effect first, then the one that always has something
            let mut label = change(&mut clip, kind, bold, vibe, heat, strict, mood, homes, room, media, &mut used, &mut rng);
            for instead in [Kind::Effects, Kind::Source].into_iter().filter(|other| *other != kind && free.contains(other)) {
                if label.is_none() {
                    label = change(&mut clip, instead, bold, vibe, heat, strict, mood, homes, room, media, &mut used, &mut rng);
                }
            }
            let mut label =
                label.or_else(|| change(&mut clip, Kind::Shape, true, vibe, heat, strict, mood, homes, room, media, &mut used, &mut rng));
            let short = label.clone().or(swapped.clone());
            if let Some(swapped) = swapped {
                label = Some(label.map_or(swapped.clone(), |own| format!("{own}; {swapped}")));
            }
            // hotter tiles change more kinds besides their own, drawn in a random order
            let mut others: Vec<Kind> =
                free.iter().copied().filter(|other| *other != kind && (also_swaps || *other != Kind::Source)).collect();
            for at in (1..others.len()).rev() {
                others.swap(at, ((rng.next() * (at + 1) as f32) as usize).min(at));
            }
            let more = MORE_CHANGES.iter().filter(|from| heat >= **from).count();
            for second in others.into_iter().take(more) {
                if let Some(more) =
                    change(&mut clip, second, rng.next() < 0.5, vibe, heat, strict, mood, homes, room, media, &mut used, &mut rng)
                {
                    label = Some(label.map_or(more.clone(), |first| format!("{first}; {more}")));
                }
            }
            // on numbers of its own, so the tiles of looks without a tunnel stay as they were
            curve(&mut clip, base, &mut Rng(rng.0 ^ 0x1405_7b7e_f767_814f));
            // what the vibe never has goes, even where the live look brought it
            for gone in calm(&mut clip, vibe) {
                label = Some(label.map_or(gone.clone(), |changed| format!("{changed}; {gone}")));
            }
            if moves {
                pace(&mut clip, vibe);
                kick(&mut clip, vibe);
                tunnel(&mut clip, base, vibe);
            }
            // its own random numbers, so the colours don't shuffle the changes above as the slider moves
            let mut tint = Rng(rng.0 ^ 0x5851_f42d_4c95_7f2d);
            let tinted = if colours >= 0.0 {
                colour(&mut clip, tile, seed, anchor, colours, vibe, scheme, &mut tint)
            } else {
                drain(&mut clip, -colours, &mut tint)
            };
            if let Some(colour) = tinted {
                label = Some(label.map_or(colour.clone(), |changed| format!("{changed}; {colour}")));
            }
            // a tile that kept the live source gets its tone moved, on numbers of its own; one with another source
            // has its light in that source's look
            let mut lit = Rng(rng.0 ^ 0x2127_599b_f432_5c37);
            let kept = same_source(&clip, base);
            if let Some(way) = lighten(&mut clip, if kept { light } else { 0.0 }, &mut lit) {
                label = Some(label.map_or(way.clone(), |changed| format!("{changed}; {way}")));
            }
            refuse(&mut clip, base, homes);
            let label = label.unwrap_or_else(|| "Same".into());
            let short = short.unwrap_or_else(|| label.split("; ").next().unwrap_or_default().to_string());
            Variant { kind, vibe, clip, label, short }
        })
        .collect()
}

/// Put a look on the layer with its transition: over the Jam clip it plays, else as a new Jam clip
/// in its first empty slot (a new column when it has none), which then plays. The clip the layer played before stays in its slot.
pub fn land(show: &mut Show, layer: usize, clip: Clip, now: &Signals) -> Result<(), String> {
    // a look copied from a clip with its own Transition in would bring that along and overrule the layer's,
    // the one the Jam bar sets
    let mut clip = Clip { name: Some(next_jam_name(show)), transition: None, ..clip };
    without_strobe(&mut clip);
    let lane = show.layers.get_mut(layer).ok_or("There is no layer to jam on")?;
    let jam_slot = lane.playing.filter(|column| lane.clips.get(*column).is_some_and(|slot| slot.as_ref().is_some_and(is_jam)));
    if let Some(column) = jam_slot {
        // replaced in place, it stays the Jam clip it was ("Jam 2" stays "Jam 2")
        clip.name = lane.clips[column].as_ref().and_then(|old| old.name.clone());
        // the same slot goes on playing, which `clips::start_fades` takes for no change: the transition starts here
        let mut transition = lane.transition_to(Some(&clip));
        if lane.clips[column].as_ref().is_some_and(|old| carries_on(old, &clip)) {
            transition = clips::without_difference(transition);
        }
        let old = lane.clips[column].replace(clip);
        // picked again while a transition still runs: it goes on from the picture as it is, not from where it was headed
        let running = lane.fade.take();
        lane.fade = (!transition.cuts()).then(|| Fade::after(running, old, lane.clock, transition, now));
        return Ok(());
    }
    // a row filled to its end gets a new column (user, 2026-11-15: no error mid-set)
    let column = structure::free_slot(show, layer).ok_or("There is no layer to jam on")?;
    let lane = &mut show.layers[layer];
    lane.clips[column] = Some(clip);
    lane.playing = Some(column);
    Ok(())
}

/// The Strobe effect, which no Jam look carries: the strobe is a switch over the whole output
/// (`Master::strobe`, S), never suggested, picked or learnt (user, 2026-11-22).
pub(crate) const STROBE: &str = "Strobe";

/// `clip` without a Strobe in its chain; whether it had one.
pub(crate) fn without_strobe(clip: &mut Clip) -> bool {
    let had = clip.effects.len();
    clip.effects.retain(|effect| effect.kind != STROBE);
    clip.effects.len() != had
}

fn is_jam(clip: &Clip) -> bool {
    jam_number(clip).is_some()
}

/// Whether Jam clip `is`, coming in over `was`, plays on from the same camera or the same place in
/// the same file (user, 2026-12-04: a pick that keeps the video carries on, it never starts it again).
pub(crate) fn carries_on(was: &Clip, is: &Clip) -> bool {
    is_jam(is) && plays_media(is) && same_source(was, is)
}

/// Which Jam clip `clip` is: "Jam" the first, "Jam 2" the second and so on (user, 2026-11-23:
/// several all read "Jam"); None for any other name.
fn jam_number(clip: &Clip) -> Option<u32> {
    match clip.name.as_deref()?.strip_prefix(NAME)? {
        "" => Some(1),
        rest => rest.strip_prefix(' ').filter(|n| n.bytes().all(|b| b.is_ascii_digit()))?.parse().ok().filter(|n| *n >= 2),
    }
}

/// The name a new Jam clip gets: one past the highest of the deck shown.
fn next_jam_name(show: &Show) -> String {
    match show.layers.iter().flat_map(|layer| layer.clips.iter().flatten()).filter_map(jam_number).max() {
        None => NAME.into(),
        Some(highest) => format!("{NAME} {}", highest + 1),
    }
}

/// The newest Jam clip of the deck shown, by its number.
pub(crate) fn newest_jam(show: &Show) -> Option<clips::Slot> {
    let numbered = show.layers.iter().enumerate().flat_map(|(layer, lane)| {
        lane.clips.iter().enumerate().filter_map(move |(column, clip)| Some((jam_number(clip.as_ref()?)?, (layer, column))))
    });
    numbered.max_by_key(|(number, _)| *number).map(|(_, at)| at)
}

/// A look in a line: its source, its effects and what moves.
pub(crate) fn summary(clip: &Clip) -> String {
    let moving = clip.params.iter().filter(|param| param.modulation.is_some()).count();
    let mut parts = vec![clip.generator.clone()];
    parts.extend(clip.effects.iter().map(|effect| effect.kind.clone()));
    let chain = parts.join(" → ");
    if moving > 0 { format!("{chain}, {moving} moving") } else { chain }
}

impl App {}

#[cfg(test)]
mod judge;
#[cfg(test)]
mod sheets;
#[cfg(test)]
mod tests;
