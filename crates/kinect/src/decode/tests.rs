use std::path::Path;

use super::*;

#[test]
fn atan2_turns_covers_the_four_quadrants() {
    for (y, x, turns) in [(0.0, 1.0, 0.0), (1.0, 0.0, 0.25), (0.0, -1.0, 0.5), (-1.0, 0.0, 0.75), (1.0, 1.0, 0.125)] {
        assert!((atan2_turns(y, x) - turns).abs() < 1e-6, "atan2_turns({y}, {x})");
    }
    assert_eq!(atan2_turns(0.0, 0.0), 0.0);
}

#[test]
fn ties_round_to_even() {
    assert_eq!([0.5, 1.5, 2.5, -0.5, -1.5, 2.4, 2.6].map(round_half_even), [0.0, 2.0, 2.0, 0.0, -2.0, 2.0, 3.0]);
}

/// A big-endian 16-bit PGM, as dk-link's `dklink capture` writes them.
fn read_pgm(path: &Path) -> Vec<u16> {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    // the header is three whitespace-separated fields after P5, then one whitespace byte
    let mut fields = 0;
    let mut at = 2;
    while fields < 3 {
        while bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        while !bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        fields += 1;
    }
    bytes[at + 1..].as_chunks::<2>().0.iter().map(|&b| u16::from_be_bytes(b)).collect()
}

fn mode_named(name: &str) -> Mode {
    match name {
        "nfov_unbinned" => Mode::NfovUnbinned,
        "nfov_2x2binned" => Mode::NfovBinned,
        "wfov_2x2binned" => Mode::WfovBinned,
        "wfov_unbinned" => Mode::WfovUnbinned,
        "passive_ir" => Mode::PassiveIr,
        other => panic!("no mode {other}"),
    }
}

/// Decodes a capture from dk-link (`dklink capture --mode <m> --raw`, with the camera's calibration.json beside it)
/// in order and holds it to dk-link's own decode. The captures are kept out of the repository: they show a room.
///
/// `KINECT_GOLD=<dir> KINECT_MODE=wfov_2x2binned cargo test --release -p kinect matches_dk_link -- --ignored --nocapture`
#[test]
#[ignore = "needs a dk-link capture in KINECT_GOLD"]
fn matches_dk_link() {
    let dir = std::env::var("KINECT_GOLD").expect("KINECT_GOLD");
    let dir = Path::new(&dir);
    let mode = mode_named(&std::env::var("KINECT_MODE").expect("KINECT_MODE"));
    let block = std::fs::read(dir.join("calibration_block.bin")).unwrap();
    let json = std::fs::read_to_string(dir.join("calibration.json")).unwrap();
    let mut decoder = Decoder::new(mode, &block, &json).unwrap();
    let (width, height) = mode.size();
    let (mut depth, mut ir) = (vec![0u16; width * height], vec![0u16; width * height]);
    let mut frame = 0;
    while let Ok(raw) = std::fs::read(dir.join(format!("raw_{frame}.bin"))) {
        let started = std::time::Instant::now();
        decoder.decode(&raw, &mut depth, &mut ir).unwrap();
        let took = started.elapsed();
        // passive IR has no depth image
        let depth_path = dir.join(format!("depth_{frame}.pgm"));
        let gold_depth = if depth_path.exists() { read_pgm(&depth_path) } else { vec![0; depth.len()] };
        let gold_ir = read_pgm(&dir.join(format!("ir_{frame}.pgm")));
        let both = depth.iter().zip(&gold_depth).filter(|&(&a, &b)| a != 0 && b != 0).count();
        let either = depth.iter().zip(&gold_depth).filter(|&(&a, &b)| a != 0 || b != 0).count();
        let close = depth.iter().zip(&gold_depth).filter(|&(&a, &b)| a != 0 && b != 0 && a.abs_diff(b) <= 1).count();
        let exact = depth.iter().zip(&gold_depth).filter(|&(&a, &b)| a == b).count();
        let ir_close = ir.iter().zip(&gold_ir).filter(|&(&a, &b)| a.abs_diff(b) <= 1).count();
        let ir_exact = ir.iter().zip(&gold_ir).filter(|&(&a, &b)| a == b).count();
        let share = |n: usize, of: usize| 100.0 * n as f64 / of.max(1) as f64;
        println!(
            "frame {frame}: {took:.1?}, depth exact {:.3}%, valid in both {both} of {either} ({:.3}%), within 1 mm {:.3}%, \
             IR exact {:.3}%, within 1 {:.3}%",
            share(exact, depth.len()),
            share(both, either),
            share(close, both),
            share(ir_exact, ir.len()),
            share(ir_close, ir.len()),
        );
        let depth_ok = either == 0 && mode == Mode::PassiveIr || share(both, either) >= 99.5 && share(close, both) >= 99.5;
        assert!(depth_ok && share(ir_close, ir.len()) >= 99.5);
        frame += 1;
    }
    assert!(frame > 0, "no raw_0.bin in {}", dir.display());
}
