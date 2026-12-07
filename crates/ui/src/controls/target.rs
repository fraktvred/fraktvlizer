//! What an input can drive (`Target`): its label, how it follows a moved layer or column, and
//! applying a value to the show.

use super::*;

/// A control of the show an input can drive. Layers, columns, effects and parameters are named by
/// position, so a mapping file fits any show laid out the same way.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Target {
    /// Play the clip in a slot.
    Clip {
        layer: usize,
        column: usize,
    },
    /// Fire a column.
    Column(usize),
    /// Stop a layer.
    Stop(usize),
    LayerOpacity(usize),
    LayerEffect {
        layer: usize,
        effect: usize,
        param: usize,
    },
    ClipEffect {
        layer: usize,
        column: usize,
        effect: usize,
        param: usize,
    },
    /// Parameter `param` of the generator a clip plays.
    ClipParam {
        layer: usize,
        column: usize,
        param: usize,
    },
    /// The `index`-th parameter a patch clip exposes.
    PatchParam {
        layer: usize,
        column: usize,
        index: usize,
    },
    MasterOpacity,
    MasterSpeed,
    /// Black while the input is held.
    Blackout,
    Tap,
    /// Blackout on, then off, on each press.
    BlackoutToggle,
    /// The strobe over the whole output on, then off, on each press (`Master::strobe`).
    StrobeToggle,
    /// The strobe's speed, as the Strobe effect's Rate (`Master::strobe_rate`).
    StrobeRate,
    /// Stop every layer.
    StopAll,
    /// Hue (`channel` 0), Saturation (1) or Brightness (2) of a picked colour, one variant for every place
    /// one is (the Agent's schema has no room for a variant each): with `effect`, own colour `colour` of that
    /// effect in the clip's chain, the layer's when `column` is None, the composition's when `layer` is None
    /// too; without, own colour `colour` of the clip at `layer` and `column`, its text's colour when `colour`
    /// is None; all None, the background; only `colour` set (any number), the strobe's colour (no variant of its own
    /// for the schema's sake either; not `column`, which moves with the deck's columns).
    Colour {
        layer: Option<usize>,
        column: Option<usize>,
        effect: Option<usize>,
        colour: Option<usize>,
        channel: usize,
    },
    /// A parameter of an effect in the composition's own chain.
    CompositionEffect {
        effect: usize,
        param: usize,
    },
    /// The A/B crossfader's position.
    Crossfader,
    /// Jump to cue point `cue` (0..4) of the video on the layer picked in Perform, or with `set`,
    /// put that cue point where the video is now.
    Cue {
        cue: usize,
        set: bool,
    },
    /// Turn a layer's Bypass on or off.
    Bypass(usize),
    /// Turn a layer's Solo on or off.
    Solo(usize),
    /// Show a deck.
    Deck(usize),
    /// The audio input's gain, 0 to `MAX_GAIN`.
    AudioGain,
    /// A control of Jam, Perform's other mode. Its tiles are the `Column` targets while Jam is on.
    Jam(JamControl),
    /// Record, a still, a timed take or the last seconds (the Capture workspace).
    Capture(crate::capture::CaptureControl),
    /// A control of Autopilot (`autopilot.rs`).
    Autopilot(AutopilotControl),
    /// A control of the DMX lights.
    Lights(LightsControl),
    /// One feature of one DMX light, held at the input's value over its driver until let go (live,
    /// never saved). By position: the light in the rig, the feature in its mode's list of features.
    LightFeature {
        light: usize,
        feature: usize,
    },
    /// Auto tempo on or off, on each press.
    AutoTempo,
    /// The tempo, 20 to 400 BPM spread over 0..1; turns Auto off, and the beat at that moment stays.
    Bpm,
    /// The audio input's Auto gain on or off, on each press.
    AutoGain,
    /// Turn a group's Solo on or off.
    GroupSolo(usize),
    /// Turn a group's Bypass on or off.
    GroupBypass(usize),
    /// A value of a 3D source (`Show::objects`, by place): of its child at row `child`, or with
    /// None its own Placement. Mappings follow objects and children by id (`App::follow_objects`).
    ObjectValue {
        object: usize,
        child: Option<usize>,
        param: usize,
    },
    /// A preset row of a 3D source switched off or on at each press, as its eye in the tree. By
    /// place and followed by id, as `ObjectValue`; a show edit (saved, undone), as a mapped value.
    ObjectSwitch {
        object: usize,
        child: usize,
    },
    /// A press dices a preset row's values, as its Dice button: Colour and mapped and modulated
    /// values stay. By place and followed by id, as `ObjectValue`.
    ObjectDice {
        object: usize,
        child: usize,
    },
    /// Envelope gate n (0-based; A1): held while the input is, so a pad starts the attack of every
    /// envelope on that gate and lets go into its release. Live, never saved (`App::gates`).
    Gate(usize),
    /// A press caps the show's frame rate at n and lets go of Freeze; n 0 turns Freeze on or off
    /// (`Master::freeze`), as the fps readout's menu does.
    FrameRate(u32),
    /// A press sets Composition speed to 2×, or back to 1× when it is there, as the ×2 button does.
    SpeedDouble,
    /// The same for ½×.
    SpeedHalf,
}

