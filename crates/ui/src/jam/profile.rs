//! Jam's taste profile: what the user likes, learnt from what they do
//! in Jam. It is a weight per feature of a change (`features`), so a tile's score is the sum of
//! its features' weights. Everything the user does is remembered as a choice (`Choice`): a pick or
//! a Reroll among eight tiles and the live look, a vote, Keep, Favourite or a drop by hand between
//! one look and the live one. The weights are fitted to all remembered choices at once (a
//! conditional logit held towards nothing, `Profile::fit`), not stepped by each: on the log of
//! 2026-11-16 that ranked 55.7% of 751 picks in the top 3 where one step per choice got 47.5%.
//! Every number here is a guess to start from, to be tuned from the log.
//!
//! The profile is `taste.json` in the settings folder. It can always be made again from the
//! favourites and Jam's log (`Learner::rebuilt`), which is what happens when the file is missing
//! or of an older `FORMAT`. It stays on this computer.

use super::log::{Event, Line, Tile};
use super::shape::Shape;
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::Path;

mod learner;
#[cfg(test)]
mod tests;

pub use learner::Learner;
use learner::*;
#[cfg(test)]
pub use learner::{Judge, Replay, replay, replay_with};

pub const FILE: &str = "taste.json";
/// Raised when `features` or the learning changes what the weights mean: an older file is made again from the log.
pub const FORMAT: u32 = 15;

/// Hand picks a section's own vibe and each other vibe count before any are made (`vibe_share`):
/// 40 / 20 / 20 / 20 for a new user, a lean towards the music that a night of picks outweighs. Guesses.
const OWN_VIBE_PRIOR: f32 = 4.0;
const OTHER_VIBE_PRIOR: f32 = 2.0;

/// What a generator's or an effect's hand-sorted vibe counts, in retags: two retags that agree
/// move it, one leaves it (a tile's look is several names, and a retag may be about any of them).
const HAND_TAGS: f32 = 1.0;
/// A weight stays within this either way.
const MOST: f32 = 4.0;
/// A choice counts half after this many events (events, not days: a month off forgets nothing).
const HALF_LIFE: f32 = 2000.0;
/// How hard the fit holds every weight towards nothing, in choices' worth (an L2 penalty): a feature
/// in few choices stays small, one in many goes where they put it. Picks and Rerolls of the log of
/// 2026-11-16 alone, 751 picks judged in order: 1 got 53.4% top 3, 3 55.7%, 10 54.6%.
const SHRINK: f32 = 3.0;
/// Choices remembered for the fit; the oldest go first.
const CHOICES: usize = 4000;
/// New choices before the weights are fitted again, or every one while fewer than `FIT_ALWAYS` are
/// remembered. A fit of 4000 choices takes milliseconds; one per choice would make the profile's
/// rebuild from the whole log (thousands of lines) take minutes.
const REFIT: usize = 20;
const FIT_ALWAYS: usize = 200;
/// Guesses on unseen picks `damping` is fitted to (`Profile::guesses`).
const GUESSES: usize = 400;

/// Steps of one fit, from the weights before (a Newton step per weight, halved where it overshoots).
const FIT_STEPS: usize = 10;

