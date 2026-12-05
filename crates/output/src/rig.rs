//! The lighting rig: DMX fixtures placed on the composition, the universes they are patched into and
//! the bridges (Art-Net, sACN, USB) that send them. Saved in the output setup, so a venue's lights go
//! with its screens. Plain data like the rest of `Setup`: the UI edits it, the sender reads it.
//!
//! In the UI a fixture is a "light". Universes and addresses count from 1 (`1.080` is universe 1,
//! address 80); a universe's Art-Net port is only the bridge's business.
use serde::{Deserialize, Serialize};

/// Channels in a DMX universe.
pub const UNIVERSE: u16 = 512;
/// Frames a second a bridge may send: 44 is a full universe on the cable.
pub const RATES: std::ops::RangeInclusive<f32> = 10.0..=44.0;
/// How far the lights may be held back against the screens, in ms, either way.
pub const MOST_OFFSET: f32 = 200.0;
/// The strobe cap a venue may set, in rises a second (3 is the safe default).
pub const STROBE_CAPS: std::ops::RangeInclusive<f32> = 0.5..=25.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Rig {
    /// The ways out, each with its universes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bridges: Vec<Bridge>,
    /// The lights, in the order the tree and the sender go through them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fixtures: Vec<Fixture>,
    /// Every definition a fixture uses, copied whole, so a venue file opens on a computer without
    /// the library. Matched by `FixtureDef::key`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub definitions: Vec<FixtureDef>,
    /// Lines of lights: each spaces its lights evenly between its two ends (`Rig::space`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<LightLine>,
    /// The lights desk (`desk.rs`): groups in an order, presets, chases, moves and the Play live pads.
    /// The rig is left out of the Agent's schema whole, so these derive no schema of their own.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(skip)]
    pub groups: Vec<crate::LightGroup>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(skip)]
    pub presets: Vec<crate::Preset>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(skip)]
    pub chases: Vec<crate::Chase>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(skip)]
    pub moves: Vec<crate::Move>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    #[schemars(skip)]
    pub pads: Vec<crate::Pad>,
}

/// A row of lights hung evenly from one end to the other, like the cells of a pixel bar: dragging an
/// end re-spaces them all. Its lights are the fixtures naming its `id`, first to last in fixture
/// order; the editor writes their samples' places from it and the sender reads only the samples.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LightLine {
    /// Unique in the rig, what `Fixture::line` names.
    pub id: u32,
    /// Where the first light sits and where the last does, in fractions of the composition. Swapping
    /// them reverses the order.
    pub from: [f32; 2],
    pub to: [f32; 2],
}

/// One way out of the app.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Bridge {
    pub protocol: Protocol,
    /// The network card's address to send from; None lets the system choose.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<String>,
    /// The node's address; None broadcasts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    /// Frames a second, within `RATES`.
    pub rate: f32,
    /// Art-Net: an ArtSync after each frame, so a node shows all its universes at once.
    pub sync: bool,
    /// Milliseconds the lights are held back (plus) or the screens are (minus), within `MOST_OFFSET`.
    pub offset_ms: f32,
    /// Most times a second any light of this bridge may flash, within `STROBE_CAPS`.
    pub strobe_cap: f32,
    pub on_close: OnClose,
    pub universes: Vec<Universe>,
    /// sACN: how much a receiver hearing two sources prefers this one, 0..=200 (100 the usual).
    pub priority: u8,
    /// USB: the serial port of the interface (an Enttec DMX USB Pro or one that talks like it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// Seconds a fog machine of this bridge may be on without a pause; then the sender cuts it until
    /// its pad lets go, so a stuck pad or controller can't fill the room (Decided 14).
    pub fog_max_seconds: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Protocol {
    #[default]
    ArtNet,
    Sacn,
    Usb,
}

/// What the lights do when the app closes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum OnClose {
    /// A dark frame, then nothing.
    #[default]
    SendDark,
    /// Nothing more: the node does what it is set to (often holds the last frame).
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Universe {
    /// Counted from 1, unique in the rig: what fixtures name.
    pub number: u16,
    /// Where it goes on the wire: Art-Net's 15-bit port address (net, sub-net, universe), sACN's
    /// universe number.
    pub port: u16,
}

