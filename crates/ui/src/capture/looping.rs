//! Loops: where a video repeats itself, and a copy of it cut there so its end runs into its start.
//! The video is decoded small (`SIDE` × `SIDE`, its shape squeezed, which no comparison minds),
//! every pair of frames compared, and the longest stretch whose seam changes the picture no more
//! than one ordinary frame does is cut out by ffmpeg in the file's format. Takes get one beside
//! them (Capture › Loop), any video on demand (Make a loop in the browser's Media tab, Capture's
//! Files strip).
//!
//! A seam is judged with its neighbours, so motion carries over it as well as the picture: a loop
//! of frames `start..end` must have frame `end` like `start`, `end - 1` like `start - 1` and
//! `end + 1` like `start + 1`. Its cost is measured against the median change from one frame to
//! the next, so a calm show and a busy one are judged alike. Smooth the seam blends the loop's
//! last `BLEND_SECONDS` into the frames just before its start, where the best match is not clean.
use super::record::{ERRORS_KEPT, Format, last_line, name, run_to_end};
use engine::program::{self, Program};
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// What a loop is asked to be: written in `format` at `quality` (an index of its qualities),
/// its seam blended when not clean, and in place of the video it is made from with `only`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Looping {
    pub format: Format,
    pub quality: usize,
    pub smooth: bool,
    pub only: bool,
}

/// A loop found: frames `start..end` of `frames` at `fps`, its seam's cost as a share of an
/// ordinary frame's change, and the frames at its end blended into those before its start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
    pub seam: f32,
    pub blend: usize,
    pub fps: f64,
    pub frames: usize,
}

impl Found {
    pub fn seconds(&self) -> f64 {
        (self.end - self.start) as f64 / self.fps.max(1.0)
    }
}

/// The side of the frames compared, in pixels: on a 30 s take at 60 fps the matches it found were
/// the ones a 270 × 338 comparison picked (2026-12-15), at a fifth of the work.
const SIDE: usize = 32;

/// The numbers a frame is compared by: RGB of `SIDE` × `SIDE`.
const DIMS: usize = SIDE * SIDE * 3;

/// The longest video a loop is looked for in: every pair of frames is compared, which at 60 fps
/// grows to some 80 GFLOP for two minutes (a few seconds on a thread, at worst).
const MOST_SECONDS: f32 = 120.0;

/// The shortest loop worth making.
const SHORTEST_SECONDS: f64 = 2.0;

/// A seam passes while its cost is at most this many ordinary frames' change; with Smooth the
/// seam, which hides some of what is left, `SMOOTH_PASS`. Guesses, from one take (2026-12-15):
/// its 27.58 s loop cost 0.88 and the next longer one 1.44.
const PLAIN_PASS: f32 = 1.0;
const SMOOTH_PASS: f32 = 1.5;

/// Below this cost a seam is clean and is never blended, so a loop of a picture that repeats
/// exactly stays its own frames. A guess.
const CLEAN: f32 = 0.5;

/// How long the blend over a seam runs.
const BLEND_SECONDS: f64 = 0.1;

/// Once the longest passing loop is found, shorter ones within this much are tried too, and the
/// one with the cleanest seam is taken: the longest that passes can be one that only just does,
/// a frame or two from a far cleaner one.
const NEARBY_SECONDS: f64 = 0.25;

/// The difference of two frames: the root of the mean of their squared differences.
fn distance(a: &[f32], b: &[f32]) -> f32 {
    // eight sums side by side, so the loop vectorises
    let mut sums = [0.0f32; 8];
    let ((whole_a, rest_a), (whole_b, rest_b)) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    for (x, y) in whole_a.iter().zip(whole_b) {
        for k in 0..8 {
            let d = x[k] - y[k];
            sums[k] += d * d;
        }
    }
    let rest: f32 = rest_a.iter().zip(rest_b).map(|(x, y)| (x - y) * (x - y)).sum();
    ((sums.iter().sum::<f32>() + rest) / a.len().max(1) as f32).sqrt()
}

