//! The camera: a webcam or capture card, picked in File › Settings… › Inputs, or by a camera clip
//! for itself (`Clip::device`). Captured by the `ffmpeg` program like video, from the system's own
//! camera interface (AVFoundation, DirectShow, Video4Linux), so no camera library and no code per
//! platform beyond its arguments. ffmpeg writes PAM frames to a pipe; each carries its size, so the
//! camera's own shape needs no probing.
//!
//! One capture per camera for the whole process: the main and the thumbnail engine read the same
//! newest frame (some systems refuse a camera opened twice). It starts on a thread when a clip or
//! patch first draws the camera, never inside an output frame, and stops `IDLE` after the last one
//! did, so the camera's light goes off.
//! shortcut: two cameras of the same name (two Kinects' colour cameras) are one to ffmpeg, which opens
//! the first; address the second by its index (AVFoundation) or alternative name (DirectShow) when
//! someone plays two at once.
use crate::program::{self, Program};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::Stdio;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// What a clip plays from outside the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum Feed {
    /// A camera: the clip's own, or the one chosen in Settings.
    Camera,
    /// An Azure Kinect's depth, near white (`depth.rs`).
    Depth,
    /// The same Kinect's infrared picture, from the same stream.
    Infrared,
}

impl Feed {
    pub fn name(self) -> &'static str {
        match self {
            Feed::Camera => "Camera",
            Feed::Depth => "Depth",
            Feed::Infrared => "Infrared",
        }
    }

    /// Its clip's parameters and their defaults.
    pub fn params(self) -> &'static [(&'static str, f32)] {
        match self {
            Feed::Camera => &CAMERA_PARAMS,
            Feed::Depth => &crate::DEPTH_PARAMS,
            Feed::Infrared => &crate::INFRARED_PARAMS,
        }
    }

    /// How its clip's value at `index` reads.
    pub fn reading(self, index: usize) -> crate::Reading {
        match (self, index) {
            // Fill and Mirror are switches: `feed_place` reads them past 0.5
            (_, 0 | 1) => crate::Reading::Steps(crate::Steps::names(&["Off", "On"])),
            (Feed::Camera, _) => crate::Reading::Plain,
            (Feed::Depth, _) => crate::depth::depth_reading(index),
            (Feed::Infrared, _) => crate::depth::infrared_reading(index),
        }
    }

    /// What it is, for people (`*Name*` its values), for a feed with its own.
    pub fn about(self) -> Option<&'static str> {
        match self {
            Feed::Camera => None,
            Feed::Depth => Some(crate::DEPTH_ABOUT),
            Feed::Infrared => Some(crate::INFRARED_ABOUT),
        }
    }

    /// Why the camera or Kinect `which` (None: the default) gives no picture, when it tried and failed.
    pub fn error(self, which: Option<&str>) -> Option<String> {
        match self {
            Feed::Camera => camera_error(which),
            Feed::Depth | Feed::Infrared => crate::depth_error(which),
        }
    }

    /// The newest frame of the camera or Kinect `which` (None: the default), starting the capture when
    /// it is not running. Never waits. The depth camera decodes on `device`, in `mode` (None: whichever
    /// runs).
    pub(crate) fn newest_frame(
        self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mode: Option<kinect::Mode>,
        which: Option<&str>,
    ) -> Option<Frame> {
        match self {
            Feed::Camera => newest(which),
            Feed::Depth => crate::depth::newest(device, queue, false, mode, which),
            Feed::Infrared => crate::depth::newest(device, queue, true, mode, which),
        }
    }
}

/// A camera clip's parameters (`Clip::params`) and a Camera node's: Fill (1 crops the camera to
/// the composition's shape, 0 shows all of it with black bars) and Mirror (1 flips it, as a
/// webcam's own preview does).
pub const CAMERA_PARAMS: [(&str, f32); 2] = [("Fill", 1.0), ("Mirror", 1.0)];

/// Frames are at most this wide, as video's: a pipe moves four bytes per pixel per frame.
const MAX_WIDTH: u32 = 1280;
/// The capture stops this long after nothing drew the camera.
const IDLE: Duration = Duration::from_secs(2);
/// After a start that failed (no camera, no permission) it is tried again only this much later.
const RETRY: Duration = Duration::from_secs(5);