/// One light placed in the rig.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Fixture {
    /// Unique in the rig, never handed out twice in a run (`desk::fresh_id`); what groups, presets and
    /// pads name. `Rig::mend` gives one to a light without (older files) or with another's (a copy).
    pub id: u32,
    pub name: String,
    /// Its `FixtureDef::key`.
    pub definition: String,
    /// The mode's name in that definition.
    pub mode: String,
    pub universe: u16,
    /// Its first channel, 1..=512.
    pub address: u16,
    /// Evens this light out against the rest of the rig, 0..1.
    pub trim: f32,
    pub curve: Curve,
    /// Softens jumps, 0 (none) to 1.
    pub smooth: f32,
    /// A slice group by name: the group's shape effects play on it too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    pub sample: Sample,
    /// How far round each cell's place the picture is taken, 0..1 of a cell (or of a point's box).
    pub spread: f32,
    pub take: Take,
    /// Red, green and blue gains, so the light's colours match the screens.
    pub colour_match: [f32; 3],
    /// What sets each feature where it is not the definition's default.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub drivers: Vec<FeatureDriver>,
    /// Pan and tilt kept within these fractions of the fixture's range, low to high.
    pub pan_limits: [f32; 2],
    pub tilt_limits: [f32; 2],
    /// Pan and tilt run the other way round.
    pub invert: [bool; 2],
    /// Pan and tilt trade places (a head hung sideways).
    pub swap: bool,
    /// A colour wheel driven by the picture keeps a slot at least this many beats (it needs time to
    /// turn), and below `wheel_dark` brightness holds its slot with the light dark.
    pub wheel_hold: f32,
    pub wheel_dark: f32,
    /// The `LightLine` it is spaced along; None places it by hand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
}

/// The value of a light's dimmer against the picture's brightness.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Curve {
    /// Fades like a bulb: LEDs look too bright low down otherwise.
    #[default]
    Dimmer,
    Linear,
}

/// Where a light takes its colour from, in fractions of the composition (0,0 top left).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Sample {
    Point([f32; 2]),
    /// x, y, width, height, averaged.
    Area([f32; 4]),
    /// From one end to the other, one cell after another (the definition's cells).
    Line {
        from: [f32; 2],
        to: [f32; 2],
    },
}

/// How the picture under a cell becomes one colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Take {
    #[default]
    Average,
    Brightest,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FeatureDriver {
    pub feature: Feature,
    pub driver: Driver,
    /// The value turned round (1 − value), so a pair given the same modulator sweeps apart and meets.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mirrored: bool,
}

/// What sets a feature.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Driver {
    /// Brightness and colour from where the light samples the composition.
    Picture,
    /// One value, 0..1 of the feature's range (the UI names it by the definition's slots).
    Fixed(f32),
    Modulator(engine::Param),
}

/// What a model of light is: its modes and what each channel does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct FixtureDef {
    /// Unique in a rig and the library, e.g. "generic/rgb".
    pub key: String,
    pub maker: String,
    pub name: String,
    pub kind: LightKind,
    pub modes: Vec<Mode>,
    /// Degrees the head turns across pan's and tilt's whole range, for movers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pan_degrees: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tilt_degrees: Option<f32>,
    /// Seconds a picture-driven colour is held at least, for a light behind a slow link (the Lightboks'
    /// bridge sends a colour only once it has held exactly still for 150 ms): its colour channels change
    /// only when the hue really moves, and stay exactly still between, while the dimmer follows every frame.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour_hold: Option<f32>,
    /// Seconds the head takes across pan's and tilt's whole range at full speed, for a move's travel
    /// warnings (Decided 12); None reads `GUESSED_SECONDS` and the warning says it is a guess.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pan_seconds: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tilt_seconds: Option<f32>,
    /// How its pixels sit: columns × rows and the order they are wired in (`dmx/cells.rs`). None: a bar's
    /// pixels in a row, any other light's cells in a grid as square as their count allows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<Grid>,
}

