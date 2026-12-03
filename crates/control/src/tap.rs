//! The last stretch of the audio input as it came in, for Capture to record beside the picture.
//! The audio callback writes it without a lock or an allocation (`Tap::push`); readers take any
//! span by the instants its sound was captured at (`Tap::frame_at`, `Tap::read`).
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// Seconds of sound a tap keeps: Capture's Last 60 s, plus the time ffmpeg takes to finish the
/// picture's last second, plus margin.
pub const TAP_SECONDS: u32 = 80;

/// Two channels, interleaved: a mono input is written to both, an input of more keeps its first two.
pub const TAP_CHANNELS: usize = 2;

/// A ring of the input's sound as stereo floats.
pub struct Tap {
    samples: Box<[AtomicU32]>,
    /// Frames (one sample per channel) the ring holds.
    frames: u64,
    /// Frames written since the input started.
    written: AtomicU64,
    /// When the newest frame written was captured, in nanoseconds after `base`.
    newest: AtomicU64,
    base: Instant,
    /// Frames a second.
    pub rate: u32,
}

impl Tap {
    pub fn new(rate: u32) -> Tap {
        let rate = rate.max(1);
        let frames = rate as u64 * TAP_SECONDS as u64;
        Tap {
            samples: (0..frames as usize * TAP_CHANNELS).map(|_| AtomicU32::new(0)).collect(),
            frames,
            written: AtomicU64::new(0),
            newest: AtomicU64::new(0),
            base: Instant::now(),
            rate,
        }
    }

    /// Append `samples` (`channels` interleaved), the first of them captured at `captured`. Called by
    /// the audio callback: no lock, no allocation.
    pub fn push(&self, samples: &[f32], channels: usize, captured: Instant) {
        let channels = channels.max(1);
        let start = self.written.load(Ordering::Relaxed);
        let mut count: u64 = 0;
        for (at, frame) in samples.chunks_exact(channels).enumerate() {
            let place = ((start + at as u64) % self.frames) as usize * TAP_CHANNELS;
            let (left, right) = (frame[0], frame.get(1).copied().unwrap_or(frame[0]));
            self.samples[place].store(left.to_bits(), Ordering::Relaxed);
            self.samples[place + 1].store(right.to_bits(), Ordering::Relaxed);
            count += 1;
        }
        let last = captured + Duration::from_secs_f64(count.saturating_sub(1) as f64 / self.rate as f64);
        self.newest.store(last.saturating_duration_since(self.base).as_nanos() as u64, Ordering::Relaxed);
        self.written.store(start + count, Ordering::Release);
    }

    /// Frames written since the input started.
    pub fn written(&self) -> u64 {
        self.written.load(Ordering::Acquire)
    }

    /// The frame captured at `at`: before the input started counts from its start, a time not yet
    /// heard is a frame not yet written.
    pub fn frame_at(&self, at: Instant) -> u64 {
        let written = self.written();
        if written == 0 {
            return 0;
        }
        let newest = self.base + Duration::from_nanos(self.newest.load(Ordering::Relaxed));
        let newest_frame = (written - 1) as f64;
        let offset = if at >= newest { (at - newest).as_secs_f64() } else { -(newest - at).as_secs_f64() };
        (newest_frame + offset * self.rate as f64).round().max(0.0) as u64
    }

    /// Frames `from..to`, interleaved stereo, appended to `out`; frames the ring no longer holds or
    /// that are not written yet are silence, so a span always has its length.
    pub fn read(&self, from: u64, to: u64, out: &mut Vec<f32>) {
        let written = self.written();
        // the oldest frame still whole: the callback may be overwriting the one before
        let oldest = written.saturating_sub(self.frames - self.rate as u64 / 10);
        out.reserve((to.saturating_sub(from) as usize) * TAP_CHANNELS);
        for frame in from..to {
            if frame < oldest || frame >= written {
                out.extend([0.0; TAP_CHANNELS]);
                continue;
            }
            let place = (frame % self.frames) as usize * TAP_CHANNELS;
            out.extend((0..TAP_CHANNELS).map(|channel| f32::from_bits(self.samples[place + channel].load(Ordering::Relaxed))));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_is_read_back_by_when_it_was_heard() {
        let tap = Tap::new(1000);
        let start = Instant::now();
        // a mono input, one second, each frame its own number
        let samples: Vec<f32> = (0..1000).map(|i| i as f32).collect();
        tap.push(&samples, 1, start);
        assert_eq!(tap.written(), 1000);
        assert_eq!(tap.frame_at(start), 0);
        assert_eq!(tap.frame_at(start + Duration::from_millis(500)), 500);
        let mut out = Vec::new();
        tap.read(998, 1002, &mut out);
        // mono doubled to both channels, then silence where nothing was written yet
        assert_eq!(out, [998.0, 998.0, 999.0, 999.0, 0.0, 0.0, 0.0, 0.0]);
        // stereo keeps its first two channels
        tap.push(&[1.0, 2.0, 3.0], 3, start + Duration::from_secs(1));
        out.clear();
        tap.read(1000, 1001, &mut out);
        assert_eq!(out, [1.0, 2.0]);
    }

    #[test]
    fn what_the_ring_no_longer_holds_is_silence() {
        let tap = Tap::new(10);
        let start = Instant::now();
        let samples: Vec<f32> = (0..(TAP_SECONDS * 10 + 50)).map(|i| i as f32 + 1.0).collect();
        tap.push(&samples, 1, start);
        let mut out = Vec::new();
        tap.read(0, 2, &mut out);
        assert_eq!(out, [0.0; 4]);
        out.clear();
        let last = tap.written() - 1;
        tap.read(last, last + 1, &mut out);
        assert_eq!(out, [samples[last as usize]; 2]);
    }
}
