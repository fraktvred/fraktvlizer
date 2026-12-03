//! What part of a track plays: fed once a beat with the kick's onset,
//! what `Levels::heard` has and the bass over the beat (`Levels::take_bass`), it names the section each bar from
//! the bass against its own sinking peak. Every number is a share of the music's own
//! levels, so the input gain, Auto and how loud the source plays change nothing. Tuned on
//! a DJ program's phrases of a private reference set of tracks (`tests/sections.rs`). Autopilot reads it to pick on
//! the phrase; nothing here knows Jam or Classic.
use std::collections::VecDeque;

/// A beat whose bass rose this much (`Levels::take_kick`, log energy per onset frame) has a kick:
/// for the log only, as the kick reads the sections worse than the bass does. Kick-started
/// envelopes start where the bass first rises past it (`Analyzer::stamp_kick`).
pub const KICK_ONSET: f32 = 1.0;
/// Mid + high rising faster than this share of their loud per bar, over the last four bars, is a
/// Build (the reference's Up read Build 16 % at the first rule, 30 to 40 % now).
pub const RISE: f32 = 0.01;
/// Every heard band (before gain) under this for `QUIET_SECONDS` is no input.
const QUIET: f32 = 0.01;
const QUIET_SECONDS: f64 = 4.0;
/// Mid + high's and the bar's bass hits' "loud" is this quantile of them at the last `LOUD_BARS`
/// bar lines (2 minutes at 128).
const LOUD_QUANTILE: f32 = 0.8;
const LOUD_BARS: usize = 64;
/// The heard bass's loud is `PEAK_SHARE` of its peak, which sinks by `PEAK_KEEP` a bar: a track with half
/// the last one's bass reads its drops after about 12 bars. A quantile of the last 2 minutes
/// (before 2026-11-17's second tuning) held the last track's bass so long that 12 % of the drops in
/// a set of drum and bass and bass music never read Drop and 90 were lost midway (8 % and 42 now).
const PEAK_SHARE: f32 = 0.9;
const PEAK_KEEP: f32 = 0.975;
/// The bass's loud is never under this share of mid + high's, so the first intro after a start,
/// pads and hats with a little bass, is not a drop to itself (84 % of intro bars Drop without, 57 % with).
const FLOOR: f32 = 0.2;
/// Heard bass at this share of loud starts a Drop, and a Drop lasts while it stays above `STAY`:
/// the gap is what keeps a drop through its fills. A Drop read against the bass's one-minute median
/// (before 2026-11-17) dropped out of half of all drops, the median climbing to the drop itself.
const DROP: f32 = 0.75;
const STAY: f32 = 0.6;
/// Heard bass under this share of loud is a Breakdown.
const BREAKDOWN: f32 = 0.5;
/// After `CATCH_BARS` bars whose bass (`Levels::take_bass`, averaged over the bar's beats) stayed
/// under `GONE` of its loud, `CATCH_BEATS` beats in a row with it back at `CATCH` are a drop caught
/// at once, on the beat: the drop began `CATCH_BEATS` beats before the one that catches it. The
/// bass, not the kick: half of the music played (dubstep, drum and bass) has no kick on every beat.
/// One beat caught twice as many bass hits in a build and impact booms as drops; the bar's catch
/// (before 2026-11-17's step 3) heard the drop 3.8 beats in and landed it a bar after that.
const CATCH: f32 = 0.9;
const GONE: f32 = 0.5;
const CATCH_BARS: u32 = 3;
pub const CATCH_BEATS: u32 = 2;
/// A Drop ends when the whole mix (`Levels::take_level`) of each of the last `QUIET_BARS` bars is
/// under `QUIETER` of the `QUIET_FROM` bars before them, without waiting for the heard bass's 4 s
/// average or the next bar's confirmation: at many drop ends the bass barely falls, the mix does
/// (user, 2026-11-17: it left a drop too late). A long fill does it
/// too, so for `RECATCH_BARS` after, the mix back at `RECATCH` of the drop's for `CATCH_BEATS`
/// beats is a drop caught again, without the bass gone for `CATCH_BARS` first. Until the mix is
/// back over `QUIETER` of the drop's, the bass alone reads no Drop (in half of the reference's
/// breakdowns it stays as loud as in the drop).
const QUIETER: f32 = 0.73;
const QUIET_BARS: usize = 2;
const QUIET_FROM: usize = 4;
const RECATCH: f32 = 1.0;
const RECATCH_BARS: u32 = 4;

