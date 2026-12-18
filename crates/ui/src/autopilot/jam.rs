//! Autopilot in Jam (sections 4–9): a tile of any vibe, weighed by how the user picks in the
//! music's section, checked against the live look, planned two bars before the phrase ends and
//! landed through `jam.queued` on its line.
use super::*;
use crate::graph::Rng;
use crate::jam::{Variant, base, features, log, plays_media};
use engine::{Look, TransitionKind};

/// Auto picks in a row under one effect chain before only Source and Effects tiles qualify. A guess.
const DRIFT: u32 = 4;
/// A tile whose chance of beating the live look (`taste_of`) is under this fails Taste. A guess.
const TASTE: f32 = 0.35;

/// A tile's chance of beating the live look, one against one, from its steering score: 0.5 where
/// the profile knows nothing of it. The profile's `offered` weight is left out: it is fitted as one
/// of eight tiles against the live look with every Reroll a no (−2.14 on 2026-11-18), so with it a
/// tile needed a score of +1.5 to pass, 5865 of 6669 logged fails were Taste, and Autopilot
/// rerolled 1541 times for 914 picks, 98.7% of them the best-scoring fallback and no draw.
fn taste_of(score: f32) -> f32 {
    1.0 / (1.0 + (-score).exp())
}
/// What Autopilot ranks a candidate by: the profile's steering score (`score`, 0 while it doesn't
/// steer), plus how much more the user likes what the tile shows than what plays (`jam::shape`),
/// where both are measured and `shape` is given (Steer the tiles on). Not in the Taste check:
/// against the live look, usually a liked pick, the house taste moved 41% of 11534 logged tiles
/// down by over 0.5 (2026-11-18), which would fail far more on Taste and reroll as `offered` did.
/// A dead tile (`shape::dead`) comes last.
fn ranked(score: f32, looks: Option<(&Look, &Look)>, shape: Option<&crate::jam::shape::Shape>) -> f32 {
    use crate::jam::shape::deadness;
    score + looks.zip(shape).map_or(0.0, |((live, tile), shape)| shape.score(tile) - deadness(tile) - shape.score(live))
}

/// Prints (`Look::print`) closer than this are the same look. A guess.
const SAME: f32 = 0.12;
/// A light step bigger than this mid-phrase fails, except at a Drop. A guess.
const LIGHT_JUMP: f32 = 0.45;
/// A tile whose mean light (`Look::light`) is under this fails, whatever the live look: Light is
/// against the live look, so picks could walk down into black and every step look small (user,
/// 2026-11-17). 7% of 285 logged picks were darker. A guess.
const DARK: f32 = 0.01;
/// A live look under this is climbed out of: the round is drawn at Light `CLIMB_LIGHT`. Guesses.
const CLIMB_UNDER: f32 = 0.02;
const CLIMB_LIGHT: f32 = 0.5;
/// Flicker over this fails in Chill and Breakdown. A guess.
const FLICKER_MOST: f32 = 0.08;
/// Jitter over this fails always. A guess.
const JITTER_MOST: f32 = 0.7;
/// Further draws of each of the section's tiles Autopilot chooses among (`autopilot_extras`). A guess:
/// each is 0.27 s of measuring, and three make the vibe's two tiles eight looks.
const EXTRAS: u64 = 3;
/// Autopilot Rerolls a phrase at most. A guess.
const REROLLS: u32 = 2;
/// A Build's Heat climbs `BUILD_STEP` a phrase from `BUILD_FROM` to `BUILD_TOP` (section 6). Guesses.
const BUILD_FROM: f32 = 0.4;
const BUILD_STEP: f32 = 0.1;
const BUILD_TOP: f32 = 0.7;

/// Heat, Colour and Light for a section (section 6; user, 2026-11-17: Autopilot picks all three to
/// fit the music): a Drop hot, colourful and bright, a Breakdown cool, nearly black and white and
/// dark; `build` is the Build's climbing Heat. None without input. Guesses. Light is against the
/// live look, so a Light held up brightens every pick a little more: Drop's stays modest for that.
fn mood_of(section: Section, build: f32) -> Option<[f32; 3]> {
    match section {
        Section::None => None,
        Section::Drop => Some([0.8, 0.6, 0.3]),
        Section::Build => Some([build, 0.4, 0.2]),
        Section::Chill => Some([0.25, 0.3, 0.0]),
        Section::Breakdown => Some([0.35, -0.3, -0.5]),
    }
}

/// A look as the show keeps it apart from what only names it, so a tile and the live Jam clip compare.
fn plain(clip: &Clip) -> Clip {
    Clip { name: None, transition: None, ..clip.clone() }
}

impl Autopilot {
    /// The user said no to `look`: Autopilot plans it no more while the app runs.
    pub(crate) fn refuse(&mut self, look: &Clip) {
        let look = plain(look);
        self.refused.retain(|had| *had != look);
        self.refused.push(look);
        let extra = self.refused.len().saturating_sub(REFUSED_MOST);
        self.refused.drain(..extra);
    }

    /// A no to `look` taken back (↓ pressed again).
    pub(crate) fn unrefuse(&mut self, look: &Clip) {
        let look = plain(look);
        self.refused.retain(|had| *had != look);
    }

    /// Whether Autopilot landed `source` within `RECENT` seconds of `now`.
    fn played_lately(&self, source: &str, now: f64) -> bool {
        self.played.iter().any(|(played, at)| played == source && now - at < RECENT)
    }
}

impl App {
    /// A Back left `look`: a no to it when it was Autopilot's own last look.
    pub(crate) fn autopilot_left(&mut self, look: &Clip) {
        if self.autopilot.landed_look.as_ref().is_some_and(|landed| *landed == plain(look)) {
            self.autopilot.refuse(look);
        }
    }
}

/// The Tunnel wrap's Pace step in `clip`, or None without a Tunnel wrap.
fn wrap_pace(clip: &Clip) -> Option<i32> {
    let def = engine::EFFECTS.iter().find(|def| def.name == crate::jam::WRAP)?;
    let pace = def.params.iter().position(|(name, _)| *name == "Pace")?;
    let effect = clip.effects.iter().find(|effect| effect.kind == crate::jam::WRAP)?;
    let value = effect.params.get(pace).map_or(def.params[pace].1, |param| param.value);
    // Pace's steps are floor(p * 4.99) (`jam::tunnel`)
    Some((value * 4.99).floor() as i32)
}