/// How a camera's or a Kinect's frames come, for Settings › Kinect.
#[derive(Clone, Debug, PartialEq)]
pub enum Flow {
    /// Nothing draws it, so it is not open.
    Idle,
    /// Opening, or open but its first frame not yet due.
    Starting,
    /// Frames come, this many a second; `cut_off` while the camera lately sent frames that came short.
    Running { fps: f32, cut_off: bool },
    /// Open, but no frame for this many seconds.
    Stalled(u64),
    /// It tried and failed: why. Tried again while a clip asks for it.
    Failed(String),
}

/// The rate is counted over the frames of this long.
const RATE_OVER: Duration = Duration::from_secs(2);
/// No frame for this long after the last is a stall.
const STALLED_AFTER: Duration = Duration::from_secs(2);
/// No first frame for this long after opening is a stall: a camera through DirectShow takes about 3 s.
const FIRST_FRAME_LONGEST: Duration = Duration::from_secs(10);
/// A cut-off frame is said for this long.
const CUT_OFF_SAID: Duration = Duration::from_secs(5);

/// When a stream's frames came, from its opening: how it flows (`Flow`).
#[derive(Default)]
pub(crate) struct Arrivals {
    opened: Option<Instant>,
    times: std::collections::VecDeque<Instant>,
    cut_off: Option<Instant>,
}

impl Arrivals {
    pub(crate) fn opened(&mut self) {
        *self = Arrivals { opened: Some(Instant::now()), ..Default::default() };
    }

    pub(crate) fn closed(&mut self) {
        *self = Arrivals::default();
    }

    pub(crate) fn arrived(&mut self) {
        let now = Instant::now();
        self.times.push_back(now);
        while self.times.front().is_some_and(|first| now - *first > RATE_OVER) {
            self.times.pop_front();
        }
    }

    pub(crate) fn cut_off(&mut self) {
        self.cut_off = Some(Instant::now());
    }

    /// How an open stream's frames come.
    pub(crate) fn flow(&self) -> Flow {
        let Some(last) = self.times.back() else {
            return match self.opened {
                Some(opened) if opened.elapsed() > FIRST_FRAME_LONGEST => Flow::Stalled(opened.elapsed().as_secs()),
                _ => Flow::Starting,
            };
        };
        if last.elapsed() > STALLED_AFTER {
            return Flow::Stalled(last.elapsed().as_secs());
        }
        let first = self.times.front().unwrap_or(last);
        let span = (*last - *first).as_secs_f32();
        let fps = if span > 0.0 { (self.times.len() - 1) as f32 / span } else { 0.0 };
        Flow::Running { fps, cut_off: self.cut_off.is_some_and(|at| at.elapsed() < CUT_OFF_SAID) }
    }
}

#[derive(Clone)]
pub(crate) struct Frame {
    /// Unique over the process, so an engine uploads each frame once.
    pub serial: u64,
    pub size: (u32, u32),
    pub pixels: Pixels,
}

#[derive(Clone)]
pub(crate) enum Pixels {
    /// RGBA8, row by row, for the engine to upload.
    Rgba(Arc<Vec<u8>>),
    /// Already on the GPU, `PREVIEW_FORMAT`, filled in place frame by frame (the depth decode's).
    Texture(wgpu::Texture),
}

#[derive(Default)]
struct State {
    /// The camera Settings chose, by name as `cameras` lists it; None = the system's first.
    chosen: Option<String>,
    /// The picture height asked of the cameras (`choose_camera_size`); None = each camera's own.
    height: Option<u32>,
    /// By the camera's name (None: the system's first). A clip on the chosen camera and one naming it
    /// share one capture (`key`).
    /// shortcut: a clip naming the system's first while Settings says "First camera" opens it twice,
    /// which AVFoundation allows; resolve None to its name if a system refuses.
    captures: HashMap<Option<String>, Capture>,
    /// The frames' serial, one over every camera.
    serial: u64,
}

/// One camera's capture.
#[derive(Default)]
struct Capture {
    running: bool,
    /// When an engine last asked for a frame.
    wanted: Option<Instant>,
    failed: Option<Instant>,
    error: Option<String>,
    frame: Option<Frame>,
    /// When its frames came, for Settings › Kinect (`camera_flow`).
    arrivals: Arrivals,
    /// Bumped by `choose_camera_size`, so a capture at the size asked before ends.
    run: u64,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);