/// Whether Speed reads `at` as its box shows it (two places): the ×2 / ×½ toggles are lit by the
/// value alone, so moving Speed away unlights them.
pub(crate) fn speed_at(show: &Show, at: f32) -> bool {
    (show.master.speed - at).abs() < 0.005
}

/// What a press of the ×2 / ×½ toggle does: to `at`, or back to 1× from it.
pub(crate) fn toggle_speed(show: &mut Show, at: f32) {
    show.master.speed = if speed_at(show, at) { 1.0 } else { at };
}

/// Whether `Target::FrameRate(fps)` is what plays: Freeze for 0, else that cap and not frozen.
pub(crate) fn frame_rate_on(show: &Show, fps: u32) -> bool {
    if fps == 0 { show.master.freeze } else { show.fps == fps && !show.master.freeze }
}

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

/// The top of the Audio panel's Gain slider, which a mapped 0..1 is spread over.
pub const MAX_GAIN: f32 = control::MAX_GAIN;

/// The BPM box's range, which `Target::Bpm`'s 0..1 is spread over.
pub const BPM_RANGE: (f64, f64) = (20.0, 400.0);

/// The tempo a `Target::Bpm` value of 0..1 sets.
pub fn bpm_of(value: f32) -> f64 {
    BPM_RANGE.0 + f64::from(value.clamp(0.0, 1.0)) * (BPM_RANGE.1 - BPM_RANGE.0)
}

/// The `Target::Bpm` value of `bpm`, the inverse of `bpm_of` (what a controller is told, echo).
pub fn bpm_value(bpm: f64) -> f32 {
    ((bpm - BPM_RANGE.0) / (BPM_RANGE.1 - BPM_RANGE.0)).clamp(0.0, 1.0) as f32
}

/// Name of parameter `param` of `effect`.
pub(crate) fn param_name(effect: &Effect, param: usize) -> String {
    if let Some(named) = plugin_param_name(&effect.kind, param) {
        return named;
    }
    let def = EFFECTS.iter().find(|def| def.name == effect.kind);
    format!("{} › {}", effect.kind, def.and_then(|def| def.params.get(param)).map_or("parameter", |(name, _)| name))
}

/// "Plugin › Value" for value `param` of the FFGL plugin `kind` names; None for a built-in kind and
/// past the plugin's values. A plugin not found here says "parameter", as nothing names its values.
fn plugin_param_name(kind: &str, param: usize) -> Option<String> {
    let (name, file) = engine::ffgl::parse(kind)?;
    let value = match engine::ffgl::usable(file) {
        Some((_, info)) => info.params.get(param)?.name.clone(),
        None => "parameter".into(),
    };
    Some(format!("{name} › {value}"))
}

/// Name of parameter `param` of `clip`'s source ("Tunnel › Speed", "Text › Size"); None past its params.
pub(crate) fn clip_param_name(clip: &engine::Clip, param: usize) -> Option<String> {
    let named = |kind: &str, params: &[(&str, f32)]| Some(format!("{kind} › {}", params.get(param)?.0));
    if clip.text.is_some() {
        named("Text", &engine::TEXT_PARAMS)
    } else if let Some(feed) = clip.feed {
        named(feed.name(), feed.params())
    } else if clip.video.as_deref().is_some_and(engine::is_still) {
        named("Image", &engine::IMAGE_PARAMS)
    } else if let Some(named) = plugin_param_name(&clip.generator, param) {
        Some(named)
    } else {
        let def = GENERATORS.iter().find(|def| def.name == clip.generator)?;
        named(def.name, def.params)
    }
}

impl Target {
    /// The targets that are the same whatever the show: the masters, Jam, Capture, Autopilot and
    /// the lights' live controls. Control lists each as a built-in row (`controls::defaults`).
    pub fn global() -> Vec<Target> {
        let mut all = vec![
            Target::MasterOpacity,
            Target::MasterSpeed,
            Target::SpeedDouble,
            Target::SpeedHalf,
            Target::Crossfader,
            Target::BlackoutToggle,
            Target::Blackout,
            Target::StrobeToggle,
            Target::StrobeRate,
            Target::Tap,
            Target::AutoTempo,
            Target::Bpm,
            Target::StopAll,
            Target::AudioGain,
            Target::AutoGain,
        ];
        all.extend(JamControl::all().into_iter().map(Target::Jam));
        all.extend(crate::capture::CaptureControl::ALL.into_iter().map(Target::Capture));
        all.extend(AutopilotControl::ALL.into_iter().map(Target::Autopilot));
        all.extend(LightsControl::ALL.into_iter().map(Target::Lights));
        all.extend((0..engine::GATES).map(Target::Gate));
        all
    }

