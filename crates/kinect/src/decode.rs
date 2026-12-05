//! The per-frame depth pass, OpenK4A's openk4a_depth_decode_full (the pass its Metal kernels mirror):
//!
//! - unpack: the frame into nine tap planes, binned 2x2 where the mode bins in software;
//! - project: per frequency the three taps through the inverse phase matrix, rotated by the phase correction,
//!   to a unit phase vector and an amplitude (whose sum is the IR);
//! - filter: a 5x5 neighbourhood averages the phase vectors, weighted by how nearly they agree with the centre;
//! - conclude: the three phases de-aliased into a radial distance, the gates, the illuminator baseline,
//!   radial to Z.
//!
//! Plain multiplies and adds, never a fused multiply-add: OpenK4A turns floating-point contraction off and holds its CPU
//! and Metal passes to each other bit for bit, and so is this held to them. The per-pixel steps are small
//! functions a shader can follow.

use rayon::prelude::*;

use crate::frame::{self, Mode, TAP_COUNT};
use crate::model::*;

/// Three frequencies of (x, y, amplitude), together per pixel so the filter's neighbour reads are one place.
const PROJ_STRIDE: usize = 9;

/// Turns raw frames of one mode into depth and IR images, with tables built from the device's calibration.
pub struct Decoder {
    pub mode: Mode,
    /// None in passive IR, which has no depth.
    model: Option<Model>,
    /// The nine tap planes over the sensor's sub-image, then over the output grid (the same for a mode that
    /// does not bin in software).
    tap_sub: Vec<f32>,
    tap: Vec<f32>,
    saturated: Vec<bool>,
    /// Per pixel and frequency the phase's unit vector (x, y) and its amplitude, `PROJ_STRIDE` floats a pixel.
    proj: Vec<f32>,
    ir_amp: Vec<f32>,
    /// The decode's own threads, named (every thread of the app is, for crash reports), rather than rayon's global pool.
    pool: std::sync::Arc<rayon::ThreadPool>,
}

impl Decoder {
    /// Builds the tables for `mode` from the device's calibration block (NV tag 2) and its calibration
    /// document (the JSON the depth processor's READ_CALIBRATION_DATA hands over).
    pub fn new(mode: Mode, block: &[u8], calibration_json: &str) -> Result<Decoder, String> {
        let (width, height) = mode.size();
        let pixels = width * height;
        let model = if mode.has_depth() { Some(Model::new(mode, block, calibration_json)?) } else { None };
        let sub = |n: usize| if mode.has_depth() { vec![0.0; n] } else { Vec::new() };
        let pool = rayon::ThreadPoolBuilder::new()
            .thread_name(|i| format!("kinect decode {i}"))
            .build()
            .map_err(|e| format!("the depth decode's threads: {e}"))?;
        Ok(Decoder {
            pool: std::sync::Arc::new(pool),
            mode,
            model,
            tap_sub: sub(TAP_COUNT * mode.sub_pixels()),
            tap: if mode.binning() == 1 { Vec::new() } else { sub(TAP_COUNT * pixels) },
            saturated: vec![false; pixels],
            proj: sub(PROJ_STRIDE * pixels),
            ir_amp: sub(pixels),
        })
    }

    /// Decodes one raw frame into `depth` (millimetres along Z, 0 = no reading) and `ir`, both `mode.size()`.
    /// Frames are to be handed in the order they came: the decoder follows the sensor's temperature across them.
    pub fn decode(&mut self, raw: &[u8], depth: &mut [u16], ir: &mut [u16]) -> Result<(), String> {
        let pool = self.pool.clone();
        pool.install(|| self.decode_on_pool(raw, depth, ir))
    }

    /// Each pixel's ray (`Model::rays`: x / z and y / z, NaN where none), to turn its depth into a point;
    /// None in passive IR.
    pub fn rays(&self) -> Option<&[[f32; 2]]> {
        self.model.as_ref().map(|model| model.rays.as_slice())
    }

    /// What a GPU decode of this mode needs that stays the same frame to frame; None for a mode the shader
    /// does not decode (`gpu::decodes`).
    pub fn gpu_tables(&self) -> Option<crate::gpu::Tables> {
        let model = self.model.as_ref()?;
        crate::gpu::decodes(self.mode).then(|| crate::gpu::tables(self.mode, model))
    }

