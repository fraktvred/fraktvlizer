//! The recorder thread: turns the frames the render thread grabs (`output::Grab`) into files with
//! ffmpeg, the bundled program (`engine::program`). A take is one ffmpeg fed raw RGBA through its
//! standard input; the sound of the audio input (`control::Tap`) goes into a WAV beside it as the
//! picture comes, and both are put together when the take ends. The replay buffer is a second
//! ffmpeg that cuts H.264 into one-second pieces in a temporary folder, the last `KEPT` seconds
//! kept; Last 15 / 30 / 60 s joins the newest pieces without encoding them again. Next and Last can
//! also make a loop of the saved file (`looping.rs`) and a small GIF, for posting in a chat.
//!
//! Frames are written by the clock, not one per frame grabbed: each grab is written as often as
//! the file's frame rate has frames since the one before, so a take at 60 fps from a show at 50
//! stays in time with its sound, and a grab dropped on a busy GPU repeats the one before.
use super::looping::{self, Looping};
use engine::program::{self, Program};
use serde::{Deserialize, Serialize};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, TryRecvError, channel, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// A file kind a take is written as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    /// Posts as it is.
    #[default]
    H264,
    /// Big, and edits well.
    ProRes,
    /// Plays back as a clip in VJ software, this one too.
    Hap,
}

impl Format {
    pub const ALL: [Format; 3] = [Format::H264, Format::ProRes, Format::Hap];

    pub fn name(self) -> &'static str {
        match self {
            Format::H264 => "H.264 MP4",
            Format::ProRes => "ProRes MOV",
            Format::Hap => "HAP MOV",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Format::H264 => "mp4",
            Format::ProRes | Format::Hap => "mov",
        }
    }

    /// The qualities offered, best first.
    pub fn qualities(self) -> &'static [&'static str] {
        match self {
            Format::H264 => &["Best", "High", "Small"],
            Format::ProRes => &["4444", "422 HQ", "422"],
            Format::Hap => &["HAP Q", "HAP"],
        }
    }

    /// ffmpeg's arguments for the picture at quality `quality` (an index of `qualities`).
    fn video_args(self, quality: usize) -> Vec<String> {
        let quality = quality.min(self.qualities().len() - 1);
        let args: Vec<&str> = match self {
            Format::H264 => {
                let crf = ["14", "18", "23"][quality];
                let mut args = vec!["-vf", BT709];
                args.extend(["-c:v", "libx264", "-preset", "veryfast", "-crf", crf, "-pix_fmt", "yuv420p", "-movflags", "+faststart"]);
                args
            }
            Format::ProRes => {
                let (profile, pixels) = [("4", "yuv444p10le"), ("3", "yuv422p10le"), ("2", "yuv422p10le")][quality];
                vec!["-vf", BT709, "-c:v", "prores_ks", "-profile:v", profile, "-pix_fmt", pixels]
            }
            // HAP needs sides of a multiple of 4: an Instagram post's 1350 gets two black rows
            Format::Hap => vec!["-vf", "pad=ceil(iw/4)*4:ceil(ih/4)*4", "-c:v", "hap", "-format", ["hap_q", "hap"][quality]],
        };
        args.into_iter().map(String::from).collect()
    }

    /// ffmpeg's encoder for the picture. Each needs a library an ffmpeg can be built without: the
    /// bundled builds have all three, Homebrew's (macOS) and many Linux distributions' no HAP.
    fn encoder(self) -> &'static str {
        match self {
            Format::H264 => "libx264",
            Format::ProRes => "prores_ks",
            Format::Hap => "hap",
        }
    }

    /// Whether the ffmpeg in use can write this; true while that is not known yet (or ffmpeg is
    /// missing, which a take says better), so a take is only refused for certain.
    pub fn writable(self) -> bool {
        ENCODERS.get().is_none_or(|names| names.iter().any(|name| name == self.encoder()))
    }

    /// Why a take in this format is refused, for the status bar and the Capture panel.
    pub fn cannot_write(self) -> String {
        format!(
            "The ffmpeg in use cannot write {} (built without {}): pick another format, or use the ffmpeg that comes with Fraktvlizer",
            self.name(),
            self.encoder()
        )
    }

    /// ffmpeg's arguments for the sound when the picture is put together with it.
    fn audio_args(self) -> &'static [&'static str] {
        match self {
            Format::H264 => &["-c:a", "aac", "-b:a", "256k"],
            Format::ProRes | Format::Hap => &["-c:a", "pcm_s16le"],
        }
    }
}

/// RGB to YUV by BT.709, and the file says so: ffmpeg converts by BT.601 and tags nothing, which
/// players read as BT.709, so an orange 255, 40, 0 played back as 255, 58, 0 (2026-11-19).
const BT709: &str = "scale=out_color_matrix=bt709:out_range=tv,setparams=range=tv:colorspace=bt709:color_primaries=bt709:color_trc=bt709";

/// What a take is asked to be.
pub struct Take {
    pub path: PathBuf,
    pub fps: u32,
    pub format: Format,
    pub quality: usize,
    /// The audio input's sound to record beside the picture; None for picture only.
    pub sound: Option<Arc<control::Tap>>,
    /// It stops by itself after this long.
    pub limit: Duration,
    /// A timed take (Next 15 / 30 / 60 s), as opposed to one started and stopped by hand.
    pub timed: bool,
    /// A GIF to share is made beside the file once it is saved.
    pub gif: Option<Gif>,
    /// A loop of it is made beside the file once it is saved (before the GIF, which is then made of the loop).
    pub looping: Option<Looping>,
}

/// The GIF a take or Last makes: its longest side and frame rate (`capture::GIF_SIZES`), and
/// whether it replaces the video instead of going beside it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gif {
    pub side: u32,
    pub fps: u32,
    pub only: bool,
}

