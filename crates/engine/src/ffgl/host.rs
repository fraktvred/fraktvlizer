//! The helper's side: one plugin, an OpenGL context and the shared surfaces, answering the app's
//! lines on stdin (`ToHost`) on stdout (`FromHost`). Anything that goes wrong is said as `Failed`
//! and ends the helper; the app then stops the plugin (`helper.rs`).
use super::abi::Plugin;
#[cfg(target_os = "linux")]
use super::fds::Inbox;
use super::gl::{self, Target};
#[cfg(target_os = "macos")]
use super::mach::Inbox;
use super::{FromHost, Handover, SLOTS, ToHost};
use std::ffi::c_void;
use std::io::{BufRead, Write};
use std::time::Duration;

/// What keeps the shared pictures alive under their textures: the IOSurfaces on macOS, the
/// imported memory on Windows and Linux.
#[cfg(target_os = "macos")]
type Kept = objc2_core_foundation::CFRetained<objc2_io_surface::IOSurfaceRef>;
#[cfg(any(windows, target_os = "linux"))]
type Kept = super::memory::Memory;

/// Where the shared pictures arrive besides the `Surfaces` line: the mach inbox on macOS, the
/// socket on Linux; on Windows the line carries them.
#[cfg(windows)]
struct Inbox;

/// What the helper runs: an FFGL plugin or a three.js scene.
enum Guest {
    Plugin(Plugin),
    Scene(Box<super::scene::Scene>),
}

impl Guest {
    fn load(path: &std::path::Path) -> Result<Guest, String> {
        if super::is_scene(path) {
            return super::scene::Scene::load(path).map(|scene| Guest::Scene(Box::new(scene)));
        }
        Plugin::load(path).map(Guest::Plugin)
    }

    fn info(&self) -> &super::PluginInfo {
        match self {
            Guest::Plugin(plugin) => &plugin.info,
            Guest::Scene(scene) => &scene.info,
        }
    }

    fn instantiate(&mut self, width: u32, height: u32) -> Result<(), String> {
        match self {
            Guest::Plugin(plugin) => plugin.instantiate(width, height),
            Guest::Scene(scene) => scene.instantiate(width, height),
        }
    }

    fn set(&mut self, values: &[f32], time: f64, bpm: f32, bar_phase: f32) {
        match self {
            Guest::Plugin(plugin) => {
                plugin.set_values(values);
                plugin.set_time(time, bpm, bar_phase);
            }
            Guest::Scene(scene) => scene.set(values, time),
        }
    }

    /// Draws `input` (a source gets none) into the framebuffer `to`, `width` × `height`.
    fn process(&mut self, input: Option<gl::GLuint>, to: gl::GLuint, width: u32, height: u32) -> Result<(), String> {
        match self {
            Guest::Plugin(plugin) => plugin.process(input, to, width, height),
            Guest::Scene(scene) => scene.process(to),
        }
    }
}

/// Makes the OpenGL context for what will be loaded current. A scene must have a core one, which refuses
/// to draw from memory that is in no buffer: it is somebody's script, and a compatibility context would
/// read wherever an offset of its points. macOS has only core ones.
fn make_context(path: &std::path::Path) -> Result<*mut c_void, String> {
    let core = super::is_scene(path);
    #[cfg(target_os = "macos")]
    let context = {
        let _ = core;
        gl::make_context()
    };
    #[cfg(windows)]
    let context = super::wgl::make_context(core);
    #[cfg(target_os = "linux")]
    let context = super::egl::make_context(core);
    context
}

/// How long the surfaces may take to arrive after `Surfaces`.
#[cfg(any(target_os = "macos", target_os = "linux"))]
const SURFACES_WITHIN: Duration = Duration::from_secs(5);

/// The `2 × SLOTS` shared pictures of one `Surfaces` line, as textures, and what keeps them.
#[cfg(target_os = "macos")]
fn take_in(inbox: &Inbox, context: *mut c_void, _: Handover, width: u32, height: u32) -> Result<(Vec<Target>, Vec<Kept>), String> {
    let surfaces = inbox.receive(2 * SLOTS, SURFACES_WITHIN)?;
    let targets = surfaces.iter().map(|surface| Target::surface(context, surface, width, height)).collect::<Result<_, _>>()?;
    Ok((targets, surfaces))
}

#[cfg(any(windows, target_os = "linux"))]
fn take_in(inbox: &Inbox, _: *mut c_void, handover: Handover, width: u32, height: u32) -> Result<(Vec<Target>, Vec<Kept>), String> {
    super::memory::same_gpu(&handover.gpu)?;
    #[cfg(windows)]
    let handles = {
        let _ = inbox;
        handover.handles
    };
    #[cfg(target_os = "linux")]
    let handles = inbox.receive(2 * SLOTS, SURFACES_WITHIN)?;
    if handles.len() != 2 * SLOTS {
        return Err(format!("{} of {} pictures arrived", handles.len(), 2 * SLOTS));
    }
    let memories: Vec<Kept> = handles.into_iter().map(|handle| Kept::import(handle, handover.bytes)).collect::<Result<_, _>>()?;
    let targets = memories.iter().map(|memory| memory.target(width, height)).collect::<Result<_, _>>()?;
    Ok((targets, memories))
}

/// Runs the helper until the app closes its stdin; the exit code.
pub(super) fn serve(service: &str) -> i32 {
    let mut out = std::io::stdout().lock();
    match run(service, &mut out) {
        Ok(()) => 0,
        Err(why) => {
            say(&mut out, &FromHost::Failed(why.clone()));
            eprintln!("{why}");
            1
        }
    }
}

