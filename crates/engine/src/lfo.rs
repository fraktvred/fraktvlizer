//! The LFO editor's wave (`Modulation::lfo`): eight shapes with Skew, Width, Smooth, Steps and Phase, a rate on
//! the beat (with a feel) or in hertz, a start, and up to `MOST_POINTS` drawn points. A pure function of
//! `Signals` and its own values, as all modulation is (`Param::at` runs on several threads each frame).
//! The maths is the design boards' prototype (`raw`, `value`, `seg`, `at`), ported.

use serde::{Deserialize, Serialize};

use crate::show::{random_at, saturating};
use crate::{GATES, Modulation, NEVER, NEVER_GATE, Shape, Signals, Source};

mod presets;
#[cfg(test)]
mod tests;

pub use presets::{FOLDERS, Preset, YOURS, built_in};

/// Most points a drawn wave holds: a fixed size keeps it plain data in the show.
pub const MOST_POINTS: usize = 64;
/// Drift laid down as points for the editor: its own count, so a higher `MOST_POINTS` never changes it.
const DRIFT_POINTS: usize = 16;
/// Most levels Steps rounds to.
pub const MOST_STEPS: u32 = 16;
/// The range of a rate in hertz: 50 s a cycle to 8 a second.
pub const HZ: (f32, f32) = (0.02, 8.0);
/// The range of Pulse's Width.
pub const WIDTH: (f32, f32) = (0.05, 0.95);
/// Steepest slope a Smooth point may have, in heights per cycle.
pub const MOST_SLOPE: f32 = 6.0;
/// Hold and Drift draw this many new values a cycle.
const HOLD_STEPS: f32 = 4.0;
const DRIFT_STEPS: f32 = 2.0;
/// Mixed into Hold's and Drift's salt, so they never play Random's sequence for the same amount.
const SALT: u64 = 0x4C46_4F00;

/// The LFO, as the editor sets it. Every field has a default, so a hand-written or Agent-written LFO may
/// leave any out.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Lfo {
    pub shape: Wave,
    /// -1..1: moves the peak (Sine, Triangle, Saw, Ramp, Hold, Drift); 0 leaves it in the middle.
    pub skew: f32,
    /// 0.05..0.95: the share of a cycle Pulse is up.
    pub width: f32,
    /// 0..1: averages the wave over a little of the cycle, before Steps.
    pub smooth: f32,
    /// 0 or 1 off, else 2..=`MOST_STEPS` levels.
    #[serde(deserialize_with = "saturating")]
    pub steps: u32,
    /// 0..1 of a cycle.
    pub phase: f32,
    /// Times the modulation's `beats` (Rate::Beat only).
    pub feel: Feel,
    pub rate: Rate,
    /// Off: the value moves up from where it is set (amount × 0..1); on: either side of it (amount × −1..1).
    pub bipolar: bool,
    pub start: Start,
    /// Draw's points, by x from 0 to 1; kept under another shape, though the editor's Draw curve starts anew from
    /// the wave shown.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<Point>,
    /// The preset it was picked from: a label only, never a link (the values are a copy).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
}

