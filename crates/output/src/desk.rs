//! The lights desk: groups of lights in an order, presets (colour,
//! position, beam), chases, moves, and the pads that play them on the Lights tab's Play live page.
//! Saved with the rig (`Rig::groups` and the rest), so a venue's desk goes with its lights. Everything
//! names lights by `Fixture::id`, never by place, so reordering the rig moves nothing.
//!
//! What is playing is `PadsLive`: live state the UI writes and the "dmx" thread reads, never in the
//! setup (no undo step, no unsaved mark), as `LightsLive` is. The sender works the pads out with
//! `dmx::pads`, a pure function of the beat.
use crate::{Feature, Rig};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

mod live;
mod mend;
#[cfg(test)]
mod tests;
mod venue;

/// Steps a bar a chase may have.
pub const STEPS_A_BAR: [u16; 4] = [4, 8, 16, 32];
/// The longest chase or move, in beats.
pub const MOST_BEATS: f32 = 64.0;
/// Pads a row shows at once (as an 8-wide pad controller does); more page.
pub const ROW: usize = 8;
/// The group that always holds every light, as a desk's All group does (user, 2026-11-30): `mend_desk`
/// puts a light it lacks at its end, so a light added at the venue joins the chases on it.
pub const ALL_LIGHTS: &str = "All lights";
/// Seconds a fog machine may be on without a pause, by default (Decided 14, a guess).
pub const FOG_MAX_SECONDS: f32 = 10.0;

/// A named set of lights in an order (left to right, outside in): a chase runs along it, a move's
/// spread follows it. A light may be in several groups. Not `Fixture::group`, which is a slice group.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LightGroup {
    pub id: u32,
    pub name: String,
    /// `Fixture::id`s, in the group's order.
    pub lights: Vec<u32>,
    /// A kind's own group ("All pars"): `Rig::mend` makes one for each kind the rig has and keeps exactly
    /// that kind's lights in it (user, 2026-12-01: lights arrive grouped, so nothing waits on a group made
    /// by hand). By field, not by name, so a rename keeps it and a hand group called "Pars" is left alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<crate::LightKind>,
}

/// The name a kind's own group gets when it is made.
pub fn kind_group_name(kind: crate::LightKind) -> &'static str {
    match kind {
        crate::LightKind::Par => "All pars",
        crate::LightKind::PixelBar => "All bars",
        crate::LightKind::Strobe => "All strobes",
        crate::LightKind::Mover => "All movers",
        crate::LightKind::Fog => "All fog",
        crate::LightKind::Panel => "All panels",
    }
}

/// A stored colour, position or beam for the lights of its groups. Only what it stores changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub id: u32,
    pub name: String,
    /// The groups it was made for (`LightGroup::id`); a pad sends it to those of them in the reach.
    #[serde(default)]
    pub groups: Vec<u32>,
    #[serde(default)]
    pub arrive: Arrive,
    pub look: Look,
}

/// What a preset stores.
// a rig holds a handful of presets, each made once: the Colour variant's size does not matter
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Look {
    /// One colour, mixed per light from its emitters; a colour wheel takes the slot nearest it.
    Colour {
        colour: engine::Colour,
        /// More colours after `colour`, spread along the lights' cells in their groups' order: a palette
        /// ("Sunset") across the rig (user, 2026-12-01). Empty: one colour everywhere.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        more: Vec<engine::Colour>,
        /// White, amber and UV set by hand, 0..1; None works them out from the colour.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        extras: Option<[f32; 3]>,
        /// A colour wheel's slot picked by hand, per light (light id, slot index); else the nearest.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        wheel: Vec<(u32, u8)>,
    },
    /// Pan and tilt per light, focused by hand (Decided 7); a light without one is "not focused".
    Position {
        aims: Vec<Aim>,
        /// Which way a pad's glide turns pan to get here.
        #[serde(default)]
        way_round: WayRound,
    },
    /// The beam features it holds and their values, 0..1 of each feature's range, the same for every
    /// light that has the feature. What it leaves out stays as it was.
    Beam { values: Vec<(Feature, f32)> },
}