    /// Every target the show offers, in the order of a list: master and tempo, columns, then layer by layer.
    pub fn all(show: &Show) -> Vec<Target> {
        let mut all = Target::global();
        all.extend((0..crate::structure::deck_names(show).len()).map(Target::Deck));
        all.extend((0..show.groups.len()).flat_map(|group| [Target::GroupSolo(group), Target::GroupBypass(group)]));
        all.extend((0..4).flat_map(|cue| [Target::Cue { cue, set: false }, Target::Cue { cue, set: true }]));
        for (effect, content) in show.effects.iter().enumerate() {
            all.extend((0..content.params.len()).map(|param| Target::CompositionEffect { effect, param }));
        }
        all.extend((0..show.layers.iter().map(|layer| layer.clips.len()).max().unwrap_or(0)).map(Target::Column));
        for (object, content) in show.objects.iter().enumerate() {
            all.extend((0..content.own_values()).map(|param| Target::ObjectValue { object, child: None, param }));
            for (child, content) in content.children.iter().enumerate() {
                all.extend((0..content.params.len()).map(|param| Target::ObjectValue { object, child: Some(child), param }));
                all.push(Target::ObjectSwitch { object, child });
                // a Clip row has no Dice: its only values pick an animation and its loop
                if content.kind != "Clip" {
                    all.push(Target::ObjectDice { object, child });
                }
            }
        }
        for (layer, content) in show.layers.iter().enumerate() {
            all.extend([Target::LayerOpacity(layer), Target::Stop(layer), Target::Bypass(layer), Target::Solo(layer)]);
            for (effect, content) in content.effects.iter().enumerate() {
                all.extend((0..content.params.len()).map(|param| Target::LayerEffect { layer, effect, param }));
            }
            for (column, clip) in content.clips.iter().enumerate() {
                let Some(clip) = clip else { continue };
                all.push(Target::Clip { layer, column });
                all.extend((0..clip.params.len()).map(|param| Target::ClipParam { layer, column, param }));
                let exposed = clip.patch.as_ref().map_or(0, |patch| {
                    patch
                        .nodes
                        .iter()
                        .flat_map(|node| &node.ports)
                        .chain(patch.snapshots.as_ref().map(|s| &s.blend))
                        .filter(|port| port.exposed)
                        .count()
                });
                all.extend((0..exposed).map(|index| Target::PatchParam { layer, column, index }));
                for (effect, content) in clip.effects.iter().enumerate() {
                    all.extend((0..content.params.len()).map(|param| Target::ClipEffect { layer, column, effect, param }));
                }
            }
        }
        all.extend(Target::colours(show));
        all
    }