impl State {
    /// The capture of the camera a clip naming `device` reads: that camera, or the chosen one for None.
    fn key(&self, device: Option<&str>) -> Option<String> {
        device.map(String::from).or_else(|| self.chosen.clone())
    }
}

/// Capture clips on the default camera from the camera `name` (as `cameras` lists it; None = the
/// first) from now on.
pub fn choose_camera(name: Option<String>) {
    crate::lock(&STATE).chosen = name;
}

/// Ask the cameras for pictures `height` rows high (16:9) from now on; None = each camera's own
/// size. Smaller is quicker over USB; a camera that cannot do it starts at its own size.
pub fn choose_camera_size(height: Option<u32>) {
    let mut state = crate::lock(&STATE);
    if state.height != height {
        state.height = height;
        for capture in state.captures.values_mut() {
            capture.run += 1;
            (capture.failed, capture.error, capture.frame) = (None, None, None);
        }
    }
}

/// Why the camera `device` (None: the one Settings chose) gives no picture, when it tried and failed.
pub fn camera_error(device: Option<&str>) -> Option<String> {
    let state = crate::lock(&STATE);
    state.captures.get(&state.key(device))?.error.clone()
}

/// The newest frame of the camera `device` (None: the one Settings chose), starting its capture when
/// it is not running. Never waits.
pub(crate) fn newest(device: Option<&str>) -> Option<Frame> {
    let mut state = crate::lock(&STATE);
    let (key, height) = (state.key(device), state.height);
    let capture = state.captures.entry(key.clone()).or_default();
    capture.wanted = Some(Instant::now());
    if !capture.running && capture.failed.is_none_or(|at| at.elapsed() > RETRY) {
        capture.running = start_capture(capture.run, key, height);
        if capture.running {
            capture.arrivals.opened();
        }
    }
    capture.frame.clone()
}

/// How the frames of the camera `device` (None: the one Settings chose) come. Starts nothing.
fn camera_flow(device: Option<&str>) -> Flow {
    let state = crate::lock(&STATE);
    let Some(capture) = state.captures.get(&state.key(device)) else { return Flow::Idle };
    match (&capture.error, capture.running) {
        (_, true) => capture.arrivals.flow(),
        (Some(error), false) => Flow::Failed(error.clone()),
        (None, false) => Flow::Idle,
    }
}

/// How the frames of the colour camera of the Kinect with serial number `serial` come. Starts nothing.
pub(crate) fn kinect_colour_flow(serial: &str) -> Flow {
    camera_flow(Some(&kinect_camera(serial)))
}

/// The name AVFoundation and DirectShow give every Azure Kinect's colour camera.
const KINECT_CAMERA: &str = "Azure Kinect 4K Camera";

/// How the colour camera of the Kinect with serial number `serial` is listed and named by clips: told
/// apart by the serial, which it shares with the depth camera, and opened by `system_name`.
fn kinect_camera(serial: &str) -> String {
    format!("{KINECT_CAMERA} ({serial})")
}

/// The serial number in a name `kinect_camera` made.
fn kinect_serial(name: &str) -> Option<&str> {
    name.strip_prefix(KINECT_CAMERA)?.strip_prefix(" (")?.strip_suffix(')')
}

/// The camera `name` as ffmpeg's input knows it: a Kinect's colour camera where the system has it
/// (`kinect::Kinect::colour_camera`), any other camera by its name. A Kinect's that is not plugged in is the
/// first Kinect's, as its depth is (`depth.rs` `stream_key`). Blocks while ffmpeg lists the cameras.
fn system_name(name: Option<&str>) -> Result<Option<String>, String> {
    let Some(serial) = name.and_then(kinect_serial) else { return Ok(name.map(String::from)) };
    let found = kinect::Kinect::colour_camera(serial)
        .or_else(|| kinect::Kinect::colour_serials().first().and_then(|first| kinect::Kinect::colour_camera(first)));
    match found {
        Some(kinect::ColourCameraAt::Node(path)) => Ok(Some(path)),
        // AVFoundation takes a camera by its place in its list
        Some(kinect::ColourCameraAt::Nth(nth)) if cfg!(target_os = "macos") => {
            let place = system_cameras().iter().enumerate().filter(|(_, name)| *name == KINECT_CAMERA).nth(nth).map(|(at, _)| at);
            place
                .map(|at| Some(at.to_string()))
                .ok_or_else(|| format!("ffmpeg does not list the colour camera of the Azure Kinect {serial}"))
        }
        // shortcut: DirectShow by name, the first Kinect's; ffmpeg's -video_device_number would pick the how-manyth
        Some(kinect::ColourCameraAt::Nth(_)) => Ok(Some(KINECT_CAMERA.into())),
        None => Err(format!("The colour camera of the Azure Kinect {serial} is not plugged in")),
    }
}

