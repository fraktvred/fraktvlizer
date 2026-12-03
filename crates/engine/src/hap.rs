//! HAP files, read here rather than by ffmpeg (`video.rs` asks here first). A HAP frame is a GPU
//! texture already (BC1, BC3, BC4 or BC7 blocks), packed with Snappy, and stands alone: it goes
//! from the file into a compressed texture with nothing but Snappy undone, so many layers play at
//! once, and a jump, a loop or reverse play costs one read. Through ffmpeg the same frame was
//! decoded to pixels, turned into 4:2:0 and sent through a pipe.
//!
//! Every variant: HAP (`Hap1`, BC1), HAP Alpha (`Hap5`, BC3), HAP Q (`HapY`, scaled YCoCg in BC3,
//! turned to RGB by `HAP_FRAGMENT`), HAP Q Alpha (`HapM`: that, and a BC4 alpha), HAP Alpha-only
//! (`HapA`, BC4) and HAP R (`Hap7`, BC7). The format: github.com/Vidvox/hap, `documentation/HapVideoDRAFT.md`.
//!
//! shortcut: edit lists (`elst`) are not read, so a file trimmed by one plays its whole track;
//! read them when such files turn up.
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// The codes of the tracks read here (`HapH`, HDR in BC6, is not one).
const FOURCCS: [&[u8; 4]; 6] = [b"Hap1", b"Hap5", b"HapY", b"HapM", b"HapA", b"Hap7"];

/// The most a `moov` or a frame may take: a damaged length must not allocate the disk's size.
const MOST_BYTES: u64 = 512 << 20;

/// The most frames a track may list: 46 hours at 60 frames a second.
const MOST_FRAMES: usize = 10_000_000;

/// A section's compressor (the high nibble of its type).
const NONE: u8 = 0xA;
const SNAPPY: u8 = 0xB;
const CHUNKED: u8 = 0xC;
/// Section types that hold other sections: two textures (HAP Q Alpha), and a chunked texture's
/// decode instructions with their compressor, size and offset tables.
const MULTIPLE: u8 = 0x0D;
const INSTRUCTIONS: u8 = 0x01;
const COMPRESSORS: u8 = 0x02;
const SIZES: u8 = 0x03;
const OFFSETS: u8 = 0x04;

/// A texture's block format (the low nibble of its section's type).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Bc1,
    Bc3,
    /// BC3 holding Co, Cg, a scale and Y.
    YCoCg,
    Bc4,
    Bc7,
}

impl Format {
    fn from_code(code: u8) -> Option<Format> {
        match code {
            0xB => Some(Format::Bc1),
            0xE => Some(Format::Bc3),
            0xF => Some(Format::YCoCg),
            0x1 => Some(Format::Bc4),
            0xC => Some(Format::Bc7),
            _ => None,
        }
    }

    fn code(self) -> u8 {
        match self {
            Format::Bc1 => 0xB,
            Format::Bc3 => 0xE,
            Format::YCoCg => 0xF,
            Format::Bc4 => 0x1,
            Format::Bc7 => 0xC,
        }
    }

    /// Bytes per 4 × 4 block.
    pub fn block_bytes(self) -> usize {
        match self {
            Format::Bc1 | Format::Bc4 => 8,
            Format::Bc3 | Format::YCoCg | Format::Bc7 => 16,
        }
    }

    /// The texture it is uploaded into. Unorm, not sRGB: the composition holds sRGB-encoded
    /// values, as the file does.
    pub fn texture_format(self) -> wgpu::TextureFormat {
        match self {
            Format::Bc1 => wgpu::TextureFormat::Bc1RgbaUnorm,
            Format::Bc3 | Format::YCoCg => wgpu::TextureFormat::Bc3RgbaUnorm,
            Format::Bc4 => wgpu::TextureFormat::Bc4RUnorm,
            Format::Bc7 => wgpu::TextureFormat::Bc7RgbaUnorm,
        }
    }
}

/// One texture of a frame: its blocks, row by row, as many as `padded` gives.
pub struct Texture {
    pub format: Format,
    pub blocks: Vec<u8>,
}

/// A frame: the picture's size and its textures, the colour first, then HAP Q Alpha's alpha.
pub struct Frame {
    pub size: (u32, u32),
    pub textures: Vec<Texture>,
}

