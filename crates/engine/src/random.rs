//! Random modulation's own settings (`Modulation::random`): sample & hold, Perlin noise, a looping pattern that
//! mutates, chaotic attractors and a coin flip. Pure functions of the step count and their own values, as all
//! modulation is (`Param::at` runs on several threads each frame).

use serde::{Deserialize, Serialize};

use crate::Shape;
use crate::show::{drawn, glided, saturating};

mod attractor;
#[cfg(test)]
mod tests;

pub use attractor::warm;

/// Most octaves of Perlin noise.
pub const MOST_OCTAVES: u32 = 6;
/// Most steps a looping pattern has.
pub const MOST_LOOP: u32 = 32;
/// Perlin noise rarely comes near its ends; stretched by this it uses most of the range (a guess).
const PERLIN_REACH: f32 = 1.6;
/// Mixed into the salt, so what a loop draws never follows what decides whether it draws.
const CHANCE_SALT: u64 = 0x4C4F_4F50;
const PHASE_SALT: u64 = 0x5048_4153;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum RandomKind {
    /// A new value each step, held and slid into the next by `glide`.
    Steps,
    Perlin,
    /// The same `steps` values over and over, each replaced now and then unless `lock` holds it.
    Loop,
    /// One axis of a chaotic system, about one orbit a step.
    Attractor,
    /// Each step full with the chance `chance`, else nothing.
    Bernoulli,
}

impl RandomKind {
    pub const ALL: [RandomKind; 5] =
        [RandomKind::Steps, RandomKind::Perlin, RandomKind::Loop, RandomKind::Attractor, RandomKind::Bernoulli];

    pub fn name(self) -> &'static str {
        match self {
            RandomKind::Steps => "S&H",
            RandomKind::Perlin => "Perlin",
            RandomKind::Loop => "Loop",
            RandomKind::Attractor => "Attractor",
            RandomKind::Bernoulli => "Bernoulli",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum System {
    Lorenz,
    Rossler,
    Thomas,
}

impl System {
    pub const ALL: [System; 3] = [System::Lorenz, System::Rossler, System::Thomas];

    pub fn name(self) -> &'static str {
        match self {
            System::Lorenz => "Lorenz",
            System::Rossler => "Rössler",
            System::Thomas => "Thomas",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    pub fn name(self) -> &'static str {
        ["X", "Y", "Z"][self as usize]
    }
}

/// Flat, so switching the kind in the UI loses nothing. Every field has a default, so a hand-written one may
/// leave any out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Random {
    pub kind: RandomKind,
    /// Steps, Loop and Bernoulli, 0..1: the share of a step spent sliding into the next value, landing on its start.
    pub glide: f32,
    /// Perlin, 1..=`MOST_OCTAVES`: each adds detail twice as fast.
    #[serde(deserialize_with = "saturating")]
    pub octaves: u32,
    /// Perlin, 0..1: how strong each octave is against the one before.
    pub roughness: f32,
    /// Loop, 1..=`MOST_LOOP`.
    #[serde(deserialize_with = "saturating")]
    pub steps: u32,
    /// Loop, 0..1 in whole percent: 1 repeats forever, 0 draws every step anew each time round.
    pub lock: f32,
    /// Loop's values, `MOST_LOOP` of them, as they were when the loop was last set (`caught`): so a pattern
    /// locked while it plays stays the one heard, in the saved show too.
    pub pattern: Vec<f32>,
    /// The time round `pattern` was caught in. Not saved: the beat count starts over with the app.
    /// shortcut: a loop that went through JSON in the same run (a kept Agent answer) mutates from the downbeat
    /// again and differs from itself before; carry this across there if a jump shows.
    #[serde(skip)]
    pub since: i64,
    /// Bernoulli, 0..1.
    pub chance: f32,
    pub system: System,
    pub axis: Axis,
    /// Tells one Random value from another. Of its own, so that dragging Amount never draws new values.
    #[serde(deserialize_with = "saturating")]
    pub seed: u32,
}

impl Default for Random {
    fn default() -> Random {
        // guesses, untried
        Random {
            kind: RandomKind::Steps,
            glide: 0.0,
            octaves: 3,
            roughness: 0.5,
            steps: 8,
            lock: 0.9,
            pattern: Vec::new(),
            since: 0,
            chance: 0.5,
            system: System::Lorenz,
            axis: Axis::X,
            seed: 0,
        }
    }
}

fn finite(x: f32, or: f32) -> f32 {
    if x.is_finite() { x } else { or }
}

impl Random {
    /// A new one for a value that plays `shape` (Sine glides, any other holds), with a seed from the clock.
    pub fn fresh(shape: Shape) -> Random {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_nanos() as u64);
        let glide = if shape == Shape::Sine { 1.0 } else { 0.0 };
        // the clock may tick in microseconds: its low bits alone would repeat
        let mut random = Random { glide, seed: (nanos.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 32) as u32, ..Random::default() };
        random.mend();
        random
    }