/// A section of the music; Drop, Build, Chill and Breakdown are Jam's vibes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Section {
    /// No input: every band near silent.
    #[default]
    None,
    Drop,
    Build,
    Chill,
    Breakdown,
}

impl Section {
    pub fn name(self) -> &'static str {
        match self {
            Section::None => "No input",
            Section::Drop => "Drop",
            Section::Build => "Build",
            Section::Chill => "Chill",
            Section::Breakdown => "Breakdown",
        }
    }
}

/// The numbers a bar's section was read from, for the log, so the thresholds can be tuned.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    /// Of the last four beats, how many had a kick.
    pub kicks: u32,
    /// Beats in a row without a kick in 3 of the last 4.
    pub without: u32,
    /// Mid + high's rise per bar over the last four bars, as a share of their loud.
    pub rise: f32,
    /// The bass heard at the bar line.
    pub bass: f32,
    /// What the heard bass is measured against (`PEAK_SHARE` of its sinking peak).
    pub loud: f32,
}

#[derive(Clone, Copy)]
struct Beat {
    kick: bool,
}

/// The section, read once a bar from the beats fed in.
#[derive(Default)]
pub struct Sections {
    beats: VecDeque<Beat>,
    /// Mid + high, averaged over each of the last bars, oldest first.
    bars: VecDeque<f32>,
    /// The bar being heard: its mid + high, its bass hits and its whole mix, summed, and its beats.
    bar: (f32, f32, f32, u32),
    /// The whole mix of the last `QUIET_FROM + QUIET_BARS` bars, oldest first.
    levels: VecDeque<f32>,
    /// After a Drop ended by its quiet, until the mix is that loud again: the drop's whole mix, and
    /// the bars left to catch it again. Meanwhile the bass alone reads no Drop.
    quiet_exit: Option<(f32, u32)>,
    /// Beats in a row with the whole mix back at `RECATCH` of the drop's.
    loud_back: u32,
    /// The bar's bass hits and its mid + high at the last `LOUD_BARS` bar lines.
    basses: VecDeque<[f32; 2]>,
    /// The heard bass's peak, sinking by `PEAK_KEEP` a bar.
    peak: f32,
    section: Section,
    /// A section read at the last bar line that differs from `section`: it counts if the next bar reads it too.
    pending: Option<Section>,
    without: u32,
    /// Bars in a row whose bass hits stayed under `GONE` of their loud.
    low_bars: u32,
    /// When every band last went quiet, while it stays quiet.
    quiet_since: Option<f64>,
    caught: bool,
    /// A drop was caught in the bar being heard.
    caught_in_bar: bool,
    /// Beats in a row whose bass is back at `CATCH` of its loud.
    back: u32,
    /// The bar's bass hits' loud, as the last bar line had it.
    loud_hits: f32,
    reading: Reading,
}