/// `size` in whole 4 × 4 blocks, as a frame's textures are.
pub fn padded((width, height): (u32, u32)) -> (u32, u32) {
    (width.div_ceil(4) * 4, height.div_ceil(4) * 4)
}

fn block_count(size: (u32, u32)) -> usize {
    let (width, height) = padded(size);
    (width / 4) as usize * (height / 4) as usize
}

impl Frame {
    /// What `HAP_FRAGMENT` does with it (its `u.p.x`): 0 RGB, 1 RGB and alpha, 2 YCoCg, 3 YCoCg and
    /// the second texture's alpha, 4 alpha alone.
    pub fn kind(&self) -> f32 {
        match self.textures.first().map(|texture| texture.format) {
            Some(Format::Bc1) => 0.0,
            Some(Format::YCoCg) if self.textures.len() > 1 => 3.0,
            Some(Format::YCoCg) => 2.0,
            Some(Format::Bc4) => 4.0,
            Some(Format::Bc3 | Format::Bc7) | None => 1.0,
        }
    }

    /// The picture as tightly packed RGBA rows of `size`, with its own alpha: decoded on the CPU,
    /// for a still.
    pub fn rgba(&self) -> Option<Vec<u8>> {
        let (width, height) = (self.size.0 as usize, self.size.1 as usize);
        let decode = |texture: &Texture| -> Option<Vec<u32>> {
            let mut pixels = vec![0u32; width * height];
            let decode = match texture.format {
                Format::Bc1 => texture2ddecoder::decode_bc1,
                Format::Bc3 | Format::YCoCg => texture2ddecoder::decode_bc3,
                Format::Bc4 => texture2ddecoder::decode_bc4,
                Format::Bc7 => texture2ddecoder::decode_bc7,
            };
            decode(&texture.blocks, width, height, &mut pixels).ok()?;
            Some(pixels)
        };
        let first = self.textures.first()?;
        let colour = decode(first)?;
        let alpha = match self.textures.get(1) {
            Some(texture) => Some(decode(texture)?),
            None => None,
        };
        let mut rgba = Vec::with_capacity(width * height * 4);
        for (at, pixel) in colour.iter().enumerate() {
            // texture2ddecoder's pixels are B, G, R, A in memory order; BC4 decodes into R
            let [b, g, r, a] = pixel.to_le_bytes();
            rgba.extend_from_slice(&match first.format {
                Format::Bc1 => [r, g, b, 255],
                Format::Bc3 | Format::Bc7 => [r, g, b, a],
                Format::Bc4 => [255, 255, 255, r],
                Format::YCoCg => {
                    let [r, g, b] = rgb_of_ycocg([r, g, b, a]);
                    [r, g, b, alpha.as_ref().map_or(255, |alpha| alpha[at].to_le_bytes()[2])]
                }
            });
        }
        Some(rgba)
    }
}

/// HAP Q's colour from its texture's R, G, B, A (Co, Cg, scale, Y), as `HAP_FRAGMENT` turns it.
fn rgb_of_ycocg([co, cg, scale, y]: [u8; 4]) -> [u8; 3] {
    let unit = |value: u8| value as f32 / 255.0;
    let scale = unit(scale) * (255.0 / 8.0) + 1.0;
    let (co, cg, y) = ((unit(co) - 128.0 / 255.0) / scale, (unit(cg) - 128.0 / 255.0) / scale, unit(y));
    [y + co - cg, y + cg, y - co - cg].map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
}

/// A section at the start of `data`: its type, its body and the bytes it takes. Its length is 3
/// bytes, or 0 there and 4 bytes after the type.
fn section(data: &[u8]) -> Option<(u8, &[u8], usize)> {
    let head = data.get(..4)?;
    let short = u32::from_le_bytes([head[0], head[1], head[2], 0]) as usize;
    let (length, header) = match short {
        0 => (u32::from_le_bytes(data.get(4..8)?.try_into().ok()?) as usize, 8usize),
        short => (short, 4),
    };
    let body = data.get(header..header.checked_add(length)?)?;
    Some((head[3], body, header + length))
}

/// The sections one after another in `data`; None if one is broken.
fn sections(mut data: &[u8]) -> Option<Vec<(u8, &[u8])>> {
    let mut all = Vec::new();
    while !data.is_empty() {
        let (kind, body, used) = section(data)?;
        all.push((kind, body));
        data = &data[used..];
    }
    Some(all)
}