/// What a candidate fails against the live look (section 5). Without both looks measured, only
/// Taste and Bad through Morph are judged.
pub(super) fn checks(
    taste: Option<f32>,
    live: &Clip,
    tile: &Clip,
    looks: Option<(&Look, &Look)>,
    section: Section,
    morph: bool,
) -> Vec<Fail> {
    let mut fails = Vec::new();
    if taste.is_some_and(|taste| taste < TASTE) {
        fails.push(Fail::Taste);
    }
    if let Some((live, tile)) = looks {
        if live.print_distance(tile) < SAME {
            fails.push(Fail::TooClose);
        }
        if (tile.light - live.light).abs() > LIGHT_JUMP && section != Section::Drop {
            fails.push(Fail::LightJump);
        }
        if tile.flicker > FLICKER_MOST && matches!(section, Section::Chill | Section::Breakdown) {
            fails.push(Fail::Flicker);
        }
        if tile.light < DARK {
            fails.push(Fail::Dark);
        }
        if tile.jitter > JITTER_MOST {
            fails.push(Fail::Jitter);
        }
    }
    // a Tunnel wrap coming or going, or its stepped Pace moving, jumps mid-Morph
    if morph && wrap_pace(live) != wrap_pace(tile) {
        fails.push(Fail::Morph);
    }
    fails
}

/// One of `chances` drawn by `roll` (0..1); the chances sum to 1.
fn draw(chances: &[f32], roll: f32) -> usize {
    let mut sum = 0.0;
    for (at, chance) in chances.iter().enumerate() {
        sum += chance;
        if roll < sum {
            return at;
        }
    }
    chances.len().saturating_sub(1)
}

/// Softmax over `scores`, so the runner-up still wins its share.
fn soft(scores: &[f32]) -> Vec<f32> {
    let top = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let weights: Vec<f32> = scores.iter().map(|score| (score - top).exp()).collect();
    let sum: f32 = weights.iter().sum();
    weights.iter().map(|weight| weight / sum.max(f32::MIN_POSITIVE)).collect()
}

impl App {
    /// Jam's part of a frame: watch for hands, catch the drop, plan, roll the phrase.
    pub(super) fn autopilot_jam(&mut self, show: &mut Show, beat: f64) {
        self.autopilot_watch_hands(show);
        // out of Perform's Jam nothing draws the tiles, which is what has them measured
        if self.workspace != crate::Workspace::Perform || !self.jam.on {
            self.jam.hovered = None;
            self.jam_steer(show);
        }
        // a layer playing a video, patch or text clip is not Jam's: said once, and it waits
        let layer = self.jam_layer(show);
        let plays = show.layers.get(layer).and_then(|layer| layer.live()).is_some();
        if plays && base(show, layer).is_none() {
            if !std::mem::replace(&mut self.autopilot.said_cannot, true) {
                self.refuse("Autopilot waits: Jam can't play this layer's clip (a video, patch or text)");
            }
            return;
        }
        self.autopilot.said_cannot = false;
        if self.autopilot.jam.hold {
            return;
        }
        let section = self.autopilot.heard_now();
        let was = std::mem::replace(&mut self.autopilot.jam.heard, section);
        // the drop: the bass back for two beats after 3 bars or more without it, or the mix back
        // after a fill the reader took for the drop's end; caught once, out of any other section
        let catching = self.prefs.autopilot.catch_drops && self.autopilot.sections.caught() && was != Section::Drop;
        self.autopilot_strobe_on_drop(true, was, self.autopilot.jam.settled(bar_line(beat) + bar()));
        // the drop came back before the look for its end landed: a fill, so the drop look plays on
        if catching && self.autopilot.jam.drop_ended {
            self.autopilot_unplan(true, show);
            self.autopilot.jam.forget_phrase();
            self.autopilot.jam.waiting = false;
            self.autopilot_sync_hands();
            return;
        }
        if catching && !self.autopilot.jam.plan.as_ref().is_some_and(|plan| plan.caught) {
            self.autopilot_unplan(true, show);
            self.autopilot.jam.forget_phrase();
            self.autopilot.jam.waiting = false;
            let at = self.autopilot.jam.settled(bar_line(beat) + bar());
            self.autopilot_plan_tile(show, at, true);
            self.autopilot_sync_hands();
            return;
        }
        if self.autopilot.jam.waiting {
            // the music moved on without a drop: count again from here
            if section != Section::Breakdown || !self.prefs.autopilot.catch_drops {
                self.autopilot.jam.waiting = false;
                self.autopilot_restart_on_line(true, beat);
            }
            return;
        }
        // the drop is over: the next look comes soon, not at the phrase's end (user, 2026-11-17), but a
        // bar later than the next bar line, so a fill the reader took for the end can be caught again
        // first (`drop_ended`; 2026-11-22: Drop, Breakdown and Drop looks landed within 4 s)
        if was == Section::Drop && section != Section::Drop {
            self.autopilot_unplan(true, show);
            self.autopilot.jam.forget_phrase();
            (self.autopilot.jam.soon, self.autopilot.jam.drop_ended) = (true, true);
        }
        let every = self.autopilot_phrase(true);
        let end = self.autopilot.jam.phrase_end(every);
        // a plan still to land (a caught drop, Next now) keeps its phrase until it does
        if beat >= end && self.autopilot.jam.plan.is_none() {
            // nothing landed on the line: the next phrase starts there
            self.autopilot.jam.stayed += 1;
            self.autopilot.jam.roll_phrase(beat, every);
        }
        let end = self.autopilot.jam.phrase_end(every);
        // the plan stands only while its tile still shows its look (Heat, Colour, a lock, a Reroll …)
        if let Some(Plan { what: Planned::Tile(planned), caught, .. }) = &self.autopilot.jam.plan
            && !planned.older
        {
            let caught = *caught;
            let shows = self.jam_tiles(show).get(planned.tile).is_some_and(|tile| tile.clip == planned.clip);
            if !shows {
                let at = self.autopilot.jam.plan.as_ref().map_or(end, |plan| plan.at);
                self.autopilot_unplan(true, show);
                self.autopilot_plan_tile(show, at, caught);
            }
        }
        // out of black, or out of a drop, the next look comes on the next bar line
        let climbing = self.autopilot_live_look(show).is_some_and(|look| look.light < CLIMB_UNDER);
        let soon = self.autopilot.jam.soon || climbing;
        let run = &self.autopilot.jam;
        // a pick the user queued by hand goes first
        let planning = run.plan.is_none() && !run.stays && (soon || run.plans_now(beat, every)) && self.jam.queued.is_none();
        if planning {
            let bars = if run.drop_ended { 2.0 } else { 1.0 };
            let at = if soon { run.settled(bar_line(beat) + bars * bar()).min(end) } else { end };
            // an Autopilot Reroll waits for its tiles to be measured, but never past the last bar's start;
            // out of black always, as an unmeasured tile can't fail Dark
            let measured = self.jam_tiles(show).iter().all(|tile| self.autopilot_look(&tile.clip).is_some());
            if measured || (!climbing && (!self.autopilot.jam.rerolled || beat >= at - bar())) {
                self.autopilot.jam.rerolled = false;
                self.autopilot_plan_tile(show, at, false);
            }
        }
        self.autopilot_sync_hands();
    }

