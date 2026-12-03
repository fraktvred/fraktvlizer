//! What a clip looks like in numbers, from a short strip of it played alone at `PREVIEW_SIZE`:
//! for Jam's taste profile (user, 2026-11-16: the tiles picked move more than the ones passed
//! over, and a look that spasms or flickers is disliked). An engine of `PREVIEW_SIZE` measures.

use crate::{Base, Clip, Engine, Layer, PREVIEW_SIZE, Show, Signals, Values};

/// Each 0..1-ish. Measured on a made-up 128 BPM kick, so beat-driven modulation shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub light: f32,
    pub contrast: f32,
    /// The share of pixels brighter than 0.2.
    pub lit: f32,
    pub chroma: f32,
    /// Brightness steps between neighbouring pixels.
    pub detail: f32,
    /// Change from one strip frame to the next.
    pub motion: f32,
    /// How much of the change goes back and forth rather than on (a spasm, a shake, frantic
    /// motion): the second difference over the first and second together. A soft picture drifting
    /// steadily is near 0, a sharp edge moving steadily about 0.5, a jump to and fro 1.
    pub jitter: f32,
    /// How far the frame's mean brightness jumps from one strip frame to the next (strobes, flashes).
    pub flicker: f32,
    /// What the picture is made of, apart from its colour and light (`FINGERPRINT`): the share of
    /// its edges running across, up, and along either diagonal, then its fine and its coarse detail.
    /// Two looks whose prints are close read as the same look (Jam sheets' top dud mark, "same as
    /// live"). Not among `measures`, so the log's measures keep their meaning.
    pub print: [f32; 6],
    /// What the look shows (`Picture`): black, key, colours, detail scale, symmetry, centre. From
    /// the same frames, so it costs the GPU nothing; Autopilot weighs it (`jam::shape`).
    pub picture: crate::Picture,
}

/// How many numbers `Look::print` has.
pub const FINGERPRINT: usize = 6;

impl Look {
    /// How far apart two looks' prints are: the summed differences, 0 for the same picture.
    pub fn print_distance(&self, other: &Look) -> f32 {
        self.print.iter().zip(&other.print).map(|(a, b)| (a - b).abs()).sum()
    }
}

impl Look {
    /// Names and values, in one order, for features and tables.
    pub fn measures(&self) -> [(&'static str, f32); 8] {
        [
            ("light", self.light),
            ("contrast", self.contrast),
            ("lit", self.lit),
            ("chroma", self.chroma),
            ("detail", self.detail),
            ("motion", self.motion),
            ("jitter", self.jitter),
            ("flicker", self.flicker),
        ]
    }
}

const BPM: f32 = 128.0;
const FPS: f32 = 30.0;
/// Seconds played before the strip, so trails and simulations have built up.
const WARM: f32 = 3.0;
/// Frames in the strip, one every `EVERY` rendered frames (10 a second).
const FRAMES: usize = 16;
const EVERY: usize = 3;
/// The rest after each frame drawn, which keeps the looks to a part of the GPU: a tile takes 0.27 s.
const PACE: std::time::Duration = std::time::Duration::from_millis(2);

impl Engine {
    /// `clip` played alone from the start, as `FRAMES` RGB frames of `PREVIEW_SIZE`, resting `pace`
    /// after each frame drawn (`PACE` beside the output, none offline). None when a frame could not be read back.
    pub(crate) fn strip(&mut self, clip: &Clip, pace: std::time::Duration) -> Option<Vec<Vec<u8>>> {
        let (width, height) = PREVIEW_SIZE;
        let layer = Layer { clips: vec![Some(clip.clone())], playing: Some(0), ..Layer::new("Look", 1) };
        // the objects set by the caller: the render takes them from this show
        let show = Show { width, height, layers: vec![layer], objects: self.three.objects().to_vec(), ..Show::new() };
        let warm = (WARM * FPS) as usize;
        let mut frames = Vec::new();
        for frame in 0..warm + FRAMES * EVERY {
            let time = frame as f32 / FPS;
            let beat = time * BPM / 60.0;
            let kick = (1.0 - beat.fract()).powi(4);
            // the warm-up drawn at the strip's 10 a second: on 200 logged tiles every measure came out as with
            // all 30 (within-round correlation 0.995 or more), in 60% of the time; the strip itself needs its
            // frames between (drawn at 10 a second, motion, jitter and flicker fell to 0.87..0.91)
            if frame < warm && !frame.is_multiple_of(EVERY) {
                continue;
            }
            self.render(&show, time, &Signals::with_bands(beat, time, [kick, 0.4, 0.3]));
            // the output shares this GPU's one queue: strip frames sent in a burst held its frames back by up to a
            // second (user, 2026-11-16: the output dropped frames while Jam measured), and waiting on the device
            // for each one still made 20 ms frames now and then. A rest between frames left none late (1080p demo
            // show, M-series Mac). shortcut: a strip frame that takes the GPU longer than the rest piles up again;
            // pace by the GPU's own timings if a heavier source or a slower GPU drops frames
            if !pace.is_zero() {
                self.wait_for_the_gpu();
            }
            std::thread::sleep(pace);
            if frame >= warm && (frame - warm).is_multiple_of(EVERY) {
                frames.push(self.try_read_preview()?.chunks(4).flat_map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect());
            }
        }
        Some(frames)
    }