/// A frame as the file holds it, unpacked to its textures' blocks. None for a frame that is
/// broken, of a kind not known here, or whose textures are not the size of `size`.
pub fn unpack(data: &[u8], size: (u32, u32)) -> Option<Frame> {
    let (kind, body, _) = section(data)?;
    let mut textures = match kind {
        MULTIPLE => sections(body)?.into_iter().map(|(kind, body)| texture(kind, body, size)).collect::<Option<Vec<_>>>()?,
        kind => vec![texture(kind, body, size)?],
    };
    // the colour first, whichever order the file has them in
    textures.sort_by_key(|texture| texture.format == Format::Bc4);
    let formats: Vec<Format> = textures.iter().map(|texture| texture.format).collect();
    use Format::*;
    matches!(formats[..], [Bc1] | [Bc3] | [Bc7] | [YCoCg] | [YCoCg, Bc4] | [Bc4]).then_some(Frame { size, textures })
}

/// One texture section unpacked: its blocks, cut to the size `size` takes.
fn texture(kind: u8, body: &[u8], size: (u32, u32)) -> Option<Texture> {
    let format = Format::from_code(kind & 0x0F)?;
    let wanted = block_count(size) * format.block_bytes();
    let mut blocks = match kind >> 4 {
        NONE => body.to_vec(),
        SNAPPY => unsnap(body, wanted)?,
        CHUNKED => chunked(body, wanted)?,
        _ => return None,
    };
    if blocks.len() < wanted {
        return None;
    }
    blocks.truncate(wanted);
    Some(Texture { format, blocks })
}

/// Snappy's raw format undone, refused when it would come to more than twice `most`.
fn unsnap(packed: &[u8], most: usize) -> Option<Vec<u8>> {
    (snap::raw::decompress_len(packed).ok()? <= most.saturating_mul(2)).then_some(())?;
    snap::raw::Decoder::new().decompress_vec(packed).ok()
}

/// A chunked texture: its decode instructions (each chunk's compressor, size and, if given,
/// offset), then the chunks, unpacked side by side on as many threads as there are cores, into
/// one buffer.
fn chunked(body: &[u8], most: usize) -> Option<Vec<u8>> {
    let (kind, instructions, used) = section(body)?;
    if kind != INSTRUCTIONS {
        return None;
    }
    let data = &body[used..];
    let words = |table: &[u8]| -> Vec<usize> { table.as_chunks::<4>().0.iter().map(|word| u32::from_le_bytes(*word) as usize).collect() };
    let (mut compressors, mut sizes, mut offsets) = (None, None, None);
    for (kind, table) in sections(instructions)? {
        match kind {
            COMPRESSORS => compressors = Some(table),
            SIZES => sizes = Some(words(table)),
            OFFSETS => offsets = Some(words(table)),
            _ => {}
        }
    }
    let (compressors, sizes) = (compressors?, sizes?);
    if compressors.len() != sizes.len() || offsets.as_ref().is_some_and(|offsets| offsets.len() != sizes.len()) {
        return None;
    }
    // without a table of offsets the chunks follow each other
    let offsets = offsets.unwrap_or_else(|| {
        sizes
            .iter()
            .scan(0, |at, size| {
                let here = *at;
                *at += size;
                Some(here)
            })
            .collect()
    });
    let mut chunks = Vec::with_capacity(sizes.len());
    let mut total = 0usize;
    for ((&compressor, &size), &offset) in compressors.iter().zip(&sizes).zip(&offsets) {
        let packed = data.get(offset..offset.checked_add(size)?)?;
        let length = match compressor {
            NONE => packed.len(),
            SNAPPY => snap::raw::decompress_len(packed).ok()?,
            _ => return None,
        };
        total = total.checked_add(length)?;
        chunks.push((compressor, packed, length));
    }
    if total > most.saturating_mul(2) {
        return None;
    }
    let mut blocks = vec![0u8; total];
    let mut jobs = Vec::with_capacity(chunks.len());
    let mut rest = blocks.as_mut_slice();
    for (compressor, packed, length) in chunks {
        let (into, after) = rest.split_at_mut(length);
        rest = after;
        jobs.push((compressor, packed, into));
    }
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(jobs.len()).max(1);
    let done = if threads == 1 {
        jobs.iter_mut().all(unpack_chunk)
    } else {
        let share = jobs.len().div_ceil(threads);
        std::thread::scope(|scope| {
            let running: Vec<_> = jobs
                .chunks_mut(share)
                .map(|share| {
                    std::thread::Builder::new().name("hap chunks".into()).spawn_scoped(scope, || share.iter_mut().all(unpack_chunk))
                })
                .collect();
            running.into_iter().all(|thread| thread.is_ok_and(|thread| thread.join().unwrap_or(false)))
        })
    };
    done.then_some(blocks)
}

