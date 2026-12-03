//! The tempo: tapped (`Tempo`), and found in the audio (`AutoTempo`, `estimate`).

use super::*;

/// Taps further apart than this start a new count instead of setting a very slow tempo.
const TAP_TIMEOUT: f64 = 2.0;

/// The tempo is the average gap between the taps of the last this many seconds (`Tempo::tap_window`,
/// Settings › Tap listens to the last). Longer is steadier (a 20 ms wobble per tap moves 150 BPM by
/// under 1 BPM once the window is full) but follows a real tempo change more slowly; pausing for
/// `TAP_TIMEOUT` starts over.
pub const TAP_WINDOW: f64 = 8.0;

/// Beats in a bar unless `Tempo::beats_per_bar` says otherwise (Settings › Beats per bar).
pub const BEATS_PER_BAR: f64 = 4.0;

/// How much faster or slower than the tempo the beat may run while Auto pulls it onto the music's
/// (`Tempo::pull`): 0.1 is up to a tenth, so an eighth of a beat at 124 BPM is caught up in 0.6 s.
/// Moved in one step, two estimates a second, the beat jumped and everything on it stuttered (user,
/// 2026-11-24: "it stutters every other second", in every view showing the picture). A guess.
const MOST_PULL: f64 = 0.1;

/// Beats per minute and where beat 0 is. Times are seconds on any clock the
/// caller keeps using.
pub struct Tempo {
    pub bpm: f64,
    /// Time of a downbeat.
    pub(super) origin: f64,
    /// Recent taps of the current count, oldest first.
    pub(super) taps: Vec<f64>,
    /// Auto: the tempo follows what `Levels` hears (`follow`). A tap or a typed BPM turns it off.
    pub auto: bool,
    /// The last estimate followed, so each is taken once.
    pub(super) followed: Option<Instant>,
    /// Auto heard this tempo outside `AutoTempo`'s range and left the tempo alone.
    pub outside: Option<f32>,
    /// The followed tempo before rounding to whole BPM, so small drifts still add up.
    pub(super) smoothed: f64,
    /// Seconds of taps averaged (`TAP_WINDOW`).
    pub tap_window: f64,
    /// Beats in a bar, for where a tap in Auto puts the bar's "1" (`BEATS_PER_BAR`).
    pub beats_per_bar: f64,
    /// Seconds `origin` still has to move to put the beats on the music's, taken a little at each
    /// `follow` (`MOST_PULL`), and the time of the last `follow` that took some.
    pub(super) pull: f64,
    pub(super) pulled_at: Option<f64>,
}

impl Default for Tempo {
    fn default() -> Tempo {
        Tempo {
            bpm: 120.0,
            origin: 0.0,
            taps: Vec::new(),
            auto: true,
            outside: None,
            followed: None,
            smoothed: 120.0,
            tap_window: TAP_WINDOW,
            beats_per_bar: BEATS_PER_BAR,
            pull: 0.0,
            pulled_at: None,
        }
    }
}

impl Tempo {
    /// Every tap puts a beat at `now`. From the second tap of a count on, the
    /// tempo follows the average gap between the taps of the last `tap_window` seconds.
    /// In Auto a tap only says where the bar starts (`bar_at`): Auto finds the beats, not the "1".
    pub fn tap(&mut self, now: f64) {
        if self.auto {
            self.bar_at(now);
            return;
        }
        if self.taps.last().is_some_and(|last| now - last > TAP_TIMEOUT) {
            self.taps.clear();
        }
        self.pull = 0.0;
        self.taps.push(now);
        let window = if self.tap_window.is_finite() { self.tap_window.max(1.0) } else { TAP_WINDOW };
        self.taps.retain(|tap| now - tap <= window);
        if self.taps.len() > 1 {
            // the range the BPM field has: a pad that bounces (two hits 30 ms apart) is not 2000 BPM
            self.bpm = (60.0 * (self.taps.len() - 1) as f64 / (now - self.taps[0])).clamp(20.0, 400.0);
        }
        self.origin = now;
    }

