//! Mipmaps made on the CPU, on the thread that decoded the picture: a photo or a model's image drawn
//! much smaller than it is would otherwise shimmer as it moves, reading one texel in many.
//! WebGPU has no call that makes them, and these pictures are decoded off the render thread anyway.

/// How many levels a picture of `size` has, its own included, down to 1 × 1.
pub(crate) fn levels((width, height): (u32, u32)) -> u32 {
    32 - width.max(height).max(1).leading_zeros()
}

/// RGBA `pixels` of `size` with every smaller level appended, each half the one before (rounded
/// down, at least 1), in the order `create_texture_with_data` takes for one layer. A texel is the
/// mean of the 2 × 2 above it weighted by alpha, so a see-through texel's colour never bleeds in.
/// `srgb` averages light rather than the stored values: for an `…Srgb` texture, whose sampler
/// filters in light too; the composition's own textures hold and filter the stored values.
pub(crate) fn with_levels(mut pixels: Vec<u8>, size: (u32, u32), srgb: bool) -> Vec<u8> {
    // tables, not a powf a channel: 31 ms to 6.5 for a 1024 sRGB image (release, M3 Pro)
    let light: [f32; 256] = std::array::from_fn(|stored| to_light(stored as u8, srgb));
    // a light goes back to the stored value whose light is nearest (the midpoints between
    // neighbours); the plain values just round, which the search would make twice as slow
    let bounds: [f32; 255] = std::array::from_fn(|at| (light[at] + light[at + 1]) / 2.0);
    let from_light = |value: f32| match srgb {
        true => bounds.partition_point(|bound| *bound < value) as u8,
        false => (value * 255.0).round() as u8,
    };
    let (mut width, mut height) = size;
    let mut start = 0;
    pixels.reserve(pixels.len() / 3 + 4 * levels(size) as usize);
    for _ in 1..levels(size) {
        let (half_width, half_height) = ((width / 2).max(1), (height / 2).max(1));
        for y in 0..half_height {
            for x in 0..half_width {
                let mut sum = [0.0f32; 4];
                let mut plain = [0.0f32; 3];
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let (sx, sy) = ((2 * x + dx).min(width - 1), (2 * y + dy).min(height - 1));
                    let at = start + 4 * (sy * width + sx) as usize;
                    let alpha = pixels[at + 3] as f32 / 255.0;
                    for channel in 0..3 {
                        let value = light[pixels[at + channel] as usize];
                        sum[channel] += value * alpha;
                        plain[channel] += value;
                    }
                    sum[3] += alpha;
                }
                for channel in 0..3 {
                    // all four see-through: their plain mean, so a later level weighting it by 0 stays sane
                    let value = if sum[3] > 0.0 { sum[channel] / sum[3] } else { plain[channel] / 4.0 };
                    pixels.push(from_light(value));
                }
                pixels.push((sum[3] / 4.0 * 255.0).round() as u8);
            }
        }
        start += 4 * (width * height) as usize;
        (width, height) = (half_width, half_height);
    }
    pixels
}

fn to_light(stored: u8, srgb: bool) -> f32 {
    let value = stored as f32 / 255.0;
    match srgb {
        false => value,
        true if value <= 0.04045 => value / 12.92,
        true => ((value + 0.055) / 1.055).powf(2.4),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_go_down_to_one_texel() {
        assert_eq!([levels((1, 1)), levels((2, 2)), levels((4096, 3000)), levels((5, 1))], [1, 2, 13, 3]);
    }

    #[test]
    fn each_level_is_the_alpha_weighted_mean_of_the_one_above() {
        // 3 × 2: red, see-through green, blue / red, red, white; the odd column is read twice
        let level0 = [[255, 0, 0, 255], [0, 255, 0, 0], [0, 0, 255, 255], [255, 0, 0, 255], [255, 0, 0, 255], [255, 255, 255, 255]];
        let all = with_levels(level0.concat(), (3, 2), false);
        // the green texel adds no colour, only its lack of alpha; then 1 × 1, alone in its level
        assert_eq!(&all[24..], &[255, 0, 0, 191]);
        let mut srgb = with_levels([[255, 255, 255, 255], [0, 0, 0, 255]].concat(), (2, 1), true);
        // half the light of white is stored as 188, not 128
        assert_eq!(srgb.split_off(8), [188, 188, 188, 255]);
    }
}
