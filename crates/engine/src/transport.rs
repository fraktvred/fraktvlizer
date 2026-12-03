//! Video transport: how a video clip moves through its file (direction, speed, BPM sync, in and
//! out points, what happens at the end, cue points) and where it is now. The position is a pure
//! function of the clip's settings, the layer's `Clock` and the signals, so the UI (scrub strip,
//! Stop at end) and the render thread (which frame to decode) always agree without talking.
use serde::{Deserialize, Serialize};

use crate::Signals;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Direction {
    #[default]
    Forward,
    Reverse,
    PingPong,
}

impl Direction {
    pub const ALL: [Direction; 3] = [Direction::Reverse, Direction::Forward, Direction::PingPong];
}

/// What a clip does when it reaches the end of its pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum AtEnd {
    #[default]
    Loop,
    Hold,
    Stop,
}

impl AtEnd {
    pub const ALL: [AtEnd; 3] = [AtEnd::Loop, AtEnd::Hold, AtEnd::Stop];

    pub fn name(self) -> &'static str {
        match self {
            AtEnd::Loop => "Loop",
            AtEnd::Hold => "Hold",
            AtEnd::Stop => "Stop",
        }
    }
}

/// A video clip's transport. Times are seconds of the file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct Transport {
    pub direction: Direction,
    /// 1 is the file's own speed; ignored while `bars` is set.
    pub speed: f32,
    pub at_end: AtEnd,
    /// BPM sync: one pass from in to out takes this many bars; None runs free at `speed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bars: Option<f32>,
    /// The in point.
    pub start: f32,
    /// The out point; None is the end of the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<f32>,
    pub cues: [Option<f32>; 4],
}

impl Default for Transport {
    fn default() -> Transport {
        Transport { direction: Direction::Forward, speed: 1.0, at_end: AtEnd::Loop, bars: None, start: 0.0, end: None, cues: [None; 4] }
    }
}

/// When a clip started on its layer, on both clocks, and from where in the file; None is the start
/// of its pass (the in point, or the out point playing in reverse). Not saved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clock {
    pub beat: f32,
    pub seconds: f32,
    pub at: Option<f32>,
}

impl Clock {
    /// Starting now, from the start of the pass.
    pub fn new(now: &Signals) -> Clock {
        Clock { beat: now.beat, seconds: now.seconds, at: None }
    }

    /// Starting now, from `at` in the file: a cue jump or a scrub.
    pub fn from(now: &Signals, at: f32) -> Clock {
        Clock { at: Some(at), ..Clock::new(now) }
    }
}

impl Transport {
    pub fn is_default(&self) -> bool {
        *self == Transport::default()
    }

    /// In and out points for a file of `duration` seconds (unknown: no out point but the clip's own).
    pub fn span(&self, duration: Option<f32>) -> (f32, f32) {
        let length = duration.unwrap_or(f32::MAX);
        let start = self.start.clamp(0.0, length);
        let end = self.end.unwrap_or(length).clamp(start + 1.0 / 30.0, length.max(start + 1.0 / 30.0));
        (start, end)
    }

    /// Where in the file the clip is now, and whether its pass is over (always false for Loop).
    pub fn position(&self, clock: &Clock, duration: Option<f32>, now: &Signals) -> (f32, bool) {
        let (start, end) = self.span(duration);
        let length = end - start;
        let elapsed = match self.bars {
            Some(bars) if bars > 0.0 => (now.beat - clock.beat) / (bars * crate::beats_per_bar()) * length,
            _ => (now.seconds - clock.seconds) * self.speed.max(0.0),
        }
        .max(0.0);
        // how far along its run it is: forward from the in point, or back from the out point
        let from = |at: f32| match self.direction {
            Direction::Reverse => end - at,
            _ => at - start,
        };
        let travelled = clock.at.map_or(0.0, |at| from(at.clamp(start, end))) + elapsed;
        let run = if self.direction == Direction::PingPong { 2.0 * length } else { length };
        let (along, finished) = match self.at_end {
            AtEnd::Loop => (travelled.rem_euclid(run.max(1e-6)), false),
            AtEnd::Hold | AtEnd::Stop => (travelled.min(run), travelled >= run),
        };
        let position = match self.direction {
            Direction::Forward => start + along,
            Direction::Reverse => end - along,
            Direction::PingPong => {
                if along <= length {
                    start + along
                } else {
                    end - (along - length)
                }
            }
        };
        (position.clamp(start, end), finished)
    }

    /// Where the next pass starts, when it is a jump the decoder can get ready for (a forward loop).
    pub fn next_pass(&self, duration: Option<f32>) -> Option<(f32, f32)> {
        let (start, end) = self.span(duration);
        (self.direction == Direction::Forward && self.at_end == AtEnd::Loop && duration.is_some()).then_some((end, start))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_position_follows_direction_speed_sync_and_the_end() {
        let at = |seconds, beat| Signals { seconds, beat, ..Signals::default() };
        let start = Clock::new(&at(100.0, 10.0));
        let file = Some(10.0);
        let t = Transport { start: 2.0, end: Some(6.0), ..Transport::default() };
        assert_eq!(t.position(&start, file, &at(101.0, 0.0)), (3.0, false));
        assert_eq!(t.position(&start, file, &at(105.0, 0.0)), (3.0, false), "a loop of 4 s");
        let reverse = Transport { direction: Direction::Reverse, ..t.clone() };
        assert_eq!(reverse.position(&start, file, &at(101.0, 0.0)).0, 5.0);
        let pingpong = Transport { direction: Direction::PingPong, ..t.clone() };
        assert_eq!(pingpong.position(&start, file, &at(105.0, 0.0)).0, 5.0, "on its way back");
        let fast = Transport { speed: 2.0, ..t.clone() };
        assert_eq!(fast.position(&start, file, &at(101.0, 0.0)).0, 4.0);
        let hold = Transport { at_end: AtEnd::Hold, ..t.clone() };
        assert_eq!(hold.position(&start, file, &at(109.0, 0.0)), (6.0, true));
        // BPM sync: one pass of 4 s in 2 bars, whatever the speed says
        let synced = Transport { bars: Some(2.0), speed: 5.0, ..t.clone() };
        assert_eq!(synced.position(&start, file, &at(0.0, 14.0)).0, 4.0);
        // a cue jump starts from the cue
        let cued = Clock::from(&at(100.0, 10.0), 5.0);
        assert_eq!(t.position(&cued, file, &at(100.5, 0.0)).0, 5.5);
        assert_eq!(reverse.position(&cued, file, &at(100.5, 0.0)).0, 4.5);
        // no out point: the end of the file
        assert_eq!(Transport::default().position(&start, file, &at(112.0, 0.0)).0, 2.0);
        assert_eq!(Transport::default().next_pass(file), Some((10.0, 0.0)));
    }
}
