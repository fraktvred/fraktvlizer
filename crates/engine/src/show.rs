//! The show: everything a show file holds. Plain data, no GPU types, so the UI
//! edits it and the engine draws it without either knowing the other.
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::{Arc, Mutex};

use crate::transition::{Crossfader, Fade, Side, Transition};

#[cfg(test)]
mod tests;
mod welcome;

/// The one copy of the show, as an immutable snapshot: the UI edits a copy and puts a new snapshot
/// in when its frame changed something, the render thread takes the pointer once per frame (no
/// copy of the show), and a reader can tell nothing changed when the pointer is the same. What
/// only the editor's previews need is not in it (`output::Wanted`).
pub type SharedShow = Arc<Mutex<Arc<Show>>>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Show {
    /// Composition size in pixels.
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub master: Master,
    /// Bottom layer first.
    pub layers: Vec<Layer>,
    /// What the composition is called (Composition settings).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Frames per second the output draws at most.
    #[serde(default = "sixty")]
    pub fps: u32,
    /// What shows where no layer draws.
    #[serde(default = "black", skip_serializing_if = "is_black")]
    pub background: crate::Colour,
    /// The composition's own effect chain, after every layer and group.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
    /// Layer groups; a layer names its group by index.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<Group>,
    /// Every deck's name and, for the decks not shown, their clips; the shown deck's clips are in
    /// the layers. Empty means one deck.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decks: Vec<Deck>,
    /// The deck the layers hold now.
    #[serde(default)]
    pub deck: usize,
    #[serde(default, skip_serializing_if = "Crossfader::is_default")]
    pub crossfader: Crossfader,
    /// Files added to the show's media that no clip needs to play (the browser's Media tab lists
    /// them beside the files clips use). The engine never reads it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub media: Vec<String>,
    /// The top bar's Launch: a fired clip or column starts at once, on the next beat or bar.
    #[serde(default, skip_serializing_if = "Launch::is_off")]
    pub launch: Launch,
    /// Opening the show keeps the tempo playing, not the one it was saved with (`ShowFile::bpm`):
    /// for a show opened mid-set. Settings › Playback › Tempo at open.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_tempo: bool,
    /// The transition a new layer starts with; None for `Transition::default()`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub new_transition: Option<Transition>,
    /// What Autopilot does with each column of the deck shown, by column (shorter than the deck:
    /// the rest as `ColumnAuto::default`). Part of the set, so it is saved; stored decks keep theirs
    /// in `Deck::autopilot`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub autopilot: Vec<ColumnAuto>,
    /// Which column is which, one id per column in order, for every deck, so the app follows
    /// columns through undo and the Agent: keep each id with its column, remove a removed column's
    /// id and move a moved one's; a new column needs none (`number_columns` gives it one).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub column_ids: Vec<u32>,
    /// The 3D sources clips play (`Clip::object`), in the 3D tab's list order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<crate::Object>,
    /// The lights desk's pads that are on (the output setup's `Pad::id`) with the lights each plays on:
    /// live like a layer's `playing`, so out of this serde, the Agent and undo, and written beside
    /// `playing` by `ShowFile`, so a restart or crash brings them back as pressed (lights desk, Decided
    /// 9 and 18). The UI mirrors it from its `PadsLive`; the engine never reads it.
    #[serde(skip)]
    #[schemars(skip)]
    pub lights_on: Vec<LightsOn>,
}

/// One lights desk pad that is on, as the show file keeps it: the pad and the lights (`Fixture::id`)
/// the reach sent it to; empty for a pad that plays on its own group (a chase, a move).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct LightsOn {
    pub pad: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lights: Vec<u32>,
}

// a bare id too: files from before the lights were kept (2026-11-29) hold only the pad
impl<'de> Deserialize<'de> for LightsOn {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<LightsOn, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Stored {
            Pad(u32),
            Whole {
                pad: u32,
                #[serde(default)]
                lights: Vec<u32>,
            },
        }
        Ok(match Stored::deserialize(deserializer)? {
            Stored::Pad(pad) => LightsOn { pad, lights: Vec::new() },
            Stored::Whole { pad, lights } => LightsOn { pad, lights },
        })
    }
}

/// Autopilot's settings for one column (the column menu): left out of Autopilot, and its energy
/// set by hand (1..=4; None = as measured).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ColumnAuto {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub skip: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy: Option<u8>,
}

/// When a fired clip or column starts (the top bar's Launch), saved with the show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Launch {
    #[default]
    Off,
    Beat,
    Bar,
}

impl Launch {
    pub const ALL: [Launch; 3] = [Launch::Off, Launch::Beat, Launch::Bar];

    /// What a fired clip waits for, read after "Launch": "Off" read as "clips don't launch" (UI copy
    /// review, 2026-11-21). Short, so the top bar's picker keeps its name without crowding out the show's.
    pub fn label(self) -> &'static str {
        match self {
            Launch::Off => "Now",
            Launch::Beat => "Beat",
            Launch::Bar => "Bar",
        }
    }

    /// The beat a clip fired at `beat` starts on: now when Off, else the next whole beat or bar.
    pub fn start(self, beat: f64) -> f64 {
        let step = match self {
            Launch::Off => return beat,
            Launch::Beat => 1.0,
            Launch::Bar => crate::beats_per_bar() as f64,
        };
        (beat / step).floor() * step + step
    }

    fn is_off(&self) -> bool {
        *self == Launch::Off
    }
}

fn sixty() -> u32 {
    60
}
fn is_black(colour: &crate::Colour) -> bool {
    *colour == black()
}
fn black() -> crate::Colour {
    crate::Colour::from([0.0; 3])
}

/// The next id `Show::fresh_id` hands out; `Show::mend` moves it past every id a file brings.
static NEXT_ID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

/// Layers that blend, fade and take effects together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Group {
    /// Which group this is, so the app follows it through undo and the Agent: keep it as it is,
    /// and leave it out of a new group.
    #[serde(default)]
    pub id: u32,
    pub name: String,
    pub blend: Blend,
    pub opacity: Param,
    #[serde(default)]
    pub effects: Vec<Effect>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bypass: bool,
    /// Not saved, like a layer's solo.
    #[serde(skip)]
    pub solo: bool,
    /// Its layers hidden in the deck to save room.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folded: bool,
}

impl Group {
    pub fn new(name: &str) -> Group {
        Group {
            id: Show::fresh_id(),
            name: name.into(),
            blend: Blend::Normal,
            opacity: Param::new(1.0),
            effects: Vec::new(),
            bypass: false,
            solo: false,
            folded: false,
        }
    }
}

/// A clip grid of its own: one per part of the night. Layers are shared.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Deck {
    pub name: String,
    /// Per layer, its slots; only kept while another deck is shown.
    #[serde(default)]
    pub clips: Vec<Vec<Option<Clip>>>,
    /// `Show::autopilot` of this deck, kept while another deck is shown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub autopilot: Vec<ColumnAuto>,
}

/// Controls over the whole composition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Master {
    pub opacity: f32,
    /// Scales how fast generator time runs; 1 is real time.
    pub speed: f32,
    /// Output goes black while set. Not saved: a loaded show must not open dark for no visible reason.
    #[serde(skip)]
    pub blackout: bool,
    /// The Lights master, 0..1: every DMX light's brightness. Saved like `opacity` (a value set while
    /// playing); left out at 1, so shows without lights are written as before.
    #[serde(default = "full", skip_serializing_if = "is_full")]
    pub lights: f32,
    /// The strobe over the whole output (S), on while set: a switch, not an effect in a look, so
    /// Jam never brings or takes it (user, 2026-11-22). Live, not saved, as `blackout`.
    #[serde(skip)]
    pub strobe: bool,
    /// Autopilot's burst on a caught drop (user, 2026-12-07): strobes as `strobe` does, but never
    /// past `MOST_FLASHES` a second (the cap is Autopilot's only; by hand the Rate goes to 8 a beat).
    /// A flag of its own, so a burst never takes the user's switch. Live, as `strobe`.
    #[serde(skip)]
    pub strobe_auto: bool,
    /// Its speed as the Strobe effect's Rate: 0..1 over 1/2, 1, 2, 4, 8 flashes a beat. Saved like
    /// `opacity`; left out at the effect's default, so shows without it are written as before.
    #[serde(default = "strobe_rate", skip_serializing_if = "is_strobe_rate")]
    pub strobe_rate: f32,
    /// What each flash shows over the whole frame (user, 2026-12-07; before, the picture blinked to
    /// black). White by default; black over the picture blinks it as before.
    #[serde(default = "white", skip_serializing_if = "is_white")]
    pub strobe_colour: crate::Colour,
    /// Between flashes black, a stroboscope in the dark; else the picture.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strobe_over_black: bool,
    /// The output holds its last picture while set (the fps menu's Freeze, user 2026-12-03). Live,
    /// not saved, as `blackout`: a show must never open frozen.
    #[serde(skip)]
    pub freeze: bool,
}

