//! The controls a `Target` names inside the app's own modes, whose state is the app's and not the
//! show's: the DMX lights and their desk, Autopilot and Jam.
use super::*;

/// The DMX lights' controls (Lights plan, M3). The master is the show's (`Master::lights`); the rest
/// are live state the app holds (`output::LightsLive`), so the app applies them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum LightsControl {
    /// The Lights master, a fader.
    Master,
    /// Every light dark, on each press (⇧B); Blackout takes screens and lights.
    Dark,
    /// Every light full white while held.
    FullWhite,
    /// Every light warm white, on each press.
    House,
    /// Moving heads dark, on each press.
    MoversOff,
    /// Strobe lights dark, on each press.
    StrobesOff,
    /// The lights desk's controls (`DeskControl`, coded in one number so the Agent's schema, at its
    /// limit, grows by one variant only): pads by row and slot, reach and level by group, the masters.
    Desk(u16),
}

/// What a `LightsControl::Desk` number names (lights desk D9). By position, as mapping files are: a pad
/// by its row and slot (a controller's grid), a group by its place in the rig's list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeskControl {
    /// A pad, by row (`output::PadRow::ALL`) and slot from 0.
    Pad {
        row: usize,
        slot: usize,
    },
    /// A reach toggle: All (None) or a group by place.
    Reach(Option<usize>),
    /// A group's level, by place: a fader.
    Level(usize),
    /// The Speed master: a fader, ¼× to 4×.
    Speed,
    /// The Size master: a fader.
    Size,
    ReleaseAll,
}

impl DeskControl {
    const REACH: u16 = 1000;
    const LEVEL: u16 = 2000;
    const SPEED: u16 = 3000;
    /// Slots a row may have in a number: ten pages of `output::ROW`.
    const SLOTS: u16 = 80;

    pub fn code(self) -> u16 {
        match self {
            DeskControl::Pad { row, slot } => row as u16 * Self::SLOTS + (slot as u16).min(Self::SLOTS - 1),
            DeskControl::Reach(None) => Self::REACH,
            DeskControl::Reach(Some(group)) => Self::REACH + 1 + group as u16,
            DeskControl::Level(group) => Self::LEVEL + group as u16,
            DeskControl::Speed => Self::SPEED,
            DeskControl::Size => Self::SPEED + 1,
            DeskControl::ReleaseAll => Self::SPEED + 2,
        }
    }

    pub fn of(code: u16) -> Option<DeskControl> {
        Some(match code {
            c if c < 6 * Self::SLOTS => DeskControl::Pad { row: (c / Self::SLOTS) as usize, slot: (c % Self::SLOTS) as usize },
            Self::REACH => DeskControl::Reach(None),
            c if c > Self::REACH && c < Self::LEVEL => DeskControl::Reach(Some((c - Self::REACH - 1) as usize)),
            c if (Self::LEVEL..Self::SPEED).contains(&c) => DeskControl::Level((c - Self::LEVEL) as usize),
            c if c == Self::SPEED => DeskControl::Speed,
            c if c == Self::SPEED + 1 => DeskControl::Size,
            c if c == Self::SPEED + 2 => DeskControl::ReleaseAll,
            _ => return None,
        })
    }

    pub fn name(self) -> String {
        match self {
            DeskControl::Pad { row, slot } => {
                format!("pad {} {}", output::PadRow::ALL.get(row).map_or("?", |r| r.name()).to_lowercase(), slot + 1)
            }
            DeskControl::Reach(None) => "reach all".into(),
            DeskControl::Reach(Some(group)) => format!("reach group {}", group + 1),
            DeskControl::Level(group) => format!("group {} level", group + 1),
            DeskControl::Speed => "speed".into(),
            DeskControl::Size => "size".into(),
            DeskControl::ReleaseAll => "release all".into(),
        }
    }
}

impl LightsControl {
    pub const ALL: [LightsControl; 6] = [
        LightsControl::Master,
        LightsControl::Dark,
        LightsControl::FullWhite,
        LightsControl::House,
        LightsControl::MoversOff,
        LightsControl::StrobesOff,
    ];

    pub fn name(self) -> String {
        match self {
            LightsControl::Master => "master",
            LightsControl::Dark => "dark",
            LightsControl::FullWhite => "full white (while held)",
            LightsControl::House => "house",
            LightsControl::MoversOff => "movers off",
            LightsControl::StrobesOff => "strobes off",
            LightsControl::Desk(code) => return DeskControl::of(code).map_or_else(|| "desk".into(), DeskControl::name),
        }
        .into()
    }

    /// Flips on each press rather than following the input.
    pub fn toggles(self) -> bool {
        !matches!(self, LightsControl::Master | LightsControl::FullWhite | LightsControl::Desk(_))
    }
}

/// Autopilot's controls (canvas, "Map targets"). Its state is the app's, so the app applies these.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum AutopilotControl {
    /// On or off, on each press.
    Toggle,
    /// Plan now and land on the next bar line.
    Next,
    /// Pass over what is planned.
    Skip,
    /// Hold, or let go, on each press.
    Hold,
    /// The phrase length, a fader over 4 to 32 bars.
    Every,
    /// Catch drops on or off, on each press.
    CatchDrops,
}

impl AutopilotControl {
    pub const ALL: [AutopilotControl; 6] = [
        AutopilotControl::Toggle,
        AutopilotControl::Next,
        AutopilotControl::Skip,
        AutopilotControl::Hold,
        AutopilotControl::Every,
        AutopilotControl::CatchDrops,
    ];

