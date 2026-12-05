//! The output windows, one per screen of the `Setup`, and the render thread
//! that drives the engine and maps the composition onto each of them.
//!
//! The window loop belongs to the caller (the `ui` binary runs one winit loop
//! for the control window and these): it calls `sync` whenever the loop turns
//! and passes these windows' events to `window_event`. Windows and surfaces
//! are made on the main thread (macOS requires it); drawing happens on a
//! separate thread so a slow UI frame never stalls it.
mod capture;
mod desk;
mod dmx;
mod gaps;
mod library;
mod light;
mod mapper;
mod overlay;
mod render;
mod rig;
mod send;
mod setup;
mod shape;
mod strip;
mod windows;

pub use capture::{Framing, Grab, SharedCapture, Turn, Wants};
pub use desk::{
    ALL_LIGHTS, Aim, Arrive, Between, Brought, Chase, ChaseColour, ChaseShape, Direction, Does, FOG_MAX_SECONDS, Hold, HoldAction,
    LightGroup, Look, MOST_BEATS, Move, MovePoint, MoveShape, Pad, PadOn, PadRow, PadsLive, Preset, PresetKind, Pressed, ROW, Reach,
    STEPS_A_BAR, SharedPadsLive, StartOn, Trial, WayRound, fresh_id, kind_group_name,
};
pub use dmx::{
    Cell, FLASH_SHARE, Flash, Frame, Held, LightPads, LightTest, LightsLive, SYNC_FLASH, Sampled, Sent, SharedHeld, SharedLights,
    SharedLightsLive, SharedSent, Sink, Stage, Values, cells, chase_level, last_stage, lights_closing, lights_dying, move_aims, movers,
    pad_layer, pad_scales, reached, sender_stopped, shape_offset, universes, way_round,
};
pub use gaps::Gaps;
pub use library::{from_ofl, library, pixel_bar};
pub use light::{Light, UNTOUCHED, fixture_lights, lights};
pub use mapper::Mapper;
pub use overlay::{Editing, LABELS, SharedEditing, label, outline, overlay};
pub use rig::{
    Bridge, Channel, Clash, Corner, Curve, Driver, Feature, FeatureDriver, Fixture, FixtureDef, GUESSED_SECONDS, Grid, LightKind,
    LightLine, MOST_OFFSET, Mode, OnClose, Protocol, RATES, Rig, STROBE_CAPS, Sample, Slot, Take, UNIVERSE, Universe,
};
pub use send::{FrameSink, Opener, SEND_KINDS, SendStatus, SendTo, open as open_sender};
pub use setup::{MASK_POINTS, Mask, Mesh, Scaling, Screen, Setup, SharedSetup, Slice, SliceSource};
pub use shape::{OUTLINE_POINTS, Shape, WarpPreset, add_point, remove_point, set_curved, smooth};

use engine::completion::Done;
use engine::{Clip, Engine, Patch, SharedShow, Show, Signals};
use render::*;
pub use render::{SLOW_FRAMES_FILE, STATUS_FILE};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use strip::Hover;
pub use strip::{StripAsk, StripButton};
use windows::*;
pub use windows::{DisplayPlace, Output, set_level_of};
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::monitor::MonitorHandle;
#[cfg(not(target_os = "macos"))]
use winit::window::Fullscreen;
use winit::window::{ResizeDirection, Window, WindowId, WindowLevel};

/// What the render thread draws for the UI and what the UI asks it to draw, under one lock that
/// either side holds only to copy in or out.
pub type Preview = Arc<Mutex<Previews>>;

