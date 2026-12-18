//! One mode's run of Autopilot: its phrase, its plan and what the phrase has seen. Classic and Jam
//! each have one (`Autopilot::classic`, `Autopilot::jam`), so both can play at once (user,
//! 2026-12-18); the music reader and what was turned down are shared, in `Autopilot`.
use super::*;

#[derive(Default)]
pub struct Run {
    /// Nothing lands and the count stands still; the music is still read.
    pub hold: bool,
    /// The bar Hold froze the count at, for the bar.
    pub held_bar: u32,
    /// The beat the phrase started on, always a bar line (or a phrase's end, counted in seconds).
    pub phrase_from: f64,
    pub plan: Option<Plan>,
    /// Rerolls Autopilot made for this phrase's plan (section 5).
    pub rerolls: u32,
    /// Phrases in a row where nothing was good enough and nothing landed.
    pub stayed: u32,
    /// Auto picks in a row that kept the effect chain (the drift guard).
    pub streak: u32,
    /// The Breakdown pick has landed: the count stops until the kick comes back (section 7).
    pub waiting: bool,
    /// What the bar says when nothing is counted down: "Stays: nothing fit", "Tile 2 landed" …
    pub note: Option<String>,
    /// Nothing fit this phrase, after the Rerolls: nothing is planned until it ends.
    pub(super) stays: bool,
    /// Columns Skip passed over this phrase (Classic; Jam's Skip goes into `refused`).
    pub skipped: Vec<usize>,
    /// The best candidate of the rounds seen this phrase, with its score and what it failed.
    pub(super) best: Option<(f32, TilePlan, Vec<Fail>)>,
    /// An Autopilot Reroll is waiting for its new tiles to be measured before planning again.
    pub(crate) rerolled: bool,
    /// Plan now for the next bar line, not two bars before the phrase's end: the drop just ended.
    pub(super) soon: bool,
    /// The drop ended and its next look has not landed yet: a drop caught again meanwhile was a
    /// fill, and the drop look plays on (`autopilot_jam`).
    pub(super) drop_ended: bool,
    /// The beat this run's last look landed on: no look of its own lands within `SETTLE` bars of it.
    pub(super) landed_at: Option<f64>,
    /// The section this run read last frame, to tell a drop ending or caught once: each run's own, as
    /// each replaces it as it reads, and a second run would never see the change.
    pub(super) heard: Section,
    /// The layer played last frame (Jam's; 0 for Classic): another one clears the plan. None until it plays.
    pub(super) mode: Option<usize>,
}

impl Run {
    /// Where the phrase ends, in beats, for a phrase of `beats`.
    pub fn phrase_end(&self, beats: f64) -> f64 {
        self.phrase_from + beats
    }

    /// A phrase over at `beat`, with nothing planned: the next one starts where the last whole phrase of `beats` ends.
    pub(super) fn roll_phrase(&mut self, beat: f64, beats: f64) {
        self.phrase_from += ((beat - self.phrase_from) / beats).floor() * beats;
        self.forget_phrase();
    }

    /// Whether the plan is made now: two bars before the phrase ends (at once in a phrase of two bars or less).
    pub(super) fn plans_now(&self, beat: f64, beats: f64) -> bool {
        beat + 2.0 * bar() >= self.phrase_end(beats)
    }

    /// The bar of the phrase `beat` is in, from 0.
    pub fn bar_of(&self, beat: f64) -> u32 {
        ((beat - self.phrase_from) / bar()).floor().max(0.0) as u32
    }

    /// Bars until the plan lands, counting the one playing: 1 on its last bar.
    pub fn bars_left(&self, beat: f64) -> Option<u32> {
        self.plan.as_ref().map(|plan| ((plan.at - beat) / bar()).ceil().max(1.0) as u32)
    }

    /// A new phrase from the bar `beat` is in, with nothing planned.
    pub(super) fn restart(&mut self, beat: f64) {
        self.phrase_from = bar_line(beat);
        self.forget_phrase();
    }

    /// What a phrase keeps about itself goes, as a new one starts.
    pub(super) fn forget_phrase(&mut self) {
        self.plan = None;
        self.rerolls = 0;
        self.skipped.clear();
        self.best = None;
        self.stays = false;
        self.rerolled = false;
        self.soon = false;
        self.drop_ended = false;
    }

    /// The first bar line from `at` on that is `SETTLE` bars past the last look this run landed.
    pub fn settled(&self, at: f64) -> f64 {
        self.landed_at.map_or(at, |landed| at.max(bar_line(landed) + SETTLE as f64 * bar()))
    }
}