impl Look {
    pub fn kind(&self) -> PresetKind {
        match self {
            Look::Colour { .. } => PresetKind::Colour,
            Look::Position { .. } => PresetKind::Position,
            Look::Beam { .. } => PresetKind::Beam,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PresetKind {
    Colour,
    Position,
    Beam,
}

/// One light's pan and tilt in a position preset, 0..1 of its range as the head reads it before
/// Invert, Swap and the limits (the sender applies those, `aim_in`), so a re-hung head keeps its spots
/// once Invert is set.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Aim {
    pub light: u32,
    pub pan: f32,
    pub tilt: f32,
}

/// How a preset comes in when its pad starts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Arrive {
    #[default]
    Snap,
    /// Fades (a position: glides) over this many beats from what was there.
    Fade(f32),
}

impl Arrive {
    pub fn beats(self) -> f32 {
        match self {
            Arrive::Snap => 0.0,
            Arrive::Fade(beats) => beats,
        }
    }
}

/// Which way pan goes between two aims (a head with 540° of pan reaches most spots twice; Q6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum WayRound {
    /// Straight there along the head's own range.
    #[default]
    Shortest,
    Clockwise,
    Anticlockwise,
    /// On round the way it went last; read as Clockwise (shortcut: no memory of the last turn, stateless).
    KeepTurning,
}

/// Steps on the beat over a group's cells: a pixel bar's cells, or each light of the group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chase {
    pub id: u32,
    pub name: String,
    /// The group it plays on (`LightGroup::id`).
    pub group: u32,
    pub length_beats: f32,
    /// One of `STEPS_A_BAR`.
    pub steps_a_bar: u16,
    pub shape: ChaseShape,
    /// The painted steps, a row per cell and a column per step, 0..1. Kept when another shape is
    /// picked, so Own comes back to the last painting. Played on a group of another size it stretches.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub own: Vec<Vec<f32>>,
    /// Steps a comet's tail fades over.
    pub tail: f32,
    pub direction: Direction,
    /// Wings: the group mirrored round its middle.
    pub mirror: bool,
    /// Cells taken together, 1 or more.
    pub blocks: u16,
    /// Steps fade into each other rather than snap.
    pub fade: bool,
    pub colour: ChaseColour,
    /// The colour of a cell at rest; black leaves the level to the chase alone.
    pub unlit: engine::Colour,
}

/// The shapes a chase can be made from (the Chase board's tiles).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChaseShape {
    #[default]
    Comet,
    Sweep,
    Bounce,
    Centre,
    Build,
    OddEven,
    Sparkle,
    /// Every cell flashes on each kick and fades (user, 2026-12-01): worked out from the kick's age, so
    /// it stays a pure function as the rest.
    Kick,
    Own,
}

