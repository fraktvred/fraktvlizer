//! The offline judge of how looks are liked: every look the log offered, measured again
//! by the engine, cached beside the log, so an experiment that describes looks by their pictures
//! can be replayed against the profile without the user playing.
//!
//! 1. `cargo test -p fraktvlizer remeasure_the_log -- --ignored --nocapture` measures what the
//!    caches lack (a real GPU; `FRAKTVLIZER_LOOKS_MAX=<n>` stops after n, to time it first;
//!    `FRAKTVLIZER_LOOKS_ENGINES=<n>` engines side by side, 4 by default).
//! 2. `cargo test -p fraktvlizer judge_the_looks -- --ignored --nocapture` replays the log: the
//!    profile alone, then each experiment on top of it, compared pick by pick.
//! 3. `cargo test -p fraktvlizer rhythm_is_repeatable -- --ignored --nocapture` measures the first
//!    looks twice, in opposite orders, and says how far each rhythm measure moves between runs
//!    against how far looks differ: a measure that moves as much between runs as between looks
//!    can't tell looks apart.
//!
//! All read the settings folder's log, or `FRAKTVLIZER_LOG`'s, as `replay_the_log` does. Run them
//! on a copy of the log: the caches are written beside it.

use super::log::{Event, Line};
use super::profile::{Judge, Replay, TUNED, key_of, replay, replay_with};
use super::*;
use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// The cache of `engine::Look`s, one `{"key", "look"}` line per look, beside the log.
const CACHE: &str = "jam-looks.jsonl";
/// Raised whenever `look_numbers` or `Look`'s measures change what a cached look means: the cache
/// keys hold it, so looks measured the old way are measured again.
const MEASURED: u32 = 1;
/// The cache of `engine::Rhythm`s, the same way.
const RHYTHM_CACHE: &str = "jam-rhythm.jsonl";
const RHYTHM: u32 = 2;
/// The cache of `engine::Picture`s, the same way.
const PICTURE_CACHE: &str = "jam-picture.jsonl";
const PICTURE: u32 = 1;

/// A look as the cache keeps it: today's `Look::measures`, then its `print`.
fn look_numbers(look: &engine::Look) -> Vec<f32> {
    look.measures().iter().map(|(_, value)| *value).chain(look.print).collect()
}

fn rhythm_numbers(rhythm: &engine::Rhythm) -> Vec<f32> {
    rhythm.values().iter().map(|(_, value)| *value).collect()
}

fn picture_numbers(picture: &engine::Picture) -> Vec<f32> {
    picture.values().iter().map(|(_, value)| *value).collect()
}

/// The cache key of a look: the Transition left out, as `land` drops it from a picked look.
fn keyed(kind: &str, clip: &Clip) -> u64 {
    let clip = Clip { transition: None, ..clip.clone() };
    key_of(&format!("{kind}/{}", serde_json::to_string(&clip).unwrap_or_default()))
}

fn key(clip: &Clip) -> u64 {
    keyed(&MEASURED.to_string(), clip)
}

fn rhythm_key(clip: &Clip) -> u64 {
    keyed(&format!("rhythm{RHYTHM}"), clip)
}

fn picture_key(clip: &Clip) -> u64 {
    keyed(&format!("picture{PICTURE}"), clip)
}

fn log_dir() -> PathBuf {
    std::env::var_os("FRAKTVLIZER_LOG").map(PathBuf::from).or_else(crate::files::settings_dir).expect("a settings folder")
}

fn read_cache(dir: &Path, file: &str) -> HashMap<u64, Vec<f32>> {
    #[derive(serde::Deserialize)]
    struct Entry {
        key: u64,
        look: Vec<f32>,
    }
    let text = std::fs::read_to_string(dir.join(file)).unwrap_or_default();
    text.lines().filter_map(|line| serde_json::from_str::<Entry>(line).ok()).map(|entry| (entry.key, entry.look)).collect()
}

/// The three caches.
#[derive(Default)]
struct Measures {
    looks: HashMap<u64, Vec<f32>>,
    rhythms: HashMap<u64, Vec<f32>>,
    pictures: HashMap<u64, Vec<f32>>,
}

/// Where each kind of number sits in `Measures::of`.
const TODAY: std::ops::Range<usize> = 0..8;
const RHYTHMS: std::ops::Range<usize> = 14..23;
// 23..25: motion and flicker that miss the beat, worked out (`Measures::of`): the groove strip's
// amount times what of it is not locked to the beat (step 1's "erratic", in git history)
const PICTURES: std::ops::Range<usize> = 25..38;
/// What closeness measures a look by: today's measures, the print and the picture, never the
/// rhythm, which carried nothing on old or new picks and would wash out every distance.
fn close_numbers() -> Vec<usize> {
    (0..14).chain(PICTURES).collect()
}

impl Measures {
    fn read(dir: &Path) -> Measures {
        Measures { looks: read_cache(dir, CACHE), rhythms: read_cache(dir, RHYTHM_CACHE), pictures: read_cache(dir, PICTURE_CACHE) }
    }

    /// `clip`'s numbers, `names()` in order: the `Look`, the `Rhythm`, the two erratic ones, then the
    /// `Picture`; None unless all are measured.
    fn of(&self, clip: &Clip) -> Option<Vec<f32>> {
        let mut numbers = self.looks.get(&key(clip))?.clone();
        numbers.extend(self.rhythms.get(&rhythm_key(clip))?);
        let at = |name: &str| RHYTHMS.start + engine::Rhythm::default().values().iter().position(|(named, _)| *named == name).unwrap_or(0);
        let erratic = |amount: &str, lock: &str| numbers[at(amount)] * (1.0 - numbers[at(lock)]);
        numbers.extend([erratic("motion", "motion lock"), erratic("flicker", "flicker lock")]);
        numbers.extend(self.pictures.get(&picture_key(clip))?);
        Some(numbers)
    }
}

fn names() -> Vec<String> {
    let today = engine::Look::default().measures().map(|(name, _)| name.to_string());
    let print = (0..engine::FINGERPRINT).map(|at| format!("print {at}"));
    let rhythm = engine::Rhythm::default().values().map(|(name, _)| name.to_string());
    let erratic = ["erratic motion", "erratic flicker"].map(String::from);
    let picture = engine::Picture::default().values().map(|(name, _)| name.to_string());
    today.into_iter().chain(print).chain(rhythm).chain(erratic).chain(picture).collect()
}

/// Every look of the log's rounds that a tile was picked from (only picks are judged), with the
/// look each started from, once each, oldest first; only generator clips (Jam plays nothing else,
/// and a video would start a player). A round is known by its seed within its run (`Start`).
fn offered(lines: &[Line]) -> Vec<Clip> {
    let (mut run, mut picked) = (0, std::collections::HashSet::new());
    for line in lines {
        match &line.event {
            Event::Start => run += 1,
            Event::Pick { seed, tile, .. } if *tile < 8 => _ = picked.insert((run, *seed)),
            _ => {}
        }
    }
    let (mut seen, mut out) = (std::collections::HashSet::new(), Vec::new());
    run = 0;
    for line in lines {
        if matches!(line.event, Event::Start) {
            run += 1;
        }
        let Event::Round { seed, look, tiles, .. } = &line.event else { continue };
        if !picked.contains(&(run, *seed)) {
            continue;
        }
        for clip in look.as_deref().into_iter().chain(tiles.iter().filter_map(|tile| tile.clip.as_ref())) {
            if GENERATORS.iter().any(|def| def.name == clip.generator) && seen.insert(key(clip)) {
                out.push(clip.clone());
            }
        }
    }
    out
}

