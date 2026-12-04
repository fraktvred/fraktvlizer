//! The depth camera's modes and the raw frames behind them.
//!
//! A frame is a 256-byte header, the nine tap planes and a 40-byte footer tagged `MRMF`. The companding and
//! the packing were read off Microsoft's engine by OpenK4A, field by field.

use std::sync::LazyLock;

use rayon::prelude::*;

/// One of the depth camera's output modes. The numbers are the SDK's own table
/// (`src/depth_mcu/depthcommands.h`), as OpenK4A's `openk4a_frame.c` carries it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    /// 1024 × 1024 infrared only, no depth.
    PassiveIr,
    /// Narrow field of view (75° × 65°), 320 × 288, 0.5 to 5.46 m.
    NfovBinned,
    /// Narrow field of view, 640 × 576, 0.5 to 3.86 m.
    NfovUnbinned,
    /// Wide field of view (120° × 120°), 512 × 512, 0.25 to 2.88 m.
    WfovBinned,
    /// Wide field of view, 1024 × 1024, 0.25 to 2.21 m, 15 fps at most.
    WfovUnbinned,
}

impl Mode {
    pub const ALL: [Mode; 5] = [Mode::PassiveIr, Mode::NfovBinned, Mode::NfovUnbinned, Mode::WfovBinned, Mode::WfovUnbinned];

    /// The number the depth processor's mode command takes.
    pub fn sensor_mode(self) -> u32 {
        match self {
            Mode::PassiveIr => 3,
            Mode::NfovBinned | Mode::NfovUnbinned => 4,
            Mode::WfovBinned => 7,
            Mode::WfovUnbinned => 5,
        }
    }

    /// Width and height of the decoded depth and IR images.
    pub fn size(self) -> (usize, usize) {
        match self {
            Mode::PassiveIr | Mode::WfovUnbinned => (1024, 1024),
            Mode::NfovBinned => (320, 288),
            Mode::NfovUnbinned => (640, 576),
            Mode::WfovBinned => (512, 512),
        }
    }

    /// The bytes of one raw frame: a 256-byte header, the packed taps and a 40-byte `MRMF` footer.
    pub fn frame_bytes(self) -> usize {
        match self {
            Mode::PassiveIr => 1_678_024,
            Mode::NfovBinned | Mode::NfovUnbinned => 5_310_760,
            Mode::WfovBinned => 3_777_232,
            Mode::WfovUnbinned => 9_438_664,
        }
    }

    /// The bytes one stream transfer asks for: the frame rounded up to whole USB packets.
    pub fn transfer_bytes(self) -> usize {
        match self {
            Mode::PassiveIr => 1_678_336,
            Mode::NfovBinned | Mode::NfovUnbinned => 5_311_488,
            Mode::WfovBinned => 3_777_536,
            Mode::WfovUnbinned => 9_439_232,
        }
    }

    /// The highest rate the firmware accepts and delivers in this mode, measured by OpenK4A.
    pub fn max_fps(self) -> u32 {
        match self {
            Mode::PassiveIr => 60,
            Mode::WfovUnbinned => 15,
            _ => 30,
        }
    }

    pub fn has_depth(self) -> bool {
        self != Mode::PassiveIr
    }

    /// Sensor pixels summed into one output pixel per side: only the narrow binned mode bins in software,
    /// the wide binned mode arrives binned by the sensor.
    pub(crate) fn binning(self) -> usize {
        if self == Mode::NfovBinned { 2 } else { 1 }
    }

    pub(crate) fn sub_pixels(self) -> usize {
        let (width, height) = self.size();
        width * height * self.binning() * self.binning()
    }

    /// WFOV unbinned codes one byte a pixel; every other mode packs five twelve-bit fields into eight bytes.
    pub(crate) fn byte_coded(self) -> bool {
        self == Mode::WfovUnbinned
    }

    pub(crate) fn header_bytes(self) -> usize {
        if self.byte_coded() { 160 } else { HEADER_BYTES }
    }

    /// Distance from one tap plane to the next, in sub-image pixels (bytes for the byte-coded mode).
    pub(crate) fn tap_stride(self) -> usize {
        // WFOV binned: the planes are 161 pixels apart beyond their size, not 160, measured by OpenK4A against
        // the engine's IR for a recorded frame (the default lands four pixels short).
        if self == Mode::WfovBinned { 262_305 } else { self.sub_pixels() + TAP_PADDING }
    }
}