/// The newest frame of the colour camera of the Kinect with serial number `serial`, starting it: the
/// depth camera's cloud takes its colours from it (`depth.rs` `colour_of`). None for "" (no serial read).
pub(crate) fn kinect_colour(serial: &str) -> Option<Frame> {
    if serial.is_empty() { None } else { newest(Some(&kinect_camera(serial))) }
}

/// Put `rgba` of `size` in as the newest frame of the camera `device` (None: the one Settings chose)
/// and hold off a real capture: for tests, which must never turn a camera on.
#[doc(hidden)]
pub fn put_test_frame(size: (u32, u32), rgba: Vec<u8>, device: Option<&str>) {
    let key = crate::lock(&STATE).key(device);
    with_capture(&key, |capture, serial| {
        // as if a capture ran, so `newest` starts none
        capture.running = true;
        *serial += 1;
        capture.frame = Some(Frame { serial: *serial, size, pixels: Pixels::Rgba(Arc::new(rgba)) });
    });
}

/// `change` the capture of `key` (made when there is none), with the frames' serial.
fn with_capture<T>(key: &Option<String>, change: impl FnOnce(&mut Capture, &mut u64) -> T) -> T {
    let mut state = crate::lock(&STATE);
    let state = &mut *state;
    change(state.captures.entry(key.clone()).or_default(), &mut state.serial)
}

/// Start a "camera" worker for capture `run` of the camera `name`; whether it started.
fn start_capture(run: u64, name: Option<String>, height: Option<u32>) -> bool {
    let stopped = name.clone();
    // run once: a stopped worker never runs it again
    let mut once = Some(move || {
        let system = match system_name(name.as_deref()) {
            Ok(system) => system,
            Err(error) => return captured(&name, run, Err(error)),
        };
        let system = system.as_deref();
        // without a height asked for, the largest size at full rate: a camera's own pick is its largest, which can
        // be slow (an Azure Kinect's 4096 × 3072 at 15 fps), and every frame is scaled to `MAX_WIDTH` anyway
        let size = height.map(|h| (h * 16 / 9, h)).or_else(|| largest_at_full_rate(system));
        // a size the camera refuses ends ffmpeg at once: then its own size
        let result = capture_frames(run, (&name, system), size)
            .or_else(|error| if size.is_some() { capture_frames(run, (&name, system), None) } else { Err(error) });
        captured(&name, run, result);
    });
    crate::worker::named("camera", crate::worker::After::Stop)
        // the camera clip's inspector says it (`camera_error`)
        .says_itself()
        // a panic left `running` set, and the camera never started again until a restart
        .on_stop(move |_| captured(&stopped, run, Err("The camera stopped (crash.log in the settings folder has why)".into())))
        .spawn(move || {
            if let Some(capture) = once.take() {
                capture();
            }
        })
        .is_ok()
}

/// Capture `run` of the camera `name` is over, with what became of it.
fn captured(name: &Option<String>, run: u64, result: Result<(), String>) {
    with_capture(name, |capture, _| {
        capture.running = false;
        capture.arrivals.closed();
        if capture.run == run {
            capture.frame = None;
            if let Err(error) = result {
                (capture.failed, capture.error) = (Some(Instant::now()), Some(error));
            }
        }
    });
}