fn full() -> f32 {
    1.0
}

fn is_full(value: &f32) -> bool {
    *value == 1.0
}

fn strobe_rate() -> f32 {
    0.5
}

fn is_strobe_rate(value: &f32) -> bool {
    *value == strobe_rate()
}

fn white() -> crate::Colour {
    crate::Colour::from([1.0; 3])
}

fn is_white(colour: &crate::Colour) -> bool {
    *colour == white()
}

/// How long a flash lasts, in seconds, at most half of each flash's cycle: short, as a stroboscope's,
/// but over 33 ms so a 30 fps output never falls between two frames and misses one. A guess.
const FLASH_SECONDS: f32 = 0.05;

/// What the master strobe shows this moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrobeShows {
    /// The picture: the strobe is off, or between flashes over the picture.
    Picture,
    /// The flash colour over the whole frame.
    Flash,
    /// Black between flashes (`Master::strobe_over_black`).
    Dark,
}

impl Master {
    /// What shows at `beat` (at `bpm`): a flash at the start of each of the Rate's cycles, for
    /// `FLASH_SECONDS`. Autopilot's burst alone slows down a step at a time until it keeps to
    /// `MOST_FLASHES` a second, with a tenth to spare as the 3D Strobe has (frames land late or early).
    pub fn strobe_shows(&self, beat: f32, bpm: f32) -> StrobeShows {
        if !self.strobe && !self.strobe_auto {
            return StrobeShows::Picture;
        }
        // a tempo that is no number counts as the fastest, so the cap still holds
        let per_second = if bpm.is_finite() { bpm.max(1.0) / 60.0 } else { f32::MAX };
        let mut flashes = 2f32.powf((self.strobe_rate.clamp(0.0, 1.0) * 4.99).floor() - 1.0);
        if !self.strobe {
            while flashes > 0.5 && per_second * flashes > crate::presets::MOST_FLASHES * 0.9 {
                flashes *= 0.5;
            }
        }
        let share = (FLASH_SECONDS * per_second * flashes).min(0.5);
        match (beat * flashes).rem_euclid(1.0) < share {
            true => StrobeShows::Flash,
            false if self.strobe_over_black => StrobeShows::Dark,
            false => StrobeShows::Picture,
        }
    }
}

impl Default for Master {
    fn default() -> Master {
        Master {
            opacity: 1.0,
            speed: 1.0,
            blackout: false,
            lights: 1.0,
            strobe: false,
            strobe_auto: false,
            strobe_rate: strobe_rate(),
            strobe_colour: white(),
            strobe_over_black: false,
            freeze: false,
        }
    }
}

/// The ranges of the Kick and Hats modulation sources, in Hz.
pub const KICK_HZ: (f32, f32) = (40.0, 120.0);
pub const HATS_HZ: (f32, f32) = (6000.0, 14000.0);

/// Bins of `Signals::spectrum`, low to high; bin i is centred on `spectrum_hz(i)`. The same layout
/// as `control::SPECTRUM_BINS`, which fills it (the app's tests hold the two together).
pub const SPECTRUM_BINS: usize = 64;

/// The middle of spectrum bin `i`: 30 Hz to 15 360 Hz, nine octaves on a log scale.
pub fn spectrum_hz(i: usize) -> f32 {
    30.0 * (i as f32 * 9.0 / (SPECTRUM_BINS - 1) as f32).exp2()
}

/// What the modulators read each frame. Made outside the engine (tempo and
/// audio live in the `control` crate) and passed to `Engine::render`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Signals {
    /// Beats since the tempo's downbeat.
    pub beat: f32,
    /// Seconds on a clock the UI and the render thread share, for transitions timed in seconds.
    pub seconds: f32,
    /// Audio level 0..1 for bass, mid, high.
    pub bands: [f32; 3],
    /// Audio level 0..1 per frequency, low to high (`SPECTRUM_BINS`); shaders read it with `spectrum(x)`.
    pub spectrum: [f32; SPECTRUM_BINS],
    /// The tempo, for a text's `{bpm}`.
    pub bpm: f32,
    /// Local time of day in seconds, for a text's `{time}` and `{left}`.
    pub clock: f32,
    /// Seconds since the last kick began (`NEVER` before the first), for kick-started envelopes.
    /// Ages, not times: `seconds` as f32 gets coarse after hours, a difference doesn't.
    pub kick_ago: f32,
    /// Each envelope gate (`GATES`): seconds since pressed, whether held, seconds since let go.
    pub gates: [(f32, bool, f32); GATES],
}

impl Default for Signals {
    fn default() -> Signals {
        Signals {
            beat: 0.0,
            seconds: 0.0,
            bands: [0.0; 3],
            spectrum: [0.0; SPECTRUM_BINS],
            bpm: 120.0,
            clock: 0.0,
            kick_ago: NEVER,
            gates: [NEVER_GATE; GATES],
        }
    }
}

impl Signals {
    /// Signals with a made-up spectrum shaped like `bands` (bass, mid, high): for renders without
    /// an audio input (tests, benchmarks, the Agent's look check).
    pub fn with_bands(beat: f32, seconds: f32, bands: [f32; 3]) -> Signals {
        let spectrum = std::array::from_fn(|i| {
            let f = i as f32 / (SPECTRUM_BINS - 1) as f32;
            // a little ripple, so bars and rows differ as they would with music
            let ripple = 0.85 + 0.15 * (i as f32 * 2.3).sin();
            let level =
                if f < 0.5 { bands[0] + (bands[1] - bands[0]) * f * 2.0 } else { bands[1] + (bands[2] - bands[1]) * (f * 2.0 - 1.0) };
            (level * ripple).clamp(0.0, 1.0)
        });
        Signals { beat, seconds, bands, spectrum, ..Signals::default() }
    }

    /// The loudest spectrum bin between `low` and `high` Hz.
    pub fn loudest(&self, low: f32, high: f32) -> f32 {
        (0..SPECTRUM_BINS).filter(|i| (low..=high).contains(&spectrum_hz(*i))).map(|i| self.spectrum[i]).fold(0.0, f32::max)
    }
}

/// A value in 0..1 that a modulator can move.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Param {
    pub value: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modulation: Option<Modulation>,
}

/// Adds `amount` times a 0..1 signal to a parameter. `shape` and `beats`
/// only matter for the LFO and Random sources, `gate` only for the audio ones; they are kept
/// flat so switching source in the UI does not lose them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Modulation {
    pub source: Source,
    /// -1..1.
    pub amount: f32,
    pub shape: Shape,
    /// LFO period in beats.
    pub beats: f32,
    /// Audio sources only, 0..1: the level the sound must pass before it moves the value; above
    /// it the rest of the range is spread over 0..1, so a high gate turns a band into clean hits.
    #[serde(default)]
    pub gate: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Source {
    Lfo,
    Bass,
    Mid,
    High,
    /// The kick drum's range of the spectrum (40 to 120 Hz), narrower than Bass.
    Kick,
    /// The hi-hats' range of the spectrum (6 to 14 kHz), narrower than High.
    Hats,
    /// A new random value every `beats`, held (any shape but Sine) or glided into the next (Sine).
    Random,
    /// An ADSR envelope (A1), started by the kick or by a gate a mapping holds.
    Envelope(Envelope),
}

/// Kinds of envelope trigger past the kick: gates 1 to `GATES`, each a mapping target.
pub const GATES: usize = 4;