// what each signal is worth (the plan's table)
const FAVOURITE: f32 = 3.0;
/// A favourite's share for what the look carries for good (`traits`), of `FAVOURITE`.
const LASTING: f32 = 0.3;
const VOTE: f32 = 2.0;
/// A source or an effect dragged on by hand. Not in the plan's table (user, 2026-11-16: should it
/// be learnt from?): taken as a vote up for what was added.
const DROPPED: f32 = 2.0;
const KEEP: f32 = 1.5;
const PICK: f32 = 1.0;
/// A picked look still live after `STAYED` milliseconds; each doubling of the time adds as much
/// again, up to `KEEP` (from 15 s: 0.5 at 30 s, 1 at a minute, 1.5 from two). User, 2026-11-19:
/// in a set nobody votes, how long a look plays is what there is; on the log the share of picks
/// favourited rose with it (under 5 s none of 104, 15 to 30 s 2.4%, over 30 s 7%).
const STAYS: f32 = 0.5;
const STAYED: u64 = 30_000;
/// Back within `SOON` milliseconds of a pick, on all it changed. Another pick that soon takes it
/// only off what it undid or changed again (`overwritten`), by how unusual so quick a pick is for
/// the user's pace (`surprise`). User, 2026-11-16: rating fast and playing a show must both learn
/// right; rating builds on each pick (a new source under a kept chain), a skip at a show redoes it.
const LEFT: f32 = -1.0;
const SOON: u64 = 5_000;
/// The pace, the median gap between picks, at which a quick pick counts a full `LEFT`: a show's.
const SHOW_PACE: u64 = 20_000;
/// The share of `LEFT` a quick pick counts at a pace of `SOON` or faster: rating.
const RATING: f32 = 0.25;
/// The share while the pace is not known yet (fewer than `PACE_KNOWN` gaps).
const PACE_UNKNOWN: f32 = 0.5;
const PACE_KNOWN: usize = 3;
/// Gaps between picks the pace goes by.
const PACE_OF: usize = 10;
/// A Reroll: the choice of none of the tiles (`Profile::chose`).
const REROLLED: f32 = 1.0;
/// The feature every offered tile has, against the live look.
const OFFERED: &str = "offered";
/// Choices remembered before the profile steers. A guess.
const STEERS_FROM: usize = 20;
/// What a combination's score (`Combos::score`, about -2..3) counts beside the features' in
/// steering. A guess; replayed on 2026-11-16's log it added a little (top 3 53.9% to 54.4%).
pub const COMBO: f32 = 1.0;
/// When the learning above was last changed, in Unix milliseconds: `replay` judges only picks
/// logged after it, so weights tuned on picks are never graded on the same picks. Set it to now
/// in the same commit as any change to a number above or to how `learn` credits.
#[cfg(test)]
pub const TUNED: u64 = 1_796_407_588_000;

/// What was learnt about one feature.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Learnt {
    /// As fitted: already shrunk towards nothing where little was seen of it.
    pub weight: f32,
    /// How much has been seen of it: the worth of the choices naming it, faded with `HALF_LIFE`.
    pub evidence: f32,
}

/// One thing the user did, as the fit sees it: of `options` and the live look (which scores 0),
/// `picked` was chosen, None for the live look (a Reroll, a vote down, a pick left at once).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    /// Each option's features, by place in `Profile::names`.
    options: Vec<Vec<u32>>,
    picked: Option<u32>,
    worth: f32,
    /// `Profile::total` when it was made, which its fading goes by.
    at: f32,
    /// Ties a vote's or a favourite's choices together, so taking it back takes them out; 0 for none.
    key: u64,
}

/// `feature` as learnt for vibe `vibe` alone ("Drop|source:Plasma"). Only Wrong vibe (Shift+↓) teaches
/// these, so a look wrong for a Drop loses nothing in a Breakdown, as it would by a plain vote
/// down. User, 2026-11-18: the first part of the profile that is per vibe.
fn in_vibe(vibe: &str, feature: &str) -> String {
    format!("{vibe}|{feature}")
}

/// A key for `Choice::key` (FNV-1a, so it is the same on every build and in every file).
pub(crate) fn key_of(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)).max(1)
}

/// The key of a favourite's choices: its look, or where a line has none, what it was given for.
fn favourite_key(clip: Option<&Clip>, features: &[String]) -> u64 {
    key_of(&clip.map_or_else(|| features.join(","), |clip| serde_json::to_string(clip).unwrap_or_default()))
}