    /// Every number finite and in range, a whole pattern. Idempotent and cheap: `Show::mend` runs it on every
    /// frame's edit.
    pub fn mend(&mut self) {
        for (value, or) in [(&mut self.glide, 0.0), (&mut self.roughness, 0.5), (&mut self.lock, 0.9), (&mut self.chance, 0.5)] {
            *value = finite(*value, or).clamp(0.0, 1.0);
        }
        self.octaves = self.octaves.clamp(1, MOST_OCTAVES);
        self.steps = self.steps.clamp(1, MOST_LOOP);
        for value in &mut self.pattern {
            *value = finite(*value, 0.0).clamp(0.0, 1.0);
        }
        self.pattern.truncate(MOST_LOOP as usize);
        for slot in self.pattern.len()..MOST_LOOP as usize {
            self.pattern.push(drawn(slot as i64, self.salt()));
        }
    }

    fn salt(&self) -> u64 {
        (self.seed as u64) << 32
    }

    /// 0..1, `steps` steps since the downbeat.
    pub fn at(&self, steps: f32) -> f32 {
        let glide = finite(self.glide, 0.0).clamp(0.0, 1.0);
        let salt = self.salt();
        let value = match self.kind {
            RandomKind::Steps => glided(steps, glide, |step| drawn(step, salt)),
            RandomKind::Perlin => self.perlin(steps),
            RandomKind::Loop => glided(steps, glide, |step| self.looped(step)),
            RandomKind::Attractor => {
                // each value starts somewhere else on the orbit
                let start = drawn(0, salt ^ PHASE_SALT) * attractor::ORBITS as f32;
                attractor::at(self.system, self.axis, steps + start)
            }
            RandomKind::Bernoulli => glided(steps, glide, |step| if drawn(step, salt) < self.chance { 1.0 } else { 0.0 }),
        };
        finite(value, 0.0).clamp(0.0, 1.0)
    }

    fn perlin(&self, steps: f32) -> f32 {
        let (mut sum, mut total, mut strength) = (0.0, 0.0, 1.0);
        for octave in 0..self.octaves.clamp(1, MOST_OCTAVES) {
            let salt = self.salt() ^ (octave as u64 + 1);
            // the noise is 0 at every whole step: shifted, the octaves never all meet there
            let x = steps * (1 << octave) as f32 + drawn(0, salt ^ PHASE_SALT);
            let cell = x.floor();
            let f = x - cell;
            let slope = |step: i64| 2.0 * drawn(step, salt) - 1.0;
            let (a, b) = (slope(cell as i64) * f, slope(cell as i64 + 1) * (f - 1.0));
            let ease = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
            // one octave reaches ±0.5
            sum += strength * 2.0 * (a + (b - a) * ease);
            total += strength;
            strength *= finite(self.roughness, 0.5).clamp(0.0, 1.0);
        }
        0.5 + 0.5 * PERLIN_REACH * sum / total
    }

    /// Loop's value on `step`: what the slot last drew since the pattern was caught, else the pattern's own.
    fn looped(&self, step: i64) -> f32 {
        let steps = self.steps.clamp(1, MOST_LOOP) as i64;
        let (round, slot) = (step.div_euclid(steps), step.rem_euclid(steps));
        let kept = self.pattern.get(slot as usize).copied().unwrap_or_else(|| drawn(slot, self.salt()));
        // whole percent, so short of 100 % a step is kept 100 rounds on average and the walk back stays short
        let lock = (finite(self.lock, 1.0) * 100.0).round() / 100.0;
        if lock >= 1.0 {
            return kept;
        }
        // a Tap or a restart sets the beat count back: the pattern then mutates from the downbeat on
        let since = if round >= self.since { self.since } else { 0 };
        let draw = |round: i64| round * MOST_LOOP as i64 + slot;
        (since + 1..=round)
            .rev()
            .find(|round| drawn(draw(*round), self.salt() ^ CHANCE_SALT) >= lock)
            .map_or(kept, |round| drawn(draw(round), self.salt()))
    }

    /// Takes the loop `was` as it plays `steps` steps in (counted at its own rate) for this one's pattern, `now` steps
    /// in at the new rate: a change of Lock, Steps or Every goes on from what is heard.
    pub fn caught(&mut self, was: &Random, steps: f32, now: f32) {
        let length = was.steps.clamp(1, MOST_LOOP) as i64;
        let round = (steps.floor() as i64).div_euclid(length);
        self.pattern = was.pattern.clone();
        for (slot, value) in self.pattern.iter_mut().enumerate().take(length as usize) {
            *value = was.looped(round * length + slot as i64);
        }
        self.since = (now.floor() as i64).div_euclid(self.steps.clamp(1, MOST_LOOP) as i64);
    }
}
