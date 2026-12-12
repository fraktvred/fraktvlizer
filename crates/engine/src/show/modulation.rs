//! A value that a modulator can move: `Param`, its `Modulation` and the sources, shapes and envelope it reads.

use super::*;

#[cfg(test)]
mod tests;

/// The ranges of the Kick and Hats modulation sources, in Hz.
pub const KICK_HZ: (f32, f32) = (40.0, 120.0);
pub const HATS_HZ: (f32, f32) = (6000.0, 14000.0);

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
    /// The LFO editor's wave, in place of `shape` for the LFO source. None plays `shape` exactly as
    /// before the editor, so older files (and Jam, which writes None) play as they always did; an
    /// older app leaves the field out and plays `shape`. Kept, like the rest, under other sources.
    /// Not in the Agent's schema, which is at its limit (with it, 32 723 of 31 000 characters; without Draw's
    /// points and the preset name still 32 159): the Agent reads it in the state and the brief says it in words,
    /// but its answers are not checked against it (the schema allows fields it doesn't list), and `mend` puts
    /// what it writes into range. Boxed, so the values that have none (nearly all) stay small.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(skip)]
    pub lfo: Option<Box<crate::Lfo>>,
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
pub(crate) fn saturating<'de, D: serde::Deserializer<'de>>(from: D) -> Result<u32, D::Error> {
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
            if let Some(lfo) = &mut modulation.lfo {
                lfo.mend();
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
            if let (Source::Lfo, Some(lfo)) = (m.source, &m.lfo) {
                return lfo.moved(signals, m.beats, m.amount);
            }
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

pub(crate) fn random_at(steps: f32, glide: bool, salt: u64) -> f32 {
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