    /// Until the GPU has done this engine's last frame, so a strip never queues more than one ahead of the output:
    /// warm-up frames sent 2 ms apart piled 50 to 100 ms of GPU work in front of it, and the output waited that
    /// long for its window's next frame after a Jam pick (user, 2026-11-18; FM's, Neon's and Bloom's chains don't
    /// shrink with the strip's size). Capped at 250 ms: a pace, not a hang bound.
    pub(crate) fn wait_for_the_gpu(&self) {
        crate::completion::Done::after(&self.queue).wait(&self.device, std::time::Duration::from_millis(250));
    }

    /// What `clip` looks like (`strip`, then `Look::of`); None while a pipeline it needs is still
    /// being built (`Pipelines::in_background`), when the strip would be black.
    pub fn measure(&mut self, clip: &Clip) -> Option<Look> {
        self.measure_paced(clip, PACE)
    }

    /// `measure` without the rest between frames, for an engine no output shares a GPU with (the
    /// offline judge, `crates/ui/src/jam/judge.rs`): the same pictures in half the time.
    pub fn measure_unpaced(&mut self, clip: &Clip) -> Option<Look> {
        self.measure_paced(clip, std::time::Duration::ZERO)
    }

    fn measure_paced(&mut self, clip: &Clip, pace: std::time::Duration) -> Option<Look> {
        self.can_draw(clip).then(|| self.strip(clip, pace)).flatten().map(|strip| Look::of(&strip))
    }