/// An engine of the looks' size on a device of its own.
fn new_engine() -> engine::Engine {
    let gpu = engine::Gpu::open();
    engine::Engine::new(gpu.device, gpu.queue, engine::PREVIEW_SIZE.0, engine::PREVIEW_SIZE.1)
}

#[test]
#[ignore]
fn remeasure_the_log() {
    let dir = log_dir();
    let lines = log::read(&dir);
    let cached = Measures::read(&dir);
    let missing = |clip: &Clip| {
        !cached.looks.contains_key(&key(clip))
            || !cached.rhythms.contains_key(&rhythm_key(clip))
            || !cached.pictures.contains_key(&picture_key(clip))
    };
    let todo: Vec<Clip> = offered(&lines).into_iter().filter(|clip| missing(clip)).collect();
    let most = std::env::var("FRAKTVLIZER_LOOKS_MAX").ok().and_then(|most| most.parse().ok()).unwrap_or(usize::MAX);
    println!(
        "{} looks and {} rhythms cached, {} looks to measure, measuring {}",
        cached.looks.len(),
        cached.rhythms.len(),
        todo.len(),
        todo.len().min(most)
    );
    let todo: Vec<Clip> = todo.into_iter().take(most).collect();
    // engines side by side, each with a device of its own: one alone leaves the GPU idle while it
    // reads frames back and works out the numbers. 4 measured fastest on an M-series Mac; a guess elsewhere.
    let engines = std::env::var("FRAKTVLIZER_LOOKS_ENGINES").ok().and_then(|engines| engines.parse().ok()).unwrap_or(4);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let (send, measures) = std::sync::mpsc::channel();
    let open = |file: &str| std::fs::OpenOptions::new().create(true).append(true).open(dir.join(file)).expect("the cache opens");
    let mut files = [open(CACHE), open(RHYTHM_CACHE), open(PICTURE_CACHE)];
    let started = std::time::Instant::now();
    let mut measured = 0;
    std::thread::scope(|scope| {
        for _ in 0..engines {
            let (send, next, todo, cached) = (send.clone(), &next, &todo, &cached);
            scope.spawn(move || {
                let mut engine = new_engine();
                while let Some(clip) = todo.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    // Engine::new builds pipelines as they are asked for, so None is a look that can't draw
                    if !cached.looks.contains_key(&key(clip))
                        && let Some(look) = engine.measure_unpaced(clip)
                    {
                        send.send((0, key(clip), look_numbers(&look))).expect("the writer waits");
                    }
                    if !cached.rhythms.contains_key(&rhythm_key(clip))
                        && let Some(rhythm) = engine.measure_rhythm(clip)
                    {
                        send.send((1, rhythm_key(clip), rhythm_numbers(&rhythm))).expect("the writer waits");
                    }
                    if !cached.pictures.contains_key(&picture_key(clip))
                        && let Some(look) = engine.measure_unpaced(clip)
                    {
                        send.send((2, picture_key(clip), picture_numbers(&look.picture))).expect("the writer waits");
                    }
                }
            });
        }
        drop(send);
        for (cache, key, numbers) in measures {
            writeln!(files[cache], "{}", serde_json::json!({ "key": key, "look": numbers })).expect("the cache is written");
            measured += 1;
            if measured % 500 == 0 {
                let each = started.elapsed().as_secs_f32() / measured as f32;
                println!("{measured} measures written, {each:.3} s each");
            }
        }
    });
    println!("{measured} measures written in {:.0} s", started.elapsed().as_secs_f32());
}

#[test]
#[ignore]
fn rhythm_is_repeatable() {
    let lines = log::read(&log_dir());
    let most = std::env::var("FRAKTVLIZER_LOOKS_MAX").ok().and_then(|most| most.parse().ok()).unwrap_or(400);
    let looks: Vec<Clip> = offered(&lines).into_iter().take(most).collect();
    // a fresh engine each way, the second in the opposite order, so state one look leaves for the
    // next shows as a difference
    let started = std::time::Instant::now();
    let mut engine = new_engine();
    let forth: Vec<Option<engine::Rhythm>> = looks.iter().map(|clip| engine.measure_rhythm(clip)).collect();
    let each = started.elapsed().as_secs_f32() / looks.len() as f32;
    let mut engine = new_engine();
    let mut back: Vec<Option<engine::Rhythm>> = looks.iter().rev().map(|clip| engine.measure_rhythm(clip)).collect();
    back.reverse();
    let pairs: Vec<(engine::Rhythm, engine::Rhythm)> = forth.into_iter().zip(back).filter_map(|(a, b)| Some((a?, b?))).collect();
    println!("{} looks, {each:.3} s a look on one engine without rests", pairs.len());
    println!("              spread   apart   apart/spread   correlation");
    for at in 0..engine::Rhythm::default().values().len() {
        let value = |rhythm: &engine::Rhythm| rhythm.values()[at].1;
        let n = pairs.len().max(1) as f32;
        let mean = |of: &dyn Fn(&(engine::Rhythm, engine::Rhythm)) -> f32| pairs.iter().map(of).sum::<f32>() / n;
        let (ma, mb) = (mean(&|pair| value(&pair.0)), mean(&|pair| value(&pair.1)));
        let spread = mean(&|pair| (value(&pair.0) - ma).abs());
        let apart = mean(&|pair| (value(&pair.0) - value(&pair.1)).abs());
        let cov = mean(&|pair| (value(&pair.0) - ma) * (value(&pair.1) - mb));
        let deviation = |m: f32, of: &dyn Fn(&(engine::Rhythm, engine::Rhythm)) -> f32| (mean(&|pair| (of(pair) - m).powi(2))).sqrt();
        let correlation = cov / (deviation(ma, &|pair| value(&pair.0)) * deviation(mb, &|pair| value(&pair.1))).max(1e-9);
        let name = engine::Rhythm::default().values()[at].0;
        println!("{name:12} {spread:8.4} {apart:7.4} {:12.3} {correlation:13.3}", apart / spread.max(1e-9));
    }
}

/// Scores nothing, but only where every look of the round is measured: the profile alone on the
/// picks an experiment can judge, which is what it must beat.
struct Covered<'a> {
    measures: &'a Measures,
}

impl Judge for Covered<'_> {
    fn scores(&mut self, live: Option<&Clip>, tiles: &[Option<Clip>], _: &[f32]) -> Option<Vec<f32>> {
        let known = |clip: Option<&Clip>| clip.and_then(|clip| self.measures.of(clip)).is_some();
        (known(live) && tiles.iter().all(|tile| known(tile.as_ref()))).then(|| vec![0.0; tiles.len()])
    }
}

