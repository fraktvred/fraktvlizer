//! Mappings: which control input (a MIDI knob or pad, an OSC address, a key) drives which control
//! of the show, and the Control workspace that edits them (Control board): the inputs on the left,
//! the mapping table in the middle, the picked mapping and the audio input on the right.
//!
//! Inputs arrive as `control::Event`s (the `control` crate; this module is `controls`); `App::control` applies each to the targets mapped
//! to its
//! source, or, while a mapping is learning, makes it that mapping's source.
//!
//! The app's own live keys are built-in rows of the same table (`BUILTINS`). The mappings file
//! stores the user's rows and only the changes to built-in ones (`File`), so a file that does not
//! mention a built-in keeps its default and a turned-off one is saved as off.
use crate::App;
use crate::info::{Hint, Info};
use crate::menu;
use crate::style::*;
use crate::widgets::{Button, picker, picker_sized, strip};
use control::{Event, Source, Tempo};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use engine::{EFFECTS, Effect, GENERATORS, Param, Show};
use serde::{Deserialize, Serialize};
use std::path::Path;

mod devices;
pub mod layouts;
mod table;
mod target;
#[cfg(test)]
mod tests;

use target::*;
pub use target::{AutopilotControl, DeskControl, Dial, JamControl, LightsControl, MAX_GAIN, Target};
pub(crate) use target::{clip_param_name, param_name, speed_at, toggle_speed};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Mapping {
    /// None until it has learned one; for a built-in row, turned off.
    pub source: Option<Source>,
    pub target: Target,
    /// Which of `BUILTINS` this row is; None for the user's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin: Option<String>,
    /// The part of the target's range the controller's 0 to 1 is spread over.
    #[serde(default = "full", skip_serializing_if = "is_full")]
    pub range: [f32; 2],
    /// Up becomes down.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub invert: bool,
    /// "Acts as" (DMX in, M9): None a fader; Some(1) a trigger, on past half, off under it; Some(n) n
    /// steps from 0 to 1. A stepped input sends only when it moves to another step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<u8>,
}

/// An envelope gate (A1, `Target::Gate`): when it was last pressed and let go. Live state, never
/// in the show (no undo step, no unsaved mark), shared with the render thread's signals.
#[derive(Clone, Copy, Debug, Default)]
pub struct Gate {
    pressed: Option<std::time::Instant>,
    released: Option<std::time::Instant>,
    held: bool,
}

pub type Gates = std::sync::Arc<std::sync::Mutex<[Gate; engine::GATES]>>;

/// Gate `n` going down or up; only a change counts, so a key's repeat doesn't start it again.
pub fn press_gate(gates: &Gates, n: usize, down: bool) {
    let mut gates = engine::lock(gates);
    let Some(gate) = gates.get_mut(n) else { return };
    if gate.held != down {
        gate.held = down;
        *(if down { &mut gate.pressed } else { &mut gate.released }) = Some(std::time::Instant::now());
    }
}

/// Each gate as `engine::Signals::gates` takes it: seconds since pressed, held, seconds since let go.
pub fn gate_ages(gates: &Gates) -> [(f32, bool, f32); engine::GATES] {
    let ago = |at: Option<std::time::Instant>| at.map_or(engine::NEVER, |at| at.elapsed().as_secs_f32());
    engine::lock(gates).map(|gate| (ago(gate.pressed), gate.held, ago(gate.released)))
}

/// A mapping whose layer or group was deleted, kept with the id of what it controlled and its row,
/// so undo, or an Agent answer that brings it back, brings the mapping back too.
#[derive(Clone, Debug, PartialEq)]
pub struct Parked {
    pub row: usize,
    pub mapping: Mapping,
    pub owner: Owner,
}

/// Put the parked mappings whose owner is in the show again back into their rows, the lowest first,
/// so each lands where it was. `target` gives a parked mapping's target where its owner is now, None
/// while the owner is still gone. Returns whether any came back: rows moved then.
pub fn bring_back(mappings: &mut Vec<Mapping>, parked: &mut Vec<Parked>, target: impl Fn(&Parked) -> Option<Target>) -> bool {
    // a move: split into those coming back and those that stay
    let (mut back, waiting): (Vec<Parked>, Vec<Parked>) = std::mem::take(parked).into_iter().partition(|parked| target(parked).is_some());
    *parked = waiting;
    back.sort_by_key(|parked| parked.row);
    let any = !back.is_empty();
    for parked in back {
        let Some(target) = target(&parked) else { continue };
        mappings.insert(parked.row.min(mappings.len()), Mapping { target, ..parked.mapping });
    }
    any
}