/// Of `MOST_SURE` and less, in twentieths down to a tenth, the factor on `guesses`' scores under
/// which the picks were likeliest. 1 while there is nothing to go by.
fn sureness(guesses: &VecDeque<(Vec<f32>, u32)>) -> f32 {
    let likely = |factor: f32| -> f32 {
        (guesses.iter())
            .map(|(scores, picked)| {
                let top = scores.iter().copied().fold(f32::MIN, f32::max) * factor;
                let whole: f32 = scores.iter().map(|score| (score * factor - top).exp()).sum();
                scores.get(*picked as usize).map_or(0.0, |score| score * factor - top - whole.ln())
            })
            .sum()
    };
    let factors = (2..=(MOST_SURE * 20.0) as u32).map(|twentieths| twentieths as f32 / 20.0);
    factors
        .max_by(|a, b| likely(*a).total_cmp(&likely(*b)).then((b - 1.0).abs().total_cmp(&(a - 1.0).abs())))
        .filter(|_| !guesses.is_empty())
        .unwrap_or(1.0)
}

/// The most `sureness` may sharpen the scores: a guess.
const MOST_SURE: f32 = 1.5;

/// What the fit makes of the choices at `weights`: the loss (how unlikely they are, plus `SHRINK`),
/// its slope and its curvature by weight.
fn fit_at(choices: &VecDeque<Choice>, fades: &[f32], weights: &[f32]) -> (f32, Vec<f32>, Vec<f32>) {
    let mut loss = 0.5 * SHRINK * weights.iter().map(|weight| weight * weight).sum::<f32>();
    let mut slope: Vec<f32> = weights.iter().map(|weight| SHRINK * weight).collect();
    let mut curve = vec![SHRINK; weights.len()];
    // each feature's share of one choice, the options' chances summed (`offered` is in all eight)
    let mut share = vec![0.0f32; weights.len()];
    for (choice, fade) in choices.iter().zip(fades) {
        let scores: Vec<f32> = (choice.options.iter()).map(|option| option.iter().map(|at| weights[*at as usize]).sum()).collect();
        let top = scores.iter().copied().fold(0.0, f32::max);
        let whole = (-top).exp() + scores.iter().map(|score| (score - top).exp()).sum::<f32>();
        let chosen = choice.picked.map_or(0.0, |picked| scores[picked as usize]);
        loss += fade * (top + whole.ln() - chosen);
        for (at, option) in choice.options.iter().enumerate() {
            let chance = (scores[at] - top).exp() / whole;
            let was = f32::from(u8::from(choice.picked == Some(at as u32)));
            for feature in option {
                slope[*feature as usize] += fade * (chance - was);
                share[*feature as usize] += chance;
            }
        }
        for feature in choice.options.iter().flatten() {
            let share = std::mem::take(&mut share[*feature as usize]);
            curve[*feature as usize] += fade * share * (1.0 - share).max(0.0);
        }
    }
    (loss, slope, curve)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub format: u32,
    /// Events learnt from, which is what its maturity goes by.
    pub total: f32,
    /// Jam's tiles are not steered by it (the profile panel's Off); it goes on learning.
    #[serde(default)]
    pub off: bool,
    /// It learns nothing (Settings › Learn from Jam Off, `Event::Learning`); it still steers.
    #[serde(default)]
    pub paused: bool,
    /// The weights as last fitted to `choices`.
    pub features: BTreeMap<String, Learnt>,
    /// What the weights are fitted to, oldest first.
    #[serde(default)]
    pub choices: VecDeque<Choice>,
    /// Every feature a choice ever named; choices name them by place here, which keeps the file small.
    #[serde(default)]
    pub names: Vec<String>,
    /// Choices made or taken back since the last fit.
    #[serde(default)]
    pub unfitted: usize,
    /// How often the user retagged a tile with each generator or effect in its look as each vibe
    /// (by `Vibe::ALL`), which is where `homes` puts them. Not taste: it never fades.
    #[serde(default)]
    pub retags: BTreeMap<String, [f32; 4]>,
    /// Hand picks of each vibe's tile (by `Vibe::ALL`) while the music read each section (by its
    /// name), which Autopilot weighs its candidates by (`vibe_share`). At the first show night
    /// (2026-11-22) the music read Drop and the user picked a Drop tile 35% of the time, Build 28,
    /// Chill 21, Breakdown 16, while Autopilot played the section's vibe alone. Not taste: it
    /// survives Forget, as the retags do.
    /// shortcut: never fades, so old nights count as much as new ones; fade it if the habit moves.
    #[serde(default)]
    pub section_vibes: BTreeMap<String, [f32; 4]>,
    /// Looks picked, voted on or favourited, remembered whole (`Combos`): what the features can't
    /// hold, a combination liked or disliked as one.
    #[serde(default)]
    pub combos: Combos,
    /// The taste for what a look shows (`jam::shape`), learnt from picks of measured tiles.
    #[serde(default)]
    pub shape: super::shape::Shape,
    /// How the profile scored each round's tiles before it learnt the pick from it (unscaled), the
    /// newest `GUESSES`, and the picked tile: guesses on picks it had not seen, which is what
    /// `damping` is fitted to.
    #[serde(default)]
    pub guesses: VecDeque<(Vec<f32>, u32)>,
    /// Guesses made in all, which the refits of `damping` go by.
    #[serde(default)]
    pub guessed: usize,
    /// How much every score is damped before it steers (`sureness`): fitted, like a temperature, so
    /// the chances steering draws by match how often picks land. User, 2026-11-19: on picks it had
    /// not seen the profile ranked better than chance (top 3 51%) but its chances were worse than
    /// even ones (log chance -2.115 against -2.079): too sure. 0 for none.
    #[serde(default)]
    pub damping: f32,
    /// Each source, effect brought in and value set moving (`REFUSABLE`), counted down (votes down,
    /// ↓) and liked (picks, votes up, ↑, favourites) on the tiles and looks that brought it: what
    /// `refused` goes by. Never fades; Forget and Unlearn clear it.
    #[serde(default)]
    pub tallies: BTreeMap<String, [f32; 2]>,
}