// An experiment's settings, set before its first run on the log and never tuned on it: the log
// has no picks left over to judge a tuned setting on.
/// Each measure falls into one of this many bins, cut where the looks offered are evenly shared: a
/// bin can be liked where a straight weight can't (the picks lean to middling contrast and detail).
const BINS: usize = 5;
/// How hard closeness's fit holds its weight towards nothing, in picks' worth; the binned ones go
/// by the live shape's (`shape::SHRINK`), since they share its fit. Chosen on made-up logs,
/// never the real one: at the profile's 3, 75 weights on 120 picks of noise lost 0.27 log points
/// a pick (`a_binned_judge_learns_nothing_from_noise`); at 10 under 0.2, and a planted liking is
/// still found (`a_binned_judge_learns_what_the_profile_cannot_see`: 92% top 3; 30: 90%, 100: 77%).
const SHRINK: f32 = 10.0;
/// Picks between fits, after `FIT_ALWAYS` (as the profile's).
const REFIT: usize = 20;
const FIT_ALWAYS: usize = 200;
const FIT_STEPS: usize = 10;

/// An experiment: a weight per bin of each measure it uses, fitted to the picks before (a
/// conditional logit) on top of the profile's scores, so it learns only what the profile misses.
struct Binned<'a> {
    measures: &'a Measures,
    /// Which numbers of `Measures::of` it uses.
    using: Vec<usize>,
    /// For every number of `Measures::of`, where its bins are cut.
    cuts: &'a [Vec<f32>],
    weights: Vec<f32>,
    /// Each pick: the profile's scores, each tile's bins, the tile picked.
    picks: Vec<super::shape::Chosen>,
    /// The round asked about last, until its pick comes.
    asked: Option<(Vec<f32>, Vec<Vec<usize>>)>,
    since_fit: usize,
}

impl<'a> Binned<'a> {
    fn new(measures: &'a Measures, cuts: &'a [Vec<f32>], using: impl IntoIterator<Item = usize>) -> Binned<'a> {
        let using: Vec<usize> = using.into_iter().collect();
        let weights = vec![0.0; using.len() * BINS];
        Binned { measures, using, cuts, weights, picks: Vec::new(), asked: None, since_fit: 0 }
    }

    fn bins(&self, numbers: &[f32]) -> Vec<usize> {
        let bin = |at: usize| self.cuts[at].iter().filter(|cut| numbers[at] > **cut).count();
        self.using.iter().enumerate().map(|(place, at)| place * BINS + bin(*at)).collect()
    }

    /// The weights that best explain the picks so far: the live shape's fit (`shape::fit`), so
    /// what is judged here is what Autopilot learns.
    fn fit(&mut self) {
        super::shape::fit(&self.picks, &mut self.weights);
    }

    /// The weights as lines, a measure with its bins low to high.
    fn learnt(&self) -> Vec<String> {
        let names = names();
        let line = |place: usize, at: &usize| {
            let weights: Vec<String> =
                self.weights[place * BINS..(place + 1) * BINS].iter().map(|weight| format!("{weight:+.2}")).collect();
            format!("  {:13} {}", names[*at], weights.join(" "))
        };
        self.using.iter().enumerate().map(|(place, at)| line(place, at)).collect()
    }
}

impl Judge for Binned<'_> {
    fn scores(&mut self, live: Option<&Clip>, tiles: &[Option<Clip>], profile: &[f32]) -> Option<Vec<f32>> {
        live.and_then(|live| self.measures.of(live))?;
        let options: Vec<Vec<usize>> =
            tiles.iter().map(|tile| Some(self.bins(&self.measures.of(tile.as_ref()?)?))).collect::<Option<_>>()?;
        let scores = options.iter().map(|bins| bins.iter().map(|bin| self.weights[*bin]).sum()).collect();
        self.asked = Some((profile.to_vec(), options));
        Some(scores)
    }

    fn take(&mut self, line: &Line) {
        let (Some((profile, options)), Event::Pick { tile, .. }) = (self.asked.take(), &line.event) else { return };
        self.picks.push(super::shape::Chosen { base: profile, options, picked: *tile, sign: 1.0 });
        self.since_fit += 1;
        if self.picks.len() <= FIT_ALWAYS || self.since_fit >= REFIT {
            self.fit();
            self.since_fit = 0;
        }
    }
}

/// For every number of `Measures::of`, the cuts that share the looks evenly among `BINS` bins.
fn cuts(measures: &Measures, looks: &[Clip]) -> Vec<Vec<f32>> {
    let all: Vec<Vec<f32>> = looks.iter().filter_map(|clip| measures.of(clip)).collect();
    (0..names().len())
        .map(|at| {
            let mut values: Vec<f32> = all.iter().map(|numbers| numbers[at]).collect();
            values.sort_by(f32::total_cmp);
            (1..BINS).map(|bin| values.get(bin * values.len() / BINS).copied().unwrap_or(0.0)).collect()
        })
        .collect()
}

/// The mean and its standard error.
fn mean_and_error(values: &[f32]) -> (f32, f32) {
    let n = values.len().max(1) as f32;
    let mean = values.iter().sum::<f32>() / n;
    let spread = values.iter().map(|value| (value - mean).powi(2)).sum::<f32>() / (n - 1.0).max(1.0);
    (mean, (spread / n).sqrt())
}

/// An experiment against the profile alone on the same picks: its top 3, and its log chance per
/// pick less the profile's, over all picks, the picks before `held_out` (Unix ms) and those after.
/// The rule, set before step 2's run: it adds if the picks after `held_out`, made after its settings
/// were fixed, gain over two errors.
fn compare(name: &str, judged: &Replay, alone: &Replay, held_out: u64) -> bool {
    assert_eq!(judged.times, alone.times, "both judged the same picks");
    let gains: Vec<(f32, u64)> = judged.chances.iter().zip(&alone.chances).zip(&judged.times).map(|((a, b), at)| (a - b, *at)).collect();
    let part = |after: bool| -> Vec<f32> { gains.iter().filter(|(_, at)| (*at >= held_out) == after).map(|(gain, _)| *gain).collect() };
    let all: Vec<f32> = gains.iter().map(|(gain, _)| *gain).collect();
    let ((every, every_error), (before, before_error), (after, after_error)) =
        (mean_and_error(&all), mean_and_error(&part(false)), mean_and_error(&part(true)));
    // a gain this small is no finding however sure (closeness's first run passed the rule at +0.0014)
    let too_small = after.abs() < 0.01;
    let adds = after > 2.0 * after_error && !too_small;
    println!(
        "{name:28} {:5.1}%   {every:+.4} ± {every_error:.4}   {before:+.4} ± {before_error:.4}   {after:+.4} ± {after_error:.4}   {}",
        100.0 * judged.top3_rate(),
        if adds {
            "adds"
        } else if too_small {
            "too small"
        } else {
            "-"
        }
    );
    adds
}

