//! Shape effects: effect clips that light the output's slices one after another (or together)
//! instead of changing the picture. The engine draws nothing for them; the output crate reads the
//! playing ones and gives the mapper a brightness, a fill and an edge line per slice. Plain data
//! and the timing maths only, so the engine still knows nothing of slices.
use serde::{Deserialize, Serialize};

use crate::{Param, Signals};

/// What a lit slice does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum ShapeKind {
    /// Only lit slices show their picture.
    Chase,
    /// A line runs round lit slices.
    Outline,
    /// Lit slices fill with white.
    Fill,
    /// Every slice of the group flashes on and off together.
    Strobe,
    /// Lit slices go dark, the others show their picture.
    Gap,
    /// Every slice of the group brightens and dims together, one breath a step.
    Pulse,
    /// Every slice of the group flashes white on the step and fades.
    Flash,
    /// A light with a trail runs round the border of every slice of the group, a lap a step.
    Trace,
    /// Dashes march round the border of every slice of the group, a dash a step.
    Dashes,
}

impl ShapeKind {
    pub const ALL: [ShapeKind; 9] = [
        ShapeKind::Chase,
        ShapeKind::Gap,
        ShapeKind::Outline,
        ShapeKind::Trace,
        ShapeKind::Dashes,
        ShapeKind::Fill,
        ShapeKind::Strobe,
        ShapeKind::Pulse,
        ShapeKind::Flash,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ShapeKind::Chase => "Chase",
            ShapeKind::Outline => "Outline",
            ShapeKind::Fill => "Fill",
            ShapeKind::Strobe => "Strobe",
            ShapeKind::Gap => "Gap",
            ShapeKind::Pulse => "Pulse",
            ShapeKind::Flash => "Flash",
            ShapeKind::Trace => "Trace",
            ShapeKind::Dashes => "Dashes",
        }
    }

    /// Lights every slice of the group at once and runs nowhere, so it has no order.
    pub fn together(self) -> bool {
        matches!(self, ShapeKind::Strobe | ShapeKind::Pulse | ShapeKind::Flash)
    }

    /// Runs round each slice's border (`ShapeEffect::run`) instead of from slice to slice.
    pub fn runs_round(self) -> bool {
        matches!(self, ShapeKind::Trace | ShapeKind::Dashes)
    }

    /// Its `tail` is how long each flash lasts, not a fade behind a chase.
    pub fn flashes(self) -> bool {
        matches!(self, ShapeKind::Strobe | ShapeKind::Flash)
    }
}

/// The order slices are lit in, by their place in the setup (screen by screen, slice by slice).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Order {
    #[default]
    Forward,
    Backward,
    /// Forward, then back.
    Bounce,
    /// A different slice each step, the same sequence every time.
    Random,
}

impl Order {
    pub const ALL: [Order; 4] = [Order::Forward, Order::Backward, Order::Bounce, Order::Random];

    pub fn name(self) -> &'static str {
        match self {
            Order::Forward => "Forward",
            Order::Backward => "Backward",
            Order::Bounce => "Bounce",
            Order::Random => "Random",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ShapeEffect {
    pub kind: ShapeKind,
    /// The slice group it runs on, by name (Output's ⌘G groups); None is every slice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default)]
    pub order: Order,
    /// Beats each slice stays lit (each flash, for Strobe).
    pub step: f32,
    /// 0..1: how long a slice fades after its step, as a share of the whole run; for Strobe, how
    /// much of each step the flash is on. A modulator can move it (a trail that grows with the bass).
    #[serde(deserialize_with = "number_or_param")]
    pub tail: Param,
    /// 0..1, how strongly it acts; a modulator on it makes the effect hit on the kick or pump on the beat.
    #[serde(default = "full")]
    pub level: Param,
}

fn full() -> Param {
    Param::new(1.0)
}

/// Shows saved before the tail (or a 3D text's Depth) could be modulated hold it as a bare number.
pub(crate) fn number_or_param<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Param, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Number(f32),
        Param(Param),
    }
    Ok(match Saved::deserialize(deserializer)? {
        Saved::Number(value) => Param::new(value),
        Saved::Param(param) => param,
    })
}

impl ShapeEffect {
    pub fn new(kind: ShapeKind) -> ShapeEffect {
        let tail = match kind {
            ShapeKind::Strobe | ShapeKind::Flash | ShapeKind::Dashes => 0.5,
            ShapeKind::Trace => 0.25,
            _ => 0.0,
        };
        ShapeEffect { kind, group: None, order: Order::Forward, step: 1.0, tail: Param::new(tail), level: full() }
    }

    /// Which of `count` slices is lit at step `step`.
    fn at(&self, step: i64, count: usize) -> usize {
        let n = count as i64;
        match self.order {
            Order::Forward => step.rem_euclid(n) as usize,
            Order::Backward => (n - 1 - step.rem_euclid(n)) as usize,
            Order::Bounce => {
                let period = (2 * n - 2).max(1);
                let phase = step.rem_euclid(period);
                (if phase < n { phase } else { period - phase }) as usize
            }
            Order::Random => (scramble(step) % count as u64) as usize,
        }
    }

    /// Where a running kind's light is on the border at `beat`: 0..1 round from the first corner
    /// (one lap a step for Trace, one dash a step for Dashes), and 1 or -1 for the way it moves.
    pub fn run(&self, beat: f32) -> (f32, f32) {
        let laps = beat / self.step.max(0.01);
        match self.order {
            Order::Forward => (laps.rem_euclid(1.0), 1.0),
            Order::Backward => ((-laps).rem_euclid(1.0), -1.0),
            Order::Bounce => {
                let half = (laps / 2.0).rem_euclid(1.0);
                if half < 0.5 { (2.0 * half, 1.0) } else { (2.0 - 2.0 * half, -1.0) }
            }
            // each lap starts somewhere else
            Order::Random => (((scramble(laps.floor() as i64) % 1000) as f32 / 1000.0 + laps.rem_euclid(1.0)).rem_euclid(1.0), 1.0),
        }
    }