impl ChaseShape {
    pub const ALL: [ChaseShape; 9] = [
        ChaseShape::Comet,
        ChaseShape::Sweep,
        ChaseShape::Bounce,
        ChaseShape::Centre,
        ChaseShape::Build,
        ChaseShape::OddEven,
        ChaseShape::Sparkle,
        ChaseShape::Kick,
        ChaseShape::Own,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ChaseShape::Comet => "Comet",
            ChaseShape::Sweep => "Sweep",
            ChaseShape::Bounce => "Bounce",
            ChaseShape::Centre => "Centre",
            ChaseShape::Build => "Build",
            ChaseShape::OddEven => "Odd/even",
            ChaseShape::Sparkle => "Sparkle",
            ChaseShape::Kick => "Kick hit",
            ChaseShape::Own => "Own",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    #[default]
    Forward,
    Back,
    Bounce,
}

/// Where a chase's lit colour comes from.
// a rig has a few chases, so the room a colour takes in each costs nothing
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ChaseColour {
    Own(engine::Colour),
    /// A colour preset by id.
    Preset(u32),
    /// The picture's colour under each cell; the chase sets only the level.
    Picture,
}

/// Points visited in order on the beat by a group's movers, each light later by the spread.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Move {
    pub id: u32,
    pub name: String,
    pub group: u32,
    pub shape: MoveShape,
    /// Own points; for a formula shape the first point is its centre.
    pub points: Vec<MovePoint>,
    /// A formula shape's length; Own points' is the sum of their holds and glides.
    pub length_beats: f32,
    /// How far a formula shape reaches from its centre, in degrees.
    pub reach_degrees: f32,
    pub between: Between,
    /// Each light starts this share of a turn (360° the whole loop) after the one before it.
    pub spread_degrees: f32,
    /// Wings: the group's order runs in from both ends.
    pub mirror: bool,
    /// Scales each light's distance from its own centre of the move, 0..2.
    pub size: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum MoveShape {
    #[default]
    Own,
    Circle,
    Figure8,
    Sweep,
    Fan,
    Ballyhoo,
    Bounce,
    Cross,
}

impl MoveShape {
    pub const ALL: [MoveShape; 8] = [
        MoveShape::Circle,
        MoveShape::Figure8,
        MoveShape::Sweep,
        MoveShape::Fan,
        MoveShape::Ballyhoo,
        MoveShape::Bounce,
        MoveShape::Cross,
        MoveShape::Own,
    ];

    pub fn name(self) -> &'static str {
        match self {
            MoveShape::Own => "Own points",
            MoveShape::Circle => "Circle",
            MoveShape::Figure8 => "Figure 8",
            MoveShape::Sweep => "Sweep",
            MoveShape::Fan => "Fan",
            MoveShape::Ballyhoo => "Ballyhoo",
            MoveShape::Bounce => "Bounce",
            MoveShape::Cross => "Cross",
        }
    }
}

/// One point of a move: a position preset, held, then glided from to the next.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MovePoint {
    pub preset: u32,
    pub hold_beats: f32,
    pub glide_beats: f32,
    #[serde(default)]
    pub way_round: WayRound,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Between {
    Snap,
    #[default]
    Glide,
    /// Eased in and out.
    Curve,
}

/// One button on the Play live page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pad {
    pub id: u32,
    pub row: PadRow,
    /// Its place in the row, from 0 (`ROW` a page).
    pub slot: u16,
    pub does: Does,
    /// Its own name; empty shows the name of what it plays.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

/// The rows of Play live, top to bottom (Q4). One pad of a row plays at a time on the same lights.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PadRow {
    Colour,
    Position,
    Beam,
    Moves,
    Chases,
    Hold,
}

impl PadRow {
    pub const ALL: [PadRow; 6] = [PadRow::Colour, PadRow::Position, PadRow::Beam, PadRow::Moves, PadRow::Chases, PadRow::Hold];

    pub fn name(self) -> &'static str {
        match self {
            PadRow::Colour => "Colour",
            // a position preset is a spot in the UI (user, 2026-12-01)
            PadRow::Position => "Spots",
            PadRow::Beam => "Beam",
            PadRow::Moves => "Moves",
            PadRow::Chases => "Chases",
            PadRow::Hold => "Hold",
        }
    }

    /// The row a preset of this kind goes to.
    pub fn of(kind: PresetKind) -> PadRow {
        match kind {
            PresetKind::Colour => PadRow::Colour,
            PresetKind::Position => PadRow::Position,
            PresetKind::Beam => PadRow::Beam,
        }
    }
}

/// What a pad plays.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Does {
    Preset(u32),
    Chase(u32),
    Move(u32),
    /// On only while held (Dark: a toggle).
    Hold(Hold),
    /// Stops every pad of its row ("Picture" in the Colour row gives the colour back to the picture).
    Stop,
}

/// A hold pad: what it does to its group (every light without one) while held.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hold {
    pub action: HoldAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HoldAction {
    /// Full white (blinders).
    Full,
    /// Full white flashing at the strobe cap.
    Strobe,
    /// Dark.
    Out,
    /// Fog and fan on, cut after the bridge's `fog_max_seconds`.
    Fog,
    /// The Lights' Dark switched on each press.
    Dark,
}

