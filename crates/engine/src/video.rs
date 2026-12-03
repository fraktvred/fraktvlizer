//! Video frames for clips that play a file. HAP files are read here, in-process (`hap.rs`): their
//! frames are GPU textures already, and each goes from the file into a compressed texture. Every
//! other file is decoded by the `ffmpeg` program (with the system's hardware decoder where it has
//! one), run as a child process that writes the file's own frames, unscaled up to `MAX_WIDTH`, as
//! YUV 4:2:0 to a pipe (`yuv4mpegpipe`, whose header says the size); the GPU converts, scales and
//! letterboxes them (`VIDEO_FRAGMENT` in wgsl.rs). A thread reads them up to the time the clip's
//! transport wants (`Player::want`) and keeps that frame for the renderer. Seeking, a loop and
//! reverse play start ffmpeg again at the time wanted (`-ss`); a HAP file reads the frame wanted.
//!
//! ffmpeg plays any file on all three platforms with no code of ours per codec, at the cost of a
//! copy of every frame through a pipe and the CPU: for many clips at full resolution, HAP.
use crate::program::{self, Program};
use std::io::{BufRead, Read};
use std::process::Stdio;
use std::sync::{Arc, Condvar, Mutex};

/// Frames wider than this are scaled down by ffmpeg, on the GPU on macOS and Windows (`Scale`),
/// elsewhere on the CPU, which costs; smaller ones come as they are. A pipe moves 1.5 bytes per
/// pixel per frame.
const MAX_WIDTH: u32 = 1920;

/// Where ffmpeg scales a file wider than `MAX_WIDTH`: on the CPU (None), or decoded and scaled on
/// the GPU and then fetched to memory as the format given (`nv12`, or `p010le` for more than 8 bits).
/// 12 s of 4K60 H.264 on an M3 Pro (2026-11-14): 4.8 s of ffmpeg's CPU scaling on the CPU, 1.1 s
/// with VideoToolbox, 2.6 s sent unscaled for the GPU to scale.
type Scale = Option<(Gpu, &'static str)>;

/// A GPU decoder and scaler of ffmpeg's.
///
/// On Windows (2026-11-14, RTX 3080, ffmpeg 9.0.2, 12 s of 4K60 into `yuv4mpegpipe`, ffmpeg's own
/// CPU): H.264 5.0–6.9 s scaled on the CPU, 1.2–1.4 s with CUDA, 1.5–2.1 s with D3D12; 10-bit
/// HEVC 11.5–12.6 s on the CPU, 1.9–3.8 s with CUDA, while D3D12 cannot decode it at all.
/// Not used, measured: `scale_d3d11` fails to configure its output; `scale_vulkan` is as cheap as
/// CUDA but scales an H.264 4K frame's padded 2176 rows into 1080, so the picture is stretched
/// (27 dB against the CPU's, where CUDA and D3D12 give 50).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Gpu {
    VideoToolbox,
    /// NVIDIA cards only; on others it gives no frames and D3D12 is tried.
    Cuda,
    D3d12,
}

impl Gpu {
    /// The first to try on this system, if it has one.
    fn first() -> Option<Gpu> {
        if cfg!(target_os = "macos") {
            Some(Gpu::VideoToolbox)
        } else if cfg!(windows) {
            Some(Gpu::Cuda)
        } else {
            None
        }
    }

    /// The one to try when this gave no frames (a card or codec it cannot take); None: the CPU.
    fn next(self) -> Option<Gpu> {
        match self {
            Gpu::Cuda => Some(Gpu::D3d12),
            Gpu::VideoToolbox | Gpu::D3d12 => None,
        }
    }