    /// How lit slice `index` of `count` is now, 0..1 (its level not counted in).
    pub fn lit(&self, index: usize, count: usize, signals: &Signals) -> f32 {
        if count == 0 {
            return 0.0;
        }
        let (beat, tail) = (signals.beat, self.tail.at(signals));
        let step = self.step.max(0.01);
        let phase = (beat / step).rem_euclid(1.0);
        match self.kind {
            ShapeKind::Strobe => return if phase < tail.clamp(0.05, 1.0) { 1.0 } else { 0.0 },
            ShapeKind::Flash => return (1.0 - phase / tail.clamp(0.05, 1.0)).max(0.0),
            ShapeKind::Pulse => return 0.5 + 0.5 * (phase * std::f32::consts::TAU).cos(),
            ShapeKind::Trace | ShapeKind::Dashes => return 1.0,
            _ => {}
        }
        // a lone slice (a new screen has one) still needs a dark step, or a chase on it would never show
        let run = count.max(2);
        let now = (beat / step).floor() as i64;
        let Some(since) = (0..=run as i64).find(|back| self.at(now - back, run) == index) else { return 0.0 };
        if since == 0 {
            return 1.0;
        }
        let tail = tail.clamp(0.0, 1.0) * run as f32;
        if tail <= 0.0 { 0.0 } else { (1.0 - since as f32 / tail).max(0.0) }
    }
}

/// A fixed hash of a step: the same beat always picks the same.
fn scramble(step: i64) -> u64 {
    (step as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(31).wrapping_mul(0xbf58_476d_1ce4_e5b9)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chases_light_one_slice_a_step_and_tails_fade() {
        let chase = ShapeEffect::new(ShapeKind::Chase);
        let lit =
            |effect: &ShapeEffect, beat| (0..4).map(|i| effect.lit(i, 4, &Signals { beat, ..Signals::default() })).collect::<Vec<_>>();
        assert_eq!(lit(&chase, 0.5), [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(lit(&chase, 2.5), [0.0, 0.0, 1.0, 0.0]);
        assert_eq!(lit(&chase, 5.0), [0.0, 1.0, 0.0, 0.0], "round again");
        let back = ShapeEffect { order: Order::Backward, ..chase.clone() };
        assert_eq!(lit(&back, 0.5), [0.0, 0.0, 0.0, 1.0]);
        let bounce = ShapeEffect { order: Order::Bounce, ..chase.clone() };
        assert_eq!(
            (0..6).map(|beat| lit(&bounce, beat as f32).iter().position(|l| *l == 1.0).unwrap()).collect::<Vec<_>>(),
            [0, 1, 2, 3, 2, 1]
        );
        let random = ShapeEffect { order: Order::Random, ..chase.clone() };
        assert_eq!(lit(&random, 7.0).iter().filter(|l| **l == 1.0).count(), 1);
        assert_eq!(lit(&random, 7.0), lit(&random, 7.5), "the same step lights the same slice");
        // a tail of half the run: the slice lit one step ago is at half
        let tailed = ShapeEffect { tail: Param::new(0.5), ..chase.clone() };
        assert_eq!(lit(&tailed, 2.5), [0.0, 0.5, 1.0, 0.0]);
        let strobe = ShapeEffect::new(ShapeKind::Strobe);
        assert_eq!((lit(&strobe, 3.2), lit(&strobe, 3.7)), (vec![1.0; 4], vec![0.0; 4]));
        // one slice alone blinks: lit one step, dark the next
        let alone = |beat| chase.lit(0, 1, &Signals { beat, ..Signals::default() });
        assert_eq!((alone(0.5), alone(1.5)), (1.0, 0.0));
        let flash = ShapeEffect::new(ShapeKind::Flash);
        assert_eq!((lit(&flash, 3.0), lit(&flash, 3.25), lit(&flash, 3.7)), (vec![1.0; 4], vec![0.5; 4], vec![0.0; 4]));
        let pulse = ShapeEffect::new(ShapeKind::Pulse);
        assert_eq!((lit(&pulse, 2.0), lit(&pulse, 2.5)), (vec![1.0; 4], vec![0.0; 4]));
    }

    #[test]
    fn a_tail_saved_as_a_number_still_loads() {
        let old: ShapeEffect = serde_json::from_str(r#"{"kind":"Chase","step":1.0,"tail":0.25}"#).unwrap();
        assert_eq!((&old.tail, &old.level), (&Param::new(0.25), &Param::new(1.0)));
        let again: ShapeEffect = serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
        assert_eq!(again, old);
    }

    #[test]
    fn a_trace_laps_the_border_each_step_and_bounces_back() {
        let trace = ShapeEffect { step: 2.0, ..ShapeEffect::new(ShapeKind::Trace) };
        assert_eq!((trace.run(0.5), trace.run(5.0)), ((0.25, 1.0), (0.5, 1.0)));
        assert_eq!(ShapeEffect { order: Order::Backward, ..trace.clone() }.run(0.5), (0.75, -1.0));
        let bounce = ShapeEffect { order: Order::Bounce, ..trace.clone() };
        assert_eq!((bounce.run(1.0), bounce.run(3.0)), ((0.5, 1.0), (0.5, -1.0)));
        let random = ShapeEffect { order: Order::Random, ..trace };
        assert_eq!(random.run(4.2), random.run(4.2));
    }
}