/// Run ffmpeg on the camera `name` (`system` to ffmpeg, `system_name`) until nothing wants it, another
/// size is asked for, or it ends.
fn capture_frames(run: u64, (name, system): (&Option<String>, Option<&str>), size: Option<(u32, u32)>) -> Result<(), String> {
    let mut command = program::command(Program::Ffmpeg);
    command
        .args(["-v", "error", "-nostdin"])
        .args(input(system, size)?)
        // passthrough: at its own size a Mac camera (1552 × 1552, macOS 26) reports a rate of 1000k, and
        // ffmpeg's constant-rate output then repeated the first frame for ever
        .args(["-fps_mode", "passthrough"])
        .args(["-an", "-vf", &format!("scale='min({MAX_WIDTH},iw)':-2"), "-f", "image2pipe", "-c:v", "pam", "-pix_fmt", "rgba", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    // its errors are read as they come: a capture card that kept printing errors filled the pipe,
    // ffmpeg waited on it and the camera froze
    let mut child = program::Child::spawn(Program::Ffmpeg, &mut command, program::Keep::Last(8), "camera stderr")
        .map_err(|_| "The camera needs ffmpeg, which is neither beside the app nor on the PATH".to_string())?;
    let mut frames = BufReader::new(child.take_stdout().expect("piped"));
    let mut said_before = String::new();
    let ended = loop {
        let Some((size, rgba)) = read_pam(&mut frames) else { break true };
        // a camera losing data on its USB port sends MJPEG frames that end early, which ffmpeg's decoder
        // says as it fills the rest (a Kinect on a busy controller showed its lower half green)
        let said = child.said();
        let cut_off = said != said_before && said.to_lowercase().contains("jpeg");
        said_before = said;
        let over = with_capture(name, |capture, serial| {
            if capture.run != run || capture.wanted.is_none_or(|at| at.elapsed() > IDLE) {
                return true;
            }
            *serial += 1;
            capture.frame = Some(Frame { serial: *serial, size, pixels: Pixels::Rgba(Arc::new(rgba)) });
            capture.error = None;
            capture.arrivals.arrived();
            if cut_off {
                capture.arrivals.cut_off();
            }
            false
        });
        if over {
            break false;
        }
    };
    child.kill();
    let (_, said) = child.wait();
    if !ended {
        return Ok(());
    }
    let last = said.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or("it gave no picture").trim();
    Err(format!("The camera did not start: {last}"))
}

/// ffmpeg's input arguments for the camera `name` on this system, at `size` where asked.
fn input(name: Option<&str>, size: Option<(u32, u32)>) -> Result<Vec<String>, String> {
    // shortcut: a height asked for in Settings is taken as 16:9, which every webcam and capture card offers at 720 and
    // 480; ask the camera's modes (`modes`) if one refuses
    let size: Vec<String> = size.map(|(w, h)| vec!["-video_size".to_string(), format!("{w}x{h}")]).unwrap_or_default();
    let mut args: Vec<String> = if cfg!(target_os = "macos") {
        // without a rate ffmpeg asks for 29.97, which most Mac cameras refuse;
        // shortcut: a camera that cannot do 30 does not start, offer rates when one shows up
        let device = format!("{}:none", name.unwrap_or("0"));
        ["-f", "avfoundation", "-framerate", "30", "-i", &device].map(String::from).into()
    } else if cfg!(windows) {
        let name = match name {
            Some(name) => name.to_string(),
            None => cameras().into_iter().next().ok_or("No camera was found")?,
        };
        ["-f".into(), "dshow".into(), "-i".into(), format!("video={name}")].into()
    } else {
        ["-f", "v4l2", "-i", name.unwrap_or("/dev/video0")].map(String::from).into()
    };
    // input options go before the `-i` they are for
    let at = args.iter().position(|arg| arg == "-i").unwrap_or(0);
    args.splice(at..at, size);
    Ok(args)
}

/// The largest size camera `name` offers at 30 fps or more, up to `MOST_ASKED` wide, asked of ffmpeg on the
/// capture's worker; None where it cannot say, and the camera picks. AVFoundation lists its modes when asked for a size it
/// lacks, DirectShow with `-list_options`. shortcut: not on Linux, where V4L2's listing has no rates;
/// read them with VIDIOC_ENUM_FRAMEINTERVALS when a Linux camera starts slow.
fn largest_at_full_rate(name: Option<&str>) -> Option<(u32, u32)> {
    let args: Vec<String> = if cfg!(target_os = "macos") {
        let device = format!("{}:none", name.unwrap_or("0"));
        ["-f", "avfoundation", "-framerate", "30", "-video_size", "1x1", "-i", &device].map(String::from).into()
    } else if cfg!(windows) {
        let name = name.map(String::from).or_else(|| cameras().into_iter().next())?;
        ["-list_options".into(), "true".into(), "-f".into(), "dshow".into(), "-i".into(), format!("video={name}")].into()
    } else {
        return None;
    };
    let out = program::command(Program::Ffmpeg).arg("-hide_banner").args(args).stdin(Stdio::null()).stdout(Stdio::null()).output().ok()?;
    let modes = modes(&String::from_utf8_lossy(&out.stderr));
    // 29.97 counts as 30
    modes.into_iter().filter(|&(w, _, fps)| fps >= 29.9 && w <= MOST_ASKED).max_by_key(|&(w, h, _)| w * h).map(|(w, h, _)| (w, h))
}

/// The widest picture asked of a camera that picks no size of its own: frames are scaled to `MAX_WIDTH`
/// anyway, and an Azure Kinect's 3840 × 2160 at 30 fps only costs ffmpeg the scaling (1080 p, the user's
/// answer, 2026-12-04).
const MOST_ASKED: u32 = 1920;

/// The modes in ffmpeg's log, each a width, height and the highest rate it gives: AVFoundation's
/// `1920x1080@[30.000030 30.000030]fps`, DirectShow's `min s=640x480 fps=5 max s=1920x1080 fps=30`.
fn modes(log: &str) -> Vec<(u32, u32, f32)> {
    let size = |text: &str| {
        let (w, h) = text.split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    };
    log.lines()
        .filter_map(|line| {
            if let Some((before, after)) = line.split_once("@[") {
                let (w, h) = size(before.split_whitespace().last()?)?;
                let fps = after.split(']').next()?.split_whitespace().filter_map(|f| f.parse::<f32>().ok()).reduce(f32::max)?;
                return Some((w, h, fps));
            }
            let (_, max) = line.split_once("max s=")?;
            let mut words = max.split_whitespace();
            let (w, h) = size(words.next()?)?;
            let fps = words.next()?.strip_prefix("fps=")?.parse().ok()?;
            Some((w, h, fps))
        })
        .collect()
}

/// The cameras this system has, by the names Settings stores. Blocks while ffmpeg looks: call it
/// off the frame's path.
pub fn cameras() -> Vec<String> {
    if !cfg!(any(target_os = "macos", windows)) {
        let mut found: Vec<String> = std::fs::read_dir("/dev")
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("video")))
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        found.sort();
        return found;
    }
    with_kinects(system_cameras(), &kinect::Kinect::colour_serials())
}

