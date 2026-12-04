//! How much the user likes what a look shows, beside the profile's taste for what a change brings:
//! today's measures and the picture (`engine::Look`, `engine::Picture`), each in `BINS` bins with a
//! weight per bin. Fitted on top of the profile: offline,
//! on 226 picks made after its settings were fixed, it gained +0.095 ± 0.033 log chance a pick over
//! the profile alone. Autopilot ranks its candidates by it (`autopilot::jam`), and Jam's tiles swap to
//! the draw it prefers once both are measured (`App::jam_steer`).
//!
//! Everyone starts from the house taste, `SHAPE`, fitted on the author's picks (user, 2026-11-18:
//! "people are presented with my tuned house taste when they first open the software, but
//! eventually it should steer in their taste direction"). Each person's own picks are fitted on
//! top of it (`Shape::own`), held towards nothing, so the house taste is what they see with no
//! picks and theirs takes over bin by bin as their picks show it. Settings › Jam › House taste
//! (`Event::House`) Off fits their picks alone.

use engine::Look;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

const BINS: usize = 5;
/// Today's measures (`Look::measures`) come first in `SHAPE`, then the picture's (`Picture::values`).
const TODAY: usize = 8;
/// How hard the fit holds each of the user's own weights towards nothing (towards the house taste,
/// while it is on), in picks' worth. Chosen on made-up logs, never the real one: at 10 (the offline
/// judge's first setting) 50 picks of noise left the house's order of two looks in 67% of pairs,
/// at 30 in 84% (100 picks: 77%), at 100 in 95%; a user picking the house's opposite every time
/// turned it round after 7, 19 and 63 picks; and a planted liking was found 92%, 90% and 77% top 3.
pub(crate) const SHRINK: f32 = 30.0;
/// Picks remembered for the fit; the oldest go first.
const PICKS: usize = 2000;
/// Picks between fits, after `FIT_ALWAYS` (as the profile's).
const REFIT: usize = 20;
const FIT_ALWAYS: usize = 200;
const FIT_STEPS: usize = 10;

/// The house taste: each measure by name, where its bins are cut (looks share them evenly), and
/// each bin's weight, centred so an average look scores 0. In `Look::measures` order, then
/// `Picture::values`'. Printed by the ignored `shape_table` (`jam/judge.rs`): paste over it, don't edit,
/// and raise the profile's `FORMAT` with it: remembered picks hold bins by these cuts.
#[rustfmt::skip]
pub(crate) const SHAPE: &[(&str, [f32; BINS - 1], [f32; BINS])] = &[
    ("light", [0.0372, 0.0870, 0.1702, 0.3357], [-0.0111, 0.2228, 0.0468, -0.1551, -0.1034]),
    ("contrast", [0.0624, 0.1140, 0.1737, 0.2647], [0.1441, -0.1274, -0.1344, 0.0790, 0.0388]),
    ("lit", [0.0361, 0.1307, 0.3063, 0.6169], [0.1737, 0.2266, 0.0860, -0.1859, -0.3004]),
    ("chroma", [0.0062, 0.0879, 0.1992, 0.4044], [-0.0050, 0.0786, -0.0669, -0.1293, 0.1225]),
    ("detail", [0.0115, 0.0264, 0.0503, 0.0960], [-0.1706, -0.0062, 0.0105, 0.1454, 0.0208]),
    ("motion", [0.0198, 0.0491, 0.0871, 0.1476], [-0.4761, -0.0451, -0.0499, 0.3272, 0.2440]),
    ("jitter", [0.5025, 0.5568, 0.5963, 0.6298], [-0.0120, -0.0688, 0.0553, 0.0068, 0.0186]),
    ("flicker", [0.0019, 0.0053, 0.0116, 0.0257], [-0.1990, -0.0890, 0.0521, 0.1664, 0.0695]),
    ("black", [0.1023, 0.4224, 0.7116, 0.8917], [-0.3145, 0.1213, 0.0387, 0.1049, 0.0496]),
    ("median", [0.0001, 0.0236, 0.0916, 0.3088], [0.0716, 0.1566, -0.0426, -0.1236, -0.0620]),
    ("bright", [0.1517, 0.3276, 0.5325, 0.8347], [0.0088, 0.0263, -0.0631, -0.1289, 0.1569]),
    ("midtones", [0.0136, 0.0665, 0.1620, 0.3497], [-0.0793, 0.0072, -0.0333, 0.1034, 0.0020]),
    ("colourful", [0.0000, 0.1276, 0.3588, 0.7280], [-0.1999, 0.0219, -0.0006, 0.1860, -0.0074]),
    ("hues", [0.0208, 0.0833, 0.1667, 0.2500], [0.1951, -0.0564, -0.0788, -0.1076, 0.0476]),
    ("hue spread", [0.0000, 0.0052, 0.0378, 0.2869], [-0.4170, -0.1930, 0.0164, 0.1146, 0.4790]),
    ("fine", [0.0763, 0.1105, 0.1466, 0.2014], [0.1502, 0.0800, -0.0014, -0.1019, -0.1270]),
    ("coarse", [0.4172, 0.4829, 0.5495, 0.6358], [-0.1244, 0.0828, 0.1120, 0.0171, -0.0876]),
    ("mirror across", [0.0092, 0.0442, 0.1047, 0.2523], [0.0828, -0.0694, -0.0073, 0.0295, -0.0357]),
    ("mirror up", [0.0168, 0.0554, 0.1231, 0.2790], [-0.1186, -0.0811, 0.0283, 0.0427, 0.1287]),
    ("turn", [0.0234, 0.0593, 0.1589, 0.5175], [-0.2203, -0.0276, 0.1140, 0.0830, 0.0509]),
    ("centre", [0.3914, 0.4809, 0.5111, 0.5993], [0.0261, 0.1073, -0.1793, -0.0179, 0.0639]),
];

