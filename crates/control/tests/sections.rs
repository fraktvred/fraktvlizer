//! The music reader (`Sections`) against a DJ program's phrase analysis of real tracks. Ignored: it
//! needs `ffmpeg` on PATH, music on disk and a list made by `phrases.py` (beside this file) from
//! that program's analysis files: each track is played whole, fed to `Sections` on the reference's beat
//! grid, and the section read after each bar is held against the phrase the reference gave that bar.
//! Printed: per reference phrase, the share of its bars read as each section (the section held at
//! the bar's end, so any grid can be judged on the reference's bars); the drops lost (a Chorus bar read
//! Drop followed by one read otherwise inside the same Chorus); per Chorus, the bars from its start
//! until Drop is held; false catches (`caught` on a bar not centred in a Chorus's first two bars)
//! per hour; section changes per minute.
//! How the app's input differs from the reference's clean grid, one at a time: `FRAKTVLIZER_SHIFT=1` puts every bar line 1 (2, 3) beats late, `FRAKTVLIZER_JITTER=20`
//! plays every beat 20 ms late (negative: early; `~20`: each beat by a different amount up to that),
//! `FRAKTVLIZER_AUTO_GRID=1` feeds the reader as the app does on a `Tempo` in Auto (moving the bar
//! line onto each caught drop, unless `FRAKTVLIZER_KEEP_BAR=1`),
//! `FRAKTVLIZER_RELEASE=0.03` and `FRAKTVLIZER_CROSSOVER=100` (the bass's) are the Audio settings,
//! `FRAKTVLIZER_DB=-20` plays quieter.
//! `FRAKTVLIZER_GAIN=1` plays at another input gain than the default 2, `FRAKTVLIZER_AUTO_GAIN=1`
//! with Auto gain. `FRAKTVLIZER_SECTIONS` is the list; `FRAKTVLIZER_VERBOSE=1` prints each track's bars, the reference
//! above the reader (D Drop, B Build, C Chill, K Breakdown, - none; the reference's I Intro, U Up,
//! W Down, C Chorus, O Outro, V Verse, R Bridge). `FRAKTVLIZER_DUMP=<dir>` writes each beat's
//! numbers (beat, starts a bar, phrase, kick, heard ×3, raw bass, mid and high bands, time, the 64-bin
//! spectrum, the bass's peak and the three bands' means over the beat) to a file per track there, to try
//! rules on without decoding again (`sections.py` beside this file runs the reader on them), and
//! beside each a `<track>.rich` of finer numbers per beat from the samples (`Rich::beat`).
//! FRAKTVLIZER_SECTIONS=list.txt cargo test --release -p control --test sections -- --ignored --nocapture
use control::{Analyzer, AutoTempo, CATCH_BEATS, CROSSOVERS, Levels, Section, Sections, Tempo};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

const RATE: f32 = 44100.0;

