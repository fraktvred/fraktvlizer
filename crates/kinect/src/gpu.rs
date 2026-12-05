//! The per-frame decode of `decode.rs` as two WGSL compute passes, for a caller that owns a GPU (the engine):
//!
//! - `project`: one invocation a pixel unpacks its nine taps from the raw frame, marks saturation, and writes
//!   each frequency's unit phase vector and amplitude (`proj`) and the IR;
//! - `conclude`: the 5x5 filter over `proj`, the de-alias, the gates and radial to Z, into the depth in
//!   millimetres (0 = no reading).
//!
//! The temperature tracking stays on the CPU (`Decoder::follow`, every frame in order): it hands over each
//! frame's uniform and, when the sensor has warmed enough, a new rotation table. The tables, the constants and
//! the uniform are written here, beside the CPU code they mirror; the engine only makes the buffers.
//!
//! Held to the CPU decode by the engine's parity test, not bit for bit: WGSL cannot forbid fused multiply-adds,
//! and a GPU's square root and division need not round as the CPU's do, so a pixel on a gate's edge can fall
//! either side of it.

use std::sync::Arc;

use crate::decode::{ATAN_TERMS, TURNS_PER_RADIAN};
use crate::frame::{HEADER_BYTES, Mode, PIXELS_PER_GROUP};
use crate::model::*;

/// Floats a pixel in the `proj` buffer: three frequencies' (x, y, amplitude), then 1 where any tap saturated.
pub const PROJ_FLOATS: usize = 10;
/// Both passes run in 8 x 8 workgroups over the image.
pub const WORKGROUP_SIDE: u32 = 8;
/// The uniform's bytes: twenty four-byte fields, `Params` in the shader.
pub const UNIFORM_BYTES: usize = 80;

/// Whether the shader decodes `mode`: the modes that pack their taps twelve bits a field and do not bin in
/// software. shortcut: wide unbinned (column sums of byte codes) and narrow binned (2x2 sums) decode on the
/// CPU; port them when a Depth clip offers them.
pub fn decodes(mode: Mode) -> bool {
    mode.has_depth() && mode.binning() == 1 && !mode.byte_coded()
}

/// What stays the same for one mode on one camera.
pub struct Tables {
    pub mode: Mode,
    /// Per pixel: its radial-to-Z factor, u.L / 2 of the illuminator baseline, 1 inside the field of
    /// illumination (else 0), and 0. The `per_pixel` buffer.
    pub per_pixel: Vec<[f32; 4]>,
    /// The filter's weights, then the de-alias table's three wrap counts an entry. The `lookup` buffer.
    pub lookup: Vec<f32>,
}

/// What one frame's decode needs beside its bytes.
#[derive(Clone)]
pub struct FrameParams {
    /// The `uniform` buffer.
    pub uniform: [u8; UNIFORM_BYTES],
    /// The phase correction, per frequency and pixel a cosine then a sine: the `rotate` buffer, to be
    /// uploaded again when `rotation_built` has moved.
    pub rotate: Arc<Vec<f32>>,
    pub rotation_built: u64,
}

pub(crate) fn tables(mode: Mode, model: &Model) -> Tables {
    let per_pixel = (0..model.pixels())
        .map(|pixel| {
            [
                // as the CPU's conclude divides it, so the factor is the same float
                model.radial_to_z[pixel] as f32 / 65535.0,
                model.ls_half_dot.as_ref().map_or(0.0, |half| half[pixel]),
                model.mask.as_ref().map_or(1.0, |mask| mask[pixel] as f32),
                0.0,
            ]
        })
        .collect();
    let lookup = model.weight_table.iter().chain(&LUT).copied().collect();
    Tables { mode, per_pixel, lookup }
}