/// The previews are textures on the one GPU device the engine and the control window share
/// (`Gpu`), which the UI draws as they are: no pixel crosses to the CPU. The render thread draws
/// into them and the UI samples them on the same queue, so the UI always sees a whole picture.
#[derive(Default)]
pub struct Previews {
    /// The program monitor (`engine::PREVIEW_SIZE`), once the UI has asked for it.
    pub program: Option<wgpu::Texture>,
    /// The one texture every picture is a cell of (`THUMBNAIL_SIZE` each): one texture for egui to
    /// draw from, and one pass to draw them all into.
    pub atlas: Option<wgpu::Texture>,
    /// The 3D tab's view (`Wanted::view`) at `VIEW_SIZE`, once drawn: it fills the middle of the
    /// tab, where a picture of the atlas was a blur (user, 2026-11-19).
    pub view: Option<wgpu::Texture>,
    /// The triangles the view's object drew (`engine::Engine::triangles`), for the 3D tab's strip.
    pub view_triangles: Option<u32>,
    /// Where each picture is in `atlas` (its corners as fractions of the texture: left, top, right,
    /// bottom), by key: a clip slot (layer, column), `PREVIEW_SLOT` or (`NODE_SLOT`, node id);
    /// each drawn at least once, for the `Wanted::epoch` it was drawn in.
    pub pictures: HashMap<(usize, usize), ([f32; 4], u64)>,
    /// New compositions each screen's window presented in the last second, by screen; for the
    /// status bar. A refresh that shows the last composition again (the show's fps below the
    /// display's) is not counted, so this is comparable with `Show::fps`.
    pub fps: Vec<f32>,
    /// Screens whose window was covered for the whole last second (presented nothing, `Occluded`):
    /// the output plays on, nobody sees it. By screen, like `fps`.
    pub hidden: Vec<bool>,
    /// Why each Send screen isn't sending (its kind can't be sent here, its sink failed), by
    /// screen; None for a screen that sends or is a window.
    pub send_problems: Vec<Option<String>>,
    /// Compositions the engine made in the last second, whatever the screens do; for the program
    /// monitor's heading.
    pub rendered: f32,
    /// GPU time the render thread measured in the last second; for the status bar.
    pub gpu: GpuTimes,
    /// What the control window showed in its last frame; set by the UI.
    pub wanted: Wanted,
    /// Clips of `Wanted::measure` the looks thread has measured, the newest last, at most `LOOKS_KEPT`.
    pub looks: Vec<(Clip, engine::Look)>,
    /// Which screens' windows draw in HDR (`Output::set_hdr` asked for it and the display can), by
    /// screen like `fps`.
    pub hdr: Vec<bool>,
    /// What is wrong with the GPU (`gpu_problems`): (text, whether it is an error), for the status bar.
    pub gpu_problems: Vec<(String, bool)>,
    /// The control window's frames while it shows the Program monitor, marked by the UI each frame
    /// (`Gaps::mark_control`) and taken once a second for `STATUS_FILE`.
    pub control: Gaps,
}

/// GPU milliseconds the render thread measured over the last second, from timestamp queries
/// (`Engine::time_passes`); all empty on a GPU that cannot time passes. The control window's own
/// drawing is not among them: eframe draws it, out of this crate's reach.
#[derive(Clone, Debug, Default)]
pub struct GpuTimes {
    /// The composition's passes of the newest frame read back, in order.
    pub passes: Vec<(String, f32)>,
    /// The layer each of `passes` drew for (None for the composition's own), in the same order (`Engine::pass_layers`).
    pub pass_layers: Vec<Option<usize>>,
    /// The composition and every screen's mapping, per output frame, averaged over the second.
    pub frame: Option<f32>,
    /// Each screen's mapping pass, by screen; 0 for a screen that is off.
    pub mapping: Vec<f32>,
    /// One preview batch (every thumbnail and node picture drawn at one preview tick) and the
    /// batches drawn in the second.
    pub thumbnails: Option<(f32, u32)>,
    /// Layers the output draws smaller than the show asks, to keep within the frame budget
    /// (`engine::Engine::lowered`), each with its scale. Empty while it draws the show as it is.
    pub lowered: Vec<(usize, f32)>,
}