/// A fixture's pixels as columns × rows; a channel's `cell` counts pixels in the order they are wired.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Grid {
    pub columns: u16,
    pub rows: u16,
    /// The corner the first pixel is wired in.
    #[serde(default, skip_serializing_if = "is_default")]
    pub start: Corner,
    /// The wiring runs down each column before the next, else along each row.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub columns_first: bool,
    /// Every other row (or column) is wired back the other way, as most LED panels are.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub snake: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Corner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

impl Grid {
    /// Columns × rows, top left first, wired row by row.
    pub fn plain(columns: u16, rows: u16) -> Grid {
        Grid { columns, rows, start: Corner::TopLeft, columns_first: false, snake: false }
    }

    pub fn pixels(&self) -> usize {
        self.columns as usize * self.rows as usize
    }

    /// The column and row (from the top left) of the `n`th pixel wired.
    pub fn place(&self, n: usize) -> (usize, usize) {
        let (columns, rows) = (self.columns.max(1) as usize, self.rows.max(1) as usize);
        let along = if self.columns_first { rows } else { columns };
        let (line, mut step) = (n / along, n % along);
        if self.snake && line % 2 == 1 {
            step = along - 1 - step;
        }
        let (mut column, mut row) = if self.columns_first { (line, step) } else { (step, line) };
        if matches!(self.start, Corner::TopRight | Corner::BottomRight) {
            column = columns - 1 - column.min(columns - 1);
        }
        if matches!(self.start, Corner::BottomLeft | Corner::BottomRight) {
            row = rows - 1 - row.min(rows - 1);
        }
        (column, row)
    }
}

/// Seconds across a head's whole pan or tilt when its definition doesn't say (a guess at a common spot).
pub const GUESSED_SECONDS: f32 = 2.4;

/// The sort of light, for its colour in the editor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum LightKind {
    #[default]
    Par,
    PixelBar,
    Strobe,
    Mover,
    /// A fogger or hazer: never lit, fired by Hold pads and cut after the bridge's max-on time.
    Fog,
    /// An LED panel or matrix: pixels in columns and rows (`FixtureDef::grid`).
    Panel,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Mode {
    pub name: String,
    /// One per DMX channel, in order from the fixture's address.
    pub channels: Vec<Channel>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Channel {
    pub feature: Feature,
    /// Which cell of a pixel bar it belongs to, from 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub cell: u16,
    /// The low byte of a 16-bit feature; its high byte is the channel with the same feature and
    /// cell that is not fine.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fine: bool,
    /// The value it rests at when nothing drives it.
    #[serde(default, skip_serializing_if = "is_zero_u8")]
    pub home: u8,
    /// Named ranges of values (wheel slots, gobos, strobe speeds).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub slots: Vec<Slot>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Slot {
    pub from: u8,
    pub to: u8,
    pub name: String,
    /// A colour wheel slot's colour.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<[u8; 3]>,
    /// A strobe range's flashes a second, at `from` and at `to`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hz: Option<[f32; 2]>,
}

/// One thing a fixture does.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Feature {
    Dimmer,
    Red,
    Green,
    Blue,
    White,
    Amber,
    Uv,
    Strobe,
    Shutter,
    Pan,
    Tilt,
    ColourWheel,
    Gobo,
    GoboSpin,
    Focus,
    Speed,
    Zoom,
    Iris,
    Frost,
    Prism,
    PrismSpin,
    /// A fog machine's output (a hazer's haze).
    Fog,
    /// A fog machine's or hazer's fan.
    Fan,
    /// Anything else, by the name its maker gives it.
    Other(String),
}

impl Feature {
    /// The features that came after `Other`'s names were written into files: a saved `Other("Zoom")`
    /// reads as `Zoom` (`Rig::mend`), so beam presets and drivers find it.
    pub fn named(name: &str) -> Option<Feature> {
        Some(match name.to_lowercase().as_str() {
            "zoom" => Feature::Zoom,
            "iris" => Feature::Iris,
            "frost" => Feature::Frost,
            "prism" => Feature::Prism,
            "prism rotation" | "prism spin" => Feature::PrismSpin,
            "fog" | "fog output" | "haze" => Feature::Fog,
            "fan" => Feature::Fan,
            _ => return None,
        })
    }

