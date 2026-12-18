//! Autopilot in Classic (section 13): whole columns, fired on the phrase line straight into
//! `App::queued` (never through `fire`, so Launch can't move them), chosen by each column's
//! energy measured from its clips' looks. It changes only `playing`, which is live state.
use super::*;
use crate::clips::Fire;
use crate::graph::Rng;
use engine::Look;

/// A clip's energy: these shares of its motion, flicker, light and detail, each ranked against
/// the deck's measured clips. Guesses.
const WEIGHTS: [f32; 4] = [0.35, 0.25, 0.2, 0.2];
/// The energy of a column none of whose clips is measured yet.
const UNMEASURED: u8 = 2;
/// Looks kept by clip: a few decks' worth.
const KEPT: usize = 256;

/// Each clip's measured look, by clip, as the looks thread gave them; a clip edit is another clip
/// and is measured again.
#[derive(Default)]
pub struct Energies {
    looks: Vec<(Clip, Look)>,
}

impl Energies {
    pub fn look(&self, clip: &Clip) -> Option<&Look> {
        self.looks.iter().find(|(had, _)| had == clip).map(|(_, look)| look)
    }

    fn keep(&mut self, clip: &Clip, look: Look) {
        if self.look(clip).is_none() {
            self.looks.push((clip.clone(), look));
            let extra = self.looks.len().saturating_sub(KEPT);
            self.looks.drain(..extra);
        }
    }
}

/// What Autopilot knows of a column's energy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Energy {
    /// 1..=4, as Autopilot uses it: the hand-set one, else the measured one, else `UNMEASURED`.
    pub step: u8,
    /// As measured, where its clips are.
    pub measured: Option<u8>,
    pub by_hand: bool,
}

/// Whether the looks thread may measure `clip`: a video (a clip's or a patch's Video node) or a camera would
/// start a player of its own there.
fn measurable(clip: &Clip) -> bool {
    clip.video.is_none() && clip.feed.is_none() && !clip.patch.as_ref().is_some_and(engine::Patch::plays_video)
}

/// Each look's score 0..1: its measures ranked against all of `looks` (0 the lowest, 1 the
/// highest), weighed by `WEIGHTS`.
pub fn scores(looks: &[Look]) -> Vec<f32> {
    let measure = |look: &Look| [look.motion, look.flicker, look.light, look.detail];
    let rank = |at: usize, which: usize| {
        let mine = measure(&looks[at])[which];
        let below = looks.iter().filter(|other| measure(other)[which] < mine).count() as f32;
        let same = looks.iter().filter(|other| measure(other)[which] == mine).count() as f32;
        // ties share the middle of their places
        if looks.len() < 2 { 0.5 } else { (below + (same - 1.0) / 2.0) / (looks.len() - 1) as f32 }
    };
    (0..looks.len()).map(|at| (0..4).map(|which| WEIGHTS[which] * rank(at, which)).sum()).collect()
}

/// Each column's energy (None: no clip on any layer, not a column to Autopilot): the mean of its
/// measured clips' scores weighed by their layer's opacity, cut into quarters across the deck's
/// measured columns (by rank with fewer than 4); unmeasured counts as 2; Energy set by hand wins.
pub fn energy_steps(show: &Show, look: impl Fn(&Clip) -> Option<Look>) -> Vec<Option<Energy>> {
    let columns = crate::structure::columns(show);
    let mut measured: Vec<(Clip, Look)> = Vec::new();
    for clip in show.layers.iter().flat_map(|layer| layer.clips.iter().flatten()) {
        if let Some(found) = look(clip)
            && !measured.iter().any(|(had, _)| had == clip)
        {
            measured.push((clip.clone(), found));
        }
    }
    let looks: Vec<Look> = measured.iter().map(|(_, look)| *look).collect();
    let score_of = scores(&looks);
    let score = |clip: &Clip| measured.iter().position(|(had, _)| had == clip).map(|at| score_of[at]);
    let means: Vec<Option<f32>> = (0..columns)
        .map(|column| {
            let (mut sum, mut weight) = (0.0, 0.0);
            for layer in &show.layers {
                let Some(Some(clip)) = layer.clips.get(column) else { continue };
                if let Some(score) = score(clip) {
                    let opacity = layer.opacity.value.max(0.01);
                    (sum, weight) = (sum + score * opacity, weight + opacity);
                }
            }
            (weight > 0.0).then(|| sum / weight)
        })
        .collect();
    let mut ranked: Vec<usize> = (0..columns).filter(|column| means[*column].is_some()).collect();
    ranked.sort_by(|a, b| means[*a].unwrap_or(0.0).total_cmp(&means[*b].unwrap_or(0.0)));
    let n = ranked.len();
    (0..columns)
        .map(|column| {
            let filled = show.layers.iter().any(|layer| layer.clips.get(column).is_some_and(Option::is_some));
            if !filled {
                return None;
            }
            let measured =
                ranked.iter().position(|at| *at == column).map(|rank| if n < 4 { rank as u8 + 1 } else { (rank * 4 / n) as u8 + 1 });
            let by_hand = show.column_auto(column).energy;
            let step = by_hand.or(measured).unwrap_or(UNMEASURED).clamp(1, 4);
            Some(Energy { step, measured, by_hand: by_hand.is_some() })
        })
        .collect()
}