/// The cameras as AVFoundation or DirectShow list them through ffmpeg, in its order (AVFoundation's
/// index is the place in it). Blocks while ffmpeg looks.
fn system_cameras() -> Vec<String> {
    let (format, input) = if cfg!(target_os = "macos") { ("avfoundation", "") } else { ("dshow", "dummy") };
    let Ok(out) = crate::program::command(crate::program::Program::Ffmpeg)
        .args(["-hide_banner", "-f", format, "-list_devices", "true", "-i", input])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    devices(&String::from_utf8_lossy(&out.stderr))
}

/// `found` with the Kinects' colour cameras, which all share one name, listed once per Kinect by its
/// `serials` (`kinect_camera`); as found while none has a serial to tell it by.
fn with_kinects(found: Vec<String>, serials: &[String]) -> Vec<String> {
    let serials: Vec<&String> = serials.iter().filter(|serial| !serial.is_empty()).collect();
    let Some(at) = found.iter().position(|name| name == KINECT_CAMERA).filter(|_| !serials.is_empty()) else { return found };
    let mut listed: Vec<String> = found.into_iter().filter(|name| name != KINECT_CAMERA).collect();
    let at = at.min(listed.len());
    listed.splice(at..at, serials.iter().map(|serial| kinect_camera(serial)));
    listed
}