/// The features a tally counts: what a dislike is of. Kind, vibe, colours and pairs say too little
/// about a look to rule anything out by.
const REFUSABLE: [&str; 3] = ["source:", "fx+:", "mod.target:"];
/// Votes down before a feature is refused, and how many times its likes (plus one) they must be.
/// On the user's log (2026-12-04: 797 votes down, 2444 picks) any rule from 5 to 8 and 3 to 4 times
/// refused the same five, all voted down 13 to 30 times: Mosh melt, Synapse, Gyroid dive's Size,
/// Helix dive's Twist and Strands set moving. Guesses.
const REFUSE_AT: f32 = 6.0;
const REFUSE_OVER: f32 = 4.0;

impl Profile {
    pub fn new() -> Profile {
        Profile { format: FORMAT, ..Profile::default() }
    }

    /// A change's score: the sum of its features' weights, and for a change with a vibe, their
    /// weights in that vibe alone (`in_vibe`). 0 for a new profile.
    pub fn score(&self, features: &[String]) -> f32 {
        let weight = |feature: &str| self.features.get(feature).map_or(0.0, |learnt| learnt.weight);
        let vibe = features.iter().find_map(|feature| feature.strip_prefix("vibe:"));
        features.iter().map(|feature| weight(feature) + vibe.map_or(0.0, |vibe| weight(&in_vibe(vibe, feature)))).sum()
    }

    /// `feature`'s place in `names`, added if new.
    fn name(&mut self, feature: &str) -> u32 {
        let at = self.names.iter().position(|name| name == feature).unwrap_or_else(|| {
            self.names.push(feature.to_string());
            self.names.len() - 1
        });
        at as u32
    }