    /// Make the beat nearest `now` the first of a bar, moving the count by whole beats so the
    /// beats stay where Auto put them.
    fn bar_at(&mut self, now: f64) {
        self.bar_on((now - self.origin) * self.bpm / 60.0);
    }

    /// Make beat `beat` (of this count, rounded) the first of a bar, as `bar_at` does; returns how
    /// many beats the count went back by (0 up to a bar), so whoever keeps beats can follow.
    pub fn bar_on(&mut self, beat: f64) -> f64 {
        let back = beat.round().rem_euclid(self.beats_per_bar.max(1.0));
        self.origin += back * 60.0 / self.bpm;
        back
    }

    /// In Auto, take the newest estimate `levels` has: the tempo glides to it (or jumps, for a new
    /// track's), keeping the beat count where it is, and with `AutoTempo::phase` the beats are pulled
    /// towards the music's. `start` is the instant `now` counts from.
    pub fn follow(&mut self, levels: &Levels, start: Instant, now: f64) {
        if !self.auto {
            self.pull = 0.0;
            self.pulled_at = None;
            return;
        }
        // the pull still owed, as much as the time since the last call allows: the beat runs a little
        // fast or slow instead of jumping
        let since = self.pulled_at.map_or(0.0, |at| (now - at).clamp(0.0, 1.0));
        self.pulled_at = Some(now);
        let step = self.pull.clamp(-since * MOST_PULL, since * MOST_PULL);
        self.origin += step;
        self.pull -= step;
        let (settings, found) = {
            let beat = lock(&levels.beat);
            (beat.settings, beat.found)
        };
        // no clear beat (silence, a break): nothing is heard outside the range any more
        let Some(found) = found else {
            self.outside = None;
            return;
        };
        if self.followed == Some(found.at) {
            return;
        }
        self.followed = Some(found.at);
        // outside the range: said in the top bar, and the tempo stays as it is
        self.outside = (!(settings.min..=settings.max).contains(&found.bpm.round())).then_some(found.bpm);
        if self.outside.is_some() {
            return;
        }
        let heard = found.bpm as f64;
        // estimates wobble by a few tenths; a bigger step is a new tempo
        let new_tempo = (heard - self.smoothed).abs() >= 3.0;
        self.smoothed = if new_tempo { heard } else { self.smoothed + (heard - self.smoothed) * 0.3 };
        let bpm = if settings.whole { self.smoothed.round() } else { self.smoothed };
        let beats = (now - self.origin) * self.bpm / 60.0;
        self.bpm = bpm;
        self.origin = now - beats * 60.0 / bpm;
        if settings.phase {
            let at = found.at.saturating_duration_since(start).as_secs_f64() + settings.offset as f64 / 1000.0;
            // measured from where the beats are now, so it replaces what was still owed
            let beat = (at - (self.origin + self.pull)) * bpm / 60.0;
            // half way each estimate (two a second), so one estimate off by a quarter barely shows; a new
            // tempo (a new track) moves at once, within one tempo it glides (`MOST_PULL`)
            let error = (beat - beat.round()) * 0.5 * 60.0 / bpm;
            if new_tempo {
                self.origin += self.pull + error;
                self.pull = 0.0;
            } else {
                self.pull += error;
            }
        }
    }

    /// Beats since the downbeat; whole numbers fall on beats.
    pub fn beat(&self, now: f64) -> f32 {
        ((now - self.origin) * self.bpm / 60.0) as f32
    }

    /// When beat 0 was, on the caller's clock (the phone's beat squares count from it).
    pub fn origin(&self) -> f64 {
        self.origin
    }

    /// A typed or sent tempo: Auto off, and the beat at `now` stays where it was, so the count (and
    /// a bar's 1) never jumps; without the move, ×2 would double the beat count at once.
    pub fn set_bpm(&mut self, bpm: f64, now: f64) {
        if !bpm.is_finite() || bpm <= 0.0 {
            return;
        }
        let beats = (now - self.origin) * self.bpm / 60.0;
        self.bpm = bpm;
        self.origin = now - beats * 60.0 / bpm;
        self.smoothed = bpm;
        self.auto = false;
    }
}