/// The video devices in ffmpeg's `-list_devices` log, AVFoundation's or DirectShow's.
fn devices(log: &str) -> Vec<String> {
    let mut video = false;
    let mut found = Vec::new();
    for line in log.lines() {
        if line.contains("video devices") {
            video = true;
            continue;
        }
        if line.contains("audio devices") {
            video = false;
            continue;
        }
        // AVFoundation: "[AVFoundation indev @ 0x…] [0] FaceTime HD Camera"
        let rest = line.split_once("] ").map_or("", |(_, rest)| rest);
        if video && let Some((_, name)) = rest.strip_prefix('[').and_then(|rest| rest.split_once("] ")) {
            found.push(name.trim().to_string());
            continue;
        }
        // DirectShow: `[dshow @ 0x…] "Integrated Camera" (video)`, or a quoted name under the
        // "DirectShow video devices" heading in older builds, each followed by an "Alternative name"
        // "(audio, video)" for a capture card; "(none)" for a virtual camera that has not said what it
        // gives yet, as OBS Virtual Camera does until OBS starts it (ffmpeg 9, Windows 11)
        let kinds = line.rsplit_once('(').map_or("", |(_, kinds)| kinds);
        let dshow_video = kinds.starts_with("none)") || kinds.split([',', ')']).any(|kind| kind.trim() == "video");
        if (video || dshow_video) && !line.contains("Alternative name") {
            let mut quoted = line.split('"');
            if let (Some(_), Some(name), Some(_)) = (quoted.next(), quoted.next(), quoted.next()) {
                found.push(name.to_string());
            }
        }
    }
    found
}