/// The uniform as the shader's `Params` reads it, field by field.
pub(crate) fn frame_params(mode: Mode, model: &Model) -> FrameParams {
    let tap_groups = (mode.tap_stride() / PIXELS_PER_GROUP) as u32;
    let words: [u32; UNIFORM_BYTES / 4] = [
        model.width as u32,
        model.height as u32,
        tap_groups,
        model.ls_half_dot.is_some() as u32,
        model.weight_scale.to_bits(),
        model.reflectivity_min_threshold.to_bits(),
        model.ls_quarter_sq.to_bits(),
        model.fitted_residual_units.to_bits(),
        model.ir_scale.to_bits(),
        model.alpha[0].to_bits(),
        model.alpha[1].to_bits(),
        model.alpha[2].to_bits(),
        model.c_m[0].to_bits(),
        model.c_m[1].to_bits(),
        model.c_m[2].to_bits(),
        model.c_md[0].to_bits(),
        model.c_md[1].to_bits(),
        model.c_md[2].to_bits(),
        0,
        0,
    ];
    let mut uniform = [0u8; UNIFORM_BYTES];
    for (bytes, word) in uniform.as_chunks_mut::<4>().0.iter_mut().zip(words) {
        *bytes = word.to_le_bytes();
    }
    FrameParams { uniform, rotate: model.rotate.clone(), rotation_built: model.rotation_built }
}

/// The shader, its constants written in from the CPU decode's own.
pub fn shader() -> String {
    let float = |v: f32| format!("{v:?}f");
    let vector = |v: [f32; 3]| format!("vec3f({}, {}, {})", float(v[0]), float(v[1]), float(v[2]));
    let mut source = SHADER.to_string();
    let constants = [
        ("$HEADER_WORDS", format!("{}u", HEADER_BYTES / 4)),
        ("$PIXELS_PER_GROUP", format!("{PIXELS_PER_GROUP}u")),
        ("$PROJ_FLOATS", format!("{PROJ_FLOATS}u")),
        ("$WEIGHT_ENTRIES", format!("{WEIGHT_ENTRIES}")),
        ("$DEALIAS_ENTRIES", format!("{DEALIAS_ENTRIES}")),
        ("$INVERSE_R0", vector(INVERSE_R[0])),
        ("$INVERSE_R1", vector(INVERSE_R[1])),
        ("$INVERSE_R2", vector(INVERSE_R[2])),
        ("$INVERSE_I0", vector(INVERSE_I[0])),
        ("$INVERSE_I1", vector(INVERSE_I[1])),
        ("$INVERSE_I2", vector(INVERSE_I[2])),
        ("$TWO_THIRDS", float(2.0 / 3.0)),
        ("$CENTER_LOW_AB_THRESHOLD", float(CENTER_LOW_AB_THRESHOLD)),
        ("$C_T0", vector(C_T[0])),
        ("$C_T1", vector(C_T[1])),
        ("$R_OFFSET0", float(R_OFFSET[0])),
        ("$R_OFFSET1", float(R_OFFSET[1])),
        ("$R_SCALE0", float(R_SCALE[0])),
        ("$INVALID_LUT_ENTRY", float(INVALID_LUT_ENTRY)),
        ("$MAX_CONF_SQ", float(MAX_CONF_SQ)),
        ("$RADIAL_MIN", float(RADIAL_MIN)),
        ("$RADIAL_MAX", float(RADIAL_MAX)),
        ("$AB_RATIO_THRESHOLD", float(AB_RATIO_THRESHOLD)),
        ("$AB_MIN_FREQ_THRESHOLD", float(AB_MIN_FREQ_THRESHOLD)),
        ("$AB_SUM_THRESHOLD", float(AB_SUM_THRESHOLD)),
        ("$AB_MULTIPLIER", float(AB_MULTIPLIER)),
        ("$OUTPUT_SCALE", float(OUTPUT_SCALE)),
        ("$TURNS_PER_RADIAN", float(TURNS_PER_RADIAN)),
        ("$ATAN0", float(ATAN_TERMS[0])),
        ("$ATAN1", float(ATAN_TERMS[1])),
        ("$ATAN2", float(ATAN_TERMS[2])),
        ("$ATAN3", float(ATAN_TERMS[3])),
        ("$ATAN4", float(ATAN_TERMS[4])),
        ("$ATAN5", float(ATAN_TERMS[5])),
    ];
    // longest names first, so $INVERSE_R1 is never read as $INVERSE_R plus a 1
    let mut constants = constants.to_vec();
    constants.sort_by_key(|(name, _)| std::cmp::Reverse(name.len()));
    for (name, value) in constants {
        source = source.replace(name, &value);
    }
    source
}