fn decode(path: &str) -> Vec<f32> {
    // a test helper, not app code: engine::program (bundled ffmpeg) is out of reach from control
    #[allow(clippy::disallowed_methods)]
    let out = std::process::Command::new("ffmpeg")
        .args(["-v", "quiet", "-i", path, "-ac", "1", "-ar", "44100", "-f", "f32le", "-"])
        .output()
        .expect("ffmpeg");
    out.stdout.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

struct Track {
    path: String,
    /// Each beat's time in seconds and whether it starts a bar.
    beats: Vec<(f64, bool)>,
    /// From which beat (1 = the first) each phrase runs, and its name; the last is where the
    /// analysis ends.
    phrases: Vec<(usize, String)>,
}

fn tracks(list: &str) -> Vec<Track> {
    let mut out = Vec::new();
    let mut lines = list.lines();
    while let (Some(t), Some(b), Some(p)) = (lines.next(), lines.next(), lines.next()) {
        let pair = |s: &str| s.split_once(':').map(|(a, b)| (a.to_string(), b.to_string())).unwrap();
        out.push(Track {
            path: t.trim_start_matches("T ").into(),
            beats: b[2..].split(' ').map(pair).map(|(t, n)| (t.parse().unwrap(), n == "1")).collect(),
            phrases: p[2..].split(' ').map(pair).map(|(b, name)| (b.parse().unwrap(), name)).collect(),
        });
    }
    out
}

fn letter(section: Section) -> char {
    match section {
        Section::None => '-',
        Section::Drop => 'D',
        Section::Build => 'B',
        Section::Chill => 'C',
        Section::Breakdown => 'K',
    }
}

/// The reference's phrase at beat `beat` (0-based), if inside the analysis.
fn phrase(track: &Track, beat: usize) -> Option<&str> {
    let at = beat + 1;
    let i = track.phrases.iter().rposition(|(from, _)| *from <= at)?;
    (i + 1 < track.phrases.len()).then(|| track.phrases[i].1.as_str())
}

/// Richer numbers per beat than `Levels` keeps, straight from the samples, for trying whether a fill
/// can be told from a part's end: 2048-sample frames every 512.
struct Rich {
    fft: std::sync::Arc<dyn rustfft::Fft<f32>>,
    window: Vec<f32>,
    /// The last frame's log band energies, for the flux across a beat's first frame.
    last: [f32; RICH_BANDS],
}

const RICH_BANDS: usize = 24;
const FRAME: usize = 2048;
const HOP: usize = 512;
/// Flux groups by band: bass, low mid, mid, high (band edges are 30 Hz · 2^(9 k / 24)).
const GROUPS: [std::ops::Range<usize>; 4] = [0..6, 6..12, 12..18, 18..24];

impl Rich {
    fn new() -> Rich {
        let window = (0..FRAME).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FRAME as f32).cos()).collect();
        Rich { fft: rustfft::FftPlanner::new().plan_fft_forward(FRAME), window, last: [0.0; RICH_BANDS] }
    }

    /// One beat's numbers from `samples[from..to]`: 24 log band means; per flux group mean, max and
    /// hits (frames whose flux is a local peak over half the beat's max); centroid and flatness
    /// means; RMS mean and crest (max / mean); the bass bands' spread over the beat (pumping);
    /// 12 chroma shares and the strongest one's (how tonal).
    fn beat(&mut self, samples: &[f32], from: usize, to: usize) -> Vec<f32> {
        use rustfft::num_complex::Complex;
        let hz = RATE / FRAME as f32;
        let (mut bands, mut fluxes, mut rms, mut cents, mut flats, mut basses) = (Vec::new(), Vec::new(), Vec::new(), 0.0, 0.0, Vec::new());
        let mut chroma = [0f32; 12];
        let mut at = from;
        while at < to.max(from + 1) {
            let mut buf: Vec<Complex<f32>> =
                (0..FRAME).map(|i| Complex::new(samples.get(at + i).copied().unwrap_or(0.0) * self.window[i], 0.0)).collect();
            self.fft.process(&mut buf);
            let mag: Vec<f32> = buf[..FRAME / 2].iter().map(|c| c.norm()).collect();
            let mut band = [0f32; RICH_BANDS];
            for (k, b) in band.iter_mut().enumerate() {
                let (lo, hi) = (30.0 * 2f32.powf(9.0 * k as f32 / 24.0), 30.0 * 2f32.powf(9.0 * (k + 1) as f32 / 24.0));
                let (lo, hi) = ((lo / hz) as usize, ((hi / hz) as usize).max(lo as usize / hz as usize + 1));
                *b = (mag[lo.min(FRAME / 2 - 1)..hi.min(FRAME / 2)].iter().map(|m| m * m).sum::<f32>() + 1e-6).ln();
            }
            fluxes.push(GROUPS.map(|g| g.map(|k| (band[k] - self.last[k]).max(0.0)).sum::<f32>()));
            self.last = band;
            basses.push(band[..6].iter().sum::<f32>() / 6.0);
            bands.push(band);
            let frame = &samples[at.min(samples.len())..(at + FRAME).min(samples.len())];
            rms.push((frame.iter().map(|x| x * x).sum::<f32>() / FRAME as f32).sqrt());
            let range = &mag[(100.0 / hz) as usize..(10000.0 / hz) as usize];
            let sum = range.iter().sum::<f32>() + 1e-9;
            cents += range.iter().enumerate().map(|(i, m)| (i as f32 + 100.0 / hz) * hz * m).sum::<f32>() / sum;
            flats += (range.iter().map(|m| (m + 1e-9).ln()).sum::<f32>() / range.len() as f32).exp() / (sum / range.len() as f32);
            for (i, m) in mag.iter().enumerate().take((2000.0 / hz) as usize).skip((65.0 / hz) as usize) {
                let pitch = 12.0 * (i as f32 * hz / 440.0).log2() + 69.0;
                chroma[(pitch.round() as i32).rem_euclid(12) as usize] += m * m;
            }
            at += HOP;
        }
        let n = bands.len() as f32;
        let mut out: Vec<f32> = (0..RICH_BANDS).map(|k| bands.iter().map(|b| b[k]).sum::<f32>() / n).collect();
        for g in 0..4 {
            let f: Vec<f32> = fluxes.iter().map(|f| f[g]).collect();
            let max = f.iter().copied().fold(0.0, f32::max);
            let hits =
                (0..f.len()).filter(|&i| f[i] > 0.5 * max && (i == 0 || f[i] >= f[i - 1]) && f.get(i + 1).is_none_or(|n| f[i] >= *n));
            out.extend([f.iter().sum::<f32>() / n, max, hits.count() as f32]);
        }
        let mean_rms = rms.iter().sum::<f32>() / n;
        let bass_mean = basses.iter().sum::<f32>() / n;
        let spread = (basses.iter().map(|b| (b - bass_mean).powi(2)).sum::<f32>() / n).sqrt();
        out.extend([cents / n, flats / n, mean_rms, rms.iter().copied().fold(0.0, f32::max) / (mean_rms + 1e-9), spread]);
        let total = chroma.iter().sum::<f32>() + 1e-9;
        out.extend(chroma.map(|c| c / total));
        out.push(chroma.iter().copied().fold(0.0, f32::max) / total);
        out
    }
}

