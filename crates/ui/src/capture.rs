//! The Capture workspace, after the Capture design canvas (2026-11-17): records the composition to
//! files. The frames on the left set the file's aspect; the canvas in the middle shows the whole
//! (turned) composition with the frame over it, dragged along its free side; the take bar under it
//! records by hand (up to an hour), for the next 30 or 60 seconds, or saves the last 30 or 60 from
//! the replay buffer; Still saves a PNG. The right column holds the file's settings, which are this
//! computer's (`files::Settings::capture`), not the show's.
//!
//! The frame is the largest of its aspect that fits the composition: it is never scaled or
//! squeezed, it only moves, and the file's resolution scales what it holds. Only the files see it:
//! the screens always show the whole composition. The grabbing is the render thread's
//! (`output::Wants`), the writing the recorder thread's (`record.rs`).
use crate::info::{Hint, Info};
use crate::style::*;
use crate::widgets::{Button, Value, picker, reachable, segmented, strip};
use crate::{App, Workspace};
use eframe::egui::{self, Align2, Color32, Key, Pos2, Rect, Role, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo};
use engine::Show;
use output::{Framing, Turn};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::Duration;
mod looping;
mod record;
mod workspace;
pub use looping::Looping;
pub use record::{Format, LONGEST, Recorder};

/// A frame the list offers: its name, what it is for, the file's size.
pub struct Preset {
    pub name: &'static str,
    pub about: &'static str,
    pub size: (u32, u32),
}

/// The frames; Custom takes the typed size, Composition the composition's shape. Appended after
/// Custom since `Prefs::frame` is saved by index; the list shows Composition first (`LIST_ORDER`).
pub const PRESETS: [Preset; 9] = [
    Preset { name: "Reel / Story", about: "Instagram Reels and Stories, TikTok, YouTube Shorts.", size: (1080, 1920) },
    Preset { name: "Post", about: "An Instagram feed post, the tallest the feed shows.", size: (1080, 1350) },
    Preset { name: "Square", about: "A square post.", size: (1080, 1080) },
    Preset { name: "Portrait", about: "An upright 3:4 picture, for upright screens and tablets.", size: (1080, 1440) },
    Preset { name: "YouTube", about: "The whole composition at 16:9, nothing cut off.", size: (1920, 1080) },
    Preset { name: "Landscape", about: "A 4:3 crop, for older projectors and screens.", size: (1440, 1080) },
    Preset { name: "Cinema", about: "Ultrawide 21:9, wider than the composition, so the frame moves up and down.", size: (2560, 1080) },
    Preset { name: "Custom", about: "Any width and height: type them under Video. The frame takes their aspect.", size: (1920, 960) },
    // its size is the composition's, set by `Prefs::follow_composition`
    Preset { name: "Composition", about: "The whole composition in its own shape, nothing cut off.", size: (1920, 1080) },
];

/// The index of Custom in `PRESETS`.
const CUSTOM: usize = 7;

/// The index of Composition in `PRESETS`.
const COMPOSITION: usize = 8;

/// The frames list's order of `PRESETS`.
const LIST_ORDER: [usize; 9] = [COMPOSITION, 0, 1, 2, 3, 4, 5, 6, CUSTOM];

/// The Resolution picker's sizes, by the file's shorter side.
const RESOLUTIONS: [(&str, u32); 4] = [("720p", 720), ("1080p", 1080), ("1440p", 1440), ("4K", 2160)];

/// The scales stills can be drawn at, with their labels.
pub const STILL_SCALES: [(f32, &str); 3] = [(1.0, "1×"), (1.5, "1.5×"), (2.0, "2×")];

/// The shorter side of a size.
fn short_side((width, height): (u32, u32)) -> u32 {
    width.min(height)
}

/// A size of `aspect`'s shape whose shorter side is `short`, both sides even.
fn sized(aspect: (u32, u32), short: u32) -> (u32, u32) {
    let (w, h) = (aspect.0.max(1) as f64, aspect.1.max(1) as f64);
    let even = |value: f64| ((value / 2.0).round() as u32 * 2).max(2);
    if w <= h { (even(short as f64), even(short as f64 * h / w)) } else { (even(short as f64 * w / h), even(short as f64)) }
}

/// Next's and Last's lengths, in seconds, with their buttons' labels.
const LENGTHS: [(u32, &str); 3] = [(15, "15 s"), (30, "30 s"), (60, "60 s")];

/// The longest Next or Last that gets a GIF: a minute of busy visuals is tens of MB, too big for
/// most chats (user, 2026-11-17).
const GIF_LONGEST: u32 = 30;