/// The previews the control window is showing, so the render thread draws only those: nothing
/// for a workspace without monitors, a deck scrolled out of view, or a hidden window.
#[derive(Clone, Debug, Default)]
pub struct Wanted {
    /// The program monitor (in Perform, Patch and the Output canvas) is on screen.
    pub program: bool,
    /// Draw the program at `LARGE_PROGRAM`: the Output canvas stretches it over the whole
    /// workspace, where `engine::PREVIEW_SIZE` looked blocky (user, 2026-11-13).
    pub large: bool,
    /// Draw the program at `VIEW_SIZE`: the 3D tab's In composition fills its view column, where
    /// `LARGE_PROGRAM` was soft. Only while that view shows.
    pub view_program: bool,
    /// Clip slots whose thumbnails are on screen.
    pub slots: Vec<(usize, usize)>,
    /// Clip slots on screen whose thumbnails stand still (Settings › Thumbnails): drawn once, and
    /// again only when their clip changes, so a deck of them costs the GPU nothing.
    pub stills: Vec<(usize, usize)>,
    /// A patch for the editor's monitor to show alone ("This patch", a soloed node, an Agent
    /// proposal), drawn under `PREVIEW_SLOT`, never on the output.
    pub patch: Option<Patch>,
    /// The nodes the patch editor shows, each as the patch that draws it alone, drawn under
    /// (`NODE_SLOT`, node id).
    pub nodes: Vec<(u32, Patch)>,
    /// A generator (index in `engine::GENERATORS`) the Info View shows, drawn alone at its
    /// defaults under (`SOURCE_SLOT`, index).
    pub source: Option<usize>,
    /// Clips that are in no slot (Jam's tiles), each drawn alone under (`CLIP_SLOT`, its number).
    pub clips: Vec<(usize, Clip)>,
    /// The clock a video among `clips` plays by: the live clip's on Jam's layer, so its tiles show the
    /// file where the output is, all of one file from one decoder (`Engine::picture_clock`). None draws
    /// no video among them.
    pub video_clock: Option<engine::Clock>,
    /// Numbers of `clips` that stand still (Settings › Thumbnails): drawn once, and again only when
    /// their clip or its object changes, as `stills` are.
    pub still_clips: Vec<usize>,
    /// Numbers of `clips` that move but take turns (3D Jam's tiles): `TURNS_PER_PREVIEW` of them drawn
    /// a preview, and any whose clip or object changed at once, so they play at a share of the rate.
    pub turn_clips: Vec<usize>,
    /// 3D sources the pictures may play besides the show's: the 3D tab's view of the picked one, turned.
    pub objects: Vec<engine::Object>,
    /// The 3D tab's view: a clip drawn alone at `VIEW_SIZE` into `Previews::view`.
    pub view: Option<Clip>,
    /// The view's imported animation held at this point of its pass (the 3D tab's Pause): its
    /// object's Clip child is held for the view's engine alone (`Object::hold_clip`), never the
    /// output's or the show's.
    pub view_held: Option<f32>,
    /// With no view: the object (by id) among the pictures whose triangles go in
    /// `Previews::view_triangles` (3D Jam's middle tile, which shows the source in place of the view).
    pub triangles_of: Option<u32>,
    /// Raised by the UI when slots are renumbered (a deck switch, a layer moved): pictures drawn
    /// before belong to other clips, so the render thread drops them.
    pub epoch: u64,
    /// When the UI said this. eframe runs no frames while the window is minimised or covered, so
    /// an older request (`STALE`) asks for nothing.
    pub at: Option<Instant>,
    /// The control window does not have the focus: draw everything at `SLOW_RATE`. Each new
    /// picture redraws the whole window, which is most of the app's processor use while it shows.
    pub slow: bool,
    /// Clips to measure (`engine::Engine::measure`, into `Previews::looks`): Jam's tiles, for the
    /// taste profile. Measured one after the other on a thread of their own, about 0.1 s each.
    pub measure: Vec<Clip>,
    /// Draw the heavy generators and effects at full size too (Settings › Heavy looks; `Engine::heavy_at_half`).
    pub heavy_full: bool,
    /// Never draw layers smaller when the GPU is over the frame budget (Settings › Over budget; `Engine::budget_ms`).
    pub keep_size: bool,
    /// Pictures a second for the preview monitor and thumbnails (Settings › Preview rate); 0 = `PREVIEW_RATE`.
    pub preview_rate: f32,
    /// The first output window presents without waiting for its display (Settings › Sync to
    /// display Off): the least latency, and a line can tear on fast motion.
    pub unsynced: bool,
    /// Clip pictures to read back off the GPU for the phone companion (its live Jam tiles).
    pub read_back: Option<ReadBack>,
}

