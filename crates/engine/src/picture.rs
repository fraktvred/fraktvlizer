//! What a look shows, as a viewer would describe it: how
//! much is black, its key, how many colours and how far apart, at what scale its detail sits, how
//! symmetric it is and whether it gathers in the middle. Part of every `Look`, from the same frames.

use crate::PREVIEW_SIZE;

/// Each about 0..1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Picture {
    /// The share of the frame that is black or nearly: room the look leaves empty.
    pub black: f32,
    /// The middle brightness, and the brightness only the brightest twentieth passes: the key.
    pub median: f32,
    pub bright: f32,
    /// The share in the middle tones: low for a two-tone look, high for a soft one.
    pub midtones: f32,
    /// The share of pixels with a colour, and how many hues (of 12) hold a fair part of them.
    pub colourful: f32,
    pub hues: f32,
    /// How far apart the hues lie: 0 for one, towards 1 for colours all round the wheel.
    pub hue_spread: f32,
    /// Of the brightness steps 1, 4 and 16 pixels apart, the share at 1 and at 16: fine against coarse.
    pub fine: f32,
    pub coarse: f32,
    /// How alike the sharp edges are to their mirror left to right, and top to bottom (-1..1; 0
    /// without sharp edges, so a soft blob in the middle is not a kaleidoscope).
    pub mirror_across: f32,
    pub mirror_up: f32,
    /// The same for the sharp edges turned about the middle by a half, third, quarter or sixth: the best.
    pub turn: f32,
    /// The middle's brightness against the outside's: 0.5 even, towards 1 gathered in the middle.
    pub centre: f32,
}

impl Picture {
    /// Names and values, in one order, for tables and the judge's cache.
    pub fn values(&self) -> [(&'static str, f32); 13] {
        [
            ("black", self.black),
            ("median", self.median),
            ("bright", self.bright),
            ("midtones", self.midtones),
            ("colourful", self.colourful),
            ("hues", self.hues),
            ("hue spread", self.hue_spread),
            ("fine", self.fine),
            ("coarse", self.coarse),
            ("mirror across", self.mirror_across),
            ("mirror up", self.mirror_up),
            ("turn", self.turn),
            ("centre", self.centre),
        ]
    }
}

/// Darker than this is black.
const BLACK: f32 = 0.06;
/// A pixel this far from grey (largest less smallest channel) has a colour.
const COLOURED: f32 = 0.15;
/// A hue bin holding this share of the coloured pixels counts as one of the look's hues.
const HUE_SHARE: f32 = 0.08;
/// A centred brightness step at least this big is a sharp edge; symmetry is measured on sharp edges
/// alone, so a soft gradient (a blob in the middle, a glow) has none. A guess: a soft blob's steps
/// are about 0.02, a line's well over 0.3.
const SHARP: f32 = 0.1;
/// Of the strip's frames, every this many are measured.
const EVERY_FRAME: usize = 4;

fn luma(pixel: &[u8]) -> f32 {
    (0.2126 * pixel[0] as f32 + 0.7152 * pixel[1] as f32 + 0.0722 * pixel[2] as f32) / 255.0
}

/// The hue of an RGB pixel, 0..1 round the wheel, and its colour (largest less smallest channel).
fn hue(pixel: &[u8]) -> (f32, f32) {
    let [r, g, b] = [pixel[0], pixel[1], pixel[2]].map(|channel| channel as f32 / 255.0);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let colour = most - least;
    if colour <= 0.0 {
        return (0.0, 0.0);
    }
    let sixth = if most == r {
        ((g - b) / colour).rem_euclid(6.0)
    } else if most == g {
        (b - r) / colour + 2.0
    } else {
        (r - g) / colour + 4.0
    };
    (sixth / 6.0, colour)
}

/// Pearson's correlation of two equally long lists; 0 where either is flat.
fn correlation(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len() as f32;
    let (ma, mb) = (a.iter().sum::<f32>() / n, b.iter().sum::<f32>() / n);
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (a, b) in a.iter().zip(b) {
        (ab, aa, bb) = (ab + (a - ma) * (b - mb), aa + (a - ma).powi(2), bb + (b - mb).powi(2));
    }
    if aa < 1e-9 || bb < 1e-9 { 0.0 } else { ab / (aa * bb).sqrt() }
}

impl Picture {
    /// The measure of RGB frames of `PREVIEW_SIZE`, averaged over every `EVERY_FRAME`th.
    pub fn of(frames: &[Vec<u8>]) -> Picture {
        let chosen: Vec<&Vec<u8>> = frames.iter().step_by(EVERY_FRAME).collect();
        let mut sum = [0.0f32; 13];
        for frame in &chosen {
            Picture::of_frame(frame).values().iter().zip(sum.iter_mut()).for_each(|((_, value), sum)| *sum += value);
        }
        let [black, median, bright, midtones, colourful, hues, hue_spread, fine, coarse, mirror_across, mirror_up, turn, centre] =
            sum.map(|sum| sum / chosen.len() as f32);
        Picture { black, median, bright, midtones, colourful, hues, hue_spread, fine, coarse, mirror_across, mirror_up, turn, centre }
    }

