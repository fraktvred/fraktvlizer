//! Live Jam tiles (M3): the pictures thread reads the eight atlas cells back (`output::ReadBack`)
//! and `try_send`s them here; the "companion" thread encodes each as a JPEG and keeps the newest
//! eight as binary messages, which every phone watching its Jam tab is sent once (`phone`). A
//! message is the tile's Jam index as its first byte, then the JPEG.
use super::*;

/// How often the tiles are read back: 15 a second (user, 2026-11-23, after trying 10 on a phone;
/// about 650 KB/s a phone). More needs Preview rate 60: a read is taken one batch after its copy,
/// so the reads come every other batch at most.
pub const TILES_EVERY: Duration = Duration::from_millis(66);
/// JPEG quality, a guess as well.
const QUALITY: u8 = 70;

/// The newest tile pictures, as messages, and a number bumped with each new set.
#[derive(Default)]
pub(super) struct Tiles {
    pub version: u64,
    pub messages: Vec<Vec<u8>>,
}

/// One picture's RGBA rows as a tile message: its number, then the JPEG.
pub(super) fn message(number: usize, (width, height): (u32, u32), rgba: &[u8]) -> Option<Vec<u8>> {
    let rgb: Vec<u8> = rgba.as_chunks::<4>().0.iter().flat_map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect();
    let mut out = vec![u8::try_from(number).ok()?];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, QUALITY)
        .encode(&rgb, width, height, image::ExtendedColorType::Rgb8)
        .ok()?;
    Some(out)
}

/// Encode what the pictures thread read back, the newest only: cells waiting longer were never
/// worth sending. Returns how long it took, for `FRAKTVLIZER_PHONE_COST`.
pub(super) fn encode(cells: &Receiver<output::Cells>, shared: &Shared) -> Option<Duration> {
    let newest = cells.try_iter().last()?;
    let started = Instant::now();
    let messages: Vec<Vec<u8>> = newest.pictures.iter().filter_map(|(number, rgba)| message(*number, newest.size, rgba)).collect();
    let mut tiles = engine::lock(&shared.tiles);
    tiles.version += 1;
    tiles.messages = messages;
    Some(started.elapsed())
}