impl Sections {
    /// One beat, at `at` seconds, with the kick's onset during it, `heard` at its end, and the bass
    /// and the whole mix averaged over it (`Levels::take_bass`, `Levels::take_level`); `ends_bar` on
    /// the bar's last beat, where the section is read. True when this beat caught a drop, which
    /// began `CATCH_BEATS` beats ago.
    pub fn beat(&mut self, at: f64, onset: f32, heard: [f32; 3], bass: f32, level: f32, ends_bar: bool) -> bool {
        let heard = heard.map(|level| if level.is_finite() { level } else { 0.0 });
        let bass = if bass.is_finite() { bass } else { 0.0 };
        let level = if level.is_finite() { level } else { 0.0 };
        self.beats.push_back(Beat { kick: onset.is_finite() && onset > KICK_ONSET });
        while self.beats.len() > 4 {
            self.beats.pop_front();
        }
        let present = self.beats.iter().filter(|beat| beat.kick).count() >= 3;
        self.without = if present { 0 } else { self.without + 1 };
        if heard.iter().all(|level| *level < QUIET) {
            self.quiet_since.get_or_insert(at);
        } else {
            self.quiet_since = None;
        }
        self.bar = (self.bar.0 + heard[1] + heard[2], self.bar.1 + bass, self.bar.2 + level, self.bar.3 + 1);
        // the bass back after a gap is the drop, caught on the beat it comes
        self.back = if self.loud_hits > 0.0 && bass >= CATCH * self.loud_hits { self.back + 1 } else { 0 };
        // or, soon after a drop ended by its quiet, the mix as loud as the drop again (it was a fill)
        self.loud_back = match self.quiet_exit {
            Some((drop, left)) if left > 0 && level >= RECATCH * drop => self.loud_back + 1,
            _ => 0,
        };
        let back = (self.low_bars >= CATCH_BARS && self.back >= CATCH_BEATS) || self.loud_back >= CATCH_BEATS;
        let catch = self.section != Section::Drop && self.section != Section::None && back && self.quiet_since.is_none();
        if catch {
            self.quiet_exit = None;
        }
        if catch {
            (self.section, self.pending, self.caught, self.caught_in_bar, self.low_bars) = (Section::Drop, None, true, true, 0);
        }
        if ends_bar {
            self.end_bar(at, heard[0], catch);
        }
        catch
    }

    fn end_bar(&mut self, at: f64, heard_bass: f32, catch: bool) {
        let (highs, hits, level, n) = std::mem::take(&mut self.bar);
        let n = n.max(1) as f32;
        self.levels.push_back(level / n);
        while self.levels.len() > QUIET_FROM + QUIET_BARS {
            self.levels.pop_front();
        }
        self.quiet_exit = self.quiet_exit.map(|(drop, left)| (drop, left.saturating_sub(1))).filter(|(drop, _)| level / n < QUIETER * drop);
        self.bars.push_back(highs / n);
        while self.bars.len() > 4 {
            self.bars.pop_front();
        }
        self.basses.push_back([hits / n, highs / n]);
        while self.basses.len() > LOUD_BARS {
            self.basses.pop_front();
        }
        let loud = |i: usize| {
            let mut all: Vec<f32> = self.basses.iter().map(|b| b[i]).collect();
            all.sort_by(f32::total_cmp);
            all[((all.len() - 1) as f32 * LOUD_QUANTILE) as usize].max(f32::MIN_POSITIVE)
        };
        self.peak = (self.peak * PEAK_KEEP).max(heard_bass);
        let loud_highs = loud(1);
        let floor = FLOOR * loud_highs;
        let (loud_heard, loud_hits) = ((PEAK_SHARE * self.peak).max(floor).max(f32::MIN_POSITIVE), loud(0).max(floor));
        self.loud_hits = loud_hits;
        let (bass, hit) = (heard_bass / loud_heard, hits / n / loud_hits);
        let rise = if self.bars.len() >= 4 { slope(&self.bars) / loud_highs } else { 0.0 };
        self.reading = Reading {
            kicks: self.beats.iter().filter(|beat| beat.kick).count() as u32,
            without: self.without,
            rise,
            bass: heard_bass,
            loud: loud_heard,
        };
        // the whole mix quieter for `QUIET_BARS` than the drop before: the drop is over at once
        let levels: Vec<f32> = self.levels.iter().copied().collect();
        let (before, last) = levels.split_at(levels.len().min(QUIET_FROM));
        let drop_level = before.iter().sum::<f32>() / QUIET_FROM as f32;
        let quiet = self.section == Section::Drop
            && !catch
            && self.levels.len() == QUIET_FROM + QUIET_BARS
            && last.iter().all(|level| *level < QUIETER * drop_level);
        let read = if self.quiet_since.is_some_and(|since| at - since >= QUIET_SECONDS) {
            Section::None
        } else if !quiet && self.quiet_exit.is_none() && bass >= if self.section == Section::Drop { STAY } else { DROP } {
            Section::Drop
        } else if rise > RISE {
            Section::Build
        } else if bass < BREAKDOWN {
            Section::Breakdown
        } else {
            Section::Chill
        };
        // a drop caught in this bar holds through it (the heard bass lags); anything else has to
        // read the same for a whole bar
        self.caught = catch;
        let fresh = std::mem::take(&mut self.caught_in_bar);
        self.low_bars = if hit < GONE && !fresh { self.low_bars + 1 } else { 0 };
        if quiet && read != Section::None {
            (self.section, self.pending, self.quiet_exit, self.loud_back) = (read, None, Some((drop_level, RECATCH_BARS)), 0);
        } else if fresh || read == self.section {
            self.pending = None;
        } else if self.pending == Some(read) {
            (self.section, self.pending) = (read, None);
        } else {
            self.pending = Some(read);
        }
    }