fn unpack_chunk((compressor, packed, into): &mut (u8, &[u8], &mut [u8])) -> bool {
    match *compressor {
        SNAPPY => snap::raw::Decoder::new().decompress(packed, into).is_ok_and(|length| length == into.len()),
        _ => {
            into.copy_from_slice(packed);
            true
        }
    }
}

/// A QuickTime file's HAP track, open for reading its frames.
pub struct Movie {
    file: File,
    /// The picture's size (its textures are `padded`).
    pub size: (u32, u32),
    timescale: u64,
    /// Each frame's start in `timescale` ticks, its place in the file and its length.
    frames: Vec<(u64, u64, u32)>,
    /// The end of the last frame, in ticks.
    end: u64,
}

impl Movie {
    /// The HAP track of the file at `path`; None for a file that is no QuickTime or MP4 file or has
    /// no HAP track, which is found out from its first bytes and its `moov`, without reading frames.
    pub fn open(path: &str) -> Option<Movie> {
        let mut file = File::open(path).ok()?;
        let moov = moov(&mut file)?;
        let Track { size, timescale, frames, end } =
            children(&moov).filter(|(kind, _)| kind == b"trak").find_map(|(_, trak)| track(trak))?;
        Some(Movie { file, size, timescale, frames, end })
    }

    /// How long the track runs, in seconds.
    pub fn duration(&self) -> f32 {
        (self.end as f64 / self.timescale as f64) as f32
    }

    pub fn frames(&self) -> usize {
        self.frames.len()
    }

    /// The frame showing at `seconds` into the track: the last that starts at or before it.
    pub fn index_at(&self, seconds: f32) -> usize {
        let tick = (seconds.max(0.0) as f64 * self.timescale as f64) as u64;
        self.frames.partition_point(|frame| frame.0 <= tick).saturating_sub(1)
    }

    /// Frame `index`, read from the file and unpacked; None if it cannot be read.
    pub fn frame(&mut self, index: usize) -> Option<Frame> {
        let &(_, offset, length) = self.frames.get(index)?;
        // the length is the file's stsz word: a damaged one asked for 4 GB, and a failed allocation aborts
        if u64::from(length) > MOST_BYTES {
            return None;
        }
        let mut data = vec![0; length as usize];
        self.file.seek(SeekFrom::Start(offset)).ok()?;
        self.file.read_exact(&mut data).ok()?;
        unpack(&data, self.size)
    }
}

/// The body of the file's `moov` box, skipping the boxes before it (`mdat` can come first). None
/// at once for a file whose first box has no name (Matroska, AVI…), which is no QuickTime file.
fn moov(file: &mut File) -> Option<Vec<u8>> {
    let length = file.metadata().ok()?.len();
    let mut at = 0u64;
    while at.checked_add(8)? <= length {
        let mut head = [0u8; 16];
        file.seek(SeekFrom::Start(at)).ok()?;
        file.read_exact(&mut head[..8]).ok()?;
        if !head[4..8].iter().all(|byte| byte.is_ascii_alphanumeric() || *byte == b' ') {
            return None;
        }
        let (size, header) = match u32::from_be_bytes([head[0], head[1], head[2], head[3]]) {
            0 => (length - at, 8),
            1 => {
                file.read_exact(&mut head[8..16]).ok()?;
                (u64::from_be_bytes(head[8..16].try_into().ok()?), 16)
            }
            size => (size as u64, 8),
        };
        if size < header {
            return None;
        }
        if &head[4..8] == b"moov" {
            let body = size - header;
            if body > MOST_BYTES {
                return None;
            }
            let mut moov = vec![0; body as usize];
            file.read_exact(&mut moov).ok()?;
            return Some(moov);
        }
        at = at.checked_add(size)?;
    }
    None
}