    /// More looks of `vibe` than its two tiles, so the taste has something to choose among (the log
    /// of 2026-11-18: 828 of 1541 Autopilot Rerolls had two candidates): `EXTRAS` further draws of
    /// each tile of that vibe, the same kind and vibe, as a vote down's redraw makes them, each
    /// with its tile. None under Vibe focus (all eight are the vibe's), nor for a tile held or
    /// changed by hand. At Heat, Colour and Light `mood`.
    fn autopilot_extras(&self, show: &Show, vibe: Vibe, mood: [f32; 3]) -> Vec<(usize, Variant)> {
        let jam = &self.jam;
        if jam.focus.is_some() {
            return Vec::new();
        }
        let (base, shown) = (self.jam_base(show), self.jam_tiles(show));
        let fixed = |tile: usize| {
            jam.held.iter().any(|(held, _)| *held == tile) || jam.added.iter().any(|(seed, added, _)| (*seed, *added) == (jam.seed, tile))
        };
        // draws 0 and 1 are steering's, those up to `redrawn` were shown and voted down
        (2 + jam.redrawn..2 + jam.redrawn + EXTRAS)
            .flat_map(|draw| jam.variants_at(draw, &base, None, mood).into_iter().enumerate())
            .filter(|(tile, extra)| extra.vibe == vibe && !fixed(*tile) && shown.get(*tile).is_some_and(|shown| shown.clip != extra.clip))
            .collect()
    }

    /// The looks Autopilot may take beyond the tiles shown, to be measured with them (`jam_steer`):
    /// one not measured is no candidate, since nothing could check it. Where the next plan will move
    /// the mood, first the round it will draw then (`autopilot_coming`), and the further draws at
    /// that mood: half the auto picks of 2026-11-23 (156 of 306) followed a section change, and each
    /// was judged on Taste and Morph alone, its tiles drawn as it planned and none measured.
    /// shortcut: a section change in the last bars before the plan, or a caught drop, still plans
    /// among tiles not measured yet; wait for them if the `Auto` lines show those picks matter.
    pub(crate) fn autopilot_to_measure(&self, show: &Show) -> Vec<Clip> {
        let section = self.autopilot.section();
        let Some(vibe) = vibe_of(section).filter(|_| self.autopilot.on[1]) else { return Vec::new() };
        let coming = self.autopilot_coming(show).unwrap_or_default();
        let extras = self.autopilot_extras(show, vibe, self.autopilot_mood_for(section));
        coming.into_iter().chain(extras.into_iter().map(|(_, extra)| extra.clip)).collect()
    }

    /// Heat, Colour and Light as `autopilot_mood` will set them for `section`.
    fn autopilot_mood_for(&self, section: Section) -> [f32; 3] {
        let jam = &self.jam;
        let now = [jam.heat, jam.colour, jam.light];
        let Some(mood) = mood_of(section, self.autopilot.build_heat.unwrap_or(BUILD_FROM)) else { return now };
        let prefs = &self.prefs.autopilot;
        let follows = [prefs.heat_from_music, prefs.colour_from_music, prefs.light_from_music];
        std::array::from_fn(|at| if follows[at] { mood[at] } else { now[at] })
    }

    /// Where the next plan will move Heat, Colour or Light (the section changed since Autopilot's
    /// last look), the round it will draw then: both draws of every tile, as steering may show either.
    /// Tiles are worked out from the seed and the mood alone, so these are the ones it will judge.
    /// The draw each tile shows now (`Jam::steered`) comes first: the looks thread measures one at a
    /// time (about 0.27 s each) and only measured tiles are candidates where any is, so a round
    /// measured in part must be whole tiles, not the first few of one draw.
    fn autopilot_coming(&self, show: &Show) -> Option<Vec<Clip>> {
        let jam = &self.jam;
        let mood = self.autopilot_mood_for(self.autopilot.section());
        (mood != [jam.heat, jam.colour, jam.light]).then(|| {
            let base = self.jam_base(show);
            let [first, second] = [0, 1].map(|draw| jam.variants_at(draw, &base, jam.focus, mood));
            let steered = jam.steered.as_ref().filter(|(seed, _)| *seed == jam.seed).map(|(_, chosen)| &chosen[..]).unwrap_or_default();
            let takes_second = |at: usize| steered.get(at).is_some_and(|(second, _)| *second);
            let (shown, other): (Vec<_>, Vec<_>) = (first.into_iter().zip(second).enumerate())
                .map(|(at, (first, second))| if takes_second(at) { (second.clip, first.clip) } else { (first.clip, second.clip) })
                .unzip();
            shown.into_iter().chain(other).collect()
        })
    }

    /// A measured look of `clip` from the looks thread, if it has one yet.
    fn autopilot_look(&self, clip: &Clip) -> Option<Look> {
        engine::lock(&self.preview).looks.iter().find(|(had, _)| had == clip).map(|(_, look)| *look)
    }

    /// The measured look the selected layer plays (Jam's base look while nothing plays).
    fn autopilot_live_look(&self, show: &Show) -> Option<Look> {
        match show.layers.get(self.jam_layer(show)).and_then(|layer| layer.live()) {
            Some(live) => self.autopilot_look(live),
            None => self.autopilot_look(&self.jam_base(show)),
        }
    }