/// One PAM frame of RGBA from `reader`: its size and pixels, or None at the end of the stream.
fn read_pam(reader: &mut impl BufRead) -> Option<((u32, u32), Vec<u8>)> {
    let (mut width, mut height, mut depth) = (0, 0, 0);
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line).ok()? == 0 {
            return None;
        }
        let mut words = line.split_whitespace();
        match (words.next(), words.next().and_then(|value| value.parse::<u32>().ok())) {
            (Some("WIDTH"), Some(value)) => width = value,
            (Some("HEIGHT"), Some(value)) => height = value,
            (Some("DEPTH"), Some(value)) => depth = value,
            (Some("ENDHDR"), _) => break,
            _ => {}
        }
    }
    if depth != 4 || width == 0 || height == 0 || width > crate::MAX_SIDE || height > crate::MAX_SIDE {
        return None;
    }
    let mut rgba = vec![0; (width * height * 4) as usize];
    reader.read_exact(&mut rgba).ok()?;
    Some(((width, height), rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With a Kinect plugged in: its colour camera, named by the depth camera's serial as the cloud asks for
    /// it, gives frames. Run alone with `--ignored --nocapture`.
    #[test]
    #[ignore = "needs an Azure Kinect"]
    fn a_kinect_s_colour_camera_starts_by_serial() {
        let serial = kinect::Kinect::serials().into_iter().next().expect("a Kinect is plugged in");
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(15) {
            if let Some(frame) = kinect_colour(&serial) {
                println!("colour frame {:?} after {:?}", frame.size, start.elapsed());
                // the Kinect's pictures are 16:9 or 4:3; a Mac's own camera's square one meant ffmpeg opened that
                let (w, h) = (frame.size.0 * 9, frame.size.1 * 16);
                let (w4, h3) = (frame.size.0 * 3, frame.size.1 * 4);
                assert!(w == h || w4 == h3, "not a Kinect picture: {:?}", frame.size);
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("no colour frame: {:?}", camera_error(Some(&kinect_camera(&serial))));
    }

    /// A stream reads as starting until its first frame is overdue, running at its rate while frames come,
    /// stalled once they stop, and says cut-off frames for a while.
    #[test]
    fn arrivals_say_how_frames_come() {
        let ago = |seconds: f32| Instant::now() - Duration::from_secs_f32(seconds);
        let mut arrivals = Arrivals::default();
        arrivals.opened();
        assert_eq!(arrivals.flow(), Flow::Starting);
        arrivals.opened = Some(ago(11.0));
        assert_eq!(arrivals.flow(), Flow::Stalled(11));
        arrivals.times = (0..31).map(|n| ago(1.0 - n as f32 / 30.0)).collect();
        let Flow::Running { fps, cut_off: false } = arrivals.flow() else { panic!("{:?}", arrivals.flow()) };
        assert!((fps - 30.0).abs() < 0.5, "{fps}");
        arrivals.cut_off();
        assert!(matches!(arrivals.flow(), Flow::Running { cut_off: true, .. }));
        arrivals.times = [ago(3.5)].into();
        assert_eq!(arrivals.flow(), Flow::Stalled(3));
        arrivals.closed();
        assert_eq!(arrivals.flow(), Flow::Starting, "closed is not open: its owner says Idle");
    }

    /// Two Kinects' colour cameras, one name to the system, are listed once each by serial in their place,
    /// and their names give the serial back.
    #[test]
    fn kinect_colour_cameras_are_told_apart_by_serial() {
        let found = vec!["FaceTime HD Camera".to_string(), KINECT_CAMERA.into(), KINECT_CAMERA.into(), "Capture screen 0".into()];
        let listed = with_kinects(found.clone(), &["0001".into(), "0002".into()]);
        assert_eq!(listed, ["FaceTime HD Camera", "Azure Kinect 4K Camera (0001)", "Azure Kinect 4K Camera (0002)", "Capture screen 0"]);
        assert_eq!(kinect_serial(&listed[2]), Some("0002"));
        assert_eq!(kinect_serial(KINECT_CAMERA), None);
        // without a serial to tell them by, as found
        assert_eq!(with_kinects(found.clone(), &["".into()]), found);
    }

    /// AVFoundation's modes as an Azure Kinect's colour camera lists them (macOS 26), and DirectShow's.
    #[test]
    fn modes_are_read_from_either_log() {
        let avfoundation = "[in#0 @ 0xbef018000] Supported modes:\n\
            [in#0 @ 0xbef018000]   3840x2160@[30.000030 30.000030]fps\n\
            [in#0 @ 0xbef018000]   4096x3072@[15.000015 15.000015]fps\n";
        assert_eq!(modes(avfoundation), [(3840, 2160, 30.00003), (4096, 3072, 15.000015)]);
        let dshow = "[dshow @ 0x1]   vcodec=mjpeg  min s=1920x1080 fps=5 max s=1920x1080 fps=30\n\
            [dshow @ 0x1]   pixel_format=yuyv422  min s=640x480 fps=5 max s=640x480 fps=30\n";
        assert_eq!(modes(dshow), [(1920, 1080, 30.0), (640, 480, 30.0)]);
    }

    /// A camera size goes in as an input option, in front of the `-i` it is for; none without one.
    #[test]
    fn a_camera_size_is_asked_before_the_input() {
        let args = input(Some("Cam"), Some((1280, 720))).unwrap();
        let at = args.iter().position(|arg| arg == "-i").unwrap();
        assert_eq!(args[at - 2..at], ["-video_size", "1280x720"]);
        assert!(!input(Some("Cam"), None).unwrap().contains(&"-video_size".to_string()));
    }

    #[test]
    fn pam_frames_are_read_one_after_another() {
        let mut stream = Vec::new();
        for shade in [10u8, 20] {
            stream.extend_from_slice(b"P7\nWIDTH 2\nHEIGHT 1\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n");
            stream.extend_from_slice(&[shade; 8]);
        }
        let mut reader = BufReader::new(&stream[..]);
        assert_eq!(read_pam(&mut reader), Some(((2, 1), vec![10; 8])));
        assert_eq!(read_pam(&mut reader), Some(((2, 1), vec![20; 8])));
        assert_eq!(read_pam(&mut reader), None);
    }

    #[test]
    fn devices_are_found_in_both_logs() {
        let avfoundation = "[AVFoundation indev @ 0x1] AVFoundation video devices:\n\
            [AVFoundation indev @ 0x1] [0] FaceTime HD Camera\n\
            [AVFoundation indev @ 0x1] [1] Capture screen 0\n\
            [AVFoundation indev @ 0x1] AVFoundation audio devices:\n\
            [AVFoundation indev @ 0x1] [0] MacBook Pro Microphone\n";
        assert_eq!(devices(avfoundation), ["FaceTime HD Camera", "Capture screen 0"]);
        let dshow = "[dshow @ 0x1] \"Integrated Camera\" (video)\n\
            [dshow @ 0x1]   Alternative name \"@device_pnp_x\"\n\
            [dshow @ 0x1] \"Microphone (Realtek)\" (audio)\n\
            [in#0 @ 0x2] \"OBS Virtual Camera\" (none)\n\
            [in#0 @ 0x2] \"Cam Link 4K\" (audio, video)\n";
        assert_eq!(devices(dshow), ["Integrated Camera", "OBS Virtual Camera", "Cam Link 4K"]);
        let old = "[dshow @ 0x1] DirectShow video devices\n\
            [dshow @ 0x1]  \"USB Capture\"\n\
            [dshow @ 0x1]     Alternative name \"@device_x\"\n\
            [dshow @ 0x1] DirectShow audio devices\n\
            [dshow @ 0x1]  \"Line in\"\n";
        assert_eq!(devices(old), ["USB Capture"]);
    }
}