/// An ADSR envelope: rises over `attack`, falls to `sustain` over `decay`, holds there while its
/// gate is held, then falls to 0 over `release`. Kick-started (`trigger` 0) it never holds: the
/// release begins once the decay is over. Times in whole milliseconds and sustain in percent, so a
/// file can't hold a NaN or a negative time, and a source stays plain data to compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Envelope {
    #[serde(deserialize_with = "saturating")]
    pub attack: u32,
    #[serde(deserialize_with = "saturating")]
    pub decay: u32,
    /// 0..=100.
    #[serde(deserialize_with = "saturating")]
    pub sustain: u32,
    #[serde(deserialize_with = "saturating")]
    pub release: u32,
    /// 0 the kick, 1..=`GATES` that gate.
    #[serde(deserialize_with = "saturating")]
    pub trigger: u32,
}

/// A whole number from any JSON number, held to `u32`'s range, so a hand-edited `-1` or `1e12`
/// loads (and `mend` brings it into range) instead of making the show unloadable.
fn saturating<'de, D: serde::Deserializer<'de>>(from: D) -> Result<u32, D::Error> {
    let number = f64::deserialize(from)?;
    Ok(if number.is_nan() { 0 } else { number.clamp(0.0, u32::MAX as f64).round() as u32 })
}

/// Longest a stage of an envelope may take, in milliseconds.
pub const MOST_ENVELOPE_MS: u32 = 30_000;

impl Default for Envelope {
    fn default() -> Envelope {
        // guesses, untried: a quick hit that settles half way and lets go over half a second
        Envelope { attack: 10, decay: 200, sustain: 50, release: 500, trigger: 0 }
    }
}

impl Envelope {
    /// Into range: times up to `MOST_ENVELOPE_MS`, sustain up to 100, a known trigger.
    pub fn mend(&mut self) {
        for time in [&mut self.attack, &mut self.decay, &mut self.release] {
            *time = (*time).min(MOST_ENVELOPE_MS);
        }
        self.sustain = self.sustain.min(100);
        if self.trigger as usize > GATES {
            self.trigger = 0;
        }
    }

    /// 0..1 now. `on` is seconds since the trigger started it (huge: never), `held` whether its
    /// gate is still down, `off` seconds since the gate was let go (meaningless while held). A
    /// retrigger starts again from 0. shortcut: a retrigger under a long Attack drops to 0 first;
    /// start from the level reached if that shows.
    pub fn level_at(&self, on: f32, held: bool, off: f32) -> f32 {
        let [attack, decay, release] = [self.attack, self.decay, self.release].map(|ms| ms as f32 / 1000.0);
        let sustain = self.sustain.min(100) as f32 / 100.0;
        let rising = |t: f32| {
            if t < attack {
                t / attack // attack > 0 here, since t >= 0
            } else if t < attack + decay {
                1.0 - (1.0 - sustain) * (t - attack) / decay
            } else {
                sustain
            }
        };
        if on.is_nan() || on < 0.0 {
            return 0.0; // NaN, or a trigger still to come
        }
        // the kick holds nothing: let go once the decay is over
        let let_go = if self.trigger == 0 { Some(attack + decay) } else { (!held).then(|| (on - off.max(0.0)).max(0.0)) };
        match let_go {
            Some(at) if on >= at => {
                let after = on - at;
                if after >= release { 0.0 } else { rising(at) * (1.0 - after / release) }
            }
            _ => rising(on),
        }
        .clamp(0.0, 1.0)
    }

    /// 0..1 this frame, from the trigger's ages in `signals`.
    pub fn at(&self, signals: &Signals) -> f32 {
        match self.trigger as usize {
            0 => self.level_at(signals.kick_ago, false, 0.0),
            gate => {
                let (on, held, off) = signals.gates.get(gate - 1).copied().unwrap_or(NEVER_GATE);
                self.level_at(on, held, off)
            }
        }
    }
}

/// Seconds since a trigger that never came: far past any envelope's end.
pub const NEVER: f32 = 1e9;
/// A gate never pressed: (seconds since pressed, held, seconds since let go).
pub const NEVER_GATE: (f32, bool, f32) = (NEVER, false, NEVER);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Shape {
    Sine,
    Saw,
    Decay,
    Square,
}

impl Shape {
    pub const ALL: [Shape; 4] = [Shape::Sine, Shape::Saw, Shape::Decay, Shape::Square];

