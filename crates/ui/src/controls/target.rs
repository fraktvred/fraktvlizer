//! What an input can drive (`Target`): its label, how it follows a moved layer or column, and
//! applying a value to the show.

use super::*;

mod knob;
mod mode_controls;

pub use knob::{Dial, Knob};
pub use mode_controls::{AutopilotControl, DeskControl, JamControl, LightsControl};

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
    /// The strobe's colour over the whole frame while the input is held (`Master::flash`).
    Flash,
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
    /// How fast the audio bands fall back, over `control::RELEASE_RANGE`.
    AudioRelease,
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
    /// Fire a column inside one group only (its row's fire button); waits for Launch as a column does.
    GroupColumn {
        group: usize,
        column: usize,
    },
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
    /// Program large under Perform's deck, or back in the side column, on each press (user, 2026-12-24).
    /// This computer's layout, no part of the show, as `Panels`.
    LargeProgram,
    /// Perform's Audio and Composition panels folded to a line, or shown, on each press.
    Panels,
    /// The Amount or Lock of one of a value's modulators. Whatever renumbers or reads the value it belongs to
    /// goes through `of_value` / `with_value`.
    Knob(Knob),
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
            Target::Flash,
            Target::Tap,
            Target::AutoTempo,
            Target::Bpm,
            Target::StopAll,
            Target::AudioGain,
            Target::AudioRelease,
            Target::AutoGain,
            Target::LargeProgram,
            Target::Panels,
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
        let columns = show.layers.iter().map(|layer| layer.clips.len()).max().unwrap_or(0);
        all.extend((0..columns).map(Target::Column));
        all.extend((0..show.groups.len()).flat_map(|group| (0..columns).map(move |column| Target::GroupColumn { group, column })));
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
        // each value's knobs right after it
        let mut all: Vec<Target> = all.into_iter().flat_map(|target| std::iter::once(target).chain(target.knobs(show))).collect();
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
            Target::AudioRelease => "Audio › release".into(),
            Target::AutoGain => "Audio › auto gain".into(),
            Target::LargeProgram => "Perform › large Program".into(),
            Target::Panels => "Perform › Audio and Composition panels".into(),
            Target::AutoTempo => "Tempo › auto".into(),
            Target::Bpm => "Tempo › BPM".into(),
            Target::GroupSolo(g) => format!("{} › solo", group(g)),
            Target::GroupBypass(g) => format!("{} › bypass", group(g)),
            Target::GroupColumn { group: g, column } => format!("{} › column {} › fire", group(g), column + 1),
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
            Target::Knob(knob) => knob.label(show),
            // named after Perform's Composition panel, where these controls are
            Target::MasterOpacity => "Composition › opacity".into(),
            Target::MasterSpeed => "Composition › speed".into(),
            Target::Crossfader => "Composition › crossfader".into(),
            Target::Cue { .. } => self.short(),
            Target::Blackout => "Composition › blackout (while held)".into(),
            Target::Flash => "Master › flash (while held)".into(),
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
            Target::Flash => "Flash (held)".into(),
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
            Target::AudioRelease => "Audio release".into(),
            Target::AutoGain => "Auto gain".into(),
            Target::LargeProgram => "Large Program".into(),
            Target::Panels => "Panels".into(),
            Target::AutoTempo => "Auto tempo".into(),
            Target::Bpm => "BPM".into(),
            Target::GroupSolo(group) => format!("Solo group {}", group + 1),
            Target::GroupBypass(group) => format!("Bypass group {}", group + 1),
            Target::GroupColumn { group, column } => format!("Group {} › col {}", group + 1, column + 1),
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
            Target::LayerOpacity(_)
            | Target::LayerEffect { .. }
            | Target::ClipEffect { .. }
            | Target::ClipParam { .. }
            | Target::PatchParam { .. }
            | Target::CompositionEffect { .. }
            | Target::Colour { .. }
            | Target::ObjectValue { .. }
            | Target::ObjectSwitch { .. }
            | Target::ObjectDice { .. }
            | Target::Knob(_) => "Parameter".into(),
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

    /// The layer, column, group and deck it names by position. The one place that says so, with no
    /// arm for "the rest": a new kind of target must say here where it points, or renumbering the
    /// show would leave its mappings behind without a word.
    fn places(&mut self) -> Places<'_> {
        let mut places = Places { layer: None, column: None, group: None, deck: None };
        match self {
            Target::Clip { layer, column }
            | Target::ClipEffect { layer, column, .. }
            | Target::ClipParam { layer, column, .. }
            | Target::PatchParam { layer, column, .. } => (places.layer, places.column) = (Some(layer), Some(column)),
            Target::Stop(layer)
            | Target::LayerOpacity(layer)
            | Target::LayerEffect { layer, .. }
            | Target::Bypass(layer)
            | Target::Solo(layer) => places.layer = Some(layer),
            Target::Column(column) => places.column = Some(column),
            Target::Colour { layer, column, .. } => (places.layer, places.column) = (layer.as_mut(), column.as_mut()),
            Target::GroupSolo(group) | Target::GroupBypass(group) => places.group = Some(group),
            Target::GroupColumn { group, column } => (places.group, places.column) = (Some(group), Some(column)),
            Target::Deck(deck) => places.deck = Some(deck),
            Target::Knob(knob) => (places.layer, places.column) = (knob.layer.as_mut(), knob.column.as_mut()),
            Target::MasterOpacity
            | Target::MasterSpeed
            | Target::Blackout
            | Target::Flash
            | Target::Tap
            | Target::BlackoutToggle
            | Target::StrobeToggle
            | Target::StrobeRate
            | Target::StopAll
            | Target::CompositionEffect { .. }
            | Target::Crossfader
            | Target::Cue { .. }
            | Target::AudioGain
            | Target::AudioRelease
            | Target::Jam(_)
            | Target::Capture(_)
            | Target::Autopilot(_)
            | Target::Lights(_)
            | Target::LightFeature { .. }
            | Target::AutoTempo
            | Target::Bpm
            | Target::AutoGain
            | Target::ObjectValue { .. }
            | Target::ObjectSwitch { .. }
            | Target::ObjectDice { .. }
            | Target::Gate(_)
            | Target::FrameRate(_)
            | Target::SpeedDouble
            | Target::SpeedHalf
            | Target::LargeProgram
            | Target::Panels => {}
        }
        places
    }

    /// The layer it points into, by position.
    pub fn layer(&self) -> Option<usize> {
        { *self }.places().layer.copied()
    }

    /// The group it points at, by position.
    pub fn group(&self) -> Option<usize> {
        { *self }.places().group.copied()
    }

    /// The column it points into, by position (the built-in column keys aside, which the caller
    /// leaves alone).
    pub fn column(&self) -> Option<usize> {
        { *self }.places().column.copied()
    }

    /// The same target in the column at `at`.
    pub fn at_column(mut self, at: usize) -> Target {
        if let Some(column) = self.places().column {
            *column = at;
        }
        self
    }

    /// The same target on the layer or group at `at`, whichever of the two it points at.
    pub fn at(mut self, at: usize) -> Target {
        let places = self.places();
        if let Some(place) = places.layer.or(places.group) {
            *place = at;
        }
        self
    }

    /// Where a 3D target points: the source's place and the row's (None: the source's own value).
    pub fn object_place(&self) -> Option<(usize, Option<usize>)> {
        match self.of_value() {
            Target::ObjectValue { object, child, .. } => Some((object, child)),
            Target::ObjectSwitch { object, child } | Target::ObjectDice { object, child } => Some((object, Some(child))),
            _ => None,
        }
    }

    /// The same 3D target at another place. A row's switch or Dice needs a row: without one it stays.
    pub fn at_object(self, at: usize, row: Option<usize>) -> Target {
        self.with_value(|value| match value {
            Target::ObjectValue { param, .. } => Target::ObjectValue { object: at, child: row, param },
            Target::ObjectSwitch { child, .. } => Target::ObjectSwitch { object: at, child: row.unwrap_or(child) },
            Target::ObjectDice { child, .. } => Target::ObjectDice { object: at, child: row.unwrap_or(child) },
            other => other,
        })
    }

    /// The same target after layers or columns were renumbered; None when what it named is gone.
    pub fn moved(&self, moved: &crate::structure::Moved) -> Option<Target> {
        let mut target = *self;
        let places = target.places();
        if let Some(layer) = places.layer {
            *layer = moved.layer(*layer)?;
        }
        if let Some(column) = places.column {
            *column = moved.column(*column)?;
        }
        if let Some(deck) = places.deck {
            *deck = moved.deck(*deck)?;
        }
        Some(target)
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
            Target::Knob(knob) => knob.level(show),
            _ => self.param(show).map(|param| param.value),
        }
    }

    /// Whether a switch the show keeps is on; None for a target that is no such switch, or one the
    /// show does not have. The mapping table's Value cell and a controller's echo both read it here.
    pub(super) fn switch(&self, show: &Show) -> Option<bool> {
        Some(match *self {
            Target::BlackoutToggle => show.master.blackout,
            Target::StrobeToggle => show.master.strobe,
            Target::FrameRate(fps) => frame_rate_on(show, fps),
            Target::SpeedDouble => speed_at(show, 2.0),
            Target::SpeedHalf => speed_at(show, 0.5),
            Target::Bypass(layer) => show.layers.get(layer)?.bypass,
            Target::Solo(layer) => show.layers.get(layer)?.solo,
            Target::GroupBypass(group) => show.groups.get(group)?.bypass,
            Target::GroupSolo(group) => show.groups.get(group)?.solo,
            Target::ObjectSwitch { object, child } => show.objects.get(object)?.children.get(child)?.enabled,
            _ => return None,
        })
    }

    /// Whether it acts once per press: an input mapped to it counts only as its value crosses half,
    /// so a knob moving above half flips a switch once. The rest follow the value, or act on every
    /// value above half. Every target is named, so a new one must say which it is.
    pub(super) fn presses_once(&self) -> bool {
        match *self {
            Target::Bypass(_)
            | Target::Solo(_)
            | Target::BlackoutToggle
            | Target::FrameRate(_)
            | Target::SpeedDouble
            | Target::SpeedHalf
            | Target::AutoTempo
            | Target::AutoGain
            | Target::LargeProgram
            | Target::Panels
            | Target::GroupSolo(_)
            | Target::GroupBypass(_)
            | Target::ObjectSwitch { .. }
            | Target::ObjectDice { .. } => true,
            Target::Jam(control) => control.pressed_once(),
            Target::Autopilot(control) => control != AutopilotControl::Every,
            Target::Lights(control) => control.toggles(),
            // the strobe's switch tells a tap from a hold by its release and takes its own edges (`App::strobe_pressed`)
            Target::StrobeToggle
            | Target::Clip { .. }
            | Target::Column(_)
            | Target::GroupColumn { .. }
            | Target::Stop(_)
            | Target::LayerOpacity(_)
            | Target::LayerEffect { .. }
            | Target::ClipEffect { .. }
            | Target::ClipParam { .. }
            | Target::PatchParam { .. }
            | Target::MasterOpacity
            | Target::MasterSpeed
            | Target::Blackout
            | Target::Flash
            | Target::Tap
            | Target::StrobeRate
            | Target::StopAll
            | Target::Colour { .. }
            | Target::CompositionEffect { .. }
            | Target::Crossfader
            | Target::Cue { .. }
            | Target::Deck(_)
            | Target::AudioGain
            | Target::AudioRelease
            | Target::Capture(_)
            | Target::LightFeature { .. }
            | Target::Bpm
            | Target::ObjectValue { .. }
            | Target::Knob(_)
            | Target::Gate(_) => false,
        }
    }

    /// What a controller is told the target holds (echo, M1): a slider's `level`, a switch the show
    /// keeps as 0 or 1; None for a button that holds nothing (Tap, a clip, Stop).
    pub(super) fn shown(&self, show: &mut Show) -> Option<f32> {
        let on = |on: bool| Some(f32::from(u8::from(on)));
        if let Some(switch) = self.switch(show) {
            return on(switch);
        }
        match *self {
            Target::Blackout => on(show.master.blackout),
            Target::Flash => on(show.master.flash),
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
            Target::GroupColumn { group, column } => {
                if pressed {
                    crate::clips::Fire::GroupColumn(group, column).apply(show);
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
            Target::Flash => show.master.flash = pressed,
            Target::BlackoutToggle => {
                if pressed {
                    show.master.blackout = !show.master.blackout;
                }
            }
            Target::StrobeRate => show.master.strobe_rate = value,
            Target::FrameRate(fps) => {
                if pressed && fps == 0 {
                    show.master.freeze = !show.master.freeze;
                } else if pressed {
                    (show.fps, show.master.freeze) = (fps.clamp(1, 240), false);
                }
            }
            Target::SpeedDouble => {
                if pressed {
                    toggle_speed(show, 2.0);
                }
            }
            Target::SpeedHalf => {
                if pressed {
                    toggle_speed(show, 0.5);
                }
            }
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
            Target::Knob(knob) => knob.apply(value, show, tempo.beat(now)),
            // the sliders `param` finds
            Target::LayerOpacity(_)
            | Target::LayerEffect { .. }
            | Target::ClipEffect { .. }
            | Target::ClipParam { .. }
            | Target::PatchParam { .. }
            | Target::CompositionEffect { .. }
            | Target::Colour { .. }
            | Target::ObjectValue { .. } => {
                if let Some(param) = self.param(show) {
                    param.value = value;
                }
            }
            // what only the app can do, since its state is no part of the show (`App::act_on`)
            Target::StrobeToggle
            | Target::Cue { .. }
            | Target::Deck(_)
            | Target::AudioGain
            | Target::AudioRelease
            | Target::AutoGain
            | Target::LargeProgram
            | Target::Panels
            | Target::Jam(_)
            | Target::Capture(_)
            | Target::Autopilot(_)
            | Target::Lights(_)
            | Target::LightFeature { .. }
            | Target::ObjectDice { .. }
            | Target::Gate(_) => {}
        }
    }
}

/// Where a `Target` points by position (`Target::places`), each to read or to renumber.
struct Places<'a> {
    layer: Option<&'a mut usize>,
    column: Option<&'a mut usize>,
    group: Option<&'a mut usize>,
    deck: Option<&'a mut usize>,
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