    /// ffmpeg's `-hwaccel` arguments and the scale filter's name; the frames stay on the GPU until scaled.
    fn ffmpeg(self) -> ([&'static str; 4], &'static str) {
        match self {
            Gpu::VideoToolbox => (["-hwaccel", "videotoolbox", "-hwaccel_output_format", "videotoolbox_vld"], "scale_vt"),
            Gpu::Cuda => (["-hwaccel", "cuda", "-hwaccel_output_format", "cuda"], "scale_cuda"),
            Gpu::D3d12 => (["-hwaccel", "d3d12va", "-hwaccel_output_format", "d3d12"], "scale_d3d12"),
        }
    }
}

/// The bytes of one 4:2:0 frame of `size` (even on both sides): the luma plane, then U and V at
/// half width and height. The engine uploads it as is into one `R8Unorm` texture 1.5 times as
/// tall: 2.7 times fewer bytes through the pipe and to the GPU than RGBA, and no scaling or
/// conversion on the CPU (measured 2026-11-14, 1080p60 H.264 on an M3 Pro: ffmpeg 4.5 s of CPU per
/// 12 s of video scaling to 1280 × 720 RGBA, 1.2 s like this).
pub fn frame_bytes((width, height): (u32, u32)) -> usize {
    (width * height * 3 / 2) as usize
}

/// `path` as ffmpeg and ffprobe are given it: marked as a file. A show file is plain text that
/// travels, and a bare path that is a URL ("http://…", "concat:…") would have ffmpeg fetch it
/// when the clip plays; one starting with `-` would be read as an option.
fn input(path: &str) -> String {
    format!("file:{path}")
}

/// Frames a second the decoder hands out, whatever the file's own rate: frame k after a start at
/// `t` shows time `t + k / FPS`, so a time picks a frame without asking the file.
const FPS: f32 = 30.0;

/// Frames kept after they are shown, so a clip playing in reverse steps back through memory and
/// restarts the decoder only once per `CACHE / FPS` seconds. About 60 MB at 1280 × 720.
const CACHE: usize = 16;

/// A jump forward of more than this restarts the decoder at the new time instead of decoding up to it.
const JUMP: f32 = 1.0;

/// How long the file is, in seconds, from the "Duration: 00:01:02.50" line ffmpeg prints about
/// its input. ffmpeg rather than ffprobe, so a release bundles one program, not two. Blocks while
/// it reads the file's header: call it off the frame's path.
pub fn probe(path: &str) -> Option<f32> {
    if let Some(movie) = crate::hap::Movie::open(path) {
        return Some(movie.duration());
    }
    duration(&about(path)?)
}

/// What ffmpeg says about `path` as its input: its length and its streams. Blocks while it reads the file's header.
fn about(path: &str) -> Option<String> {
    let out = crate::program::command(Program::Ffmpeg)
        .args(["-hide_banner", "-nostdin", "-i", &input(path)])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&out.stderr).into_owned())
}

/// How the video pass turns a file's YUV into RGB (its `u.p`): the matrix's Kr and Kb, and 1 for
/// full range (0: limited, 16 to 235).
pub type Colour = [f32; 4];

/// The matrix (Kr, Kb) of the first video stream from what ffmpeg says about it
/// ("yuv420p(tv, bt709)", "yuvj420p(pc, bt470bg/unknown/unknown, progressive)"); None when the
/// file does not say. The first name ffmpeg prints is the matrix, then the primaries, which
/// agree with it where the matrix is unknown.
fn matrix(log: &str) -> Option<(f32, f32)> {
    let line = log.lines().find(|line| line.contains("Video:"))?;
    line.split(|c: char| !c.is_ascii_alphanumeric()).find_map(|word| match word {
        "bt709" => Some((0.2126, 0.0722)),
        "bt470bg" | "smpte170m" => Some((0.299, 0.114)),
        "bt2020nc" | "bt2020c" => Some((0.2627, 0.0593)),
        _ => None,
    })
}

/// How to scale `path`'s frames from what ffmpeg says about its first video stream
/// ("yuv420p10le(tv, progressive), 3840x2160"): on the GPU when it is wider than `MAX_WIDTH`, on
/// macOS with VideoToolbox, on Windows with CUDA, else D3D12. shortcut: Linux scales on the CPU
/// (`scale_cuda` would work there as on Windows, `scale_vaapi` for other cards; not tried).
fn scale(log: &str) -> Scale {
    let line = log.lines().find(|line| line.contains("Video:"))?;
    let wide = line
        .split([',', ' '])
        .filter_map(|word| word.split_once('x'))
        .any(|(w, h)| w.parse::<u32>().is_ok_and(|w| w > MAX_WIDTH) && h.parse::<u32>().is_ok_and(|h| h > 0));
    let deep = ["p10", "p12", "p16"].iter().any(|bits| line.contains(bits));
    Gpu::first().filter(|_| wide).map(|gpu| (gpu, if deep { "p010le" } else { "nv12" }))
}