    /// Heat, Colour and Light from `section`, each only while it follows the music. A value that
    /// moves reshuffles the tiles, so this runs only where a round is drawn for Autopilot: as it
    /// plans, and as its pick lands.
    fn autopilot_mood(&mut self, section: Section) {
        let build = self.autopilot.build_heat.unwrap_or(BUILD_FROM);
        let Some([heat, colour, light]) = mood_of(section, build) else { return };
        let (prefs, jam, ap) = (&self.prefs.autopilot, &mut self.jam, &mut self.autopilot);
        if prefs.heat_from_music {
            (jam.heat, ap.heat_set) = (heat, Some(heat));
        }
        if prefs.colour_from_music {
            (jam.colour, ap.colour_set) = (colour, Some(colour));
        }
        if prefs.light_from_music {
            (jam.light, ap.light_set) = (light, Some(light));
        }
    }

    /// The user's Light back after a climb out of the dark held it up.
    pub(super) fn autopilot_light_back(&mut self) {
        if let Some(light) = self.autopilot.light_was.take() {
            self.jam.light = light;
            self.autopilot.light_set = None;
        }
    }

    /// Whether the user's hand took any of Heat, Colour, Light or Time from the music.
    pub(crate) fn autopilot_taken_over(&self) -> bool {
        let prefs = &self.prefs.autopilot;
        !(prefs.heat_from_music && prefs.colour_from_music && prefs.light_from_music && prefs.time_from_music)
    }

    /// From music: Heat, Colour, Light and Time follow the music again, from the next round.
    pub(crate) fn autopilot_from_music(&mut self) {
        let prefs = &mut self.prefs.autopilot;
        (prefs.heat_from_music, prefs.colour_from_music, prefs.light_from_music, prefs.time_from_music) = (true, true, true, true);
        let section = self.autopilot.section();
        self.autopilot_mood(section);
        self.autopilot_sync_hands();
    }

    /// What Jam's controls are now, as Autopilot left them.
    fn autopilot_sync_hands(&mut self) {
        let jam = &self.jam;
        self.autopilot.hands = Some(Hands {
            seed: jam.seed,
            heat: jam.heat,
            colour: jam.colour,
            light: jam.light,
            locks: jam.locks,
            focus: jam.focus,
            votes: jam.votes.len(),
        });
    }

    /// Hands on Jam since Autopilot last looked: Heat, Colour, Light or Time moved by hand take over from
    /// the music; any change holds Autopilot's Rerolls off for a while.
    fn autopilot_watch_hands(&mut self, show: &Show) {
        let now = self.start.elapsed().as_secs_f64();
        let jam = &self.jam;
        if let Some(hands) = self.autopilot.hands {
            let moved = hands.seed != jam.seed
                || hands.heat != jam.heat
                || hands.colour != jam.colour
                || hands.light != jam.light
                || hands.locks != jam.locks
                || hands.focus != jam.focus
                || hands.votes != jam.votes.len();
            if moved {
                self.autopilot.hand_at = Some(now);
            }
        }
        let ap = &mut self.autopilot;
        let prefs = &mut self.prefs.autopilot;
        if ap.heat_set.is_some_and(|heat| heat != self.jam.heat) {
            prefs.heat_from_music = false;
            ap.heat_set = None;
        }
        if ap.colour_set.is_some_and(|colour| colour != self.jam.colour) {
            prefs.colour_from_music = false;
            ap.colour_set = None;
        }
        if ap.light_set.is_some_and(|light| light != self.jam.light) {
            prefs.light_from_music = false;
            ap.light_set = None;
        }
        if let Some((layer, length)) = ap.time_set
            && let Some(transition) = show.layers.get(layer).map(|layer| layer.transition)
            && (transition.length != length || !transition.beats)
        {
            prefs.time_from_music = false;
            ap.time_set = None;
        }
    }

    /// Plan a tile to land on beat `at` (sections 4 and 5); `caught` plans among the Drop tiles.
    /// Rerolls when every candidate fails, else follows the "stays" fallback.
    pub(super) fn autopilot_plan_tile(&mut self, show: &mut Show, at: f64, caught: bool) {
        let section = if caught { Section::Drop } else { self.autopilot.section() };
        let base_look = self.jam_base(show);
        let live_look = self.autopilot_live_look(show);
        let climbing = live_look.is_some_and(|look| look.light < CLIMB_UNDER);
        // the round is drawn at the music's Heat, Colour and Light, so the tiles on offer fit it
        self.autopilot_mood(section);
        // out of a near-black look the round is drawn brighter, even with Light in the user's hand (theirs comes back as it lands)
        if climbing && self.jam.light < CLIMB_LIGHT {
            if !self.prefs.autopilot.light_from_music && self.autopilot.light_was.is_none() {
                self.autopilot.light_was = Some(self.jam.light);
            }
            self.jam.light = CLIMB_LIGHT;
            self.autopilot.light_set = Some(CLIMB_LIGHT);
        }
        let tiles = self.jam_tiles(show);
        // out of black only measured tiles are judged (an unmeasured one can't fail Dark): the climb's Light just drew new ones
        // a camera or file tile is never measured (`measurable`), so it isn't waited for
        if climbing && !tiles.iter().all(|tile| plays_media(&tile.clip) || self.autopilot_look(&tile.clip).is_some()) {
            return;
        }
        let live = show.layers.get(self.jam_layer(show)).and_then(|layer| layer.live()).map(plain).unwrap_or_else(|| self.jam_base(show));
        let extras = vibe_of(section)
            .map_or_else(Vec::new, |vibe| self.autopilot_extras(show, vibe, [self.jam.heat, self.jam.colour, self.jam.light]));
        let now = self.start.elapsed().as_secs_f64();
        let held: Vec<usize> = self.jam.held.iter().map(|(held, _)| *held).collect();
        let picked = pick(&Picking {
            tiles: &tiles,
            extras: &extras,
            base: &base_look,
            live: &live,
            live_look,
            look: &|clip| self.autopilot_look(clip),
            refused: &self.autopilot.refused,
            held: &held,
            lately: &|source| self.autopilot.played_lately(source, now),
            streak: self.autopilot.jam.streak,
            kinds: &self.autopilot.kinds,
            stayed: self.autopilot.jam.stayed,
            best: self.autopilot.jam.best.as_ref().map(|(best, ..)| *best),
            section,
            caught,
            climbing,
            morph: show.layers.get(self.jam_layer(show)).is_some_and(|layer| layer.transition.kind == TransitionKind::Morph),
            profile: &self.taste.profile,
            heat: self.jam.heat,
            seed: self.jam.seed,
            at,
        });
        if picked.best.is_some() {
            self.autopilot.jam.best = picked.best;
        }
        // the further draws that were candidates: one planned shows on its tile
        let extras: Vec<(usize, Variant)> =
            extras.into_iter().enumerate().filter(|(place, _)| picked.extras.contains(place)).map(|(_, extra)| extra).collect();
        let planned = if picked.drawn.is_some() {
            picked.drawn
        // nothing on offer at all (every tile skipped, held or the live look) rerolls too, within the phrase's limit
        } else if (self.autopilot.jam.rerolls < REROLLS || (climbing && !picked.failed.is_empty())) && !caught && !self.autopilot_hands_on()
        {
            return self.autopilot_reroll(show, section, picked.failed);
        } else {
            self.autopilot.jam.best.take().map(|(_, mut plan, _)| {
                plan.older = plan.seed != self.jam.seed;
                plan
            })
        };
        let Some(mut planned) = planned else {
            let run = &mut self.autopilot.jam;
            run.stays = true;
            run.note = Some("Stays: nothing fit".into());
            self.autopilot_light_back();
            return;
        };
        // a further draw shows on its tile from now, as a redrawn one does, so NEXT is seen on it
        if !planned.older && tiles[planned.tile].clip != planned.clip {
            match extras.into_iter().find(|(at, extra)| *at == planned.tile && extra.clip == planned.clip) {
                Some((at, extra)) => self.jam.added.push((self.jam.seed, at, extra)),
                // the best of an earlier plan of this round, no longer on offer: it lands unseen
                None => planned.older = true,
            }
        }
        self.jam.queued = Some((at, planned.tile, planned.clip.clone(), planned.label.clone(), Some((planned.kind, planned.vibe))));
        self.autopilot.jam.note = None;
        self.autopilot.jam.plan = Some(Plan { at, section, what: Planned::Tile(Box::new(planned)), caught });
    }

