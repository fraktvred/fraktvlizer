//! The helper's side: one plugin, an OpenGL context and the shared surfaces, answering the app's
//! lines on stdin (`ToHost`) on stdout (`FromHost`). Anything that goes wrong is said as `Failed`
//! and ends the helper; the app then stops the plugin (`helper.rs`).
use super::abi::Plugin;
use super::gl::{self, Target};
use super::mach::Inbox;
use super::{FromHost, SLOTS, ToHost};
use objc2_core_foundation::CFRetained;
use objc2_io_surface::IOSurfaceRef;
use std::ffi::c_void;
use std::io::{BufRead, Write};
use std::time::Duration;

/// How long the surfaces may take to arrive after `Surfaces`.
const SURFACES_WITHIN: Duration = Duration::from_secs(5);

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
    _surfaces: Vec<CFRetained<IOSurfaceRef>>,
}

impl Frames {
    fn new(context: *mut c_void, surfaces: Vec<CFRetained<IOSurfaceRef>>, width: u32, height: u32) -> Result<Frames, String> {
        let targets: Vec<Target> =
            surfaces.iter().map(|surface| Target::surface(context, surface, width, height)).collect::<Result<_, _>>()?;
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
    let inbox = Inbox::check_in(service)?;
    let context = gl::make_context()?;
    let knobs = Knobs::read();
    let mut plugin: Option<Plugin> = None;
    let mut frames: Option<Frames> = None;
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| format!("reading the app: {e}"))?;
        let message: ToHost = serde_json::from_str(&line).map_err(|e| format!("the app said {line:?}: {e}"))?;
        match message {
            ToHost::Load { path } => {
                let loaded = Plugin::load(std::path::Path::new(&path))?;
                say(out, &FromHost::Loaded(loaded.info.clone()));
                plugin = Some(loaded);
            }
            ToHost::Surfaces { width, height } => {
                let plugin = plugin.as_mut().ok_or("pictures before a plugin")?;
                // the old frames go first, so the plugin's instance never outlives the textures it drew into
                drop(frames.take());
                let surfaces = inbox.receive(2 * SLOTS, SURFACES_WITHIN)?;
                frames = Some(Frames::new(context, surfaces, width, height)?);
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
                plugin.set_values(&values);
                plugin.set_time(time, bpm, bar_phase);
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
fn draw(plugin: &Plugin, frames: &Frames, slot: usize) -> Result<(), String> {
    let (width, height) = (frames.width, frames.height);
    let source = plugin.info.kind == super::PluginKind::Source;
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