/// Which `CLIP_SLOT` pictures the pictures thread reads back, how often, and where they go: a
/// channel the thread `try_send`s to, so a busy receiver costs a dropped read, never a wait.
#[derive(Clone, Debug)]
pub struct ReadBack {
    pub numbers: Vec<usize>,
    pub every: Duration,
    pub to: std::sync::mpsc::SyncSender<Cells>,
}

/// Pictures read back: each one's number and its RGBA rows, `size` each, tightly packed.
#[derive(Debug)]
pub struct Cells {
    pub size: (u32, u32),
    pub pictures: Vec<(usize, Vec<u8>)>,
}

/// The program picture's size while `Wanted::large`: nine times the pixels of the monitor's, so
/// only asked for where it is shown big.
const LARGE_PROGRAM: (u32, u32) = (960, 540);

/// The 3D tab's view (`Wanted::view`): about the size it is shown at on a 2× display. A mesh is
/// antialiased by its own 4× MSAA, so it is drawn at this size, not twice it as thumbnails are.
pub const VIEW_SIZE: (u32, u32) = (1600, 900);

/// How long a `Wanted` holds without the UI saying it again.
const STALE: Duration = Duration::from_secs(1);

/// How often the render thread wakes the UI while its request is stale, so a window shown again
/// says what it wants even if nothing else wakes it.
const KNOCK: Duration = Duration::from_millis(500);

pub use engine::Gpu;

/// The app's GPU (`engine::Gpu::open`), with the error handler the shared device needs (`gpu_error`
/// says what it does with each error): a stray error mid-show is written down and the show plays
/// on, where wgpu's own handler would panic and black out every output or end the app.
pub fn open_gpu(prefer: Option<&str>) -> Gpu {
    let gpu = Gpu::open_preferring(prefer);
    let info = gpu.adapter.get_info();
    engine::trail::about(format!("GPU: {} ({:?}, driver {} {})", info.name, info.backend, info.driver, info.driver_info));
    // wgpu calls this on the thread whose call failed, which is what `configure_lost` relies on
    gpu.device.on_uncaptured_error(Arc::new(|error| match gpu_error(&error, CONFIGURE_LOST.get()) {
        GpuError::Race => {
            engine::trail::note("a surface configure lost its race with a submit");
            CONFIGURE_LOST.set(true)
        }
        GpuError::Aftermath => engine::trail::note(format!("a frame painted over a lost configure was dropped: {error}")),
        GpuError::Recoverable => {
            let caught = GPU_ERRORS_CAUGHT.fetch_add(1, Ordering::Relaxed) + 1;
            // an error repeated every frame would write crash.log every frame: the first few, then at 2^n
            if caught <= 5 || caught.is_power_of_two() {
                engine::trail::warn(format!("GPU error {caught} caught, the show plays on: {error}"))
            }
        }
        GpuError::Fatal => panic!("wgpu error: {error}"),
    }));
    gpu.device.set_device_lost_callback(|reason, message| {
        GPU_LOST.store(true, Ordering::Relaxed);
        engine::trail::warn(format!("the GPU device was lost ({reason:?}): {message}"))
    });
    gpu
}

/// Set once the GPU device is lost (`open_gpu`): nothing draws any more; the render loop says so
/// in `Previews::gpu_problems`. shortcut: no new device is opened, a restart is; rebuild the device if it happens at shows.
static GPU_LOST: AtomicBool = AtomicBool::new(false);
/// Recoverable GPU errors the handler caught (`GpuError::Recoverable`), on any thread.
static GPU_ERRORS_CAUGHT: AtomicU64 = AtomicU64::new(0);

/// What the device's error handler does with an error (`gpu_error`).
#[derive(Debug, PartialEq)]
enum GpuError {
    /// A surface configure lost its race with a submit (`surface_race`): noted, tried again.
    Race,
    /// A paint over a configure this thread lost (`lost_configure_aftermath`): noted, the frame dropped.
    Aftermath,
    /// Validation or out of memory: one call failed, the device lives. Warned, the show plays on.
    Recoverable,
    /// wgpu's own internal error: its state is unknown, so it panics as wgpu's handler does.
    Fatal,
}