/// The GIF sizes offered: name, longest side in pixels, frames a second. Small is the size GIFs
/// had before there was a choice; on two real takes (2026-11-24) Medium came out about twice
/// Small's bytes and Large three times, and a busy 30 s at Small is already some 30 MB.
pub const GIF_SIZES: [(&str, u32, u32); 3] = [("Small", 480, 15), ("Medium", 640, 20), ("Large", 720, 25)];

/// A GIF size's pixels for a video of `size`, as ffmpeg's scale fits it in a square of `side`.
pub fn gif_pixels(size: (u32, u32), side: u32) -> (u32, u32) {
    let (w, h) = (size.0.max(1) as f64, size.1.max(1) as f64);
    let fit = side as f64 / w.max(h);
    ((w * fit).round() as u32, (h * fit).round() as u32)
}

/// What a GIF size reads in its picker: its pixels at this video size and its frame rate.
pub fn gif_label(size: (u32, u32), index: usize) -> String {
    let (_, side, fps) = GIF_SIZES[index];
    let (w, h) = gif_pixels(size, side);
    format!("{}, {fps} fps", crate::widgets::size_label(w, h))
}

/// Capture's settings, this computer's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// The frame picked in the list (`PRESETS`), and the file's size in pixels.
    pub frame: usize,
    pub size: (u32, u32),
    pub turn: Turn,
    /// Where the frame sits along its free side, 0..1.
    pub pan: f32,
    pub format: Format,
    /// An index of `Format::qualities`.
    pub quality: usize,
    pub fps: u32,
    /// The audio input's sound goes into takes.
    pub sound: bool,
    /// The replay buffer runs, so Last 15 s / 30 s / 60 s can save what already played.
    pub buffer: bool,
    /// Stills take the whole composition instead of the frame.
    pub stills_whole: bool,
    /// Stills are drawn this many times the composition's size, one of `STILL_SCALES`: generators
    /// and effects rendered at that size, so the still is sharper, not only bigger (`output::Sharp`).
    pub still_scale: f32,
    /// Next and Last 15 s / 30 s also make a small GIF to share (`GIF_LONGEST`).
    pub gif: bool,
    /// The GIF replaces the video instead of going beside it; takes too long for a GIF keep theirs.
    pub gif_only: bool,
    /// An index of `GIF_SIZES`.
    pub gif_size: usize,
    /// Next and Last also make a loop of what they saved (`looping.rs`).
    pub looped: bool,
    /// The loop replaces the video instead of going beside it.
    pub loop_only: bool,
    /// A loop whose seam is not clean has its last frames blended into those before its start.
    pub loop_smooth: bool,
    /// Where files go; None = `default_folder`.
    pub folder: Option<PathBuf>,
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs {
            // the composition as it is until a social frame is picked (user, 2026-12-03)
            frame: COMPOSITION,
            size: PRESETS[COMPOSITION].size,
            turn: Turn::None,
            pan: 0.5,
            format: Format::H264,
            quality: 1,
            fps: 60,
            sound: true,
            buffer: false,
            stills_whole: false,
            still_scale: 1.0,
            gif: false,
            gif_only: false,
            gif_size: 0,
            looped: false,
            loop_only: false,
            loop_smooth: true,
            folder: None,
        }
    }
}

impl Prefs {
    /// Kept to sizes every format can write (even sides, H.264's 4:2:0), within what a GPU draws.
    pub fn mend(&mut self) {
        let side = |value: u32| (value.clamp(16, 8192) / 2) * 2;
        self.size = (side(self.size.0), side(self.size.1));
        if self.frame >= PRESETS.len() {
            self.frame = CUSTOM;
        }
        self.quality = self.quality.min(self.format.qualities().len() - 1);
        self.gif_size = self.gif_size.min(GIF_SIZES.len() - 1);
        self.fps = if self.fps <= 30 { 30 } else { 60 };
        if !self.pan.is_finite() {
            self.pan = 0.5;
        }
        self.pan = self.pan.clamp(0.0, 1.0);
        // the nearest offered; NaN is as far from each, so it takes the first, 1×
        let scale = self.still_scale;
        self.still_scale = (STILL_SCALES.iter().map(|(offered, _)| *offered))
            .min_by(|a, b| (a - scale).abs().total_cmp(&(b - scale).abs()))
            .unwrap_or(1.0);
    }