    /// Every colour channel the show has, the background first.
    fn colours(show: &Show) -> Vec<Target> {
        type Place = (Option<usize>, Option<usize>, Option<usize>, Option<usize>);
        fn own(layer: Option<usize>, column: Option<usize>, effects: &[Effect]) -> impl Iterator<Item = Place> + '_ {
            effects.iter().enumerate().flat_map(move |(effect, content)| {
                (0..content.colours.len()).map(move |colour| (layer, column, Some(effect), Some(colour)))
            })
        }
        let mut places: Vec<Place> = vec![(None, None, None, None), (None, None, None, Some(0))];
        places.extend(own(None, None, &show.effects));
        for (layer, content) in show.layers.iter().enumerate() {
            places.extend(own(Some(layer), None, &content.effects));
            for (column, clip) in content.clips.iter().enumerate() {
                let Some(clip) = clip else { continue };
                places.extend(clip.text.iter().map(|_| (Some(layer), Some(column), None, None)));
                places.extend((0..clip.colours.len()).map(|colour| (Some(layer), Some(column), None, Some(colour))));
                places.extend(own(Some(layer), Some(column), &clip.effects));
            }
        }
        places
            .into_iter()
            .flat_map(|(layer, column, effect, colour)| {
                (0..3).map(move |channel| Target::Colour { layer, column, effect, colour, channel })
            })
            .collect()
    }

    /// What the target is called in a list. A target the show no longer has says so.
    pub fn label(&self, show: &Show) -> String {
        let layer = |layer: usize| show.layers.get(layer).map_or(format!("Layer {}", layer + 1), |layer| layer.name.clone());
        let gone = || "no longer in the show".to_string();
        let group = |g: usize| show.groups.get(g).map_or(format!("Group {} {}", g + 1, gone()), |group| group.name.clone());
        match *self {
            Target::Clip { layer: l, column } => format!("{} › column {} › play", layer(l), column + 1),
            Target::Column(column) => format!("Column {} › fire", column + 1),
            Target::Stop(l) => format!("{} › stop", layer(l)),
            Target::LayerOpacity(l) => format!("{} › opacity", layer(l)),
            Target::Bypass(l) => format!("{} › bypass", layer(l)),
            Target::Solo(l) => format!("{} › solo", layer(l)),
            Target::Deck(deck) => {
                let names = crate::structure::deck_names(show);
                format!("Deck › {} › show", names.get(deck).cloned().unwrap_or_else(|| format!("{} {}", deck + 1, gone())))
            }
            Target::AudioGain => "Audio › gain".into(),
            Target::AutoGain => "Audio › auto gain".into(),
            Target::AutoTempo => "Tempo › auto".into(),
            Target::Bpm => "Tempo › BPM".into(),
            Target::GroupSolo(g) => format!("{} › solo", group(g)),
            Target::GroupBypass(g) => format!("{} › bypass", group(g)),
            Target::Jam(control) => format!("Jam › {}", control.name()),
            Target::Capture(control) => format!("Capture › {}", control.name()),
            Target::Autopilot(control) => format!("Autopilot › {}", control.name()),
            Target::Lights(control) => format!("Lights › {}", control.name()),
            // shortcut: positional, since labels see only the show; name the light and feature once labels get the setup
            Target::LightFeature { light, feature } => format!("Lights › light {} › feature {}", light + 1, feature + 1),
            Target::LayerEffect { layer: l, effect, param } => {
                let name =
                    show.layers.get(l).and_then(|layer| layer.effects.get(effect)).map_or_else(gone, |effect| param_name(effect, param));
                format!("{} › {name}", layer(l))
            }
            Target::ClipEffect { layer: l, column, effect, param } => {
                let clip = show.layers.get(l).and_then(|layer| layer.clips.get(column)?.as_ref());
                let name = clip.and_then(|clip| clip.effects.get(effect)).map_or_else(gone, |effect| param_name(effect, param));
                format!("{} › column {} › {name}", layer(l), column + 1)
            }
            Target::ClipParam { layer: l, column, param } => {
                let clip = show.layers.get(l).and_then(|layer| layer.clips.get(column)?.as_ref());
                let name = clip.and_then(|clip| clip_param_name(clip, param)).unwrap_or_else(gone);
                format!("{} › column {} › {name}", layer(l), column + 1)
            }
            Target::PatchParam { layer: l, column, index } => {
                let mut patch = show.layers.get(l).and_then(|layer| layer.clips.get(column)?.as_ref()?.patch.clone());
                let name =
                    patch.as_mut().and_then(|patch| patch.exposed().into_iter().nth(index).map(|(name, _)| name)).unwrap_or_else(gone);
                format!("{} › column {} › {name}", layer(l), column + 1)
            }
            Target::CompositionEffect { effect, param } => {
                format!("Composition › {}", show.effects.get(effect).map_or_else(gone, |effect| param_name(effect, param)))
            }
            Target::Colour { layer: l, column, effect, colour, channel } => {
                let channel = ["hue", "saturation", "brightness"].get(channel).copied().unwrap_or("hue");
                let own = |kind: &str| format!("{kind} colour {}", colour.map_or(1, |colour| colour + 1));
                let clip = |l: usize, c: usize| show.layers.get(l).and_then(|layer| layer.clips.get(c)?.as_ref());
                let kind = |effect: Option<&Effect>| effect.map_or_else(gone, |effect| own(&effect.kind));
                match (l, column, effect) {
                    (None, _, None) if colour.is_some() => format!("Composition › strobe colour › {channel}"),
                    (None, _, None) => format!("Composition › background › {channel}"),
                    (None, _, Some(e)) => format!("Composition › {} › {channel}", kind(show.effects.get(e))),
                    (Some(l), None, Some(e)) => {
                        format!("{} › {} › {channel}", layer(l), kind(show.layers.get(l).and_then(|layer| layer.effects.get(e))))
                    }
                    (Some(l), Some(c), Some(e)) => {
                        format!("{} › column {} › {} › {channel}", layer(l), c + 1, kind(clip(l, c).and_then(|clip| clip.effects.get(e))))
                    }
                    (Some(l), Some(c), None) => {
                        let what = if colour.is_some() { own("own") } else { "text colour".into() };
                        format!("{} › column {} › {what} › {channel}", layer(l), c + 1)
                    }
                    (Some(l), None, None) => format!("{} › {}", layer(l), gone()),
                }
            }
            Target::ObjectValue { object, child, param } => {
                let Some(object) = show.objects.get(object) else { return format!("3D › {}", gone()) };
                let name = match child {
                    None => match engine::PLACEMENT.get(param) {
                        Some((name, _)) => Some(format!("Placement › {name}")),
                        None => object.own_name(param).map(String::from),
                    },
                    Some(child) => object
                        .children
                        .get(child)
                        .and_then(|child| Some(format!("{} › {}", child.kind, engine::preset(&child.kind)?.params.get(param)?.0))),
                };
                format!("3D › {} › {}", object.name, name.unwrap_or_else(gone))
            }
            Target::ObjectSwitch { object, child } | Target::ObjectDice { object, child } => {
                let Some(object) = show.objects.get(object) else { return format!("3D › {}", gone()) };
                let what = if matches!(self, Target::ObjectSwitch { .. }) { "on / off" } else { "Dice" };
                let row = object.children.get(child).map_or_else(gone, |child| child.kind.clone());
                format!("3D › {} › {row} › {what}", object.name)
            }
            // named after Perform's Composition panel, where these controls are
            Target::MasterOpacity => "Composition › opacity".into(),
            Target::MasterSpeed => "Composition › speed".into(),
            Target::Crossfader => "Composition › crossfader".into(),
            Target::Cue { .. } => self.short(),
            Target::Blackout => "Composition › blackout (while held)".into(),
            Target::StrobeRate => "Composition › strobe speed".into(),
            Target::Tap => "Tempo › tap".into(),
            Target::Gate(gate) => format!("Envelope › gate {}", gate + 1),
            Target::FrameRate(0) => "Composition › freeze".into(),
            Target::FrameRate(fps) => format!("Composition › frame rate › {fps}"),
            Target::SpeedDouble => "Composition › speed ×2".into(),
            Target::SpeedHalf => "Composition › speed ×½".into(),
            Target::BlackoutToggle | Target::StrobeToggle | Target::StopAll => self.short(),
        }
    }

    /// A name that needs no show, for the keyboard overview's key caps.
    pub fn short(&self) -> String {
        match *self {
            Target::Clip { layer, column } => format!("Layer {} › col {}", layer + 1, column + 1),
            Target::Column(column) => format!("Column {}", column + 1),
            Target::Stop(layer) => format!("Stop layer {}", layer + 1),
            Target::BlackoutToggle => "Blackout".into(),
            Target::Blackout => "Blackout (held)".into(),
            Target::StrobeToggle => "Strobe".into(),
            Target::StrobeRate => "Strobe speed".into(),
            Target::Tap => "Tap".into(),
            Target::StopAll => "Stop all".into(),
            Target::MasterOpacity => "Opacity".into(),
            Target::MasterSpeed => "Speed".into(),
            Target::Crossfader => "Crossfader".into(),
            Target::Bypass(layer) => format!("Bypass layer {}", layer + 1),
            Target::Solo(layer) => format!("Solo layer {}", layer + 1),
            Target::Deck(deck) => format!("Deck {}", deck + 1),
            Target::AudioGain => "Audio gain".into(),
            Target::AutoGain => "Auto gain".into(),
            Target::AutoTempo => "Auto tempo".into(),
            Target::Bpm => "BPM".into(),
            Target::GroupSolo(group) => format!("Solo group {}", group + 1),
            Target::GroupBypass(group) => format!("Bypass group {}", group + 1),
            // "Jam good pick" broke over three rows on the ↑ key cap; "pick" already says Jam
            Target::Jam(JamControl::Good) => "Good pick".into(),
            Target::Jam(JamControl::Bad) => "Bad pick".into(),
            Target::Jam(control) => format!("Jam {}", control.name()),
            Target::Capture(control) => match control {
                crate::capture::CaptureControl::Record => "Record".into(),
                crate::capture::CaptureControl::Still => "Still".into(),
                other => format!("Capture {}", other.name()),
            },
            Target::Autopilot(AutopilotControl::Toggle) => "Autopilot".into(),
            Target::Autopilot(AutopilotControl::Next) => "Next now".into(),
            Target::Autopilot(AutopilotControl::Hold) => "Hold".into(),
            Target::Autopilot(control) => format!("Autopilot {}", control.name()),
            Target::Lights(LightsControl::Master) => "Lights master".into(),
            Target::Lights(LightsControl::Dark) => "Lights dark".into(),
            Target::Lights(LightsControl::FullWhite) => "Full white".into(),
            Target::Lights(control) => format!("Lights {}", control.name()),
            Target::LightFeature { light, feature } => format!("Light {} feature {}", light + 1, feature + 1),
            Target::Cue { cue, set: false } => format!("Video cue {}", cue + 1),
            Target::Cue { cue, set: true } => format!("Set video cue {}", cue + 1),
            Target::Gate(gate) => format!("Gate {}", gate + 1),
            Target::FrameRate(0) => "Freeze".into(),
            Target::FrameRate(fps) => format!("{fps} fps"),
            Target::SpeedDouble => "Speed ×2".into(),
            Target::SpeedHalf => "Speed ×½".into(),
            _ => "Parameter".into(),
        }
    }

    /// A channel of own colour `colour` of the effect an effect parameter target is in.
    pub fn effect_colour(self, colour: usize, channel: usize) -> Option<Target> {
        let (layer, column, effect) = match self {
            Target::CompositionEffect { effect, .. } => (None, None, effect),
            Target::LayerEffect { layer, effect, .. } => (Some(layer), None, effect),
            Target::ClipEffect { layer, column, effect, .. } => (Some(layer), Some(column), effect),
            _ => return None,
        };
        Some(Target::Colour { layer, column, effect: Some(effect), colour: Some(colour), channel })
    }

    /// The layer it points into, by position.
    pub fn layer(&self) -> Option<usize> {
        match *self {
            Target::Clip { layer, .. }
            | Target::Stop(layer)
            | Target::LayerOpacity(layer)
            | Target::LayerEffect { layer, .. }
            | Target::ClipEffect { layer, .. }
            | Target::ClipParam { layer, .. }
            | Target::PatchParam { layer, .. }
            | Target::Colour { layer: Some(layer), .. }
            | Target::Bypass(layer)
            | Target::Solo(layer) => Some(layer),
            _ => None,
        }
    }

    /// The group it points at, by position.
    pub fn group(&self) -> Option<usize> {
        match *self {
            Target::GroupSolo(group) | Target::GroupBypass(group) => Some(group),
            _ => None,
        }
    }

    /// The column it points into, by position (the built-in column keys aside, which the caller
    /// leaves alone).
    pub fn column(&self) -> Option<usize> {
        match *self {
            Target::Clip { column, .. }
            | Target::Column(column)
            | Target::ClipEffect { column, .. }
            | Target::ClipParam { column, .. }
            | Target::Colour { column: Some(column), .. }
            | Target::PatchParam { column, .. } => Some(column),
            _ => None,
        }
    }

    /// The same target in the column at `at`.
    pub fn at_column(self, at: usize) -> Target {
        let mut target = self;
        match &mut target {
            Target::Clip { column, .. }
            | Target::Column(column)
            | Target::ClipEffect { column, .. }
            | Target::ClipParam { column, .. }
            | Target::Colour { column: Some(column), .. }
            | Target::PatchParam { column, .. } => *column = at,
            _ => {}
        }
        target
    }

    /// The same target on the layer or group at `at`, whichever of the two it points at.
    pub fn at(self, at: usize) -> Target {
        let mut target = self;
        match &mut target {
            Target::Clip { layer, .. }
            | Target::Stop(layer)
            | Target::LayerOpacity(layer)
            | Target::LayerEffect { layer, .. }
            | Target::ClipEffect { layer, .. }
            | Target::ClipParam { layer, .. }
            | Target::PatchParam { layer, .. }
            | Target::Colour { layer: Some(layer), .. }
            | Target::Bypass(layer)
            | Target::Solo(layer)
            | Target::GroupSolo(layer)
            | Target::GroupBypass(layer) => *layer = at,
            _ => {}
        }
        target
    }

    /// Where a 3D target points: the source's place and the row's (None: the source's own value).
    pub fn object_place(&self) -> Option<(usize, Option<usize>)> {
        match *self {
            Target::ObjectValue { object, child, .. } => Some((object, child)),
            Target::ObjectSwitch { object, child } | Target::ObjectDice { object, child } => Some((object, Some(child))),
            _ => None,
        }
    }

    /// The same 3D target at another place. A row's switch or Dice needs a row: without one it stays.
    pub fn at_object(self, at: usize, row: Option<usize>) -> Target {
        match self {
            Target::ObjectValue { param, .. } => Target::ObjectValue { object: at, child: row, param },
            Target::ObjectSwitch { child, .. } => Target::ObjectSwitch { object: at, child: row.unwrap_or(child) },
            Target::ObjectDice { child, .. } => Target::ObjectDice { object: at, child: row.unwrap_or(child) },
            other => other,
        }
    }

    /// The same target after layers or columns were renumbered; None when what it named is gone.
    pub fn moved(&self, moved: &crate::structure::Moved) -> Option<Target> {
        let (l, c) = (|layer: usize| moved.layer(layer), |column: usize| moved.column(column));
        Some(match *self {
            Target::Clip { layer, column } => Target::Clip { layer: l(layer)?, column: c(column)? },
            Target::Column(column) => Target::Column(c(column)?),
            Target::Stop(layer) => Target::Stop(l(layer)?),
            Target::LayerOpacity(layer) => Target::LayerOpacity(l(layer)?),
            Target::Bypass(layer) => Target::Bypass(l(layer)?),
            Target::Solo(layer) => Target::Solo(l(layer)?),
            Target::LayerEffect { layer, effect, param } => Target::LayerEffect { layer: l(layer)?, effect, param },
            Target::ClipEffect { layer, column, effect, param } => {
                Target::ClipEffect { layer: l(layer)?, column: c(column)?, effect, param }
            }
            Target::ClipParam { layer, column, param } => Target::ClipParam { layer: l(layer)?, column: c(column)?, param },
            Target::PatchParam { layer, column, index } => Target::PatchParam { layer: l(layer)?, column: c(column)?, index },
            Target::Colour { layer, column, effect, colour, channel } => {
                let layer = match layer {
                    Some(layer) => Some(l(layer)?),
                    None => None,
                };
                let column = match column {
                    Some(column) => Some(c(column)?),
                    None => None,
                };
                Target::Colour { layer, column, effect, colour, channel }
            }
            Target::Deck(deck) => Target::Deck(moved.deck(deck)?),
            other => other,
        })
    }

    /// Where a slider target stands now, as the value `apply` would set; None for a button target
    /// or one the show does not have.
    pub(super) fn level(&self, show: &mut Show) -> Option<f32> {
        match *self {
            Target::MasterOpacity => Some(show.master.opacity),
            Target::StrobeRate => Some(show.master.strobe_rate),
            Target::Lights(LightsControl::Master) => Some(show.master.lights),
            Target::MasterSpeed => Some(show.master.speed / 2.0), // the Speed slider's range
            Target::Crossfader => Some(show.crossfader.position),
            _ => self.param(show).map(|param| param.value),
        }
    }

    /// What a controller is told the target holds (echo, M1): a slider's `level`, a switch the show
    /// keeps as 0 or 1; None for a button that holds nothing (Tap, a clip, Stop).
    pub(super) fn shown(&self, show: &mut Show) -> Option<f32> {
        let on = |on: bool| Some(f32::from(u8::from(on)));
        match *self {
            Target::Blackout | Target::BlackoutToggle => on(show.master.blackout),
            Target::StrobeToggle => on(show.master.strobe),
            Target::FrameRate(fps) => on(frame_rate_on(show, fps)),
            Target::SpeedDouble => on(speed_at(show, 2.0)),
            Target::SpeedHalf => on(speed_at(show, 0.5)),
            Target::Bypass(layer) => on(show.layers.get(layer)?.bypass),
            Target::Solo(layer) => on(show.layers.get(layer)?.solo),
            Target::GroupBypass(group) => on(show.groups.get(group)?.bypass),
            Target::GroupSolo(group) => on(show.groups.get(group)?.solo),
            Target::ObjectSwitch { object, child } => on(show.objects.get(object)?.children.get(child)?.enabled),
            // `level` goes through `own_value`, which fills a short placement list: a read must not edit
            Target::ObjectValue { object, child: None, param } if param < engine::PLACEMENT.len() => {
                Some(show.objects.get(object)?.placement(param).value)
            }
            _ => self.level(show),
        }
    }

    /// The parameter a slider target sets, if the show has it.
    fn param<'a>(&self, show: &'a mut Show) -> Option<&'a mut Param> {
        match *self {
            Target::LayerOpacity(layer) => Some(&mut show.layers.get_mut(layer)?.opacity),
            Target::CompositionEffect { effect, param } => show.effects.get_mut(effect)?.params.get_mut(param),
            Target::LayerEffect { layer, effect, param } => show.layers.get_mut(layer)?.effects.get_mut(effect)?.params.get_mut(param),
            Target::ClipEffect { layer, column, effect, param } => {
                show.layers.get_mut(layer)?.clips.get_mut(column)?.as_mut()?.effects.get_mut(effect)?.params.get_mut(param)
            }
            Target::ClipParam { layer, column, param } => {
                show.layers.get_mut(layer)?.clips.get_mut(column)?.as_mut()?.params.get_mut(param)
            }
            Target::PatchParam { layer, column, index } => {
                let patch = show.layers.get_mut(layer)?.clips.get_mut(column)?.as_mut()?.patch.as_mut()?;
                patch.exposed().into_iter().nth(index).map(|(_, param)| param)
            }
            Target::ObjectValue { object, child, param } => {
                let object = show.objects.get_mut(object)?;
                match child {
                    None => object.own_value(param).map(|(_, _, value)| value),
                    Some(child) => object.children.get_mut(child)?.params.get_mut(param),
                }
            }
            Target::Colour { layer, column, effect, colour, channel } => {
                colour_at(show, layer, column, effect, colour)?.channels_mut().into_iter().nth(channel)
            }
            _ => None,
        }
    }

    /// Let an input of `value` (0..1) act on the target. Sliders take the value; buttons and clip
    /// slots act when it is in the upper half, so a pad, a key and a fader pushed up all work.
    /// A target the show does not have is ignored.
    pub fn apply(&self, value: f32, show: &mut Show, tempo: &mut Tempo, now: f64) {
        let pressed = value > 0.5;
        match *self {
            Target::Clip { layer, column } => {
                if let Some(layer) =
                    show.layers.get_mut(layer).filter(|layer| pressed && layer.clips.get(column).is_some_and(Option::is_some))
                {
                    layer.playing = Some(column);
                }
            }
            Target::Column(column) => {
                if pressed {
                    show.fire_column(column);
                }
            }
            Target::Stop(layer) => {
                if let Some(layer) = show.layers.get_mut(layer).filter(|_| pressed) {
                    layer.stop();
                }
            }
            Target::MasterOpacity => show.master.opacity = value,
            Target::Lights(LightsControl::Master) => show.master.lights = value,
            Target::MasterSpeed => show.master.speed = value * 2.0, // the Speed slider's range
            Target::Crossfader => show.crossfader.position = value,
            Target::Blackout => show.master.blackout = pressed,
            Target::BlackoutToggle => {
                if pressed {
                    show.master.blackout = !show.master.blackout;
                }
            }
            Target::StrobeRate => show.master.strobe_rate = value,
            Target::FrameRate(0) if pressed => show.master.freeze = !show.master.freeze,
            Target::FrameRate(fps) if pressed => (show.fps, show.master.freeze) = (fps.clamp(1, 240), false),
            Target::SpeedDouble if pressed => toggle_speed(show, 2.0),
            Target::SpeedHalf if pressed => toggle_speed(show, 0.5),
            Target::StopAll => {
                if pressed {
                    show.layers.iter_mut().for_each(engine::Layer::stop);
                }
            }
            Target::Bypass(layer) => {
                if let Some(layer) = show.layers.get_mut(layer).filter(|_| pressed) {
                    layer.bypass = !layer.bypass;
                }
            }
            Target::Solo(layer) => {
                if let Some(layer) = show.layers.get_mut(layer).filter(|_| pressed) {
                    layer.solo = !layer.solo;
                }
            }
            Target::Tap => {
                if pressed {
                    tempo.tap(now);
                }
            }
            Target::AutoTempo => {
                if pressed {
                    tempo.auto = !tempo.auto;
                }
            }
            Target::Bpm => tempo.set_bpm(bpm_of(value), now),
            Target::GroupSolo(group) => {
                if let Some(group) = show.groups.get_mut(group).filter(|_| pressed) {
                    group.solo = !group.solo;
                }
            }
            Target::GroupBypass(group) => {
                if let Some(group) = show.groups.get_mut(group).filter(|_| pressed) {
                    group.bypass = !group.bypass;
                }
            }
            Target::ObjectSwitch { object, child } => {
                if let Some(child) = show.objects.get_mut(object).and_then(|object| object.children.get_mut(child)).filter(|_| pressed) {
                    child.enabled = !child.enabled;
                }
            }
            _ => {
                if let Some(param) = self.param(show) {
                    param.value = value;
                }
            }
        }
    }
}