    fn of_frame(frame: &[u8]) -> Picture {
        let (width, height) = (PREVIEW_SIZE.0 as usize, PREVIEW_SIZE.1 as usize);
        let lumas: Vec<f32> = frame.chunks(3).map(luma).collect();
        let n = lumas.len() as f32;
        let mut sorted = lumas.clone();
        sorted.sort_by(f32::total_cmp);
        let mut picture = Picture {
            black: lumas.iter().filter(|luma| **luma < BLACK).count() as f32 / n,
            median: sorted[sorted.len() / 2],
            bright: sorted[sorted.len() * 19 / 20],
            midtones: lumas.iter().filter(|luma| (0.25..0.75).contains(*luma)).count() as f32 / n,
            ..Picture::default()
        };
        // colour: which of 12 hue bins the coloured pixels fall in, and how far round the wheel they spread
        let (mut bins, mut coloured, mut pull) = ([0usize; 12], 0usize, (0.0f32, 0.0f32));
        for pixel in frame.chunks(3) {
            let (hue, colour) = hue(pixel);
            if colour >= COLOURED {
                bins[((hue * 12.0) as usize).min(11)] += 1;
                coloured += 1;
                let angle = hue * std::f32::consts::TAU;
                pull = (pull.0 + angle.cos(), pull.1 + angle.sin());
            }
        }
        picture.colourful = coloured as f32 / n;
        if coloured > 0 {
            picture.hues = bins.iter().filter(|count| **count as f32 >= HUE_SHARE * coloured as f32).count() as f32 / 12.0;
            picture.hue_spread = 1.0 - pull.0.hypot(pull.1) / coloured as f32;
        }
        // detail by scale: brightness steps 1, 4 and 16 pixels apart, across and up
        let step = |apart: usize| {
            let mut total = 0.0;
            for y in 0..height - apart {
                for x in 0..width - apart {
                    let at = y * width + x;
                    total += (lumas[at] - lumas[at + apart]).abs() + (lumas[at] - lumas[at + apart * width]).abs();
                }
            }
            total / ((width - apart) * (height - apart)) as f32
        };
        let scales = [step(1), step(4), step(16)];
        let all: f32 = scales.iter().sum();
        if all > 1e-6 {
            (picture.fine, picture.coarse) = (scales[0] / all, scales[2] / all);
        }
        // symmetry on the edges, not the brightness: a soft blob is round but no kaleidoscope
        let edges: Vec<f32> = (0..lumas.len())
            .map(|at| {
                // centred, so an edge mirrors onto an edge (a step to the next pixel lands half a pixel off)
                let (x, y) = (at % width, at / width);
                let across = if x > 0 && x + 1 < width { (lumas[at + 1] - lumas[at - 1]).abs() } else { 0.0 };
                let up = if y > 0 && y + 1 < height { (lumas[at + width] - lumas[at - width]).abs() } else { 0.0 };
                let edge = across + up;
                if edge >= SHARP { edge } else { 0.0 }
            })
            .collect();
        let flipped =
            |at: &dyn Fn(usize, usize) -> usize| -> Vec<f32> { (0..edges.len()).map(|i| edges[at(i % width, i / width)]).collect() };
        picture.mirror_across = correlation(&edges, &flipped(&|x, y| y * width + (width - 1 - x)));
        picture.mirror_up = correlation(&edges, &flipped(&|x, y| (height - 1 - y) * width + x));
        // turned about the middle, inside the circle the frame holds whole
        let (middle_x, middle_y, radius) = (width as f32 / 2.0, height as f32 / 2.0, height as f32 / 2.0 - 1.0);
        let inside: Vec<(f32, f32, usize)> = (0..edges.len())
            .step_by(2)
            .filter_map(|at| {
                let (x, y) = ((at % width) as f32 + 0.5 - middle_x, (at / width) as f32 + 0.5 - middle_y);
                (x.hypot(y) < radius).then_some((x, y, at))
            })
            .collect();
        let here: Vec<f32> = inside.iter().map(|(.., at)| edges[*at]).collect();
        let turned = |parts: f32| {
            let (sin, cos) = (std::f32::consts::TAU / parts).sin_cos();
            let there: Vec<f32> = inside
                .iter()
                .map(|(x, y, _)| {
                    let (tx, ty) = (cos * x - sin * y + middle_x, sin * x + cos * y + middle_y);
                    edges[(ty as usize).min(height - 1) * width + (tx as usize).min(width - 1)]
                })
                .collect();
            correlation(&here, &there)
        };
        picture.turn = [2.0, 3.0, 4.0, 6.0].map(turned).into_iter().fold(f32::MIN, f32::max);
        // the middle's light against the outside's
        let (mut middle, mut middle_count, mut outside, mut outside_count) = (0.0, 0, 0.0, 0);
        for (at, luma) in lumas.iter().enumerate() {
            let distance = ((at % width) as f32 + 0.5 - middle_x).hypot((at / width) as f32 + 0.5 - middle_y);
            if distance < height as f32 / 4.0 {
                (middle, middle_count) = (middle + luma, middle_count + 1);
            } else if distance > height as f32 / 3.0 {
                (outside, outside_count) = (outside + luma, outside_count + 1);
            }
        }
        let (middle, outside) = (middle / middle_count.max(1) as f32, outside / outside_count.max(1) as f32);
        picture.centre = if middle + outside > 1e-6 { middle / (middle + outside) } else { 0.5 };
        picture
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One frame of `PREVIEW_SIZE` drawn by `pixel(x, y)` (about the middle) as RGB.
    fn frame(pixel: impl Fn(f32, f32) -> [f32; 3]) -> Vec<Vec<u8>> {
        let (width, height) = (PREVIEW_SIZE.0 as usize, PREVIEW_SIZE.1 as usize);
        let one: Vec<u8> = (0..width * height)
            .flat_map(|i| {
                let (x, y) = ((i % width) as f32 + 0.5 - width as f32 / 2.0, (i / width) as f32 + 0.5 - height as f32 / 2.0);
                pixel(x, y).map(|channel| (channel.clamp(0.0, 1.0) * 255.0) as u8)
            })
            .collect();
        vec![one]
    }

    fn grey(value: f32) -> [f32; 3] {
        [value; 3]
    }

    #[test]
    fn a_black_frame_is_all_room() {
        let black = Picture::of(&frame(|_, _| grey(0.0)));
        assert_eq!((black.black, black.median, black.colourful, black.turn), (1.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn a_mirrored_picture_is_symmetric_and_a_lopsided_one_is_not() {
        // sharp lines placed alike either side of the middle, and the same lines on one side only
        let lines = |x: f32, y: f32| grey(if (x.abs() * 0.31).sin() * (y * 0.23).cos() > 0.6 { 1.0 } else { 0.0 });
        let mirrored = Picture::of(&frame(lines));
        let lopsided = Picture::of(&frame(|x, y| if x > 0.0 { lines(x, y) } else { lines(x + 37.0, y * 1.7) }));
        assert!(mirrored.mirror_across > 0.8, "{mirrored:?}");
        assert!(lopsided.mirror_across < 0.3, "{lopsided:?}");
    }

    #[test]
    fn a_kaleidoscope_turns_and_a_soft_blob_hardly_counts() {
        // six arms of sharp lines round the middle
        let kaleido = Picture::of(&frame(|x, y| {
            let (angle, radius) = (y.atan2(x), x.hypot(y));
            grey(if (6.0 * angle).cos() * (radius * 0.2).sin() > 0.5 { 1.0 } else { 0.0 })
        }));
        let blob = Picture::of(&frame(|x, y| grey((1.0 - x.hypot(y) / 90.0).max(0.0))));
        assert!(kaleido.turn > 0.7, "{kaleido:?}");
        assert!(blob.turn < 0.1, "{blob:?}");
        assert!(blob.centre > 0.8, "a blob gathers in the middle: {blob:?}");
    }

    #[test]
    fn colours_are_counted_and_spread() {
        let red = Picture::of(&frame(|_, _| [1.0, 0.1, 0.1]));
        let wheel = Picture::of(&frame(|x, _| {
            let sixth = ((x + 160.0) / 320.0 * 6.0) as usize;
            [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.0, 1.0, 1.0], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0]][sixth.min(5)]
        }));
        assert!(red.colourful > 0.99 && red.hues * 12.0 == 1.0 && red.hue_spread < 0.01, "{red:?}");
        assert!(wheel.hues * 12.0 >= 6.0 && wheel.hue_spread > 0.9, "{wheel:?}");
    }

    #[test]
    fn fine_stripes_are_fine_and_broad_bands_coarse() {
        let fine = Picture::of(&frame(|x, _| grey(if (x as i32).rem_euclid(2) == 0 { 1.0 } else { 0.0 })));
        let broad = Picture::of(&frame(|x, _| grey(0.5 + 0.5 * (x * 0.05).sin())));
        assert!(fine.fine > broad.fine && broad.coarse > fine.coarse, "{fine:?} {broad:?}");
    }
}