    /// Features a beam preset may store.
    pub const BEAM: [Feature; 8] = [
        Feature::Zoom,
        Feature::Focus,
        Feature::Frost,
        Feature::Iris,
        Feature::Gobo,
        Feature::GoboSpin,
        Feature::Prism,
        Feature::PrismSpin,
    ];

    /// Whether it is one a beam preset stores.
    pub fn is_beam(&self) -> bool {
        Feature::BEAM.contains(self)
    }
}

fn is_zero(n: &u16) -> bool {
    *n == 0
}

fn is_zero_u8(n: &u8) -> bool {
    *n == 0
}

impl Default for Bridge {
    fn default() -> Bridge {
        Bridge {
            protocol: Protocol::ArtNet,
            card: None,
            node: None,
            rate: 40.0,
            sync: true,
            offset_ms: 0.0,
            strobe_cap: 3.0,
            on_close: OnClose::SendDark,
            universes: vec![Universe { number: 1, port: 0 }],
            priority: 100,
            device: None,
            fog_max_seconds: crate::desk::FOG_MAX_SECONDS,
        }
    }
}

impl Default for Fixture {
    fn default() -> Fixture {
        Fixture {
            id: 0,
            name: "Light".into(),
            definition: String::new(),
            mode: String::new(),
            universe: 1,
            address: 1,
            trim: 1.0,
            curve: Curve::Dimmer,
            smooth: 0.2,
            group: None,
            sample: Sample::Point([0.5, 0.5]),
            spread: 0.3,
            take: Take::Average,
            colour_match: [1.0; 3],
            drivers: Vec::new(),
            pan_limits: [0.0, 1.0],
            tilt_limits: [0.0, 1.0],
            invert: [false; 2],
            swap: false,
            wheel_hold: 1.0,
            wheel_dark: 0.1,
            line: None,
        }
    }
}

impl Default for Sample {
    fn default() -> Sample {
        Sample::Point([0.5, 0.5])
    }
}

impl Sample {
    /// The middle of what it samples.
    pub fn centre(&self) -> [f32; 2] {
        match *self {
            Sample::Point(at) => at,
            Sample::Area([x, y, w, h]) => [x + w / 2.0, y + h / 2.0],
            Sample::Line { from, to } => [(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0],
        }
    }

    /// Moved whole by `by`, keeping its size and direction.
    pub fn shift(&mut self, by: [f32; 2]) {
        let add = |p: &mut [f32; 2]| *p = [p[0] + by[0], p[1] + by[1]];
        match self {
            Sample::Point(at) => add(at),
            Sample::Area(rect) => (rect[0], rect[1]) = (rect[0] + by[0], rect[1] + by[1]),
            Sample::Line { from, to } => {
                add(from);
                add(to);
            }
        }
    }
}

impl Default for FixtureDef {
    fn default() -> FixtureDef {
        FixtureDef {
            key: String::new(),
            maker: String::new(),
            name: String::new(),
            kind: LightKind::Par,
            modes: Vec::new(),
            pan_degrees: None,
            tilt_degrees: None,
            colour_hold: None,
            pan_seconds: None,
            tilt_seconds: None,
            grid: None,
        }
    }
}

/// Two lights patched onto the same channels of a universe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clash {
    pub universe: u16,
    /// Indices into `Rig::fixtures`, the earlier first.
    pub fixtures: [usize; 2],
    /// The channels both use, first and last.
    pub channels: [u16; 2],
}

impl Rig {
    pub fn is_empty(&self) -> bool {
        self.bridges.is_empty()
            && self.fixtures.is_empty()
            && self.definitions.is_empty()
            && self.lines.is_empty()
            && self.groups.is_empty()
            && self.presets.is_empty()
            && self.chases.is_empty()
            && self.moves.is_empty()
            && self.pads.is_empty()
    }

