//! How a look moves against the music: whether its motion
//! and flicker hit on the beat or at random, what kind of motion it is (zoom, turn, slide), how much
//! of it is one movement, and whether it comes in hits or drifts. For the offline judge
//! (`crates/ui/src/jam/judge.rs`); `Look` stays what the app measures live.
//!
//! The strip is laid on the beat: it starts on one, and its frames fall at the same places in each
//! of its `BEATS` beats, so a beat's share of a series is exact (`locked`), not a guess at a bin.
//! It plays a groove (`groove`), not the flat bands `Look`'s strip plays, so values on Mid and Hats
//! move as they would to music: Mid at random, Hats on the 16ths.

use crate::{Clip, Engine, Layer, PREVIEW_SIZE, Show, Signals};

/// The numbers, each about 0..1 except the motions (per strip step, see each).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rhythm {
    /// The share of the change from frame to frame that repeats with every beat: 1 for a look that
    /// does the same on each beat, about a quarter for one that changes at random (four beats
    /// averaged keep a quarter of noise).
    pub motion_lock: f32,
    /// The same for the frame's brightness: flashes on the kick against flashes anywhere.
    pub flicker_lock: f32,
    /// How fast the picture grows or shrinks about its middle: the share of the radius a step moves.
    pub zoom: f32,
    /// How fast it turns about its middle, in radians a step.
    pub turn: f32,
    /// How far it slides as a whole, in pixels of `PREVIEW_SIZE` a step.
    pub slide: f32,
    /// How much of the motion one zoom, turn and slide explain: 1 for one movement, 0 for noise.
    pub coherence: f32,
    /// Whether the motion comes in hits (towards 1) or flows evenly (0).
    pub pulse: f32,
    /// How much changes from frame to frame, as `Look::motion` but to the groove, where values on
    /// Mid and Hats move: an amount for the locks to be read against (a still look's lock is noise).
    pub motion: f32,
    /// How far the frame's brightness steps from frame to frame, as `Look::flicker`, to the groove.
    pub flicker: f32,
}

impl Rhythm {
    /// Names and values, in one order, for tables and the judge's cache.
    pub fn values(&self) -> [(&'static str, f32); 9] {
        [
            ("motion lock", self.motion_lock),
            ("flicker lock", self.flicker_lock),
            ("zoom", self.zoom),
            ("turn", self.turn),
            ("slide", self.slide),
            ("coherence", self.coherence),
            ("pulse", self.pulse),
            ("motion", self.motion),
            ("flicker", self.flicker),
        ]
    }
}

const BPM: f32 = 128.0;
/// Frames rendered a beat (34 a second at `BPM`, near `Look`'s 30, so feedback and trails smear alike).
const RENDERED: usize = 16;
/// Of those, every `EVERY`th goes in the strip: 8 a beat.
const EVERY: usize = 2;
const PER_BEAT: usize = RENDERED / EVERY;
pub const BEATS: usize = 4;
/// Beats played before the strip, so trails and simulations have built up, drawn at a quarter of
/// the frames. A whole number, so the strip starts on a beat.
const WARM: usize = 7;
const WARM_EVERY: usize = 4;

/// The made-up music the strip plays to, at `beat`: bass and mid and high, as `Signals::with_bands`
/// takes them. The kick on each beat; hats on the 16ths, the 8ths louder; mid jumping to a new level
/// at random every 16th (a fixed sequence, so every look hears the same song).
pub fn groove(beat: f32) -> [f32; 3] {
    let kick = (1.0 - beat.fract()).powi(4);
    let sixteenth = beat * 4.0;
    let accent = if (sixteenth as usize).is_multiple_of(2) { 1.0 } else { 0.55 };
    let hats = accent * (1.0 - sixteenth.fract()).powi(6);
    // a hash of the 16th, so the jumps fall on no beat
    let mut hash = sixteenth.floor() as u32;
    for multiplier in [0x7feb_352d, 0x846c_a68b] {
        hash = (hash ^ (hash >> 16)).wrapping_mul(multiplier);
    }
    hash ^= hash >> 16;
    let mid = 0.15 + 0.7 * (hash >> 8) as f32 / (1 << 24) as f32;
    [kick, mid, hats]
}

impl Engine {
    /// What `clip` does against the groove, played alone from the start, without the rest
    /// `Look`'s strip takes between frames (offline only: nothing else may wait on this GPU). None
    /// while a pipeline it needs is still being built.
    pub fn measure_rhythm(&mut self, clip: &Clip) -> Option<Rhythm> {
        self.can_draw(clip).then(|| self.groove_strip(clip)).flatten().map(|strip| Rhythm::of(&strip))
    }