fn median(mut values: Vec<f32>) -> f32 {
    values.sort_by(f32::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

/// The longest loop in `frames` (each `dims` numbers) at `fps` whose seam passes, the cleanest
/// one nearby; None when none of at least `SHORTEST_SECONDS` does. With `smooth` the loop starts
/// late enough to blend its end into the frames before its start.
pub fn search(frames: &[f32], dims: usize, fps: f64, smooth: bool) -> Option<Found> {
    let n = frames.len() / dims.max(1);
    let frame = |k: usize| &frames[k * dims..(k + 1) * dims];
    if n < 8 {
        return None;
    }
    let ordinary = median((0..n - 1).map(|k| distance(frame(k), frame(k + 1))).collect());
    let blend = if smooth { ((fps * BLEND_SECONDS).round() as usize).max(2) } else { 0 };
    let limit = ordinary * if smooth { SMOOTH_PASS } else { PLAIN_PASS } + 1e-6;
    // the seam reads a frame either side, so a start of 1 at least, and the end's neighbour must be there
    let first = blend.max(1);
    let shortest = ((fps * SHORTEST_SECONDS).ceil() as usize).max(2);
    let longest = n.checked_sub(first + 2)?;
    if longest < shortest {
        return None;
    }
    // the best start for a loop of `length` frames, with its cost
    let best_at = |length: usize| -> Option<(f32, usize)> {
        let last = n - 2 - length;
        if last < first {
            return None;
        }
        let along: Vec<f32> = (first - 1..=last + 1).map(|i| distance(frame(i), frame(i + length))).collect();
        (first..=last)
            .map(|i| ((along[i - first] + along[i - first + 1] + along[i - first + 2]) / 3.0, i))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    };
    // lengths from the longest down, a batch at a time over every core, until one passes
    let cores = std::thread::available_parallelism().map_or(1, |cores| cores.get());
    let batch = cores * 4;
    let mut length = longest;
    let passed = loop {
        let lengths: Vec<usize> = (0..batch).map_while(|k| length.checked_sub(k)).filter(|l| *l >= shortest).collect();
        if lengths.is_empty() {
            return None;
        }
        let costs = in_parallel(&lengths, cores, &best_at);
        if let Some(at) = lengths.iter().zip(&costs).position(|(_, cost)| cost.is_some_and(|(cost, _)| cost <= limit)) {
            break lengths[at];
        }
        length = lengths[lengths.len() - 1].checked_sub(1)?;
    };
    let nearby = (fps * NEARBY_SECONDS).round() as usize;
    // longest first: of equal seams `min_by` keeps the first, the longer loop
    let lengths: Vec<usize> = (passed.saturating_sub(nearby).max(shortest)..=passed).rev().collect();
    let costs = in_parallel(&lengths, cores, &best_at);
    let (length, (cost, start)) = (lengths.iter().zip(costs))
        .filter_map(|(length, cost)| cost.filter(|(cost, _)| *cost <= limit).map(|cost| (*length, cost)))
        .min_by(|a, b| a.1.0.total_cmp(&b.1.0))?;
    let seam = if ordinary > 0.0 { cost / ordinary } else { 0.0 };
    let blend = if seam > CLEAN { blend } else { 0 };
    Some(Found { start, end: start + length, seam, blend, fps, frames: n })
}

/// `work` for each of `items`, spread over `threads`, in their order.
fn in_parallel<T: Copy + Sync, R: Send>(items: &[T], threads: usize, work: &(impl Fn(T) -> R + Sync)) -> Vec<R> {
    let chunk = items.len().div_ceil(threads.max(1)).max(1);
    std::thread::scope(|scope| {
        let handles: Vec<_> =
            items.chunks(chunk).map(|part| scope.spawn(move || part.iter().map(|item| work(*item)).collect::<Vec<R>>())).collect();
        // a panicking chunk panics here too, on the loop's own thread, which reads it as a failed loop
        handles.into_iter().flat_map(|handle| handle.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
    })
}

/// `path` as ffmpeg is given it: marked as a file, so a name starting with `-` is no option.
fn input(path: &Path) -> OsString {
    let mut marked = OsString::from("file:");
    marked.push(path);
    marked
}

/// The first video stream's frames a second from what ffmpeg says about its input:
/// "…, 1080x1350, 32991 kb/s, 60 fps, 60 tbr, …", else its tbr.
fn frame_rate(log: &str) -> Option<f64> {
    let line = log.lines().find(|line| line.contains("Video:"))?;
    let rate = |unit: &str| {
        line.split(',')
            .find_map(|part| part.trim().strip_suffix(unit)?.trim().parse::<f64>().ok())
            .filter(|fps| fps.is_finite() && *fps > 0.0)
    };
    rate(" fps").or_else(|| rate(" tbr"))
}

/// What ffmpeg says about `video` as its input. Blocks while it reads the header.
fn about(video: &Path) -> Result<String, String> {
    let out = program::command(Program::Ffmpeg)
        .args(["-hide_banner", "-nostdin", "-i"])
        .arg(input(video))
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("ffmpeg did not start: {e}"))?;
    Ok(String::from_utf8_lossy(&out.stderr).into_owned())
}

/// Every frame of `video` at `SIDE` × `SIDE`, its numbers 0..1, one frame after another.
fn small_frames(video: &Path, fps: f64) -> Result<Vec<f32>, String> {
    let mut command = program::command(Program::Ffmpeg);
    command.args(["-hide_banner", "-loglevel", "error", "-nostdin", "-i"]).arg(input(video));
    command.args(["-an", "-sn", "-vf", &format!("scale={SIDE}:{SIDE}:flags=area,format=rgb24"), "-f", "rawvideo", "-"]);
    command.stdin(Stdio::null()).stdout(Stdio::piped());
    let mut child = program::Child::spawn(Program::Ffmpeg, &mut command, ERRORS_KEPT, "ffmpeg errors")
        .map_err(|not| not.say("ffmpeg did not start"))?;
    let stdout = child.take_stdout().ok_or("ffmpeg gave no output")?;
    // a header that lied about the length cannot fill the memory: a frame past the most is refused
    let most = ((MOST_SECONDS as f64 + 1.0) * fps) as u64 * DIMS as u64;
    let mut bytes = Vec::new();
    stdout.take(most + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > most {
        child.kill();
        return Err(format!("it runs over {} s", MOST_SECONDS as u32));
    }
    let (status, said) = child.wait();
    if !status.map_err(|e| e.to_string())?.success() {
        return Err(last_line(&said));
    }
    Ok(bytes.into_iter().map(|byte| byte as f32 / 255.0).collect())
}

/// The filter after the cut and the encoder's arguments for a loop in `format`. No colour
/// conversion: the frames come as the file has them, and ffmpeg tags the loop as they are.
fn written(format: Format, quality: usize) -> (&'static str, Vec<String>) {
    let quality = quality.min(format.qualities().len() - 1);
    let (finish, args): (&str, Vec<&str>) = match format {
        // 4:2:0 needs even sides, which another program's file need not have
        Format::H264 => (
            ",crop=trunc(iw/2)*2:trunc(ih/2)*2",
            vec![
                "-c:v",
                "libx264",
                "-preset",
                "medium",
                "-crf",
                ["14", "18", "23"][quality],
                "-pix_fmt",
                "yuv420p",
                "-movflags",
                "+faststart",
            ],
        ),
        Format::ProRes => {
            let (profile, pixels) = [("4", "yuv444p10le"), ("3", "yuv422p10le"), ("2", "yuv422p10le")][quality];
            ("", vec!["-c:v", "prores_ks", "-profile:v", profile, "-pix_fmt", pixels])
        }
        Format::Hap => (",pad=ceil(iw/4)*4:ceil(ih/4)*4", vec!["-c:v", "hap", "-format", ["hap_q", "hap"][quality]]),
    };
    (finish, args.into_iter().map(String::from).collect())
}

/// ffmpeg's filter graph for `found`, ending in `[out]`: the loop's frames, and with a blend its
/// last `blend` frames mixed toward the frames just before its start, more with each frame, so
/// its last frame leads into its first as the frame before the start did.
fn graph(found: &Found, finish: &str) -> String {
    let Found { start, end, blend, .. } = *found;
    let trim = |from: usize, to: usize| format!("trim=start_frame={from}:end_frame={to},setpts=PTS-STARTPTS");
    if blend == 0 {
        return format!("[0:v]{}{finish}[out]", trim(start, end));
    }
    let (head, tail, before) = (trim(start, end - blend), trim(end - blend, end), trim(start - blend, start));
    format!(
        "[0:v]split=3[a][b][c];[a]{head}[head];[b]{tail}[tail];[c]{before}[before];\
         [tail][before]blend=all_expr='A+(B-A)*(N+1)/{}'[mixed];[head][mixed]concat=n=2:v=1:a=0{finish}[out]",
        blend + 1
    )
}

/// Cut `found` out of `video` into `to`, in `format`; no sound (a loop's sound would not loop).
fn cut(video: &Path, to: &Path, found: &Found, format: Format, quality: usize) -> Result<(), String> {
    let (finish, args) = written(format, quality);
    let mut command = program::command(Program::Ffmpeg);
    command.args(["-hide_banner", "-loglevel", "error", "-y", "-nostdin", "-i"]).arg(input(video));
    command.args(["-filter_complex", &graph(found, finish), "-map", "[out]", "-an"]).args(args).arg(to);
    run_to_end(&mut command).inspect_err(|_| {
        let _ = std::fs::remove_file(to);
    })
}

/// Where the loop of `video` goes: beside it, "_loop" after its name, numbered if taken.
fn loop_path(video: &Path, format: Format) -> PathBuf {
    let stem = video.file_stem().map_or_else(|| "video".into(), |stem| stem.to_string_lossy().into_owned());
    let folder = video.parent().unwrap_or(Path::new(""));
    let mut path = folder.join(format!("{stem}_loop.{}", format.extension()));
    let mut number = 2;
    while path.exists() {
        path = folder.join(format!("{stem}_loop-{number}.{}", format.extension()));
        number += 1;
    }
    path
}

/// Find the longest loop in `video` and write it beside it; None when it holds no clean one.
/// Blocks for seconds: call it on a thread.
pub fn make(video: &Path, looping: Looping) -> Result<Option<(PathBuf, Found)>, String> {
    if let Some(seconds) = engine::probe(&video.to_string_lossy())
        && seconds > MOST_SECONDS + 0.5
    {
        return Err(format!("it runs {:.0} s, and loops are looked for in videos up to {} s", seconds, MOST_SECONDS as u32));
    }
    let fps = frame_rate(&about(video)?).ok_or("ffmpeg found no video in it")?;
    let frames = small_frames(video, fps)?;
    let Some(found) = search(&frames, DIMS, fps, looping.smooth) else { return Ok(None) };
    let path = loop_path(video, looping.format);
    cut(video, &path, &found, looping.format, looping.quality)?;
    Ok(Some((path, found)))
}

/// What the status bar says of a loop made: its length against the video's, and its seam.
pub fn said(found: &Found) -> String {
    let whole = found.frames as f64 / found.fps.max(1.0);
    let blended = if found.blend > 0 { ", blended" } else { "" };
    format!("a {:.2} s loop of the {:.2} s, its seam {:.1}× a frame's change{blended}", found.seconds(), whole, found.seam)
}

/// Make a loop of any `video` (Make a loop), and say how it went: the message, with the folder a
/// click on it opens.
pub fn of_file(video: &Path, looping: Looping) -> Result<String, String> {
    match make(video, looping) {
        Ok(Some((path, found))) => Ok(format!("Saved {}, {}", name(&path), said(&found))),
        Ok(None) => Ok(format!(
            "{} holds no clean loop of {} s or more: its picture never comes back to where it was",
            name(video),
            SHORTEST_SECONDS
        )),
        Err(e) => Err(format!("No loop of {}: {e}", name(video))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of `dims` numbers for a moment `t` of a pattern that repeats every `period` frames,
    /// with a little of `noise` in it (sparkle that never repeats).
    fn frame_at(t: usize, period: usize, dims: usize, noise: f32, seed: &mut u32) -> Vec<f32> {
        let phase = (t % period) as f32 / period as f32 * std::f32::consts::TAU;
        (0..dims)
            .map(|k| {
                *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let sparkle = (*seed >> 8) as f32 / (1u32 << 24) as f32 - 0.5;
                0.5 + 0.4 * (phase + k as f32 * 0.37).sin() + noise * sparkle
            })
            .collect()
    }

    fn video(frames: usize, period: usize, noise: f32) -> Vec<f32> {
        let mut seed = 7;
        (0..frames).flat_map(|t| frame_at(t, period, 48, noise, &mut seed)).collect()
    }

    #[test]
    fn the_longest_loop_is_a_whole_number_of_periods() {
        // 10 s at 30 fps of a pattern that repeats every 2.3 s: four periods fit
        let found = search(&video(300, 69, 0.02), 48, 30.0, false).expect("a loop");
        assert_eq!(found.end - found.start, 4 * 69, "{found:?}");
        assert_eq!(found.blend, 0);
        assert!(found.seam < PLAIN_PASS, "{found:?}");
    }

    #[test]
    fn an_exact_repeat_is_never_blended() {
        let found = search(&video(300, 69, 0.0), 48, 30.0, true).expect("a loop");
        assert_eq!(found.end - found.start, 4 * 69);
        assert_eq!(found.blend, 0, "a clean seam stays the video's own frames");
        assert!(found.start >= 3, "room before the start to blend into");
    }

    #[test]
    fn a_picture_that_never_comes_back_has_no_loop() {
        // a ramp that only climbs
        let frames: Vec<f32> = (0..200).flat_map(|t| (0..48).map(move |k| (t as f32 / 200.0 + k as f32 * 0.001).min(1.0))).collect();
        assert_eq!(search(&frames, 48, 30.0, false), None);
        assert_eq!(search(&frames[..48 * 5], 48, 30.0, false), None, "too short to loop");
    }

    #[test]
    fn a_still_picture_loops_whole() {
        let frames = vec![0.3; 48 * 120];
        let found = search(&frames, 48, 30.0, false).expect("a loop");
        assert_eq!((found.start, found.end), (1, 118));
    }

    #[test]
    fn the_frame_rate_is_read_from_what_ffmpeg_says() {
        let log = "  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709, progressive), 1080x1350, \
                   32991 kb/s, 60 fps, 60 tbr, 15360 tbn (default)\n  Stream #0:1: Audio: aac";
        assert_eq!(frame_rate(log), Some(60.0));
        assert_eq!(frame_rate("Video: hap, rgb0, 640x360, 29.97 tbr, 30k tbn"), Some(29.97));
        assert_eq!(frame_rate("Audio: aac, 48000 Hz"), None);
    }

    #[test]
    fn a_blended_seam_mixes_toward_the_frames_before_the_start() {
        let found = Found { start: 20, end: 1675, seam: 1.2, blend: 6, fps: 60.0, frames: 1800 };
        let graph = graph(&found, "");
        assert!(graph.contains("[a]trim=start_frame=20:end_frame=1669"), "{graph}");
        assert!(graph.contains("[b]trim=start_frame=1669:end_frame=1675"), "{graph}");
        assert!(graph.contains("[c]trim=start_frame=14:end_frame=20"), "{graph}");
        assert!(graph.contains("(N+1)/7") && graph.ends_with("[out]"), "{graph}");
        let plain = Found { blend: 0, ..found };
        assert_eq!(super::graph(&plain, ",x"), "[0:v]trim=start_frame=20:end_frame=1675,setpts=PTS-STARTPTS,x[out]");
    }

    /// Make a loop of any video, blended where needed, and print what was found:
    /// `FRAKTVLIZER_LOOP=<video> cargo test -p fraktvlizer loop_a_video -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn loop_a_video() {
        let Some(video) = std::env::var_os("FRAKTVLIZER_LOOP") else { return };
        let started = std::time::Instant::now();
        let looping = Looping { format: Format::H264, quality: 0, smooth: true, only: false };
        println!("{:?} in {:.1} s", of_file(Path::new(&video), looping), started.elapsed().as_secs_f32());
    }

    /// A loop through the real ffmpeg: a made-up video that repeats every 1.5 s, a little noise on
    /// it, comes back cut to whole periods, blended and not. Needs ffmpeg:
    /// `cargo test -p fraktvlizer a_loop_is_cut_from_a_real_video -- --ignored`.
    #[test]
    #[ignore]
    fn a_loop_is_cut_from_a_real_video() {
        let folder = std::env::temp_dir().join(format!("fraktvlizer-loop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let video = folder.join("take.mp4");
        // a hue that turns round every 1.5 s and a dot crossing the frame every 1.5 s, 7 s at 30 fps
        let mut command = program::command(Program::Ffmpeg);
        command.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i"]);
        command.arg(
            "color=c=red:s=160x120:r=30:d=7,hue=h=t*240,drawbox=x='mod(t,1.5)/1.5*140':y=50:w=20:h=20:c=white:t=fill,noise=alls=4:allf=t",
        );
        command.args(["-c:v", "libx264", "-pix_fmt", "yuv420p"]).arg(&video);
        run_to_end(&mut command).unwrap();
        for smooth in [false, true] {
            let looping = Looping { format: Format::H264, quality: 1, smooth, only: false };
            let (path, found) = make(&video, looping).unwrap().expect("a loop");
            assert_eq!((found.end - found.start) % 45, 0, "{found:?}");
            assert!(found.end - found.start >= 135, "{found:?}");
            let frames = small_frames(&path, 30.0).unwrap();
            assert_eq!(frames.len() / DIMS, found.end - found.start, "the file holds the loop's frames");
        }
        let _ = std::fs::remove_dir_all(&folder);
    }
}