/// The class of `error`, `lost_before` when this thread lost a configure (`CONFIGURE_LOST`).
fn gpu_error(error: &wgpu::Error, lost_before: bool) -> GpuError {
    if surface_race(error) {
        GpuError::Race
    } else if lost_configure_aftermath(error, lost_before) {
        GpuError::Aftermath
    } else if matches!(error, wgpu::Error::Validation { .. } | wgpu::Error::OutOfMemory { .. }) {
        GpuError::Recoverable
    } else {
        GpuError::Fatal
    }
}

/// What is wrong with the GPU for the status bar, as (text, whether it is an error): the device
/// lost, errors caught, and each screen whose window cannot be drawn to (`troubles`, by screen).
fn gpu_problems<'a>(lost: bool, caught: u64, troubles: impl Iterator<Item = Option<&'a str>>) -> Vec<(String, bool)> {
    let mut problems = Vec::new();
    if lost {
        problems.push(("The GPU was lost: the outputs show no new frames; save and restart (crash.log has the reason)".to_string(), true));
    }
    if caught > 0 {
        problems.push((format!("GPU errors caught: {caught}; the show plays on (crash.log has them)"), false));
    }
    for (index, trouble) in troubles.enumerate() {
        if let Some(trouble) = trouble {
            problems.push((format!("Screen {}: {trouble}", index + 1), true));
        }
    }
    problems
}

/// The render thread's start, for the times in the slow-frames log.
static RENDER_CLOCK: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);

/// The render and picture threads' names (`engine::worker`), by which the status bar tells them
/// among `worker::stopped`: a stopped render thread freezes the output, which is said as an error.
pub const RENDER: &str = "render";
pub const PICTURES: &str = "pictures";

/// A render thread that has begun no loop for this long is stuck: the watchdog writes it to the log
/// (`worker::stuck_after`; a frozen output otherwise leaves nothing behind). A loop waits at most
/// for vsync or the GPU, far below it.
const STUCK: Duration = Duration::from_secs(3);

