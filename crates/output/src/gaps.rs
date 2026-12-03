//! How evenly frames reach the screen: the gaps between a window's frames, counted per second for
//! `STATUS_FILE`. The render thread's counts say how many pictures it made; a picture held back at
//! presenting (the GPU busy with another program, Windows' compositor) never shows there, but the
//! next frame comes late, so a freeze is a long gap here (user, 2026-11-24: the app froze while
//! another program used the GPU, and nothing it reported said so).
use std::time::Instant;

/// A gap at least this long in the control window is noted in the crash trail (`engine::trail`).
const NOTED_MS: f32 = 250.0;

/// Frames and the gaps between them since the counts were last taken.
#[derive(Clone, Debug, Default)]
pub struct Gaps {
    /// Frames marked.
    pub frames: u32,
    /// The longest gap between two frames, in milliseconds.
    pub longest_ms: f32,
    /// Gaps longer than the `over_ms` they were marked with.
    pub over: u32,
    last: Option<Instant>,
}

impl Gaps {
    /// A frame at `now`; a gap over `over_ms` since the one before counts as a hitch.
    pub fn mark(&mut self, now: Instant, over_ms: f32) -> f32 {
        let gap = self.last.map_or(0.0, |last| now.saturating_duration_since(last).as_secs_f32() * 1000.0);
        self.last = Some(now);
        self.frames += 1;
        self.longest_ms = self.longest_ms.max(gap);
        self.over += u32::from(gap > over_ms);
        gap
    }

    /// The control window's frame at `now` while it shows the Program monitor (`showing`); while it
    /// doesn't, nothing is counted and the next frame starts afresh, since the window then draws
    /// only on input and a pause is no freeze. A gap is over at two and a half of the pictures it
    /// gets (`PROGRAM_RATE`, `SLOW_RATE` without the focus: `slow`), at least 50 ms. Notes a long gap
    /// in the crash trail.
    pub fn mark_control(&mut self, now: Instant, showing: bool, slow: bool) {
        if !showing {
            self.pause();
            return;
        }
        let rate = if slow { crate::SLOW_RATE } else { crate::PROGRAM_RATE };
        let gap = self.mark(now, (2500.0 / rate).max(50.0));
        if gap >= NOTED_MS {
            engine::trail::note(format!("the control window drew nothing for {gap:.0} ms"));
        }
    }

    /// Not meant to show now (off, covered, a hidden window): the next frame starts afresh, so the
    /// time away is no gap.
    pub fn pause(&mut self) {
        self.last = None;
    }

    /// Hands the counts over and starts new ones; the last frame stays, so the gap across stays a gap.
    pub fn take(&mut self) -> Gaps {
        let taken = Gaps { last: None, ..self.clone() };
        *self = Gaps { last: self.last, ..Gaps::default() };
        taken
    }

    /// For `STATUS_FILE`: "58.0/s, longest gap 17 ms, 0 over".
    pub fn said(&self, seconds: f32) -> String {
        format!("{:.1}/s, longest gap {:.0} ms, {} over", self.frames as f32 / seconds.max(1e-3), self.longest_ms, self.over)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_long_gap_counts_and_the_counts_start_over() {
        let start = Instant::now();
        let mut gaps = Gaps::default();
        for frame in 0..10 {
            gaps.mark(start + Duration::from_millis(frame * 16), 100.0);
        }
        gaps.mark(start + Duration::from_millis(9 * 16 + 400), 100.0);
        let taken = gaps.take();
        assert_eq!((taken.frames, taken.over), (11, 1));
        assert!((taken.longest_ms - 400.0).abs() < 1.0, "{}", taken.longest_ms);
        // the gap across a take still counts
        gaps.mark(start + Duration::from_millis(9 * 16 + 400 + 200), 100.0);
        assert_eq!((gaps.frames, gaps.over), (1, 1));
    }

    #[test]
    fn a_control_window_not_showing_the_program_has_no_gaps() {
        let start = Instant::now();
        let mut gaps = Gaps::default();
        gaps.mark_control(start, true, false);
        gaps.mark_control(start + Duration::from_secs(1), false, false);
        gaps.mark_control(start + Duration::from_secs(5), true, false);
        assert_eq!((gaps.frames, gaps.over, gaps.longest_ms), (2, 0, 0.0));
    }

    #[test]
    fn a_window_without_the_focus_is_judged_by_its_slower_pictures() {
        let start = Instant::now();
        let (mut focused, mut unfocused) = (Gaps::default(), Gaps::default());
        for frame in 0..5 {
            let now = start + Duration::from_millis(frame * 100);
            focused.mark_control(now, true, false);
            unfocused.mark_control(now, true, true);
        }
        assert_eq!((focused.over, unfocused.over), (4, 0));
    }
}