/// The column most layers play; None when nothing plays.
pub fn playing_column(show: &Show) -> Option<usize> {
    let mut counts: Vec<(usize, usize)> = Vec::new();
    for column in show.layers.iter().filter_map(|layer| layer.playing) {
        match counts.iter_mut().find(|(had, _)| *had == column) {
            Some((_, count)) => *count += 1,
            None => counts.push((column, 1)),
        }
    }
    // the first of the most played wins a tie, as max_by keeps the last
    counts.iter().rev().max_by_key(|(_, count)| *count).map(|(column, _)| *column)
}

/// What the choice of a column goes by.
pub struct Choosing<'a> {
    pub energies: &'a [Option<Energy>],
    pub skip: &'a [bool],
    pub playing: Option<usize>,
    /// Each column's last firing: (column, phrase).
    pub fired: &'a [(usize, u64)],
    pub phrase: u64,
    pub order: Order,
    pub section: Section,
    /// Where the walk up and down the energies is, with no input.
    pub walk: u8,
    /// Columns Skip passed over this phrase.
    pub passed: &'a [usize],
    pub seed: u64,
}

/// The next column and the energy wanted (section 13's table); None when no column qualifies.
pub fn choose(c: &Choosing) -> Option<(usize, u8)> {
    let step = |column: usize| c.energies.get(column).copied().flatten().map(|energy| energy.step);
    let candidates: Vec<usize> = (0..c.energies.len())
        .filter(|column| step(*column).is_some())
        .filter(|column| !c.skip.get(*column).copied().unwrap_or(false))
        .filter(|column| Some(*column) != c.playing && !c.passed.contains(column))
        .collect();
    let last = |column: usize| c.fired.iter().filter(|(had, _)| *had == column).map(|(_, phrase)| *phrase).max();
    let rest = (candidates.len() as u64 / 2).max(2);
    let rested: Vec<usize> =
        candidates.iter().copied().filter(|column| last(*column).is_none_or(|phrase| c.phrase.saturating_sub(phrase) >= rest)).collect();
    let pool = if rested.is_empty() { candidates } else { rested };
    if pool.is_empty() {
        return None;
    }
    let live = c.playing.and_then(step).unwrap_or(UNMEASURED);
    let energies = pool.iter().filter_map(|column| step(*column));
    let wanted = match c.section {
        Section::Drop => energies.max().unwrap_or(4),
        Section::Build => (live + 1).min(4),
        Section::Chill => live,
        Section::Breakdown => energies.min().unwrap_or(1),
        Section::None => c.walk.clamp(1, 4),
    };
    match c.order {
        Order::ByEnergy => {
            // nearest the energy wanted, then the one that rested longest (never fired first), then the leftmost
            let key = |column: &usize| {
                (step(*column).unwrap_or(UNMEASURED).abs_diff(wanted), last(*column).map_or(0, |phrase| phrase + 1), *column)
            };
            pool.iter().copied().min_by_key(key).map(|column| (column, wanted))
        }
        Order::LeftToRight => {
            let from = c.playing.or_else(|| c.fired.last().map(|(column, _)| *column));
            let next = from.and_then(|from| pool.iter().copied().find(|column| *column > from)).unwrap_or(pool[0]);
            Some((next, wanted))
        }
        Order::Shuffle => {
            let mut rng = Rng(c.seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
            let at = ((rng.next() * pool.len() as f32) as usize).min(pool.len() - 1);
            Some((pool[at], wanted))
        }
    }
}

/// The walk with no input: up 1 → 4, then down 4 → 1, a step a phrase.
fn walked((at, up): (u8, bool)) -> (u8, bool) {
    match (at, up) {
        (4.., true) => (3, false),
        (..=1, false) => (2, true),
        (at, true) => (at + 1, true),
        (at, false) => (at - 1, false),
    }
}

impl App {
    /// Hand the looks thread the deck's clips not measured yet, and keep what it measured.
    pub(super) fn autopilot_measure(&mut self, show: &Show) {
        {
            let previews = engine::lock(&self.preview);
            for (clip, look) in &previews.looks {
                self.autopilot.energies.keep(clip, *look);
            }
        }
        let wanted: Vec<Clip> = show
            .layers
            .iter()
            .flat_map(|layer| layer.clips.iter().flatten())
            .filter(|clip| measurable(clip) && self.autopilot.energies.look(clip).is_none())
            .cloned()
            .collect();
        // the looks thread takes the first it hasn't measured whenever it is idle
        self.wanted.get_mut().measure = wanted;
    }

    /// Each column's energy, as the column heads show it.
    pub(crate) fn autopilot_energies(&self, show: &Show) -> Vec<Option<Energy>> {
        energy_steps(show, |clip| self.autopilot.energies.look(clip).copied())
    }

    /// Classic's part of a frame: catch the drop, roll the phrase, keep the plan right, plan.
    pub(super) fn autopilot_classic(&mut self, show: &mut Show, beat: f64) {
        if self.autopilot.classic.hold {
            return;
        }
        let section = self.autopilot.heard_now();
        let was = std::mem::replace(&mut self.autopilot.classic.heard, section);
        // as in Jam: a drop caught out of any other section, once
        let catching = self.prefs.autopilot.catch_drops && self.autopilot.sections.caught() && was != Section::Drop;
        self.autopilot_strobe_on_drop(false, was, bar_line(beat) + bar());
        if catching && !self.autopilot.classic.plan.as_ref().is_some_and(|plan| plan.caught) {
            self.autopilot_unplan(false, show);
            self.autopilot.classic.forget_phrase();
            self.autopilot.classic.waiting = false;
            self.autopilot_plan_column(show, bar_line(beat) + bar(), true);
            return;
        }
        if self.autopilot.classic.waiting {
            if section != Section::Breakdown || !self.prefs.autopilot.catch_drops {
                self.autopilot.classic.waiting = false;
                self.autopilot_restart_on_line(false, beat);
            }
            return;
        }
        // as in Jam: the drop is over, the next column fires on the next bar
        if was == Section::Drop && section != Section::Drop {
            self.autopilot_unplan(false, show);
            self.autopilot.classic.forget_phrase();
            self.autopilot.classic.soon = true;
        }
        let every = self.autopilot_phrase(false);
        let end = self.autopilot.classic.phrase_end(every);
        // a plan still to land (a caught drop, Next now) keeps its phrase until it does
        if beat >= end && self.autopilot.classic.plan.is_none() {
            self.autopilot.classic.roll_phrase(beat, every);
        }
        // the plan stands while its column still has a clip, is not set to Skip, and its deck shows
        if let Some(Plan { what: Planned::Column(planned), at, caught, .. }) = &self.autopilot.classic.plan {
            let (column, at, caught) = (planned.column, *at, *caught);
            if !self.classic_reaches(show, column) || show.column_auto(column).skip || planned.deck != show.deck {
                self.autopilot_unplan(false, show);
                self.autopilot_plan_column(show, at, caught);
            }
        }
        let end = self.autopilot.classic.phrase_end(every);
        let ap = &self.autopilot.classic;
        if ap.plan.is_none() && !ap.stays && (ap.soon || ap.plans_now(beat, every)) {
            // with Jam autopilot running too, out of a drop on Jam's bar (two bar lines on, settled), so
            // the column and the look land together (user, 2026-12-18), worked out as Jam's run does
            let jams = &self.autopilot.jam;
            let soon = if self.autopilot.on[1] && !jams.hold && !jams.waiting {
                jams.settled(bar_line(beat) + 2.0 * bar())
            } else {
                bar_line(beat) + bar()
            };
            let at = if ap.soon { soon.min(end) } else { end };
            self.autopilot_plan_column(show, at, false);
        }
    }

    /// The choice as Autopilot would make it now for `section`.
    fn autopilot_choose(&self, show: &Show, section: Section) -> Option<(usize, u8, u8)> {
        let energies = self.autopilot_energies(show);
        // a column holding a 3D clip is never fired (user, 2026-11-19: Autopilot does not launch 3D yet)
        let three_d = |column: usize| {
            show.layers
                .iter()
                .any(|layer| layer.clips.get(column).is_some_and(|clip| clip.as_ref().is_some_and(|clip| clip.object.is_some())))
        };
        // a column that would change no layer (all its clips on layers playing by another Autopilot) is no fire
        let skip: Vec<bool> = (0..energies.len())
            .map(|column| show.column_auto(column).skip || three_d(column) || !self.classic_reaches(show, column))
            .collect();
        let fired: Vec<(usize, u64)> = self.autopilot.fired.iter().map(|(column, phrase, _)| (*column, *phrase)).collect();
        let ap = &self.autopilot;
        let choosing = Choosing {
            energies: &energies,
            skip: &skip,
            playing: playing_column(show),
            fired: &fired,
            phrase: ap.phrase,
            order: self.prefs.autopilot.order,
            section,
            walk: ap.walk.0.max(1),
            passed: &ap.classic.skipped,
            seed: ap.phrase ^ (show.deck as u64) << 32,
        };
        let (column, wanted) = choose(&choosing)?;
        Some((column, wanted, energies[column].map_or(UNMEASURED, |energy| energy.step)))
    }

    /// The column a caught drop would fire: the one with the most energy.
    pub(super) fn autopilot_drop_column(&self) -> Option<usize> {
        let show = &self.edits.published.0;
        self.autopilot_choose(show, Section::Drop).map(|(column, ..)| column)
    }

    /// Plan a column to fire on beat `at`; with `caught`, the one with the most energy.
    pub(super) fn autopilot_plan_column(&mut self, show: &mut Show, at: f64, caught: bool) {
        let section = if caught { Section::Drop } else { self.autopilot.section() };
        let Some((column, wanted, energy)) = self.autopilot_choose(show, section) else {
            let run = &mut self.autopilot.classic;
            run.stays = true;
            run.note = Some("Stays: no column to fire".into());
            return;
        };
        // straight into the queue, on the line: Launch never moves Autopilot's fire
        self.queued.push((at, Fire::Column(column)));
        self.autopilot.classic.note = None;
        let what = Planned::Column(ColumnPlan { column, wanted, energy, deck: show.deck });
        self.autopilot.classic.plan = Some(Plan { at, section, what, caught });
    }

    /// A fire due now: Autopilot's planned column lands as its own (no hand-over), anything else
    /// was fired by hand and already handed over.
    pub(crate) fn autopilot_fired(&mut self, at: f64, fire: Fire) {
        let Some(plan) = self
            .autopilot
            .classic
            .plan
            .clone()
            .filter(|plan| plan.at == at && matches!(&plan.what, Planned::Column(c) if Fire::Column(c.column) == fire))
        else {
            return;
        };
        let Planned::Column(planned) = &plan.what else { return };
        let from = self.autopilot_line(false, plan.at, false);
        // a fire of Autopilot's is no hand launch in Jam's log
        self.jam.night.not_by_hand = true;
        let seconds = self.start.elapsed().as_secs_f64();
        let ap = &mut self.autopilot;
        ap.phrase += 1;
        ap.fired.push((planned.column, ap.phrase, seconds));
        let extra = ap.fired.len().saturating_sub(256);
        ap.fired.drain(..extra);
        if plan.section == Section::None {
            ap.walk = walked((ap.walk.0.max(1), ap.walk.1 || ap.walk.0 == 0));
        }
        let run = &mut ap.classic;
        run.phrase_from = from;
        run.stayed = 0;
        run.forget_phrase();
        run.note = Some(format!("Column {} landed", planned.column + 1));
        if plan.section == Section::Breakdown {
            run.waiting = self.prefs.autopilot.catch_drops;
        }
        self.say(Ok(format!("Autopilot fired column {} on bar 1 of the phrase", planned.column + 1)));
    }

    /// The column menu's Autopilot part: Skip in Autopilot, and Energy as measured or by hand.
    pub(crate) fn autopilot_column_items(&mut self, ui: &mut eframe::egui::Ui, show: &mut Show, column: usize) {
        let auto = show.column_auto(column);
        if crate::menu::choice(ui, "Skip in Autopilot", "", auto.skip) {
            show.column_auto_mut(column).skip = !auto.skip;
        }
        let energy = self.autopilot_energies(show).get(column).copied().flatten();
        let measured = energy.and_then(|energy| energy.measured).map_or("not yet".to_string(), |step| step.to_string());
        let body = "How much energy Autopilot takes this column for: measured from its clips' looks, or set by hand.";
        crate::menu::submenu(ui, "Energy", body, |ui| {
            if crate::menu::choice(ui, &format!("Measured: {measured}"), "", auto.energy.is_none()) {
                show.column_auto_mut(column).energy = None;
            }
            for step in 1..=4u8 {
                if crate::menu::choice(ui, &step.to_string(), "", auto.energy == Some(step)) {
                    show.column_auto_mut(column).energy = Some(step);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn energy(step: u8) -> Option<Energy> {
        Some(Energy { step, measured: Some(step), by_hand: false })
    }

    fn choosing<'a>(energies: &'a [Option<Energy>], section: Section) -> Choosing<'a> {
        Choosing {
            energies,
            skip: &[],
            playing: None,
            fired: &[],
            phrase: 10,
            order: Order::ByEnergy,
            section,
            walk: 1,
            passed: &[],
            seed: 1,
        }
    }

    #[test]
    fn a_fast_flickering_column_ranks_above_a_still_dark_one_the_override_wins_and_unmeasured_is_two() {
        let mut show = engine::Show::demo();
        let still = Look { light: 0.05, ..Look::default() };
        let busy = Look { motion: 0.4, flicker: 0.2, light: 0.6, detail: 0.3, ..Look::default() };
        let clip = |column: usize| show.layers[0].clips[column].clone().unwrap();
        let (dark, bright) = (clip(0), clip(1));
        let steps = energy_steps(&show, |had| (*had == dark).then_some(still).or((*had == bright).then_some(busy)));
        let (a, b) = (steps[0].unwrap(), steps[1].unwrap());
        assert!(b.step > a.step, "{a:?} {b:?}");
        assert_eq!(steps[2].unwrap().step, UNMEASURED, "a column none of whose clips is measured");
        assert_eq!(steps[7], None, "an empty column is not a column");
        show.column_auto_mut(0).energy = Some(4);
        let steps = energy_steps(&show, |had| (*had == dark).then_some(still).or((*had == bright).then_some(busy)));
        assert_eq!((steps[0].unwrap().step, steps[0].unwrap().measured), (4, Some(1)), "by hand wins, the measure still shows");
    }

    #[test]
    fn build_steps_up_drop_takes_the_highest_and_rested_columns_go_first() {
        let energies = [energy(1), energy(2), energy(3), energy(4), energy(2)];
        let mut c = choosing(&energies, Section::Build);
        c.playing = Some(1);
        assert_eq!(choose(&c), Some((2, 3)), "one step above the live column");
        c.section = Section::Drop;
        assert_eq!(choose(&c).map(|(column, _)| column), Some(3));
        c.section = Section::Chill;
        assert_eq!(choose(&c).map(|(column, _)| column), Some(4), "the same energy as the live column");
        // fired one phrase ago: not picked while another fits
        let fired = [(4, 9)];
        c.fired = &fired;
        assert_ne!(choose(&c).map(|(column, _)| column), Some(4));
        c.fired = &[];
        let skip = [false, false, false, false, true];
        c.skip = &skip;
        assert_ne!(choose(&c).map(|(column, _)| column), Some(4), "Skip in Autopilot is never picked");
    }

    #[test]
    fn in_order_wraps_and_with_no_input_the_walk_goes_up_and_back_down() {
        let energies = [energy(1), energy(2), None, energy(3)];
        let mut c = choosing(&energies, Section::Chill);
        c.order = Order::LeftToRight;
        c.playing = Some(3);
        assert_eq!(choose(&c).map(|(column, _)| column), Some(0), "wraps round");
        let mut walk = (1, true);
        let mut seen = vec![walk.0];
        for _ in 0..6 {
            walk = walked(walk);
            seen.push(walk.0);
        }
        assert_eq!(seen, [1, 2, 3, 4, 3, 2, 1]);
        let mut c = choosing(&energies, Section::None);
        c.walk = 3;
        assert_eq!(choose(&c), Some((3, 3)));
    }
}