/// How Auto tempo listens (File › Settings…). Every field defaults, so an old settings file loads.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AutoTempo {
    /// The slowest and fastest tempo it may find. Less than double apart, it cannot take a track
    /// for half or twice its tempo.
    pub min: f32,
    pub max: f32,
    /// Seconds of audio each estimate looks back: longer is steadier, shorter follows a change sooner.
    pub window: f32,
    /// Round to whole BPM, as most tracks are.
    pub whole: bool,
    /// Move the beats onto the music's, not only the tempo.
    pub phase: bool,
    /// Milliseconds the beats are moved by after that; negative is earlier. Makes up for what the
    /// app cannot measure: the projector's and the sound system's delays.
    pub offset: f32,
}

impl Default for AutoTempo {
    fn default() -> AutoTempo {
        let (min, max) = TEMPO_RANGES[DEFAULT_RANGE];
        AutoTempo { min, max, window: 8.0, whole: true, phase: true, offset: 0.0 }
    }
}

/// The tempo ranges Settings offers, as DJ software offers them: each an octave, so every tempo has exactly one
/// half or double inside and none has two; the last is a common default there, wider than an octave.
pub const TEMPO_RANGES: [(f32, f32); 10] = [
    (48.0, 95.0),
    (58.0, 115.0),
    (68.0, 135.0),
    (78.0, 155.0),
    (88.0, 175.0),
    (98.0, 195.0),
    (108.0, 215.0),
    (118.0, 235.0),
    (128.0, 255.0),
    (70.0, 180.0),
];

/// 98–195 (user, 2026-11-16): drum and bass at 174 sits well under the top, house at 128 stays 128.
pub const DEFAULT_RANGE: usize = 5;

/// What the audio thread heard: a tempo and the instant of a beat.
#[derive(Clone, Copy, Debug)]
pub struct Found {
    pub bpm: f32,
    pub at: Instant,
}

#[derive(Default)]
pub(super) struct Beat {
    pub(super) settings: AutoTempo,
    pub(super) found: Option<Found>,
}