    /// The strip `Rhythm::of` reads: one frame a step before the first beat, then `PER_BEAT` a beat for `BEATS`.
    fn groove_strip(&mut self, clip: &Clip) -> Option<Vec<Vec<u8>>> {
        let (width, height) = PREVIEW_SIZE;
        let layer = Layer { clips: vec![Some(clip.clone())], playing: Some(0), ..Layer::new("Rhythm", 1) };
        let show = Show { width, height, layers: vec![layer], ..Show::new() };
        let seconds_per_frame = 60.0 / BPM / RENDERED as f32;
        let warm = WARM * RENDERED;
        let mut frames = Vec::new();
        for frame in 0..warm + BEATS * RENDERED {
            let beat = frame as f32 / RENDERED as f32;
            let first = warm - EVERY;
            if frame < first && !frame.is_multiple_of(WARM_EVERY) {
                continue;
            }
            let time = frame as f32 * seconds_per_frame;
            self.render(&show, time, &Signals::with_bands(beat, time, groove(beat)));
            if frame >= first && (frame - first).is_multiple_of(EVERY) {
                frames.push(self.try_read_preview()?.chunks(4).flat_map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect());
            }
        }
        Some(frames)
    }
}

fn luma(pixel: &[u8]) -> f32 {
    (0.2126 * pixel[0] as f32 + 0.7152 * pixel[1] as f32 + 0.0722 * pixel[2] as f32) / 255.0
}

/// Of `series`, a value per strip step, the share of its spread that is the same on every beat.
fn locked(series: &[f32]) -> f32 {
    let n = series.len() as f32;
    let mean = series.iter().sum::<f32>() / n;
    let spread = series.iter().map(|value| (value - mean).powi(2)).sum::<f32>() / n;
    if spread < 1e-10 {
        return 0.0;
    }
    let beats = series.len() / PER_BEAT;
    let folded: Vec<f32> =
        (0..PER_BEAT).map(|phase| (0..beats).map(|beat| series[beat * PER_BEAT + phase]).sum::<f32>() / beats as f32).collect();
    let on_the_beat = folded.iter().map(|value| (value - mean).powi(2)).sum::<f32>() / PER_BEAT as f32;
    (on_the_beat / spread).min(1.0)
}

/// Flow is found on cells of this many pixels a side (160 × 90 of them)...
const CELL: usize = 2;
/// ...in blocks of this many cells a side, each searched this many cells either way.
const BLOCK: usize = 8;
const REACH: i32 = 4;
/// A block flatter than this (its cells' brightness spread) shows no motion, whatever moves.
const TEXTURED: f32 = 0.0004;

/// The motion of each textured block from `a` to `b` (cells), as its middle against the frame's
/// middle and its move, in pixels.
fn flow(a: &[f32], b: &[f32], width: usize, height: usize) -> Vec<([f32; 2], [f32; 2])> {
    let block_sum = |cells: &[f32], x: usize, y: usize, of: &dyn Fn(f32) -> f32| {
        (0..BLOCK).flat_map(|dy| (0..BLOCK).map(move |dx| (x + dx, y + dy))).map(|(x, y)| of(cells[y * width + x])).sum::<f32>()
    };
    let reach = REACH as usize;
    let mut out = Vec::new();
    for y in (reach..height - BLOCK - reach).step_by(BLOCK) {
        for x in (reach..width - BLOCK - reach).step_by(BLOCK) {
            let count = (BLOCK * BLOCK) as f32;
            let mean = block_sum(a, x, y, &|value| value) / count;
            if block_sum(a, x, y, &|value| (value - mean).powi(2)) / count < TEXTURED {
                continue;
            }
            let apart = |dx: i32, dy: i32| {
                let mut sum = 0.0;
                for row in 0..BLOCK {
                    for column in 0..BLOCK {
                        let moved = ((y + row) as i32 + dy) as usize * width + ((x + column) as i32 + dx) as usize;
                        sum += (a[(y + row) * width + x + column] - b[moved]).abs();
                    }
                }
                sum
            };
            // standing still wins a tie, so a block that could be anywhere doesn't move
            let (mut best, mut moved) = (apart(0, 0), (0, 0));
            for dy in -REACH..=REACH {
                for dx in -REACH..=REACH {
                    let sum = apart(dx, dy);
                    if sum < best * 0.98 {
                        (best, moved) = (sum, (dx, dy));
                    }
                }
            }
            // between cells: the low of a parabola through the best match and its neighbours on each axis
            let between = |before: f32, after: f32| {
                let curve = before - 2.0 * best + after;
                // an exact match is where it is: 8-bit rounding either side would shift it a hair
                if best > 1e-6 && curve > 1e-6 { (0.5 * (before - after) / curve).clamp(-0.5, 0.5) } else { 0.0 }
            };
            let (dx, dy) = moved;
            let fine_x = if dx.abs() < REACH { between(apart(dx - 1, dy), apart(dx + 1, dy)) } else { 0.0 };
            let fine_y = if dy.abs() < REACH { between(apart(dx, dy - 1), apart(dx, dy + 1)) } else { 0.0 };
            let middle = [
                ((x + BLOCK / 2) * CELL) as f32 - (width * CELL) as f32 / 2.0,
                ((y + BLOCK / 2) * CELL) as f32 - (height * CELL) as f32 / 2.0,
            ];
            out.push((middle, [(dx as f32 + fine_x) * CELL as f32, (dy as f32 + fine_y) * CELL as f32]));
        }
    }
    out
}

/// Zoom, turn, slide and how much of the flow they explain, with how much flow there was.
fn movement(blocks: &[([f32; 2], [f32; 2])]) -> (f32, f32, [f32; 2], f32, f32) {
    let far: Vec<&([f32; 2], [f32; 2])> = blocks.iter().filter(|(at, _)| at[0].hypot(at[1]) > 10.0).collect();
    if far.is_empty() {
        return (0.0, 0.0, [0.0; 2], 0.0, 0.0);
    }
    let n = far.len() as f32;
    let slide = [far.iter().map(|(_, moved)| moved[0]).sum::<f32>() / n, far.iter().map(|(_, moved)| moved[1]).sum::<f32>() / n];
    // the move less the slide, along and across the radius, over the radius: a grow and a turn rate
    let (mut zoom, mut turn) = (0.0, 0.0);
    for (at, moved) in &far {
        let rest = [moved[0] - slide[0], moved[1] - slide[1]];
        let radius = at[0] * at[0] + at[1] * at[1];
        zoom += (rest[0] * at[0] + rest[1] * at[1]) / radius;
        turn += (at[0] * rest[1] - at[1] * rest[0]) / radius;
    }
    (zoom, turn) = (zoom / n, turn / n);
    let size = far.iter().map(|(_, moved)| moved[0].hypot(moved[1])).sum::<f32>() / n;
    let missed = far
        .iter()
        .map(|(at, moved)| {
            let expected = [slide[0] + zoom * at[0] - turn * at[1], slide[1] + zoom * at[1] + turn * at[0]];
            (moved[0] - expected[0]).hypot(moved[1] - expected[1])
        })
        .sum::<f32>()
        / n;
    let explained = if size > 0.05 { (1.0 - missed / size).clamp(0.0, 1.0) } else { 0.0 };
    (zoom, turn, slide, explained, size)
}

impl Rhythm {
    /// The measure of RGB frames of `PREVIEW_SIZE`: one a strip step before the first beat, then
    /// `PER_BEAT` a beat for whole beats (`groove_strip`).
    pub fn of(frames: &[Vec<u8>]) -> Rhythm {
        let (width, height) = (PREVIEW_SIZE.0 as usize, PREVIEW_SIZE.1 as usize);
        let lumas: Vec<Vec<f32>> = frames.iter().map(|frame| frame.chunks(3).map(luma).collect()).collect();
        let (columns, rows) = (width / CELL, height / CELL);
        let cells: Vec<Vec<f32>> = lumas
            .iter()
            .map(|luma| {
                let at = |x: usize, y: usize| luma[y * width + x];
                (0..rows)
                    .flat_map(|row| (0..columns).map(move |column| (column * CELL, row * CELL)))
                    .map(|(x, y)| (at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1)) / 4.0)
                    .collect()
            })
            .collect();
        let brightness: Vec<f32> = lumas[1..].iter().map(|luma| luma.iter().sum::<f32>() / luma.len() as f32).collect();
        let change: Vec<f32> = lumas
            .windows(2)
            .map(|pair| pair[0].iter().zip(&pair[1]).map(|(a, b)| (a - b).abs()).sum::<f32>() / pair[0].len() as f32)
            .collect();
        let mut rhythm = Rhythm { motion_lock: locked(&change), flicker_lock: locked(&brightness), ..Rhythm::default() };
        let (mut weight, mut explained) = (0.0, 0.0);
        let steps = (cells.len() - 1) as f32;
        for pair in cells.windows(2) {
            let (zoom, turn, slide, coherent, size) = movement(&flow(&pair[0], &pair[1], columns, rows));
            rhythm.zoom += zoom.abs() / steps;
            rhythm.turn += turn.abs() / steps;
            rhythm.slide += slide[0].hypot(slide[1]) / steps;
            (weight, explained) = (weight + size, explained + coherent * size);
        }
        rhythm.coherence = if weight > 0.0 { explained / weight } else { 0.0 };
        let mean = change.iter().sum::<f32>() / change.len() as f32;
        rhythm.motion = mean;
        rhythm.flicker = brightness.windows(2).map(|pair| (pair[1] - pair[0]).abs()).sum::<f32>() / (brightness.len() - 1) as f32;
        if mean > 1e-6 {
            let spread = (change.iter().map(|value| (value - mean).powi(2)).sum::<f32>() / change.len() as f32).sqrt() / mean;
            rhythm.pulse = spread / (1.0 + spread);
        }
        rhythm
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEPS: usize = 1 + BEATS * PER_BEAT;