    /// Whether every pipeline `clip` needs is built, so a strip of it would not be black.
    pub(crate) fn can_draw(&mut self, clip: &Clip) -> bool {
        let signals = Signals::with_bands(0.0, 0.0, [0.0; 3]);
        // the steps are only asked whether they could draw; they push values as a draw's would, since a
        // simulation or a turning source writes into its last ones, and those go again
        let (first, stepped, queued, meshes) = (self.values.len(), self.steps.len(), self.sim_queue.len(), self.three.queued());
        self.frame = Values::of_frame(0.0, &signals, 1.0);
        let ready = self.clip_steps(clip, (usize::MAX, 0), None, Base::Comp, false, &signals, &mut Vec::new());
        self.values.truncate(first);
        self.steps.truncate(stepped);
        // nor does the simulation it set going for the look's slot, which no render draws
        self.sim_queue.truncate(queued);
        self.three.truncate(meshes);
        self.sims.retain(|(chain, ..), _| *chain != crate::Chain::Clip(usize::MAX, 0));
        self.traces.retain(|(chain, ..), _| *chain != crate::Chain::Clip(usize::MAX, 0));
        ready
    }
}

fn luma(pixel: &[u8]) -> f32 {
    (0.2126 * pixel[0] as f32 + 0.7152 * pixel[1] as f32 + 0.0722 * pixel[2] as f32) / 255.0
}

impl Look {
    /// The measure of RGB frames of `PREVIEW_SIZE` (at least three).
    pub fn of(frames: &[Vec<u8>]) -> Look {
        let width = PREVIEW_SIZE.0 as usize;
        let mut look = Look::default();
        let (mut squares, mut means) = (0.0, Vec::new());
        let pixels = frames[0].len() / 3;
        for frame in frames {
            let lumas: Vec<f32> = frame.chunks(3).map(luma).collect();
            let mut mean = 0.0;
            for (i, pixel) in frame.chunks(3).enumerate() {
                let l = lumas[i];
                mean += l;
                squares += l * l;
                look.lit += (l > 0.2) as u8 as f32;
                look.chroma += (pixel.iter().max().unwrap() - pixel.iter().min().unwrap()) as f32 / 255.0;
                if i % width + 1 < width && i + width < lumas.len() {
                    look.detail += (l - lumas[i + 1]).abs() + (l - lumas[i + width]).abs();
                }
            }
            means.push(mean / pixels as f32);
        }
        let n = (frames.len() * pixels) as f32;
        look.light = means.iter().sum::<f32>() / frames.len() as f32;
        look.contrast = (squares / n - look.light * look.light).max(0.0).sqrt();
        look.lit /= n;
        look.chroma /= n;
        look.detail /= n;
        let channels = (3 * pixels) as f32;
        let step = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(a, b)| (*a as f32 - *b as f32).abs()).sum::<f32>() / 255.0 / channels;
        look.motion = frames.windows(2).map(|pair| step(&pair[0], &pair[1])).sum::<f32>() / (frames.len() - 1) as f32;
        let (mut on, mut back) = (0.0, 0.0);
        for three in frames.windows(3) {
            on += step(&three[0], &three[2]);
            back += three[0]
                .iter()
                .zip(&three[1])
                .zip(&three[2])
                .map(|((a, b), c)| (*a as f32 - 2.0 * *b as f32 + *c as f32).abs())
                .sum::<f32>()
                / 255.0
                / channels;
        }
        // a still picture neither shakes nor flows
        look.jitter = if on + back > 1e-3 * frames.len() as f32 { back / (on + back) } else { 0.0 };
        look.flicker = means.windows(2).map(|pair| (pair[1] - pair[0]).abs()).sum::<f32>() / (frames.len() - 1) as f32;
        look.print = print(frames);
        look.picture = crate::Picture::of(frames);
        look
    }
}

/// Coarse detail is measured on blocks this many pixels a side.
const COARSE: usize = 4;