fn say(out: &mut impl Write, message: &FromHost) {
    // a closed stdout means the app is gone: the read of stdin ends the helper next
    if let Ok(line) = serde_json::to_string(message) {
        let _ = writeln!(out, "{line}").and_then(|()| out.flush());
    }
}

/// The surfaces of one size and the textures over them. Fields drop in order: the OpenGL names
/// before the surfaces they show.
struct Frames {
    width: u32,
    height: u32,
    inputs: Vec<Target>,
    outputs: Vec<Target>,
    plugin_in: Target,
    plugin_out: Target,
    _surfaces: Vec<Kept>,
}

impl Frames {
    fn new(targets: Vec<Target>, surfaces: Vec<Kept>, width: u32, height: u32) -> Result<Frames, String> {
        let mut targets = targets.into_iter();
        let inputs = targets.by_ref().take(SLOTS).collect();
        let outputs = targets.collect();
        let frames = Frames {
            width,
            height,
            inputs,
            outputs,
            plugin_in: Target::plain(width, height)?,
            plugin_out: Target::plain(width, height)?,
            _surfaces: surfaces,
        };
        gl::check("making the frames")?;
        Ok(frames)
    }
}

/// Test knobs, read once: `FRAKTVLIZER_FFGL_SLOW_MS` makes every frame take that long more, and
/// `FRAKTVLIZER_FFGL_CRASH_AT` aborts at that frame, as a plugin that hangs or crashes would.
struct Knobs {
    slow: Option<Duration>,
    crash_at: Option<u64>,
}

impl Knobs {
    fn read() -> Knobs {
        let number = |name: &str| std::env::var(name).ok().and_then(|value| value.parse::<u64>().ok());
        Knobs { slow: number("FRAKTVLIZER_FFGL_SLOW_MS").map(Duration::from_millis), crash_at: number("FRAKTVLIZER_FFGL_CRASH_AT") }
    }
}

fn run(service: &str, out: &mut impl Write) -> Result<(), String> {
    #[cfg(not(windows))]
    let inbox = Inbox::check_in(service)?;
    #[cfg(windows)]
    let (inbox, _) = (Inbox, service);
    let knobs = Knobs::read();
    let mut context = std::ptr::null_mut();
    let mut plugin: Option<Guest> = None;
    let mut frames: Option<Frames> = None;
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| format!("reading the app: {e}"))?;
        let message: ToHost = serde_json::from_str(&line).map_err(|e| format!("the app said {line:?}: {e}"))?;
        match message {
            ToHost::Load { path } => {
                let path = std::path::Path::new(&path);
                context = make_context(path)?;
                let loaded = Guest::load(path)?;
                say(out, &FromHost::Loaded(loaded.info().clone()));
                plugin = Some(loaded);
            }
            ToHost::Surfaces { width, height, handover } => {
                let plugin = plugin.as_mut().ok_or("pictures before a plugin")?;
                // the old frames go first, so the plugin's instance never outlives the textures it drew into
                drop(frames.take());
                let (targets, surfaces) = take_in(&inbox, context, handover, width, height)?;
                frames = Some(Frames::new(targets, surfaces, width, height)?);
                plugin.instantiate(width, height)?;
                gl::check("making the plugin's instance")?;
                say(out, &FromHost::Ready);
            }
            ToHost::Frame { number, slot, values, time, bpm, bar_phase } => {
                if knobs.crash_at == Some(number) {
                    std::process::abort();
                }
                let plugin = plugin.as_mut().ok_or("a frame before a plugin")?;
                let frames = frames.as_ref().ok_or("a frame before its pictures")?;
                let slot = slot.min(SLOTS - 1);
                plugin.set(&values, time, bpm, bar_phase);
                draw(plugin, frames, slot)?;
                if let Some(slow) = knobs.slow {
                    std::thread::sleep(slow);
                }
                say(out, &FromHost::Done { number });
            }
        }
    }
    drop(frames);
    drop(plugin);
    Ok(())
}

/// Input surface `slot` through the plugin into output surface `slot`, finished before it returns:
/// the app reads the output as soon as `Done` arrives, and nothing else tells it OpenGL is done.
fn draw(plugin: &mut Guest, frames: &Frames, slot: usize) -> Result<(), String> {
    let (width, height) = (frames.width, frames.height);
    let source = plugin.info().kind == super::PluginKind::Source;
    if !source {
        frames.inputs[slot].blit_flipped(&frames.plugin_in, width, height);
    }
    // cleared, so a source that draws only part of the picture, or blends, leaves no trail of earlier frames
    // SAFETY: the context is current; the framebuffer is its own
    unsafe {
        gl::glBindFramebuffer(gl::GL_FRAMEBUFFER, frames.plugin_out.framebuffer);
        gl::glViewport(0, 0, width as i32, height as i32);
        gl::glClearColor(0.0, 0.0, 0.0, 0.0);
        gl::glClear(gl::GL_COLOR_BUFFER_BIT);
    }
    let input = (!source).then_some(frames.plugin_in.texture);
    plugin.process(input, frames.plugin_out.framebuffer, width, height)?;
    frames.plugin_out.blit_flipped(&frames.outputs[slot], width, height);
    // SAFETY: the context is current
    unsafe { gl::glFinish() };
    // plugins often leave an error of their own behind; the picture is still theirs to judge
    gl::drain_errors();
    Ok(())
}