    /// The fixtures on line `id`, first to last.
    pub fn on_line(&self, id: u32) -> Vec<usize> {
        self.fixtures.iter().enumerate().filter(|(_, f)| f.line == Some(id)).map(|(i, _)| i).collect()
    }

    /// An id no line has.
    pub fn fresh_line_id(&self) -> u32 {
        let taken = |id: &u32| self.lines.iter().any(|l| l.id == *id);
        // past the largest, or the first gap where a file's ids reach u32::MAX
        self.lines
            .iter()
            .map(|l| l.id)
            .max()
            .map_or(1, |most| most.checked_add(1).unwrap_or_else(|| (1..).find(|id| !taken(id)).unwrap_or(0)))
    }

    /// Every line's lights put evenly from its first end to its last (one alone in the middle), each
    /// sample moved whole so its middle lands there.
    pub fn space(&mut self) {
        for line in self.lines.clone() {
            let members = self.on_line(line.id);
            let last = members.len().saturating_sub(1).max(1) as f32;
            for (n, &i) in members.iter().enumerate() {
                let t = if members.len() == 1 { 0.5 } else { n as f32 / last };
                let target = [line.from[0] + (line.to[0] - line.from[0]) * t, line.from[1] + (line.to[1] - line.from[1]) * t];
                let sample = &mut self.fixtures[i].sample;
                let centre = sample.centre();
                sample.shift([target[0] - centre[0], target[1] - centre[1]]);
            }
        }
    }

    /// The first address in `universe` with `footprint` free channels in a row, never past 512 (a
    /// light never splits across two universes); None when it has no such room.
    pub fn next_free(&self, universe: u16, footprint: u16) -> Option<u16> {
        let mut taken: Vec<(u16, u16)> =
            self.fixtures.iter().filter(|f| f.universe == universe).map(|f| (f.address, f.address + self.footprint(f) - 1)).collect();
        taken.sort();
        let mut address = 1;
        for (first, last) in taken {
            if address + footprint <= first {
                break;
            }
            address = address.max(last + 1);
        }
        (address + footprint - 1 <= UNIVERSE).then_some(address)
    }

    /// The definition and mode a fixture names; None where either is missing (the fixture is kept,
    /// marked missing, and sends nothing).
    pub fn mode_of(&self, fixture: &Fixture) -> Option<(&FixtureDef, &Mode)> {
        let definition = self.definitions.iter().find(|d| d.key == fixture.definition)?;
        Some((definition, definition.modes.iter().find(|m| m.name == fixture.mode)?))
    }

    /// Channels a fixture takes; 1 where its definition is missing, so it still holds its address.
    pub fn footprint(&self, fixture: &Fixture) -> u16 {
        self.mode_of(fixture).map_or(1, |(_, mode)| (mode.channels.len() as u16).clamp(1, UNIVERSE))
    }

    /// Every pair of fixtures that share a channel, in fixture order.
    pub fn clashes(&self) -> Vec<Clash> {
        let spans: Vec<(u16, u16, u16)> =
            self.fixtures.iter().map(|f| (f.universe, f.address, f.address + self.footprint(f) - 1)).collect();
        let mut clashes = Vec::new();
        for (i, &(universe, first, last)) in spans.iter().enumerate() {
            for (j, &(other_universe, other_first, other_last)) in spans.iter().enumerate().skip(i + 1) {
                if universe == other_universe && first <= other_last && other_first <= last {
                    clashes.push(Clash { universe, fixtures: [i, j], channels: [first.max(other_first), last.min(other_last)] });
                }
            }
        }
        clashes
    }

