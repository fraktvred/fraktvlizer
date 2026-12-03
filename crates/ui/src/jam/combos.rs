//! Looks remembered whole, as combinations (user, 2026-11-16: a dislike "doesn't have to mean I
//! dislike a single source OR effect, it's the combination of source, color, effect and also
//! modulation"). The profile's weights add up one feature at a time, so they can't hold that.
//! This keeps the looks the user picked, voted on or favourited as their `parts`, and scores a new
//! look by the remembered ones it nearly is: sharing one part (the same source) counts next to
//! nothing, sharing most of them counts nearly whole (`SHARP`).

use super::*;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Looks kept; the oldest go first, which is how old taste fades here. A guess.
const KEPT: usize = 1000;
/// How sharply likeness falls off: the share of parts two looks have in common, to this power. At 4,
/// sharing half counts a sixteenth, three quarters a third. A guess.
const SHARP: i32 = 4;
/// Likeness a look needs in all before what it is like counts fully: a look like nothing
/// remembered scores nothing, not the one faint neighbour it has.
const PRIOR: f32 = 1.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Combos {
    /// Each look's parts and what it was worth (below 0 disliked).
    pub kept: VecDeque<(Vec<String>, f32)>,
}

impl Combos {
    pub fn remember(&mut self, look: &Clip, worth: f32) {
        self.kept.push_back((parts(look), worth));
        while self.kept.len() > KEPT {
            self.kept.pop_front();
        }
    }

    /// What the remembered looks make of `look`: their worth averaged by how alike they are, 0 for
    /// a look like none of them.
    pub fn score(&self, look: &Clip) -> f32 {
        let parts = parts(look);
        let (mut sum, mut likeness) = (0.0, PRIOR);
        for (kept, worth) in &self.kept {
            let alike = alike(&parts, kept).powi(SHARP);
            sum += alike * worth;
            likeness += alike;
        }
        sum / likeness
    }
}

/// The share of parts two looks have in common (Jaccard); both are sorted.
fn alike(a: &[String], b: &[String]) -> f32 {
    let shared = a.iter().filter(|part| b.binary_search(part).is_ok()).count();
    let either = a.len() + b.len() - shared;
    if either == 0 { 0.0 } else { shared as f32 / either as f32 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(source: &str, effects: &[&str]) -> Clip {
        Clip { effects: effects.iter().map(|kind| Effect::new(kind).unwrap()).collect(), ..Clip::new(source) }
    }

    #[test]
    fn a_disliked_combination_leaves_its_parts_alone() {
        let mut combos = Combos::default();
        combos.remember(&look("Plasma", &["Mosh melt", "Strobe"]), -2.0);
        combos.remember(&look("Tunnel", &["Kaleido"]), 1.0);
        assert!(combos.score(&look("Plasma", &["Mosh melt", "Strobe"])) < -0.9);
        let plasma_elsewhere = combos.score(&look("Plasma", &["Kaleido"]));
        assert!(plasma_elsewhere.abs() < 0.1, "{plasma_elsewhere}");
        assert!(combos.score(&look("Tunnel", &["Kaleido"])) > 0.4);
        assert_eq!(Combos::default().score(&look("Plasma", &[])), 0.0);
    }
}