    /// Remember a choice of `picked` among `options` and the live look (None: the live look), worth
    /// `worth`, under `key` (0: none). Heat is left out: it is how Jam was set, the same for all
    /// eight tiles, and nothing a tile can be liked for.
    fn choose(&mut self, options: &[Vec<String>], picked: Option<usize>, worth: f32, key: u64) {
        let options: Vec<Vec<u32>> = (options.iter())
            .map(|option| option.iter().filter(|feature| !feature.starts_with("heat:")).map(|feature| self.name(feature)).collect())
            .collect();
        if worth <= 0.0 || options.iter().all(Vec::is_empty) {
            return;
        }
        self.choices.push_back(Choice { options, picked: picked.map(|picked| picked as u32), worth, at: self.total, key });
        if self.choices.len() > CHOICES {
            self.choices.pop_front();
        }
        self.unfitted += 1;
    }

    /// `features` chosen over the live look (`worth` above 0), or the live look over them (below).
    fn judged(&mut self, features: &[String], worth: f32, key: u64) {
        self.choose(&[features.to_vec()], (worth > 0.0).then_some(0), worth.abs(), key);
    }

    /// Take the choices under `key` back, as if never made.
    fn forget(&mut self, key: u64) {
        let before = self.choices.len();
        self.choices.retain(|choice| choice.key != key);
        self.unfitted += before - self.choices.len();
    }

    /// Take `feature` out of every choice remembered and fit again at once, so Settings › Jam
    /// shows the lesson gone. Choices made later may teach it again.
    fn unlearn(&mut self, feature: &str) {
        self.tallies.remove(feature);
        let Some(at) = self.names.iter().position(|name| name == feature) else { return };
        let at = at as u32;
        self.choices.iter_mut().flat_map(|choice| choice.options.iter_mut()).for_each(|option| option.retain(|named| *named != at));
        self.fit();
    }

    /// One more event: it counts towards the age of every choice.
    fn event(&mut self) {
        self.total += 1.0;
    }

    /// Fit the weights again where enough has changed since the last fit (`REFIT`).
    fn refit(&mut self) {
        if self.unfitted > 0 && (self.unfitted >= REFIT || self.choices.len() < FIT_ALWAYS) {
            self.fit();
        }
    }

    /// Fit the weights to the choices remembered, older ones fading over `HALF_LIFE` events, from the
    /// weights before: a Newton step per weight, halved where the choices come out less likely.
    fn fit(&mut self) {
        let fades: Vec<f32> =
            (self.choices.iter()).map(|choice| choice.worth * 0.5f32.powf((self.total - choice.at) / HALF_LIFE)).collect();
        let mut weights: Vec<f32> = self.names.iter().map(|name| self.features.get(name).map_or(0.0, |learnt| learnt.weight)).collect();
        let mut at = fit_at(&self.choices, &fades, &weights);
        let mut step = 1.0;
        for _ in 0..FIT_STEPS {
            let (_, slope, curve) = &at;
            let tried: Vec<f32> = (weights.iter().zip(slope).zip(curve))
                .map(|((weight, slope), curve)| (weight - step * slope / curve).clamp(-MOST, MOST))
                .collect();
            let next = fit_at(&self.choices, &fades, &tried);
            if next.0 <= at.0 {
                (weights, at, step) = (tried, next, f32::min(step * 2.0, 1.0));
            } else {
                step /= 2.0;
            }
        }
        let mut evidence = vec![0.0; weights.len()];
        for (choice, fade) in self.choices.iter().zip(&fades) {
            let mut named: Vec<u32> = choice.options.iter().flatten().copied().collect();
            named.sort_unstable();
            named.dedup();
            named.into_iter().for_each(|at| evidence[at as usize] += fade);
        }
        self.features = (self.names.iter().zip(weights).zip(evidence))
            .filter(|((_, weight), evidence)| *weight != 0.0 || *evidence > 0.0)
            .map(|((name, weight), evidence)| (name.clone(), Learnt { weight, evidence }))
            .collect();
        self.unfitted = 0;
    }