    /// Follows one frame's temperatures as `decode` does, without decoding it, for a GPU decode of it, which
    /// takes what this returns. Frames go through here in the order they came, every one of them.
    pub fn follow(&mut self, raw: &[u8]) -> Result<crate::gpu::FrameParams, String> {
        if raw.len() != self.mode.frame_bytes() {
            return Err(format!("the frame is {} bytes, not the {} of {:?}", raw.len(), self.mode.frame_bytes(), self.mode));
        }
        let model = self.model.as_mut().ok_or("passive IR has no depth")?;
        model.track_temperature(frame::frame_info(raw));
        Ok(crate::gpu::frame_params(self.mode, model))
    }

    fn decode_on_pool(&mut self, raw: &[u8], depth: &mut [u16], ir: &mut [u16]) -> Result<(), String> {
        let (width, height) = self.mode.size();
        if depth.len() != width * height || ir.len() != width * height {
            return Err(format!("the images are not {width} x {height}"));
        }
        if raw.len() != self.mode.frame_bytes() {
            return Err(format!("the frame is {} bytes, not the {} of {:?}", raw.len(), self.mode.frame_bytes(), self.mode));
        }
        let Some(model) = &mut self.model else {
            depth.fill(0);
            frame::decode_passive(raw, ir);
            return Ok(());
        };
        model.track_temperature(frame::frame_info(raw));
        frame::unpack_taps(self.mode, raw, &mut self.tap_sub);
        let taps = if model.binning == 1 {
            mark_saturated(&self.tap_sub, &mut self.saturated);
            &self.tap_sub
        } else {
            bin(model, &self.tap_sub, &mut self.tap, &mut self.saturated);
            &self.tap
        };
        project(model, taps, &mut self.proj, &mut self.ir_amp);
        for (out, amplitude) in ir.iter_mut().zip(&self.ir_amp) {
            let value = amplitude * model.ir_scale;
            *out = if value >= 32767.0 { 32767 } else { (value + 0.5) as u16 };
        }
        let (model, proj, saturated) = (&*model, &self.proj, &self.saturated);
        depth.par_chunks_mut(width).enumerate().for_each(|(row, line)| {
            for (column, out) in line.iter_mut().enumerate() {
                let pixel = row * width + column;
                let (phase, amplitude) = filter(model, proj, row, column);
                *out = conclude(model, pixel, saturated[pixel], phase, amplitude);
            }
        });
        Ok(())
    }
}

/// A pixel any of whose nine taps carried the sensor's saturation code is not measured.
fn mark_saturated(taps: &[f32], saturated: &mut [bool]) {
    let pixels = saturated.len();
    saturated.par_iter_mut().enumerate().for_each(|(pixel, flag)| {
        *flag = (0..TAP_COUNT).any(|t| frame::is_saturated(taps[t * pixels + pixel]));
    });
}

/// Sums each 2x2 block of the sub-image's planes into the output grid. A companded value is a whole number
/// below 2^17, so its quarter and the sum of four are exact in single precision.
fn bin(model: &Model, tap_sub: &[f32], tap: &mut [f32], saturated: &mut [bool]) {
    let (width, binning) = (model.width, model.binning);
    let pixels = model.pixels();
    let sub_pixels = pixels * binning * binning;
    let sub_width = width * binning;
    let quarter = 1.0 / (binning * binning) as f32;
    saturated.fill(false);
    for t in 0..TAP_COUNT {
        let source = &tap_sub[t * sub_pixels..];
        for row in 0..model.height {
            for column in 0..width {
                let mut total = 0.0f32;
                for dy in 0..binning {
                    for dx in 0..binning {
                        let sub = source[(row * binning + dy) * sub_width + column * binning + dx];
                        saturated[row * width + column] |= frame::is_saturated(sub);
                        total += sub;
                    }
                }
                tap[t * pixels + row * width + column] = total * quarter;
            }
        }
    }
}