/// The boxes one after another in `data`: each one's name and body. Stops at a broken one.
fn children(mut data: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        let size = u32::from_be_bytes(data.get(..4)?.try_into().ok()?) as u64;
        let kind = data.get(4..8)?;
        let (size, header) = match size {
            0 => (data.len() as u64, 8),
            1 => (u64::from_be_bytes(data.get(8..16)?.try_into().ok()?), 16),
            size => (size, 8),
        };
        if size < header || size > data.len() as u64 {
            return None;
        }
        let body = &data[header as usize..size as usize];
        data = &data[size as usize..];
        Some((kind, body))
    })
}

fn child<'a>(data: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    children(data).find(|(kind, _)| *kind == name).map(|(_, body)| body)
}

fn be32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn be16(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

/// A track's tables, entries of `width` bytes after its version, flags and count, at most as many as it says.
fn table(data: &[u8], width: usize) -> Option<impl Iterator<Item = &[u8]>> {
    let count = be32(data, 4)? as usize;
    Some(data.get(8..)?.chunks_exact(width).take(count))
}

/// A `trak` that is a HAP track: its size, timescale, frames (start, offset, length) and end.
/// A HAP track's tables, as `Movie` keeps them.
struct Track {
    size: (u32, u32),
    timescale: u64,
    frames: Vec<(u64, u64, u32)>,
    end: u64,
}

fn track(trak: &[u8]) -> Option<Track> {
    let mdia = child(trak, b"mdia")?;
    let mdhd = child(mdia, b"mdhd")?;
    // after version and flags: 4-byte times in version 0, 8-byte ones in version 1
    let timescale = be32(mdhd, if mdhd.first()? == &1 { 20 } else { 12 })? as u64;
    let stbl = child(child(mdia, b"minf")?, b"stbl")?;
    // the first sample description, after its table's version, flags and count
    let entry = child(stbl, b"stsd")?.get(8..)?;
    if !FOURCCS.iter().any(|fourcc| entry.get(4..8) == Some(&fourcc[..])) {
        return None;
    }
    let size = (be16(entry, 32)? as u32, be16(entry, 34)? as u32);
    let (width, height) = padded(size);
    if timescale == 0 || size.0 == 0 || size.1 == 0 || width > crate::MAX_SIDE || height > crate::MAX_SIDE {
        return None;
    }
    let stsz = child(stbl, b"stsz")?;
    let (fixed, count) = (be32(stsz, 4)?, (be32(stsz, 8)? as usize).min(MOST_FRAMES));
    let sizes: Vec<u32> = match fixed {
        0 => stsz.get(12..)?.as_chunks::<4>().0.iter().take(count).map(|word| u32::from_be_bytes(*word)).collect(),
        fixed => vec![fixed; count],
    };
    let mut starts = Vec::with_capacity(sizes.len());
    let mut tick = 0u64;
    'times: for entry in table(child(stbl, b"stts")?, 8)? {
        let (frames, delta) = (be32(entry, 0)?, be32(entry, 4)? as u64);
        for _ in 0..frames {
            if starts.len() == sizes.len() {
                break 'times;
            }
            starts.push(tick);
            tick += delta;
        }
    }
    let chunks: Vec<u64> = match (child(stbl, b"stco"), child(stbl, b"co64")) {
        (Some(stco), _) => table(stco, 4)?.map(|word| be32(word, 0).unwrap_or(0) as u64).collect(),
        (None, Some(co64)) => table(co64, 8)?.map(|word| u64::from_be_bytes(word.try_into().unwrap_or_default())).collect(),
        (None, None) => return None,
    };
    // (first chunk, frames in each chunk from there on), chunks counted from 1
    let runs: Vec<(u32, u32)> =
        table(child(stbl, b"stsc")?, 12)?.map(|entry| (be32(entry, 0).unwrap_or(0), be32(entry, 4).unwrap_or(0))).collect();
    let mut frames = Vec::with_capacity(starts.len());
    let mut run = 0;
    for (index, &offset) in chunks.iter().enumerate() {
        let number = index as u32 + 1;
        while runs.get(run + 1).is_some_and(|next| next.0 <= number) {
            run += 1;
        }
        let mut at = offset;
        for _ in 0..runs.get(run)?.1 {
            let Some((&start, &size)) = starts.get(frames.len()).zip(sizes.get(frames.len())) else { break };
            frames.push((start, at, size));
            at += size as u64;
        }
    }
    let end = starts.get(frames.len()).copied().unwrap_or(tick);
    (!frames.is_empty()).then_some(Track { size, timescale, frames, end })
}