/// For every number of `Measures::of`, its values over all looks, sorted: a value's rank among them.
fn sorted_values(measures: &Measures, looks: &[Clip]) -> Vec<Vec<f32>> {
    let all: Vec<Vec<f32>> = looks.iter().filter_map(|clip| measures.of(clip)).collect();
    (0..names().len())
        .map(|at| {
            let mut values: Vec<f32> = all.iter().map(|numbers| numbers[at]).collect();
            values.sort_by(f32::total_cmp);
            values
        })
        .collect()
}

// Closeness's settings, each fixed by a rule before its first run (step 2, 2026-11-18).
/// Looks remembered; the oldest go first.
const KEPT: usize = 3000;
/// Looks remembered this recently don't count: in Jam the live look is mostly the last pick and
/// Shape and Motion tiles lie next to it, so recent picks would score a tile by how small a jump
/// it is (step 3's question), not by taste.
const RECENT: u64 = 10 * 60 * 1000;
/// Likeness a tile needs in all before what it is like counts fully (as `Combos`' `PRIOR`): a
/// lineage of 70 near-same looks sets a local average, it doesn't count 70 times.
const CLOSE_PRIOR: f32 = 1.0;
/// The kernel's width: the median distance from a look to its `NEIGHBOUR`th nearest.
const NEIGHBOUR: usize = 10;

/// A look's closeness numbers as ranks among all looks (0..1): motion, detail and flicker have
/// long tails, and in raw numbers a few extreme looks would set every distance.
fn ranked(sorted: &[Vec<f32>], numbers: &[f32]) -> Vec<f32> {
    close_numbers()
        .into_iter()
        .map(|at| sorted[at].partition_point(|value| *value < numbers[at]) as f32 / sorted[at].len().max(1) as f32)
        .collect()
}

fn distance_squared(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum()
}

/// The median distance from a look to its `NEIGHBOUR`th nearest, over a spread of the looks.
fn kernel_width(vectors: &[Vec<f32>]) -> f32 {
    let others: Vec<&Vec<f32>> = vectors.iter().step_by((vectors.len() / 2000).max(1)).collect();
    let mut widths: Vec<f32> = vectors
        .iter()
        .step_by((vectors.len() / 300).max(1))
        .map(|look| {
            let mut apart: Vec<f32> = others.iter().map(|other| distance_squared(look, other)).filter(|apart| *apart > 0.0).collect();
            apart.sort_by(f32::total_cmp);
            apart.get(NEIGHBOUR - 1).copied().unwrap_or(1.0).sqrt()
        })
        .collect();
    widths.sort_by(f32::total_cmp);
    widths.get(widths.len() / 2).copied().unwrap_or(1.0)
}

/// The round asked about last, until its pick comes: the profile's scores, each tile's ranked
/// numbers and closeness.
struct Asked {
    profile: Vec<f32>,
    vectors: Vec<Vec<f32>>,
    close: Vec<f32>,
}

/// An experiment: a tile scores by the worth of the looks it is close to, in the picture vector.
/// A pick counts +1 for the tile picked and −1/7 for each passed over, so the score is what the
/// user picks out of what Jam offers, not what Jam tends to offer. One weight, fitted on top of
/// the profile's scores.
struct Close<'a> {
    measures: &'a Measures,
    sorted: &'a [Vec<f32>],
    width: f32,
    /// Leave out looks remembered within `RECENT` (false only to see how much of the score is the jump).
    recent_left_out: bool,
    /// Each look remembered: its ranked numbers, its worth and when.
    kept: std::collections::VecDeque<(Vec<f32>, f32, u64)>,
    now: u64,
    asked: Option<Asked>,
    picks: Vec<(Vec<f32>, Vec<f32>, usize)>,
    weight: f32,
    /// Each round asked: how far apart its tiles' closeness lies, and its profile scores (largest less smallest).
    spreads: Vec<(f32, f32)>,
}

impl<'a> Close<'a> {
    fn new(measures: &'a Measures, sorted: &'a [Vec<f32>], looks: &[Clip], recent_left_out: bool) -> Close<'a> {
        let vectors: Vec<Vec<f32>> = looks.iter().filter_map(|clip| Some(ranked(sorted, &measures.of(clip)?))).collect();
        let width = kernel_width(&vectors);
        Close {
            measures,
            sorted,
            width,
            recent_left_out,
            kept: Default::default(),
            now: 0,
            asked: None,
            picks: Vec::new(),
            weight: 0.0,
            spreads: Vec::new(),
        }
    }

    /// The worth of the remembered looks near `vector`, each by its kernel, over `CLOSE_PRIOR` plus their kernels.
    fn closeness(&self, vector: &[f32]) -> f32 {
        let (mut worth, mut near) = (0.0, 0.0);
        for (kept, value, at) in &self.kept {
            if self.recent_left_out && at + RECENT > self.now {
                continue;
            }
            let kernel = (-distance_squared(vector, kept) / (2.0 * self.width * self.width)).exp();
            (worth, near) = (worth + value * kernel, near + kernel);
        }
        worth / (CLOSE_PRIOR + near)
    }

    /// The one weight: Newton steps on the picks so far, held towards nothing by `SHRINK`.
    fn fit(&mut self) {
        for _ in 0..FIT_STEPS {
            let (mut slope, mut curve) = (-SHRINK * self.weight, SHRINK);
            for (profile, close, picked) in &self.picks {
                let scores: Vec<f32> = profile.iter().zip(close).map(|(base, close)| base + self.weight * close).collect();
                let top = scores.iter().copied().fold(f32::MIN, f32::max);
                let chances: Vec<f32> = scores.iter().map(|score| (score - top).exp()).collect();
                let whole: f32 = chances.iter().sum();
                let mean: f32 = chances.iter().zip(close).map(|(chance, close)| chance / whole * close).sum();
                let spread: f32 = chances.iter().zip(close).map(|(chance, close)| chance / whole * (close - mean).powi(2)).sum();
                (slope, curve) = (slope + close[*picked] - mean, curve + spread);
            }
            self.weight += (slope / curve).clamp(-2.0, 2.0);
        }
    }
}

impl Judge for Close<'_> {
    fn scores(&mut self, live: Option<&Clip>, tiles: &[Option<Clip>], profile: &[f32]) -> Option<Vec<f32>> {
        live.and_then(|live| self.measures.of(live))?;
        let vectors: Vec<Vec<f32>> =
            tiles.iter().map(|tile| Some(ranked(self.sorted, &self.measures.of(tile.as_ref()?)?))).collect::<Option<_>>()?;
        let close: Vec<f32> = vectors.iter().map(|vector| self.closeness(vector)).collect();
        let spread = |values: &[f32]| values.iter().copied().fold(f32::MIN, f32::max) - values.iter().copied().fold(f32::MAX, f32::min);
        self.spreads.push((spread(&close), spread(profile)));
        let scores = close.iter().map(|close| self.weight * close).collect();
        self.asked = Some(Asked { profile: profile.to_vec(), vectors, close });
        Some(scores)
    }

    fn take(&mut self, line: &Line) {
        self.now = line.at;
        let (Some(Asked { profile, vectors, close }), Event::Pick { tile, .. }) = (self.asked.take(), &line.event) else { return };
        let passed = -1.0 / (vectors.len() - 1).max(1) as f32;
        for (at, vector) in vectors.into_iter().enumerate() {
            self.kept.push_back((vector, if at == *tile { 1.0 } else { passed }, line.at));
        }
        while self.kept.len() > KEPT {
            self.kept.pop_front();
        }
        self.picks.push((profile, close, *tile));
        if self.picks.len() <= FIT_ALWAYS || self.picks.len().is_multiple_of(REFIT) {
            self.fit();
        }
    }
}