    pub fn section(&self) -> Section {
        self.section
    }

    /// Whether a drop was caught in the bar being heard (from its catching beat to the bar line
    /// read after it) or on the bar line just read.
    pub fn caught(&self) -> bool {
        self.caught
    }

    pub fn reading(&self) -> Reading {
        self.reading
    }

    /// Take `section` as read, and with `caught` a drop caught in the bar just read: for tests of
    /// what reads the music, which have none.
    pub fn force(&mut self, section: Section, caught: bool) {
        (self.section, self.pending, self.caught) = (section, None, caught);
    }

    /// Forget everything heard, as at a start.
    pub fn clear(&mut self) {
        *self = Sections::default();
    }
}

/// Least-squares slope of `ys` per step.
fn slope(ys: &VecDeque<f32>) -> f32 {
    let n = ys.len() as f32;
    if n < 2.0 {
        return 0.0;
    }
    let mean_x = (n - 1.0) / 2.0;
    let mean_y = ys.iter().sum::<f32>() / n;
    let (mut top, mut bottom) = (0.0, 0.0);
    for (x, y) in ys.iter().enumerate() {
        let dx = x as f32 - mean_x;
        top += dx * (y - mean_y);
        bottom += dx * dx;
    }
    top / bottom
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds `bars` bars of 4 beats at 128 BPM from bar `from`, each beat's bass hit, heard bass
    /// and mid + high from `music(beat)`; returns the section after each bar. `heard` follows the
    /// hits over about two bars, as `Levels::heard` does.
    fn play(sections: &mut Sections, heard: &mut [f32; 3], from: u32, bars: u32, music: impl Fn(u32) -> (f32, f32)) -> Vec<Section> {
        let mut out = Vec::new();
        for beat in from * 4..(from + bars) * 4 {
            let (bass, highs) = music(beat);
            *heard = [heard[0] + 0.4 * (bass - heard[0]), highs, highs];
            sections.beat(beat as f64 * 60.0 / 128.0, if bass > 0.3 { 3.0 } else { 0.1 }, *heard, bass, bass + 2.0 * highs, beat % 4 == 3);
            if beat % 4 == 3 {
                out.push(sections.section());
            }
        }
        out
    }

    #[test]
    fn a_long_drop_stays_a_drop_through_its_fills() {
        let (mut sections, mut heard) = (Sections::default(), [0.0; 3]);
        play(&mut sections, &mut heard, 0, 16, |_| (0.4, 0.5));
        // a minute and more of drop, a fill with less bass every 8th bar: a median over the last
        // minute would have climbed to the drop and let half of it read Chill
        let read = play(&mut sections, &mut heard, 16, 48, |beat| (if beat / 4 % 8 == 7 { 0.6 } else { 0.9 }, 0.8));
        assert!(read[2..].iter().all(|section| *section == Section::Drop), "{read:?}");
    }

    #[test]
    fn the_bass_gone_is_a_breakdown_and_back_a_drop_caught_on_its_second_beat() {
        let (mut sections, mut heard) = (Sections::default(), [0.0; 3]);
        let read = play(&mut sections, &mut heard, 0, 24, |_| (0.9, 0.8));
        assert_eq!(read.last(), Some(&Section::Drop), "{read:?}");
        let read = play(&mut sections, &mut heard, 24, 8, |_| (0.05, 0.6));
        assert_eq!(read.last(), Some(&Section::Breakdown), "{read:?}");
        // one hit of bass (an impact, a bass note in the build) is no drop; two beats of it are,
        // caught on the second wherever the bar is, and Drop from that beat
        let mut caught = Vec::new();
        for beat in 128..140 {
            let bass = if beat == 129 || beat >= 133 { 0.9 } else { 0.05 };
            heard = [heard[0] + 0.4 * (bass - heard[0]), 0.7, 0.7];
            caught.push(sections.beat(beat as f64 * 60.0 / 128.0, 0.1, heard, bass, bass + 1.4, beat % 4 == 3));
            if beat == 134 {
                assert_eq!(sections.section(), Section::Drop);
                assert!(sections.caught(), "until the bar is read");
            }
        }
        assert_eq!(caught.iter().position(|c| *c), Some(134 - 128), "{caught:?}");
        assert_eq!(caught.iter().filter(|c| **c).count(), 1);
        assert!(!sections.caught(), "past the bar line read after it");
        assert_eq!(sections.section(), Section::Drop, "the bar the drop was caught in holds it");
    }

    /// The mix 3 dB down for two bars ends a drop although its bass stays; the mix back as loud
    /// within a few bars (a long fill) catches it again on the second beat.
    #[test]
    fn a_drop_ends_when_the_mix_stays_quieter_and_comes_back_if_it_was_a_fill() {
        let mut sections = Sections::default();
        let feed = |sections: &mut Sections, from: u32, bars: u32, level: f32| {
            let mut caught = None;
            for beat in from * 4..(from + bars) * 4 {
                if sections.beat(beat as f64 * 60.0 / 128.0, 3.0, [0.9, 0.8, 0.8], 0.9, level, beat % 4 == 3) {
                    caught = Some(beat);
                }
            }
            caught
        };
        feed(&mut sections, 0, 24, 2.0);
        assert_eq!(sections.section(), Section::Drop);
        feed(&mut sections, 24, 1, 1.2);
        assert_eq!(sections.section(), Section::Drop, "one quiet bar is not yet the end");
        feed(&mut sections, 25, 1, 1.2);
        assert_ne!(sections.section(), Section::Drop, "two are, with the bass as it was");
        assert_eq!(feed(&mut sections, 26, 1, 2.0), Some(26 * 4 + 1), "as loud again: caught on its second beat");
        assert_eq!(sections.section(), Section::Drop);
        // a real end stays ended: quieter on, nothing to catch
        feed(&mut sections, 27, 8, 2.0);
        feed(&mut sections, 35, 2, 1.2);
        assert_eq!(feed(&mut sections, 37, 8, 1.2), None);
        assert_ne!(sections.section(), Section::Drop);
    }

    #[test]
    fn silence_is_no_input() {
        let (mut sections, mut heard) = (Sections::default(), [0.0; 3]);
        play(&mut sections, &mut heard, 0, 8, |_| (0.9, 0.8));
        let read = play(&mut sections, &mut heard, 8, 6, |_| (0.0, 0.0));
        assert_eq!(read.last(), Some(&Section::None), "{read:?}");
    }

    #[test]
    fn rising_highs_are_a_build_and_middling_bass_chill() {
        let (mut sections, mut heard) = (Sections::default(), [0.0; 3]);
        play(&mut sections, &mut heard, 0, 24, |_| (0.9, 0.5));
        // under STAY of the peak leaves the drop; a level held a dozen bars becomes the new peak's drop
        let read = play(&mut sections, &mut heard, 24, 4, |_| (0.4, 0.5));
        assert_eq!(read.last(), Some(&Section::Chill), "44 % of the drop's bass: {read:?}");
        let read = play(&mut sections, &mut heard, 28, 6, |beat| (0.4, 0.5 + 0.02 * (beat - 112) as f32));
        assert_eq!(read.last(), Some(&Section::Build), "{read:?}");
    }
}