impl Default for Lfo {
    fn default() -> Lfo {
        Lfo {
            shape: Wave::Sine,
            skew: 0.0,
            width: 0.5,
            smooth: 0.0,
            steps: 0,
            phase: 0.0,
            feel: Feel::Straight,
            rate: Rate::Beat,
            bipolar: false,
            start: Start::Free,
            points: Vec::new(),
            preset: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Wave {
    Sine,
    Triangle,
    Saw,
    Ramp,
    Pulse,
    /// A new random value each quarter cycle, held.
    Hold,
    /// A random value each half cycle, glided into the next.
    Drift,
    /// The drawn points.
    Draw,
}

impl Wave {
    pub const ALL: [Wave; 8] = [Wave::Sine, Wave::Triangle, Wave::Saw, Wave::Ramp, Wave::Pulse, Wave::Hold, Wave::Drift, Wave::Draw];

    pub fn name(self) -> &'static str {
        match self {
            Wave::Sine => "Sine",
            Wave::Triangle => "Triangle",
            Wave::Saw => "Saw",
            Wave::Ramp => "Ramp",
            Wave::Pulse => "Pulse",
            Wave::Hold => "Hold",
            Wave::Drift => "Drift",
            Wave::Draw => "Draw",
        }
    }

    /// Whether Skew moves this wave (Pulse has Width instead; Draw's points are where they are drawn).
    pub fn skews(self) -> bool {
        !matches!(self, Wave::Pulse | Wave::Draw)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Feel {
    Straight,
    /// × 1.5.
    Dotted,
    /// × 2/3.
    Triplet,
}

impl Feel {
    pub const ALL: [Feel; 3] = [Feel::Straight, Feel::Dotted, Feel::Triplet];

    pub fn times(self) -> f32 {
        match self {
            Feel::Straight => 1.0,
            Feel::Dotted => 1.5,
            Feel::Triplet => 2.0 / 3.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Rate {
    /// A cycle every `Modulation::beats` beats, times the feel.
    Beat,
    /// Cycles a second on the clock, `HZ`: for slow drifts that ignore the tempo.
    Hz(f32),
}

/// Where a cycle starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Start {
    /// On the beat count (or the clock), so every value on the same LFO moves together.
    Free,
    /// When the clip was launched.
    Launch,
    /// On every kick the audio input hears.
    Kick,
    /// When gate n (1..=`GATES`) is pressed.
    Gate(#[serde(deserialize_with = "saturating")] u32),
}

/// One of Draw's points, and how the wave goes on to the next.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Point {
    /// 0..1 of the cycle.
    pub x: f32,
    /// 0..1.
    pub y: f32,
    /// Smooth only: heights per cycle, ±`MOST_SLOPE`.
    pub slope: f32,
    pub after: Segment,
    /// Bend only, -1..1: above 0 it starts slow, below 0 fast.
    pub bend: f32,
}

impl Default for Point {
    fn default() -> Point {
        Point { x: 0.0, y: 0.0, slope: 0.0, after: Segment::Line, bend: 0.0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Segment {
    Line,
    /// A power curve, by the point's `bend`.
    Bend,
    /// A curve through both points' slopes.
    Smooth,
    /// Stays at the point's height until the next.
    Hold,
}

impl Segment {
    pub const ALL: [Segment; 4] = [Segment::Line, Segment::Bend, Segment::Smooth, Segment::Hold];
}

fn finite(x: f32, or: f32) -> f32 {
    if x.is_finite() { x } else { or }
}

impl Lfo {
    /// The LFO that plays an old shape exactly: Sine and Saw as they are, Decay as Ramp, Square as Pulse at half.
    pub fn from_shape(shape: Shape) -> Lfo {
        let wave = match shape {
            Shape::Sine => Wave::Sine,
            Shape::Saw => Wave::Saw,
            Shape::Decay => Wave::Ramp,
            Shape::Square => Wave::Pulse,
        };
        Lfo { shape: wave, ..Lfo::default() }
    }

    /// Beats a cycle takes on Rate::Beat: the modulation's `beats` by the feel.
    pub fn period(&self, beats: f32) -> f32 {
        (beats * self.feel.times()).max(0.01)
    }

    /// Cycles a second on Rate::Hz, in range whatever the file says.
    pub fn hz(&self) -> Option<f32> {
        match self.rate {
            Rate::Beat => None,
            Rate::Hz(hz) => Some(finite(hz, 0.5).clamp(HZ.0, HZ.1)),
        }
    }

    /// Cycles a second at this tempo (or on the clock in hertz).
    fn per_second(&self, signals: &Signals, beats: f32) -> f32 {
        match self.hz() {
            None => finite(signals.bpm, 120.0).max(1.0) / 60.0 / self.period(beats),
            Some(hz) => hz,
        }
    }

    /// Cycles run this frame. Free: from the downbeat on the beat, from the clock's start in hertz. Kick: from
    /// the last kick, and as Free until the first is heard (no audio input). Gate n: from its press while held,
    /// standing where it was let go once released, and at the start before the first press. Launch runs as
    /// Free: the clip's age since its launch is not in `Signals` yet (`shortcut: one set of signals a frame,
    /// add a per-clip age when Launch is wanted`), so the UI does not offer it. All ages, so it stays stateless.
    pub fn cycles(&self, signals: &Signals, beats: f32) -> f32 {
        let free = || match self.hz() {
            None => signals.beat / self.period(beats),
            Some(hz) => signals.seconds * hz,
        };
        let since = |age: f32| age.max(0.0) * self.per_second(signals, beats);
        match self.start {
            Start::Free | Start::Launch => free(),
            Start::Kick if signals.kick_ago.is_finite() && signals.kick_ago < NEVER * 0.5 => since(signals.kick_ago),
            Start::Kick => free(),
            Start::Gate(n) => {
                let (on, held, off) = signals.gates.get((n as usize).wrapping_sub(1)).copied().unwrap_or(NEVER_GATE);
                if !on.is_finite() || on >= NEVER * 0.5 {
                    0.0
                } else if held {
                    since(on)
                } else {
                    since(on - off.max(0.0))
                }
            }
        }
    }

    /// How far it moves a value this frame: `amount` times the wave, either side of 0 when bipolar.
    pub fn moved(&self, signals: &Signals, beats: f32, amount: f32) -> f32 {
        let v = self.wave_at(self.cycles(signals, beats), amount);
        amount * if self.bipolar { 2.0 * v - 1.0 } else { v }
    }

    /// The wave, 0..1, `x` cycles in: Smooth averages seven samples, then Steps rounds (so Steps
    /// always gives clean levels). `amount` salts Hold and Drift, as it does Random.
    pub fn wave_at(&self, x: f32, amount: f32) -> f32 {
        let salt = ((amount.to_bits() as u64) << 32) ^ SALT;
        let smooth = finite(self.smooth, 0.0).clamp(0.0, 1.0);
        let mut v = if smooth > 0.0 {
            (-3..=3).map(|i| self.raw(x + i as f32 * smooth * 0.04, salt)).sum::<f32>() / 7.0
        } else {
            self.raw(x, salt)
        };
        if self.steps >= 2 {
            let levels = (self.steps.min(MOST_STEPS) - 1) as f32;
            v = (v * levels).round() / levels;
        }
        if v.is_nan() { 0.0 } else { v.clamp(0.0, 1.0) }
    }

    /// The wave before Smooth and Steps, `x` cycles in.
    fn raw(&self, x: f32, salt: u64) -> f32 {
        let x = x + finite(self.phase, 0.0);
        let cycle = x.floor();
        self.in_cycle(cycle, x - cycle, salt)
    }

    /// The wave at `place` 0..1 through cycle number `cycle` (which only Hold and Drift read).
    fn in_cycle(&self, cycle: f32, place: f32, salt: u64) -> f32 {
        let w = self.warp(place);
        match self.shape {
            Wave::Sine => 0.5 + 0.5 * (w * std::f32::consts::TAU).cos(),
            Wave::Triangle => (1.0 - 2.0 * w).abs(),
            Wave::Saw => w,
            Wave::Ramp => 1.0 - w,
            Wave::Pulse => {
                if w < finite(self.width, 0.5).clamp(WIDTH.0, WIDTH.1) {
                    1.0
                } else {
                    0.0
                }
            }
            Wave::Hold => random_at((cycle + w) * HOLD_STEPS, false, salt),
            Wave::Drift => random_at((cycle + w) * DRIFT_STEPS, true, salt),
            Wave::Draw => drawn(&self.points, w),
        }
    }

    /// Where the middle of the cycle lies after Skew.
    fn middle(&self) -> f32 {
        if self.shape.skews() { 0.5 + 0.45 * finite(self.skew, 0.0).clamp(-1.0, 1.0) } else { 0.5 }
    }

    /// Skew's warp of a place in the cycle: the middle moves to `middle()`, the ends stay.
    fn warp(&self, place: f32) -> f32 {
        let m = self.middle();
        if place < m { 0.5 * place / m } else { 0.5 + 0.5 * (place - m) / (1.0 - m) }
    }

    /// The place in the cycle that the warp takes to `w`.
    fn unwarp(&self, w: f32) -> f32 {
        let m = self.middle();
        if w <= 0.5 { w * 2.0 * m } else { m + (w - 0.5) * 2.0 * (1.0 - m) }
    }

    /// This LFO's wave laid down as Draw's points, so switching to Draw keeps its look (before Phase, Smooth
    /// and Steps, which Draw keeps as they are).
    pub fn points_from(&self, amount: f32) -> Vec<Point> {
        let salt = ((amount.to_bits() as u64) << 32) ^ SALT;
        let point = |x: f32, y: f32, after| Point { x, y, slope: 0.0, after, bend: 0.0 };
        let m = self.middle();
        let mut points = match self.shape {
            Wave::Sine => (0..=8)
                .map(|i| {
                    let w = i as f32 / 8.0;
                    // the wave's slope through the warp, in heights per cycle
                    let stretch = if w < 0.5 { 0.5 / m } else { 0.5 / (1.0 - m) };
                    let slope = -std::f32::consts::PI * (w * std::f32::consts::TAU).sin() * stretch;
                    Point {
                        slope: slope.clamp(-MOST_SLOPE, MOST_SLOPE),
                        ..point(self.unwarp(w), self.in_cycle(0.0, self.unwarp(w), salt), Segment::Smooth)
                    }
                })
                .collect(),
            Wave::Triangle => vec![point(0.0, 1.0, Segment::Line), point(m, 0.0, Segment::Line), point(1.0, 1.0, Segment::Line)],
            Wave::Saw | Wave::Ramp => {
                let (from, to) = if self.shape == Wave::Saw { (0.0, 1.0) } else { (1.0, 0.0) };
                let mut line = vec![point(0.0, from, Segment::Line), point(1.0, to, Segment::Line)];
                if m != 0.5 {
                    line.insert(1, point(m, 0.5, Segment::Line));
                }
                line
            }
            Wave::Pulse => {
                let width = finite(self.width, 0.5).clamp(WIDTH.0, WIDTH.1);
                vec![point(0.0, 1.0, Segment::Hold), point(width, 0.0, Segment::Hold), point(1.0, 1.0, Segment::Line)]
            }
            Wave::Hold => {
                let mut held: Vec<Point> = (0..HOLD_STEPS as usize)
                    .map(|step| {
                        let x = self.unwarp(step as f32 / HOLD_STEPS);
                        point(x, self.in_cycle(0.0, x, salt), Segment::Hold)
                    })
                    .collect();
                held.push(point(1.0, held[0].y, Segment::Line));
                held
            }
            Wave::Drift => (0..DRIFT_POINTS)
                .map(|i| {
                    let x = i as f32 / (DRIFT_POINTS - 1) as f32;
                    point(x, self.in_cycle(0.0, x.min(0.9999), salt), Segment::Line)
                })
                .collect(),
            Wave::Draw => self.points.clone(),
        };
        mend_points(&mut points, true);
        points
    }

    /// Every number finite and in range, Draw's points in order from 0 to 1 (2 to `MOST_POINTS`), a gate that
    /// exists. Idempotent and cheap: `Show::mend` runs it on every frame's edit.
    pub fn mend(&mut self) {
        self.skew = finite(self.skew, 0.0).clamp(-1.0, 1.0);
        self.width = finite(self.width, 0.5).clamp(WIDTH.0, WIDTH.1);
        self.smooth = finite(self.smooth, 0.0).clamp(0.0, 1.0);
        self.steps = self.steps.min(MOST_STEPS);
        self.phase = finite(self.phase, 0.0).clamp(0.0, 1.0);
        if let Some(hz) = self.hz() {
            self.rate = Rate::Hz(hz);
        }
        if let Start::Gate(gate) = self.start
            && !(1..=GATES as u32).contains(&gate)
        {
            self.start = Start::Free;
        }
        mend_points(&mut self.points, self.shape == Wave::Draw);
    }
}

/// Points finite and in range, sorted by x, the first at 0 and the last at 1, at most `MOST_POINTS`; at
/// least two where `needed` (Draw) or where there are any.
fn mend_points(points: &mut Vec<Point>, needed: bool) {
    for point in points.iter_mut() {
        point.x = finite(point.x, 0.0).clamp(0.0, 1.0);
        point.y = finite(point.y, 0.0).clamp(0.0, 1.0);
        point.slope = finite(point.slope, 0.0).clamp(-MOST_SLOPE, MOST_SLOPE);
        point.bend = finite(point.bend, 0.0).clamp(-1.0, 1.0);
    }
    points.sort_by(|a, b| a.x.total_cmp(&b.x));
    if points.len() > MOST_POINTS {
        // the end stays the end
        let last = points[points.len() - 1];
        points.truncate(MOST_POINTS - 1);
        points.push(last);
    }
    match points.len() {
        0 if needed => points.extend([Point::default(), Point { x: 1.0, y: 1.0, ..Point::default() }]),
        0 => return,
        1 => points.push(Point { x: 1.0, ..points[0] }),
        _ => {}
    }
    points[0].x = 0.0;
    let last = points.len() - 1;
    points[last].x = 1.0;
}

/// Draw's wave at `x` 0..1 through the points, as the curve board's `at`.
fn drawn(points: &[Point], x: f32) -> f32 {
    match points {
        [] => 0.0,
        [only] => only.y,
        _ => {
            let i = points.windows(2).position(|pair| x <= pair[1].x).unwrap_or(points.len() - 2);
            let (a, b) = (&points[i], &points[i + 1]);
            let t = if b.x > a.x { ((x - a.x) / (b.x - a.x)).clamp(0.0, 1.0) } else { 0.0 };
            segment(a, b, t)
        }
    }
}

/// The height `t` 0..1 of the way from `a` to `b`, by `a`'s segment (the curve board's `seg`).
pub fn segment(a: &Point, b: &Point, t: f32) -> f32 {
    match a.after {
        Segment::Line => a.y + (b.y - a.y) * t,
        Segment::Bend => {
            let s = a.bend;
            let u = if s >= 0.0 { t.powf(1.0 + s * 4.0) } else { 1.0 - (1.0 - t).powf(1.0 - s * 4.0) };
            a.y + (b.y - a.y) * u
        }
        Segment::Smooth => {
            // cubic Hermite through the points' slopes, held inside the box
            let (d, t2) = (b.x - a.x, t * t);
            let t3 = t2 * t;
            ((2.0 * t3 - 3.0 * t2 + 1.0) * a.y + (t3 - 2.0 * t2 + t) * d * a.slope + (-2.0 * t3 + 3.0 * t2) * b.y + (t3 - t2) * d * b.slope)
                .clamp(0.0, 1.0)
        }
        Segment::Hold => {
            if t < 1.0 {
                a.y
            } else {
                b.y
            }
        }
    }
}