impl App {
    /// `bring_back` on the app's mappings; what is kept by row number (learning, the conflict asked
    /// about, the picked row) is dropped when rows moved.
    pub(crate) fn return_parked_to(&mut self, target: impl Fn(&Parked) -> Option<Target>) {
        if bring_back(&mut self.mappings, &mut self.parked, target) {
            (self.learning, self.conflict, self.mapping_picked) = (None, None, None);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Owner {
    Layer(u32),
    Group(u32),
    Column(u32),
    /// A 3D source's own value (its Placement), by the object's id.
    Object(u32),
    /// A 3D source's child, by its id.
    Child(u32),
    /// A patch value no longer shown in Perform: its clip by layer and column id, then node id and port
    /// (`App::follow_patch_values`).
    PatchValue {
        layer: u32,
        column: u32,
        node: u32,
        port: u32,
    },
}

fn full() -> [f32; 2] {
    [0.0, 1.0]
}
fn is_full(range: &[f32; 2]) -> bool {
    *range == full()
}

impl Mapping {
    pub fn new(source: Option<Source>, target: Target) -> Mapping {
        Mapping { source, target, builtin: None, range: full(), invert: false, steps: None }
    }

    /// The value the target gets for a controller value: turned around if inverted, then spread over the range.
    pub fn value(&self, input: f32) -> f32 {
        let input = if self.invert { 1.0 - input } else { input };
        let input = self.stepped(input);
        self.range[0] + input * (self.range[1] - self.range[0])
    }

    /// The controller value that sets the target to `value`, the inverse of `value` (echo, M1):
    /// out of the range, onto the steps, turned around if inverted. A value outside the range goes
    /// to its nearer end; an empty range (both ends alike) reads as 0.
    pub fn input_for(&self, value: f32) -> f32 {
        let [low, high] = self.range;
        let input = if high == low { 0.0 } else { ((value - low) / (high - low)).clamp(0.0, 1.0) };
        let input = self.stepped(input);
        if self.invert { 1.0 - input } else { input }
    }

    /// The input on its steps ("Acts as"); a fader's as it is.
    pub fn stepped(&self, input: f32) -> f32 {
        match self.steps {
            Some(1) => f32::from(u8::from(input > 0.5)),
            Some(n) if n >= 2 => (input.clamp(0.0, 1.0) * (n - 1) as f32).round() / (n - 1) as f32,
            _ => input,
        }
    }

    /// The Range column: "0.20–0.80" or a dash, and an Inv chip when turned around.
    pub fn range_meta(&self) -> crate::meta::Meta {
        let range = match (is_full(&self.range), self.invert) {
            (true, false) => "—".into(),
            (true, true) => String::new(),
            (false, _) => format!("{:.2}–{:.2}", self.range[0], self.range[1]),
        };
        let meta = crate::meta::Meta::new().gap(META_KEY_GAP).value(None, range, mono(11.0), MUTE);
        if self.invert { meta.chip("Inv") } else { meta }
    }
}

/// The live keys the app ships with: name, key (as `keys::source_name` names it), target.
pub const BUILTINS: [(&str, &str, Target); 41] = [
    ("blackout", "B", Target::BlackoutToggle),
    ("tap", "T", Target::Tap),
    ("column-1", "1", Target::Column(0)),
    ("column-2", "2", Target::Column(1)),
    ("column-3", "3", Target::Column(2)),
    ("column-4", "4", Target::Column(3)),
    ("column-5", "5", Target::Column(4)),
    ("column-6", "6", Target::Column(5)),
    ("column-7", "7", Target::Column(6)),
    ("column-8", "8", Target::Column(7)),
    ("stop-all", "Shift+Escape", Target::StopAll),
    ("cue-1", "Alt+1", Target::Cue { cue: 0, set: false }),
    ("cue-2", "Alt+2", Target::Cue { cue: 1, set: false }),
    ("cue-3", "Alt+3", Target::Cue { cue: 2, set: false }),
    ("cue-4", "Alt+4", Target::Cue { cue: 3, set: false }),
    ("set-cue-1", "Shift+Alt+1", Target::Cue { cue: 0, set: true }),
    ("set-cue-2", "Shift+Alt+2", Target::Cue { cue: 1, set: true }),
    ("set-cue-3", "Shift+Alt+3", Target::Cue { cue: 2, set: true }),
    ("set-cue-4", "Shift+Alt+4", Target::Cue { cue: 3, set: true }),
    ("jam-reroll", "R", Target::Jam(JamControl::Reroll)),
    ("jam-favourite", "F", Target::Jam(JamControl::Favourite)),
    ("jam-good", "Up", Target::Jam(JamControl::Good)),
    ("jam-bad", "Down", Target::Jam(JamControl::Bad)),
    ("jam-wrong-vibe", "Shift+Down", Target::Jam(JamControl::WrongVibe)),
    ("jam-less-1", "Shift+1", Target::Jam(JamControl::Less(0))),
    ("jam-less-2", "Shift+2", Target::Jam(JamControl::Less(1))),
    ("jam-less-3", "Shift+3", Target::Jam(JamControl::Less(2))),
    ("jam-less-4", "Shift+4", Target::Jam(JamControl::Less(3))),
    ("jam-less-5", "Shift+5", Target::Jam(JamControl::Less(4))),
    ("jam-less-6", "Shift+6", Target::Jam(JamControl::Less(5))),
    ("jam-less-7", "Shift+7", Target::Jam(JamControl::Less(6))),
    ("jam-less-8", "Shift+8", Target::Jam(JamControl::Less(7))),
    ("capture-record", "F9", Target::Capture(crate::capture::CaptureControl::Record)),
    ("capture-still", "F10", Target::Capture(crate::capture::CaptureControl::Still)),
    ("autopilot", "Shift+A", Target::Autopilot(AutopilotControl::Toggle)),
    ("autopilot-next", "N", Target::Autopilot(AutopilotControl::Next)),
    ("autopilot-hold", "H", Target::Autopilot(AutopilotControl::Hold)),
    // 2026-11-24: with no key, Skip was pressed 0 times in 1505 logged auto picks
    ("autopilot-skip", "K", Target::Autopilot(AutopilotControl::Skip)),
    // S is also Output's snap: a context key goes to its owner first, as F does with Jam's Favourite
    ("strobe", "S", Target::StrobeToggle),
    ("flash", "W", Target::Flash),
    ("lights-dark", "Shift+B", Target::Lights(LightsControl::Dark)),
];

/// The rows of every other `Target::global` (user, 2026-11-22: Control must list everything a
/// controller can reach, the Jam tiles first among them): built-in rows with no key, learnt in
/// place. Named by the target's JSON, so rewording a label never loses a learnt source.
fn unkeyed() -> impl Iterator<Item = (String, Target)> {
    Target::global()
        .into_iter()
        .filter(|target| !BUILTINS.iter().any(|(_, _, keyed)| keyed == target))
        .map(|target| (serde_json::to_string(&target).expect("a target is plain data"), target))
}

/// Whether built-in row `name` comes with a key (`BUILTINS`), not one of the `unkeyed` rows.
fn keyed(name: &str) -> bool {
    BUILTINS.iter().any(|(id, ..)| *id == name)
}

/// Whether `mapping` is a built-in row that comes with a key (Off when it has none).
fn with_key(mapping: &Mapping) -> bool {
    mapping.builtin.as_deref().is_some_and(keyed)
}

fn builtin(name: &str) -> Option<Mapping> {
    if let Some((name, key, target)) = BUILTINS.iter().find(|(id, ..)| *id == name) {
        return Some(Mapping { builtin: Some(name.to_string()), ..Mapping::new(Some(Source::Key(key.to_string())), *target) });
    }
    let (name, target) = unkeyed().find(|(id, _)| id == name)?;
    Some(Mapping { builtin: Some(name), ..Mapping::new(None, target) })
}

/// The built-in rows at their defaults: those with a key, then those without.
pub fn defaults() -> Vec<Mapping> {
    let names = BUILTINS.iter().map(|(name, ..)| name.to_string()).chain(unkeyed().map(|(name, _)| name));
    names.filter_map(|name| builtin(&name)).collect()
}

/// The rows in the table's order: built-ins with a key, the user's own, built-ins without one.
fn in_order(rows: Vec<Mapping>) -> Vec<Mapping> {
    let (unkeyed, rest): (Vec<Mapping>, Vec<Mapping>) =
        rows.into_iter().partition(|row| row.builtin.as_deref().is_some_and(|name| !keyed(name)));
    let (keyed, own): (Vec<Mapping>, Vec<Mapping>) = rest.into_iter().partition(|row| row.builtin.is_some());
    keyed.into_iter().chain(own).chain(unkeyed).collect()
}

/// `mappings` with every built-in row it lacks put back at its default, in the table's order.
pub fn with_builtins(mappings: Vec<Mapping>) -> Vec<Mapping> {
    let missing: Vec<Mapping> = defaults().into_iter().filter(|default| !mappings.iter().any(|m| m.builtin == default.builtin)).collect();
    in_order(missing.into_iter().chain(mappings).collect())
}

/// A mappings file: the user's rows, and the built-in keys changed from their defaults (None: off).
#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    mappings: Vec<Mapping>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    builtins: std::collections::BTreeMap<String, Option<Source>>,
    /// DMX in's port, saved with the mappings since a desk is a controller (Lights plan P9): an
    /// Art-Net port as the bare number files always held, an sACN universe as `{"sacn": n}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dmx_in: Option<control::DeskPort>,
}

/// Before 2026-11 a mappings file was a bare list of the user's mappings.
#[derive(Deserialize)]
#[serde(untagged)]
enum Stored {
    Old(Vec<Mapping>),
    New(File),
}

/// What `read` found: every row, built-in ones included, and the built-in keys the file turns off.
#[derive(Debug, PartialEq)]
pub struct Loaded {
    pub mappings: Vec<Mapping>,
    pub off: Vec<String>,
    /// DMX in's port; None: off.
    pub dmx_in: Option<control::DeskPort>,
}

impl Loaded {
    /// Turn the built-ins the file turned off back on, at their defaults.
    pub fn keep_builtins(mut self) -> Vec<Mapping> {
        for row in &mut self.mappings {
            if let Some(name) = row.builtin.clone().filter(|name| self.off.contains(name)) {
                *row = builtin(&name).expect("a built-in");
            }
        }
        self.mappings
    }
}

/// The names of built-in rows as the table shows them: "Blackout (B)".
pub fn builtin_label(name: &str) -> String {
    match BUILTINS.iter().find(|(id, ..)| *id == name) {
        Some((_, key, target)) => format!("{} ({})", target.short(), crate::keys::pretty(key)),
        None => unkeyed().find(|(id, _)| id == name).map_or_else(|| name.to_string(), |(_, target)| target.short()),
    }
}

fn parse(text: &str) -> serde_json::Result<Loaded> {
    // a number past an f32's range would read as infinity, save as null and never load again
    let mut value: serde_json::Value = serde_json::from_str(text)?;
    engine::fit_in_f32(&mut value);
    let file = match serde_json::from_value(value)? {
        Stored::Old(mappings) => File { mappings, ..File::default() },
        Stored::New(file) => file,
    };
    let mut rows = defaults();
    for row in &mut rows {
        if let Some(source) = row.builtin.as_ref().and_then(|name| file.builtins.get(name)) {
            row.source = source.clone();
        }
    }
    // only a key the file took away is "off": the unkeyed rows have none to begin with
    let off = rows.iter().filter(|row| row.source.is_none()).filter_map(|row| row.builtin.clone()).filter(|name| keyed(name)).collect();
    rows.extend(file.mappings.into_iter().filter(|row| row.builtin.is_none()));
    Ok(Loaded { mappings: in_order(rows), off, dmx_in: file.dmx_in })
}

fn file(mappings: &[Mapping], dmx_in: Option<control::DeskPort>) -> File {
    let defaults = defaults();
    File {
        dmx_in,
        mappings: mappings.iter().filter(|row| row.builtin.is_none()).cloned().collect(),
        builtins: mappings
            .iter()
            .filter_map(|row| {
                let name = row.builtin.clone()?;
                let default = defaults.iter().find(|d| d.builtin.as_ref() == Some(&name))?;
                (default.source != row.source).then(|| (name, row.source.clone()))
            })
            .collect(),
    }
}

pub fn save(mappings: &[Mapping], dmx_in: Option<control::DeskPort>, path: &Path) -> std::io::Result<()> {
    engine::write_whole(path, &serde_json::to_string_pretty(&file(mappings, dmx_in))?)
}

pub fn read(path: &Path) -> std::io::Result<Loaded> {
    Ok(parse(&std::fs::read_to_string(path)?)?)
}

/// The mapping table's filters, in their order.
pub const FILTERS: [&str; 6] = ["All", "MIDI", "OSC", "DMX", "Keys", "Built-in"];

fn passes(mapping: &Mapping, filter: usize) -> bool {
    match filter {
        1 => matches!(mapping.source, Some(Source::Cc { .. } | Source::Note { .. })),
        2 => matches!(mapping.source, Some(Source::Osc(_))),
        3 => matches!(mapping.source, Some(Source::Dmx { .. })),
        4 => matches!(mapping.source, Some(Source::Key(_))),
        5 => mapping.builtin.is_some(),
        _ => true,
    }
}

/// How a source is shown in the table: keys as the boards print them.
pub fn source_text(source: &Source) -> String {
    match source {
        Source::Key(name) => format!("Key {}", crate::keys::pretty(name)),
        other => other.to_string(),
    }
}

/// What Learn found for a mapping and has to ask about.
#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    pub row: usize,
    pub source: Source,
}