/// One picture of a HAP file, a second in (its start if it is shorter), as tightly packed RGBA rows
/// of `size`, fitted with black bars around it, its own alpha kept. Decoded on the CPU, which the
/// GPU-less callers want: a still of HAP R, which ffmpeg cannot read, too.
pub fn still(path: &str, (width, height): (u32, u32)) -> Option<Vec<u8>> {
    let mut movie = Movie::open(path)?;
    let index = movie.index_at(if movie.duration() > 1.0 { 1.0 } else { 0.0 });
    let frame = movie.frame(index)?;
    let picture = image::RgbaImage::from_raw(frame.size.0, frame.size.1, frame.rgba()?)?;
    let scale = (width as f32 / frame.size.0 as f32).min(height as f32 / frame.size.1 as f32);
    let fitted = ((frame.size.0 as f32 * scale).round().max(1.0) as u32, (frame.size.1 as f32 * scale).round().max(1.0) as u32);
    let fitted = image::imageops::resize(&picture, fitted.0.min(width), fitted.1.min(height), image::imageops::FilterType::Triangle);
    let mut out = image::RgbaImage::from_pixel(width, height, image::Rgba([0, 0, 0, 255]));
    image::imageops::replace(&mut out, &fitted, ((width - fitted.width()) / 2) as i64, ((height - fitted.height()) / 2) as i64);
    Some(out.into_raw())
}

/// A frame of `textures` (one, or HAP Q Alpha's colour and alpha), each packed with Snappy, as a
/// HAP file holds it.
pub fn pack(textures: &[(Format, &[u8])]) -> std::io::Result<Vec<u8>> {
    let section = |kind: u8, body: &[u8]| {
        let mut out = vec![0, 0, 0, kind];
        out.extend((body.len() as u32).to_le_bytes());
        out.extend(body);
        out
    };
    let mut packed = Vec::new();
    for (format, blocks) in textures {
        let snapped = snap::raw::Encoder::new().compress_vec(blocks).map_err(std::io::Error::other)?;
        packed.push(section(SNAPPY << 4 | format.code(), &snapped));
    }
    Ok(match packed.len() {
        1 => packed.remove(0),
        _ => section(MULTIPLE, &packed.concat()),
    })
}

/// A QuickTime file of one HAP track (`fourcc`, one of `FOURCCS`) of `frames` (from `pack`) at
/// `fps`. For the tests' HAP R and HAP Q Alpha files, which ffmpeg cannot write.
pub fn write(path: &Path, (width, height): (u32, u32), fps: u32, fourcc: &[u8; 4], frames: &[Vec<u8>]) -> std::io::Result<()> {
    fn boxed(name: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
        let length = 8 + parts.iter().map(|part| part.len()).sum::<usize>();
        let mut out = (length as u32).to_be_bytes().to_vec();
        out.extend(name);
        parts.iter().for_each(|part| out.extend(*part));
        out
    }
    let words = |values: &[u32]| values.iter().flat_map(|value| value.to_be_bytes()).collect::<Vec<u8>>();
    let count = frames.len() as u32;
    let identity = words(&[0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000]);
    let ftyp = boxed(b"ftyp", &[b"qt  ", &[0, 0, 2, 0], b"qt  "]);
    let mut offsets = Vec::with_capacity(frames.len());
    let mut at = ftyp.len() as u64 + 8;
    for frame in frames {
        offsets.push(u32::try_from(at).map_err(std::io::Error::other)?);
        at += frame.len() as u64;
    }
    let mdat = boxed(b"mdat", &frames.iter().map(Vec::as_slice).collect::<Vec<_>>());
    // version and flags, times, timescale, duration, rate, volume and reserved, the matrix, then predefined and the next track's number
    let mvhd = boxed(b"mvhd", &[&words(&[0, 0, 0, fps, count, 0x10000]), &[1, 0], &[0; 10], &identity, &[0; 24], &words(&[2])]);
    // flags (enabled, in the movie), times, track 1, reserved, duration, reserved, layer, group, volume, reserved, the matrix, the size in 16.16
    let tkhd = boxed(b"tkhd", &[&words(&[3, 0, 0, 1, 0, count, 0, 0, 0, 0]), &identity, &words(&[width << 16, height << 16])]);
    let mdhd = boxed(b"mdhd", &[&words(&[0, 0, 0, fps, count, 0])]);
    let hdlr = boxed(b"hdlr", &[&words(&[0]), b"mhlr", b"vide", &[0; 12], &[0]]);
    let vmhd = boxed(b"vmhd", &[&words(&[1]), &[0, 0x40, 0x80, 0, 0x80, 0, 0x80, 0]]);
    let dinf = boxed(b"dinf", &[&boxed(b"dref", &[&words(&[0, 1]), &boxed(b"url ", &[&words(&[1])])])]);
    let size = [(width as u16).to_be_bytes(), (height as u16).to_be_bytes()].concat();
    // reserved, data reference 1, version, revision, vendor, qualities, the size, 72 dpi each way,
    // data size, frames per sample, the compressor's name, 24 bits deep, no colour table
    let description =
        [&[0u8; 6][..], &[0, 1], &[0; 16], &size, &words(&[0x48_0000, 0x48_0000, 0]), &[0, 1], &[0; 32], &[0, 24, 0xff, 0xff]];
    let stsd = boxed(b"stsd", &[&words(&[0, 1]), &boxed(fourcc, &description)]);
    let stts = boxed(b"stts", &[&words(&[0, 1, count, 1])]);
    let stsc = boxed(b"stsc", &[&words(&[0, 1, 1, 1, 1])]);
    let sizes: Vec<u32> = frames.iter().map(|frame| frame.len() as u32).collect();
    let stsz = boxed(b"stsz", &[&words(&[0, 0, count]), &words(&sizes)]);
    let stco = boxed(b"stco", &[&words(&[0, count]), &words(&offsets)]);
    let stbl = boxed(b"stbl", &[&stsd, &stts, &stsc, &stsz, &stco]);
    let mdia = boxed(b"mdia", &[&mdhd, &hdlr, &boxed(b"minf", &[&vmhd, &dinf, &stbl])]);
    let moov = boxed(b"moov", &[&mvhd, &boxed(b"trak", &[&tkhd, &mdia])]);
    std::fs::write(path, [ftyp, mdat, moov].concat())
}