    /// A picture with detail everywhere and no repeat, read at `(x, y)` in pixels.
    fn pattern(x: f32, y: f32) -> f32 {
        let wave = |a: f32, b: f32, phase: f32| (a * x + b * y + phase).sin();
        0.5 + 0.17 * wave(0.21, 0.13, 0.0) + 0.17 * wave(-0.29, 0.17, 1.0) + 0.16 * wave(0.11, -0.37, 2.0)
    }

    /// Frames of `PREVIEW_SIZE` drawn by `pixel(step, x, y)` (x, y about the middle), grey.
    fn strip(pixel: impl Fn(usize, f32, f32) -> f32) -> Vec<Vec<u8>> {
        let (width, height) = (PREVIEW_SIZE.0 as usize, PREVIEW_SIZE.1 as usize);
        (0..STEPS)
            .map(|step| {
                (0..width * height)
                    .flat_map(|i| {
                        let (x, y) = ((i % width) as f32 - width as f32 / 2.0, (i / width) as f32 - height as f32 / 2.0);
                        let value = (pixel(step, x, y).clamp(0.0, 1.0) * 255.0) as u8;
                        [value; 3]
                    })
                    .collect()
            })
            .collect()
    }

    /// A strip step's beat phase: step 1 is the first beat's start.
    fn on_beat(step: usize) -> bool {
        step >= 1 && (step - 1).is_multiple_of(PER_BEAT)
    }