/// What a dead look (`dead`) costs a tile when tiles are ranked by what they show: enough that it
/// never wins over one that isn't. A guess.
const DEAD: f32 = 8.0;

/// Whether `look` shows next to nothing worth playing: a colour filling most of the frame with no
/// movement or no detail, no contrast at all, or a picture that stands still. User, 2026-12-04:
/// "full colour views that don't have much movement" are unusable. On their log 37% of the tiles
/// voted down were this, 3.3% of the picks and 12% of all tiles shown (contrast and motion are
/// `Look`'s, measured on a made-up 128 BPM kick, so a look that only moves with the drums moves).
pub(crate) fn dead(look: &Look) -> bool {
    (look.lit > 0.7 && (look.motion < 0.03 || look.detail < 0.02)) || look.contrast < 0.02 || look.motion < 0.005
}

/// What ranking takes off a tile for being `dead`.
pub(crate) fn deadness(look: &Look) -> f32 {
    if dead(look) { DEAD } else { 0.0 }
}

/// The bin of measure `at` (by place in `SHAPE`) that `value` falls in.
fn bin(at: usize, value: f32) -> usize {
    SHAPE[at].1.iter().filter(|cut| value > **cut).count()
}

/// One pick as the fit sees it: each option's score from elsewhere, the weights each lights (one
/// per measure) and the option picked.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Chosen {
    pub base: Vec<f32>,
    pub options: Vec<Vec<usize>>,
    pub picked: usize,
    /// 1 for a pick or a vote up; -1 for a vote down, the option liked least: every score turned round.
    pub sign: f32,
}

impl Chosen {
    /// Each option's score at `weights`, turned round for a vote down.
    fn scores(&self, weights: &[f32]) -> Vec<f32> {
        (self.options.iter().zip(&self.base))
            .map(|(bins, base)| self.sign * (base + bins.iter().map(|bin| weights[*bin]).sum::<f32>()))
            .collect()
    }
}