    /// The pointer is over the tiles, or the user acted in Jam a moment ago: no Autopilot Reroll then.
    fn autopilot_hands_on(&self) -> bool {
        let now = self.start.elapsed().as_secs_f64();
        self.autopilot.pointer_on_tiles || self.autopilot.hand_at.is_some_and(|at| now - at < HANDS_OFF)
    }

    /// New tiles because none fit, as Reroll makes them (held tiles stay), but neither on Back's
    /// trail nor a choice the profile learns from (section 5).
    fn autopilot_reroll(&mut self, show: &Show, section: Section, failed: Vec<(usize, Vec<String>)>) {
        self.jam_round(show);
        self.jam_log(log::Event::AutoReroll { seed: self.jam.seed, failed });
        self.jam.turn(self.taste.profile.homes(), self.jam_room(show), show);
        let run = &mut self.autopilot.jam;
        (run.rerolls, run.rerolled) = (run.rerolls + 1, true);
        run.note = Some("Rerolled: nothing fit".into());
        let said = vibe_of(section).map_or("the music".to_string(), |vibe| format!("the {}", vibe.name()));
        self.say(Ok(format!("Autopilot rerolled: nothing fit {said}")));
        self.autopilot_sync_hands();
    }

    /// Whether the look landing now is Autopilot's plan: the queued tile it put there.
    pub(crate) fn autopilot_planned(&self, at: f64, tile: usize, clip: &Clip) -> bool {
        matches!(&self.autopilot.jam.plan, Some(Plan { at: when, what: Planned::Tile(planned), .. }) if *when == at && planned.tile == tile && planned.clip == *clip)
    }

    /// Before any pick lands while Autopilot is on: the layer's transition Time from the music,
    /// never while a fade still runs (section 6). Hand picks too, so a drop caught by hand lands on the beat.
    pub(crate) fn autopilot_time(&mut self, show: &mut Show, section: Section) {
        if !self.autopilot.on[1] || !self.prefs.autopilot.time_from_music {
            return;
        }
        let Some(length) = time_for(section) else { return };
        let at = self.jam_layer(show);
        let Some(layer) = show.layers.get_mut(at).filter(|layer| layer.fade.is_none()) else { return };
        if (layer.transition.length, layer.transition.beats) != (length, true) {
            (layer.transition.length, layer.transition.beats) = (length, true);
            self.autopilot.landed = true;
        }
        self.autopilot.time_set = Some((at, length));
    }

    /// The pick that just landed was Autopilot's: Heat, Colour and Light for the next round by the
    /// section, the drift and kind counts, and a new phrase from its line.
    pub(crate) fn autopilot_landed(&mut self, before: Option<&Clip>, after: &Clip, plan: Plan) {
        let Planned::Tile(planned) = &plan.what else { return };
        let from = self.autopilot_line(true, plan.at, false);
        let ap = &mut self.autopilot;
        ap.landed = true;
        let kept = before
            .is_some_and(|before| before.effects.iter().map(|effect| &effect.kind).eq(after.effects.iter().map(|effect| &effect.kind)));
        ap.jam.streak = if kept { ap.jam.streak + 1 } else { 0 };
        let now = self.start.elapsed().as_secs_f64();
        ap.played.retain(|(source, at)| *source != after.generator && now - at < RECENT);
        ap.played.push((after.generator.clone(), now));
        ap.landed_look = Some(plain(after));
        ap.kinds.push(planned.kind);
        let extra = ap.kinds.len().saturating_sub(2);
        ap.kinds.drain(..extra);
        ap.phrase += 1;
        let run = &mut ap.jam;
        run.phrase_from = from;
        run.landed_at = Some(plan.at);
        run.stayed = 0;
        run.forget_phrase();
        run.note = Some(format!("Tile {} landed", planned.tile + 1));
        if plan.section == Section::Breakdown {
            // one Breakdown pick, then the count stops until the bass is back
            run.waiting = self.prefs.autopilot.catch_drops;
        }
        ap.build_heat =
            (plan.section == Section::Build).then(|| ap.build_heat.map_or(BUILD_FROM, |heat| (heat + BUILD_STEP).min(BUILD_TOP)));
        self.autopilot_mood(plan.section);
        self.autopilot_light_back();
        self.autopilot_sync_hands();
    }

