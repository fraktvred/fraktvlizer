//! A clip's, layer's or group's own Autopilot (user, 2026-12-18, Resolume's way): after a length,
//! play the next, the one before, or any other clip of its layer, or column of its group. The UI runs
//! it (`crates/ui` `autopilot/own.rs`); the engine only keeps it in the show.
use serde::{Deserialize, Serialize};

/// What comes after the length, and the length: a whole number of bars, or of seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnAutopilot {
    pub next: AutoNext,
    pub every: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub seconds: bool,
}

impl Default for OwnAutopilot {
    fn default() -> OwnAutopilot {
        OwnAutopilot { next: AutoNext::Next, every: 8, seconds: false }
    }
}

/// Which clip (or group column) plays next.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutoNext {
    /// The next filled slot to the right, round to the first.
    #[default]
    Next,
    /// The filled slot before, round to the last.
    Previous,
    /// Any other filled slot.
    Random,
}

impl AutoNext {
    pub const ALL: [AutoNext; 3] = [AutoNext::Next, AutoNext::Previous, AutoNext::Random];

    pub fn name(self) -> &'static str {
        match self {
            AutoNext::Next => "Next",
            AutoNext::Previous => "Previous",
            AutoNext::Random => "Random",
        }
    }

    /// Of the slots in `filled` (ascending), the one after `from`; `roll` picks for Random. None when
    /// no other slot is filled.
    pub fn after(self, filled: &[usize], from: usize, roll: u64) -> Option<usize> {
        let others: Vec<usize> = filled.iter().copied().filter(|slot| *slot != from).collect();
        if others.is_empty() {
            return None;
        }
        Some(match self {
            AutoNext::Next => others.iter().copied().find(|slot| *slot > from).unwrap_or(others[0]),
            AutoNext::Previous => others.iter().rev().copied().find(|slot| *slot < from).unwrap_or(others[others.len() - 1]),
            AutoNext::Random => others[(roll % others.len() as u64) as usize],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_and_previous_go_round_and_skip_the_slot_playing() {
        let filled = [1, 3, 6];
        assert_eq!(AutoNext::Next.after(&filled, 3, 0), Some(6));
        assert_eq!(AutoNext::Next.after(&filled, 6, 0), Some(1));
        assert_eq!(AutoNext::Previous.after(&filled, 1, 0), Some(6));
        assert_eq!(AutoNext::Next.after(&filled, 4, 0), Some(6), "from an empty slot too");
        assert_eq!(AutoNext::Random.after(&filled, 3, 1), Some(6));
        assert_eq!(AutoNext::Next.after(&[2], 2, 0), None);
    }
}