/// How well `weights` explain `picks`, less the hold towards nothing (what `fit` raises).
pub(crate) fn fitness(picks: &[Chosen], weights: &[f32]) -> f32 {
    let explained: f32 = picks
        .iter()
        .map(|pick| {
            let scores = pick.scores(weights);
            let top = scores.iter().copied().fold(f32::MIN, f32::max);
            scores[pick.picked] - top - scores.iter().map(|score| (score - top).exp()).sum::<f32>().ln()
        })
        .sum();
    explained - 0.5 * SHRINK * weights.iter().map(|weight| weight * weight).sum::<f32>()
}

/// The weights that best explain `picks` (a conditional logit on top of their `base`), from the
/// weights before: a Newton step per weight, `FIT_STEPS` times, halved until it explains them
/// better. Each measure lights one of its bins in every option, so moving all of a measure's
/// weights together changes nothing; stepped at once, unhalved, they ran off along that line
/// (weights of +12 on the judge's first run).
pub(crate) fn fit(picks: &[Chosen], weights: &mut Vec<f32>) {
    for _ in 0..FIT_STEPS {
        let mut slope = vec![0.0; weights.len()];
        let mut curve = vec![0.0; weights.len()];
        let mut in_bin = vec![0.0f32; weights.len()];
        for pick in picks {
            let scores = pick.scores(weights);
            let top = scores.iter().copied().fold(f32::MIN, f32::max);
            let chances: Vec<f32> = scores.iter().map(|score| (score - top).exp()).collect();
            let whole: f32 = chances.iter().sum();
            // a bin's chance is that of all options in it; its curve is that chance's own spread
            for (bins, chance) in pick.options.iter().zip(&chances) {
                bins.iter().for_each(|bin| in_bin[*bin] += chance / whole);
            }
            for bin in pick.options.iter().flatten() {
                let chance = std::mem::take(&mut in_bin[*bin]);
                slope[*bin] -= pick.sign * chance;
                curve[*bin] += chance * (1.0 - chance);
            }
            pick.options[pick.picked].iter().for_each(|bin| slope[*bin] += pick.sign);
        }
        let step: Vec<f32> = (0..weights.len()).map(|at| (slope[at] - SHRINK * weights[at]) / (curve[at] + SHRINK)).collect();
        let before = fitness(picks, weights);
        let mut size = 1.0;
        for _ in 0..12 {
            let tried: Vec<f32> = weights.iter().zip(&step).map(|(weight, step)| weight + size * step).collect();
            if fitness(picks, &tried) > before {
                *weights = tried;
                break;
            }
            size *= 0.5;
        }
    }
}

/// A pick of one of a round's measured tiles: the profile's score for each, each tile's bins (a
/// digit per measure in `SHAPE`'s order, as many as were measured) and the tile picked.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pick {
    scores: Vec<f32>,
    bins: Vec<String>,
    picked: usize,
    /// A vote down of `picked`, not a pick.
    #[serde(default)]
    down: bool,
    /// A vote's key (`Choice::key`), so taking the vote back takes it out; 0 for a pick.
    #[serde(default)]
    key: u64,
}

impl Pick {
    /// The weights each tile lights, by place in `Shape::own`.
    fn options(&self) -> Vec<Vec<usize>> {
        let lit = |bins: &String| bins.bytes().enumerate().map(|(at, digit)| at * BINS + usize::from(digit - b'0')).collect();
        self.bins.iter().map(lit).collect()
    }
}

/// The taste for what a look shows: the house taste and what the user's own picks add to it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shape {
    /// The house taste counts (Settings › Jam › House taste, `Event::House`).
    pub house: bool,
    /// What the user's picks moved each bin by, `BINS` a measure in `SHAPE`'s order.
    pub own: Vec<f32>,
    pub picks: VecDeque<Pick>,
    unfitted: usize,
}

impl Default for Shape {
    fn default() -> Shape {
        Shape { house: true, own: vec![0.0; SHAPE.len() * BINS], picks: VecDeque::new(), unfitted: 0 }
    }
}

impl Shape {
    /// Bin `at` (by place in `own`) as the house has it, while it counts.
    fn house_weight(&self, at: usize) -> f32 {
        if self.house { SHAPE[at / BINS].2[at % BINS] } else { 0.0 }
    }

    fn weight(&self, at: usize) -> f32 {
        self.house_weight(at) + self.own.get(at).copied().unwrap_or(0.0)
    }