/// `Look::print` of the strip: edge directions weighted by their strength, as shares, then fine
/// detail (neighbouring pixels) and coarse (neighbouring `COARSE` blocks), each scaled so busy
/// pictures come near 1.
fn print(frames: &[Vec<u8>]) -> [f32; FINGERPRINT] {
    let (width, height) = (PREVIEW_SIZE.0 as usize, PREVIEW_SIZE.1 as usize);
    let (mut directions, mut fine, mut coarse) = ([0.0_f32; 4], 0.0, 0.0);
    let (bw, bh) = (width / COARSE, height / COARSE);
    for frame in frames {
        let lumas: Vec<f32> = frame.chunks(3).map(luma).collect();
        for y in 0..height - 1 {
            for x in 0..width - 1 {
                let at = y * width + x;
                let (gx, gy) = (lumas[at + 1] - lumas[at], lumas[at + width] - lumas[at]);
                let strength = gx.abs() + gy.abs();
                fine += strength;
                if strength > 1e-3 {
                    // the edge runs across the gradient; four bins of 45 degrees, either way round the same
                    let angle = gy.atan2(gx).rem_euclid(std::f32::consts::PI);
                    directions[((angle / std::f32::consts::FRAC_PI_4 + 0.5) as usize) % 4] += strength;
                }
            }
        }
        let mut blocks = vec![0.0_f32; bw * bh];
        for (at, luma) in lumas.iter().enumerate() {
            let (x, y) = (at % width / COARSE, at / width / COARSE);
            if x < bw && y < bh {
                blocks[y * bw + x] += luma / (COARSE * COARSE) as f32;
            }
        }
        for y in 0..bh - 1 {
            for x in 0..bw - 1 {
                let at = y * bw + x;
                coarse += (blocks[at + 1] - blocks[at]).abs() + (blocks[at + bw] - blocks[at]).abs();
            }
        }
    }
    let total = directions.iter().sum::<f32>();
    let shares = directions.map(|bin| if total > 0.0 { bin / total } else { 0.0 });
    let n = frames.len().max(1) as f32;
    // a busy pattern's mean step is about 0.25 per pixel, and its blocks' about the same
    let fine = (fine / n / ((width - 1) * (height - 1)) as f32 * 4.0).min(1.0);
    let coarse = (coarse / n / ((bw - 1) * (bh - 1)) as f32 * 4.0).min(1.0);
    [shares[0], shares[1], shares[2], shares[3], fine, coarse]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(value: impl Fn(usize) -> u8) -> Vec<u8> {
        (0..PREVIEW_SIZE.0 as usize * PREVIEW_SIZE.1 as usize * 3).map(value).collect()
    }

    #[test]
    fn to_and_fro_is_jitter_and_moving_on_is_not() {
        let width = PREVIEW_SIZE.0 as usize;
        // a soft gradient sliding one way, and the same jumping between two places
        let on: Vec<Vec<u8>> = (0..8).map(|t| frame(|i| ((i / 3 % width + t * 4) / 2) as u8)).collect();
        let fro: Vec<Vec<u8>> = (0..8).map(|t| frame(|i| ((i / 3 % width + (t % 2) * 40) / 2) as u8)).collect();
        let still: Vec<Vec<u8>> = (0..8).map(|_| frame(|i| (i % 200) as u8)).collect();
        let (on, fro, still) = (Look::of(&on), Look::of(&fro), Look::of(&still));
        assert!(on.motion > 0.0 && fro.motion > 0.0);
        assert!(on.jitter < 0.2 && fro.jitter > 0.6, "{on:?} {fro:?}");
        assert_eq!((still.motion, still.jitter, still.flicker), (0.0, 0.0, 0.0));
        // black and white in turn: all flicker
        let flash: Vec<Vec<u8>> = (0..8).map(|t| frame(|_| if t % 2 == 0 { 0 } else { 255 })).collect();
        assert!(Look::of(&flash).flicker > 0.9);
    }

    #[test]
    fn stripes_across_and_up_have_prints_apart_and_a_shifted_copy_is_the_same() {
        let width = PREVIEW_SIZE.0 as usize;
        let up = |shift: usize| frame(move |i| if ((i / 3 % width + shift) / 6).is_multiple_of(2) { 0 } else { 255 });
        let across = frame(|i| if (i / 3 / width / 6).is_multiple_of(2) { 0 } else { 255 });
        let (up, shifted, across) = (Look::of(&vec![up(0); 3]), Look::of(&vec![up(3); 3]), Look::of(&vec![across; 3]));
        assert!(up.print_distance(&shifted) < 0.05, "{:?} {:?}", up.print, shifted.print);
        assert!(up.print_distance(&across) > 1.0, "{:?} {:?}", up.print, across.print);
    }
}