/// One 4 × 4 block of `format` all of one colour, for the tests' files. BC7 keeps the even values
/// only (mode 6 shares the lowest bit of an end point's channels); YCoCg takes `ycocg`'s.
pub fn solid_block(format: Format, [r, g, b, a]: [u8; 4]) -> Vec<u8> {
    let alpha = |value: u8| vec![value, value, 0, 0, 0, 0, 0, 0];
    let colour = |r: u8, g: u8, b: u8| {
        let packed = (r as u16 >> 3) << 11 | (g as u16 >> 2) << 5 | b as u16 >> 3;
        [packed.to_le_bytes(), packed.to_le_bytes(), [0, 0], [0, 0]].concat()
    };
    match format {
        Format::Bc1 => colour(r, g, b),
        Format::Bc3 | Format::YCoCg => [alpha(a), colour(r, g, b)].concat(),
        Format::Bc4 => alpha(r),
        Format::Bc7 => {
            // mode 6: its mode bit, both end points' R, G, B, A in 7 bits, their low bits (0), every index 0
            let mut bits: u128 = 1 << 6;
            for (at, value) in [r, r, g, g, b, b, a, a].into_iter().enumerate() {
                bits |= ((value >> 1) as u128) << (7 + 7 * at);
            }
            bits.to_le_bytes().to_vec()
        }
    }
}