/// Of the picks made more than once from a round showing the same eight looks, how often the same
/// tile was picked again; and whether a Back came between (a Back says the first pick was wrong, so
/// those disagree on purpose). The only test-retest the log holds.
fn repeats(lines: &[Line]) -> (usize, usize, usize, usize) {
    let mut rounds: HashMap<u64, u64> = HashMap::new();
    let mut picked: HashMap<u64, (usize, bool)> = HashMap::new();
    let (mut after_back, mut agreed_after_back, mut plain, mut agreed_plain) = (0, 0, 0, 0);
    for line in lines {
        match &line.event {
            Event::Start => (rounds, picked) = (HashMap::new(), HashMap::new()),
            Event::Round { seed, tiles, .. } if tiles.iter().all(|tile| tile.clip.is_some()) => {
                let looks: Vec<u64> = tiles.iter().filter_map(|tile| tile.clip.as_ref()).map(key).collect();
                rounds.insert(*seed, key_of(&format!("{looks:?}")));
            }
            Event::Back { .. } => picked.values_mut().for_each(|(_, backed)| *backed = true),
            Event::Pick { seed, tile, .. } if *tile < 8 => {
                let Some(round) = rounds.get(seed) else { continue };
                if let Some((before, backed)) = picked.insert(*round, (*tile, false)) {
                    let same = (before == *tile) as usize;
                    if backed {
                        (after_back, agreed_after_back) = (after_back + 1, agreed_after_back + same);
                    } else {
                        (plain, agreed_plain) = (plain + 1, agreed_plain + same);
                    }
                }
            }
            _ => {}
        }
    }
    (plain, agreed_plain, after_back, agreed_after_back)
}

/// The cache against what the app measured while it played (`Tile::look`, from 2026-11-17): per
/// measure, how far apart on average and how well they go together. Far apart would mean the
/// offline engine sees other pictures than the app did, and the judge would learn the wrong looks.
fn agrees_with_the_app(lines: &[Line], cache: &HashMap<u64, Vec<f32>>) {
    let names = engine::Look::default().measures().map(|(name, _)| name);
    let mut pairs: Vec<Vec<(f32, f32)>> = vec![Vec::new(); names.len()];
    for line in lines {
        let Event::Round { tiles, .. } = &line.event else { continue };
        for tile in tiles {
            let (Some(clip), Some(logged)) = (&tile.clip, &tile.look) else { continue };
            let Some(again) = cache.get(&key(clip)) else { continue };
            pairs.iter_mut().zip(logged.iter().zip(again)).for_each(|(pairs, (logged, again))| pairs.push((*logged, *again)));
        }
    }
    println!("measured again against the app's, {} tiles:", pairs[0].len());
    for (name, pairs) in names.iter().zip(&pairs) {
        let n = pairs.len().max(1) as f32;
        let mean = |of: &dyn Fn(&(f32, f32)) -> f32| pairs.iter().map(of).sum::<f32>() / n;
        let (ma, mb) = (mean(&|pair| pair.0), mean(&|pair| pair.1));
        let cov = mean(&|pair| (pair.0 - ma) * (pair.1 - mb));
        let (va, vb) = (mean(&|pair| (pair.0 - ma).powi(2)), mean(&|pair| (pair.1 - mb).powi(2)));
        let apart = mean(&|pair| (pair.0 - pair.1).abs());
        println!("  {name:9} mean {ma:.3} / {mb:.3}, apart {apart:.4}, correlation {:.3}", cov / (va * vb).sqrt().max(1e-9));
    }
}

#[test]
#[ignore]
fn judge_the_looks() {
    let dir = log_dir();
    let favourites: Vec<crate::favourites::Favourite> = crate::files::read_setting(Some(&dir), crate::favourites::FILE);
    let lines = log::read(&dir);
    let measures = Measures::read(&dir);
    let wanted = offered(&lines);
    let cached = wanted.iter().filter(|clip| measures.of(clip).is_some()).count();
    println!("{} lines; {} of the {} looks of rounds picked from are measured every way", lines.len(), cached, wanted.len());
    agrees_with_the_app(&lines, &measures.looks);
    let (every, since) = (replay(&favourites, &lines, 0), replay(&favourites, &lines, TUNED));
    println!("the profile: every pick {} picks, top 3 {:.1}%; since tuned {} picks", every.picks, 100.0 * every.top3_rate(), since.picks);
    // `FRAKTVLIZER_JUDGE_FROM=<Unix ms>`: the picks after it are held out, reported on their own.
    // Every replay learns from all picks in order; only the report splits.
    let held_out = std::env::var("FRAKTVLIZER_JUDGE_FROM").ok().and_then(|from| from.parse().ok()).unwrap_or(u64::MAX);
    let alone = replay_with(&favourites, &lines, 0, Some(&mut Covered { measures: &measures }));
    assert_eq!(alone.picks + alone.unscored, every.picks, "every pick is either judged or left out");
    let after = alone.times.iter().filter(|at| **at >= held_out).count();
    println!(
        "measured: {} picks, {after} of them held out; top 3 {:.1}%, likelihood {:.3}; rules alone 37.5%, -2.079",
        alone.picks,
        100.0 * alone.top3_rate(),
        alone.mean_likelihood()
    );
    let (cuts, sorted) = (cuts(&measures, &wanted), sorted_values(&measures, &wanted));
    println!("on top of the profile            top 3   gain a pick (log chance)   before held out    held out");
    println!("{:28} {:5.1}%", "profile alone", 100.0 * alone.top3_rate());
    // step 2's experiments, set before its first run (2026-11-18); step 1's are in git history
    let binned: [(&str, Vec<usize>); 3] = [
        ("today's measures in bins", TODAY.collect()),
        ("picture in bins", PICTURES.collect()),
        ("today's and picture in bins", TODAY.chain(PICTURES).collect()),
    ];
    let mut learnt = Vec::new();
    // the live shape's cuts (`jam::shape::SHAPE`) in place of this log's, House taste off
    let mut fixed = cuts.clone();
    for (at, (_, house, _)) in TODAY.chain(PICTURES).zip(super::shape::SHAPE) {
        fixed[at] = house.to_vec();
    }
    let mut judge = Binned::new(&measures, &fixed, TODAY.chain(PICTURES));
    compare("both, the house's cuts", &replay_with(&favourites, &lines, 0, Some(&mut judge)), &alone, held_out);
    for (name, using) in binned {
        let mut judge = Binned::new(&measures, &cuts, using);
        let judged = replay_with(&favourites, &lines, 0, Some(&mut judge));
        compare(name, &judged, &alone, held_out);
        if name == "picture in bins" {
            learnt.push(format!("what {name} learnt, by bin from least to most:"));
            learnt.extend(judge.learnt());
        }
    }
    for (name, recent_left_out) in [("closeness", true), ("closeness, recent kept", false)] {
        let mut judge = Close::new(&measures, &sorted, &wanted, recent_left_out);
        let judged = replay_with(&favourites, &lines, 0, Some(&mut judge));
        compare(name, &judged, &alone, held_out);
        // closeness can only show anything if it tells a round's tiles apart: its spread against the profile's
        let median = |mut values: Vec<f32>| {
            values.sort_by(f32::total_cmp);
            values.get(values.len() / 2).copied().unwrap_or(0.0)
        };
        let (close, profile) = (
            median(judge.spreads.iter().map(|spread| spread.0 * judge.weight.abs()).collect()),
            median(judge.spreads.iter().map(|spread| spread.1).collect()),
        );
        learnt.push(format!(
            "{name}: kernel width {:.3}, weight {:+.3}; a round's tiles apart by {close:.4} (weighted) against the profile's {profile:.3}",
            judge.width, judge.weight
        ));
    }
    println!("the gap between the two closeness rows is the jump from the live look, if closeness tells tiles apart at all");
    learnt.iter().for_each(|line| println!("{line}"));
    let (plain, agreed_plain, after_back, agreed_after_back) = repeats(&lines);
    let share = |agreed: usize, of: usize| 100.0 * agreed as f32 / of.max(1) as f32;
    println!(
        "a round's eight looks picked from again: {plain} times with no Back between, the same tile {:.0}%; {after_back} after a Back, {:.0}%",
        share(agreed_plain, plain),
        share(agreed_after_back, after_back)
    );
}