/// The colour of frames of `size`: the file's matrix, else what files without one mean by
/// convention (BT.601 below 720 lines, BT.709 from there), and the range the stream's header says.
fn colour(matrix: Option<(f32, f32)>, (_, height): (u32, u32), full: bool) -> Colour {
    let (kr, kb) = matrix.unwrap_or(if height < 720 { (0.299, 0.114) } else { (0.2126, 0.0722) });
    [kr, kb, if full { 1.0 } else { 0.0 }, 0.0]
}

fn duration(log: &str) -> Option<f32> {
    let (_, rest) = log.split_once("Duration: ")?;
    let mut parts = rest.split(',').next()?.trim().split(':');
    let (hours, minutes, seconds) =
        (parts.next()?.parse::<f32>().ok()?, parts.next()?.parse::<f32>().ok()?, parts.next()?.parse::<f32>().ok()?);
    Some(hours * 3600.0 + minutes * 60.0 + seconds).filter(|d| d.is_finite() && *d > 0.0)
}

/// One picture of the file, a second in (its start if it is shorter), as tightly packed RGBA rows
/// of `size`, with black bars where its shape differs. Blocks while ffmpeg runs: call it off the
/// frame's path.
pub fn still(path: &str, size: (u32, u32)) -> Option<Vec<u8>> {
    if let Some(still) = crate::hap::still(path, size) {
        return Some(still);
    }
    let (w, h) = size;
    let filter = format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2");
    ["1", "0"].into_iter().find_map(|at| {
        let out = crate::program::command(Program::Ffmpeg)
            .args([
                "-v",
                "error",
                "-ss",
                at,
                "-i",
                &input(path),
                "-an",
                "-vf",
                &filter,
                "-frames:v",
                "1",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-",
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        (out.stdout.len() == (w * h * 4) as usize).then_some(out.stdout)
    })
}

/// One ffmpeg run from `start` to the end of the file, as fast as it is read: the pipe holds it
/// back, so it decodes only as far ahead as the reader wants.
struct Decoder {
    /// Only held: killed and reaped when the decoder is dropped.
    _child: program::Child,
    frames: std::io::BufReader<std::process::ChildStdout>,
    /// The frames' size and whether they are full range, from the stream's header, read with the
    /// first frame (reading it at the start would wait for ffmpeg to open the file).
    size: Option<(u32, u32)>,
    full: bool,
    start: f32,
    read: u64,
    ended: bool,
}

impl Decoder {
    /// A run from `start`; `shared` gets its killer, so a player dropped while the thread waits on a
    /// stalled ffmpeg ends the wait (`Player::drop`).
    fn start(path: &str, start: f32, scale: Scale, shared: &Mutex<Shared>) -> Option<Decoder> {
        // even on both sides, for 4:2:0; the scale is a pass-through when nothing changes, and
        // keeps the file's matrix and range, which the GPU converts by (`colour`)
        let size = format!("w='trunc(min(iw\\,{MAX_WIDTH})/2)*2':h=-2");
        let (hwaccel, filter) = match scale {
            // a codec or card the GPU path cannot take gives no frames (`decode` then tries the next)
            Some((gpu, format)) => {
                let (hwaccel, scaler) = gpu.ffmpeg();
                (hwaccel.to_vec(), format!("fps={FPS},{scaler}={size},hwdownload,format={format}"))
            }
            // the system's decoder (VideoToolbox, D3D11VA, VAAPI…) where it has one for the codec,
            // else software; frames come back to memory for the filters by themselves
            None => (vec!["-hwaccel", "auto"], format!("fps={FPS},scale={size}")),
        };
        let mut command = program::command(Program::Ffmpeg);
        command
            .args(["-v", "error"])
            .args(hwaccel)
            .args([
                "-ss",
                &format!("{start:.3}"),
                "-i",
                &input(path),
                "-an",
                "-vf",
                &filter,
                "-f",
                "yuv4mpegpipe",
                "-pix_fmt",
                "yuv420p",
                "-",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        let mut child = program::Child::spawn(Program::Ffmpeg, &mut command, program::Keep::Nothing, "video stderr").ok()?;
        let frames = std::io::BufReader::new(child.take_stdout()?);
        let mut shared = crate::lock(shared);
        let killer = child.killer();
        if shared.closed {
            // dropped while this one started: its first read must not wait either
            killer.kill();
        }
        shared.decoders.retain(|decoder| !decoder.gone());
        shared.decoders.push(killer);
        Some(Decoder { _child: child, frames, size: None, full: false, start, read: 0, ended: false })
    }

    /// The time of the next frame it gives.
    fn next(&self) -> f32 {
        self.start + self.read as f32 / FPS
    }

    /// The next frame and its time, read into `spare` when there is one; None at the end of the file.
    fn frame(&mut self, spare: Option<Vec<u8>>) -> Option<(f32, Arc<Vec<u8>>)> {
        if self.ended {
            return None;
        } // before the buffer: a clip held at its end asks 200 times a second
        if self.size.is_none() {
            (self.size, self.full) = header(&mut self.frames).map_or((None, false), |(size, full)| (Some(size), full));
        }
        let mut line = Vec::new();
        let pixels = self.size.and_then(|size| {
            let mut pixels = spare.unwrap_or_default();
            pixels.resize(frame_bytes(size), 0);
            // each frame is "FRAME" and its parameters to the end of the line, then the planes
            let framed = self.frames.read_until(b'\n', &mut line).is_ok() && line.starts_with(b"FRAME");
            (framed && self.frames.read_exact(&mut pixels).is_ok()).then_some(pixels)
        });
        let Some(pixels) = pixels else {
            self.ended = true;
            return None;
        };
        let time = self.next();
        self.read += 1;
        Some((time, Arc::new(pixels)))
    }
}

/// The frame size from a yuv4mpeg stream's header line ("YUV4MPEG2 W1920 H1080 F30:1 …
/// XCOLORRANGE=FULL") and whether it is full range. None for no header (ffmpeg could not read the
/// file) or a size 4:2:0 cannot have.
fn header(reader: &mut impl BufRead) -> Option<((u32, u32), bool)> {
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let words = line.strip_prefix("YUV4MPEG2 ")?.split_whitespace();
    let find = |key: char| words.clone().find_map(|word| word.strip_prefix(key)?.parse::<u32>().ok());
    let size = (find('W')?, find('H')?);
    let full = words.clone().any(|word| word == "XCOLORRANGE=FULL");
    (size.0 > 0 && size.1 > 0 && size.0 % 2 == 0 && size.1 % 2 == 0).then_some((size, full))
}

/// A frame for the renderer.
pub enum Frame {
    /// From ffmpeg: its size, its colour and its planes (`frame_bytes`).
    Yuv { size: (u32, u32), colour: Colour, planes: Arc<Vec<u8>> },
    /// From a HAP file: its textures' blocks.
    Hap(crate::hap::Frame),
}

/// What the renderer and the decoding thread share.
#[derive(Default)]
struct Shared {
    /// The time the clip wants to show, and the jump at the end of its pass (end, next start) the
    /// thread may get a decoder ready for.
    wanted: f32,
    next_pass: Option<(f32, f32)>,
    /// The newest frame not taken yet.
    frame: Option<Frame>,
    duration: Option<f32>,
    closed: bool,
    /// `wanted`, `next_pass` or `closed` changed since the thread last looked: a wake-up is never
    /// lost while the thread decodes, so it can sleep long between them (`IDLE`).
    changed: bool,
    /// The thread's ffmpeg runs: the player kills them when it is dropped, so a thread waiting on a
    /// stalled one sees `closed` (a read never ends otherwise).
    decoders: Vec<program::Killer>,
}

/// The longest a player's thread sleeps without being told of a change. Every change of `Shared`
/// the thread acts on notifies it (`want`, `Player::drop`); this only bounds a wake-up that went
/// astray. It was 5 ms (2026-11-25): every idle video's thread woke 200 times a second.
const IDLE: std::time::Duration = std::time::Duration::from_secs(1);

/// One file played at whatever time the renderer asks for (`want`), by a thread that runs ffmpeg
/// and keeps the frame for that time. The renderer never waits for it.
pub struct Player {
    shared: Arc<(Mutex<Shared>, Condvar)>,
    /// Its thread, forgotten with the player: a panic is listed in the status bar only while its clip plays.
    worker: Option<crate::worker::Worker>,
}

impl Player {
    /// Get ready to play `path` from its start. The file is opened and ffmpeg started by the
    /// player's thread, never here: this is called from inside an output frame. A HAP file is read
    /// in-process when the GPU takes its textures (`bc`, `wgpu::Features::TEXTURE_COMPRESSION_BC`),
    /// else by ffmpeg like any other. A machine without ffmpeg, or a file it cannot read, gives a
    /// player that never has a frame.
    pub fn open(path: &str, bc: bool) -> Player {
        // changed: the thread reads the first frame before anything is wanted, so a clip paused at 0 shows it
        let shared = Arc::new((Mutex::new(Shared { changed: true, ..Shared::default() }), Condvar::new()));
        let (path, thread_shared) = (path.to_string(), shared.clone());
        // a thread that did not start leaves a player without frames: this runs inside an output frame,
        // which must not panic. One that panics leaves its clip without frames too, listed in the status bar
        let worker = crate::worker::spawn("video", crate::worker::After::Stop, move || {
            if bc && let Some(movie) = crate::hap::Movie::open(&path) {
                return play_hap(movie, &thread_shared);
            }
            // no ffmpeg on this machine: nothing to try again
            let Some(first) = Decoder::start(&path, 0.0, None, &thread_shared.0) else { return };
            decode(&path, first, &thread_shared)
        });
        Player { shared, worker: worker.ok() }
    }

    /// Show the frame for `time` seconds of the file; `next_pass` is where a looping clip jumps to
    /// at the end of its pass, as (end, start).
    pub fn want(&self, time: f32, next_pass: Option<(f32, f32)>) {
        let (lock, wake) = &*self.shared;
        let mut shared = crate::lock(lock);
        // asked every frame: a time not moved (a clip held, paused) wakes nobody
        if shared.wanted.to_bits() != time.to_bits() || shared.next_pass != next_pass {
            (shared.wanted, shared.next_pass, shared.changed) = (time, next_pass, true);
            wake.notify_one();
        }
    }

    /// The newest frame and its size, if there is one since the last call. Shared with the
    /// thread's cache, not copied: it is only read, by the upload.
    pub fn take(&self) -> Option<Frame> {
        crate::lock(&self.shared.0).frame.take()
    }

    /// The file's length in seconds, once the thread has read it.
    pub fn duration(&self) -> Option<f32> {
        crate::lock(&self.shared.0).duration
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let (lock, wake) = &*self.shared;
        let mut shared = crate::lock(lock);
        (shared.closed, shared.changed) = (true, true);
        for decoder in &shared.decoders {
            decoder.kill();
        }
        wake.notify_one();
        if let Some(worker) = &self.worker {
            worker.forget();
        }
    }
}

/// Wait until `want` or `Player::drop` changed what the thread follows (at most `IDLE`): the
/// wanted time and the pass's jump, or None when the player is closed.
fn next_wanted((lock, wake): &(Mutex<Shared>, Condvar)) -> Option<(f32, Option<(f32, f32)>)> {
    let shared = crate::lock(lock);
    let mut shared = wake.wait_timeout_while(shared, IDLE, |shared| !shared.changed).unwrap_or_else(std::sync::PoisonError::into_inner).0;
    shared.changed = false;
    (!shared.closed).then_some((shared.wanted, shared.next_pass))
}

/// The decoding thread: follows the wanted time, from the cache when it can, else by reading on,
/// or by starting ffmpeg again where it is wanted (a jump, a loop, going backwards). Ends when the
/// player is dropped; its decoders are killed with it.
fn decode(path: &str, first: Decoder, shared: &(Mutex<Shared>, Condvar)) {
    let lock = &shared.0;
    let about = about(path);
    crate::lock(lock).duration = about.as_deref().and_then(duration);
    let matrix = about.as_deref().and_then(matrix);
    let mut scale = about.as_deref().and_then(scale);
    // the first run started before ffmpeg had said what the file is
    let mut first = Some(first);
    if scale.is_some() {
        first = Decoder::start(path, 0.0, scale, lock);
    }
    // the frames' size and range, from the last decoder that read its header: the same for every run of a file
    let (mut size, mut full) = ((0, 0), false);
    // a frame leaving the cache that nobody else holds any more: the next one is read into it
    let mut spare: Option<Vec<u8>> = None;
    let half = 0.5 / FPS;
    let (mut current, mut ready): (Option<Decoder>, Option<Decoder>) = (first, None);
    let mut cache: std::collections::VecDeque<(f32, Arc<Vec<u8>>)> = Default::default();
    let mut shown = f32::NAN;
    loop {
        let Some((wanted, next_pass)) = next_wanted(shared) else { return };
        // the frame for the wanted time, on the decoder's grid
        let wanted = (wanted * FPS).floor() / FPS;
        // not finite: a file of unknown length played in BPM sync, whose place in it is no time at all
        if !wanted.is_finite() || (wanted - shown).abs() < half {
            continue;
        }
        let cached = cache.iter().rev().find(|(time, _)| (*time - wanted).abs() < half).cloned();
        let frame = match cached {
            Some(frame) => Some(frame),
            None => {
                // the GPU path could not take the file (a codec it does not decode, a card without
                // it): the next one from now on, in the end the CPU
                if let Some((gpu, format)) = scale
                    && current.as_ref().is_some_and(|d| d.ended && d.read == 0)
                {
                    (scale, current, ready) = (gpu.next().map(|gpu| (gpu, format)), None, None);
                }
                let reachable = current.as_ref().is_some_and(|d| wanted > d.next() - half && wanted < d.next() + JUMP);
                // a run that gave no frame at all (the file is missing, or is no video) gives none the
                // next time either: without this a missing file started ffmpeg again every second
                let dead = current.as_ref().is_some_and(|d| d.ended && d.read == 0 && wanted >= d.start);
                if !reachable && !dead {
                    let backwards = current.as_ref().is_some_and(|d| wanted < d.next());
                    current = match ready.take().filter(|d| (d.start - wanted).abs() < half) {
                        Some(ready) => Some(ready),
                        // going back: start a little earlier and fill the cache on the way, for reverse play
                        None => {
                            let from = if backwards { (wanted - (CACHE - 1) as f32 / FPS).max(0.0) } else { wanted };
                            Decoder::start(path, from, scale, lock)
                        }
                    };
                }
                let mut newest = None;
                while let Some(decoder) = current.as_mut().filter(|d| d.next() < wanted + half) {
                    let Some(frame) = decoder.frame(spare.take()) else { break };
                    (size, full) = decoder.size.map_or((size, full), |size| (size, decoder.full));
                    cache.push_back(frame.clone());
                    if cache.len() > CACHE {
                        spare = cache.pop_front().and_then(|(_, old)| Arc::into_inner(old));
                    }
                    newest = Some(frame);
                }
                // the GPU path gave nothing: the next one is tried at once, not when the wanted time
                // next moves (never, for a paused clip: up to `IDLE` a step)
                if scale.is_some() && current.as_ref().is_some_and(|d| d.ended && d.read == 0) {
                    crate::lock(lock).changed = true;
                }
                newest
            }
        };
        if let Some((time, planes)) = frame {
            shown = time;
            crate::lock(lock).frame = Some(Frame::Yuv { size, colour: colour(matrix, size, full), planes });
        }
        // near the end of a looping pass, start the decoder for the next one, so the loop does not wait for ffmpeg
        if let Some((end, start)) = next_pass
            && wanted > end - JUMP
            && ready.as_ref().is_none_or(|d| (d.start - start).abs() >= half)
        {
            ready = Decoder::start(path, start, scale, lock);
        }
    }
}

/// The thread of a HAP file: shows the file's own frame for the wanted time, read from the file
/// only when it changes, and reads the next one ahead (backwards in reverse play, the loop's start
/// at the end of a pass) while the renderer uploads this one. Every frame stands alone, so a jump
/// costs what playing on does. Ends when the player is dropped.
fn play_hap(mut movie: crate::hap::Movie, shared: &(Mutex<Shared>, Condvar)) {
    let lock = &shared.0;
    crate::lock(lock).duration = Some(movie.duration());
    // the frame shown, and the time it was wanted at, to tell which way the clip plays
    let (mut shown, mut before): (Option<usize>, f32) = (None, 0.0);
    let mut ahead: Option<(usize, crate::hap::Frame)> = None;
    loop {
        let Some((wanted, next_pass)) = next_wanted(shared) else { return };
        // not finite: a file of unknown length played in BPM sync, whose place in it is no time at all
        let index = movie.index_at(wanted);
        if !wanted.is_finite() || shown == Some(index) {
            continue;
        }
        let frame = match ahead.take() {
            Some((at, frame)) if at == index => Some(frame),
            _ => movie.frame(index),
        };
        // a frame that cannot be read is not tried again until another is wanted
        shown = Some(index);
        if let Some(frame) = frame {
            crate::lock(lock).frame = Some(Frame::Hap(frame));
        }
        let next = match next_pass {
            Some((end, start)) if wanted > end - JUMP && movie.index_at(end) == index => Some(movie.index_at(start)),
            _ if wanted < before => index.checked_sub(1),
            _ => Some(index + 1).filter(|next| *next < movie.frames()),
        };
        before = wanted;
        ahead = next.and_then(|next| Some((next, movie.frame(next)?)));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_length_is_read_from_ffmpegs_log() {
        let log = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'file:a.mov':\n  Duration: 01:02:03.50, start: 0.000000, bitrate: 900 kb/s\n";
        assert_eq!(super::duration(log), Some(3723.5));
        assert_eq!(super::duration("  Duration: N/A, bitrate: N/A"), None);
        assert_eq!(super::duration("file:a.mov: No such file or directory"), None);
    }

    #[test]
    fn matrix_and_scale_are_read_from_ffmpegs_log() {
        let stream = |format: &str| format!("  Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), {format}, 1280x720\n");
        assert_eq!(super::matrix(&stream("yuv420p(tv, bt709)")), Some((0.2126, 0.0722)));
        assert_eq!(super::matrix(&stream("yuvj420p(pc, bt470bg/unknown/unknown, progressive)")), Some((0.299, 0.114)));
        assert_eq!(super::matrix(&stream("yuv420p10le(tv, bt2020nc/bt2020/arib-std-b67)")), Some((0.2627, 0.0593)));
        assert_eq!(super::matrix(&stream("yuv420p(progressive)")), None);
        let wide = stream("yuv420p10le(tv, progressive), 3840x2160");
        assert_eq!(super::scale(&wide), super::Gpu::first().map(|gpu| (gpu, "p010le")));
        assert_eq!(super::scale(&stream("yuv420p, 3840x2160")), super::Gpu::first().map(|gpu| (gpu, "nv12")));
        assert_eq!(super::scale(&stream("yuv420p(tv, bt709)")), None);
        // on Windows CUDA first, D3D12 when it gives no frames, then the CPU
        assert_eq!(super::Gpu::Cuda.next(), Some(super::Gpu::D3d12));
        assert_eq!(super::Gpu::D3d12.next(), None);
        assert_eq!(super::colour(None, (640, 480), true), [0.299, 0.114, 1.0, 0.0]);
        assert_eq!(super::colour(None, (1920, 1080), false), [0.2126, 0.0722, 0.0, 0.0]);
    }

    #[test]
    fn the_size_is_read_from_the_streams_header() {
        let header = |text: &str| super::header(&mut text.as_bytes());
        assert_eq!(header("YUV4MPEG2 W1920 H1080 F30:1 Ip A1:1 C420jpeg XYSCSS=420JPEG\n"), Some(((1920, 1080), false)));
        assert_eq!(header("YUV4MPEG2 H720 W1280 XCOLORRANGE=FULL\n"), Some(((1280, 720), true)));
        assert_eq!(header("YUV4MPEG2 W1919 H1080\n"), None);
        assert_eq!(header(""), None);
    }
}