/// `rgb` as HAP Q stores it (Co, Cg, scale, Y), at scale 1; `rgb_of_ycocg` turns it back.
pub fn ycocg([r, g, b]: [u8; 3]) -> [u8; 4] {
    let [r, g, b] = [r, g, b].map(|c| c as f32);
    let (y, co, cg) = ((r + 2.0 * g + b) / 4.0, (r - b) / 2.0, (2.0 * g - r - b) / 4.0);
    [co + 128.0, cg + 128.0, 0.0, y].map(|c| c.round().clamp(0.0, 255.0) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("fraktvlizer-hap-{name}.mov"))
    }

    #[test]
    fn sections_have_short_and_long_lengths() {
        assert_eq!(section(&[2, 0, 0, 0xBB, 7, 8]), Some((0xBB, &[7, 8][..], 6)));
        assert_eq!(section(&[0, 0, 0, 0xAB, 1, 0, 0, 0, 9]), Some((0xAB, &[9][..], 9)));
        assert_eq!(section(&[5, 0, 0, 0xBB, 1]), None, "longer than the data");
        assert_eq!(padded((1350, 1080)), (1352, 1080));
    }

    #[test]
    fn a_written_file_reads_back_frame_by_frame() {
        let size = (8, 6); // two blocks by two: the rows are padded to 8
        let frames: Vec<Vec<u8>> =
            (0..3u8).map(|n| pack(&[(Format::Bc7, &solid_block(Format::Bc7, [n * 80, 0, 0, 254]).repeat(4))]).unwrap()).collect();
        let path = temp("written");
        write(&path, size, 30, b"Hap7", &frames).unwrap();
        let mut movie = Movie::open(&path.to_string_lossy()).unwrap();
        assert_eq!((movie.size, movie.frames()), (size, 3));
        assert!((movie.duration() - 0.1).abs() < 1e-6);
        assert_eq!([movie.index_at(0.0), movie.index_at(0.05), movie.index_at(9.0), movie.index_at(-1.0)], [0, 1, 2, 0]);
        let frame = movie.frame(2).unwrap();
        assert_eq!(frame.kind(), 1.0);
        let rgba = frame.rgba().unwrap();
        assert_eq!((rgba.len(), &rgba[..4]), (8 * 6 * 4, &[160, 0, 0, 254][..]));
        // a damaged frame length is refused before anything is allocated for it
        movie.frames[1].2 = u32::MAX;
        assert!(movie.frame(1).is_none());
        // a file that is no QuickTime file, and one that is not there
        std::fs::write(temp("not"), b"\x1a\x45\xdf\xa3 matroska").unwrap();
        assert!(Movie::open(&temp("not").to_string_lossy()).is_none());
        assert!(Movie::open("/no/such/file.mov").is_none());
    }

    #[test]
    fn every_kind_decodes_to_its_colour() {
        let one = |format, rgba| solid_block(format, rgba);
        // each frame's textures, its kind and the colour it shows
        type Case<'a> = (&'a [(Format, Vec<u8>)], f32, [u8; 4]);
        let cases: [Case; 4] = [
            (&[(Format::Bc1, one(Format::Bc1, [248, 252, 0, 255]))], 0.0, [248, 252, 0, 255]),
            (&[(Format::Bc3, one(Format::Bc3, [0, 0, 248, 100]))], 1.0, [0, 0, 248, 100]),
            (
                &[(Format::YCoCg, one(Format::YCoCg, ycocg([200, 100, 40]))), (Format::Bc4, one(Format::Bc4, [90, 0, 0, 0]))],
                3.0,
                [200, 100, 40, 90],
            ),
            (&[(Format::Bc4, one(Format::Bc4, [60, 0, 0, 0]))], 4.0, [255, 255, 255, 60]),
        ];
        for (textures, kind, want) in cases {
            let textures: Vec<(Format, &[u8])> = textures.iter().map(|(format, block)| (*format, block.as_slice())).collect();
            let frame = unpack(&pack(&textures).unwrap(), (4, 4)).unwrap();
            assert_eq!(frame.kind(), kind);
            let got = frame.rgba().unwrap();
            // 5 and 6 bits a channel in BC1 and BC3
            assert!(got[..4].iter().zip(want).all(|(got, want)| (*got as i32 - want as i32).abs() <= 10), "{got:?} for {want:?}");
        }
    }

    #[test]
    fn chunked_textures_join_their_chunks_in_order() {
        let blocks: Vec<u8> = (0..64u8).collect(); // four BC3 blocks: an 8 × 8 picture
        let (first, second) = blocks.split_at(16);
        let snapped = snap::raw::Encoder::new().compress_vec(second).unwrap();
        let table = |kind: u8, body: &[u8]| [&[body.len() as u8, 0, 0, kind][..], body].concat();
        let sizes = [16u32.to_le_bytes(), (snapped.len() as u32).to_le_bytes()].concat();
        let instructions = table(INSTRUCTIONS, &[table(COMPRESSORS, &[NONE, SNAPPY]), table(SIZES, &sizes)].concat());
        let body = [instructions, first.to_vec(), snapped].concat();
        let frame = [&[0, 0, 0, CHUNKED << 4 | 0xE][..], &(body.len() as u32).to_le_bytes(), &body].concat();
        assert_eq!(unpack(&frame, (8, 8)).map(|frame| frame.textures[0].blocks.clone()), Some(blocks));
        assert!(unpack(&frame, (16, 16)).is_none(), "too few blocks for the size");
    }
}