    /// The name people read; Jam's log names shapes by their Debug form, which must stay as it is.
    pub fn name(self) -> &'static str {
        match self {
            Shape::Sine => "Sine",
            Shape::Saw => "Saw",
            Shape::Decay => "Decay",
            Shape::Square => "Square",
        }
    }

    /// 0..1 at `phase` 0..1. Sine, Decay and Square are at 1 on the beat, so a hit lands on it.
    pub fn at(self, phase: f32) -> f32 {
        match self {
            Shape::Sine => 0.5 + 0.5 * (phase * std::f32::consts::TAU).cos(),
            Shape::Saw => phase,
            Shape::Decay => 1.0 - phase,
            Shape::Square => {
                if phase < 0.5 {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }
}

impl Param {
    pub fn new(value: f32) -> Param {
        Param { value, modulation: None }
    }

    /// Within 0..1, no NaN (serde writes it as `null`, which won't load), a finite modulation.
    pub fn mend(&mut self) {
        self.value = if self.value.is_finite() { self.value.clamp(0.0, 1.0) } else { 0.0 };
        if let Some(modulation) = &mut self.modulation {
            let finite = |x: f32, or: f32| if x.is_finite() { x } else { or };
            modulation.amount = finite(modulation.amount, 0.0).clamp(-1.0, 1.0);
            modulation.beats = finite(modulation.beats, 1.0);
            modulation.gate = finite(modulation.gate, 0.0);
            if let Source::Envelope(envelope) = &mut modulation.source {
                envelope.mend();
            }
        }
    }

    /// The value this frame, 0..1.
    pub fn at(&self, signals: &Signals) -> f32 {
        (self.value + self.moved(signals)).clamp(0.0, 1.0)
    }

    /// How far the modulation moves the value this frame, before clamping (a colour's Hue wraps it instead).
    pub fn moved(&self, signals: &Signals) -> f32 {
        self.modulation.as_ref().map_or(0.0, |m| {
            // a NaN gate from a hand-written file reads as no gate
            let gate = if m.gate.is_nan() { 0.0 } else { m.gate.clamp(0.0, 0.95) };
            let gated = |level: f32| ((level - gate) / (1.0 - gate)).max(0.0);
            m.amount
                * match m.source {
                    Source::Lfo => m.shape.at((signals.beat / m.beats.max(0.01)).rem_euclid(1.0)),
                    Source::Bass => gated(signals.bands[0]),
                    Source::Mid => gated(signals.bands[1]),
                    Source::High => gated(signals.bands[2]),
                    Source::Kick => gated(signals.loudest(KICK_HZ.0, KICK_HZ.1)),
                    Source::Hats => gated(signals.loudest(HATS_HZ.0, HATS_HZ.1)),
                    // the amount salts it, so two Random parameters differ when their amounts do
                    Source::Random => {
                        random_at(signals.beat / m.beats.max(0.01), m.shape == Shape::Sine, (m.amount.to_bits() as u64) << 32)
                    }
                    Source::Envelope(envelope) => envelope.at(signals),
                }
        })
    }
}

/// Random's 0..1 at `steps` periods since the downbeat: one value per whole step, from the step
/// number, the parameter's `salt` and a seed picked once per run, so the render thread, the
/// pictures and the UI agree without sharing state, and each start of the app plays new values.
/// shortcut: a Tap restarts the beat count, so the run's sequence starts over; carry a tap count
/// in `Signals` into the hash if that shows in a set.
/// The run's seed for Random modulation, picked at its first use unless `fix_random_seed` came first.
static SEED: std::sync::OnceLock<u64> = std::sync::OnceLock::new();

/// Make Random modulation play the same values every run (`cargo pictures`, whose two saves of one build must
/// match). Only before anything has read a Random value; false when the run's seed is already picked.
pub fn fix_random_seed(seed: u64) -> bool {
    SEED.set(seed).is_ok()
}

fn random_at(steps: f32, glide: bool, salt: u64) -> f32 {
    let seed =
        *SEED.get_or_init(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_nanos() as u64));
    let step = steps.floor();
    let value = |n: f32| {
        // splitmix64's finaliser over the step number
        let mut x = (n as i64 as u64).wrapping_add(seed ^ salt).wrapping_add(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((x ^ (x >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    };
    if !glide {
        return value(step);
    }
    let f = steps - step;
    value(step) + (value(step + 1.0) - value(step)) * f * f * (3.0 - 2.0 * f)
}

/// One step of an effect chain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Effect {
    /// Name of a built-in effect (see `EFFECTS`).
    pub kind: String,
    /// In the order the effect declares them; missing ones use the default.
    pub params: Vec<Param>,
    /// Off: kept in the chain, not drawn.
    #[serde(default = "on", skip_serializing_if = "is_on")]
    pub enabled: bool,
    /// Its own colours (RGB 0..1, the first `OWN_COLOURS`) in place of the built-in palette its
    /// colour sliders choose from; empty keeps the built-in one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colours: Vec<crate::Colour>,
    /// The Kinect, by serial number, an effect reading the depth draws from (`EffectDef::reads_depth`); None
    /// is the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
}

fn on() -> bool {
    true
}
fn is_on(value: &bool) -> bool {
    *value
}

impl Effect {
    /// The named built-in effect, or an FFGL plugin's (`ffgl::kind`) found here, with its default parameters.
    pub fn new(kind: &str) -> Option<Effect> {
        if let Some((_, file)) = crate::ffgl::parse(kind) {
            let (_, info) = crate::ffgl::usable(file)?;
            return Some(crate::ffgl::effect(file, &info));
        }
        let def = crate::EFFECTS.iter().find(|e| e.name == kind)?;
        Some(Effect {
            kind: kind.into(),
            params: def.params.iter().map(|(_, default)| Param::new(*default)).collect(),
            enabled: true,
            colours: Vec::new(),
            device: None,
        })
    }

    /// `Show::mend`'s part: every value and colour within 0..1, no NaN.
    fn mend(&mut self) {
        self.params.iter_mut().for_each(Param::mend);
        self.colours.iter_mut().for_each(crate::Colour::mend);
    }
}

/// `x`, or `or` where it is NaN or infinite (serde writes those as `null`, which won't load).
fn finite(x: &mut f32, or: f32) {
    if !x.is_finite() {
        *x = or;
    }
}

/// None where it is NaN or infinite.
fn finite_or_none(x: &mut Option<f32>) {
    *x = x.filter(|x| x.is_finite());
}

impl crate::Transition {
    fn mend(&mut self) {
        finite(&mut self.length, 0.0);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Layer {
    /// Which layer this is, so the app follows it through undo and the Agent: keep it as it is,
    /// and leave it out of a new layer.
    #[serde(default)]
    pub id: u32,
    pub name: String,
    pub blend: Blend,
    pub opacity: Param,
    /// Applied after the playing clip's own effects.
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// One slot per column.
    pub clips: Vec<Option<Clip>>,
    /// Column of the clip playing now. Not in the layer's serde: the file keeps it beside the show (`ShowFile`).
    #[serde(skip)]
    pub playing: Option<usize>,
    /// Hidden from the output without stopping its clip.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub bypass: bool,
    /// While any layer is soloed only soloed layers are drawn. Not saved: a live state like `playing`.
    #[serde(skip)]
    pub solo: bool,
    /// The group it belongs to, by index into `Show::groups`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<usize>,
    /// A clip still playing from a deck that is no longer shown; drawn while nothing else plays. Not saved.
    #[serde(skip)]
    pub held: Option<Held>,
    /// How a new clip replaces the old one, unless the clip has its own.
    #[serde(default, skip_serializing_if = "Transition::is_default")]
    pub transition: Transition,
    /// The crossfader side it is on; None is neither.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<Side>,
    /// The change running now. Not saved.
    #[serde(skip)]
    pub fade: Option<Fade>,
    /// When the clip it plays started, for a video's transport. Not saved.
    #[serde(skip)]
    pub clock: Option<crate::Clock>,
}

/// A clip held from a deck no longer shown, with that deck's index, so deleting the deck stops it,
/// and its column, so showing that deck again lights its slot.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub deck: usize,
    pub column: usize,
    pub clip: Clip,
}

impl Layer {
    /// Whether the layer is drawn, given whether any layer of the show is soloed.
    pub fn shown(&self, soloing: bool) -> bool {
        !self.bypass && (self.solo || !soloing)
    }

    /// An empty layer with `columns` slots.
    pub fn new(name: &str, columns: usize) -> Layer {
        Layer {
            id: Show::fresh_id(),
            name: name.into(),
            blend: Blend::Normal,
            opacity: Param::new(1.0),
            effects: Vec::new(),
            clips: vec![None; columns],
            playing: None,
            bypass: false,
            solo: false,
            group: None,
            held: None,
            transition: Transition::default(),
            side: None,
            fade: None,
            clock: None,
        }
    }

    /// Stop what it plays, and a clip held from another deck.
    pub fn stop(&mut self) {
        (self.playing, self.held) = (None, None);
    }

    /// Stop with the layer's transition: what plays fades out instead of cutting.
    pub fn stop_fading(&mut self, now: &Signals) {
        if let Some(clip) = self.live().cloned().filter(|_| !self.transition.cuts()) {
            self.fade = Some(Fade::after(self.fade.take(), Some(clip), self.clock, self.transition, now));
        }
        self.stop();
    }

    /// The transition a change to `incoming` uses: the clip's own, else the layer's.
    pub fn transition_to(&self, incoming: Option<&Clip>) -> Transition {
        incoming.and_then(|clip| clip.transition).unwrap_or(self.transition)
    }

    /// The clip it draws now: the one playing, else one held from another deck.
    pub fn live(&self) -> Option<&Clip> {
        self.playing.and_then(|column| self.clips.get(column)?.as_ref()).or(self.held.as_ref().map(|held| &held.clip))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Clip {
    /// Name of a built-in generator (see `GENERATORS`), or a label when the clip plays a patch or a video.
    pub generator: String,
    /// The name the user gave the clip; None shows `generator`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Path of the file the clip plays instead of a generator: a video, an image, or a folder of
    /// images stepping on the beat (`is_still`; those take `IMAGE_PARAMS`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<String>,
    /// The node graph the clip plays instead of a generator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch: Option<crate::Patch>,
    /// The generator's parameters, in the order it declares them; missing ones use the default.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<Param>,
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// An effect clip: no picture of its own; while it plays, its effects change what the layers
    /// under it (in its group, if it has one) have drawn, and the layer's opacity mixes it in.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fx: bool,
    /// Replaces the layer's transition when this clip comes in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<Transition>,
    /// A shape effect clip: it draws nothing; while it plays, the output lights slices with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<crate::ShapeEffect>,
    /// How a video clip moves through its file.
    #[serde(default, skip_serializing_if = "crate::Transport::is_default")]
    pub transport: crate::Transport,
    /// The text a text clip draws instead of a generator; its size, tracking and place are `params`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<crate::Text>,
    /// What the clip plays from outside the app (the camera) instead of a generator; its
    /// parameters are `CAMERA_PARAMS`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feed: Option<crate::Feed>,
    /// The camera (by name, as `cameras` lists it) or Kinect (by serial number, `kinects`) the feed
    /// comes from; None is the one chosen in Settings, or the first Kinect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    /// Its own colours (RGB 0..1, the first `OWN_COLOURS`) in place of the built-in palette its
    /// colour sliders choose from; empty keeps the built-in one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colours: Vec<crate::Colour>,
    /// The 3D source (`Show::objects`, by its id) the clip plays instead of a generator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object: Option<u32>,
}

impl Clip {
    /// `Show::mend`'s part: every value and colour of the clip, its effects, patch, shape and
    /// text within 0..1, and no NaN in its other numbers (serde writes it as `null`, which won't load).
    fn mend(&mut self) {
        self.params.iter_mut().for_each(Param::mend);
        self.colours.iter_mut().for_each(crate::Colour::mend);
        self.effects.iter_mut().for_each(Effect::mend);
        if let Some(patch) = &mut self.patch {
            patch.upgrade_ramps();
            for node in &mut patch.nodes {
                node.ports.iter_mut().for_each(|port| port.param.mend());
                node.pos.iter_mut().for_each(|x| finite(x, 0.0));
            }
        }
        if let Some(shape) = &mut self.shape {
            shape.tail.mend();
            shape.level.mend();
            finite(&mut shape.step, 1.0);
        }
        if let Some(text) = &mut self.text {
            text.colour.mend();
            finite(&mut text.every, 4.0);
        }
        if let Some(transition) = &mut self.transition {
            transition.mend();
        }
        let transport = &mut self.transport;
        finite(&mut transport.speed, 1.0);
        finite(&mut transport.start, 0.0);
        [&mut transport.bars, &mut transport.end].into_iter().chain(transport.cues.iter_mut()).for_each(finite_or_none);
    }

    /// A clip playing the named generator, or an FFGL source (`ffgl::kind`) found here, with its default
    /// parameters; any other name is just a label.
    pub fn new(generator: &str) -> Clip {
        let plugin = crate::ffgl::parse(generator).and_then(|(_, file)| crate::ffgl::usable(file));
        let params = match plugin {
            Some((_, info)) => info.params.iter().map(|param| Param::new(param.default)).collect(),
            None => crate::GENERATORS
                .iter()
                .find(|def| def.name == generator)
                .map_or_else(Vec::new, |def| def.params.iter().map(|(_, default)| Param::new(*default)).collect()),
        };
        Clip {
            generator: generator.into(),
            name: None,
            video: None,
            patch: None,
            params,
            effects: Vec::new(),
            fx: false,
            transition: None,
            shape: None,
            transport: crate::Transport::default(),
            text: None,
            feed: None,
            device: None,
            colours: Vec::new(),
            object: None,
        }
    }

    /// A clip playing the video or image file, or the folder of images, at `path`, labelled with its name.
    pub fn video(path: &Path) -> Clip {
        let name = path.file_name().map_or_else(|| "Video".into(), |name| name.to_string_lossy().into_owned());
        let video = path.to_string_lossy().into_owned();
        let params = if crate::is_still(&video) {
            crate::IMAGE_PARAMS.iter().map(|(_, default)| Param::new(*default)).collect()
        } else {
            Vec::new()
        };
        Clip { video: Some(video), params, ..Clip::new(&name) }
    }

    /// An effect clip of the named effect.
    pub fn effect(kind: &str) -> Option<Clip> {
        Some(Clip { effects: vec![Effect::new(kind)?], fx: true, ..Clip::new(kind) })
    }

    /// A text clip showing the default line, with the text parameters at their defaults.
    pub fn text() -> Clip {
        Clip {
            text: Some(crate::Text::default()),
            params: crate::TEXT_PARAMS.iter().map(|(_, default)| Param::new(*default)).collect(),
            ..Clip::new("Text")
        }
    }

    /// A clip playing the camera chosen in Settings, filling the composition, mirrored.
    pub fn camera() -> Clip {
        Clip {
            feed: Some(crate::Feed::Camera),
            params: crate::CAMERA_PARAMS.iter().map(|(_, default)| Param::new(*default)).collect(),
            ..Clip::new("Camera")
        }
    }

    /// A clip playing an Azure Kinect's depth, filling the composition, mirrored as the camera.
    pub fn depth() -> Clip {
        Clip {
            feed: Some(crate::Feed::Depth),
            generator: "Depth".into(),
            params: crate::DEPTH_PARAMS.iter().map(|(_, default)| Param::new(*default)).collect(),
            ..Clip::camera()
        }
    }

    /// A clip playing an Azure Kinect's infrared picture, as `depth`.
    pub fn infrared() -> Clip {
        Clip {
            feed: Some(crate::Feed::Infrared),
            generator: "Infrared".into(),
            params: crate::INFRARED_PARAMS.iter().map(|(_, default)| Param::new(*default)).collect(),
            ..Clip::camera()
        }
    }

    /// A shape effect clip of `kind`, on every slice, one beat a step.
    pub fn shape_effect(kind: crate::ShapeKind) -> Clip {
        Clip { shape: Some(crate::ShapeEffect::new(kind)), ..Clip::new(kind.name()) }
    }

    /// What the deck shows the clip as. An unnamed effect clip is called after the effects it has
    /// now, not the one it was made with, so dropping or removing an effect renames it; past the
    /// first only a count, so a long chain stays one short line ("Kaleido +4").
    pub fn title(&self) -> std::borrow::Cow<'_, str> {
        // an FFGL plugin by its own name, not the kind naming its file too
        fn shown(kind: &str) -> &str {
            crate::ffgl::parse(kind).map_or(kind, |(name, _)| name)
        }
        match &self.name {
            Some(name) => name.into(),
            None if self.fx && self.effects.len() > 1 => format!("{} +{}", shown(&self.effects[0].kind), self.effects.len() - 1).into(),
            None if self.fx && !self.effects.is_empty() => shown(&self.effects[0].kind).into(),
            None => shown(&self.generator).into(),
        }
    }

    /// A clip playing the starter patch.
    pub fn patch() -> Clip {
        Clip { patch: Some(crate::Patch::starter()), ..Clip::new("Patch") }
    }

    /// A patch clip of one shader node into the output, its parameters shown in Perform: the
    /// quickest way to a shader of one's own (the browser's Shader).
    pub fn shader() -> Clip {
        let mut patch = crate::Patch { nodes: vec![crate::Node::new(1, crate::OUTPUT, [420.0, 60.0])], ..crate::Patch::default() };
        let id = patch.add(crate::SHADER, [60.0, 60.0]);
        patch.connect(id, 1, 0);
        let node = patch.nodes.iter_mut().find(|node| node.id == id).expect("added above");
        // the node template reads an input, which a shader alone has not: it starts as a generator
        node.set_code(SHADER_CLIP.into());
        for port in &mut node.ports {
            port.exposed = true;
        }
        Clip { patch: Some(patch), ..Clip::new("Shader") }
    }

    /// The shader node of a clip made by `shader`: a patch whose only node besides the output is
    /// a shader node. Its inspector offers Edit shader.
    pub fn lone_shader(&self) -> Option<u32> {
        let patch = self.patch.as_ref()?;
        match patch.nodes.iter().filter(|node| node.kind != crate::OUTPUT).collect::<Vec<_>>()[..] {
            [node] if node.kind == crate::SHADER => Some(node.id),
            _ => None,
        }
    }
}

/// What the browser's Shader starts with: white rings that pulse on the kick (new generators start
/// white; colour is the user's to add).
const SHADER_CLIP: &str = "// WGSL that defines node(uv), the colour at uv (0..1 across and down).
// u.time, u.beat, u.aspect and u.audio (bass, mid, high) are there to use, and every
// uniform line becomes a slider from 0 to 1, or over a range: `// 2..16 step 1`.
uniform rings: f32 = 8; // 2..30
uniform pulse: f32 = 0.5;
fn node(uv: vec2f) -> vec3f {
    let p = (uv - 0.5) * vec2f(u.aspect, 1.0);
    let kick = pulse * exp(-6.0 * fract(u.beat));
    let r = length(p) * (1.0 - kick * 0.3) * rings - u.time * 0.5;
    return vec3f(smoothstep(0.3, 0.25, abs(fract(r) - 0.5)));
}";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Blend {
    Normal,
    Add,
    Screen,
    Multiply,
    Lighten,
    Darken,
    Overlay,
    Difference,
    Subtract,
    LumaKey,
    Mask,
}

impl Blend {
    pub const ALL: [Blend; 11] = [
        Blend::Normal,
        Blend::Add,
        Blend::Screen,
        Blend::Multiply,
        Blend::Lighten,
        Blend::Darken,
        Blend::Overlay,
        Blend::Difference,
        Blend::Subtract,
        Blend::LumaKey,
        Blend::Mask,
    ];

    /// What the blend pickers call it.
    pub fn name(self) -> &'static str {
        match self {
            Blend::Normal => "Normal",
            Blend::Add => "Add",
            Blend::Screen => "Screen",
            Blend::Multiply => "Multiply",
            Blend::Lighten => "Lighten",
            Blend::Darken => "Darken",
            Blend::Overlay => "Overlay",
            Blend::Difference => "Difference",
            Blend::Subtract => "Subtract",
            Blend::LumaKey => "Luma key",
            Blend::Mask => "Mask",
        }
    }

    /// Whether the composite pass reads the picture below in its shader: fixed-function blending
    /// cannot do these, because they depend on what is below in a way no factor expresses.
    pub fn reads_below(self) -> bool {
        // Add and Subtract too, so they clip as 8 bits did (`BELOW_FRAGMENT`)
        matches!(self, Blend::Overlay | Blend::Difference | Blend::Add | Blend::Subtract)
    }
}

/// Longest side of a composition: the texture limit the app asks the GPU for (`output::Gpu`).
pub const MAX_SIDE: u32 = 8192;

/// Write a file whole or not at all: to a temporary file beside it, then renamed over it, so a
/// crash or a power cut in the middle of a save leaves the file as it was.
pub fn write_whole(path: &Path, contents: &str) -> std::io::Result<()> {
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    // on the disk before the rename: a rename can outlive a power cut that its file's data does not
    let mut file = std::fs::File::create(&part)?;
    std::io::Write::write_all(&mut file, contents.as_bytes())?;
    file.sync_all()?;
    drop(file);
    // Windows refuses to replace a file another program holds open for a moment (Defender's scan,
    // the search indexer, OneDrive syncing Documents): access denied or a sharing violation. Try
    // again for about a third of a second before giving up, and leave no .part file behind.
    let mut wait = std::time::Duration::from_millis(10);
    loop {
        match std::fs::rename(&part, path) {
            Ok(()) => return Ok(()),
            Err(error)
                if wait.as_millis() <= 160
                    && (error.kind() == std::io::ErrorKind::PermissionDenied || (cfg!(windows) && error.raw_os_error() == Some(32))) =>
            {
                std::thread::sleep(wait);
                wait *= 2;
            }
            Err(error) => {
                let _ = std::fs::remove_file(&part);
                return Err(error);
            }
        }
    }
}

impl Show {
    /// An empty show of 1920 × 1080, no layers.
    pub fn new() -> Show {
        Show::default()
    }
}

impl Default for Show {
    fn default() -> Show {
        Show {
            width: 1920,
            height: 1080,
            master: Master::default(),
            layers: Vec::new(),
            name: String::new(),
            fps: 60,
            background: black(),
            effects: Vec::new(),
            groups: Vec::new(),
            decks: Vec::new(),
            deck: 0,
            crossfader: Crossfader::default(),
            media: Vec::new(),
            launch: Launch::Off,
            keep_tempo: false,
            new_transition: None,
            autopilot: Vec::new(),
            column_ids: Vec::new(),
            objects: Vec::new(),
            lights_on: Vec::new(),
        }
    }
}

/// A show as its file (and the autosave) holds it: the show plus the column each layer plays, so
/// a restart or a crash comes back to the set as it was (user, 2026-11-15). `playing` stays out of
/// `Layer`'s serde so the Agent's JSON, undo and the dirty check still treat firing as no edit.
#[derive(Clone, Debug, PartialEq)]
pub struct ShowFile {
    pub show: Show,
    pub playing: Vec<Option<usize>>,
    /// The tempo when it was saved, live like `playing`; opening it sets the tempo unless the show
    /// keeps the one playing (`Show::keep_tempo`).
    pub bpm: Option<f32>,
}

// By hand, as the show's JSON with a `playing` key added: `#[serde(flatten)]` buffers the show and
// then fails on its maps with number keys ("1" is no u32), so a saved show would not load again.
impl Serialize for ShowFile {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::Error;
        let mut value = serde_json::to_value(&self.show).map_err(S::Error::custom)?;
        if let Some(map) = value.as_object_mut() {
            if !self.playing.is_empty() {
                map.insert("playing".into(), serde_json::to_value(&self.playing).map_err(S::Error::custom)?);
            }
            if !self.show.lights_on.is_empty() {
                map.insert("lights_on".into(), serde_json::to_value(&self.show.lights_on).map_err(S::Error::custom)?);
            }
            if let Some(bpm) = self.bpm.filter(|bpm| bpm.is_finite()) {
                map.insert("bpm".into(), bpm.into());
            }
            map.insert("format".into(), FORMAT.into());
        }
        value.serialize(serializer)
    }
}

/// What a show file's `format` key says: missing in files from before 2026-11-15, 1 since tunnels'
/// Hole took the range below 0.25 (`hole_moved`), 2 since a layer's default transition is a
/// Difference (`cut_was_default`), 3 since that Difference takes 4 beats, not 8
/// (`difference_was_two_bars`), 4 since it takes 8 beats again (`difference_was_four_beats`), 5 since a
/// 3D Orbit's full Radius is 0.9 of the object, not 1.5 (`orbit_shrank`).
const FORMAT: u32 = 5;

/// A 3D source's Orbit rows (`Show::objects`' children) went round 1.5 × Radius of the object before
/// format 5 and 0.9 × Radius since (user, 2026-11-20: at full Radius the object left the frame), so a
/// file from before gets its Radius (value and modulation amount) × 5/3 and orbits as far as it did,
/// up to the new full Radius, which stays inside the frame.
fn orbit_shrank(value: &mut serde_json::Value) {
    // where Radius sits among Orbit's values
    const RADIUS: usize = 1;
    let Some(objects) = value.get_mut("objects").and_then(serde_json::Value::as_array_mut) else { return };
    let children = objects.iter_mut().filter_map(|object| object.get_mut("children")?.as_array_mut()).flatten();
    for child in children.filter(|child| child.get("kind").and_then(serde_json::Value::as_str) == Some("Orbit")) {
        let Some(radius) = child.get_mut("params").and_then(|params| params.get_mut(RADIUS)) else { continue };
        if let Some(old) = radius.get("value").and_then(serde_json::Value::as_f64) {
            radius["value"] = (old.clamp(0.0, 1.0) * 5.0 / 3.0).min(1.0).into();
        }
        if let Some(amount) = radius.pointer("/modulation/amount").and_then(serde_json::Value::as_f64) {
            radius["modulation"]["amount"] = (amount * 5.0 / 3.0).clamp(-1.0, 1.0).into();
        }
    }
}

/// Files leave a layer's transition out when it is the default, which was a Cut over one bar
/// before format 2: such layers get that written in, so an old show still cuts.
fn cut_was_default(value: &mut serde_json::Value) {
    left_out_was(value, serde_json::json!({ "kind": "Cut", "length": 4.0, "beats": true }));
}

/// And a Difference over two bars before format 3.
fn difference_was_two_bars(value: &mut serde_json::Value) {
    left_out_was(value, serde_json::json!({ "kind": "Difference", "length": 8.0, "beats": true }));
}

/// And a Difference over 4 beats before format 4.
fn difference_was_four_beats(value: &mut serde_json::Value) {
    left_out_was(value, serde_json::json!({ "kind": "Difference", "length": 4.0, "beats": true }));
}

/// Writes `transition` into every layer that left its own out.
fn left_out_was(value: &mut serde_json::Value, transition: serde_json::Value) {
    let Some(layers) = value.get_mut("layers").and_then(serde_json::Value::as_array_mut) else { return };
    for layer in layers.iter_mut().filter_map(serde_json::Value::as_object_mut) {
        layer.entry("transition").or_insert_with(|| transition.clone());
    }
}

/// serde reads a number past an `f32`'s range as infinity, then writes it as `null`, which won't
/// load: a hand-edited file would open once and save a show that never opens again (autosave too).
/// Every such number is held to the largest `f32`: finite, so it saves; it is not brought into its
/// field's range here (`Param::at` clamps what it plays).
pub fn fit_in_f32(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Number(number) => {
            if let Some(x) = number.as_f64().filter(|x| x.abs() > f32::MAX as f64) {
                *value = serde_json::json!(x.clamp(-f32::MAX as f64, f32::MAX as f64));
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(fit_in_f32),
        serde_json::Value::Object(map) => map.values_mut().for_each(fit_in_f32),
        _ => {}
    }
}

/// Tunnels' Hole (in Tunnel, the frames tunnels, Tunnel dots, Tunnel lines and Tunnel wrap) moved
/// up: what was 0..1 is now 0.25..1, and below 0.25 shrinks the dark middle (user, 2026-11-15), so
/// a file from before plays as it did. Walks the JSON so clips in hidden decks, effects anywhere
/// and patch nodes are all found.
fn hole_moved(value: &mut serde_json::Value) {
    // where Hole sits among each one's params
    const HOLES: [(&str, usize); 6] =
        [("Tunnel", 8), ("Tunnel frames", 9), ("Tunnel bend", 7), ("Tunnel dots", 7), ("Tunnel lines", 12), ("Tunnel wrap", 7)];
    let moved = |param: &mut serde_json::Value| {
        if let Some(old) = param.get("value").and_then(serde_json::Value::as_f64) {
            param["value"] = (0.25 + 0.75 * old.clamp(0.0, 1.0)).into();
        }
        if let Some(amount) = param.pointer("/modulation/amount").and_then(serde_json::Value::as_f64) {
            param["modulation"]["amount"] = (amount * 0.75).into();
        }
    };
    match value {
        serde_json::Value::Object(map) => {
            let name = map.get("generator").or_else(|| map.get("kind")).and_then(serde_json::Value::as_str);
            if let Some(&(_, at)) = HOLES.iter().find(|(tunnel, _)| Some(*tunnel) == name) {
                if let Some(param) = map.get_mut("params").and_then(|params| params.get_mut(at)) {
                    moved(param);
                } else if let Some(param) = map.get_mut("ports").and_then(|ports| ports.get_mut(at)).and_then(|port| port.get_mut("param"))
                {
                    moved(param);
                }
            }
            map.values_mut().for_each(hole_moved);
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(hole_moved),
        _ => {}
    }
}

impl<'de> Deserialize<'de> for ShowFile {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<ShowFile, D::Error> {
        use serde::de::Error;
        let mut value = serde_json::Value::deserialize(deserializer)?;
        fit_in_f32(&mut value);
        let format = value.as_object_mut().and_then(|map| map.remove("format")).and_then(|format| format.as_u64()).unwrap_or(0);
        if format < 1 {
            hole_moved(&mut value);
        }
        if format < 2 {
            cut_was_default(&mut value);
        }
        if format < 3 {
            difference_was_two_bars(&mut value);
        }
        if format < 4 {
            difference_was_four_beats(&mut value);
        }
        if format < 5 {
            orbit_shrank(&mut value);
        }
        let playing = value.as_object_mut().and_then(|map| map.remove("playing"));
        let playing = playing.map(serde_json::from_value).transpose().map_err(D::Error::custom)?.unwrap_or_default();
        // the BPM field's range; anything else (a hand edit) is left out
        let bpm = value.as_object_mut().and_then(|map| map.remove("bpm")).and_then(|bpm| bpm.as_f64()).map(|bpm| bpm as f32);
        let bpm = bpm.filter(|bpm| (20.0..=400.0).contains(bpm));
        // a hand edit that isn't a list of ids is left out, as a bad `bpm` is
        let lights_on = value.as_object_mut().and_then(|map| map.remove("lights_on"));
        let lights_on: Vec<LightsOn> = lights_on.and_then(|on| serde_json::from_value(on).ok()).unwrap_or_default();
        let show = Show { lights_on, ..serde_json::from_value(value).map_err(D::Error::custom)? };
        Ok(ShowFile { show, playing, bpm })
    }
}

impl From<&Show> for ShowFile {
    fn from(show: &Show) -> ShowFile {
        let playing = show.layers.iter().map(|layer| layer.playing).collect::<Vec<_>>();
        let playing = if playing.iter().all(Option::is_none) { Vec::new() } else { playing };
        // a Save mid-frame (⌘S) sees edits the frame's own mend has not reached yet: a NaN written
        // would make the file refuse to load
        let mut show = show.clone();
        show.mend();
        ShowFile { show, playing, bpm: None }
    }
}

impl ShowFile {
    /// The show, mended, with each layer playing its column where that slot holds a clip.
    pub fn into_show(self) -> Show {
        let mut show = self.show;
        show.mend();
        for (layer, column) in show.layers.iter_mut().zip(self.playing) {
            layer.playing = column.filter(|column| layer.clips.get(*column).is_some_and(Option::is_some));
        }
        show
    }
}

impl Show {
    /// `patch` alone, as a show of one layer playing it, `size` pixels big.
    pub fn patch_alone(patch: crate::Patch, size: (u32, u32)) -> Show {
        let layer =
            Layer { clips: vec![Some(Clip { patch: Some(patch), ..Clip::new("Patch") })], playing: Some(0), ..Layer::new("Preview", 1) };
        Show { width: size.0, height: size.1, layers: vec![layer], ..Show::new() }
    }

    /// Play every clip in `column`. Layers with an empty slot there keep
    /// what they are playing.
    pub fn fire_column(&mut self, column: usize) {
        for layer in &mut self.layers {
            if layer.clips.get(column).is_some_and(Option::is_some) {
                layer.playing = Some(column);
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        write_whole(path, &serde_json::to_string_pretty(&ShowFile::from(self))?)
    }

    /// Save with the tempo playing, which opening it brings back (`load_with_tempo`).
    pub fn save_with_tempo(&self, path: &Path, bpm: f32) -> std::io::Result<()> {
        write_whole(path, &serde_json::to_string_pretty(&ShowFile { bpm: Some(bpm), ..ShowFile::from(self) })?)
    }

    pub fn load(path: &Path) -> std::io::Result<Show> {
        Ok(Show::load_with_tempo(path)?.0)
    }

    /// The show and the tempo it was saved with, if it was.
    pub fn load_with_tempo(path: &Path) -> std::io::Result<(Show, Option<f32>)> {
        let file: ShowFile = serde_json::from_str(&std::fs::read_to_string(path)?)?;
        let bpm = file.bpm;
        Ok((file.into_show(), bpm))
    }

    /// A new layer as this show makes them: its transition is the show's `new_transition`.
    pub fn new_layer(&self, name: &str, columns: usize) -> Layer {
        Layer { transition: self.new_transition.unwrap_or_default(), ..Layer::new(name, columns) }
    }

    /// The show without what is live and not saved: what each layer plays, holds, fades and since
    /// when, solo and blackout. What undo and the Agent compare, so firing a clip is no edit.
    pub fn saved_part(&self) -> Show {
        let mut saved = self.clone();
        (saved.master.blackout, saved.master.strobe, saved.master.strobe_auto, saved.master.freeze) = (false, false, false, false);
        saved.lights_on.clear();
        for layer in &mut saved.layers {
            (layer.playing, layer.solo, layer.held, layer.fade, layer.clock) = (None, false, None, None, None);
        }
        for group in &mut saved.groups {
            group.solo = false;
        }
        saved
    }

    /// For each of this show's layers, where the same layer is in `other`: the one with its id,
    /// else the first not taken with its name, else the one in its place if no name took that. The one
    /// rule by which live state and what points into the deck follow layers across undo, the
    /// Agent and moves; by position alone, undoing Delete layer handed every layer above it its
    /// neighbour's playing column.
    pub fn match_layers(&self, other: &Show) -> Vec<Option<usize>> {
        let mut taken = vec![false; other.layers.len()];
        let mut found: Vec<Option<usize>> = self
            .layers
            .iter()
            .map(|layer| {
                let at = other.layers.iter().position(|o| layer.id != 0 && o.id == layer.id)?;
                taken[at] = true;
                Some(at)
            })
            .collect();
        // by name only where the id found nothing: an Agent answer may lose a layer's id
        for (layer, found) in self.layers.iter().zip(found.iter_mut()).filter(|(_, found)| found.is_none()) {
            let ids_elsewhere = |i: usize| self.layers.iter().any(|mine| mine.id != 0 && mine.id == other.layers[i].id);
            if let Some(at) = (0..other.layers.len()).find(|&i| !taken[i] && !ids_elsewhere(i) && other.layers[i].name == layer.name) {
                (*found, taken[at]) = (Some(at), true);
            }
        }
        for (index, found) in found.iter_mut().enumerate().filter(|(_, found)| found.is_none()) {
            if index < taken.len() && !taken[index] && !self.layers.iter().any(|layer| layer.name == other.layers[index].name) {
                (*found, taken[index]) = (Some(index), true);
            }
        }
        found
    }

    /// This show with what is live in `live` carried over (see `saved_part`), layers matched by
    /// `match_layers`; a layer whose slot no longer has the clip it played stays stopped.
    pub fn with_live_from(mut self, live: &Show) -> Show {
        let master = &live.master;
        (self.master.blackout, self.master.strobe, self.master.strobe_auto, self.master.freeze) =
            (master.blackout, master.strobe, master.strobe_auto, master.freeze);
        self.lights_on.clone_from(&live.lights_on);
        let groups = self.match_groups(live);
        for (group, from) in self.groups.iter_mut().zip(groups) {
            group.solo = from.is_some_and(|at| live.groups[at].solo);
        }
        let matched = self.match_layers(live);
        for (layer, from) in self.layers.iter_mut().zip(matched) {
            let Some(now) = from.map(|at| &live.layers[at]) else {
                (layer.playing, layer.solo, layer.held, layer.fade, layer.clock) = (None, false, None, None, None);
                continue;
            };
            (layer.solo, layer.held, layer.fade, layer.clock) = (now.solo, now.held.clone(), now.fade.clone(), now.clock);
            layer.playing = now.playing.filter(|column| layer.clips.get(*column).is_some_and(Option::is_some));
        }
        self
    }

    /// Bring what a file or the Agent wrote within what the app can run: a composition the GPU
    /// can hold (a side of 0 or past `MAX_SIDE` killed the render thread) and a deck that exists.
    pub fn mend(&mut self) {
        // every layer and group a non-zero id of its own, and none handed out again
        let ids = self.layers.iter().map(|layer| layer.id).chain(self.groups.iter().map(|group| group.id));
        let objects = self.objects.iter().flat_map(|object| std::iter::once(object.id).chain(object.children.iter().map(|child| child.id)));
        NEXT_ID.fetch_max(
            ids.chain(self.column_ids.iter().copied()).chain(objects).max().unwrap_or(0).saturating_add(1),
            std::sync::atomic::Ordering::Relaxed,
        );
        let mut seen = std::collections::HashSet::new();
        let layers = self.layers.iter_mut().map(|layer| &mut layer.id);
        let objects = self
            .objects
            .iter_mut()
            .flat_map(|object| std::iter::once(&mut object.id).chain(object.children.iter_mut().map(|child| &mut child.id)));
        for id in layers.chain(self.groups.iter_mut().map(|group| &mut group.id)).chain(self.column_ids.iter_mut()).chain(objects) {
            if *id == 0 || !seen.insert(*id) {
                *id = Show::fresh_id();
                seen.insert(*id);
            }
        }
        self.mend_objects();
        self.number_columns();
        let (groups, columns) = (self.groups.len(), self.column_ids.len());
        for layer in &mut self.layers {
            layer.opacity.mend();
            layer.effects.iter_mut().for_each(Effect::mend);
            layer.group = layer.group.filter(|group| *group < groups);
            layer.transition.mend();
            // readers index every layer's slots by column, so each has as many as the widest
            layer.clips.resize(columns, None);
            if let Some(held) = &mut layer.held {
                held.clip.mend();
            }
        }
        for group in &mut self.groups {
            group.opacity.mend();
            group.effects.iter_mut().for_each(Effect::mend);
        }
        self.effects.iter_mut().for_each(Effect::mend);
        self.every_slot().flatten().for_each(Clip::mend);
        self.background.mend();
        self.new_transition.iter_mut().for_each(crate::Transition::mend);
        let position = &mut self.crossfader.position;
        *position = if position.is_nan() { 0.0 } else { position.clamp(0.0, 1.0) };
        let master = &mut self.master;
        master.opacity = if master.opacity.is_nan() { 1.0 } else { master.opacity.clamp(0.0, 1.0) };
        master.speed = if master.speed.is_finite() { master.speed.clamp(0.0, 2.0) } else { 1.0 };
        (self.width, self.height) = (self.width.clamp(1, MAX_SIDE), self.height.clamp(1, MAX_SIDE));
        self.master.lights = if self.master.lights.is_nan() { 1.0 } else { self.master.lights.clamp(0.0, 1.0) };
        self.master.strobe_rate = if self.master.strobe_rate.is_nan() { strobe_rate() } else { self.master.strobe_rate.clamp(0.0, 1.0) };
        self.master.strobe_colour.mend();
        self.deck = self.deck.min(self.decks.len().saturating_sub(1));
        let columns = self.decks.iter_mut().map(|deck| &mut deck.autopilot).chain([&mut self.autopilot]);
        for column in columns.flatten() {
            column.energy = column.energy.map(|energy| energy.clamp(1, 4));
        }
    }

    /// An id no layer or group of this run has had, so a mapping set aside for a deleted one never
    /// comes back on another. Small, since the Agent copies them.
    pub fn fresh_id() -> u32 {
        NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    }

    /// One column id per column: new ones for columns that came without (a Jam pick appending
    /// one, a deck switch widening the deck, the Agent), the last ones dropped past the end.
    pub fn number_columns(&mut self) {
        let count = self.layers.iter().map(|layer| layer.clips.len()).max().unwrap_or(0);
        if self.column_ids.len() != count {
            self.column_ids.resize_with(count, Show::fresh_id);
        }
    }

    /// For each of this show's groups, where the same group is in `other`: the one with its id,
    /// else the first not taken with its name (an Agent answer may lose a group's id).
    pub fn match_groups(&self, other: &Show) -> Vec<Option<usize>> {
        let mut found: Vec<Option<usize>> =
            self.groups.iter().map(|group| other.groups.iter().position(|o| group.id != 0 && o.id == group.id)).collect();
        let mut taken: Vec<bool> = (0..other.groups.len()).map(|at| found.contains(&Some(at))).collect();
        for (group, found) in self.groups.iter().zip(found.iter_mut()).filter(|(_, found)| found.is_none()) {
            let ids_elsewhere = |i: usize| self.groups.iter().any(|mine| mine.id != 0 && mine.id == other.groups[i].id);
            if let Some(at) = (0..other.groups.len()).find(|&i| !taken[i] && !ids_elsewhere(i) && other.groups[i].name == group.name) {
                (*found, taken[at]) = (Some(at), true);
            }
        }
        found
    }

    /// Autopilot's settings for `column` of the deck shown.
    pub fn column_auto(&self, column: usize) -> ColumnAuto {
        self.autopilot.get(column).copied().unwrap_or_default()
    }

    /// The same, to change; the list grows to reach it.
    pub fn column_auto_mut(&mut self, column: usize) -> &mut ColumnAuto {
        if self.autopilot.len() <= column {
            self.autopilot.resize(column + 1, ColumnAuto::default());
        }
        &mut self.autopilot[column]
    }

    /// The plain show the tests and benchmarks are written against, and whose layers New show
    /// keeps (emptied): four layers, eight columns, a few clips placed (one of them a patch),
    /// the base layer already playing. Its slots are fixed by those tests; the look of a first
    /// start is `welcome`.
    pub fn demo() -> Show {
        let layer = |name: &str, blend, opacity, generators: &[&str]| Layer {
            blend,
            opacity: Param::new(opacity),
            clips: (0..8).map(|i| generators.get(i).map(|g| Clip::new(g))).collect(),
            ..Layer::new(name, 8)
        };
        let mut show = Show {
            layers: vec![
                layer("Base", Blend::Normal, 1.0, &["Gradient", "Plasma", "Noise flow", "Solid"]),
                layer("Textures", Blend::Lighten, 0.8, &["Noise flow", "Plasma", "Gradient"]),
                layer("Tunnels", Blend::Screen, 1.0, &["Rings", "Grid", "Rings"]),
                layer("Overlay", Blend::Add, 0.6, &["Bars", "Grid"]),
            ],
            ..Show::new()
        };
        show.layers[0].clips[4] = Some(Clip::patch());
        show.layers[0].playing = Some(0);
        show.number_columns();
        show
    }
}