    /// The log line of an auto pick, in place of a `Pick`.
    pub(crate) fn autopilot_logged(&self, plan: &Plan, tile: usize, label: &str, changed: Vec<String>, after: Clip) -> log::Event {
        let (chance, why) = match &plan.what {
            Planned::Tile(planned) => (planned.chance, Some(planned.why.clone())),
            Planned::Column(_) => (1.0, None),
        };
        log::Event::Auto {
            seed: self.jam.seed,
            tile,
            label: label.into(),
            features: changed,
            clip: Some(Box::new(after)),
            section: plan.section.name().into(),
            chance,
            music: Some(self.music_now()),
            why,
        }
    }
}

/// What the choice of a Jam tile goes by (`pick`), as Classic's `Choosing` is for a column: all read,
/// nothing of `App`, so a rule is tried on made-up tiles.
pub(super) struct Picking<'a> {
    /// The round's tiles as shown.
    pub tiles: &'a [Variant],
    /// The section's further draws, each with its tile (`autopilot_extras`), measured or not.
    pub extras: &'a [(usize, Variant)],
    /// The look Jam works from, which a tile's features are told against.
    pub base: &'a Clip,
    /// What the layer plays, `plain`, and its measured look.
    pub live: &'a Clip,
    pub live_look: Option<Look>,
    /// A look's measures, where the looks thread has them.
    pub look: &'a dyn Fn(&Clip) -> Option<Look>,
    /// Looks turned down this run (`Autopilot::refused`) and the tiles held by right-click.
    pub refused: &'a [Clip],
    pub held: &'a [usize],
    /// Whether Autopilot landed this source lately (`Autopilot::played_lately`).
    pub lately: &'a dyn Fn(&str) -> bool,
    /// `Autopilot::streak`, `kinds` and `stayed`.
    pub streak: u32,
    pub kinds: &'a [Kind],
    pub stayed: u32,
    /// The score of the phrase's best so far, which a new best must beat.
    pub best: Option<f32>,
    pub section: Section,
    /// A caught drop: Drop tiles only.
    pub caught: bool,
    /// Out of a near-black look.
    pub climbing: bool,
    /// The layer's transition is a Morph.
    pub morph: bool,
    pub profile: &'a crate::jam::profile::Profile,
    pub heat: f32,
    /// The round's seed and the beat the tile is to land on, which the draw is seeded from.
    pub seed: u64,
    pub at: f64,
}

/// What `pick` found.
pub(super) struct Picked {
    /// The tile drawn among those that pass every check; None when none does.
    pub drawn: Option<TilePlan>,
    /// A candidate better than the phrase's best so far, with its failed checks.
    pub best: Option<(f32, TilePlan, Vec<Fail>)>,
    /// Every candidate's tile with the checks it failed, for a Reroll's line. Empty: nothing on offer.
    pub failed: Vec<(usize, Vec<String>)>,
    /// The places in `Picking::extras` of the further draws that were candidates.
    pub extras: Vec<usize>,
}