    #[test]
    fn a_flash_on_every_beat_is_locked_and_flashes_at_random_are_not() {
        let beat = Rhythm::of(&strip(|step, x, y| pattern(x, y) * if on_beat(step) { 1.6 } else { 0.8 }));
        // the same number of flashes, at steps that fall anywhere in the beat
        let anywhere = [3, 12, 14, 29];
        let random = Rhythm::of(&strip(|step, x, y| pattern(x, y) * if anywhere.contains(&step) { 1.6 } else { 0.8 }));
        assert!(beat.flicker_lock > 0.95 && beat.motion_lock > 0.95, "{beat:?}");
        assert!(random.flicker_lock < 0.5 && random.motion_lock < 0.5, "{random:?}");
        assert!(beat.pulse > 0.5, "flashes come in hits: {beat:?}");
    }

    #[test]
    fn a_zoom_turn_and_slide_are_told_apart() {
        let zoom = Rhythm::of(&strip(|step, x, y| {
            let scale = 1.03f32.powi(step as i32);
            pattern(x / scale, y / scale)
        }));
        let turn = Rhythm::of(&strip(|step, x, y| {
            let angle = 0.04 * step as f32;
            let (sin, cos) = angle.sin_cos();
            pattern(cos * x + sin * y, -sin * x + cos * y)
        }));
        let slide = Rhythm::of(&strip(|step, x, y| pattern(x - 4.0 * step as f32, y)));
        assert!((zoom.zoom - 0.03).abs() < 0.004 && zoom.zoom > 4.0 * zoom.turn, "{zoom:?}");
        assert!((turn.turn - 0.04).abs() < 0.006 && turn.turn > 4.0 * turn.zoom, "{turn:?}");
        assert!((slide.slide - 4.0).abs() < 0.5 && slide.zoom < 0.005 && slide.turn < 0.005, "{slide:?}");
        for steady in [zoom, turn, slide] {
            assert!(steady.coherence > 0.8, "one movement: {steady:?}");
            // not near 0: zoomed in, the pattern coarsens and changes less a step (0.21 for the zoom)
            assert!(steady.pulse < 0.3, "flows evenly: {steady:?}");
        }
    }

    #[test]
    fn noise_is_no_movement() {
        let noise = Rhythm::of(&strip(|step, x, y| {
            let hash =
                ((x as i32).wrapping_mul(73_856_093) ^ (y as i32).wrapping_mul(19_349_663) ^ (step as i32).wrapping_mul(83_492_791)) as u32;
            (hash.wrapping_mul(0x9e37_79b9) >> 24) as f32 / 255.0
        }));
        assert!(noise.coherence < 0.4, "{noise:?}");
    }

    #[test]
    fn a_still_picture_does_nothing() {
        let still = Rhythm::of(&strip(|_, x, y| pattern(x, y)));
        assert_eq!(still, Rhythm::default());
    }

    #[test]
    fn the_groove_kicks_on_the_beat_and_mid_jumps_off_it() {
        assert!(groove(2.0)[0] > 0.99 && groove(2.5)[0] < 0.1);
        let mids: Vec<f32> = (0..16).map(|sixteenth| groove(sixteenth as f32 / 4.0)[1]).collect();
        assert!(mids.windows(2).filter(|pair| (pair[0] - pair[1]).abs() > 0.1).count() >= 8, "{mids:?}");
        assert!(mids.iter().all(|mid| (0.15..=0.85).contains(mid)));
    }
}