    /// Bring what a file or the Agent wrote within what the sender can send.
    pub fn mend(&mut self) {
        for bridge in &mut self.bridges {
            bridge.rate = within(bridge.rate, RATES, 40.0);
            bridge.offset_ms = within(bridge.offset_ms, -MOST_OFFSET..=MOST_OFFSET, 0.0);
            bridge.strobe_cap = within(bridge.strobe_cap, STROBE_CAPS, 3.0);
            bridge.priority = bridge.priority.min(200);
            bridge.fog_max_seconds = within(bridge.fog_max_seconds, 1.0..=120.0, crate::desk::FOG_MAX_SECONDS);
            for universe in &mut bridge.universes {
                universe.number = universe.number.max(1);
                universe.port &= 0x7fff;
            }
        }
        for i in 0..self.fixtures.len() {
            let footprint = self.footprint(&self.fixtures[i]);
            let fixture = &mut self.fixtures[i];
            fixture.universe = fixture.universe.max(1);
            // the whole light within its universe: a light never splits across two
            fixture.address = fixture.address.clamp(1, UNIVERSE + 1 - footprint);
            fixture.trim = within(fixture.trim, 0.0..=1.0, 1.0);
            fixture.smooth = within(fixture.smooth, 0.0..=1.0, 0.2);
            fixture.spread = within(fixture.spread, 0.0..=1.0, 0.3);
            fixture.wheel_hold = within(fixture.wheel_hold, 0.0..=16.0, 1.0);
            fixture.wheel_dark = within(fixture.wheel_dark, 0.0..=1.0, 0.1);
            for gain in &mut fixture.colour_match {
                *gain = within(*gain, 0.0..=1.0, 1.0);
            }
            for limits in [&mut fixture.pan_limits, &mut fixture.tilt_limits] {
                let [low, high] = limits.map(|x| within(x, 0.0..=1.0, 0.5));
                *limits = [low.min(high), low.max(high)];
            }
            let point = |p: &mut [f32; 2]| *p = p.map(|x| within(x, -1.0..=2.0, 0.5));
            match &mut fixture.sample {
                Sample::Point(at) => point(at),
                Sample::Area(rect) => {
                    let [x, y] = [rect[0], rect[1]].map(|v| within(v, -1.0..=2.0, 0.0));
                    let [w, h] = [rect[2], rect[3]].map(|v| within(v, 0.0..=3.0, 0.1));
                    *rect = [x, y, w, h];
                }
                Sample::Line { from, to } => {
                    point(from);
                    point(to);
                }
            }
            for driver in &mut fixture.drivers {
                if let Feature::Other(name) = &driver.feature
                    && let Some(named) = Feature::named(name)
                {
                    driver.feature = named;
                }
                match &mut driver.driver {
                    Driver::Fixed(value) => *value = within(*value, 0.0..=1.0, 0.0),
                    Driver::Modulator(param) => {
                        param.value = within(param.value, 0.0..=1.0, 0.0);
                        if let Some(m) = &mut param.modulation {
                            m.amount = within(m.amount, -1.0..=1.0, 0.0);
                            m.beats = within(m.beats, 0.01..=64.0, 1.0);
                        }
                    }
                    Driver::Picture => {}
                }
            }
        }
        // lines: unique ids, ends within reach; a light naming no line is placed by hand, and a line
        // left with fewer than two lights is no line
        let mut seen = std::collections::HashSet::new();
        self.lines.retain(|line| seen.insert(line.id));
        for line in &mut self.lines {
            for end in [&mut line.from, &mut line.to] {
                *end = end.map(|x| within(x, -1.0..=2.0, 0.5));
            }
        }
        let ids: Vec<u32> = self.lines.iter().map(|l| l.id).collect();
        for fixture in &mut self.fixtures {
            fixture.line = fixture.line.filter(|id| ids.contains(id));
        }
        let fixtures = &mut self.fixtures;
        self.lines.retain(|line| {
            let members = fixtures.iter().filter(|f| f.line == Some(line.id)).count();
            if members < 2 {
                fixtures.iter_mut().filter(|f| f.line == Some(line.id)).for_each(|f| f.line = None);
            }
            members >= 2
        });
        self.space();
        for definition in &mut self.definitions {
            // a rig keeps a copy of each definition; the Lightboks' follows Boks Remote's bridge, so an
            // older copy (one colour, Uplight, a held strobe) is brought up to date
            if definition.key == "boks-remote/lightboks" {
                *definition = crate::library::lightboks();
            }
            // a mode longer than a universe would index past the 512 channels the sender writes
            for mode in &mut definition.modes {
                mode.channels.truncate(UNIVERSE as usize);
            }
            for channel in definition.modes.iter_mut().flat_map(|m| &mut m.channels) {
                if let Feature::Other(name) = &channel.feature
                    && let Some(named) = Feature::named(name)
                {
                    channel.feature = named;
                }
            }
            for degrees in [&mut definition.pan_degrees, &mut definition.tilt_degrees] {
                *degrees = degrees.filter(|d| d.is_finite() && *d > 0.0);
            }
            for seconds in [&mut definition.pan_seconds, &mut definition.tilt_seconds] {
                *seconds = seconds.filter(|s| s.is_finite() && *s > 0.0).map(|s| s.min(60.0));
            }
            definition.colour_hold = definition.colour_hold.filter(|s| s.is_finite() && *s > 0.0).map(|s| s.min(5.0));
            // a light has at most a universe of pixels, each at least one channel
            definition.grid = definition.grid.filter(|g| g.columns > 0 && g.rows > 0 && g.pixels() <= UNIVERSE as usize);
            for slot in definition.modes.iter_mut().flat_map(|m| &mut m.channels).flat_map(|c| &mut c.slots) {
                slot.hz = slot.hz.filter(|hz| hz.iter().all(|h| h.is_finite() && *h >= 0.0));
            }
        }
        self.mend_desk();
    }
}