/// Each step follows its function in `decode.rs` (and `frame.rs` for the unpacking), in the same order of
/// operations, so the two stay comparable line by line.
const SHADER: &str = r"
struct Params {
    width: u32, height: u32, tap_groups: u32, has_light: u32,
    weight_scale: f32, reflectivity_min: f32, ls_quarter_sq: f32, fitted_residual: f32,
    ir_scale: f32, alpha0: f32, alpha1: f32, alpha2: f32,
    c_m0: f32, c_m1: f32, c_m2: f32, c_md0: f32,
    c_md1: f32, c_md2: f32, unused0: u32, unused1: u32,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<storage, read> raw: array<u32>;
@group(0) @binding(2) var<storage, read> rotate: array<f32>;
@group(0) @binding(3) var<storage, read> per_pixel: array<vec4f>;
@group(0) @binding(4) var<storage, read> lookup: array<f32>;
@group(0) @binding(5) var<storage, read_write> proj: array<f32>;
@group(0) @binding(6) var<storage, read_write> depth: array<u32>;
@group(0) @binding(7) var<storage, read_write> ir: array<u32>;

// Bytes past the frame's end read as zero, as frame.rs's unpack_taps.
fn raw_word(index: u32) -> u32 {
    if index < arrayLength(&raw) {
        return raw[index];
    }
    return 0u;
}

// group_fields: the top eight bits of five pixels, then their low nibbles.
fn field(tap: u32, pixel: u32) -> u32 {
    let word = $HEADER_WORDS + (tap * p.tap_groups + pixel / $PIXELS_PER_GROUP) * 2u;
    let low = raw_word(word);
    let high = raw_word(word + 1u);
    let i = pixel % $PIXELS_PER_GROUP;
    let top = select((low >> (8u * i)) & 0xFFu, high & 0xFFu, i == 4u);
    let nibbles = (high >> 8u) & 0xFFFFFu;
    return (top << 4u) | ((nibbles >> (4u * i)) & 0xFu);
}

// code_value of the field's low ten bits.
fn code_value(code: u32) -> f32 {
    if code < 256u {
        return f32(code);
    }
    let exponent = code >> 7u;
    let mantissa = 128u + 16u * ((code >> 4u) & 7u) + (code & 15u);
    return f32(min(mantissa << (exponent - 1u), 65535u));
}

// SIGNED_VALUE: bit 10 the sign.
fn tap(t: u32, pixel: u32) -> f32 {
    let bits = field(t, pixel) & 0x7FFu;
    let magnitude = code_value(bits & 0x3FFu);
    return select(magnitude, -magnitude, (bits & 0x400u) != 0u);
}

// is_saturated: the code 0x400, sign without magnitude.
fn saturated(t: u32, pixel: u32) -> bool {
    return (field(t, pixel) & 0x7FFu) == 0x400u;
}

// project, one frequency: writes its phase vector and amplitude, returns its share of the IR.
fn frequency(pixel: u32, pixels: u32, f: u32, r: vec3f, i: vec3f) -> f32 {
    let a = tap(f * 3u, pixel);
    let b = tap(f * 3u + 1u, pixel);
    let c = tap(f * 3u + 2u, pixel);
    let real = r.x * a + r.y * b + r.z * c;
    let imaginary = i.x * a + i.y * b + i.z * c;
    let at = (f * pixels + pixel) * 2u;
    let cosine = rotate[at];
    let sine = rotate[at + 1u];
    let x = real * cosine - imaginary * sine;
    let y = real * sine + imaginary * cosine;
    let magnitude = sqrt(x * x + y * y);
    let inverse = select(0.0, 1.0 / magnitude, magnitude > 0.0);
    let out = pixel * $PROJ_FLOATS + f * 3u;
    proj[out] = x * inverse;
    proj[out + 1u] = y * inverse;
    proj[out + 2u] = magnitude;
    let squared = a * a + b * b + c * c - a * b - a * c - b * c;
    return $TWO_THIRDS * sqrt(max(squared, 0.0));
}

@compute @workgroup_size(8, 8)
fn project(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= p.width || id.y >= p.height {
        return;
    }
    let pixels = p.width * p.height;
    let pixel = id.y * p.width + id.x;
    var any_saturated = false;
    for (var t = 0u; t < 9u; t++) {
        any_saturated = any_saturated || saturated(t, pixel);
    }
    proj[pixel * $PROJ_FLOATS + 9u] = select(0.0, 1.0, any_saturated);
    var amplitude = 0.0;
    amplitude += frequency(pixel, pixels, 0u, $INVERSE_R0, $INVERSE_I0);
    amplitude += frequency(pixel, pixels, 1u, $INVERSE_R1, $INVERSE_I1);
    amplitude += frequency(pixel, pixels, 2u, $INVERSE_R2, $INVERSE_I2);
    let value = amplitude * p.ir_scale;
    ir[pixel] = select(u32(value + 0.5), 32767u, value >= 32767.0);
}

fn atan2_turns(y: f32, x: f32) -> f32 {
    if x == 0.0 && y == 0.0 {
        return 0.0;
    }
    let ax = abs(x);
    let ay = abs(y);
    let ratio = select(ax / ay, ay / ax, ax > ay);
    let ratio2 = ratio * ratio;
    var angle = $ATAN0;
    angle = angle * ratio2 + $ATAN1;
    angle = angle * ratio2 + $ATAN2;
    angle = angle * ratio2 + $ATAN3;
    angle = angle * ratio2 + $ATAN4;
    angle = angle * ratio2 + $ATAN5;
    angle *= ratio;
    angle *= $TURNS_PER_RADIAN;
    if ay > ax {
        angle = 0.25 - angle;
    }
    if x < 0.0 {
        angle = 0.5 - angle;
    }
    if y < 0.0 {
        angle = -angle;
    }
    return select(angle, angle + 1.0, angle < 0.0);
}

fn round_half_even(value: f32) -> f32 {
    let lower = floor(value);
    let fraction = value - lower;
    if fraction > 0.5 {
        return lower + 1.0;
    }
    if fraction < 0.5 || lower % 2.0 == 0.0 {
        return lower;
    }
    return lower + 1.0;
}

fn proj_at(pixel: u32, f: u32) -> vec3f {
    let at = pixel * $PROJ_FLOATS + f * 3u;
    return vec3f(proj[at], proj[at + 1u], proj[at + 2u]);
}

@compute @workgroup_size(8, 8)
fn conclude(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= p.width || id.y >= p.height {
        return;
    }
    let pixel = id.y * p.width + id.x;
    let table = per_pixel[pixel];
    if proj[pixel * $PROJ_FLOATS + 9u] > 0.5 || table.z == 0.0 {
        depth[pixel] = 0u;
        return;
    }

    // filter
    var phase = vec3f(0.0);
    var amplitude = vec3f(0.0);
    let first_row = max(id.y, 2u) - 2u;
    let last_row = min(id.y + 2u, p.height - 1u);
    let first_column = max(id.x, 2u) - 2u;
    let last_column = min(id.x + 2u, p.width - 1u);
    for (var f = 0u; f < 3u; f++) {
        let centre = proj_at(pixel, f);
        var sum_x = 0.0;
        var sum_y = 0.0;
        var sum_weight = 0.0;
        if centre.z > 0.0 {
            let dim = centre.z <= $CENTER_LOW_AB_THRESHOLD;
            for (var row = first_row; row <= last_row; row++) {
                for (var column = first_column; column <= last_column; column++) {
                    let other = proj_at(row * p.width + column, f);
                    if other.z <= 0.0 {
                        continue;
                    }
                    var weight = 1.0;
                    if !dim {
                        let cosine = centre.x * other.x + centre.y * other.y;
                        let index = clamp(i32((cosine + 1.0) * p.weight_scale), 0, $WEIGHT_ENTRIES - 1);
                        weight = lookup[index];
                    }
                    sum_x += weight * other.x * other.z;
                    sum_y += weight * other.y * other.z;
                    sum_weight += weight;
                }
            }
        }
        if sum_weight > 0.0 {
            phase[f] = atan2_turns(sum_y, sum_x);
            amplitude[f] = sqrt(sum_x * sum_x + sum_y * sum_y) / sum_weight;
        } else {
            amplitude[f] = centre.z;
        }
    }

    // conclude
    let ct0 = $C_T0;
    let ct1 = $C_T1;
    let coarse0 = ct0.x * phase.x + ct0.y * phase.y + ct0.z * phase.z;
    let coarse1 = ct1.x * phase.x + ct1.y * phase.y + ct1.z * phase.z;
    let index = i32((round_half_even(coarse1) - $R_OFFSET1) * $R_SCALE0 + (round_half_even(coarse0) - $R_OFFSET0));
    if index < 0 || index >= $DEALIAS_ENTRIES {
        depth[pixel] = 0u;
        return;
    }
    let at = u32($WEIGHT_ENTRIES + index * 3);
    let wraps = vec3f(lookup[at], lookup[at + 1u], lookup[at + 2u]);
    let d = phase + wraps;
    let radial = 0.0 + p.alpha0 * d.x + p.alpha1 * d.y + p.alpha2 * d.z;
    let along = 0.0 + p.c_m0 * d.x + p.c_m1 * d.y + p.c_m2 * d.z;
    let residual = d - along * vec3f(p.c_md0, p.c_md1, p.c_md2);
    let confidence = 0.0 + residual.x * residual.x + residual.y * residual.y + residual.z * residual.z;
    var lowest = amplitude.x;
    var highest = amplitude.x;
    var amplitude_sum = 0.0;
    for (var f = 0u; f < 3u; f++) {
        let a = amplitude[f];
        lowest = select(lowest, a, a < lowest);
        highest = select(highest, a, a > highest);
        amplitude_sum += a;
    }
    let spread = select(1.0, (highest - lowest) / highest, highest > 0.0);
    amplitude_sum *= $AB_MULTIPLIER;
    let valid = wraps.x != $INVALID_LUT_ENTRY
        && confidence <= $MAX_CONF_SQ
        && radial >= $RADIAL_MIN && radial <= $RADIAL_MAX
        && spread <= $AB_RATIO_THRESHOLD
        && lowest > $AB_MIN_FREQ_THRESHOLD
        && amplitude_sum > $AB_SUM_THRESHOLD
        && amplitude_sum * radial * radial >= p.reflectivity_min;
    if !valid {
        depth[pixel] = 0u;
        return;
    }

    var z = radial;
    if p.has_light != 0u {
        let k = 65535.0 * $OUTPUT_SCALE;
        let q = radial * k;
        let denominator = q - table.y;
        if denominator > 0.0 {
            z = ((q * q - p.ls_quarter_sq) / denominator) / k;
        }
    }
    z += p.fitted_residual;
    z *= table.x;
    depth[pixel] = u32(clamp(z * 65535.0 * $OUTPUT_SCALE + 0.5, 0.0, 65535.0));
}
";

#[cfg(test)]
mod tests {
    #[test]
    fn every_constant_is_written_in() {
        let shader = super::shader();
        assert!(!shader.contains('$'), "a constant was left out: {}", &shader[shader.find('$').unwrap()..][..30]);
    }

    #[test]
    fn the_uniform_has_the_fields_the_shader_reads() {
        let fields = super::SHADER.split("struct Params {").nth(1).unwrap().split('}').next().unwrap().matches(':').count();
        assert_eq!(fields * 4, super::UNIFORM_BYTES);
    }
}