impl HoldAction {
    pub fn name(self) -> &'static str {
        match self {
            HoldAction::Full => "Full white",
            HoldAction::Strobe => "Strobes",
            HoldAction::Out => "Out",
            HoldAction::Fog => "Fog",
            HoldAction::Dark => "Dark",
        }
    }
}

/// What plays now: never saved with the setup, never an undo step. The UI writes it, the "dmx"
/// thread reads it at each send.
#[derive(Clone, Debug, PartialEq)]
pub struct PadsLive {
    /// The pads on, oldest press first.
    pub on: Vec<PadOn>,
    /// Where colour, position and beam pads go.
    pub reach: Reach,
    /// Chases and moves run this many times as fast (¼ to 4).
    pub speed: f32,
    /// Moves reach this share of their size, 0..2.
    pub size: f32,
    /// Each group's level, 0..1 (left out: 1). A light in several takes the lowest.
    pub levels: Vec<(u32, f32)>,
    /// Presses counted, for "the pad started last wins".
    pub presses: u32,
    /// What Build shows on the lights while "Send while building" is on, over every pad.
    pub building: Option<PadOn>,
    /// A look tried from Build's sheet before it is kept: not in the rig, played as if it were (its id
    /// fresh, named by `building`), so trying one is no rig edit and no undo step.
    pub trial: Option<Trial>,
}

/// A chase, move or preset tried before it is kept.
// at most one at a time
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum Trial {
    Chase(Chase),
    Move(Move),
    Preset(Preset),
}

impl Trial {
    /// `rig` with the tried item in it.
    pub fn in_rig(&self, rig: &Rig) -> Rig {
        let mut rig = rig.clone();
        match self {
            Trial::Chase(chase) => rig.chases.push(chase.clone()),
            Trial::Move(movement) => rig.moves.push(movement.clone()),
            Trial::Preset(preset) => rig.presets.push(preset.clone()),
        }
        rig
    }

    pub fn does(&self) -> Does {
        match self {
            Trial::Chase(chase) => Does::Chase(chase.id),
            Trial::Move(movement) => Does::Move(movement.id),
            Trial::Preset(preset) => Does::Preset(preset.id),
        }
    }
}

impl Default for PadsLive {
    fn default() -> PadsLive {
        PadsLive { on: Vec::new(), reach: Reach::All, speed: 1.0, size: 1.0, levels: Vec::new(), presses: 0, building: None, trial: None }
    }
}

pub type SharedPadsLive = Arc<Mutex<PadsLive>>;

/// The groups colour, position and beam pads go to.
#[derive(Clone, Debug, PartialEq)]
pub enum Reach {
    All,
    /// These groups; none picked sends nowhere.
    Groups(Vec<u32>),
}

/// A pad that is on.
#[derive(Clone, Debug, PartialEq)]
pub struct PadOn {
    /// The pad (`Pad::id`); None for Build's preview.
    pub pad: Option<u32>,
    pub does: Does,
    /// The lights it plays on (`Fixture::id`), taken from the reach at the press for presets; empty for
    /// chases, moves and hold pads, which play on their own group.
    pub lights: Vec<u32>,
    /// The beat it starts at (the press put on the next beat, bar or phrase); waiting until then.
    pub start: f32,
    /// Its press, counted: the later wins.
    pub order: u32,
    /// Swapped out by another pad of its row: it stays under that pad's fade until this beat.
    pub until: Option<f32>,
}

/// The process's ids for lights and every desk item: never handed out twice in a run (as
/// `Show::fresh_id`), and kept above every id a file brought (`Rig::mend` raises it).
static NEXT_ID: AtomicU32 = AtomicU32::new(1);

pub fn fresh_id() -> u32 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

/// No later `fresh_id` hands out `id` or less.
fn seen_id(id: u32) {
    NEXT_ID.fetch_max(id.saturating_add(1), Ordering::Relaxed);
}