/// A bar line the reader crossed: when, the section it holds from then on, and whether it caught a drop.
struct Read {
    at: f64,
    section: Section,
    caught: bool,
    /// Read on a bar line (not a drop caught between two).
    bar: bool,
}

fn env<T: std::str::FromStr>(name: &str) -> Option<T> {
    std::env::var(name).ok().map(|v| v.parse().unwrap_or_else(|_| panic!("{name} is a number")))
}

/// Where beat `i` is played to the reader: the reference's time moved by `FRAKTVLIZER_JITTER` ms, the
/// same way every beat, or with `~` in front by a different amount up to that each beat.
fn jittered(at: f64, i: usize) -> f64 {
    let Ok(jitter) = std::env::var("FRAKTVLIZER_JITTER") else { return at };
    let (wobble, ms) = match jitter.strip_prefix('~') {
        Some(ms) => (true, ms),
        None => (false, jitter.as_str()),
    };
    let ms: f64 = ms.parse().expect("FRAKTVLIZER_JITTER is a number of ms");
    // a fixed hash of the beat, -1..1: the same wobble every run
    let r = if wobble { ((i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 } else { 1.0 };
    at + r * ms / 1000.0
}

/// Plays the track through `Levels` and `Sections`, on the reference's beat grid (moved as the
/// environment says) or with `FRAKTVLIZER_AUTO_GRID` on the grid the app's auto tempo makes;
/// returns every bar line read.
fn read(track: &Track) -> Vec<Read> {
    let mut samples = decode(&track.path);
    if let Some(db) = env::<f32>("FRAKTVLIZER_DB") {
        let scale = 10f32.powf(db / 20.0);
        samples.iter_mut().for_each(|x| *x *= scale);
    }
    let levels = Levels::default();
    if let Some(gain) = env("FRAKTVLIZER_GAIN") {
        levels.set_gain(gain);
    }
    if std::env::var("FRAKTVLIZER_AUTO_GAIN").is_ok() {
        levels.set_auto_gain(true);
    }
    if let Some(release) = env("FRAKTVLIZER_RELEASE") {
        levels.set_release(release);
    }
    if let Some(bass) = env("FRAKTVLIZER_CROSSOVER") {
        levels.set_crossovers([bass, CROSSOVERS[1]]);
    }
    let mut analyzer = Analyzer::new(RATE, levels.clone());
    let start = Instant::now();
    let mut sections = Sections::default();
    let mut reads = Vec::new();
    if std::env::var("FRAKTVLIZER_AUTO_GRID").is_ok() {
        // as the app does (autopilot_listen): a Tempo in Auto follows the estimates, the reader is
        // fed every whole beat crossed, and the bar is wherever beat 0 fell
        levels.set_auto_tempo(AutoTempo::default());
        let mut tempo = Tempo::default();
        tempo.auto = true;
        let (mut fed, mut done, mut was) = (None::<i64>, 0, false);
        for chunk in samples.chunks(512) {
            analyzer.process(chunk, 1, start + Duration::from_secs_f32(done as f32 / RATE));
            analyzer.settle();
            done += chunk.len();
            let now = done as f64 / RATE as f64;
            tempo.follow(&levels, start, now);
            let whole = tempo.beat(now).floor() as i64;
            let mut moved = None;
            if let Some(fed) = fed
                && whole > fed
            {
                for next in (fed + 1).max(whole - 4)..=whole {
                    let ends_bar = next.rem_euclid(4) == 0;
                    let caught = sections.beat(now, levels.take_kick(), levels.heard(), levels.take_bass(), levels.take_level(), ends_bar);
                    record(&sections, now, ends_bar, &mut was, &mut reads);
                    // the drop's first beat is a bar's first (`FRAKTVLIZER_KEEP_BAR` leaves the bar lines be)
                    if caught && std::env::var("FRAKTVLIZER_KEEP_BAR").is_err() {
                        let back = tempo.bar_on((next - CATCH_BEATS as i64) as f64) as i64;
                        moved = Some(next - back);
                        break;
                    }
                }
            }
            if moved.is_some() {
                fed = moved;
            } else if fed.is_none_or(|fed| whole > fed || whole < fed - 4) {
                fed = Some(whole);
            }
        }
        return reads;
    }
    let shift = env::<usize>("FRAKTVLIZER_SHIFT").unwrap_or(0);
    let (mut fed, mut was) = (0, false);
    let mut rich = Rich::new();
    for (i, (at, _)) in track.beats.iter().enumerate() {
        let at = jittered(*at, i);
        // the bar lines `shift` beats after the reference's: auto tempo finds the beats, not the "1"
        let downbeat = i >= shift && track.beats[i - shift].1;
        let to = ((at.max(0.0) * RATE as f64) as usize).clamp(fed, samples.len());
        // the richer numbers beside the dump, `.rich` so `sections.py`'s `*.txt` doesn't read them
        if i > 0
            && let Ok(dir) = std::env::var("FRAKTVLIZER_DUMP")
        {
            use std::io::Write;
            let numbers: Vec<String> = rich.beat(&samples, fed, to).iter().map(|x| format!("{x:.4}")).collect();
            let name = track.path.rsplit('/').next().unwrap_or("track").replace(' ', "_");
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(format!("{dir}/{name}.rich")).unwrap();
            writeln!(f, "{i} {}", numbers.join(" ")).unwrap();
        }
        // the bass's peak and every band's mean over the beat, for the dump
        let (mut peak, mut sum, mut chunks) = (0f32, [0f32; 3], 0);
        for chunk in samples[fed..to].chunks(512) {
            analyzer.process(chunk, 1, start + Duration::from_secs_f32(fed as f32 / RATE));
            fed += chunk.len();
            let bands = levels.bands();
            peak = peak.max(levels.raw_bass());
            (sum, chunks) = ([sum[0] + levels.raw_bass(), sum[1] + bands[1], sum[2] + bands[2]], chunks + 1);
        }
        if i == 0 {
            levels.take_kick();
            levels.take_bass();
            levels.take_level();
            continue;
        }
        // as the app does: the beat crossed carries the kick heard since the last, and the bar
        // is read on the downbeat that ends it
        let kick = levels.take_kick();
        if let Ok(dir) = std::env::var("FRAKTVLIZER_DUMP") {
            use std::io::Write;
            let name = phrase(track, i - 1).unwrap_or("?");
            let (h, b) = (levels.heard(), [levels.raw_bass(), levels.bands()[1], levels.bands()[2]]);
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(format!("{dir}/{}.txt", track.path.rsplit('/').next().unwrap_or("track").replace(' ', "_")))
                .unwrap();
            // the spectrum is after gain: dump at a low FRAKTVLIZER_GAIN so it doesn't clip
            let spectrum: Vec<String> = levels.spectrum().iter().map(|x| format!("{x:.4}")).collect();
            let (d, sp, mean) = (downbeat as u8, spectrum.join(" "), sum.map(|x| x / chunks.max(1) as f32));
            writeln!(
                f,
                "{i} {d} {name} {kick} {} {} {} {} {} {} {at:.3} {sp} {peak} {} {} {}",
                h[0], h[1], h[2], b[0], b[1], b[2], mean[0], mean[1], mean[2]
            )
            .unwrap();
        }
        sections.beat(at, kick, levels.heard(), levels.take_bass(), levels.take_level(), downbeat);
        record(&sections, at, downbeat, &mut was, &mut reads);
    }
    reads
}

/// Keeps what the reader holds after a beat at `at`: every bar line, and a drop caught between them.
fn record(sections: &Sections, at: f64, bar_line: bool, was: &mut bool, reads: &mut Vec<Read>) {
    let caught = sections.caught() && !*was;
    *was = sections.caught();
    if bar_line || caught {
        reads.push(Read { at, section: sections.section(), caught, bar: bar_line });
    }
}

/// A bar line read this long after a time still counts as read at it: the jittered and the app's
/// grids put the reader's bar lines beside the reference's.
const LATE: f64 = 0.1;

/// The section the reader holds at `at` seconds.
fn held(reads: &[Read], at: f64) -> Section {
    reads.iter().take_while(|r| r.at <= at + LATE).last().map_or(Section::None, |r| r.section)
}

/// Per reference bar: its phrase (at its first beat), when it starts and ends, and the section
/// the reader holds at its end.
fn bars(track: &Track, reads: &[Read]) -> Vec<(String, f64, f64, Section)> {
    let lines: Vec<usize> = (0..track.beats.len()).filter(|i| track.beats[*i].1).collect();
    lines
        .windows(2)
        .filter_map(|w| {
            let (from, to) = (track.beats[w[0]].0, track.beats[w[1]].0);
            Some((phrase(track, w[0])?.to_string(), from, to, held(reads, to)))
        })
        .collect()
}

#[test]
#[ignore]
fn sections_on_real_tracks() {
    let list = std::fs::read_to_string(std::env::var("FRAKTVLIZER_SECTIONS").expect("FRAKTVLIZER_SECTIONS")).unwrap();
    let tracks = tracks(&list);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut reads: Vec<Vec<Read>> = Vec::new();
    for group in tracks.chunks(threads) {
        reads.extend(std::thread::scope(|s| {
            group.iter().map(|t| s.spawn(|| read(t))).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect::<Vec<_>>()
        }));
    }
    let mut table: BTreeMap<String, [u32; 5]> = BTreeMap::new();
    let (mut false_in, mut early): (BTreeMap<String, u32>, u32) = (BTreeMap::new(), 0);
    let (mut lost, mut choruses, mut never, mut to_drop, mut to_catch) = (0, 0, 0, Vec::new(), Vec::new());
    let (mut catches, mut false_catches, mut changes, mut phrase_changes, mut seconds) = (0, 0, 0, 0, 0.0);
    let (mut lines, mut on_downbeats, mut on_beats) = ([0; 2], [0; 2], [0; 2]);
    // per drop's end: bars until the reader leaves Drop (None: not within 16); per drop lost inside a Chorus: bars until Drop again
    let (mut ends, mut lost_for): (Vec<Option<usize>>, Vec<usize>) = (Vec::new(), Vec::new());
    for (track, reads) in tracks.iter().zip(&reads) {
        let bars = bars(track, reads);
        for (name, .., section) in &bars {
            table.entry(name.clone()).or_default()[*section as usize] += 1;
        }
        // each Chorus: from its first bar's start, its first bar's length
        let mut starts = Vec::new();
        for (i, w) in bars.windows(2).enumerate() {
            if w[0].0 == "Chorus" && w[1].0 == "Chorus" && w[0].3 == Section::Drop && w[1].3 != Section::Drop {
                lost += 1;
                let back = bars[i + 1..].iter().take_while(|b| b.0 == "Chorus").position(|b| b.3 == Section::Drop);
                lost_for.push(back.unwrap_or_else(|| bars[i + 1..].iter().take_while(|b| b.0 == "Chorus").count()));
            }
            if w[0].0 == "Chorus" && w[1].0 != "Chorus" && w[0].3 == Section::Drop {
                ends.push(bars[i + 1..].iter().take(16).position(|b| b.3 != Section::Drop).map(|at| at + 1));
            }
            if w[1].0 == "Chorus" && (i == 0 || w[0].0 != "Chorus") {
                starts.push((i + 1, w[1].1, w[1].2 - w[1].1));
            }
            phrase_changes += (w[0].0 != w[1].0) as u32;
        }
        for &(first, from, bar) in &starts {
            choruses += 1;
            let to = bars[first..].iter().take_while(|b| b.0 == "Chorus").last().map_or(from, |b| b.2);
            if held(reads, from) == Section::Drop {
                to_drop.push(0.0);
            } else if let Some(r) = reads.iter().find(|r| r.at > from + LATE && r.at <= to + LATE && r.section == Section::Drop) {
                to_drop.push((r.at - from) / bar);
            } else {
                never += 1;
            }
        }
        // a catch is right when it comes in a Chorus's first two bars and a half (a bar's catch
        // comes when that bar ends, a beat's when the beat does)
        for r in reads.iter().filter(|r| r.caught) {
            catches += 1;
            if let Some(&(_, from, bar)) = starts.iter().find(|&&(_, from, bar)| r.at >= from && r.at <= from + 2.5 * bar) {
                to_catch.push((r.at - from) / bar * 4.0);
            } else {
                false_catches += 1;
                early += starts.iter().any(|&(_, from, bar)| r.at >= from - 2.0 * bar && r.at < from) as u32;
                // named by the reference bar the catch heard most of
                let heard = bars.iter().find(|b| r.at <= b.2 + 0.5 * (b.2 - b.1)).map_or("?", |b| b.0.as_str());
                *false_in.entry(heard.to_string()).or_default() += 1;
            }
        }
        changes += reads.windows(2).filter(|w| w[0].section != w[1].section).count();
        // the reader's bar lines, the app's on the auto grid, against the reference's downbeats
        let first_catch = reads.iter().find(|r| r.caught).map_or(f64::INFINITY, |r| r.at);
        for r in reads.iter().filter(|r| r.bar) {
            let on = |downbeat: bool| track.beats.iter().any(|(at, down)| (*down || !downbeat) && (r.at - at).abs() < LATE) as u32;
            let after = (r.at > first_catch) as usize;
            lines[after] += 1;
            on_downbeats[after] += on(true);
            on_beats[after] += on(false);
        }
        seconds += track.beats.last().map_or(0.0, |b| b.0) - track.beats.first().map_or(0.0, |b| b.0);
        if std::env::var("FRAKTVLIZER_VERBOSE").is_ok() {
            let truth = |n: &str| match n {
                "Chorus" => 'C',
                "Up" => 'U',
                "Down" => 'W',
                "Intro" => 'I',
                "Outro" => 'O',
                "Bridge" => 'R',
                _ => 'V',
            };
            println!("{}", track.path.rsplit('/').next().unwrap());
            println!("  {}", bars.iter().map(|b| truth(&b.0)).collect::<String>());
            println!("  {}", bars.iter().map(|b| letter(b.3)).collect::<String>());
        }
    }
    println!("{:>8} {:>6} {:>6} {:>6} {:>6} {:>6} {:>6}", "", "bars", "none", "Drop", "Build", "Chill", "Break");
    for (name, counts) in &table {
        let all = counts.iter().sum::<u32>().max(1);
        let share = counts.map(|n| format!("{:>5.0}%", 100.0 * n as f32 / all as f32));
        println!("{name:>8} {all:>6} {}", share.join(" "));
    }
    println!("drops lost inside a Chorus: {lost} over {choruses} choruses");
    lost_for.sort_unstable();
    println!(
        "  lost for {:.1} bars on average (median {})",
        lost_for.iter().sum::<usize>() as f64 / lost_for.len().max(1) as f64,
        lost_for.get(lost_for.len() / 2).unwrap_or(&0)
    );
    let mut said: Vec<usize> = ends.iter().flatten().copied().collect();
    said.sort_unstable();
    println!(
        "drop ends left Drop: median {} bars after, {:.0} % within 3, {} of {} not within 16",
        said.get(said.len() / 2).unwrap_or(&0),
        100.0 * said.iter().filter(|b| **b <= 3).count() as f64 / ends.len().max(1) as f64,
        ends.iter().filter(|e| e.is_none()).count(),
        ends.len()
    );
    let mean = to_drop.iter().sum::<f64>() / to_drop.len().max(1) as f64;
    let late = to_drop.iter().filter(|b| **b > 2.5).count();
    println!("choruses never read Drop: {never}; bars from a Chorus's start to Drop: {mean:.2} on average, {late} over 2.5");
    let hours = seconds / 3600.0;
    println!(
        "catches: {catches}, {false_catches} outside a Chorus's first two and a half bars ({:.1} an hour)",
        false_catches as f64 / hours
    );
    println!("  heard in: {false_in:?}; {early} of them in the two bars before a Chorus");
    let beats = to_catch.iter().sum::<f64>() / to_catch.len().max(1) as f64;
    println!("  right catches {beats:.1} beats after a Chorus's start on average");
    let minutes = seconds / 60.0;
    let share = |n: [u32; 2], i: usize| 100.0 * n[i] as f64 / lines[i].max(1) as f64;
    println!(
        "bar lines on the reference's downbeats: {:.0} % before a track's first catch, {:.0} % after (on its beats: {:.0} %, {:.0} %)",
        share(on_downbeats, 0),
        share(on_downbeats, 1),
        share(on_beats, 0),
        share(on_beats, 1)
    );
    println!("section changes: {:.2} a minute (the reference's phrases {:.2})", changes as f64 / minutes, phrase_changes as f64 / minutes);
}