    /// The GIF a timed take makes; None with GIFs off.
    pub fn gif_made(&self) -> Option<record::Gif> {
        let (_, side, fps) = GIF_SIZES[self.gif_size.min(GIF_SIZES.len() - 1)];
        self.gif.then_some(record::Gif { side, fps, only: self.gif_only })
    }

    /// The GIF picker's choice: 0 Off, 1 Also as GIF, 2 GIF only.
    pub fn gif_choice(&self) -> usize {
        if !self.gif {
            0
        } else if self.gif_only {
            2
        } else {
            1
        }
    }

    pub fn set_gif_choice(&mut self, choice: usize) {
        (self.gif, self.gif_only) = (choice > 0, choice == 2);
    }

    /// The loop picker's choice: 0 Off, 1 Also as loop, 2 Loop only.
    pub fn loop_choice(&self) -> usize {
        match (self.looped, self.loop_only) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) => 2,
        }
    }

    pub fn set_loop_choice(&mut self, choice: usize) {
        (self.looped, self.loop_only) = (choice > 0, choice == 2);
    }

    /// A loop as Capture writes one, in `format`: at this quality when it is the format picked, else
    /// its second best (Last always saves H.264, whatever Format says).
    fn looping_in(&self, format: Format) -> Looping {
        let quality = if format == self.format { self.quality } else { 1 };
        Looping { format, quality, smooth: self.loop_smooth, only: self.loop_only }
    }

    /// The loop a timed take or Last makes, in `format`; None with loops off.
    pub fn loop_made(&self, format: Format) -> Option<Looping> {
        self.looped.then(|| self.looping_in(format))
    }

    /// With the Composition frame, the file takes the (turned) composition's shape at the
    /// resolution picked, so a resized composition or a turn still records it whole. Any frame's
    /// file is kept within the frame's own pixels: a bigger one was only scaled up, softer and
    /// bigger, never sharper (user, 2026-12-05); sharp stills are `still_scale`'s.
    pub fn follow_composition(&mut self, composition: (u32, u32)) {
        if self.frame == COMPOSITION {
            self.size = sized(self.turn.turned(composition), short_side(self.size));
        }
        let own = self.frame_size(composition);
        if self.size.0 > own.0 || self.size.1 > own.1 {
            self.size = own;
        }
    }

    /// The frame's own pixels in the composition, as a file can be written (even, at least 16).
    pub fn frame_size(&self, composition: (u32, u32)) -> (u32, u32) {
        let [_, _, w, h] = self.framing(false).frame(composition);
        ((w as u32 / 2 * 2).max(16), (h as u32 / 2 * 2).max(16))
    }

    /// A still's framing: at `still_scale`, the file that many times the frame's pixels. Its
    /// `size` is the still's file, whole or through the frame.
    pub fn still_framing(&self, composition: (u32, u32)) -> Framing {
        let framing = self.framing(self.stills_whole);
        let scaled = framing.file_size(composition);
        let side = |value: u32| ((value as f32 * self.still_scale).round() as u32).clamp(2, 8192);
        Framing { size: (side(scaled.0), side(scaled.1)), ..framing }
    }

    pub fn framing(&self, whole: bool) -> Framing {
        Framing { size: self.size, turn: self.turn, pan: self.pan, whole }
    }

    pub fn folder(&self) -> PathBuf {
        self.folder.clone().unwrap_or_else(default_folder)
    }
}

/// Fraktvlizer in the user's Videos folder (Movies on macOS). On Windows that is the Videos
/// known folder, wherever the user moved it (another drive, OneDrive), not the profile's own; on
/// Linux and the BSDs the XDG Videos folder (`xdg_videos`), which is named in the user's language.
pub fn default_folder() -> PathBuf {
    #[cfg(windows)]
    if let Some(videos) = windows_videos() {
        return videos.join("Fraktvlizer");
    }
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map_or_else(std::env::temp_dir, PathBuf::from);
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(videos) = xdg_videos(&home) {
        return videos.join("Fraktvlizer");
    }
    home.join(if cfg!(target_os = "macos") { "Movies" } else { "Videos" }).join("Fraktvlizer")
}

/// The XDG Videos folder: `XDG_VIDEOS_DIR` when set, else its line in `user-dirs.dirs` in the
/// config folder (`XDG_CONFIG_HOME`, else ~/.config), which xdg-user-dirs writes at login.
#[cfg(all(unix, not(target_os = "macos")))]
fn xdg_videos(home: &std::path::Path) -> Option<PathBuf> {
    let set = std::env::var("XDG_VIDEOS_DIR").ok().filter(|dir| !dir.is_empty());
    let config = std::env::var_os("XDG_CONFIG_HOME").filter(|dir| !dir.is_empty()).map_or_else(|| home.join(".config"), PathBuf::from);
    let written = || std::fs::read_to_string(config.join("user-dirs.dirs")).ok();
    let line = match set {
        Some(dir) => format!("XDG_VIDEOS_DIR=\"{dir}\""),
        None => written()?,
    };
    videos_in_user_dirs(&line, home)
}