/// Make a GIF beside the saved `video` (same name, .gif), one palette for the whole clip.
/// Sierra dither, not Bayer: on two real takes (2026-11-24) it lifted SSIM against the
/// scaled video from 0.80 to 0.87 and lost Bayer's crosshatch on glows, for 0–25 % more bytes.
/// Two runs, the palette first: in one, `split` held every scaled frame until `palettegen` had
/// seen the last (1.2 GB for a Large GIF of a 30 s take, 2026-12-03), mid-show. The GIF is the
/// same byte for byte; at 4K the second decode adds a few seconds.
fn make_gif(video: &Path, Gif { side, fps, .. }: Gif) -> Result<PathBuf, String> {
    let (gif, palette) = (video.with_extension("gif"), video.with_extension("palette.png"));
    let scaled = format!("fps={fps},scale={side}:{side}:force_original_aspect_ratio=decrease:flags=lanczos");
    let ffmpeg = || {
        let mut command = program::command(Program::Ffmpeg);
        command.args(["-hide_banner", "-loglevel", "error", "-y", "-i"]).arg(video);
        command
    };
    let mut first = ffmpeg();
    first.args(["-an", "-vf", &format!("{scaled},palettegen=stats_mode=diff"), "-update", "1"]).arg(&palette);
    let mut second = ffmpeg();
    let filter = format!("[0:v]{scaled}[x];[x][1:v]paletteuse=dither=sierra2_4a:diff_mode=rectangle");
    second.arg("-i").arg(&palette).args(["-an", "-filter_complex", &filter, "-loop", "0"]).arg(&gif);
    let made = run_to_end(&mut first).and_then(|()| run_to_end(&mut second));
    let _ = std::fs::remove_file(&palette);
    made.inspect_err(|_| {
        let _ = std::fs::remove_file(&gif);
    })?;
    Ok(gif)
}

/// What the status bar says of a saved file, with its loop and GIF made if asked; the GIF is made
/// of the loop when there is one, since a GIF plays round and round. Loop only and GIF only take
/// the place of what they were made from only once made: a failed one keeps the video, so the
/// moment isn't lost. `said` words the message for the first file kept.
fn with_extras(
    saved: Result<(), String>,
    path: &Path,
    gif: Option<Gif>,
    looping: Option<Looping>,
    said: impl Fn(&str) -> String,
) -> Result<String, String> {
    saved?;
    let mut videos = vec![path.to_path_buf()];
    let (mut notes, mut problems) = (Vec::new(), Vec::new());
    if let Some(looping) = looping {
        match looping::make(path, looping) {
            Ok(Some((made, found))) => {
                if looping.only && std::fs::remove_file(path).is_ok() {
                    videos.clear();
                }
                videos.push(made);
                notes.push(looping::said(&found));
            }
            Ok(None) => notes.push("no clean loop in it".to_string()),
            Err(e) => problems.push(format!("no loop: {e}")),
        }
    }
    let mut gifs = Vec::new();
    if let Some(gif) = gif
        && let Some(from) = videos.last()
    {
        match make_gif(from, gif) {
            Ok(made) => {
                if gif.only {
                    videos.retain(|video| std::fs::remove_file(video).is_err());
                }
                gifs.push(made);
            }
            Err(e) => problems.push(format!("no GIF: {e}")),
        }
    }
    let names: Vec<String> = videos.iter().chain(&gifs).map(|file| name(file)).collect();
    let mut text = said(names.first().map_or("nothing", String::as_str));
    if let Some((last, between)) = names.split_last().filter(|(_, between)| !between.is_empty()) {
        for other in &between[1..] {
            text += &format!(", {other}");
        }
        text += &format!(" and {last}");
    }
    for note in notes {
        text += &format!("; {note}");
    }
    if problems.is_empty() { Ok(text) } else { Err(format!("{text}, but {}", problems.join(" and "))) }
}

/// The longest a take runs: a forgotten one cannot fill the disk.
pub const LONGEST: Duration = Duration::from_secs(60 * 60);

/// Seconds of pieces the replay buffer keeps: Last 60 s and a few to spare.
const KEPT: u64 = 70;

/// The replay buffer's frame rate and quality: H.264, which is what Last saves (`Format::H264`).
const BUFFER_CRF: &str = "20";

enum Command {
    Start(Take),
    Stop,
    /// Keep the replay buffer at this frame rate, or stop it.
    Buffer(Option<u32>),
    SaveLast {
        seconds: u32,
        path: PathBuf,
        sound: Option<Arc<control::Tap>>,
        gif: Option<Gif>,
        looping: Option<Looping>,
    },
    /// End the take and the replay buffer, then answer: every command before it is handled.
    Flush(Sender<()>),
}

/// What the UI shows of the recorder.
#[derive(Default)]
pub struct State {
    /// The take running: when it was asked for, its limit, whether it is timed, its file.
    pub take: Option<(Instant, Duration, bool, PathBuf)>,
    /// Seconds the replay buffer holds now; None while it is off.
    pub buffered: Option<f32>,
    /// Takes and saves still being finished (ffmpeg writing, sound put in).
    pub finishing: usize,
    /// Messages for the status bar, oldest first; the UI takes them.
    pub said: Vec<Result<String, String>>,
    /// Make a loop's messages, with the folder of the file it was made of, which a click opens.
    pub looped: Vec<(Result<String, String>, PathBuf)>,
}

/// The UI's handle on the recorder thread.
pub struct Recorder {
    commands: Sender<Command>,
    frames: SyncSender<output::Grab>,
    pub state: Arc<Mutex<State>>,
}

/// The encoders of the ffmpeg in use, asked once by the recorder thread as it starts (about
/// 50 ms, never in a frame). Unset while unasked, or when ffmpeg did not run.
static ENCODERS: OnceLock<Vec<String>> = OnceLock::new();

/// The encoder names in `ffmpeg -encoders`' listing: lines of flags, the name, then a description,
/// below a legend that ends in a dashed line.
fn encoder_names(listing: &str) -> Vec<String> {
    let table = listing.split_once("------").map_or("", |(_, table)| table);
    table.lines().filter_map(|line| line.split_whitespace().nth(1)).map(String::from).collect()
}

fn ask_encoders() {
    let asked = program::command(Program::Ffmpeg).args(["-hide_banner", "-encoders"]).stdin(Stdio::null()).stderr(Stdio::null()).output();
    if let Ok(output) = asked
        && output.status.success()
    {
        let _ = ENCODERS.set(encoder_names(&String::from_utf8_lossy(&output.stdout)));
    }
}

/// Grabs waiting for the recorder at most; more are dropped by the render thread (and repeated
/// in the file by the clock), never waited for.
const QUEUE: usize = 8;

