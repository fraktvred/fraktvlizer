//! The IR sensor's calibration block (NV tag 2), the camera's own correction data.
//!
//! A 16-byte file header, a 240-byte header record, then records that each start with a 24-byte header (id,
//! version, size at +4). OpenK4A learned the layout from the type information the depth engine's Linux build
//! ships with; only the shape of the data the camera stores is reproduced here.

const FILE_HEADER_BYTES: usize = 16;
const RECORD_HEADER_BYTES: usize = 24;
const HEADER_RECORD_BYTES: u32 = 240;
const ID_HEADER: u8 = 0xFF;
const ID_P0: u8 = 0x50;
const ID_SPATIAL_TEMP: u8 = 0x53;
const ID_GLOBAL_TEMP: u8 = 0x54;
const ID_FOI_MASK: u8 = 0x46;
const ID_ILLUMINATION: u8 = 0x49;
const SPATIAL_TEMP_BYTES: usize = 0x92;
const GLOBAL_TEMP_BYTES: usize = 0x60;
const P0_COEFFS_AT: usize = 48;

fn le16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn le32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn le_f32(bytes: &[u8], at: usize) -> f32 {
    f32::from_bits(le32(bytes, at))
}

fn floats<const N: usize>(bytes: &[u8], at: usize) -> [f32; N] {
    std::array::from_fn(|i| le_f32(bytes, at + 4 * i))
}

/// Checks the block is whole: its own size, its header record, and records that tile it exactly.
pub(crate) fn check(block: &[u8]) -> Result<(), String> {
    if block.len() < FILE_HEADER_BYTES + HEADER_RECORD_BYTES as usize {
        return Err(format!("the calibration block is {} bytes, too short for its headers", block.len()));
    }
    let claimed = le32(block, 8) as usize;
    if claimed != block.len() {
        return Err(format!("the calibration block says it is {claimed} bytes and {} arrived", block.len()));
    }
    let header = &block[FILE_HEADER_BYTES..];
    if header[0] != ID_HEADER || le32(header, 4) != HEADER_RECORD_BYTES {
        return Err("the calibration block's header record is not where it should be".into());
    }
    let mut offset = FILE_HEADER_BYTES + HEADER_RECORD_BYTES as usize;
    let mut records = 0;
    while offset + RECORD_HEADER_BYTES <= block.len() {
        let size = le32(block, offset + 4) as usize;
        if size < RECORD_HEADER_BYTES || offset + size > block.len() {
            return Err(format!("calibration record {records} at {offset} claims {size} bytes"));
        }
        records += 1;
        offset += size;
    }
    if offset != block.len() {
        return Err(format!("the calibration records end at {offset} of {} bytes", block.len()));
    }
    let counted = le16(header, 0x18) as usize;
    if records != counted {
        return Err(format!("the calibration block counts {counted} records and {records} were found"));
    }
    Ok(())
}

/// Every record of the block as (id, version, the whole record with its header), header record included.
fn records(block: &[u8]) -> impl Iterator<Item = (u8, u8, &[u8])> {
    let mut offset = FILE_HEADER_BYTES;
    std::iter::from_fn(move || {
        if offset + RECORD_HEADER_BYTES > block.len() {
            return None;
        }
        let size = le32(block, offset + 4) as usize;
        if size < RECORD_HEADER_BYTES || offset + size > block.len() {
            return None;
        }
        let record = &block[offset..offset + size];
        offset += size;
        Some((record[0], record[1], record))
    })
}

/// The sensor's phase offsets for one mode and modulation frequency, in radians: a profile per row plus a
/// profile per column.
pub(crate) struct P0<'a> {
    pub freq_10khz: u16,
    pub row_coeff_count: usize,
    pub col_coeff_count: usize,
    pub rows: usize,
    pub cols: usize,
    row_coeffs: &'a [u8],
    col_coeffs: &'a [u8],
}