/// `XDG_VIDEOS_DIR` read from a `user-dirs.dirs` text: a quoted path, absolute or starting
/// `$HOME/`. None when it is missing, relative, or the home folder itself (the spec's "no
/// such folder").
#[cfg(any(test, all(unix, not(target_os = "macos"))))]
fn videos_in_user_dirs(text: &str, home: &std::path::Path) -> Option<PathBuf> {
    let value = text.lines().map(str::trim).find_map(|line| line.strip_prefix("XDG_VIDEOS_DIR="))?;
    let value = value.trim().trim_matches('"');
    let path = match value.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None if value.starts_with('/') => PathBuf::from(value),
        None => return None,
    };
    let home_itself = path.components().eq(home.components());
    (!home_itself).then_some(path)
}

/// The Videos known folder's path, None if Windows has none to give.
#[cfg(windows)]
fn windows_videos() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Videos, SHGetKnownFolderPath};
    let mut path: *mut u16 = std::ptr::null_mut();
    // SAFETY: the call writes a string Windows allocated into `path` (also on failure, maybe
    // null), which is read up to its nul and then freed with CoTaskMemFree, as its docs ask.
    unsafe {
        let result = SHGetKnownFolderPath(&FOLDERID_Videos, 0, std::ptr::null_mut(), &mut path);
        let found = (result >= 0 && !path.is_null()).then(|| {
            let length = (0..).take_while(|&i| *path.add(i) != 0).count();
            PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(path, length)))
        });
        CoTaskMemFree(path.cast());
        found.filter(|videos| !videos.as_os_str().is_empty())
    }
}

/// A ratio in its smallest numbers: "9:16".
pub fn ratio((width, height): (u32, u32)) -> String {
    let gcd = |mut a: u32, mut b: u32| {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a.max(1)
    };
    let d = gcd(width, height);
    let (w, h) = (width / d, height / d);
    let aspect = width as f32 / height.max(1) as f32;
    // 2560 × 1080 is 64:27, which everyone calls 21:9
    if (aspect - 21.0 / 9.0).abs() < 0.05 {
        "21:9".into()
    } else if w > 50 || h > 50 {
        format!("{aspect:.2}:1")
    } else {
        format!("{w}:{h}")
    }
}

/// The frame's name as the list and the strip show it.
fn frame_name(prefs: &Prefs) -> &'static str {
    PRESETS[prefs.frame.min(PRESETS.len() - 1)].name
}

/// A capture control an input can drive (`controls::Target::Capture`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum CaptureControl {
    /// Start a take, or stop the one running.
    Record,
    Still,
    /// Record the next this many seconds.
    Next(u32),
    /// Save the last this many seconds from the replay buffer.
    Last(u32),
    /// Copy the frame to the clipboard, as Copy does.
    Copy,
}

/// How long a take of the control window runs (user, 2026-12-02: 15 s clips of Jam for the website).
pub const WINDOW_TAKE: Duration = Duration::from_secs(15);

impl CaptureControl {
    pub const ALL: [CaptureControl; 9] = [
        CaptureControl::Record,
        CaptureControl::Still,
        CaptureControl::Next(15),
        CaptureControl::Next(30),
        CaptureControl::Next(60),
        CaptureControl::Last(15),
        CaptureControl::Last(30),
        CaptureControl::Last(60),
        CaptureControl::Copy,
    ];

    pub fn name(self) -> String {
        match self {
            CaptureControl::Record => "record / stop".into(),
            CaptureControl::Still => "still".into(),
            CaptureControl::Copy => "copy the frame".into(),
            CaptureControl::Next(seconds) => format!("next {seconds} s"),
            CaptureControl::Last(seconds) => format!("last {seconds} s"),
        }
    }
}

