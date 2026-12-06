//! Auto tempo against real tracks. Ignored: it needs `ffmpeg` on PATH and music on disk.
//! `FRAKTVLIZER_TRACKS` is a file of lines `<bpm>|<path>`; each track is played from 45 s for
//! 90 s, and the share of estimates within 1.5 BPM of the tag is printed per track and overall.
//! `FRAKTVLIZER_RANGE=88-175` tries a tempo range other than the default (the user's Settings may differ).
//! `FRAKTVLIZER_FILTER=highpass=f=150` runs the audio through an ffmpeg filter first (a laptop microphone hears no sub-bass).
//! `FRAKTVLIZER_FROM=0` starts somewhere other than 45 s in (a short recording).
//! `FRAKTVLIZER_VERBOSE=1` prints every estimate.
//! cargo test --release -p control --test tracks -- --ignored --nocapture
use control::{Analyzer, AutoTempo, Levels};
use std::time::{Duration, Instant};

const RATE: f32 = 44100.0;

fn decode(path: &str) -> Vec<f32> {
    // a test helper, not app code: engine::program (bundled ffmpeg) is out of reach from control
    let filter = std::env::var("FRAKTVLIZER_FILTER").unwrap_or_else(|_| "anull".into());
    let from = std::env::var("FRAKTVLIZER_FROM").unwrap_or_else(|_| "45".into());
    #[allow(clippy::disallowed_methods)]
    let out = std::process::Command::new("ffmpeg")
        .args(["-v", "quiet", "-ss", &from, "-t", "90", "-i", path, "-af", &filter, "-ac", "1", "-ar", "44100", "-f", "f32le", "-"])
        .output()
        .expect("ffmpeg");
    out.stdout.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

/// Every estimate the analyzer makes over the track, in order.
fn estimates(samples: &[f32], settings: AutoTempo) -> Vec<f32> {
    let levels = Levels::default();
    levels.set_auto_tempo(settings);
    let (mut analyzer, start) = (Analyzer::new(RATE, levels.clone()), Instant::now());
    let mut found = Vec::new();
    let mut last = None;
    for (i, chunk) in samples.chunks(512).enumerate() {
        analyzer.process(chunk, 1, start + Duration::from_secs_f32(i as f32 * 512.0 / RATE));
        analyzer.settle();
        if let Some(f) = levels.found()
            && last != Some(f.at)
        {
            last = Some(f.at);
            found.push(f.bpm);
        }
    }
    found
}

#[test]
#[ignore]
fn auto_tempo_on_real_tracks() {
    let list = std::fs::read_to_string(std::env::var("FRAKTVLIZER_TRACKS").expect("FRAKTVLIZER_TRACKS")).unwrap();
    let mut settings = AutoTempo::default();
    if let Ok(range) = std::env::var("FRAKTVLIZER_RANGE") {
        let (min, max) = range.split_once('-').expect("FRAKTVLIZER_RANGE is min-max");
        (settings.min, settings.max) = (min.trim().parse().unwrap(), max.trim().parse().unwrap());
    }
    let (mut right, mut all) = (0, 0);
    for line in list.lines().filter(|l| !l.trim().is_empty()) {
        let (bpm, path) = line.split_once('|').unwrap();
        let bpm: f32 = bpm.trim().parse().unwrap();
        let found = estimates(&decode(path.trim()), settings);
        // the first window's worth is still filling
        let found = &found[found.len().min(16)..];
        let hits = found.iter().filter(|f| (**f - bpm).abs() < 1.5).count();
        let mut sorted = found.to_vec();
        sorted.sort_by(f32::total_cmp);
        let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
        if std::env::var("FRAKTVLIZER_VERBOSE").is_ok() {
            println!("{}", found.iter().map(|f| format!("{f:.1}")).collect::<Vec<_>>().join(" "));
        }
        println!("{:>4.0}% {bpm:>5} median {median:>6.1} {path}", 100.0 * hits as f32 / found.len().max(1) as f32);
        (right, all) = (right + hits, all + found.len());
    }
    // the count too: a rule that holds back more estimates scores higher on fewer of them
    println!("overall {:.1}% of {all} estimates", 100.0 * right as f32 / all.max(1) as f32);
}