/// Whether a knob moving from `was` to `now` (both as its target's values; `was` None for its
/// first move) takes over a target standing at `level`: it reached it, or passed it on the way.
/// The colour a `Target::Colour` names (its doc says how), if the show has it.
fn colour_at(
    show: &mut Show,
    layer: Option<usize>,
    column: Option<usize>,
    effect: Option<usize>,
    colour: Option<usize>,
) -> Option<&mut engine::Colour> {
    match (layer, column, effect) {
        (None, _, None) if colour.is_some() => Some(&mut show.master.strobe_colour),
        (None, _, None) => Some(&mut show.background),
        (None, _, Some(effect)) => show.effects.get_mut(effect)?.colours.get_mut(colour?),
        (Some(layer), None, Some(effect)) => show.layers.get_mut(layer)?.effects.get_mut(effect)?.colours.get_mut(colour?),
        (Some(layer), Some(column), effect) => {
            let clip = show.layers.get_mut(layer)?.clips.get_mut(column)?.as_mut()?;
            match (effect, colour) {
                (Some(effect), colour) => clip.effects.get_mut(effect)?.colours.get_mut(colour?),
                (None, Some(colour)) => clip.colours.get_mut(colour),
                (None, None) => Some(&mut clip.text.as_mut()?.colour),
            }
        }
        (Some(_), None, None) => None,
    }
}

pub(super) fn catches(was: Option<f32>, now: f32, level: f32) -> bool {
    // a knob's 128 steps are 0.008 apart: close enough is within one
    const NEAR: f32 = 0.01;
    (now - level).abs() <= NEAR || was.is_some_and(|was| (was - level) * (now - level) <= 0.0)
}