/// Capture's state apart from its settings: the recorder, what the render thread is asked, stills
/// on their way, a drag of the frame.
#[derive(Default)]
pub struct Capture {
    pub recorder: Recorder,
    /// What the render thread grabs (`output::Output::capture`); None in tests.
    pub wants: Option<output::SharedCapture>,
    /// Stills asked for, waiting for their pixels, with the file each goes to (None: the clipboard).
    stills: Vec<(Receiver<output::Grab>, Option<PathBuf>)>,
    /// What the replay buffer was last told: its frame rate, or off.
    buffer_told: Option<Option<u32>>,
    /// The canvas shows only what goes into the file.
    file_only: bool,
    /// The pan when a drag of the frame began.
    dragging: Option<f32>,
    /// Every file name handed out this run: a save still on its thread has no file yet, so two
    /// in one second (Last pressed twice, Stop then Record) were given the same name.
    handed: Vec<PathBuf>,
    /// Quitting waits for the recorder and has said so.
    quit_said: bool,
    /// `--dev`: ⇧F10 and ⇧F9 capture the control window. A maintainer's tool for pictures of the app
    /// (user, 2026-12-03), so it stays out of the mappings, the Control list and the Agent's schema.
    dev: bool,
    /// A still of the control window asked for, taken in the next frame, and its file.
    window_still: Option<PathBuf>,
    /// The control window's take, fed a screenshot of every frame while it runs.
    window_take: Option<record::WindowTake>,
}

impl Capture {
    /// One that asks the render thread through `wants`; `dev` as `--dev` says.
    pub fn new(wants: output::SharedCapture, dev: bool) -> Capture {
        Capture { wants: Some(wants), dev, ..Default::default() }
    }
}