/// The tile to plan among `p`'s (section 5): who is a candidate, how each ranks and what it fails, the
/// soft draw among those that pass, and the best of the rest for the phrase's fallback.
pub(super) fn pick(p: &Picking) -> Picked {
    let (tiles, live, section, caught, climbing) = (p.tiles, p.live, p.section, p.caught, p.climbing);
    let vibe = vibe_of(section);
    // a tile held by right-click is the user's to fire, never Autopilot's
    let unseen = |at: &usize| {
        let look = plain(&tiles[*at].clip);
        look != *live && !p.refused.contains(&look) && !p.held.contains(at)
    };
    // every vibe's tiles, weighed below by how the user picks in this section; a caught drop takes a Drop tile
    let only = vibe.filter(|_| caught);
    let mut candidates: Vec<usize> = (0..tiles.len()).filter(|at| only.is_none_or(|vibe| tiles[*at].vibe == vibe)).filter(unseen).collect();
    if candidates.is_empty() {
        candidates = (0..tiles.len()).filter(unseen).collect();
    }
    // a tile not measured yet fails no check, so of eight it would often be the one that passes:
    // the measured ones only, where there are any; on a camera or a file, whose tiles are never measured, its
    // own tiles stay too, or Autopilot would always leave it (user, 2026-12-04: it jams those like any look)
    let stays = |clip: &Clip| plays_media(live) && plays_media(clip);
    if candidates.iter().any(|at| (p.look)(&tiles[*at].clip).is_some()) {
        candidates.retain(|at| stays(&tiles[*at].clip) || (p.look)(&tiles[*at].clip).is_some());
    }
    // a source Autopilot played lately comes back only when nothing else is on offer
    let lately = |clip: &Clip| clip.generator != live.generator && (p.lately)(&clip.generator);
    let fresh: Vec<usize> = candidates.iter().copied().filter(|at| !lately(&tiles[*at].clip)).collect();
    let passing_over = !fresh.is_empty() && fresh.len() < candidates.len();
    if !fresh.is_empty() {
        candidates = fresh;
    }
    // the drift guard: after a run under one chain, the look moves on
    if p.streak >= DRIFT {
        let moving: Vec<usize> = candidates.iter().copied().filter(|at| matches!(tiles[*at].kind, Kind::Source | Kind::Effects)).collect();
        if !moving.is_empty() {
            candidates = moving;
        }
    }
    // no kind three times in a row
    if let [.., a, b] = p.kinds[..]
        && a == b
    {
        let other: Vec<usize> = candidates.iter().copied().filter(|at| tiles[*at].kind != a).collect();
        if !other.is_empty() {
            candidates = other;
        }
    }
    // the candidates' further draws, where measured: unmeasured, nothing could check them
    let extras: Vec<usize> = (0..p.extras.len())
        .filter(|place| {
            let (at, extra) = &p.extras[*place];
            let look = plain(&extra.clip);
            candidates.contains(at)
                && look != *live
                && !p.refused.contains(&look)
                && !(passing_over && lately(&extra.clip))
                && (p.look)(&extra.clip).is_some()
        })
        .collect();
    // each candidate with the tile it is, or would show on
    let pool: Vec<(usize, &Variant)> = candidates
        .iter()
        .map(|at| (*at, &tiles[*at]))
        .chain(extras.iter().map(|place| (p.extras[*place].0, &p.extras[*place].1)))
        .collect();
    let profile = p.profile;
    let steers = profile.steers();
    // the shape ranks from the first pick on, so a new user is shown the house taste
    let shape = (!profile.off).then_some(&profile.shape);
    let score = |tile: &Variant| {
        let features = features(p.base, &tile.clip, Some(tile.kind), Some(tile.vibe), p.heat);
        profile.steering(&features, &tile.clip)
    };
    // each vibe's share of the user's hand picks in this section, split among its candidates, so the
    // section's vibe, with its further draws, is not drawn more for having more of them
    let lean = |tile: &Variant| match vibe.filter(|_| !caught) {
        Some(_) => {
            let alike = pool.iter().filter(|(_, other)| other.vibe == tile.vibe).count() as f32;
            (profile.vibe_share(section, tile.vibe) / alike).ln()
        }
        None => 0.0,
    };
    // by place in `pool`, each with what its `Auto` line will say of it
    let judged: Vec<(usize, f32, f32, Vec<Fail>, log::Why)> = (pool.iter().enumerate())
        .map(|(at, (_, tile))| {
            let score = score(tile);
            let taste = taste_of(score);
            let looks = p.live_look.zip((p.look)(&tile.clip));
            let looks = looks.as_ref().map(|(a, b)| (a, b));
            let fails = checks(steers.then_some(taste), live, &tile.clip, looks, section, p.morph);
            let steer = if steers { score } else { 0.0 };
            let why = log::Why {
                pool: pool.len(),
                steer,
                shape: ranked(0.0, looks, shape),
                lean: lean(tile),
                taste,
                fails: fails.iter().map(|fail| fail.name().to_string()).collect(),
                near: looks.map(|(live, tile)| [tile.light - live.light, live.print_distance(tile), tile.flicker, tile.jitter]),
                ..log::Why::default()
            };
            (at, steer + why.shape + why.lean, taste, fails, why)
        })
        .collect();
    let plan_of = |at: usize, chance: f32, how: &str, passing: usize| TilePlan {
        seed: p.seed,
        tile: pool[at].0,
        clip: pool[at].1.clip.clone(),
        label: pool[at].1.label.clone(),
        kind: pool[at].1.kind,
        vibe: pool[at].1.vibe,
        chance,
        taste: judged[at].2,
        older: false,
        why: log::Why { how: how.into(), passing, ..judged[at].4.clone() },
    };
    // the best of this phrase's rounds that fails only on taste or closeness, or, after two phrases with nothing, only safely
    let fallback = if p.stayed >= 2 { "safe" } else { "best" };
    let mut best: Option<(f32, TilePlan, Vec<Fail>)> = None;
    for (at, score, _, fails, _) in &judged {
        let allowed = |fail: &Fail| matches!(fail, Fail::Taste | Fail::TooClose);
        // Flicker only fails in Chill and Breakdown, and frantic motion stays out of those too
        let calm = matches!(section, Section::Chill | Section::Breakdown);
        let safe =
            |fail: &Fail| !matches!(fail, Fail::LightJump | Fail::Dark | Fail::Morph | Fail::Flicker) && !(calm && *fail == Fail::Jitter);
        let ok = if p.stayed >= 2 { fails.iter().all(safe) } else { fails.iter().all(allowed) };
        if ok && best.as_ref().map(|(best, ..)| *best).or(p.best).is_none_or(|best| *score > best) {
            best = Some((*score, plan_of(*at, 1.0, fallback, 0), fails.clone()));
        }
    }
    // out of black anything lit will do: taste, closeness and the jump in light don't count
    let passes = |fails: &[Fail]| fails.iter().all(|fail| climbing && matches!(fail, Fail::Taste | Fail::TooClose | Fail::LightJump));
    let passing: Vec<&(usize, f32, f32, Vec<Fail>, log::Why)> = judged.iter().filter(|(_, _, _, fails, _)| passes(fails)).collect();
    let drawn = (!passing.is_empty()).then(|| {
        let mut rng = Rng(p.seed.wrapping_mul(0xbf58_476d_1ce4_e5b9) ^ (p.at.to_bits() | 1));
        // with Steer off the scores are the vibes' leans alone, so the draw follows the user's habit
        let chances = soft(&passing.iter().map(|(_, score, ..)| *score).collect::<Vec<_>>());
        let picked = draw(&chances, rng.next());
        plan_of(passing[picked].0, chances[picked], "drawn", passing.len())
    });
    let failed = judged.iter().map(|(at, _, _, _, why)| (pool[*at].0, why.fails.clone())).collect();
    Picked { drawn, best, failed, extras }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A round's eight tiles round a Tunnel, and the Tunnel as what plays.
    fn round(seed: u64) -> (Vec<Variant>, Clip) {
        let live = Clip::new("Tunnel");
        (crate::jam::variants(&live, seed, 0.6, 0.3, 0.0, [false; 4], None), plain(&live))
    }

    /// A choice among `tiles` with nothing measured, held, refused or played, in a Chill, by a
    /// profile that knows nothing: every tile but one showing the live look is a candidate and passes.
    fn picking<'a>(tiles: &'a [Variant], live: &'a Clip, profile: &'a crate::jam::profile::Profile) -> Picking<'a> {
        Picking {
            tiles,
            extras: &[],
            base: live,
            live,
            live_look: None,
            look: &|_| None,
            refused: &[],
            held: &[],
            lately: &|_| false,
            streak: 0,
            kinds: &[],
            stayed: 0,
            best: None,
            section: Section::Chill,
            caught: false,
            climbing: false,
            morph: false,
            profile,
            heat: 0.6,
            seed: 7,
            at: 32.0,
        }
    }

    /// What `pick` draws on each of 40 beats, so a rule is seen whatever the draw.
    fn drawn<'a>(p: &Picking<'a>) -> Vec<TilePlan> {
        (0..40).map(|bar| pick(&Picking { at: 4.0 * f64::from(bar), ..*p }).drawn.expect("a tile that passes")).collect()
    }

    #[test]
    fn a_held_or_refused_tile_is_never_picked_and_with_none_left_nothing_is() {
        let ((tiles, live), profile) = (round(3), Default::default());
        let all = picking(&tiles, &live, &profile);
        let tiles_drawn: std::collections::HashSet<usize> = drawn(&all).iter().map(|plan| plan.tile).collect();
        assert!(tiles_drawn.len() > 3, "the soft draw reaches several tiles: {tiles_drawn:?}");
        let held = [0, 1, 2, 3, 4, 5];
        let refused = [plain(&tiles[6].clip)];
        let one = Picking { held: &held, refused: &refused, ..all };
        assert!(drawn(&one).iter().all(|plan| plan.tile == 7 && plan.why.how == "drawn" && plan.why.pool == 1));
        let none = pick(&Picking { held: &[0, 1, 2, 3, 4, 5, 7], ..one });
        assert!(none.drawn.is_none() && none.best.is_none() && none.failed.is_empty(), "nothing on offer: the caller rerolls");
    }

    #[test]
    fn a_caught_drop_takes_a_drop_tile_and_the_guards_move_the_look_on() {
        let ((tiles, live), profile) = (round(3), Default::default());
        let all = picking(&tiles, &live, &profile);
        let caught = Picking { section: Section::Drop, caught: true, ..all };
        assert!(drawn(&caught).iter().all(|plan| plan.vibe == Vibe::Drop));
        let drifted = Picking { streak: DRIFT, ..all };
        assert!(drawn(&drifted).iter().all(|plan| matches!(plan.kind, Kind::Source | Kind::Effects)), "after a run under one chain");
        let twice = [Kind::Source, Kind::Source];
        assert!(drawn(&Picking { kinds: &twice, ..all }).iter().all(|plan| plan.kind != Kind::Source), "no kind three times in a row");
    }

    #[test]
    fn a_source_played_lately_and_an_unmeasured_tile_wait_while_others_are_on_offer() {
        let ((tiles, live), profile) = (round(3), Default::default());
        let all = picking(&tiles, &live, &profile);
        let other = tiles.iter().find(|tile| tile.clip.generator != live.generator).expect("a Source tile").clip.generator.clone();
        let lately = |source: &str| source == other;
        assert!(drawn(&Picking { lately: &lately, ..all }).iter().all(|plan| plan.clip.generator != other));
        // only what Autopilot itself played counts, and never the source that plays
        let live_lately = |source: &str| source == live.generator;
        assert!(drawn(&Picking { lately: &live_lately, ..all }).iter().any(|plan| plan.clip.generator == live.generator));
        let measured = tiles[5].clip.clone();
        let look = |clip: &Clip| (*clip == measured).then(|| Look { light: 0.4, ..Look::default() });
        let judged = pick(&Picking { look: &look, ..all }).failed;
        assert_eq!(judged.iter().map(|(tile, _)| *tile).collect::<Vec<_>>(), [5], "where one is measured, only the measured are judged");
    }

    #[test]
    fn a_new_best_must_beat_the_phrases_best_so_far() {
        let ((tiles, live), profile) = (round(3), Default::default());
        let all = picking(&tiles, &live, &profile);
        let (_, plan, fails) = pick(&all).best.expect("a tile that fails nothing is the best so far");
        assert!(plan.why.how == "best" && fails.is_empty());
        assert_eq!(pick(&Picking { stayed: 2, ..all }).best.unwrap().1.why.how, "safe", "after two phrases with nothing");
        assert!(pick(&Picking { best: Some(f32::MAX), ..all }).best.is_none());
    }

    #[test]
    fn only_a_tile_the_profile_dislikes_fails_taste() {
        assert!(taste_of(0.0) >= TASTE, "a tile it knows nothing of passes");
        assert!(taste_of(-0.5) >= TASTE && taste_of(-1.0) < TASTE);
    }

    /// Two candidates the profile scores alike: the one whose picture the user likes more ranks
    /// higher; without both looks measured the rank is the profile's score alone.
    #[test]
    fn what_a_tile_shows_ranks_it_where_both_looks_are_measured() {
        let mut live = Look::default();
        (live.lit, live.contrast, live.detail, live.motion) = (0.3, 0.15, 0.05, 0.08);
        let mut liked = live;
        (liked.picture.black, liked.picture.hue_spread) = (0.5, 0.5);
        let plain = live;
        let shape = Some(&crate::jam::shape::Shape::default());
        assert!(ranked(0.2, Some((&live, &liked)), shape) > ranked(0.2, Some((&live, &plain)), shape) + 0.5);
        assert_eq!(ranked(0.2, None, shape), 0.2);
        assert_eq!(ranked(0.2, Some((&plain, &plain)), shape), 0.2, "a tile showing what plays gains nothing");
        assert_eq!(ranked(0.2, Some((&live, &liked)), None), 0.2, "Steer the tiles off");
        let still = Look { motion: 0.0, ..liked };
        assert!(ranked(3.0, Some((&live, &still)), shape) < ranked(0.2, Some((&live, &plain)), shape), "a dead tile comes last");
    }

    #[test]
    fn a_soft_draw_gives_the_runner_up_its_share() {
        let chances = soft(&[1.0, 0.0]);
        assert!((chances[0] - 0.731).abs() < 0.01, "{chances:?}");
        assert_eq!((draw(&chances, 0.5), draw(&chances, 0.9)), (0, 1));
    }

    #[test]
    fn a_flickering_tile_fails_in_chill_but_not_at_a_drop() {
        let live = Clip::new("Tunnel");
        let calm = Look { light: 0.3, print: [0.25, 0.25, 0.25, 0.25, 0.2, 0.2], ..Look::default() };
        let strobe = Look { flicker: 0.3, light: 0.35, print: [0.6, 0.1, 0.1, 0.2, 0.6, 0.3], ..Look::default() };
        assert_eq!(checks(None, &live, &live, Some((&calm, &strobe)), Section::Chill, false), vec![Fail::Flicker]);
        assert!(checks(None, &live, &live, Some((&calm, &strobe)), Section::Drop, false).is_empty());
        assert_eq!(checks(None, &live, &live, Some((&calm, &calm)), Section::Drop, false), vec![Fail::TooClose]);
        let black = Look { light: 0.005, ..calm };
        assert_eq!(
            checks(None, &live, &live, Some((&black, &black)), Section::Breakdown, false),
            vec![Fail::TooClose, Fail::Dark],
            "black fails even from black"
        );
        assert_eq!(checks(Some(0.2), &live, &live, None, Section::Drop, false), vec![Fail::Taste], "unmeasured: taste and Morph alone");
        let mut wrapped = live.clone();
        wrapped.effects.push(engine::Effect::new(crate::jam::WRAP).unwrap());
        assert_eq!(checks(None, &live, &wrapped, None, Section::Drop, true), vec![Fail::Morph]);
        assert!(checks(None, &live, &wrapped, None, Section::Drop, false).is_empty(), "only through a Morph");
    }
}