pub(crate) const HEADER_BYTES: usize = 256;
pub(crate) const FOOTER_BYTES: usize = 40;
pub(crate) const PIXELS_PER_GROUP: usize = 5;
pub(crate) const GROUP_BYTES: usize = 8;
/// Three frequencies of three phases 120° apart.
pub(crate) const TAP_COUNT: usize = 9;
const TAP_PADDING: usize = 160;

/// The footer's temperatures, which the phase correction follows.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FrameInfo {
    pub sensor_temp_c: f32,
    pub laser_temp_c: f32,
}

/// Reads the 40-byte `MRMF` footer; None for a frame that did not arrive whole.
pub(crate) fn frame_info(raw: &[u8]) -> Option<FrameInfo> {
    if raw.len() < HEADER_BYTES + FOOTER_BYTES {
        return None;
    }
    let footer = &raw[raw.len() - FOOTER_BYTES..];
    if &footer[..4] != b"MRMF" {
        return None;
    }
    let float = |at: usize| f32::from_le_bytes([footer[at], footer[at + 1], footer[at + 2], footer[at + 3]]);
    Some(FrameInfo { sensor_temp_c: float(16), laser_temp_c: float(20) })
}

/// The twelve-bit companding: linear below 256, above it an eight-bit mantissa (its top bit implied) and a
/// three-bit exponent.
fn code_value(code: u32) -> u16 {
    let code = code & 0xFFF;
    if code < 256 {
        return code as u16;
    }
    let exponent = code >> 7;
    let mantissa = 128 + 16 * ((code >> 4) & 7) + (code & 15);
    ((mantissa as u64) << (exponent - 1)).min(65535) as u16
}

/// An active frame's field as a signed tap: the companded low ten bits, bit 10 the sign. The saturation code
/// 0x400 (sign, no magnitude) comes out as -0.0, which nothing else produces.
static SIGNED_VALUE: LazyLock<[f32; 2048]> = LazyLock::new(|| {
    std::array::from_fn(|field| {
        let magnitude = code_value(field as u32 & 0x3FF) as f32;
        if field & 0x400 != 0 { -magnitude } else { magnitude }
    })
});

/// The byte code of WFOV unbinned: bit 7 the sign, a three-bit exponent and a four-bit mantissa.
static SIGNED_VALUE8: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|code| {
        let m = code as u32 & 0x7F;
        let (exponent, mantissa) = ((m >> 4) & 7, m & 15);
        let magnitude = if exponent == 0 { mantissa as f32 } else { ((16 + mantissa) << (exponent - 1)) as f32 };
        if code & 0x80 != 0 { -magnitude } else { magnitude }
    })
});

pub(crate) fn is_saturated(tap: f32) -> bool {
    tap.to_bits() == 0x8000_0000
}

/// The five twelve-bit fields of one eight-byte group: the top eight bits of five pixels, then their low nibbles.
fn group_fields(bytes: &[u8]) -> [u32; PIXELS_PER_GROUP] {
    let lows = bytes[5] as u32 | (bytes[6] as u32) << 8 | (bytes[7] as u32 & 0x0F) << 16;
    std::array::from_fn(|i| (bytes[i] as u32) << 4 | (lows >> (4 * i)) & 0x0F)
}

/// Fills the nine tap planes (each `mode.sub_pixels()` long, one after another in `taps`) from a raw frame.
/// Bytes past the end of `raw` read as zero, as in OpenK4A.
pub(crate) fn unpack_taps(mode: Mode, raw: &[u8], taps: &mut [f32]) {
    let sub_pixels = mode.sub_pixels();
    if mode.byte_coded() {
        let columns = mode.size().0 * mode.binning();
        taps.par_chunks_exact_mut(sub_pixels).take(TAP_COUNT).enumerate().for_each(|(t, plane)| {
            unpack8_plane(raw, mode.header_bytes() + t * mode.tap_stride(), columns, plane);
        });
        return;
    }
    let signed = &*SIGNED_VALUE;
    let tap_groups = mode.tap_stride() / PIXELS_PER_GROUP;
    taps.par_chunks_exact_mut(sub_pixels).take(TAP_COUNT).enumerate().for_each(|(t, plane)| {
        for (g, out) in plane.chunks_mut(PIXELS_PER_GROUP).enumerate() {
            let at = HEADER_BYTES + (t * tap_groups + g) * GROUP_BYTES;
            let fields = raw.get(at..at + GROUP_BYTES).map_or([0; PIXELS_PER_GROUP], group_fields);
            for (value, field) in out.iter_mut().zip(fields) {
                *value = signed[field as usize & 0x7FF];
            }
        }
    });
}

