//! What a phone may say (M2–M4 of the plan), read on its "companion phone" thread and checked
//! there: everything from the phone is untrusted, so a message that names a target the page has no
//! business with, a number that isn't finite or a tile past the eighth is dropped, and every value
//! is clamped to 0..1, the range every target takes. What passes goes to the UI as an `Act`.
use super::*;
use crate::controls::{AutopilotControl, JamControl, LightsControl, Target};
use serde::Deserialize;

/// A phone's message, as the page writes it (`page.html` `say`).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Said {
    /// The answer to an alive message: the laptop time it carried and the phone's clock (ms) as it
    /// arrived, for the clock offset.
    Pong { laptop: f64, phone: f64 },
    /// A tap of the Tap cell or the Tempo sheet's pad, stamped on the phone (ms) where the finger landed.
    Tap { phone: f64 },
    /// A value box moved: `held` while the finger is still down, so a drag is one undo step. A value
    /// of the picked clip carries the selection stamp it was drawn from.
    Value {
        target: Target,
        value: f32,
        #[serde(default)]
        stamp: Option<u64>,
        #[serde(default)]
        held: bool,
    },
    /// A button pressed once: a tile picked, voted or starred, Reroll, a vibe.
    Press { target: Target },
    /// A switch set to `on` (never flipped, so a message sent twice can't undo itself).
    Set { target: Target, on: bool },
    /// An effect of the picked clip's chain switched on or off.
    Effect { stamp: u64, effect: usize, on: bool },
    /// Go to Jam: the laptop to Perform, and Jam on.
    GoJam,
    /// Jam's (`jam`) or Classic's Autopilot set to `on`, whichever mode the laptop shows (user,
    /// 2026-12-18: both play at once, so the phone switches each).
    Autopilot { jam: bool, on: bool },
    /// The page shows Jam's tiles (its Jam tab, visible) or stopped: only then are pictures read
    /// back and sent (M3).
    Watch { tiles: bool },
}

/// What a phone asks of the UI, checked (`check`).
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    Value {
        target: Target,
        value: f32,
        stamp: Option<u64>,
        held: bool,
    },
    Press(Target),
    Set(Target, bool),
    Effect {
        stamp: u64,
        effect: usize,
        on: bool,
    },
    GoJam,
    Autopilot {
        jam: bool,
        on: bool,
    },
    /// A tap at this time on the app's clock (`App::start`); None while the clocks don't agree yet.
    Tap(Option<f64>),
}

/// Jam's tiles and kinds, which the page names by number.
const TILES: usize = 8;

/// Whether a value target names the picked clip, so carries a selection stamp.
pub(super) fn of_the_clip(target: &Target) -> bool {
    matches!(target, Target::ClipParam { .. } | Target::ClipEffect { .. } | Target::Colour { layer: Some(_), column: Some(_), .. })
}

/// The phone's message as an `Act`, or None for anything it may not ask. Pongs and taps are the
/// clock's (`Clock`) and never come here.
pub(super) fn check(said: Said) -> Option<Act> {
    let jam_tile = |tile: usize| tile < TILES;
    match said {
        Said::Value { target, value, stamp, held } => {
            let allowed = match target {
                Target::MasterOpacity | Target::Lights(LightsControl::Master) | Target::Bpm => true,
                Target::Jam(JamControl::Heat | JamControl::Colour | JamControl::Light) => true,
                Target::Colour { channel, .. } => channel < 3 && of_the_clip(&target) && stamp.is_some(),
                _ => of_the_clip(&target) && stamp.is_some(),
            };
            // `clamp` keeps a NaN, and 1e39 reads as infinity: neither may reach the show
            (allowed && value.is_finite()).then(|| Act::Value { target, value: value.clamp(0.0, 1.0), stamp, held })
        }
        Said::Press { target } => {
            let allowed = match target {
                Target::Jam(JamControl::Pick(tile) | JamControl::Less(tile) | JamControl::More(tile) | JamControl::Star(tile)) => {
                    jam_tile(tile)
                }
                Target::Jam(JamControl::Focus(vibe)) => vibe < crate::jam::Vibe::ALL.len(),
                Target::Jam(JamControl::Unpick | JamControl::Reroll) => true,
                // a Less swipe on Autopilot's coming tile
                Target::Autopilot(AutopilotControl::Skip) => true,
                _ => false,
            };
            allowed.then_some(Act::Press(target))
        }
        Said::Set { target, on } => {
            let allowed = match target {
                Target::AutoTempo | Target::BlackoutToggle => true,
                Target::Jam(JamControl::Lock(kind)) => kind < crate::jam::Kind::ALL.len(),
                _ => false,
            };
            allowed.then_some(Act::Set(target, on))
        }
        Said::Effect { stamp, effect, on } => Some(Act::Effect { stamp, effect, on }),
        Said::GoJam => Some(Act::GoJam),
        Said::Autopilot { jam, on } => Some(Act::Autopilot { jam, on }),
        Said::Pong { .. } | Said::Tap { .. } | Said::Watch { .. } => None,
    }
}

/// How long a clock sample stays the best: the clocks of a phone and a laptop drift apart by a few
/// ms a minute, so an old fast round trip gives way to a newer one.
const SAMPLE_LASTS: Duration = Duration::from_secs(60);

/// The phone's clock against the app's, NTP-style: each alive message carries the app's time, the
/// page answers with it and its own, and the round trip that came back fastest says the most (half
/// of it each way, so a few ms off on a normal Wi-Fi).
#[derive(Default)]
pub(super) struct Clock {
    /// The fastest round trip of the last `SAMPLE_LASTS` (seconds), the offset it gave (phone seconds
    /// minus app seconds) and when it was taken.
    best: Option<(f64, f64, Instant)>,
}

impl Clock {
    /// An answer to an alive message sent at app time `sent`, arriving at `now`, with the phone's `phone_ms`.
    pub(super) fn sample(&mut self, sent: f64, phone_ms: f64, now: f64, at: Instant) {
        let trip = now - sent;
        // a pong of a time not yet reached, or an hour old, is no sample
        if !(phone_ms.is_finite() && sent.is_finite() && (0.0..5.0).contains(&trip)) {
            return;
        }
        let offset = phone_ms / 1000.0 - (sent + trip / 2.0);
        let better = self.best.is_none_or(|(best, _, taken)| trip <= best || at.duration_since(taken) > SAMPLE_LASTS);
        if better {
            self.best = Some((trip, offset, at));
        }
    }

    /// Phone seconds minus app seconds; None until a round trip came back.
    pub(super) fn offset(&self) -> Option<f64> {
        self.best.map(|(_, offset, _)| offset)
    }

    /// A tap stamped `phone_ms` on the phone, on the app's clock: never later than `now` nor more
    /// than a second before (a wild stamp from a page can't move the beat further than a tap could).
    pub(super) fn tap(&self, phone_ms: f64, now: f64) -> Option<f64> {
        let offset = self.offset()?;
        let at = phone_ms / 1000.0 - offset;
        at.is_finite().then(|| at.clamp(now - 1.0, now))
    }
}