thread_local! { static CONFIGURE_LOST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

/// Whether a surface configure on this thread lost the race (`surface_race`) since the last call.
/// The control window's surface is eframe's: a lost configure can leave it at its old size while
/// egui paints for the new one, which wgpu refuses (a scissor outside the target: a crash while
/// resizing the window, 2026-11-13), so the window loop asks and has eframe configure it again.
pub fn configure_lost() -> bool {
    CONFIGURE_LOST.replace(false)
}

/// Whether `error` follows from a configure this thread lost earlier in the same window event:
/// egui-wgpu configures the control window's surface again inside its paint (after a Suboptimal
/// frame, as during a window drag) and paints for the new size onto the old surface, which wgpu
/// refuses as a scissor outside the target. That frame is dropped, and the window loop configures
/// again after the event (`configure_lost`). 2026-11-22: a crash at a show while the control
/// window was dragged, after a second of lost configures; the retry after the event came too late.
fn lost_configure_aftermath(error: &wgpu::Error, lost_before: bool) -> bool {
    lost_before && matches!(error, wgpu::Error::Validation { .. })
}

/// Whether `error` is wgpu's report of a surface configured while another thread submitted.
/// wgpu-core 30 makes `Surface::configure` wait for the GPU to go idle and fails it when the
/// queue is not empty after the wait, which with one device for the control window and the render
/// thread happens now and then as a window opens or resizes (1 start in about 25 on the dev Mac).
/// The surface then stays as it was. Once configured before, its next frame reports
/// `CurrentSurfaceTexture::Validation` (with the second error here) and configures it again: the
/// render loop for the output windows, the UI's `on_surface_status` for the control window. Never
/// configured, its next frame panics inside wgpu, so a first configure must not lose the race:
/// see `Output::start` and `Target::configure`. The device's error handler lets these two pass
/// as notes (`gpu_error`).
pub fn surface_race(error: &wgpu::Error) -> bool {
    let wgpu::Error::Validation { description, .. } = error else { return false };
    description.contains("Failed to wait for GPU to come idle") || description.contains("Surface is not configured for presentation")
}

/// Clip thumbnails drawn per preview, taking turns over the clips on screen when there are more,
/// so a deck of up to this many visible clips has every thumbnail moving at the preview rate.
const THUMBNAILS_PER_PREVIEW: usize = 64;

/// Size of a clip thumbnail, RGBA; enough for a deck slot on a 2x display. Jam stretches it over a
/// tile about 280 wide, where 192 × 108 looked pixelated (user, 2026-11-15).
pub const THUMBNAIL_SIZE: (u32, u32) = (256, 144);

/// The key of the editor's preview (`Show::preview`) among the clip thumbnails.
pub const PREVIEW_SLOT: (usize, usize) = (usize::MAX, usize::MAX);

/// Cells a side the pictures' atlas can have: the smallest that holds them, 256 pictures at most.
const ATLAS_GRIDS: [u32; 3] = [4, 8, 16];

/// The first half of a node picture's key among the thumbnails; the second is the node's id.
pub const NODE_SLOT: usize = usize::MAX - 1;

/// The first half of a generator picture's key (`Wanted::source`); the second is its index.
pub const SOURCE_SLOT: usize = usize::MAX - 2;

/// The first half of the key of a clip that is in no slot (`Wanted::clips`); the second is its number.
pub const CLIP_SLOT: usize = usize::MAX - 3;

/// `Wanted::turn_clips` drawn per preview: eight tiles at the 30 a second preview rate move at
/// about 7 a second each, for a quarter of the GPU time (user, 2026-11-19).
const TURNS_PER_PREVIEW: usize = 2;

/// Node pictures drawn per preview, taking turns when the editor shows more nodes: they share the
/// thumbnail engine with the clips, so a big patch slows its own pictures, never the output.
const NODES_PER_PREVIEW: usize = 8;

/// Thumbnails are drawn at twice their size and scaled down: the linear filter then averages each
/// 2×2 block, so lines thinner than a thumbnail pixel (Grid, Rings) stop flickering as they move.
const THUMBNAIL_DRAWN: (u32, u32) = (THUMBNAIL_SIZE.0 * 2, THUMBNAIL_SIZE.1 * 2);

/// Called on the render thread after each new preview, so the UI can redraw
/// on previews instead of on every display refresh, and now and then while
/// the UI's request is stale (`KNOCK`).
pub type PreviewReady = Box<dyn Fn() + Send>;

/// What an output window currently does: the display it fills, whether it is hidden (its screen
/// is off), whether it stays above other windows, and whether it missed that display the last time
/// it was sent there (so `sync` notes a miss once, not at every retry).
type Shown = (Option<usize>, bool, bool, bool);

/// Clip and node thumbnails per second, at most. The output itself runs at the display's rate.
pub const PREVIEW_RATE: f32 = 30.0;
/// Program monitor frames per second, at most: fast motion (a tunnel) judders at 30.
const PROGRAM_RATE: f32 = 60.0;
/// Program monitor and thumbnails per second while the control window has no focus (`Wanted::slow`).
const SLOW_RATE: f32 = 10.0;

/// Asked once per frame, on the render thread, for the modulation signals.
/// The caller supplies it so this crate need not know tempo or audio.
pub type SignalSource = Box<dyn Fn() -> Signals + Send>;

#[cfg(test)]
mod tests {
    use super::*;

    /// A done report that never comes holds nothing back once a later submission reports done.
    #[test]
    fn a_lost_done_report_does_not_stick() {
        let flags: Vec<Arc<AtomicBool>> = (0..4).map(|_| Arc::new(AtomicBool::new(false))).collect();
        let mut in_flight: std::collections::VecDeque<_> = flags.iter().cloned().collect();
        let done = |flag: &mut Arc<AtomicBool>| flag.load(Ordering::Acquire);
        assert_eq!(still_in_flight(&mut in_flight, done), 4);
        // the first two never report; the third does
        flags[2].store(true, Ordering::Release);
        assert_eq!(still_in_flight(&mut in_flight, done), 1);
        flags[3].store(true, Ordering::Release);
        assert_eq!(still_in_flight(&mut in_flight, done), 0);
    }

    /// The 2026-11-22 crash's error passes only after a lost configure; out of the blue it still panics.
    #[test]
    fn a_paint_over_a_lost_configure_passes_only_then() {
        let scissor = wgpu::Error::Validation {
            source: "scissor".into(),
            description: "Scissor Rect { x: 0, y: 0, w: 2884, h: 80 } is not contained in the render target (2880, 1800, 1)".into(),
        };
        assert!(lost_configure_aftermath(&scissor, true));
        assert!(!lost_configure_aftermath(&scissor, false));
        assert!(!surface_race(&scissor));
    }

    /// The handler panics only on wgpu's internal errors: races and their aftermath are notes, any
    /// other validation error or an out-of-memory is caught and the show plays on.
    #[test]
    fn only_an_internal_gpu_error_is_fatal() {
        let validation = |description: &str| wgpu::Error::Validation { source: "test".into(), description: description.into() };
        let race = validation("Surface: Failed to wait for GPU to come idle");
        assert_eq!(gpu_error(&race, false), GpuError::Race);
        assert_eq!(gpu_error(&race, true), GpuError::Race);
        let scissor = validation("Scissor Rect is not contained in the render target");
        assert_eq!(gpu_error(&scissor, true), GpuError::Aftermath);
        assert_eq!(gpu_error(&scissor, false), GpuError::Recoverable);
        assert_eq!(gpu_error(&wgpu::Error::OutOfMemory { source: "test".into() }, false), GpuError::Recoverable);
        let internal = wgpu::Error::Internal { source: "test".into(), description: "broken".into() };
        assert_eq!(gpu_error(&internal, false), GpuError::Fatal);
        assert_eq!(gpu_error(&internal, true), GpuError::Fatal);
    }

    /// The status bar hears of a lost device and of caught errors, and names each screen that can't be drawn.
    #[test]
    fn gpu_problems_name_the_screen() {
        assert!(gpu_problems(false, 0, [None, None].into_iter()).is_empty());
        let problems = gpu_problems(true, 3, [None, Some("its window cannot be drawn to")].into_iter());
        assert_eq!(problems.len(), 3);
        assert!(problems[0].1 && problems[0].0.starts_with("The GPU was lost"));
        assert_eq!(problems[1], ("GPU errors caught: 3; the show plays on (crash.log has them)".to_string(), false));
        assert_eq!(problems[2], ("Screen 2: its window cannot be drawn to".to_string(), true));
    }

    /// The show night's desk: a 2× laptop 1728 points wide, a 1× projector right of it. The control
    /// window's middle on the laptop is not under the projector's output, and is under one on the laptop.
    #[test]
    fn a_display_holds_the_control_window_by_points_on_macos() {
        let laptop = (0.0, 0.0, 3456.0, 2234.0);
        let projector = (1728.0, 0.0, 1920.0, 1080.0);
        let middle = (1728.0, 1117.0); // pixels of the 2× control window, (864, 558) in points
        assert!(holds(laptop, 2.0, middle, 2.0, true));
        assert!(!holds(projector, 1.0, middle, 2.0, true));
        assert!(holds(projector, 1.0, (2000.0, 500.0), 1.0, false));
    }

    /// A frameless output window resizes from the band along its edges, corners first, and moves
    /// from anywhere inside it.
    #[test]
    fn a_plain_output_window_resizes_at_its_edges() {
        let size = (800.0, 450.0);
        assert!(matches!(edge((3.0, 2.0), size, 12.0), Some(ResizeDirection::NorthWest)));
        assert!(matches!(edge((795.0, 440.0), size, 12.0), Some(ResizeDirection::SouthEast)));
        assert!(matches!(edge((400.0, 445.0), size, 12.0), Some(ResizeDirection::South)));
        assert!(edge((400.0, 225.0), size, 12.0).is_none());
    }

    /// A surface draws in 16-bit float only for HDR on a display that shows extended linear sRGB;
    /// else in the first format that is not sRGB (the composition is display-ready already) and
    /// needs no device feature (Linux Vulkan lists Rgba16Unorm first, which crashed a new screen).
    #[test]
    fn a_surface_draws_hdr_only_where_shown_and_never_needs_a_feature() {
        use wgpu::{SurfaceColorSpace as Space, TextureFormat as F};
        let mac = [F::Bgra8UnormSrgb, F::Bgra8Unorm, F::Rgba16Float, F::Rgb10a2Unorm];
        assert_eq!(surface_format(&mac, true, true), (F::Rgba16Float, Space::ExtendedSrgbLinear));
        assert_eq!(surface_format(&mac, true, false), (F::Bgra8Unorm, Space::Auto), "HDR off");
        assert_eq!(surface_format(&mac, false, true), (F::Bgra8Unorm, Space::Auto), "a display without HDR");
        let linux = [F::Rgba16Unorm, F::Bgra8UnormSrgb, F::Bgra8Unorm];
        assert!(!F::Rgba16Unorm.required_features().is_empty(), "the reason it is passed over");
        assert_eq!(surface_format(&linux, false, false), (F::Bgra8Unorm, Space::Auto));
        assert_eq!(surface_format(&[F::Bgra8UnormSrgb], false, false).0, F::Bgra8UnormSrgb, "nothing plain: the first");
        assert_eq!(surface_format(&[], false, false), (F::Bgra8Unorm, Space::Auto), "a lost surface offers none: no panic");
    }

    /// A screen goes to the display it names unless it is off or that display is gone (then a plain
    /// window), and only a plain window stays on top.
    #[test]
    fn a_window_goes_to_its_display_unless_off_or_gone() {
        assert_eq!(placed(Some(1), 2, false, true), (Some(1), false), "filling, so not on top");
        assert_eq!(placed(Some(1), 2, true, true), (None, true), "off");
        assert_eq!(placed(Some(2), 2, false, false), (None, false), "the display unplugged");
        assert_eq!(placed(None, 2, false, true), (None, true));
    }

    /// The show night's ways of losing a display: a window is sent where its screen points, sent again
    /// once a second while it is not there (a blinking cable), and a missed one is warned about once
    /// and sent again until it lands, even once it seems there.
    #[test]
    fn a_window_that_strays_or_misses_is_sent_again_each_second_and_warned_once() {
        let mut shown: Shown = (None, false, false, false);
        assert_eq!(sending(&shown, Some(1), false, false), Some(false), "a new display, at once");
        assert!(landed(&mut shown, Some(1), false), "the first miss is warned");
        assert_eq!(sending(&shown, Some(1), false, false), None, "not again within the second");
        assert_eq!(sending(&shown, Some(1), true, true), Some(true), "a miss is sent again though it seems there");
        assert!(!landed(&mut shown, Some(1), false), "warned once a miss");
        assert!(!landed(&mut shown, Some(1), true));
        assert_eq!(shown, (Some(1), false, false, false));
        assert_eq!(sending(&shown, Some(1), true, true), None, "landed and still there");
        assert_eq!(sending(&shown, Some(1), true, false), Some(true), "moved off by a blinking display");
        assert_eq!(sending(&shown, Some(1), false, false), None, "only when the displays were listed again");
        assert_eq!(sending(&shown, None, true, false), Some(false), "back to a window");
        assert!(!landed(&mut shown, None, true));
        assert_eq!(sending(&shown, None, true, false), None, "a plain window never strays");
    }

    /// Over a minute of refreshes with a millisecond of jitter, the cap makes exactly its rate, each
    /// frame held for the whole refreshes just below or above period / refresh.
    #[test]
    fn the_frame_cap_keeps_its_rate() {
        for (fps, hz) in [(24.0, 60.0), (50.0, 60.0), (60.0, 144.0), (30.0, 60.0), (60.0, 60.0)] {
            let (start, period, refresh) = (Instant::now(), 1.0 / fps, 1.0 / hz);
            let mut next = start;
            let (mut made, mut since, mut holds) = (0, 0, Vec::new());
            for i in 0..(60.0 * hz) as u32 {
                let jitter = if i % 2 == 0 { 0.001 } else { -0.001 };
                let now = start + Duration::from_secs_f32((i as f32 * refresh + jitter).max(0.0));
                since += 1;
                if frame_due(now, &mut next, period, Some(refresh)) {
                    made += 1;
                    holds.push(since);
                    since = 0;
                }
            }
            assert!((made as f32 - 60.0 * fps).abs() <= 1.0, "{fps} on {hz} Hz made {made} in a minute");
            let (short, long) = ((hz / fps).floor() as u32, (hz / fps).ceil() as u32);
            assert!(holds[1..].iter().all(|held| *held == short || *held == long), "{fps} on {hz} Hz held {holds:?}");
        }
    }
}