/// One byte plane: each byte codes the difference from the pixel above, so a value is its column's sum down
/// to its row. 0x80, a zero difference, is the saturation code and comes out as -0.0.
fn unpack8_plane(raw: &[u8], first: usize, columns: usize, plane: &mut [f32]) {
    let signed = &*SIGNED_VALUE8;
    let rows = plane.len() / columns;
    for column in 0..columns {
        let mut acc = 0i32;
        for row in 0..rows {
            let byte = raw.get(first + row * columns + column).copied().unwrap_or(0);
            acc += signed[byte as usize] as i32;
            plane[row * columns + column] = if byte == 0x80 { -0.0 } else { acc as f32 };
        }
    }
}

/// The passive IR frame's tags: 0xC00 and up is no data, bit 11 with bit 10 clear reads as the field without
/// it, 0x400 alone is saturated (32767), anything else with bit 10 is no data.
fn passive_value(field: u32) -> u16 {
    let (high, low) = ((field >> 4) & 0xFF, field & 0x0F);
    match high {
        192.. => 0,
        128.. => code_value((high - 128) << 4 | low),
        64.. if high == 64 && low == 0 => 32767,
        64.. => 0,
        _ => code_value(field),
    }
}

/// The passive IR mode's image, one field a pixel straight through the frame.
pub(crate) fn decode_passive(raw: &[u8], ir: &mut [u16]) {
    let groups = raw.get(HEADER_BYTES..).unwrap_or_default().as_chunks::<GROUP_BYTES>().0;
    for (out, bytes) in ir.chunks_mut(PIXELS_PER_GROUP).zip(groups) {
        for (value, field) in out.iter_mut().zip(group_fields(bytes)) {
            *value = passive_value(field);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn companding_is_linear_below_256_and_floating_above() {
        assert_eq!(code_value(255), 255);
        // exponent 2, mantissa 128: the implied top bit doubled once
        assert_eq!(code_value(0x100), 256);
        assert_eq!(code_value(0x3FF), (128 + 16 * 7 + 15) << 6);
        assert!(is_saturated(SIGNED_VALUE[0x400]));
        assert_eq!(SIGNED_VALUE[0x401], -1.0);
    }

    #[test]
    fn a_group_unpacks_five_fields_high_bytes_then_nibbles() {
        let bytes = [0x12, 0x34, 0x56, 0x78, 0x9A, 0xBA, 0xDC, 0x0E];
        assert_eq!(group_fields(&bytes), [0x12A, 0x34B, 0x56C, 0x78D, 0x9AE]);
    }

    #[test]
    fn byte_planes_are_column_sums_with_a_saturation_mark() {
        // two columns, three rows: +1, +2, saturated
        let raw = [1, 5, 2, 0, 0x80, 1];
        let mut plane = [0.0; 6];
        unpack8_plane(&raw, 0, 2, &mut plane);
        assert_eq!(plane[..4], [1.0, 5.0, 3.0, 5.0]);
        assert!(is_saturated(plane[4]));
        assert_eq!(plane[5], 6.0);
    }

    #[test]
    fn the_footer_gives_the_temperatures() {
        let mut raw = vec![0u8; HEADER_BYTES + FOOTER_BYTES];
        let footer = raw.len() - FOOTER_BYTES;
        raw[footer..footer + 4].copy_from_slice(b"MRMF");
        raw[footer + 16..footer + 20].copy_from_slice(&28.5f32.to_le_bytes());
        raw[footer + 20..footer + 24].copy_from_slice(&31.0f32.to_le_bytes());
        let info = frame_info(&raw).unwrap();
        assert_eq!((info.sensor_temp_c, info.laser_temp_c), (28.5, 31.0));
        raw[footer] = b'X';
        assert!(frame_info(&raw).is_none());
    }
}