    /// What `look` shows, scored: above 0 liked more than an average look, below liked less.
    pub(crate) fn score(&self, look: &Look) -> f32 {
        let values = look.measures().into_iter().chain(look.picture.values()).map(|(_, value)| value);
        values.enumerate().take(SHAPE.len()).map(|(at, value)| self.weight(at * BINS + bin(at, value))).sum()
    }

    /// A tile's bins from its logged measures (`log::Tile::look`, `log::Tile::picture`): None
    /// unmeasured, today's alone where the picture was not logged yet.
    pub(crate) fn bins(look: Option<&[f32]>, picture: Option<&[f32]>) -> Option<String> {
        let look = look.filter(|look| look.len() == TODAY)?;
        let picture = picture.filter(|picture| picture.len() == SHAPE.len() - TODAY).unwrap_or_default();
        Some(look.iter().chain(picture).enumerate().map(|(at, value)| char::from(b'0' + bin(at, *value) as u8)).collect())
    }

    /// Learn from a pick (`way` 1) or a vote (1 up, -1 down, under `key`) of tile `picked` among a
    /// round's tiles, each with the profile's score and its bins (None unmeasured). Only the measured
    /// tiles count, and only the measures they all have: an unmeasured tile tells nothing either
    /// way, and the picked one has to be measured. A vote down is the tile liked least of them.
    pub(crate) fn learn(&mut self, scores: &[f32], bins: &[Option<String>], picked: usize, way: f32, key: u64) {
        if bins.get(picked).is_none_or(Option::is_none) {
            return;
        }
        let measured: Vec<usize> = (0..bins.len().min(scores.len())).filter(|at| bins[*at].is_some()).collect();
        if measured.len() < 2 {
            return;
        }
        let shortest = measured.iter().filter_map(|at| bins[*at].as_ref()).map(String::len).min().unwrap_or(0);
        self.picks.push_back(Pick {
            scores: measured.iter().map(|at| scores[*at]).collect(),
            bins: measured.iter().filter_map(|at| bins[*at].as_ref()).map(|bins| bins[..shortest].to_string()).collect(),
            picked: measured.iter().position(|at| *at == picked).expect("the picked tile is measured"),
            down: way < 0.0,
            key,
        });
        if self.picks.len() > PICKS {
            self.picks.pop_front();
        }
        self.unfitted += 1;
        if self.picks.len() <= FIT_ALWAYS || self.unfitted >= REFIT {
            self.fit();
        }
    }

    /// Take the vote under `key` back, as if never cast.
    pub(crate) fn forget(&mut self, key: u64) {
        let before = self.picks.len();
        self.picks.retain(|pick| pick.key != key);
        if self.picks.len() != before {
            self.fit();
        }
    }

    /// The shape after Settings › Taste profile › Forget: the user's picks gone, House taste as set.
    pub(crate) fn forgotten(&self) -> Shape {
        Shape { house: self.house, ..Shape::default() }
    }

    /// House taste turned on or off: the user's own weights are fitted again on top of what is left.
    pub(crate) fn set_house(&mut self, on: bool) {
        if self.house != on {
            self.house = on;
            self.fit();
        }
    }