impl Default for Recorder {
    fn default() -> Recorder {
        let (commands, received) = channel();
        let (frames, grabs) = sync_channel(QUEUE);
        let state: Arc<Mutex<State>> = Default::default();
        let shared = state.clone();
        // not started: every command is lost, and a take says nothing; the status bar never shows it recording
        let _ = std::thread::Builder::new().name("recorder".into()).spawn(move || {
            ask_encoders();
            run(received, grabs, shared)
        });
        Recorder { commands, frames, state }
    }
}

impl Recorder {
    /// Where the render thread sends the frames (`output::Wants::frames`).
    pub fn frames(&self) -> SyncSender<output::Grab> {
        self.frames.clone()
    }

    pub fn start(&self, take: Take) {
        engine::lock(&self.state).take = Some((Instant::now(), take.limit, take.timed, take.path.clone()));
        let _ = self.commands.send(Command::Start(take));
    }

    pub fn stop(&self) {
        let _ = self.commands.send(Command::Stop);
    }

    pub fn buffer(&self, fps: Option<u32>) {
        let _ = self.commands.send(Command::Buffer(fps));
    }

    pub fn save_last(&self, seconds: u32, path: PathBuf, sound: Option<Arc<control::Tap>>, gif: Option<Gif>, looping: Option<Looping>) {
        let _ = self.commands.send(Command::SaveLast { seconds, path, sound, gif, looping });
    }

    pub fn recording(&self) -> bool {
        engine::lock(&self.state).take.is_some()
    }

    /// A take running, or a file of one or of Last still being written.
    pub fn busy(&self) -> bool {
        let state = engine::lock(&self.state);
        state.take.is_some() || state.finishing > 0
    }