    /// A choice among `tiles` and the live look: tile `picked`, or none of them for a Reroll. Each
    /// tile is what sets it apart from the others and `OFFERED`, which learns how often tiles beat
    /// the live look at all: without it, the two or three Rerolls per pick drove what sets tiles
    /// apart (kind and vibe, two tiles of eight) far below nothing.
    fn chose(&mut self, tiles: &[Vec<String>], picked: Option<usize>, worth: f32) {
        let options: Vec<Vec<String>> =
            tiles.iter().map(|tile| apart(tile, tiles).into_iter().chain([OFFERED.to_string()]).collect()).collect();
        self.choose(&options, picked, worth, 0);
    }

    /// Whether Jam's tiles are chosen by it: not Off, and it has some choices to go by (`STEERS_FROM`).
    pub fn steers(&self) -> bool {
        !self.off && self.choices.len() >= STEERS_FROM
    }

    /// What steering makes of a tile showing `look`, which changed the live look by `features`: the
    /// features' weights and how its combination scores (`Combos`). Known without measuring. The
    /// tiles' measured looks are left out: replayed on 2026-11-16's log (888 picks) they added
    /// nothing a pick could be told by beyond the fitted features (top 3 54.4% without, 54.9% with,
    /// and the picks' likelihood worse), and steering by them made every round wait for its tiles
    /// to be measured. They are still measured and logged (`log::Tile::look`).
    pub fn steering(&self, features: &[String], look: &Clip) -> f32 {
        self.sureness() * (self.score(features) + COMBO * self.combos.score(look))
    }

    /// What every score is multiplied by before it steers (`damping` taken off 1).
    pub fn sureness(&self) -> f32 {
        1.0 - self.damping
    }

    /// Remember how the profile scored a round's tiles before learning that `picked` was picked,
    /// and fit `sureness` to the newest such guesses again every `REFIT` of them.
    fn guessed(&mut self, scores: Vec<f32>, picked: usize) {
        self.guesses.push_back((scores, picked as u32));
        if self.guesses.len() > GUESSES {
            self.guesses.pop_front();
        }
        self.guessed += 1;
        if self.guessed.is_multiple_of(REFIT) {
            self.damping = 1.0 - sureness(&self.guesses);
        }
    }

    /// Count `names` retagged as `vibe` (`by` -1 takes a retag back).
    fn tag(&mut self, names: &[String], vibe: Vibe, by: f32) {
        for name in names {
            let tags = &mut self.retags.entry(name.clone()).or_default()[vibe as usize];
            *tags = (*tags + by).max(0.0);
        }
    }

    /// Count a hand pick of a `vibe` tile while the music read `section` (`by` 1), or a pick called
    /// the wrong vibe for it (-1), never below none ("No input" counts nothing). Returns what the
    /// count moved by, so a call taken back gives back no more than it took.
    pub(super) fn picked_in(&mut self, section: &str, vibe: Vibe, by: f32) -> f32 {
        if section == control::Section::None.name() {
            return 0.0;
        }
        let count = &mut self.section_vibes.entry(section.to_string()).or_default()[vibe as usize];
        let was = *count;
        *count = (*count + by).max(0.0);
        *count - was
    }

    /// The share of hand picks that took a `vibe` tile while the music read `section`, the priors
    /// counted in (`OWN_VIBE_PRIOR`, `OTHER_VIBE_PRIOR`): the four add up to 1.
    pub fn vibe_share(&self, section: control::Section, vibe: Vibe) -> f32 {
        let counts = self.section_vibes.get(section.name()).copied().unwrap_or_default();
        let count = |of: Vibe| counts[of as usize] + if of.name() == section.name() { OWN_VIBE_PRIOR } else { OTHER_VIBE_PRIOR };
        count(vibe) / Vibe::ALL.into_iter().map(count).sum::<f32>()
    }