/// Two looks that differ only in their Transition share a key; a different look gets another; a
/// look and its rhythm have keys of their own.
#[test]
fn a_look_is_cached_by_what_it_shows() {
    let look = Clip::new("Tunnel");
    let with_transition = Clip { transition: Some(Default::default()), ..look.clone() };
    assert_eq!(key(&look), key(&with_transition));
    assert_ne!(key(&look), key(&Clip::new("Plasma")));
    assert_ne!(key(&look), rhythm_key(&look));
}

/// How many numbers the three caches hold together: `rounds`' `numbers` gives them in that order.
const RAW: usize = 36;

/// Eight sources a round, each a look of its own, the picked one by `pick`; measures as
/// `numbers(round, tile)`.
fn rounds(count: u64, pick: impl Fn(u64) -> usize, numbers: impl Fn(u64, usize) -> Vec<f32>) -> (Vec<Line>, Measures) {
    let sources = ["Plasma", "Bars", "Rings", "Checker", "Waves", "Grid", "Lines", "Clouds"];
    let look = |round: u64, tile: usize| Clip { name: Some(format!("{round}/{tile}")), ..Clip::new(sources[tile]) };
    let live = Clip::new("Tunnel");
    let mut measures = Measures::default();
    let mut keep = |clip: &Clip, numbers: Vec<f32>| {
        measures.looks.insert(key(clip), numbers[..RHYTHMS.start].to_vec());
        measures.rhythms.insert(rhythm_key(clip), numbers[RHYTHMS].to_vec());
        measures.pictures.insert(picture_key(clip), numbers[RHYTHMS.end..].to_vec());
    };
    keep(&live, vec![0.0; RAW]);
    let mut lines = Vec::new();
    for round in 0..count {
        let tiles: Vec<log::Tile> = (0..8)
            .map(|tile| {
                keep(&look(round, tile), numbers(round, tile));
                log::Tile {
                    kind: "Source".into(),
                    vibe: "Drop".into(),
                    label: String::new(),
                    features: vec![format!("source:{}", sources[tile])],
                    clip: Some(look(round, tile)),
                    look: None,
                    picture: None,
                    passed: None,
                    chance: None,
                }
            })
            .collect();
        let event = Event::Round {
            seed: round,
            heat: 0.35,
            colour: 0.3,
            light: 0.0,
            focus: None,
            locks: [false; 4],
            base: "Tunnel".into(),
            look: Some(Box::new(live.clone())),
            tiles,
            steered: None,
            music: None,
            scheme: Vec::new(),
        };
        let tile = pick(round);
        let pick = Event::Pick { seed: round, tile, label: String::new(), features: Vec::new(), clip: Some(Box::new(look(round, tile))) };
        lines.extend([Line { at: round * 60_000, event }, Line { at: round * 60_000 + 20_000, event: pick }]);
    }
    (lines, measures)
}

/// The profile alone on the covered picks is the profile alone: a `Covered` judge with every look
/// measured leaves the replay's numbers as they were, and with nothing measured judges nothing.
#[test]
fn a_judge_that_adds_nothing_changes_nothing() {
    let (lines, measures) = rounds(30, |round| (round % 3) as usize, |_, _| vec![0.0; RAW]);
    let alone = replay(&[], &lines, 0);
    let judged = replay_with(&[], &lines, 0, Some(&mut Covered { measures: &measures }));
    assert_eq!((alone.picks, alone.top3, alone.ranks, &alone.chances), (judged.picks, judged.top3, judged.ranks, &judged.chances));
    assert!(alone.picks > 0 && judged.unscored == 0);
    let none = replay_with(&[], &lines, 0, Some(&mut Covered { measures: &Measures::default() }));
    assert_eq!((none.picks, none.unscored), (0, alone.picks));
}

/// Picks of the tile whose motion lock is the highest, wherever it falls among the sources, which
/// the profile can't see: the rhythm experiment learns it and ranks those picks higher.
#[test]
fn a_binned_judge_learns_what_the_profile_cannot_see() {
    // a tile per round, at no fixed place, has the highest motion lock
    let locked = |round: u64| (key_of(&round.to_string()) % 8) as usize;
    let numbers = |round: u64, tile: usize| {
        let mut numbers = vec![0.5; RAW];
        numbers[RHYTHMS.start] = if tile == locked(round) { 0.95 } else { 0.1 + 0.1 * ((round as usize + tile) % 5) as f32 };
        numbers
    };
    let (lines, measures) = rounds(80, locked, numbers);
    let looks: Vec<Clip> = lines
        .iter()
        .filter_map(|line| if let Event::Round { tiles, .. } = &line.event { Some(tiles) } else { None })
        .flatten()
        .filter_map(|tile| tile.clip.clone())
        .collect();
    let cuts = cuts(&measures, &looks);
    let alone = replay_with(&[], &lines, 0, Some(&mut Covered { measures: &measures }));
    let mut judge = Binned::new(&measures, &cuts, RHYTHMS);
    let judged = replay_with(&[], &lines, 0, Some(&mut judge));
    assert!(judged.top3_rate() > alone.top3_rate() + 0.3, "{} against {}", judged.top3_rate(), alone.top3_rate());
    assert!(compare("planted", &judged, &alone, 0));
}