/// `x` within `range`; `otherwise` for NaN (`clamp` would let it through).
fn within(x: f32, range: std::ops::RangeInclusive<f32>, otherwise: f32) -> f32 {
    if x.is_nan() { otherwise } else { x.clamp(*range.start(), *range.end()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb() -> FixtureDef {
        let channel = |feature| Channel { feature, cell: 0, fine: false, home: 0, slots: Vec::new() };
        FixtureDef {
            key: "generic/rgb".into(),
            name: "RGB".into(),
            modes: vec![Mode {
                name: "3 ch".into(),
                channels: vec![channel(Feature::Red), channel(Feature::Green), channel(Feature::Blue)],
            }],
            ..FixtureDef::default()
        }
    }

    fn par(address: u16) -> Fixture {
        Fixture { definition: "generic/rgb".into(), mode: "3 ch".into(), address, ..Fixture::default() }
    }

    #[test]
    fn overlapping_lights_clash_and_neighbours_do_not() {
        let mut rig = Rig { definitions: vec![rgb()], fixtures: vec![par(1), par(4), par(6), par(20)], ..Rig::default() };
        assert_eq!(rig.clashes(), vec![Clash { universe: 1, fixtures: [1, 2], channels: [6, 6] }]);
        rig.fixtures[3].universe = 2;
        rig.fixtures[3].address = 1;
        assert_eq!(rig.clashes().len(), 1, "the same address in another universe is no clash");
        // a light whose definition is gone still holds its first channel
        rig.fixtures.push(Fixture { definition: "gone".into(), address: 2, ..Fixture::default() });
        assert_eq!(rig.clashes()[0], Clash { universe: 1, fixtures: [0, 4], channels: [2, 2] });
        assert!(rig.mode_of(&rig.fixtures[4]).is_none());
    }

    #[test]
    fn mend_keeps_a_light_inside_its_universe_and_numbers_finite() {
        let mut rig =
            Rig { definitions: vec![rgb()], fixtures: vec![par(511), par(0)], bridges: vec![Bridge::default()], ..Rig::default() };
        (rig.fixtures[0].trim, rig.fixtures[0].pan_limits, rig.fixtures[0].universe) = (f32::NAN, [0.9, 0.1], 0);
        rig.fixtures[1].sample = Sample::Line { from: [f32::NAN, 0.5], to: [9.0, 0.5] };
        (rig.bridges[0].rate, rig.bridges[0].strobe_cap, rig.bridges[0].offset_ms) = (1000.0, f32::NAN, -999.0);
        rig.mend();
        assert_eq!((rig.fixtures[0].address, rig.fixtures[0].universe), (510, 1), "1.510 to 1.512, never split");
        assert_eq!(rig.fixtures[1].address, 1);
        assert_eq!((rig.fixtures[0].trim, rig.fixtures[0].pan_limits), (1.0, [0.1, 0.9]));
        assert_eq!(rig.fixtures[1].sample, Sample::Line { from: [0.5, 0.5], to: [2.0, 0.5] });
        assert_eq!((rig.bridges[0].rate, rig.bridges[0].strobe_cap, rig.bridges[0].offset_ms), (44.0, 3.0, -200.0));
    }

    fn line_of(count: usize, from: [f32; 2], to: [f32; 2]) -> Rig {
        let fixtures = (0..count).map(|i| Fixture { line: Some(7), ..par(1 + 3 * i as u16) }).collect();
        Rig { definitions: vec![rgb()], fixtures, lines: vec![LightLine { id: 7, from, to }], ..Rig::default() }
    }

    fn places(rig: &Rig) -> Vec<[f32; 2]> {
        rig.fixtures.iter().map(|f| f.sample.centre()).collect()
    }

    #[test]
    fn a_line_spaces_its_lights_evenly_and_an_end_dragged_respaces_them_all() {
        let mut rig = line_of(3, [0.0, 0.5], [1.0, 0.5]);
        rig.space();
        assert_eq!(places(&rig), [[0.0, 0.5], [0.5, 0.5], [1.0, 0.5]]);
        rig.lines[0].to = [1.0, 1.0];
        rig.space();
        assert_eq!(places(&rig), [[0.0, 0.5], [0.5, 0.75], [1.0, 1.0]]);
        // swapped ends reverse the order: the first light at the other end
        (rig.lines[0].from, rig.lines[0].to) = (rig.lines[0].to, rig.lines[0].from);
        rig.space();
        assert_eq!(places(&rig)[0], [1.0, 1.0]);
        // an area moves whole, keeping its size
        rig.fixtures[1].sample = Sample::Area([0.0, 0.0, 0.2, 0.1]);
        rig.space();
        assert_eq!(rig.fixtures[1].sample, Sample::Area([0.4, 0.7, 0.2, 0.1]));
    }

    #[test]
    fn mend_drops_lines_of_fewer_than_two_and_lost_ids_and_is_idempotent() {
        let mut rig = line_of(3, [f32::NAN, 0.5], [9.0, 0.5]);
        rig.fixtures[2].line = Some(99);
        rig.lines.push(LightLine { id: 7, from: [0.0; 2], to: [0.0; 2] });
        rig.lines.push(LightLine { id: 8, from: [0.0; 2], to: [1.0; 2] });
        rig.fixtures.push(Fixture { line: Some(8), ..par(100) });
        rig.mend();
        assert_eq!(rig.lines, vec![LightLine { id: 7, from: [0.5, 0.5], to: [2.0, 0.5] }]);
        assert_eq!(rig.fixtures.iter().map(|f| f.line).collect::<Vec<_>>(), [Some(7), Some(7), None, None]);
        let once = rig.clone();
        rig.mend();
        assert_eq!(rig, once);
    }

    #[test]
    fn next_free_finds_room_and_never_splits_a_light() {
        let mut rig = Rig { definitions: vec![rgb()], fixtures: vec![par(1), par(7)], ..Rig::default() };
        assert_eq!(rig.next_free(1, 3), Some(4));
        assert_eq!(rig.next_free(1, 4), Some(10));
        assert_eq!(rig.next_free(2, 3), Some(1));
        rig.fixtures.push(par(510));
        assert_eq!(rig.next_free(1, 300), Some(10));
        assert_eq!(rig.next_free(1, 501), None, "10 to 510 overlaps the light at 510");
    }

    /// The dev setup (a rig with lights and no lines) writes no field lines brought, so its file is
    /// byte for byte what it was before them.
    #[test]
    fn a_rig_without_lines_writes_as_before() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lights.output.json");
        let setup = crate::Setup::load(&path).unwrap();
        let written = serde_json::to_string_pretty(&setup).unwrap();
        assert!(!written.contains("\"line"), "{written}");
        assert_eq!(serde_json::from_str::<crate::Setup>(&written).unwrap(), setup);
    }
}