    /// Where the retags put each generator and effect: the vibe it was tagged most, counting
    /// `HAND_TAGS` for its hand-sorted one, which keeps it on a tie.
    /// Count `features`' refusable ones as down (`way` -1) or liked (1), `by` times (-1 takes a count
    /// back); `way` 0 counts nothing.
    fn tally(&mut self, features: &[String], way: i8, by: f32) {
        if way == 0 {
            return;
        }
        let refusable = features.iter().filter(|feature| REFUSABLE.iter().any(|kind| feature.starts_with(kind)));
        for feature in refusable {
            let count = &mut self.tallies.entry(feature.clone()).or_default()[usize::from(way > 0)];
            *count = (*count + by).max(0.0);
        }
    }

    /// What the user has turned down so often, and liked so rarely, that no tile brings it again
    /// (user, 2026-12-04: a dislike that only leans the toss between two draws never rules a look
    /// out). Settings › Jam lists each with its Unlearn.
    pub fn refused(&self) -> std::collections::BTreeSet<String> {
        (self.tallies.iter())
            .filter(|(_, [down, liked])| *down >= REFUSE_AT && *down >= REFUSE_OVER * (liked + 1.0))
            .map(|(feature, _)| feature.clone())
            .collect()
    }

    pub fn homes(&self) -> Homes {
        let mut homes = Homes(Default::default(), self.refused());
        for (name, tags) in &self.retags {
            let hand = Vibe::hand(name);
            let count = |vibe: Vibe| tags[vibe as usize] + if hand == Some(vibe) { HAND_TAGS } else { 0.0 };
            let best = Vibe::ALL.into_iter().max_by(|a, b| count(*a).total_cmp(&count(*b)));
            if let Some(best) = best
                && count(best) > hand.map_or(0.0, count)
            {
                homes.0.insert(name.clone(), best);
            }
        }
        homes
    }

    /// The favourites from before there was a log, a lineage counted about as much as one favourite:
    /// each of its looks worth its share of the lineage.
    fn seed(&mut self, favourites: &[crate::favourites::Favourite]) {
        for lineage in crate::favourites::lineages(favourites) {
            let looks: Vec<usize> = lineage.rows.iter().flatten().copied().collect();
            for look in &looks {
                let favourite = &favourites[*look];
                let (key, share) = (favourite_key(Some(&favourite.clip), &[]), 1.0 / looks.len() as f32);
                self.judged(&favourite.change().unwrap_or_default(), FAVOURITE * share, key);
                self.judged(&traits(&favourite.clip), FAVOURITE * LASTING * share, key);
            }
            self.event();
        }
        self.refit();
    }
}

/// A profile from a file with nothing in it that is no number.
fn mended(mut profile: Profile) -> Profile {
    profile.features.retain(|_, learnt| learnt.weight.is_finite() && learnt.evidence.is_finite());
    profile.retags.retain(|_, tags| tags.iter().all(|tags| tags.is_finite()));
    profile.section_vibes.retain(|_, counts| counts.iter().all(|count| count.is_finite() && *count >= 0.0));
    let names = profile.names.len();
    profile.choices.retain(|choice| {
        choice.worth.is_finite()
            && choice.at.is_finite()
            && choice.options.iter().flatten().all(|at| (*at as usize) < names)
            && choice.picked.is_none_or(|picked| (picked as usize) < choice.options.len())
    });
    if !profile.damping.is_finite() || !(-MOST_SURE..1.0).contains(&profile.damping) {
        profile.damping = 0.0;
    }
    profile.guesses.retain(|(scores, picked)| scores.iter().all(|score| score.is_finite()) && (*picked as usize) < scores.len());
    if !profile.total.is_finite() || profile.total < 0.0 {
        profile.total = 0.0;
    }
    profile
}
