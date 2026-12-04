//! Streams from an attached Kinect and saves what came: `cargo run -p kinect --release --example grab -- <dir> [frames]`.
//! Writes `calibration_block.bin`, `raw_N.bin` and, once frames decode, `depth_N.pgm` / `ir_N.pgm` (16-bit, as dk-link's
//! `dklink capture --raw` does, so the two can be compared file for file). Captured frames show a room: keep them out of git.

use std::time::{Duration, Instant};

use kinect::{Decoder, Kinect, Mode};

fn pgm(path: &std::path::Path, (width, height): (usize, usize), pixels: &[u16]) {
    let mut data = format!("P5\n{width} {height}\n65535\n").into_bytes();
    data.extend(pixels.iter().flat_map(|p| p.to_be_bytes()));
    std::fs::write(path, data).expect("writing a picture");
}

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = std::path::PathBuf::from(args.next().expect("usage: grab <dir> [frames]"));
    let frames: usize = args.next().map_or(30, |n| n.parse().expect("frames is a number"));
    let mode = Mode::WfovBinned;
    std::fs::create_dir_all(&dir).expect("making the folder");

    let mut kinect = Kinect::open(None).unwrap_or_else(|e| panic!("{e}"));
    let json = kinect.calibration_json().unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(dir.join("calibration.json"), &json).expect("writing the calibration document");
    let block = kinect.start(mode, 30).unwrap_or_else(|e| panic!("{e}"));
    std::fs::write(dir.join("calibration_block.bin"), &block).expect("writing the block");
    println!("calibration block: {} bytes, document {} bytes", block.len(), json.len());

    let mut decoder = Decoder::new(mode, &block, &json).map_err(|e| println!("no decoder: {e}")).ok();
    let (width, height) = mode.size();
    let (mut depth, mut ir) = (vec![0u16; width * height], vec![0u16; width * height]);
    let start = Instant::now();
    let mut got = 0;
    while got < frames && start.elapsed() < Duration::from_secs(10) {
        let footer = kinect
            .next_frame(Duration::from_millis(500), |raw| {
                std::fs::write(dir.join(format!("raw_{got}.bin")), raw).expect("writing a frame");
                let decoded = decoder.as_mut().map(|d| d.decode(raw, &mut depth, &mut ir));
                (raw[raw.len() - 40..raw.len() - 36].to_vec(), decoded)
            })
            .unwrap_or_else(|e| panic!("{e}"));
        let Some((tag, decoded)) = footer else { continue };
        match decoded {
            Some(Ok(())) => {
                pgm(&dir.join(format!("depth_{got}.pgm")), mode.size(), &depth);
                pgm(&dir.join(format!("ir_{got}.pgm")), mode.size(), &ir);
            }
            Some(Err(e)) if got == 0 => println!("decode: {e}"),
            _ => {}
        }
        println!("frame {got}: footer {:?}", String::from_utf8_lossy(&tag));
        got += 1;
    }
    println!("{got} frames in {:.2} s", start.elapsed().as_secs_f64());
}