impl App {
    /// Once a frame, in every workspace: tell the render thread what to grab, keep the replay buffer
    /// as the settings say, save stills that came in, and pass on what the recorder said.
    pub fn capture_frame(&mut self, ctx: &egui::Context, show: &Show) {
        self.prefs.capture.mend();
        let buffer = self.prefs.capture.buffer.then_some(self.prefs.capture.fps);
        if self.capture.buffer_told != Some(buffer) {
            self.capture.recorder.buffer(buffer);
            self.capture.buffer_told = Some(buffer);
        }
        let recording = self.capture.recorder.recording();
        if !recording {
            self.prefs.capture.follow_composition((show.width, show.height));
        }
        if let Some(wants) = &self.capture.wants {
            let mut wants = engine::lock(wants);
            wants.frames = (recording || buffer.is_some()).then(|| (self.prefs.capture.framing(false), self.capture.recorder.frames()));
        }
        let mut arrived = Vec::new();
        self.capture.stills.retain(|(grab, path)| match grab.try_recv() {
            Ok(grab) => {
                arrived.push((grab, path.clone()));
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => false,
        });
        for (grab, path) in arrived {
            let Some(path) = path else {
                let size = [grab.size.0 as usize, grab.size.1 as usize];
                ctx.copy_image(egui::ColorImage::from_rgba_unmultiplied(size, &grab.rgba));
                self.say(Ok(format!("Copied the frame, {} × {}", grab.size.0, grab.size.1)));
                continue;
            };
            let state = self.capture.recorder.state.clone();
            // a PNG of a 4K picture takes a moment to compress: never in the frame
            let _ = std::thread::Builder::new().name("still".into()).spawn(move || {
                let saved = record::make_folder(&path).and_then(|()| engine::save_picture(&path, grab.size, &grab.rgba));
                let name = path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
                engine::lock(&state).said.push(saved.map(|()| format!("Saved {name}, {} × {}", grab.size.0, grab.size.1)));
            });
        }
        self.capture_window(ctx);
        let (said, looped) = {
            let mut state = engine::lock(&self.capture.recorder.state);
            (std::mem::take(&mut state.said), std::mem::take(&mut state.looped))
        };
        // a saved take or still leads to the folder it is in, a loop of any file to that file's
        let folder = self.prefs.capture.folder();
        for (message, folder) in said.into_iter().map(|said| (said, folder.clone())).chain(looped) {
            match message {
                Ok(said) => self.say_opening(Ok(said), crate::messages::Open::Folder(folder)),
                failed => self.say(failed),
            }
        }
        // the take's clock and the status bar's REC move each second; finishing files report back
        let busy = {
            let state = engine::lock(&self.capture.recorder.state);
            state.take.is_some() || state.finishing > 0 || !self.capture.stills.is_empty()
        };
        if busy {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        let _ = show;
    }

    /// With `--dev`, ⇧F10 and ⇧F9 (read here, not through the mappings), then ask egui for this frame's
    /// picture of the control window: once for a still, every frame of a window take (redrawing on,
    /// since the window otherwise draws only on input and new previews).
    fn capture_window(&mut self, ctx: &egui::Context) {
        if !self.capture.dev {
            return;
        }
        let (still, take) =
            ctx.input(|i| (i.modifiers.shift && i.key_pressed(egui::Key::F10), i.modifiers.shift && i.key_pressed(egui::Key::F9)));
        if still {
            self.capture.window_still = Some(self.capture_path("png", "_window"));
        }
        if take && !self.capture.window_take.as_ref().is_some_and(record::WindowTake::running) {
            let path = self.capture_path("mp4", "_window");
            self.capture.window_take = Some(record::WindowTake::start(path, WINDOW_TAKE, self.capture.recorder.state.clone()));
            self.say(Ok(format!("Recording the window for {} s.", WINDOW_TAKE.as_secs())));
        }
        if let Some(path) = self.capture.window_still.take() {
            let state = self.capture.recorder.state.clone();
            ctx.request_screenshot(move |image| {
                // a PNG of a Retina window takes a moment to compress: never in the frame
                let _ = std::thread::Builder::new().name("still".into()).spawn(move || {
                    let size = (image.size[0] as u32, image.size[1] as u32);
                    let saved = record::make_folder(&path).and_then(|()| engine::save_picture(&path, size, image.as_raw()));
                    let name = path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
                    engine::lock(&state).said.push(saved.map(|()| format!("Saved {name}, {} × {}", size.0, size.1)));
                });
            });
        }
        let Some(take) = &self.capture.window_take else { return };
        if !take.running() {
            self.capture.window_take = None;
            return;
        }
        let frames = take.frames();
        ctx.request_screenshot(move |image| {
            // a full channel drops this frame; the writer repeats the one before to keep time
            let _ = frames.try_send((std::time::Instant::now(), image));
        });
        ctx.request_repaint();
    }

    /// A file name in the capture folder: the show's name, the date and time, `extension`.
    fn capture_path(&mut self, extension: &str, what: &str) -> PathBuf {
        let show = self.path.file_stem().map_or_else(|| "Untitled".into(), |stem| stem.to_string_lossy().into_owned());
        let folder = self.prefs.capture.folder();
        let base = format!("{show}_{}{what}", crate::local_stamp());
        let mut path = folder.join(format!("{base}.{extension}"));
        // two in one second (a still and a take) get a number
        let mut number = 2;
        while path.exists() || self.capture.handed.contains(&path) {
            path = folder.join(format!("{base}-{number}.{extension}"));
            number += 1;
        }
        self.capture.handed.push(path.clone());
        path
    }

    /// Start a take (None: until stopped, else that many seconds), or stop the one running.
    pub fn record(&mut self, seconds: Option<u32>) {
        if self.capture.recorder.recording() {
            if seconds.is_none() {
                self.capture.recorder.stop();
            }
            return;
        }
        let prefs = self.prefs.capture.clone();
        // refused before it starts: ffmpeg would quit at once and the take be lost, said only at its end
        if !prefs.format.writable() {
            return self.say(Err(prefs.format.cannot_write()));
        }
        let sound = if prefs.sound { self.levels.tap() } else { None };
        if prefs.sound && sound.is_none() {
            self.say(Err("No audio input is running: this take has no sound".into()));
        }
        let path = self.capture_path(prefs.format.extension(), "");
        let limit = seconds.map_or(LONGEST, |seconds| Duration::from_secs(seconds as u64));
        self.capture.recorder.start(record::Take {
            path,
            fps: prefs.fps,
            format: prefs.format,
            quality: prefs.quality,
            sound,
            limit,
            timed: seconds.is_some(),
            gif: prefs.gif_made().filter(|_| seconds.is_some_and(|seconds| seconds <= GIF_LONGEST)),
            looping: prefs.loop_made(prefs.format).filter(|_| seconds.is_some()),
        });
    }

    /// Make a loop of any video file, beside it, in Capture's format (Make a loop), on a thread of
    /// its own. The file itself is never replaced, whatever Loop only says.
    pub fn make_loop(&mut self, video: PathBuf) {
        let prefs = &self.prefs.capture;
        let looping = Looping { only: false, ..prefs.looping_in(prefs.format) };
        if !looping.format.writable() {
            return self.say(Err(looping.format.cannot_write()));
        }
        let name = video.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        let state = self.capture.recorder.state.clone();
        // counted as finishing: quitting waits for it, and the frame redraws to hear its end
        engine::lock(&state).finishing += 1;
        let spawned = std::thread::Builder::new().name("loop".into()).spawn(move || {
            let said = looping::of_file(&video, looping);
            let folder = video.parent().map(PathBuf::from).unwrap_or_default();
            let mut state = engine::lock(&state);
            state.finishing -= 1;
            state.looped.push((said, folder));
        });
        match spawned {
            Ok(_) => self.say(Ok(format!("Looking for a loop in {name}. It takes a few seconds."))),
            Err(e) => {
                engine::lock(&self.capture.recorder.state).finishing -= 1;
                self.say(Err(format!("No loop of {name}: {e}")));
            }
        }
    }

    /// Asked to quit while the recorder is busy: end the take, and keep saying why the app is
    /// still open until its files are written (the main frame then closes).
    pub fn finish_captures_to_quit(&mut self) {
        if !self.capture.quit_said {
            self.capture.quit_said = true;
            if self.capture.recorder.recording() {
                self.capture.recorder.stop();
            }
            self.say(Ok("Finishing the recording, then quitting…".into()));
        }
        // kept up past the status bar's usual few seconds while it waits
        self.messages.keep_up("Finishing the recording", self.start.elapsed().as_secs_f64());
    }

    /// Save the last `seconds` from the replay buffer.
    pub fn save_last(&mut self, seconds: u32) {
        if !self.prefs.capture.buffer {
            return self.refuse("Last needs the replay buffer: turn it on under Capture › Replay buffer");
        }
        let sound = if self.prefs.capture.sound { self.levels.tap() } else { None };
        let path = self.capture_path("mp4", &format!("_last{seconds}s"));
        let gif = self.prefs.capture.gif_made().filter(|_| seconds <= GIF_LONGEST);
        self.capture.recorder.save_last(seconds, path, sound, gif, self.prefs.capture.loop_made(Format::H264));
    }

    /// Ask the render thread for a still of the next composition.
    pub fn take_still(&mut self) {
        let path = self.capture_path("png", "");
        self.grab_still(Some(path));
    }

    /// Ask the render thread for a still of the next composition, for the clipboard.
    pub fn copy_still(&mut self) {
        self.grab_still(None);
    }

    fn grab_still(&mut self, path: Option<PathBuf>) {
        let Some(wants) = &self.capture.wants else { return };
        let (send, receive) = std::sync::mpsc::channel();
        let prefs = &self.prefs.capture;
        if prefs.still_scale > 1.0 {
            let composition = {
                let show = engine::lock(&self.show);
                (show.width, show.height)
            };
            engine::lock(wants).sharp.push((prefs.still_scale, prefs.still_framing(composition), send));
        } else {
            engine::lock(wants).stills.push((prefs.framing(prefs.stills_whole), send));
        }
        self.capture.stills.push((receive, path));
    }

    /// A capture control from a key or controller.
    pub fn capture_control(&mut self, control: CaptureControl, value: f32) {
        if value <= 0.5 {
            return;
        }
        match control {
            CaptureControl::Record => self.record(None),
            CaptureControl::Still => self.take_still(),
            CaptureControl::Copy => self.copy_still(),
            CaptureControl::Next(seconds) => self.record(Some(seconds)),
            CaptureControl::Last(seconds) => self.save_last(seconds),
        }
    }

    /// The take running, for the top and status bars: its time so far and its frame's ratio.
    pub fn recording_now(&self) -> Option<(String, String)> {
        let state = engine::lock(&self.capture.recorder.state);
        let (started, ..) = state.take.as_ref()?;
        Some((record::clock(started.elapsed().as_secs_f64()), ratio(self.prefs.capture.size)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratios_read_as_people_say_them() {
        assert_eq!(ratio((1080, 1920)), "9:16");
        assert_eq!(ratio((1080, 1350)), "4:5");
        assert_eq!(ratio((2560, 1080)), "21:9");
        assert_eq!(ratio((2000, 1001)), "2.00:1");
        assert_eq!(ratio((1920, 1080)), "16:9");
    }

    /// Windows gives the Videos folder where the user put it: a whole path, wherever it lies.
    #[cfg(windows)]
    #[test]
    fn the_default_folder_is_in_windows_own_videos_folder() {
        let videos = windows_videos().expect("Windows names a Videos folder");
        assert!(videos.is_absolute(), "{videos:?}");
        assert_eq!(default_folder(), videos.join("Fraktvlizer"));
    }

    #[test]
    fn the_xdg_videos_folder_is_read_as_xdg_user_dirs_writes_it() {
        let home = std::path::Path::new("/home/someone");
        let file = "# written by xdg-user-dirs-update\nXDG_DESKTOP_DIR=\"$HOME/Desktop\"\nXDG_VIDEOS_DIR=\"$HOME/Videos\"\n";
        assert_eq!(videos_in_user_dirs(file, home), Some(home.join("Videos")));
        // In the user's language, and moved to another disk.
        assert_eq!(videos_in_user_dirs("XDG_VIDEOS_DIR=\"$HOME/Vidéos\"", home), Some(home.join("Vidéos")));
        assert_eq!(videos_in_user_dirs("XDG_VIDEOS_DIR=\"/mnt/media/Videos\"", home), Some(PathBuf::from("/mnt/media/Videos")));
        // The home folder itself means there is none; relative paths are refused.
        assert_eq!(videos_in_user_dirs("XDG_VIDEOS_DIR=\"$HOME/\"", home), None);
        assert_eq!(videos_in_user_dirs("XDG_VIDEOS_DIR=\"$HOME\"", home), None);
        assert_eq!(videos_in_user_dirs("XDG_VIDEOS_DIR=\"Videos\"", home), None);
        assert_eq!(videos_in_user_dirs("XDG_MUSIC_DIR=\"$HOME/Music\"", home), None);
    }

    #[test]
    fn a_resolution_keeps_the_frame_s_aspect() {
        assert_eq!(sized((1080, 1920), 720), (720, 1280));
        assert_eq!(sized((1080, 1920), 2160), (2160, 3840));
        assert_eq!(sized((1080, 1350), 1440), (1440, 1800));
        assert_eq!(sized((2560, 1080), 1080), (2560, 1080));
        assert_eq!(sized((1920, 1080), 720), (1280, 720));
    }

    #[test]
    fn a_gif_fits_its_longest_side_to_the_size_picked() {
        assert_eq!(gif_label((1920, 1080), 0), "480 × 270, 15 fps");
        assert_eq!(gif_label((1080, 1920), 2), "405 × 720, 25 fps");
        let mut prefs = Prefs { gif: true, gif_size: 9, ..Prefs::default() };
        assert_eq!(prefs.gif_made(), Some(record::Gif { side: 720, fps: 25, only: false }));
        assert_eq!(Prefs::default().gif_made(), None);
        prefs.set_gif_choice(2);
        assert_eq!((prefs.gif_choice(), prefs.gif_made().map(|gif| gif.only)), (2, Some(true)));
        prefs.set_gif_choice(0);
        assert_eq!((prefs.gif, prefs.gif_only), (false, false));
    }

    #[test]
    fn settings_are_mended_to_sizes_every_format_writes() {
        let mut prefs = Prefs { size: (1081, 3), quality: 9, fps: 50, pan: f32::NAN, frame: 99, ..Prefs::default() };
        prefs.mend();
        assert_eq!((prefs.size, prefs.quality, prefs.fps, prefs.pan, prefs.frame), ((1080, 16), 2, 60, 0.5, CUSTOM));
    }

    #[test]
    fn the_composition_frame_follows_the_composition_s_shape() {
        let mut prefs = Prefs { frame: COMPOSITION, size: (1080, 1350), ..Prefs::default() };
        prefs.follow_composition((1080, 1350));
        assert_eq!(prefs.size, (1080, 1350));
        prefs.follow_composition((1920, 1080));
        assert_eq!(prefs.size, (1920, 1080), "a resized composition keeps the resolution picked");
        prefs.turn = Turn::Left;
        prefs.follow_composition((1920, 1080));
        assert_eq!(prefs.size, (1080, 1920));
        assert_eq!(prefs.framing(false).frame((1920, 1080)), [0.0, 0.0, 1080.0, 1920.0], "nothing cut off");
        let mut other = Prefs { frame: 0, size: PRESETS[0].size, ..Prefs::default() };
        other.follow_composition((3840, 2160));
        assert_eq!(other.size, PRESETS[0].size, "other frames keep their own shape");
        other.follow_composition((1920, 1080));
        assert_eq!(other.size, (606, 1080), "a file is never bigger than its frame's own pixels");
    }

    #[test]
    fn a_sharp_still_is_its_scale_times_the_frame() {
        let mut prefs = Prefs { frame: 0, size: (606, 1080), still_scale: 1.7, ..Prefs::default() };
        prefs.mend();
        assert_eq!(prefs.still_scale, 1.5);
        assert_eq!(prefs.still_framing((1920, 1080)).size, (909, 1620));
        prefs.stills_whole = true;
        prefs.still_scale = f32::NAN;
        prefs.mend();
        assert_eq!(prefs.still_scale, 1.0);
    }
}