/// Measures that say nothing about the picks: the fit keeps its weights small and costs the
/// replay next to nothing (the first fit ran off to weights of +12 and lost 25 log points a pick).
#[test]
fn a_binned_judge_learns_nothing_from_noise() {
    let place = |round: u64| (key_of(&format!("pick {round}")) % 8) as usize;
    let numbers = |round: u64, tile: usize| (0..RAW).map(|at| (key_of(&format!("{round}/{tile}/{at}")) % 1000) as f32 / 1000.0).collect();
    let (lines, measures) = rounds(120, place, numbers);
    let looks: Vec<Clip> = lines
        .iter()
        .filter_map(|line| if let Event::Round { tiles, .. } = &line.event { Some(tiles) } else { None })
        .flatten()
        .filter_map(|tile| tile.clip.clone())
        .collect();
    let cuts = cuts(&measures, &looks);
    let alone = replay_with(&[], &lines, 0, Some(&mut Covered { measures: &measures }));
    let mut judge = Binned::new(&measures, &cuts, TODAY.chain(RHYTHMS));
    let judged = replay_with(&[], &lines, 0, Some(&mut judge));
    assert!(judge.weights.iter().all(|weight| weight.abs() < 1.0), "{:?}", judge.weights);
    let lost = (alone.likelihood - judged.likelihood) / alone.picks as f32;
    assert!(lost < 0.2, "{lost} a pick");
}

/// The looks of `lines`' rounds, for the cuts and ranks.
fn looks_of(lines: &[Line]) -> Vec<Clip> {
    let rounds =
        lines.iter().filter_map(|line| if let Event::Round { look, tiles, .. } = &line.event { Some((look, tiles)) } else { None });
    rounds.flat_map(|(look, tiles)| look.as_deref().cloned().into_iter().chain(tiles.iter().filter_map(|tile| tile.clip.clone()))).collect()
}

/// Picks of the tile nearest a spot in the picture's numbers, wherever it falls among the
/// sources: closeness finds it from the picks made before.
#[test]
fn closeness_learns_where_the_picks_lie() {
    let picked = |round: u64| (key_of(&format!("pick {round}")) % 8) as usize;
    let numbers = |round: u64, tile: usize| -> Vec<f32> {
        let noise = |at: usize| (key_of(&format!("{round}/{tile}/{at}")) % 1000) as f32 / 1000.0;
        (0..RAW).map(|at| if tile == picked(round) && at >= RHYTHMS.end { 0.85 + 0.1 * noise(at) } else { noise(at) }).collect()
    };
    let (lines, measures) = rounds(150, picked, numbers);
    let looks = looks_of(&lines);
    let sorted = sorted_values(&measures, &looks);
    let alone = replay_with(&[], &lines, 0, Some(&mut Covered { measures: &measures }));
    let mut judge = Close::new(&measures, &sorted, &looks, true);
    let judged = replay_with(&[], &lines, 0, Some(&mut judge));
    assert!(judge.weight > 1.0, "{}", judge.weight);
    assert!(judged.top3_rate() > alone.top3_rate() + 0.3, "{} against {}", judged.top3_rate(), alone.top3_rate());
}

/// Numbers that say nothing about the picks: closeness keeps its weight small and costs the replay
/// next to nothing.
#[test]
fn closeness_learns_nothing_from_noise() {
    let picked = |round: u64| (key_of(&format!("pick {round}")) % 8) as usize;
    let numbers = |round: u64, tile: usize| (0..RAW).map(|at| (key_of(&format!("{round}/{tile}/{at}")) % 1000) as f32 / 1000.0).collect();
    let (lines, measures) = rounds(150, picked, numbers);
    let looks = looks_of(&lines);
    let sorted = sorted_values(&measures, &looks);
    let alone = replay_with(&[], &lines, 0, Some(&mut Covered { measures: &measures }));
    let mut judge = Close::new(&measures, &sorted, &looks, true);
    let judged = replay_with(&[], &lines, 0, Some(&mut judge));
    let lost = (alone.likelihood - judged.likelihood) / alone.picks as f32;
    assert!(judge.weight.abs() < 1.0 && lost < 0.1, "weight {}, {lost} a pick", judge.weight);
}

/// What measuring costs live: `Engine::measure`, paced as on the looks thread, over the first
/// `FRAKTVLIZER_LOOKS_MAX` (100) logged looks, on one engine.
/// `cargo test -p fraktvlizer measuring_costs -- --ignored --nocapture`
#[test]
#[ignore]
fn measuring_costs() {
    let lines = log::read(&log_dir());
    let most = std::env::var("FRAKTVLIZER_LOOKS_MAX").ok().and_then(|most| most.parse().ok()).unwrap_or(100);
    let looks: Vec<Clip> = offered(&lines).into_iter().take(most).collect();
    let mut engine = new_engine();
    // a first pass builds the pipelines, so the timed one measures only measuring
    looks.iter().for_each(|clip| _ = engine.measure(clip));
    let started = std::time::Instant::now();
    let measured = looks.iter().filter(|clip| engine.measure(clip).is_some()).count();
    println!("{measured} looks, {:.3} s a look, paced", started.elapsed().as_secs_f32() / measured.max(1) as f32);
}

/// Autopilot's table (`jam::shape::SHAPE`), fitted on every pick of the log: today's measures and
/// the picture in bins on top of the profile, each measure's weights centred so an average look
/// scores 0. Prints the Rust source to paste over the table, and how far the score moves a tile
/// against the live look in the rounds picked from (Autopilot fails a tile on taste at −0.62).
/// `cargo test -p fraktvlizer shape_table -- --ignored --nocapture`
#[test]
#[ignore]
fn shape_table() {
    let dir = log_dir();
    let favourites: Vec<crate::favourites::Favourite> = crate::files::read_setting(Some(&dir), crate::favourites::FILE);
    let lines = log::read(&dir);
    let measures = Measures::read(&dir);
    let wanted = offered(&lines);
    let cuts = cuts(&measures, &wanted);
    let using: Vec<usize> = TODAY.chain(PICTURES).collect();
    let mut judge = Binned::new(&measures, &cuts, using.clone());
    let judged = replay_with(&favourites, &lines, 0, Some(&mut judge));
    let names = names();
    println!("// fitted on {} picks", judged.picks);
    println!("pub(crate) const SHAPE: &[(&str, [f32; BINS - 1], [f32; BINS])] = &[");
    let mut centred = Vec::new();
    for (place, at) in using.iter().enumerate() {
        let weights = &judge.weights[place * BINS..(place + 1) * BINS];
        let mean = weights.iter().sum::<f32>() / BINS as f32;
        let weights: Vec<f32> = weights.iter().map(|weight| weight - mean).collect();
        let list = |values: &[f32]| values.iter().map(|value| format!("{value:.4}")).collect::<Vec<_>>().join(", ");
        println!("    (\"{}\", [{}], [{}]),", names[*at], list(&cuts[*at]), list(&weights));
        centred.push(weights);
    }
    println!("];");
    // how far the score moves tiles against the live look
    let score = |numbers: &[f32]| -> f32 {
        using.iter().enumerate().map(|(place, at)| centred[place][cuts[*at].iter().filter(|cut| numbers[*at] > **cut).count()]).sum()
    };
    let mut moves: Vec<f32> = Vec::new();
    for line in &lines {
        let Event::Round { look: Some(live), tiles, .. } = &line.event else { continue };
        let Some(live) = measures.of(live) else { continue };
        for tile in tiles.iter().filter_map(|tile| tile.clip.as_ref()).filter_map(|clip| measures.of(clip)) {
            moves.push(score(&tile) - score(&live));
        }
    }
    moves.sort_by(f32::total_cmp);
    let at = |share: f32| moves.get((share * moves.len() as f32) as usize).copied().unwrap_or(0.0);
    println!(
        "tile against live, {} tiles: 5% {:+.2}, 25% {:+.2}, median {:+.2}, 75% {:+.2}, 95% {:+.2}; below -0.5: {:.1}%",
        moves.len(),
        at(0.05),
        at(0.25),
        at(0.5),
        at(0.75),
        at(0.95),
        100.0 * moves.iter().filter(|value| **value < -0.5).count() as f32 / moves.len().max(1) as f32
    );
}