    /// At quit: end the take and wait, at most `longest`, for every file still being written.
    /// Without it a take quit in the middle lost its sound and its name, and a Last being saved was lost.
    pub fn finish_all(&self, longest: Duration) {
        let waited = Instant::now();
        let (answer, answered) = channel();
        if self.commands.send(Command::Flush(answer)).is_err() || answered.recv_timeout(longest).is_err() {
            return;
        }
        while engine::lock(&self.state).finishing > 0 && waited.elapsed() < longest {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// The capture folder of `path`, made if it isn't there yet.
pub fn make_folder(path: &Path) -> Result<(), String> {
    let Some(folder) = path.parent() else { return Ok(()) };
    std::fs::create_dir_all(folder).map_err(|e| format!("Could not make {}: {e}", folder.display()))
}

/// A screenshot of the control window and when it was asked for.
pub type WindowFrame = (Instant, Arc<eframe::egui::ColorImage>);

/// A take of the control window (⇧F9 with `--dev`): a thread of its own writes the
/// screenshots the UI sends each frame into an H.264 MP4 by the clock, as a take of the
/// composition is, and stops after its length. Picture only, at the window's size in pixels.
pub struct WindowTake {
    frames: SyncSender<WindowFrame>,
    done: Arc<std::sync::atomic::AtomicBool>,
}

/// The window take's frame rate: smooth enough for a screen recording, half the readback of 60.
const WINDOW_FPS: u32 = 30;

impl WindowTake {
    /// Start writing `path`; what it ends with goes to `state.said`.
    pub fn start(path: PathBuf, length: Duration, state: Arc<Mutex<State>>) -> WindowTake {
        // a few frames of slack while ffmpeg starts; the UI drops frames past it
        let (frames, receive) = sync_channel(4);
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let ended = done.clone();
        let said = state.clone();
        let spawned = std::thread::Builder::new().name("window take".into()).spawn(move || {
            let result = write_window(&path, length, &receive);
            engine::lock(&said).said.push(result);
            ended.store(true, std::sync::atomic::Ordering::Relaxed);
        });
        if let Err(error) = spawned {
            engine::lock(&state).said.push(Err(format!("The window take did not start: {error}")));
            done.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        WindowTake { frames, done }
    }

    pub fn running(&self) -> bool {
        !self.done.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn frames(&self) -> SyncSender<WindowFrame> {
        self.frames.clone()
    }
}

/// Write the window's frames into `path` for `length` from the first one; the message for the
/// status bar. A frame of another size (the window resized mid-take) is left out.
fn write_window(path: &Path, length: Duration, frames: &Receiver<WindowFrame>) -> Result<String, String> {
    make_folder(path)?;
    let asked = Instant::now();
    let mut start: Option<Instant> = None;
    let mut encoder: Option<(Encoder, (u32, u32))> = None;
    let mut written = 0;
    loop {
        let (at, image) = match frames.recv_timeout(Duration::from_millis(200)) {
            Ok(frame) => frame,
            Err(RecvTimeoutError::Timeout) => {
                if start.unwrap_or(asked).elapsed() >= length {
                    break;
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        };
        let start = *start.get_or_insert(at);
        if at.saturating_duration_since(start) >= length {
            break;
        }
        let size = (image.size[0] as u32, image.size[1] as u32);
        if encoder.is_none() {
            // H.264 in 4:2:0 needs even sides: a window an odd pixel wide loses its last column
            let filters = format!("crop=trunc(iw/2)*2:trunc(ih/2)*2,{BT709}");
            let args =
                ["-vf", &filters, "-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-pix_fmt", "yuv420p", "-movflags", "+faststart"];
            let mut args: Vec<String> = args.into_iter().map(String::from).collect();
            args.push(path.to_string_lossy().into_owned());
            encoder = Some((self::encoder(size, WINDOW_FPS, &args)?, size));
        }
        let Some((writing, wanted)) = &mut encoder else { continue };
        if size != *wanted {
            continue;
        }
        for _ in 0..due(start, at, WINDOW_FPS, written) {
            writing.write(image.as_raw())?;
            written += 1;
        }
    }
    let Some((writing, size)) = encoder else {
        return Err("The window take got no pictures from the window".into());
    };
    writing.finish()?;
    let name = path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    Ok(format!("Saved {name}, {} × {}, {:.0} s", size.0, size.1, written as f64 / WINDOW_FPS as f64))
}

/// A running ffmpeg fed through its standard input, with the end of what it said on its error
/// output. Both are `Some` until `finish` or the drop takes them.
struct Encoder {
    child: Option<program::Child>,
    stdin: Option<ChildStdin>,
}

/// Dropped without `finish` (a thread that would finish it could not start, or a panic unwound
/// past it), its input is closed and ffmpeg finishes the file on a thread of its own: a
/// `program::Child` dropped kills, which left the take without its index and unplayable.
impl Drop for Encoder {
    fn drop(&mut self) {
        drop(self.stdin.take());
        if let Some(child) = self.child.take() {
            // no thread: the child is dropped with the closure, killed, as before
            let _ = std::thread::Builder::new().name("encoder end".into()).spawn(move || drop(child.wait()));
        }
    }
}

/// Start ffmpeg on raw RGBA frames of `size` at `fps`, with `args` after its input.
fn encoder(size: (u32, u32), fps: u32, args: &[String]) -> Result<Encoder, String> {
    let mut command = program::command(Program::Ffmpeg);
    command
        .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba"])
        .args(["-video_size", &format!("{}x{}", size.0, size.1), "-framerate", &fps.to_string(), "-i", "-"])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null());
    let mut child = program::Child::spawn(Program::Ffmpeg, &mut command, ERRORS_KEPT, "ffmpeg errors")
        .map_err(|not| not.say("ffmpeg did not start"))?;
    let stdin = child.take_stdin().ok_or("ffmpeg has no input")?;
    Ok(Encoder { child: Some(child), stdin: Some(stdin) })
}

/// ffmpeg's error lines kept for the message, which is its last (`last_line`).
pub(super) const ERRORS_KEPT: program::Keep = program::Keep::Last(8);

impl Encoder {
    /// Close its input and wait for it to finish the file; what it said if it failed.
    fn finish(mut self) -> Result<(), String> {
        drop(self.stdin.take());
        let child = self.child.take().ok_or("ffmpeg was already finished")?;
        // waits for its error output to be read to its end too
        let (status, said) = child.wait();
        if status.map_err(|e| e.to_string())?.success() { Ok(()) } else { Err(last_line(&said)) }
    }

    /// Write `rgba` to it; what it said last when it would take no more.
    fn write(&mut self, rgba: &[u8]) -> Result<(), String> {
        let said = || self.child.as_ref().map(program::Child::said).unwrap_or_default();
        let stdin = self.stdin.as_mut().ok_or("ffmpeg's input is closed")?;
        stdin.write_all(rgba).map_err(|_| last_line(&said()))
    }
}

/// What ffmpeg said last, for the status bar.
pub(super) fn last_line(text: &str) -> String {
    let line = text.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or("it stopped without saying why");
    format!("ffmpeg: {}", line.trim())
}

/// Frames due by `at` for a file at `fps` that started at `start` and has `written` frames: at
/// least one for the first grab, at most `STALL`'s worth after a stall.
fn due(start: Instant, at: Instant, fps: u32, written: u64) -> u64 {
    let target = (at.saturating_duration_since(start).as_secs_f64() * fps as f64).floor() as u64 + 1;
    target.saturating_sub(written).min(fps as u64 * STALL.as_secs())
}

/// The longest gap in the grabs (a GPU stalled) that is filled with the grab that ends it, so a
/// take keeps its length and its sound stays in place. Longer is no stall but the computer asleep:
/// filling an hour would write an hour of one picture in one go.
const STALL: Duration = Duration::from_secs(10);

/// A gap in a take's grabs this long shows as a still picture, and the take says so when it is
/// saved (2026-12-03: a take froze for 6 s and was "Saved" as if whole).
const FROZEN_FROM: Duration = Duration::from_millis(250);

/// How long the picture stands still from a grab at `from` to the next at `to`: none for a gap
/// shorter than `FROZEN_FROM`.
fn frozen_between(from: Instant, to: Instant) -> Duration {
    let gap = to.saturating_duration_since(from);
    if gap >= FROZEN_FROM { gap } else { Duration::ZERO }
}

/// A take being written.
struct Running {
    take: Take,
    encoder: Option<Encoder>,
    /// Where the picture goes until the sound is put in, and the sound: its file once begun, its
    /// path, the input, the next frame of it to write.
    picture: PathBuf,
    sound: Option<(Option<Wav>, PathBuf, Arc<control::Tap>, u64)>,
    start: Option<Instant>,
    size: (u32, u32),
    written: u64,
    /// The newest grab written, repeated to fill the time up to the end.
    last: Option<output::Grab>,
    /// The time the take got no grabs, in gaps from `FROZEN_FROM`.
    frozen: Duration,
}

/// The replay buffer being written.
struct Buffer {
    fps: u32,
    encoder: Option<Encoder>,
    folder: PathBuf,
    start: Option<Instant>,
    size: (u32, u32),
    written: u64,
    /// Pieces below this number are deleted.
    deleted: u64,
}

/// The replay buffer's folder: one per run of the app, emptied when the buffer starts.
fn buffer_folder() -> PathBuf {
    std::env::temp_dir().join(format!("fraktvlizer-replay-{}", std::process::id()))
}

fn piece(folder: &Path, number: u64) -> PathBuf {
    folder.join(format!("piece{number:06}.ts"))
}

fn run(commands: Receiver<Command>, grabs: Receiver<output::Grab>, state: Arc<Mutex<State>>) {
    let say = |message: Result<String, String>| engine::lock(&state).said.push(message);
    let mut take: Option<Running> = None;
    let mut buffer: Option<Buffer> = None;
    loop {
        match grabs.recv_timeout(Duration::from_millis(100)) {
            Ok(grab) => {
                if let Some(kept) = &mut buffer
                    && let Err(error) = kept.write(&grab)
                {
                    say(Err(format!("The replay buffer stopped: {error}")));
                    stop_buffer(buffer.take());
                }
                if let Some(running) = &mut take
                    && let Err(error) = running.write(grab)
                {
                    say(Err(error));
                    finish(take.take(), &state);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                // finished, not dropped: a dropped encoder kills its ffmpeg (`program::Child`), which
                // would leave the take unplayable
                finish(take.take(), &state);
                stop_buffer(buffer.take());
                return;
            }
        }
        if let Some(running) = &take
            && running.start.is_some_and(|start| start.elapsed() >= running.take.limit)
        {
            finish(take.take(), &state);
        }
        engine::lock(&state).buffered = buffer.as_ref().map(|kept| (kept.written / kept.fps.max(1) as u64).min(KEPT) as f32);
        loop {
            match commands.try_recv() {
                Ok(Command::Start(asked)) => {
                    finish(take.take(), &state);
                    let picture = asked.path.with_extension(format!("picture.{}", asked.format.extension()));
                    let sound = asked.sound.clone().map(|tap| (None, asked.path.with_extension("sound.wav"), tap, 0));
                    take = Some(Running {
                        take: asked,
                        encoder: None,
                        picture,
                        sound,
                        start: None,
                        size: (0, 0),
                        written: 0,
                        last: None,
                        frozen: Duration::ZERO,
                    });
                }
                Ok(Command::Stop) => finish(take.take(), &state),
                Ok(Command::Buffer(Some(fps))) => {
                    if buffer.as_ref().is_none_or(|kept| kept.fps != fps) {
                        stop_buffer(buffer.take());
                        let folder = buffer_folder();
                        let _ = std::fs::remove_dir_all(&folder);
                        match std::fs::create_dir_all(&folder) {
                            Ok(()) => {
                                buffer = Some(Buffer { fps, encoder: None, folder, start: None, size: (0, 0), written: 0, deleted: 0 })
                            }
                            Err(e) => say(Err(format!("The replay buffer could not make its folder: {e}"))),
                        }
                    }
                }
                Ok(Command::Buffer(None)) => stop_buffer(buffer.take()),
                Ok(Command::SaveLast { seconds, path, sound, gif, looping }) => match &buffer {
                    Some(kept) if kept.start.is_some() && kept.written >= kept.fps as u64 => {
                        save_last(kept, seconds, path, sound, (gif, looping), &state)
                    }
                    _ => say(Err("The replay buffer has nothing yet: it keeps what plays from when it is on".into())),
                },
                Ok(Command::Flush(answer)) => {
                    finish(take.take(), &state);
                    stop_buffer(buffer.take());
                    let _ = answer.send(());
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    finish(take.take(), &state);
                    stop_buffer(buffer.take());
                    return;
                }
            }
        }
    }
}

impl Running {
    fn write(&mut self, grab: output::Grab) -> Result<(), String> {
        if self.encoder.is_none() {
            if let Some(folder) = self.take.path.parent() {
                std::fs::create_dir_all(folder).map_err(|e| format!("Could not make {}: {e}", folder.display()))?;
            }
            let mut args = self.take.format.video_args(self.take.quality);
            args.push(self.picture.to_string_lossy().into_owned());
            self.encoder = Some(encoder(grab.size, self.take.fps, &args)?);
            (self.start, self.size) = (Some(grab.at), grab.size);
            if let Some((wav, path, tap, from)) = &mut self.sound {
                *wav = Some(Wav::create(path, tap.rate)?);
                *from = tap.frame_at(grab.at);
            }
        }
        // the frame was changed during the take: its other size cannot go into this file
        if grab.size != self.size {
            return Ok(());
        }
        if let Some(last) = &self.last {
            self.frozen += frozen_between(last.at, grab.at);
        }
        self.fill(&grab.rgba, grab.at)?;
        self.last = Some(grab);
        Ok(())
    }

    /// At the end: the newest grab again up to `at` (the limit for a timed take), so grabs that
    /// stopped coming before it (a stalled GPU) leave no take shorter than asked.
    fn pad(&mut self, at: Instant) -> Result<(), String> {
        let Some(last) = self.last.take() else { return Ok(()) };
        if let Some(start) = self.start {
            self.frozen += frozen_between(last.at, at.min(start + self.take.limit));
        }
        self.fill(&last.rgba, at)
    }

    /// `rgba` as often as frames are due by `at`, and the sound up to where the picture is.
    fn fill(&mut self, rgba: &[u8], at: Instant) -> Result<(), String> {
        let (Some(start), Some(encoder)) = (self.start, &mut self.encoder) else { return Ok(()) };
        let limit = (self.take.limit.as_secs_f64() * self.take.fps as f64) as u64;
        for _ in 0..due(start, at, self.take.fps, self.written).min(limit.saturating_sub(self.written)) {
            encoder.write(rgba)?;
            self.written += 1;
        }
        // the sound up to where the picture is
        if let Some((Some(wav), _, tap, from)) = &mut self.sound {
            let to = tap.frame_at(start + Duration::from_secs_f64(self.written as f64 / self.take.fps as f64));
            if to > *from {
                let mut samples = Vec::new();
                tap.read(*from, to, &mut samples);
                wav.add(&samples)?;
                *from = to;
            }
        }
        Ok(())
    }
}

/// End a take: ffmpeg finishes its file on a thread of its own, the sound is put in, and the
/// status bar hears how it went.
fn finish(mut take: Option<Running>, state: &Arc<Mutex<State>>) {
    // a failure here is the one that ended the take, already said
    if let Some(running) = &mut take {
        let _ = running.pad(Instant::now());
    }
    {
        let mut state = engine::lock(state);
        // only a take ending clears it: a Start finishes "the take before", usually none, and must not clear its own
        if take.is_some() {
            state.take = None;
        }
        if take.as_ref().is_some_and(|take| take.encoder.is_some()) {
            state.finishing += 1;
        }
    }
    let Some(Running { take, encoder: Some(encoder), picture, sound, written, frozen, .. }) = take else { return };
    let state = state.clone();
    let _ = std::thread::Builder::new().name("take finish".into()).spawn(move || {
        let length = clock(written as f64 / take.fps.max(1) as f64);
        let result = encoder.finish().and_then(|()| match sound {
            Some((Some(wav), sound, ..)) => {
                let joined = wav.finish().and_then(|()| join(&picture, &sound, take.format, &take.path));
                let _ = std::fs::remove_file(&sound);
                let _ = std::fs::remove_file(&picture);
                joined
            }
            _ => std::fs::rename(&picture, &take.path).map_err(|e| format!("Could not name {}: {e}", take.path.display())),
        });
        let said = with_extras(result, &take.path, take.gif, take.looping, |file| format!("Saved {file}, {length}"));
        let said = match said {
            Ok(said) if !frozen.is_zero() => {
                // with the trail: the render thread's notes say why its grabs were dropped
                engine::trail::warn_with_trail(format!("{} got no frames for {:.1} s in all", name(&take.path), frozen.as_secs_f32()));
                Err(format!(
                    "{said}, but {:.1} s of it stands still: frames from the output did not reach it (written to crash.log)",
                    frozen.as_secs_f32()
                ))
            }
            said => said,
        };
        let mut state = engine::lock(&state);
        state.finishing -= 1;
        state.said.push(said);
    });
}

fn stop_buffer(buffer: Option<Buffer>) {
    let Some(buffer) = buffer else { return };
    let _ = std::thread::Builder::new().name("replay stop".into()).spawn(move || {
        if let Some(encoder) = buffer.encoder {
            let _ = encoder.finish();
        }
        let _ = std::fs::remove_dir_all(&buffer.folder);
    });
}

impl Buffer {
    fn write(&mut self, grab: &output::Grab) -> Result<(), String> {
        // a new frame size starts the buffer over
        if self.encoder.is_some() && grab.size != self.size {
            if let Some(encoder) = self.encoder.take() {
                let _ = encoder.finish();
            }
            let _ = std::fs::remove_dir_all(&self.folder);
            std::fs::create_dir_all(&self.folder).map_err(|e| e.to_string())?;
            (self.start, self.written, self.deleted) = (None, 0, 0);
        }
        if self.encoder.is_none() {
            let fps = self.fps.to_string();
            let args: Vec<String> = [
                "-vf",
                BT709,
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                BUFFER_CRF,
                "-pix_fmt",
                "yuv420p",
                // a key frame every second exactly, so every piece is one second and starts on one
                "-g",
                &fps,
                "-keyint_min",
                &fps,
                "-sc_threshold",
                "0",
                "-f",
                "segment",
                "-segment_time",
                "1",
                "-segment_format",
                "mpegts",
                "-reset_timestamps",
                "1",
            ]
            .into_iter()
            .map(String::from)
            .chain([self.folder.join("piece%06d.ts").to_string_lossy().into_owned()])
            .collect();
            self.encoder = Some(encoder(grab.size, self.fps, &args)?);
            (self.start, self.size) = (Some(grab.at), grab.size);
        }
        let (Some(start), Some(encoder)) = (self.start, &mut self.encoder) else { return Ok(()) };
        for _ in 0..due(start, grab.at, self.fps, self.written) {
            encoder.write(&grab.rgba)?;
            self.written += 1;
        }
        let newest = self.written / self.fps as u64;
        while self.deleted + KEPT < newest {
            let _ = std::fs::remove_file(piece(&self.folder, self.deleted));
            self.deleted += 1;
        }
        Ok(())
    }
}

/// Save the last `seconds` of the buffer to `path`, on a thread: it waits for ffmpeg to close the
/// newest whole second, joins the pieces without encoding them again and puts the sound in.
fn save_last(
    buffer: &Buffer,
    seconds: u32,
    path: PathBuf,
    sound: Option<Arc<control::Tap>>,
    (gif, looping): (Option<Gif>, Option<Looping>),
    state: &Arc<Mutex<State>>,
) {
    let (Some(start), folder, fps) = (buffer.start, buffer.folder.clone(), buffer.fps.max(1) as u64) else { return };
    // the pieces up to the newest whole second, the oldest the buffer still has
    let end = buffer.written / fps;
    let first = end.saturating_sub(seconds as u64).max(buffer.deleted);
    engine::lock(state).finishing += 1;
    let state = state.clone();
    let _ = std::thread::Builder::new().name("replay save".into()).spawn(move || {
        // a piece is whole once the next one has begun
        let waited = Instant::now();
        while !piece(&folder, end).exists() && waited.elapsed() < Duration::from_secs(6) {
            std::thread::sleep(Duration::from_millis(100));
        }
        let pieces: Vec<PathBuf> = (first..end).map(|number| piece(&folder, number)).filter(|piece| piece.exists()).collect();
        let result = if pieces.is_empty() {
            Err("The replay buffer had no whole second to save yet".to_string())
        } else {
            let from = start + Duration::from_secs(first);
            let to = from + Duration::from_secs(pieces.len() as u64);
            save_pieces(&pieces, &path, sound.map(|tap| (tap, from, to)))
        };
        let length = clock(pieces.len() as f64);
        let said = with_extras(result, &path, gif, looping, |file| format!("Saved the last {length} as {file}"));
        let mut state = engine::lock(&state);
        state.finishing -= 1;
        state.said.push(said);
    });
}

/// Join the buffer's `pieces` into `path`, with the sound heard between the two instants.
fn save_pieces(pieces: &[PathBuf], path: &Path, sound: Option<(Arc<control::Tap>, Instant, Instant)>) -> Result<(), String> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("Could not make {}: {e}", folder.display()))?;
    }
    let list = path.with_extension("pieces.txt");
    // the concat list's quoting: a ' in a path closes the quote, is escaped, opens it again
    let text: String = pieces.iter().map(|piece| format!("file '{}'\n", piece.to_string_lossy().replace('\'', r"'\''"))).collect();
    std::fs::write(&list, text).map_err(|e| e.to_string())?;
    let wav = path.with_extension("sound.wav");
    let with_sound = match &sound {
        Some((tap, from, to)) => {
            let mut wave = Wav::create(&wav, tap.rate)?;
            let mut samples = Vec::new();
            tap.read(tap.frame_at(*from), tap.frame_at(*to), &mut samples);
            wave.add(&samples)?;
            wave.finish()?;
            true
        }
        None => false,
    };
    let mut command = program::command(Program::Ffmpeg);
    command.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "concat", "-safe", "0", "-i"]).arg(&list);
    if with_sound {
        command.arg("-i").arg(&wav).args(["-map", "0:v", "-map", "1:a"]).args(Format::H264.audio_args()).args(PADDED);
    }
    command.args(["-c:v", "copy", "-movflags", "+faststart"]).arg(path);
    let result = run_to_end(&mut command);
    let _ = std::fs::remove_file(&list);
    let _ = std::fs::remove_file(&wav);
    result
}

/// The sound padded with silence and cut where the picture ends: with `-shortest` alone a sound
/// shorter than the picture cut the picture, and an empty one (an input that never delivered) left no video.
const PADDED: [&str; 3] = ["-af", "apad", "-shortest"];

/// Put `picture` and `sound` together into `path`, the picture as it is.
fn join(picture: &Path, sound: &Path, format: Format, path: &Path) -> Result<(), String> {
    let mut command = program::command(Program::Ffmpeg);
    command.args(["-hide_banner", "-loglevel", "error", "-y", "-i"]).arg(picture).arg("-i").arg(sound);
    command.args(["-map", "0:v", "-map", "1:a", "-c:v", "copy"]).args(format.audio_args()).args(PADDED);
    if format == Format::H264 {
        command.args(["-movflags", "+faststart"]);
    }
    run_to_end(command.arg(path))
}

/// Run ffmpeg's `command` to its end; what it said last when it failed.
pub(super) fn run_to_end(command: &mut std::process::Command) -> Result<(), String> {
    command.stdin(Stdio::null()).stdout(Stdio::null());
    let child =
        program::Child::spawn(Program::Ffmpeg, command, ERRORS_KEPT, "ffmpeg errors").map_err(|not| not.say("ffmpeg did not start"))?;
    let (status, said) = child.wait();
    if status.map_err(|e| e.to_string())?.success() { Ok(()) } else { Err(last_line(&said)) }
}

/// "1:05", "0:30".
pub fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

pub(super) fn name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

/// 16-bit stereo sound written into its file as it comes; the lengths in its header are put in at `finish`.
struct Wav {
    file: std::io::BufWriter<std::fs::File>,
    bytes: u32,
}

impl Wav {
    fn create(path: &Path, rate: u32) -> Result<Wav, String> {
        let channels = control::TAP_CHANNELS as u16;
        let file = std::fs::File::create(path).map_err(|e| format!("Could not write {}: {e}", path.display()))?;
        let mut header = Vec::with_capacity(44);
        header.extend(b"RIFF");
        header.extend(36u32.to_le_bytes());
        header.extend(b"WAVEfmt ");
        header.extend(16u32.to_le_bytes());
        header.extend(1u16.to_le_bytes()); // PCM
        header.extend(channels.to_le_bytes());
        header.extend(rate.to_le_bytes());
        header.extend((rate * channels as u32 * 2).to_le_bytes());
        header.extend((channels * 2).to_le_bytes());
        header.extend(16u16.to_le_bytes());
        header.extend(b"data");
        header.extend(0u32.to_le_bytes());
        let mut file = std::io::BufWriter::new(file);
        file.write_all(&header).map_err(|e| e.to_string())?;
        Ok(Wav { file, bytes: 0 })
    }

    fn add(&mut self, samples: &[f32]) -> Result<(), String> {
        let data: Vec<u8> = samples.iter().flat_map(|sample| ((sample.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).to_le_bytes()).collect();
        self.file.write_all(&data).map_err(|e| e.to_string())?;
        self.bytes = self.bytes.saturating_add(data.len() as u32);
        Ok(())
    }

    fn finish(self) -> Result<(), String> {
        let mut file = self.file.into_inner().map_err(|e| e.to_string())?;
        let mut put = |at: u64, value: u32| -> std::io::Result<()> {
            file.seek(SeekFrom::Start(at))?;
            file.write_all(&value.to_le_bytes())
        };
        put(4, 36 + self.bytes).and_then(|()| put(40, self.bytes)).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoder_names_are_read_below_the_legend() {
        let listing = "Encoders:\n V..... = Video\n ...X.. = Codec is experimental\n ------\n V....D a64multi             Multicolor \
                       charset\n VF.... libx264              libx264 H.264\n VFS... prores_ks            Apple ProRes (iCodec Pro)\n";
        assert_eq!(encoder_names(listing), ["a64multi", "libx264", "prores_ks"]);
        assert!(encoder_names("").is_empty());
    }

    #[test]
    fn frames_are_written_by_the_clock() {
        let start = Instant::now();
        let at = |seconds: f64| start + Duration::from_secs_f64(seconds);
        // the first grab is one frame; a 50 fps show into a 60 fps file now and then writes one twice
        assert_eq!(due(start, start, 60, 0), 1);
        assert_eq!(due(start, at(0.02), 60, 1), 1);
        assert_eq!(due(start, at(0.04), 60, 2), 1);
        assert_eq!(due(start, at(0.1), 60, 6), 1);
        // a grab ahead of its time (a 120 Hz show into 60) writes nothing
        assert_eq!(due(start, at(0.0083), 60, 1), 0);
        // a stall is filled, a sleep of the computer only up to `STALL`
        assert_eq!(due(start, at(5.0), 30, 30), 121);
        assert_eq!(due(start, at(3600.0), 30, 30), 300);
    }

    #[test]
    fn a_wav_says_its_length() {
        let path = std::env::temp_dir().join(format!("fraktvlizer-wav-{}.wav", std::process::id()));
        let mut wav = Wav::create(&path, 48000).unwrap();
        wav.add(&[0.0, 0.5]).unwrap();
        wav.add(&[-1.0, 2.0]).unwrap();
        wav.finish().unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes.len(), 44 + 8);
        assert_eq!(&bytes[40..44], &8u32.to_le_bytes());
        // clipped at full scale
        assert_eq!(i16::from_le_bytes([bytes[50], bytes[51]]), i16::MAX);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn every_format_has_its_arguments() {
        for format in Format::ALL {
            for quality in 0..format.qualities().len() + 1 {
                assert!(!format.video_args(quality).is_empty());
            }
        }
        assert_eq!(clock(65.4), "1:05");
    }

    /// What the recorder said once nothing is left running, waiting up to a minute.
    fn said_when_done(recorder: &Recorder) -> Vec<Result<String, String>> {
        let waited = Instant::now();
        loop {
            {
                let mut state = engine::lock(&recorder.state);
                if state.take.is_none() && state.finishing == 0 && !state.said.is_empty() {
                    return std::mem::take(&mut state.said);
                }
            }
            assert!(waited.elapsed() < Duration::from_secs(60), "the recorder never finished");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The UI asks for frames only while `recording()`: a take that clears it as it starts gets one frame (2026-11-19).
    #[test]
    fn a_take_stays_recording_once_the_recorder_has_it() {
        let recorder = Recorder::default();
        let path = std::env::temp_dir().join(format!("fraktvlizer-recording-{}.mp4", std::process::id()));
        recorder.start(Take {
            path,
            fps: 30,
            format: Format::H264,
            quality: 0,
            sound: None,
            limit: LONGEST,
            timed: true,
            gif: None,
            looping: None,
        });
        // polled, not slept: the recorder thread asks ffmpeg for its encoders first, which took over 300 ms while
        // the whole suite ran (2026-11-24)
        assert!(soon(|| recorder.recording()), "the take never started");
        std::thread::sleep(Duration::from_millis(300));
        assert!(recorder.recording(), "the take ended by itself");
        recorder.stop();
        assert!(soon(|| !recorder.recording()), "the take never stopped");
    }

    /// Whether `done` comes true within `SOON`, asked every 20 ms.
    fn soon(done: impl Fn() -> bool) -> bool {
        let waited = Instant::now();
        while !done() {
            if waited.elapsed() > SOON {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    }

    /// How long a test waits for the recorder thread: far past its time on an idle machine (well under a second),
    /// for a busy one running the whole suite.
    const SOON: Duration = Duration::from_secs(20);

    /// A take with sound and Last from the replay buffer, through the real ffmpeg, with grabs
    /// coming at 25 a second into 30 fps files. Needs ffmpeg:
    /// `cargo test -p fraktvlizer takes_and_the_replay_buffer -- --ignored`.
    #[test]
    #[ignore]
    fn takes_and_the_replay_buffer_make_files() {
        let folder = std::env::temp_dir().join(format!("fraktvlizer-takes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let start = Instant::now();
        let tap = Arc::new(control::Tap::new(48000));
        let tone: Vec<f32> = (0..48000 * 3).map(|i| (i as f32 / 48000.0 * 440.0 * std::f32::consts::TAU).sin() * 0.5).collect();
        tap.push(&tone, 1, start);
        let grab = |i: u32| output::Grab {
            at: start + Duration::from_millis(40 * i as u64),
            size: (64, 36),
            rgba: vec![(i * 4) as u8; 64 * 36 * 4],
        };
        for format in Format::ALL {
            let recorder = Recorder::default();
            let path = folder.join(format!("take.{}", format.extension()));
            recorder.start(Take {
                path: path.clone(),
                fps: 30,
                format,
                quality: 0,
                sound: Some(tap.clone()),
                limit: LONGEST,
                timed: false,
                gif: None,
                looping: None,
            });
            // the start must be in before the frames
            std::thread::sleep(Duration::from_millis(250));
            // the recorder asks ffmpeg for its encoders before it takes anything
            let asked = Instant::now();
            while ENCODERS.get().is_none() && asked.elapsed() < SOON {
                std::thread::sleep(Duration::from_millis(10));
            }
            // Homebrew's ffmpeg has no HAP
            if !format.writable() {
                recorder.stop();
                continue;
            }
            // from now, not from the test's start: a slow ffmpeg made the later takes' grabs so old that
            // the time up to the stop read as a frozen picture
            let now = Instant::now();
            for i in 0..50 {
                recorder.frames().send(output::Grab { at: now + Duration::from_millis(40 * i), ..grab(i as u32) }).unwrap();
            }
            std::thread::sleep(Duration::from_millis(250));
            recorder.stop();
            let said = said_when_done(&recorder);
            assert!(said.iter().all(Result::is_ok), "{format:?}: {said:?}");
            assert!(path.is_file(), "{format:?} made no file");
            assert!(!path.with_extension("sound.wav").exists() && !path.with_extension(format!("picture.{}", format.extension())).exists());
        }
        // a timed take whose grabs stop after 0.4 s (a stalled GPU) still lasts its 2 s, and says
        // how long it stands still
        let recorder = Recorder::default();
        let path = folder.join("stalled.mp4");
        recorder.start(Take {
            path: path.clone(),
            fps: 30,
            format: Format::H264,
            quality: 0,
            sound: Some(tap.clone()),
            limit: Duration::from_secs(2),
            timed: true,
            gif: None,
            looping: None,
        });
        std::thread::sleep(Duration::from_millis(250));
        let now = Instant::now();
        for i in 0..10 {
            recorder.frames().send(output::Grab { at: now + Duration::from_millis(40 * i), ..grab(i as u32) }).unwrap();
        }
        let said = said_when_done(&recorder);
        assert!(said.iter().any(|said| said.as_ref().is_err_and(|said| said.contains(", 0:02, but 1.6 s of it stands still"))), "{said:?}");
        let recorder = Recorder::default();
        recorder.buffer(Some(30));
        std::thread::sleep(Duration::from_millis(250));
        for i in 0..75 {
            recorder.frames().send(grab(i)).unwrap();
        }
        std::thread::sleep(Duration::from_millis(500));
        let last = folder.join("last.mp4");
        recorder.save_last(2, last.clone(), Some(tap.clone()), Some(Gif { side: 480, fps: 15, only: true }), None);
        let said = said_when_done(&recorder);
        assert!(said.iter().all(Result::is_ok), "{said:?}");
        assert!(!last.is_file(), "GIF only leaves no video");
        let gif = std::fs::read(last.with_extension("gif")).unwrap();
        assert!(gif.starts_with(b"GIF89a"));
        recorder.buffer(None);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A window take through the real ffmpeg: an odd-sized window (H.264 needs even sides) at 20
    /// screenshots a second for a 1 s take, then frames past its end are not written. Needs ffmpeg:
    /// `cargo test -p fraktvlizer a_window_take_makes_a_file_of_its_length -- --ignored`.
    #[test]
    #[ignore]
    fn a_window_take_makes_a_file_of_its_length() {
        let folder = std::env::temp_dir().join(format!("fraktvlizer-window-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let path = folder.join("window.mp4");
        let state = Arc::new(Mutex::new(State::default()));
        let take = WindowTake::start(path.clone(), Duration::from_secs(1), state.clone());
        let image = Arc::new(eframe::egui::ColorImage::filled([65, 37], eframe::egui::Color32::from_rgb(200, 60, 20)));
        let start = Instant::now();
        for i in 0..30 {
            let _ = take.frames().send((start + Duration::from_millis(50 * i), image.clone()));
        }
        // the UI's handle gone, as when the app quits
        let done = take.done.clone();
        drop(take);
        let waited = Instant::now();
        while !done.load(std::sync::atomic::Ordering::Relaxed) && waited.elapsed() < SOON {
            std::thread::sleep(Duration::from_millis(50));
        }
        let said = std::mem::take(&mut engine::lock(&state).said);
        assert_eq!(said, vec![Ok("Saved window.mp4, 65 × 37, 1 s".to_string())]);
        assert!(path.is_file());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