impl P0<'_> {
    pub fn row_coeff(&self, row: usize, index: usize) -> f32 {
        le_f32(self.row_coeffs, (row * self.row_coeff_count + index) * 4)
    }

    pub fn col_coeff(&self, col: usize, index: usize) -> f32 {
        le_f32(self.col_coeffs, (col * self.col_coeff_count + index) * 4)
    }
}

pub(crate) fn find_p0(block: &[u8], mode: u8, freq_index: u8) -> Option<P0<'_>> {
    records(block).find_map(|(id, version, record)| {
        if id != ID_P0 || version != 4 || record.len() < P0_COEFFS_AT {
            return None;
        }
        let fields = &record[RECORD_HEADER_BYTES..];
        if fields[0] != mode || fields[1] != freq_index {
            return None;
        }
        let (row_coeff_count, col_coeff_count) = (fields[6] as usize, fields[7] as usize);
        let (rows, cols) = (le16(fields, 16) as usize, le16(fields, 18) as usize);
        let row_bytes = rows * row_coeff_count * 4;
        if P0_COEFFS_AT + row_bytes + cols * col_coeff_count * 4 > record.len() {
            return None;
        }
        Some(P0 {
            freq_10khz: le16(fields, 2),
            row_coeff_count,
            col_coeff_count,
            rows,
            cols,
            row_coeffs: &record[P0_COEFFS_AT..],
            col_coeffs: &record[P0_COEFFS_AT + row_bytes..],
        })
    })
}

/// The spatial temperature correction for one mode and frequency.
pub(crate) struct SpatialTemp {
    pub freq_10khz: u16,
    pub rows: usize,
    pub cols: usize,
    pub row_temp_coeff: [f32; 4],
    pub column_temp_coeff: [f32; 10],
    pub base_cal_temperature: f32,
}

pub(crate) fn find_spatial_temp(block: &[u8], mode: u8, freq_index: u8) -> Option<SpatialTemp> {
    records(block).find_map(|(id, _, record)| {
        if id != ID_SPATIAL_TEMP || record.len() < SPATIAL_TEMP_BYTES || record[0x18] != mode || record[0x19] != freq_index {
            return None;
        }
        Some(SpatialTemp {
            freq_10khz: le16(record, 0x1a),
            rows: le16(record, 0x20) as usize,
            cols: le16(record, 0x22) as usize,
            row_temp_coeff: floats(record, 0x48),
            column_temp_coeff: floats(record, 0x58),
            base_cal_temperature: le_f32(record, 0x80),
        })
    })
}

/// The laser (global) temperature correction of one capture (tap): its frequency and phase polynomial.
pub(crate) struct GlobalTemp {
    pub freq_index: u8,
    pub phase_coeff: [f32; 8],
}

pub(crate) fn find_global_temp(block: &[u8], mode: u8, capture: u8) -> Option<GlobalTemp> {
    records(block).find_map(|(id, _, record)| {
        if id != ID_GLOBAL_TEMP || record.len() < GLOBAL_TEMP_BYTES || record[0x18] != mode || record[0x1a] != capture {
            return None;
        }
        Some(GlobalTemp { freq_index: record[0x19], phase_coeff: floats(record, 0x40) })
    })
}

/// The field of illumination: per row the first and last lit column.
pub(crate) struct Foi<'a> {
    pub rows: usize,
    pub cols: usize,
    bounds: &'a [u8],
}

impl Foi<'_> {
    /// The lit columns of `row`, or None where the row is dark.
    pub fn bounds(&self, row: usize) -> Option<(usize, usize)> {
        if row >= self.rows {
            return None;
        }
        let (first, last) = (le16(self.bounds, row * 4) as usize, le16(self.bounds, row * 4 + 2) as usize);
        if first == 0xFFFF || last == 0xFFFF || first > last {
            return None;
        }
        Some((first, last.min(self.cols - 1)))
    }
}

pub(crate) fn find_foi(block: &[u8], mode: u8) -> Option<Foi<'_>> {
    records(block).find_map(|(id, _, record)| {
        if id != ID_FOI_MASK || record.len() < 0x28 || record[0x18] != mode {
            return None;
        }
        let (rows, cols) = (le16(record, 0x20) as usize, le16(record, 0x22) as usize);
        if rows == 0 || cols == 0 || record.len() < 0x28 + rows * 4 {
            return None;
        }
        Some(Foi { rows, cols, bounds: &record[0x28..] })
    })
}