/// Per frequency the three taps through the inverse phase matrix and the phase correction's rotation, into
/// the unit phase vector and its amplitude; and the IR as the sum of the three groups' demodulated amplitudes.
fn project(model: &Model, taps: &[f32], proj: &mut [f32], ir_amp: &mut [f32]) {
    let pixels = model.pixels();
    proj.par_chunks_mut(PROJ_STRIDE).zip(ir_amp.par_iter_mut()).enumerate().for_each(|(pixel, (out, ir))| {
        // the three amplitudes are summed in frequency order, as the reference's three sweeps add them
        *ir = 0.0;
        for f in 0..3 {
            let tap = |k: usize| taps[(f * 3 + k) * pixels + pixel];
            let (a, b, c) = (tap(0), tap(1), tap(2));
            let [r0, r1, r2] = INVERSE_R[f];
            let [i0, i1, i2] = INVERSE_I[f];
            let real = r0 * a + r1 * b + r2 * c;
            let imaginary = i0 * a + i1 * b + i2 * c;
            let at = (f * pixels + pixel) * 2;
            let (cosine, sine) = (model.rotate[at], model.rotate[at + 1]);
            // the reference takes the length after the rotation, and this is held to it to the last bit
            let x = real * cosine - imaginary * sine;
            let y = real * sine + imaginary * cosine;
            let magnitude = (x * x + y * y).sqrt();
            let inverse = if magnitude > 0.0 { 1.0 / magnitude } else { 0.0 };
            out[f * 3..f * 3 + 3].copy_from_slice(&[x * inverse, y * inverse, magnitude]);

            // the engine's three-phase demodulation as a quadratic form: (4/9)(a² + b² + c² - ab - ac - bc)
            let squared = a * a + b * b + c * c - a * b - a * c - b * c;
            *ir += (2.0 / 3.0) * squared.max(0.0).sqrt();
        }
    });
}

/// The 5x5 neighbourhood of one pixel, per frequency: neighbours' phase vectors (times their amplitude, so
/// bright ones count more and incoherent noise cancels) weighted by how nearly their phase agrees with the
/// centre's. A centre too dim for a phase of its own averages without the weighting. Returns the phase in
/// turns and the mean vector's length per frequency.
fn filter(model: &Model, proj: &[f32], row: usize, column: usize) -> ([f32; 3], [f32; 3]) {
    let (width, height) = (model.width, model.height);
    let pixel = row * width + column;
    let rows = row.saturating_sub(2)..=(row + 2).min(height - 1);
    let columns = column.saturating_sub(2)..=(column + 2).min(width - 1);
    let mut phase = [0.0f32; 3];
    let mut amplitude = [0.0f32; 3];
    for f in 0..3 {
        // a pixel's unit phase vector and amplitude for this frequency
        let at = |pixel: usize| {
            let p = &proj[pixel * PROJ_STRIDE + f * 3..];
            (p[0], p[1], p[2])
        };
        let (cx, cy, magnitude) = at(pixel);
        let (mut sum_x, mut sum_y, mut sum_weight) = (0.0f32, 0.0f32, 0.0f32);
        if magnitude > 0.0 {
            let dim = magnitude <= CENTER_LOW_AB_THRESHOLD;
            for other_row in rows.clone() {
                for other in other_row * width + columns.start()..=other_row * width + columns.end() {
                    let (other_x, other_y, other_magnitude) = at(other);
                    if other_magnitude <= 0.0 {
                        continue;
                    }
                    let weight = if dim {
                        1.0
                    } else {
                        let cosine = cx * other_x + cy * other_y;
                        let lookup = ((cosine + 1.0) * model.weight_scale) as i32;
                        model.weight_table[lookup.clamp(0, WEIGHT_ENTRIES as i32 - 1) as usize]
                    };
                    sum_x += weight * other_x * other_magnitude;
                    sum_y += weight * other_y * other_magnitude;
                    sum_weight += weight;
                }
            }
        }
        if sum_weight > 0.0 {
            phase[f] = atan2_turns(sum_y, sum_x);
            amplitude[f] = (sum_x * sum_x + sum_y * sum_y).sqrt() / sum_weight;
        } else {
            amplitude[f] = magnitude;
        }
    }
    (phase, amplitude)
}