    fn fit(&mut self) {
        let picks: Vec<Chosen> = (self.picks.iter())
            .map(|pick| {
                let options = pick.options();
                let base = (pick.scores.iter().zip(&options))
                    .map(|(score, lit)| score + lit.iter().map(|at| self.house_weight(*at)).sum::<f32>())
                    .collect();
                Chosen { base, options, picked: pick.picked, sign: if pick.down { -1.0 } else { 1.0 } }
            })
            .collect();
        self.own.resize(SHAPE.len() * BINS, 0.0);
        fit(&picks, &mut self.own);
        self.unfitted = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table names every measure `score` reads, in the order the engine and the log give them:
    /// a measure renamed, moved or added in the engine needs the table printed again.
    #[test]
    fn the_table_names_every_measure_in_order() {
        let look = Look::default();
        let names: Vec<&str> = look.measures().into_iter().chain(look.picture.values()).map(|(name, _)| name).collect();
        let listed: Vec<&str> = SHAPE.iter().map(|(name, ..)| *name).collect();
        assert_eq!(names, listed);
        assert_eq!(look.measures().len(), TODAY);
    }

    /// The likings the step-2 run found: room left black over none, colours round the wheel over one.
    #[test]
    fn black_room_and_spread_hues_score_higher() {
        let shape = Shape::default();
        let mut liked = Look::default();
        (liked.picture.black, liked.picture.hue_spread) = (0.5, 0.5);
        let mut less = liked;
        (less.picture.black, less.picture.hue_spread) = (0.0, 0.0);
        assert!(shape.score(&liked) > shape.score(&less) + 0.5, "{} against {}", shape.score(&liked), shape.score(&less));
    }

    /// Two looks, the house's liking and its opposite: much black room and colours round the
    /// wheel, or none and one colour; as logged bins, each as many tiles of a round.
    fn house_and_opposite() -> (Look, Look, String, String) {
        let mut house = Look::default();
        (house.picture.black, house.picture.hue_spread) = (0.5, 0.5);
        let mut opposite = house;
        (opposite.picture.black, opposite.picture.hue_spread) = (0.0, 0.0);
        let bins = |look: &Look| {
            let values = |values: &[(&str, f32)]| values.iter().map(|(_, value)| *value).collect::<Vec<f32>>();
            Shape::bins(Some(&values(&look.measures())), Some(&values(&look.picture.values()))).expect("measured")
        };
        let (house_bins, opposite_bins) = (bins(&house), bins(&opposite));
        (house, opposite, house_bins, opposite_bins)
    }

    /// With no picks the house taste is what scores; with it off, nothing does.
    #[test]
    fn a_new_user_starts_from_the_house_taste() {
        let (house, opposite, ..) = house_and_opposite();
        let mut shape = Shape::default();
        assert!(shape.score(&house) > shape.score(&opposite) + 0.5);
        shape.set_house(false);
        assert_eq!((shape.score(&house), shape.score(&opposite)), (0.0, 0.0));
    }

    /// A user who keeps picking the opposite of the house taste turns it round: by 100 picks of
    /// four against four the opposite scores higher, house taste on.
    #[test]
    fn a_users_own_picks_turn_the_house_taste_round() {
        let (house, opposite, house_bins, opposite_bins) = house_and_opposite();
        let mut shape = Shape::default();
        let bins: Vec<Option<String>> = (0..8).map(|at| Some(if at < 4 { house_bins.clone() } else { opposite_bins.clone() })).collect();
        let mut turned = None;
        for pick in 0..100 {
            shape.learn(&[0.0; 8], &bins, 4 + pick % 4, 1.0, 0);
            if turned.is_none() && shape.score(&opposite) > shape.score(&house) {
                turned = Some(pick + 1);
            }
        }
        let turned = turned.expect("the user's taste won");
        println!("turned round after {turned} picks");
        assert!(turned > 5, "the house taste gave way after {turned} picks: it should hold a little");
        assert!(shape.score(&opposite) > shape.score(&house));
    }

    /// Votes down teach the look voted down is liked less; taken back, they teach nothing.
    #[test]
    fn a_vote_down_teaches_the_look_less_and_taking_it_back_unteaches() {
        let (house, opposite, house_bins, opposite_bins) = house_and_opposite();
        let mut shape = Shape::default();
        let gap = |shape: &Shape| shape.score(&house) - shape.score(&opposite);
        let before = gap(&shape);
        let bins: Vec<Option<String>> = (0..8).map(|at| Some(if at < 4 { house_bins.clone() } else { opposite_bins.clone() })).collect();
        for vote in 0..30 {
            shape.learn(&[0.0; 8], &bins, vote % 4, -1.0, vote as u64 + 1);
        }
        assert!(gap(&shape) < before - 0.3, "{} against {before}", gap(&shape));
        (1..=30).for_each(|key| shape.forget(key));
        assert!(shape.picks.is_empty() && (gap(&shape) - before).abs() < 0.01, "{} against {before}", gap(&shape));
    }

    /// A still picture, one with no contrast, and a colour filling the frame that barely moves are
    /// dead; a full frame that moves and has detail is not.
    #[test]
    fn a_still_or_flat_filled_look_is_dead() {
        let mut lively = Look::default();
        (lively.lit, lively.contrast, lively.detail, lively.motion) = (0.3, 0.15, 0.05, 0.08);
        assert!(!dead(&lively));
        assert!(dead(&Look { motion: 0.0, ..lively }));
        assert!(dead(&Look { contrast: 0.01, ..lively }));
        assert!(dead(&Look { lit: 0.9, motion: 0.02, ..lively }), "a fill that barely moves");
        assert!(dead(&Look { lit: 0.9, detail: 0.01, ..lively }), "a fill with no detail");
        assert!(!dead(&Look { lit: 0.9, ..lively }));
    }

    /// An unmeasured tile is left out of the pick, and a pick of an unmeasured tile teaches nothing.
    #[test]
    fn only_measured_tiles_count() {
        let (_, _, house_bins, opposite_bins) = house_and_opposite();
        let mut shape = Shape::default();
        shape.learn(&[0.0; 3], &[Some(house_bins.clone()), None, Some(opposite_bins.clone())], 1, 1.0, 0);
        assert!(shape.picks.is_empty());
        shape.learn(&[0.0; 3], &[Some(house_bins), None, Some(opposite_bins[..TODAY].to_string())], 2, 1.0, 0);
        assert_eq!(shape.picks[0].picked, 1);
        assert!(shape.picks[0].bins.iter().all(|bins| bins.len() == TODAY), "only the measures every tile has");
    }

    /// Picks that say nothing (random tiles, picked at random) leave most of the house taste:
    /// after 100 of them, two random looks are still ordered as the house orders them in over 70%.
    #[test]
    fn picks_that_say_nothing_leave_the_house_taste() {
        let state = std::cell::Cell::new(0x1234_5678_9abc_def0u64);
        let next = || {
            // xorshift: the same made-up log on every run
            let mut seed = state.get();
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            state.set(seed);
            seed
        };
        let random = || -> String { (0..SHAPE.len()).map(|_| char::from(b'0' + (next() % BINS as u64) as u8)).collect() };
        let mut shape = Shape::default();
        for _ in 0..100 {
            let bins: Vec<Option<String>> = (0..8).map(|_| Some(random())).collect();
            shape.learn(&[0.0; 8], &bins, (next() % 8) as usize, 1.0, 0);
        }
        shape.fit();
        let score = |shape: &Shape, bins: &str| -> f32 {
            bins.bytes().enumerate().map(|(at, digit)| shape.weight(at * BINS + usize::from(digit - b'0'))).sum()
        };
        let house = Shape::default();
        let pairs: Vec<(String, String)> = (0..2000).map(|_| (random(), random())).collect();
        let agree = pairs.iter().filter(|(a, b)| (score(&house, a) > score(&house, b)) == (score(&shape, a) > score(&shape, b))).count();
        assert!(agree > 1400, "the house's order kept in {agree} of 2000 pairs");
    }

    /// A pick's (or vote's) log chance with `own` on top of the house taste.
    fn chance(pick: &Pick, own: &[f32]) -> f32 {
        let options = pick.options();
        let base = (pick.scores.iter().zip(&options))
            .map(|(score, lit)| score + lit.iter().map(|at| SHAPE[at / BINS].2[at % BINS] + own[*at]).sum::<f32>())
            .collect();
        let chosen = Chosen { base, options, picked: pick.picked, sign: if pick.down { -1.0 } else { 1.0 } };
        let scores = chosen.scores(&vec![0.0; own.len()]);
        let top = scores.iter().copied().fold(f32::MIN, f32::max);
        scores[pick.picked] - top - scores.iter().map(|score| (score - top).exp()).sum::<f32>().ln()
    }

    /// `SHAPE` baked again: the table plus what the log's picks and votes add to it (`Shape::own`,
    /// learnt as live, House taste on, `SHRINK` 30, from the logged measures), each measure centred;
    /// the cuts stay. The log's picks before 2026-11-18 have no logged measures and are in the table
    /// already, so the residual is baked, never a fresh fit. Judged first: fitted on the log's first
    /// four fifths, the new table against the old on the picks and votes of the last fifth.
    /// `cargo test -p fraktvlizer bake_the_house_taste -- --ignored --nocapture` (`FRAKTVLIZER_LOG`: another folder)
    #[test]
    #[ignore]
    fn bake_the_house_taste() {
        use crate::jam::profile::Learner;
        let dir = std::env::var_os("FRAKTVLIZER_LOG").map(std::path::PathBuf::from).or_else(crate::files::settings_dir).expect("a folder");
        let favourites: Vec<crate::favourites::Favourite> = crate::files::read_setting(Some(&dir), crate::favourites::FILE);
        let lines = crate::jam::log::read(&dir);
        // where two thirds of what the shape learns from is learnt (the log's last fifth held 95 of 1604)
        let whole = Learner::rebuilt(&favourites, &lines).profile.shape.picks.len();
        let mut learner = Learner::rebuilt(&favourites, &[]);
        let split = (lines.iter().position(|line| {
            learner.take(&favourites, line);
            learner.profile.shape.picks.len() * 3 >= whole * 2
        }))
        .map_or(lines.len(), |at| at + 1);
        learner.profile.shape.fit();
        let fitted = learner.profile.shape.own.clone();
        let mut learnt = learner.profile.shape.picks.len();
        let (mut gains, mut down_gains) = (Vec::new(), Vec::new());
        for line in &lines[split..] {
            learner.take(&favourites, line);
            let picks = &learner.profile.shape.picks;
            // a pick or vote learnt from this line (a vote taken back shortens the list: nothing to judge)
            if picks.len() > learnt
                && let Some(pick) = picks.back()
            {
                let gain = chance(pick, &fitted) - chance(pick, &vec![0.0; fitted.len()]);
                if pick.down { down_gains.push(gain) } else { gains.push(gain) }
            }
            learnt = picks.len();
        }
        let mean = |values: &[f32]| {
            let n = values.len().max(1) as f32;
            let mean = values.iter().sum::<f32>() / n;
            let spread = values.iter().map(|value| (value - mean).powi(2)).sum::<f32>() / (n - 1.0).max(1.0);
            format!("{mean:+.4} ± {:.4} over {}", (spread / n).sqrt(), values.len())
        };
        let all: Vec<f32> = gains.iter().chain(&down_gains).copied().collect();
        println!(
            "held out, new table against old, log chance: picks {}, votes down {}, both {}",
            mean(&gains),
            mean(&down_gains),
            mean(&all)
        );

        let mut learner = Learner::rebuilt(&favourites, &lines);
        let shape = &mut learner.profile.shape;
        assert!(shape.house, "the log turned House taste off: the residual would be a fresh fit");
        assert!(shape.picks.len() < PICKS, "the oldest picks were dropped");
        shape.fit();
        let downs = shape.picks.iter().filter(|pick| pick.down).count();
        println!("// fitted on the table of 2026-11-18 plus {} picks and {downs} votes down", shape.picks.len() - downs);
        println!("pub(crate) const SHAPE: &[(&str, [f32; BINS - 1], [f32; BINS])] = &[");
        for (at, (name, cuts, weights)) in SHAPE.iter().enumerate() {
            let weights: Vec<f32> = (0..BINS).map(|bin| weights[bin] + shape.own[at * BINS + bin]).collect();
            let mean = weights.iter().sum::<f32>() / BINS as f32;
            let list = |values: &mut dyn Iterator<Item = f32>| values.map(|value| format!("{value:.4}")).collect::<Vec<_>>().join(", ");
            println!(
                "    (\"{name}\", [{}], [{}]),",
                list(&mut cuts.iter().copied()),
                list(&mut weights.iter().map(|weight| weight - mean))
            );
        }
        println!("];");
    }
}