/// Where the illuminator sits relative to the sensor, in millimetres, from the mode's illumination profile.
pub(crate) fn find_light_source(block: &[u8], mode: u8) -> Option<[i16; 3]> {
    records(block).find_map(|(id, _, record)| {
        if id != ID_ILLUMINATION || record.len() < RECORD_HEADER_BYTES + 32 || record[RECORD_HEADER_BYTES] != mode {
            return None;
        }
        let p = &record[RECORD_HEADER_BYTES..];
        Some(std::array::from_fn(|i| le16(p, 16 + 2 * i) as i16))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block with the file header, the header record and the given records.
    fn block(records: &[Vec<u8>]) -> Vec<u8> {
        let mut header = vec![0u8; HEADER_RECORD_BYTES as usize];
        header[0] = ID_HEADER;
        header[4..8].copy_from_slice(&HEADER_RECORD_BYTES.to_le_bytes());
        header[0x18..0x1a].copy_from_slice(&(records.len() as u16).to_le_bytes());
        let mut block = vec![0u8; FILE_HEADER_BYTES];
        block.extend(header);
        for record in records {
            block.extend(record);
        }
        let size = block.len() as u32;
        block[8..12].copy_from_slice(&size.to_le_bytes());
        block
    }

    fn record(id: u8, version: u8, body: &[u8]) -> Vec<u8> {
        let mut record = vec![0u8; RECORD_HEADER_BYTES];
        record[0] = id;
        record[1] = version;
        record.extend(body);
        let size = record.len() as u32;
        record[4..8].copy_from_slice(&size.to_le_bytes());
        record
    }

    #[test]
    fn a_p0_record_is_found_by_mode_and_frequency() {
        // mode 7, frequency 2, 189 MHz, one row coefficient, two column coefficients, 2 rows x 3 columns
        let mut fields = vec![7, 2];
        fields.extend(18900u16.to_le_bytes());
        fields.extend([0, 0, 1, 2]);
        fields.extend([0; 8]);
        fields.extend(2u16.to_le_bytes());
        fields.extend(3u16.to_le_bytes());
        fields.extend([0; 4]);
        for value in [0.5f32, 1.5, 0.0, 10.0, 0.0, 11.0, 0.0, 12.0] {
            fields.extend(value.to_le_bytes());
        }
        let block = block(&[record(ID_P0, 4, &fields), record(ID_P0, 3, &fields)]);
        check(&block).unwrap();
        let p0 = find_p0(&block, 7, 2).unwrap();
        assert_eq!((p0.freq_10khz, p0.rows, p0.cols), (18900, 2, 3));
        assert_eq!((p0.row_coeff(1, 0), p0.col_coeff(2, 1)), (1.5, 12.0));
        assert!(find_p0(&block, 7, 1).is_none());
    }

    #[test]
    fn a_block_that_does_not_add_up_is_refused() {
        let mut whole = block(&[record(ID_FOI_MASK, 1, &[0; 32])]);
        check(&whole).unwrap();
        whole.push(0);
        assert!(check(&whole).is_err());
    }

    #[test]
    fn the_field_of_illumination_reads_per_row_bounds() {
        let mut body = vec![0u8; 0x28 - RECORD_HEADER_BYTES];
        body[0] = 5;
        body[8..10].copy_from_slice(&2u16.to_le_bytes());
        body[10..12].copy_from_slice(&4u16.to_le_bytes());
        body.extend([1, 0, 9, 0, 0xFF, 0xFF, 0xFF, 0xFF]);
        let block = block(&[record(ID_FOI_MASK, 1, &body)]);
        let foi = find_foi(&block, 5).unwrap();
        assert_eq!(foi.bounds(0), Some((1, 3)));
        assert_eq!(foi.bounds(1), None);
    }
}