/// Unique non-zero ids in a list: 0 and the second of two alike get fresh ones.
fn unique_ids<T>(items: &mut [T], id: impl Fn(&mut T) -> &mut u32) {
    let mut seen = std::collections::HashSet::new();
    for item in items.iter_mut() {
        seen_id(*id(item));
    }
    for item in items.iter_mut() {
        let id = id(item);
        if *id == 0 || !seen.insert(*id) {
            *id = fresh_id();
            seen.insert(*id);
        }
    }
}

/// `x` within `range`; `otherwise` for NaN.
fn within(x: f32, range: std::ops::RangeInclusive<f32>, otherwise: f32) -> f32 {
    if x.is_nan() { otherwise } else { x.clamp(*range.start(), *range.end()) }
}

impl Default for Chase {
    fn default() -> Chase {
        Chase {
            id: 0,
            name: "Chase".into(),
            group: 0,
            length_beats: 4.0,
            steps_a_bar: 16,
            shape: ChaseShape::Comet,
            own: Vec::new(),
            tail: 4.0,
            direction: Direction::Forward,
            mirror: false,
            blocks: 1,
            fade: false,
            colour: ChaseColour::Own(engine::Colour::from([1.0, 1.0, 1.0])),
            unlit: engine::Colour::from([0.0, 0.0, 0.0]),
        }
    }
}

impl Default for Move {
    fn default() -> Move {
        Move {
            id: 0,
            name: "Move".into(),
            group: 0,
            shape: MoveShape::Own,
            points: Vec::new(),
            length_beats: 8.0,
            reach_degrees: 30.0,
            between: Between::Glide,
            spread_degrees: 0.0,
            mirror: false,
            size: 1.0,
        }
    }
}

impl Move {
    /// One time round, in beats.
    pub fn length(&self) -> f32 {
        match self.shape {
            MoveShape::Own => self.points.iter().map(|p| p.hold_beats + p.glide_beats).sum::<f32>(),
            _ => self.length_beats,
        }
    }
}

impl Chase {
    /// Steps a beat.
    pub fn steps_a_beat(&self) -> f32 {
        self.steps_a_bar as f32 / engine::beats_per_bar() as f32
    }

    /// Steps one time round.
    pub fn steps(&self) -> usize {
        ((self.length_beats * self.steps_a_beat()).round() as usize).max(1)
    }
}

/// When a press starts its pad (Q3): at once, or on the next beat, bar or phrase.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StartOn {
    Now,
    Beat,
    #[default]
    Bar,
    Phrase,
}

impl StartOn {
    pub const ALL: [StartOn; 4] = [StartOn::Now, StartOn::Beat, StartOn::Bar, StartOn::Phrase];

    pub fn name(self) -> &'static str {
        match self {
            StartOn::Now => "Now",
            StartOn::Beat => "Beat",
            StartOn::Bar => "Bar",
            StartOn::Phrase => "Phrase",
        }
    }

    /// The beat a press at `beat` starts on: the next whole beat, bar or phrase, or `beat` itself when it
    /// is on one already. shortcut: a phrase is 8 bars counted from beat 0, not Autopilot's reading of the
    /// music; take that reading once Autopilot shares it.
    pub fn start(self, beat: f32) -> f32 {
        let every = match self {
            StartOn::Now => return beat,
            StartOn::Beat => 1.0,
            StartOn::Bar => engine::beats_per_bar() as f32,
            StartOn::Phrase => 8.0 * engine::beats_per_bar() as f32,
        };
        // a press a hair after the downbeat still lands on it, as a hand means it to
        ((beat - 0.02) / every).ceil() * every
    }
}

/// What a press did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    /// It is on (or waiting for its start).
    On,
    /// It, or its row (a Stop pad), went off.
    Off,
    /// A preset pad with nothing in the reach to go to: nothing happened.
    Nowhere,
}

/// What `Rig::bring_desk` did: groups of the old desk that matched one here by name, of how many, and
/// the names that didn't.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Brought {
    pub matched: usize,
    pub groups: usize,
    pub unmatched: Vec<String>,
}