/// Fatigue, as a judge: whether a tile brings back what
/// played or was offered in the last `RECENT`. Three marks a tile may carry, a weight each, fitted
/// with the profile's scores held fixed (`shape::fit`), so the replay learns whether "seen it"
/// counts for or against a tile. All settings fixed before the first run (2026-11-19).
#[derive(Default)]
struct Recent {
    /// Sources and chains that played (a round's look, a pick, an auto pick), and sources offered,
    /// each with when.
    played: Vec<(u64, String, Vec<String>)>,
    offered: Vec<(u64, String)>,
    now: u64,
    weights: Vec<f32>,
    picks: Vec<super::shape::Chosen>,
    asked: Option<(Vec<f32>, Vec<Vec<usize>>)>,
}

/// The marks: the tile's source played lately, its chain did, its source was offered lately.
const RECENT_MARKS: [&str; 3] = ["source played lately", "chain played lately", "source offered lately"];

impl Recent {
    fn chain(clip: &Clip) -> Vec<String> {
        let mut kinds: Vec<String> = clip.effects.iter().map(|effect| effect.kind.clone()).collect();
        kinds.sort();
        kinds
    }

    fn play(&mut self, at: u64, clip: &Clip) {
        self.played.push((at, clip.generator.clone(), Recent::chain(clip)));
    }

    /// The marks of `tile` against `live`, from what happened within `RECENT` before now.
    fn marks(&self, live: Option<&Clip>, tile: &Clip) -> Vec<usize> {
        let lately = |at: u64| self.now.saturating_sub(at) <= RECENT;
        let chain = Recent::chain(tile);
        let new_source = live.is_none_or(|live| live.generator != tile.generator);
        let new_chain = live.is_none_or(|live| Recent::chain(live) != chain);
        let mut marks = Vec::new();
        if new_source && self.played.iter().any(|(at, source, _)| lately(*at) && *source == tile.generator) {
            marks.push(0);
        }
        if new_chain && !chain.is_empty() && self.played.iter().any(|(at, _, played)| lately(*at) && *played == chain) {
            marks.push(1);
        }
        if new_source && self.offered.iter().any(|(at, source)| lately(*at) && *source == tile.generator) {
            marks.push(2);
        }
        marks
    }
}

impl Judge for Recent {
    fn scores(&mut self, live: Option<&Clip>, tiles: &[Option<Clip>], profile: &[f32]) -> Option<Vec<f32>> {
        let options: Vec<Vec<usize>> = tiles.iter().map(|tile| Some(self.marks(live, tile.as_ref()?))).collect::<Option<_>>()?;
        self.weights.resize(RECENT_MARKS.len(), 0.0);
        let scores = options.iter().map(|marks| marks.iter().map(|mark| self.weights[*mark]).sum()).collect();
        self.asked = Some((profile.to_vec(), options));
        Some(scores)
    }

    fn take(&mut self, line: &Line) {
        self.now = line.at;
        match &line.event {
            Event::Start => (self.played, self.offered) = (Vec::new(), Vec::new()),
            Event::Round { look, tiles, .. } => {
                if let Some(look) = look {
                    self.play(line.at, look);
                }
                // the round's own tiles are no "lately" for itself: a Reroll offers them again later
                let sources: Vec<String> = tiles.iter().filter_map(|tile| Some(tile.clip.as_ref()?.generator.clone())).collect();
                self.offered.retain(|(at, _)| line.at.saturating_sub(*at) <= RECENT);
                self.offered.extend(sources.into_iter().map(|source| (line.at + 1, source)));
            }
            Event::Pick { clip: Some(clip), .. } | Event::Auto { clip: Some(clip), .. } => self.play(line.at, clip),
            _ => {}
        }
        self.played.retain(|(at, ..)| line.at.saturating_sub(*at) <= RECENT);
        let (Some((profile, options)), Event::Pick { tile, .. }) = (self.asked.take(), &line.event) else { return };
        self.picks.push(super::shape::Chosen { base: profile, options, picked: *tile, sign: 1.0 });
        if self.picks.len() <= FIT_ALWAYS || self.picks.len().is_multiple_of(REFIT) {
            super::shape::fit(&self.picks, &mut self.weights);
        }
    }
}

/// Step 3's fatigue against the profile alone, on the log alone (no measures needed).
/// `FRAKTVLIZER_JUDGE_FROM=<Unix ms>` holds out the picks after it, as `judge_the_looks`.
/// `cargo test -p fraktvlizer judge_the_recent -- --ignored --nocapture`
#[test]
#[ignore]
fn judge_the_recent() {
    let dir = log_dir();
    let favourites: Vec<crate::favourites::Favourite> = crate::files::read_setting(Some(&dir), crate::favourites::FILE);
    let lines = log::read(&dir);
    let held_out = std::env::var("FRAKTVLIZER_JUDGE_FROM").ok().and_then(|from| from.parse().ok()).unwrap_or(TUNED);
    let alone = replay(&favourites, &lines, 0);
    let mut judge = Recent::default();
    let judged = replay_with(&favourites, &lines, 0, Some(&mut judge));
    println!("on top of the profile            top 3   gain a pick (log chance)   before held out    held out");
    println!("{:28} {:5.1}%", "profile alone", 100.0 * alone.top3_rate());
    compare("played or offered lately", &judged, &alone, held_out);
    let marked =
        |mark: usize| judge.picks.iter().map(|pick| pick.options.iter().filter(|marks| marks.contains(&mark)).count()).sum::<usize>();
    let picked = |mark: usize| judge.picks.iter().filter(|pick| pick.options[pick.picked].contains(&mark)).count();
    for (at, name) in RECENT_MARKS.iter().enumerate() {
        println!(
            "  {name:24} weight {:+.3}; on {} of {} tiles, {} of {} picks",
            judge.weights.get(at).copied().unwrap_or(0.0),
            marked(at),
            8 * judge.picks.len(),
            picked(at),
            judge.picks.len()
        );
    }
}