    pub fn name(self) -> &'static str {
        match self {
            AutopilotControl::Toggle => "on / off",
            AutopilotControl::Next => "next now",
            AutopilotControl::Skip => "skip",
            AutopilotControl::Hold => "hold",
            AutopilotControl::Every => "every",
            AutopilotControl::CatchDrops => "catch drops",
        }
    }
}

/// Jam's controls, each one an input can drive (user, 2026-11-15: "make all the jam controls / jam
/// in general mappable"). Jam's state is the app's, not the show's, so the app applies these.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum JamControl {
    /// Classic or Jam, on each press.
    Toggle,
    Heat,
    Colour,
    /// -1..1, spread over the input's 0..1, so a fader's middle is 0.
    Light,
    Reroll,
    Back,
    Keep,
    /// Make the live look a favourite, or no longer one (`favourites`).
    Favourite,
    /// Lock or free a part of the look, by `jam::Kind::ALL`, on each press.
    Lock(usize),
    /// The look Back left.
    Forward,
    /// Give every tile a vibe, by `jam::Vibe::ALL`; a press on the one they have frees them.
    Focus(usize),
    /// Take the colour scheme from the picture on the output.
    Steal,
    /// Tiles chosen by the taste profile, or not, on each press.
    Steer,
    /// Give Heat, Colour, Light and Time back to Autopilot after a hand took them.
    FromMusic,
    /// No colour scheme.
    ClearScheme,
    /// Turn the colour scheme round the wheel, a fader over 0..1.
    Hue,
    /// Rate the last pick, the user's or Autopilot's: good (I'd have picked it too) or bad.
    Good,
    Bad,
    /// The last pick is wrong for the energy, not ugly: learnt for that vibe alone.
    WrongVibe,
    /// A vote on tile n (0..8): more like it, or less like it, which redraws it (user's log,
    /// 2026-11-16..18: 659 votes down, all by pointing at the tile's corner).
    More(usize),
    Less(usize),
    /// Pick tile n (0..8) of whichever Jam shows, Perform's or the 3D tab's; nothing elsewhere.
    /// Keys 1 to 8 reach the tiles through `Target::Column`, which fires columns in Classic.
    Pick(usize),
    /// Call off the pick waiting for its beat or bar, so nothing lands.
    Unpick,
    /// Make tile n's look a favourite without picking it, or no longer one (the tile's star).
    Star(usize),
}

impl JamControl {
    /// Every Jam control, in the bar's order.
    pub fn all() -> Vec<JamControl> {
        let mut all = vec![JamControl::Toggle, JamControl::Heat, JamControl::Colour, JamControl::Light];
        all.extend((0..crate::jam::Kind::ALL.len()).map(JamControl::Lock));
        all.extend((0..crate::jam::Vibe::ALL.len()).map(JamControl::Focus));
        all.push(JamControl::Steer);
        all.extend((0..8).map(JamControl::Pick));
        all.push(JamControl::Unpick);
        all.extend((0..8).map(JamControl::Star));
        all.extend([JamControl::Back, JamControl::Forward, JamControl::Reroll, JamControl::Keep, JamControl::Favourite]);
        all.extend([JamControl::Good, JamControl::Bad, JamControl::WrongVibe]);
        all.extend((0..8).map(JamControl::More));
        all.extend((0..8).map(JamControl::Less));
        all.extend([JamControl::Steal, JamControl::ClearScheme, JamControl::Hue, JamControl::FromMusic]);
        all
    }

    pub fn name(self) -> String {
        match self {
            JamControl::Toggle => "Classic / Jam".into(),
            JamControl::Heat => "heat".into(),
            JamControl::Colour => "colour".into(),
            JamControl::Light => "light".into(),
            JamControl::Reroll => "reroll".into(),
            JamControl::Back => "back".into(),
            JamControl::Forward => "forward".into(),
            JamControl::Focus(vibe) => {
                format!("all {}", crate::jam::Vibe::ALL.get(vibe).map_or("one vibe", |vibe| vibe.name()).to_lowercase())
            }
            JamControl::Keep => "keep".into(),
            JamControl::Steal => "steal the colours".into(),
            JamControl::ClearScheme => "clear the scheme".into(),
            JamControl::Hue => "scheme hue".into(),
            JamControl::Steer => "steer by taste".into(),
            JamControl::FromMusic => "from music".into(),
            JamControl::Favourite => "favourite".into(),
            JamControl::Good => "good pick".into(),
            JamControl::Bad => "bad pick".into(),
            JamControl::WrongVibe => "wrong vibe".into(),
            JamControl::More(tile) => format!("more like tile {}", tile + 1),
            JamControl::Less(tile) => format!("less like tile {}", tile + 1),
            JamControl::Pick(tile) => format!("pick tile {}", tile + 1),
            JamControl::Unpick => "call the waiting pick off".into(),
            JamControl::Star(tile) => format!("favourite tile {}", tile + 1),
            JamControl::Lock(kind) => {
                format!("lock {}", crate::jam::Kind::ALL.get(kind).map_or("part", |kind| kind.name()).to_lowercase())
            }
        }
    }

    /// Whether it acts on a press (and toggles once per press) rather than following a slider.
    pub fn pressed_once(self) -> bool {
        !matches!(self, JamControl::Heat | JamControl::Colour | JamControl::Light | JamControl::Hue)
    }
}