/// From the three phases and amplitudes to the output: the de-alias table, the radial distance, the
/// confidence and the gates, the illuminator baseline, radial to Z. 0 = no reading.
fn conclude(model: &Model, pixel: usize, saturated: bool, phase: [f32; 3], amplitude: [f32; 3]) -> u16 {
    if saturated || model.mask.as_ref().is_some_and(|mask| mask[pixel] == 0) {
        return 0;
    }
    let coarse: [f32; 2] = std::array::from_fn(|k| C_T[k][0] * phase[0] + C_T[k][1] * phase[1] + C_T[k][2] * phase[2]);
    let index = ((round_half_even(coarse[1]) - R_OFFSET[1]) * R_SCALE[0] + (round_half_even(coarse[0]) - R_OFFSET[0])) as i32;
    if !(0..DEALIAS_ENTRIES as i32).contains(&index) {
        return 0;
    }
    let wraps = &LUT[index as usize * 3..index as usize * 3 + 3];
    let de_aliased: [f32; 3] = std::array::from_fn(|k| phase[k] + wraps[k]);
    // summed from zero in frequency order, as the reference does
    let dot = |weights: [f32; 3]| weights.iter().zip(de_aliased).fold(0.0f32, |sum, (w, d)| sum + w * d);
    let radial = dot(model.alpha);
    let along = dot(model.c_m);
    let confidence = de_aliased.iter().zip(model.c_md).fold(0.0f32, |sum, (d, c)| {
        let residual = d - along * c;
        sum + residual * residual
    });
    let (mut lowest, mut highest, mut amplitude_sum) = (amplitude[0], amplitude[0], 0.0f32);
    for a in amplitude {
        lowest = if a < lowest { a } else { lowest };
        highest = if a > highest { a } else { highest };
        amplitude_sum += a;
    }
    let spread = if highest > 0.0 { (highest - lowest) / highest } else { 1.0 };
    amplitude_sum *= AB_MULTIPLIER;
    let valid = wraps[0] != INVALID_LUT_ENTRY
        && confidence <= MAX_CONF_SQ
        && (RADIAL_MIN..=RADIAL_MAX).contains(&radial)
        && spread <= AB_RATIO_THRESHOLD
        && lowest > AB_MIN_FREQ_THRESHOLD
        && amplitude_sum > AB_SUM_THRESHOLD
        && amplitude_sum * radial * radial >= model.reflectivity_min_threshold;
    if !valid {
        return 0;
    }

    let mut z = radial;
    if let Some(ls_half_dot) = &model.ls_half_dot {
        // the round trip from the illuminator to the sensor's own distance
        let k = 65535.0 * OUTPUT_SCALE;
        let p = radial * k;
        let denominator = p - ls_half_dot[pixel];
        if denominator > 0.0 {
            z = ((p * p - model.ls_quarter_sq) / denominator) / k;
        }
    }
    z += model.fitted_residual_units;
    z *= model.radial_to_z[pixel] as f32 / 65535.0;
    (z * 65535.0 * OUTPUT_SCALE + 0.5) as u16
}

/// The odd minimax polynomial for atan on [0, 1], highest power first, as OpenK4A writes it.
#[allow(clippy::excessive_precision)]
pub(crate) const ATAN_TERMS: [f32; 6] = [-0.01172120, 0.05265332, -0.11643287, 0.19354346, -0.33262347, 0.99997726];
/// Radians to turns.
pub(crate) const TURNS_PER_RADIAN: f32 = std::f32::consts::FRAC_1_PI / 2.0;

/// atan2 as a fraction of a turn, 0..1: a six-term odd minimax polynomial for atan on [0, 1] with the quadrant
/// by hand, good to about 1e-7 of a turn (a micron at the longest frequency).
fn atan2_turns(y: f32, x: f32) -> f32 {
    if x == 0.0 && y == 0.0 {
        return 0.0;
    }
    let (ax, ay) = (x.abs(), y.abs());
    let ratio = if ax > ay { ay / ax } else { ax / ay };
    let ratio2 = ratio * ratio;
    let mut angle = ATAN_TERMS[0];
    for term in &ATAN_TERMS[1..] {
        angle = angle * ratio2 + term;
    }
    angle *= ratio;
    angle *= TURNS_PER_RADIAN;
    if ay > ax {
        angle = 0.25 - angle;
    }
    if x < 0.0 {
        angle = 0.5 - angle;
    }
    if y < 0.0 {
        angle = -angle;
    }
    if angle < 0.0 { angle + 1.0 } else { angle }
}

/// Round to nearest, ties to even, as the engine's own round does.
fn round_half_even(value: f32) -> f32 {
    let floor = value.floor();
    let fraction = value - floor;
    if fraction > 0.5 {
        floor + 1.0
    } else if fraction < 0.5 || floor % 2.0 == 0.0 {
        floor
    } else {
        floor + 1.0
    }
}

#[cfg(test)]
mod tests;