/// The tempo of an onset curve sampled `rate` times a second, and how many frames before the
/// curve's end its last beat was. None without a clear beat. The search runs an octave past `min`
/// to `max` BPM each way and settles on an octave (or a third) of the best inside the range whenever it matches
/// about half as well; a tempo outside comes back only when nothing inside comes near, for the
/// caller to say so. Autocorrelation: the beat's length is the lag, searched in steps finer than a
/// frame, at which the curve best matches itself one to four beats on. Checked against real
/// tracks by `tests/tracks.rs` (drum and bass went from 41 % to 94 % right with this search). Where the
/// beats fall is read from `kicks` (the bass alone, as long as `onsets`) when it has any: with
/// all bands, offbeat hats can outweigh the kick and put the beat half a beat off.
pub fn estimate(onsets: &[f32], kicks: &[f32], rate: f32, min: f32, max: f32) -> Option<(f32, f32)> {
    let n = onsets.len();
    let mean = onsets.iter().sum::<f32>() / n.max(1) as f32;
    // blurred over three frames, so a beat that falls between two frames still matches itself
    let o: Vec<f32> = (0..n).map(|i| 0.5 * onsets[i] + 0.25 * (onsets[i.saturating_sub(1)] + onsets[(i + 1).min(n - 1)]) - mean).collect();
    let half = n / 2;
    let ac: Vec<f32> = (0..=half).map(|lag| (lag..n).map(|i| o[i] * o[i - lag]).sum::<f32>() / (n - lag) as f32).collect();
    if half < 4 || ac[0] <= 1e-9 {
        return None;
    }
    // the curve's match with itself between whole frames (at ~90 frames a second one frame is 6 BPM at
    // 174), as a Catmull-Rom curve: a straight line between frames peaks only on whole frames, which
    // read 128 as 127.7
    let ac_at = |lag: f32| {
        let (i, t) = (lag.floor() as isize, lag.fract());
        let p = |j: isize| ac[j.clamp(0, half as isize) as usize];
        let (p0, p1, p2, p3) = (p(i - 1), p(i), p(i + 1), p(i + 2));
        p1 + 0.5 * t * (p2 - p0 + t * (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3 + t * (3.0 * (p1 - p2) + p3 - p0)))
    };
    // a beat's length matches at one to four beats (as many as the window holds): the 0.5 a hat or an
    // offbeat matches at drops out at the others, and drum and bass's two-beat pattern counts for 174
    // as much as for 87, so the range picks between those two
    let score = |lag: f32| {
        let fits = (1..=4).map(|k| k as f32 * lag).take_while(|l| *l < half as f32 - 1.0);
        let (sum, count) = fits.fold((0.0, 0), |(sum, count), l| (sum + ac_at(l), count + 1));
        if count == 0 { f32::MIN } else { sum / count as f32 }
    };
    let bpm = |lag: f32| 60.0 * rate / lag;
    const STEP: f32 = 0.05;
    // the lags of the tempos from `slowest` to `fastest`, STEP frames apart
    let grid = |slowest: f32, fastest: f32| {
        let (shortest, longest) = ((60.0 * rate / fastest).max(2.0), (60.0 * rate / slowest).min(half as f32 - 2.0));
        (0..).map(move |i| shortest + i as f32 * STEP).take_while(move |l| *l <= longest)
    };
    let best = |lags: &mut dyn Iterator<Item = f32>| lags.max_by(|a, b| score(*a).total_cmp(&score(*b)));
    let (min, max) = (min.min(max), max.max(min));
    let mut lag = best(&mut grid((min / 2.0).max(30.0), (max * 2.0).min(400.0)))?;
    if !(min..=max).contains(&bpm(lag)) {
        // a third of it too: kicks match kicks three beats on as well as one, so the slowest tempos
        // can win by a hair (140 with offbeat hats read 46.7, whose octave is 93.3)
        let octave_of = |l: f32| [0.25, 1.0 / 3.0, 0.5, 2.0, 4.0].iter().any(|o| (l / (lag * o) - 1.0).abs() < 0.03);
        // only an octave (or that third) of it: other tempos inside (a drum and bass break at two
        // thirds) are not the beat
        lag = match best(&mut grid(min, max).filter(|l| octave_of(*l))) {
            Some(inside) if score(inside) > 0.5 * score(lag) => inside,
            // nothing inside comes near: the octave nearest the range, for the caller to say so
            _ => [0.5, 1.0, 2.0]
                .map(|o| lag * o)
                .into_iter()
                .min_by(|a, b| {
                    let off = |l: &f32| (min - bpm(*l)).max(bpm(*l) - max).max(0.0);
                    off(a).total_cmp(&off(b))
                })
                .unwrap_or(lag),
        };
    }
    // a beat that barely repeats is no beat: a laptop microphone across the room hears so little of
    // the drums that its best guess is noise (a recording read 147 to 192 for a 174 track, every one
    // under 0.15 while clean tracks rarely are); better to keep the tempo than to jump to a wrong one
    if ac_at(lag) < 0.1 * ac[0] || score(lag) < CLEAR_BEAT * ac[0] {
        return None;
    }
    // between grid steps: the top of a parabola through the neighbours
    let (a, b, c) = (score(lag - STEP), score(lag), score(lag + STEP));
    let bend = a - 2.0 * b + c;
    let period = lag + if bend < 0.0 { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) * STEP } else { 0.0 };
    // where the beats fall: the offset back from the end whose every period has the most onset
    let onsets = if kicks.iter().sum::<f32>() > 0.1 * onsets.iter().sum::<f32>() { kicks } else { onsets };
    let at = |since: usize| {
        (0..)
            .map(|j| n as f32 - 1.0 - since as f32 - j as f32 * period)
            .take_while(|i| *i >= 0.0)
            .map(|i| onsets[i.round() as usize])
            .sum::<f32>()
    };
    let since = (0..period.ceil() as usize).max_by(|a, b| at(*a).total_cmp(&at(*b)))?;
    Some((60.0 * rate / period, since as f32))
}
