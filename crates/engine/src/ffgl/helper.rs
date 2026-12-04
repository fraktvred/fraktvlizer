//! The app's side of one plugin's helper (`Helper`): starting it, the shared surfaces, and the
//! frame handshake, made so the render thread never waits.
//!
//! A frame goes: the caller copies the layer into input surface n % SLOTS (`input`) and submits;
//! once the GPU has done that submission (`completion::Done`, asked each `poll`) and the helper is
//! free, `Frame` goes to the helper; its `Done` makes output n % SLOTS the newest finished one
//! (`output`). At most one frame is copied and one with the helper, so frame n is copied only
//! once n − 1 went to the helper, so n − 2 was done and is what the layer shows: n's surfaces were
//! last shown as n − 3, and every submission that read them finished before n's copy did, which
//! `Frame` waits for. The output shown is one to two frames behind the layer under it (shortcut:
//! the copy waits for the next frame's `poll`; sending `Frame` from wgpu's done callback would
//! save a frame).
//!
//! A plugin is stopped (`Health::Stopped`) when it takes longer than `FRAME_BUDGET` `LATE_RUN`
//! times running (user, 2026-12-04), when it says it failed, or when the helper ends (a crash).
use super::mach::{Outbox, service_name};
use super::{FromHost, PluginInfo, SLOTS, ToHost};
use crate::completion::Done;
use crate::program::{self, Child, Keep, Program};
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString};
use objc2_io_surface::{IOSurfaceRef, kIOSurfaceBytesPerElement, kIOSurfaceHeight, kIOSurfacePixelFormat, kIOSurfaceWidth};
use objc2_metal::{MTLDevice, MTLPixelFormat, MTLTextureDescriptor, MTLTextureType, MTLTextureUsage};
use std::io::{BufRead, BufReader, Write};
use std::process::{ChildStdin, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// Longer than this is a late frame: one frame at 60 fps (guess: the output's own rate would be fairer).
pub const FRAME_BUDGET: Duration = Duration::from_millis(17);
/// This many late frames running stop the plugin (guess, user's rule 2026-12-04).
pub const LATE_RUN: u32 = 3;
/// A frame not back after this long is a hung plugin, however the run of late ones stands.
const HUNG: Duration = Duration::from_secs(1);
/// How long starting a helper and loading its plugin may take.
const START_WITHIN: Duration = Duration::from_secs(10);

/// Helpers started by this process, for their service names.
static STARTED: AtomicU64 = AtomicU64::new(0);

/// Whether a plugin is still being drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Health {
    Running,
    /// Stopped for good, with why in words for the person. The layer plays on without it.
    Stopped(String),
}

/// One picture both APIs see: an IOSurface of RGBA half floats and a wgpu texture on it.
struct Shared {
    surface: Surface,
    texture: wgpu::Texture,
}

/// An IOSurface held across threads: the helper is started on a thread of its own, then lives on
/// the render thread.
struct Surface(CFRetained<IOSurfaceRef>);

// SAFETY: IOSurface objects are thread-safe (IOSurfaceRef.h: they may be used from any thread),
// and this one is only read for its mach port after it was made
unsafe impl Send for Surface {}

/// The surfaces of one size: `SLOTS` in, `SLOTS` out.
struct Frames {
    size: (u32, u32),
    inputs: Vec<Shared>,
    outputs: Vec<Shared>,
    /// The helper has said `Ready` for these.
    ready: bool,
}

/// A frame whose input copy is submitted, waiting for the GPU before it goes to the helper.
struct Copied {
    done: Done,
    slot: usize,
    message: ToHost,
}

/// A frame with the helper.
struct Away {
    number: u64,
    slot: usize,
    sent: Instant,
}

/// One plugin running in its helper process.
pub struct Helper {
    pub info: PluginInfo,
    health: Health,
    child: Child,
    stdin: ChildStdin,
    answers: Receiver<(FromHost, Instant)>,
    outbox: Outbox,
    frames: Option<Frames>,
    copied: Option<Copied>,
    away: Option<Away>,
    /// The output slot of the newest finished frame.
    newest: Option<usize>,
    next_number: u64,
    late: u32,
    /// Frames the plugin has finished.
    pub finished: u64,
    /// The newest finished frame's time from `Frame` sent to its `Done`, which `measure` reads.
    took: Option<Duration>,
}

impl Helper {
    /// Starts a helper for the plugin `bundle` and loads it. Waits for the helper: call it off the
    /// render thread.
    pub fn start(bundle: &std::path::Path) -> Result<Helper, String> {
        let service = service_name(STARTED.fetch_add(1, Ordering::Relaxed));
        let mut command = program::command(Program::Itself);
        command.arg(super::HOST_FLAG).arg(&service).stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = Child::spawn(Program::Itself, &mut command, Keep::Last(20), "ffgl helper errors")
            .map_err(|unstarted| unstarted.say("starting the plugin's helper"))?;
        let (Some(stdin), Some(stdout)) = (child.take_stdin(), child.take_stdout()) else {
            return Err("the plugin's helper has no pipes".into());
        };
        let (tell, answers) = channel();
        std::thread::Builder::new()
            .name("ffgl answers".into())
            .spawn(move || {
                // ends when the helper does: the channel then reads as disconnected
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    let Ok(answer) = serde_json::from_str::<FromHost>(&line) else { continue };
                    if tell.send((answer, Instant::now())).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| format!("no thread for the plugin's answers: {e}"))?;
        let outbox = Outbox::look_up(&service, START_WITHIN)?;
        let mut helper = Helper {
            info: PluginInfo { name: String::new(), id: String::new(), kind: super::PluginKind::Effect, params: Vec::new() },
            health: Health::Running,
            child,
            stdin,
            answers,
            outbox,
            frames: None,
            copied: None,
            away: None,
            newest: None,
            next_number: 0,
            late: 0,
            finished: 0,
            took: None,
        };
        helper.tell(&ToHost::Load { path: bundle.to_string_lossy().into_owned() })?;
        match helper.answers.recv_timeout(START_WITHIN) {
            Ok((FromHost::Loaded(info), _)) => helper.info = info,
            Ok((FromHost::Failed(why), _)) => return Err(why),
            Ok((other, _)) => return Err(format!("the plugin's helper answered {other:?}")),
            Err(_) => return Err(helper.ended_because("did not load")),
        }
        Ok(helper)
    }

    pub fn health(&self) -> &Health {
        &self.health
    }

    fn tell(&mut self, message: &ToHost) -> Result<(), String> {
        let line = serde_json::to_string(message).map_err(|e| e.to_string())?;
        writeln!(self.stdin, "{line}").and_then(|()| self.stdin.flush()).map_err(|_| self.ended_because("stopped"))
    }

    /// Why the helper is gone, from what it said last.
    fn ended_because(&self, what: &str) -> String {
        let said = self.child.said();
        match said.lines().rev().find(|line| !line.trim().is_empty()) {
            Some(last) => format!("{} {what}: {last}", self.name()),
            None => format!("{} {what}", self.name()),
        }
    }

    fn name(&self) -> &str {
        if self.info.name.is_empty() { "The plugin" } else { &self.info.name }
    }

    fn stop(&mut self, why: String) {
        if self.health == Health::Running {
            crate::trail::note(format!("ffgl: {why}"));
            self.child.kill();
            self.health = Health::Stopped(why);
        }
    }

    /// Takes in what the helper answered and moves a copied frame on; call once a frame, first.
    /// Polls `device` without waiting, so last frame's copy is seen done now and not a frame later.
    pub fn poll(&mut self, device: &wgpu::Device) {
        if self.health != Health::Running {
            return;
        }
        if self.copied.is_some() {
            drop(device.poll(wgpu::PollType::Poll));
        }
        loop {
            match self.answers.try_recv() {
                Ok((FromHost::Done { number }, at)) => {
                    let Some(away) = self.away.take_if(|away| away.number == number) else { continue };
                    self.took = Some(at - away.sent);
                    self.late = if at - away.sent > FRAME_BUDGET { self.late + 1 } else { 0 };
                    self.newest = Some(away.slot);
                    self.finished += 1;
                    if self.late >= LATE_RUN {
                        let why = format!("{} took longer than a frame {LATE_RUN} times running", self.name());
                        return self.stop(why);
                    }
                }
                Ok((FromHost::Ready, _)) => {
                    if let Some(frames) = &mut self.frames {
                        frames.ready = true;
                    }
                }
                Ok((FromHost::Failed(why), _)) => return self.stop(format!("{}: {why}", self.name())),
                Ok((FromHost::Loaded(_), _)) => {}
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    let why = self.ended_because("stopped");
                    return self.stop(why);
                }
            }
        }
        if self.away.as_ref().is_some_and(|away| away.sent.elapsed() > HUNG) {
            let why = format!("{} stopped answering", self.name());
            return self.stop(why);
        }
        if self.away.is_none() && self.copied.as_mut().is_some_and(|copied| copied.done.is_done()) {
            let Some(copied) = self.copied.take() else { return };
            let ToHost::Frame { number, .. } = copied.message else { return };
            match self.tell(&copied.message) {
                Ok(()) => self.away = Some(Away { number, slot: copied.slot, sent: Instant::now() }),
                Err(why) => self.stop(why),
            }
        }
    }

    /// The input surface to copy this frame's layer into, `width` × `height`, when the helper can take
    /// a frame now; None while it is busy, starting, or stopped (the layer then shows `output` or
    /// itself). After the copy is submitted, `copied` must follow.
    pub fn input(&mut self, device: &wgpu::Device, width: u32, height: u32) -> Option<&wgpu::Texture> {
        if self.health != Health::Running || self.copied.is_some() {
            return None;
        }
        if self.frames.as_ref().is_none_or(|frames| frames.size != (width, height)) {
            if self.away.is_some() {
                // the helper still draws into the old surfaces, and the layer shows one
                return None;
            }
            if let Err(why) = self.new_frames(device, width, height) {
                self.stop(why);
                return None;
            }
        }
        let frames = self.frames.as_ref().filter(|frames| frames.ready)?;
        let slot = self.next_slot();
        Some(&frames.inputs[slot].texture)
    }

    fn next_slot(&self) -> usize {
        (self.next_number % SLOTS as u64) as usize
    }

    /// Tells the helper the input from `input` is submitted on `queue`, with the plugin's values (the
    /// show's 0..1, in its order) and the time and beat.
    pub fn copied(&mut self, queue: &wgpu::Queue, values: Vec<f32>, time: f64, bpm: f32, bar_phase: f32) {
        if self.health != Health::Running || self.copied.is_some() {
            return;
        }
        let slot = self.next_slot();
        let number = self.next_number;
        self.next_number += 1;
        let message = ToHost::Frame { number, slot, values, time, bpm, bar_phase };
        self.copied = Some(Copied { done: Done::after(queue), slot, message });
    }

    /// The newest picture the plugin finished, at the size `input` was last asked for.
    pub fn output(&self) -> Option<&wgpu::Texture> {
        if self.health != Health::Running {
            return None;
        }
        let frames = self.frames.as_ref()?;
        Some(&frames.outputs[self.newest?].texture)
    }

    fn new_frames(&mut self, device: &wgpu::Device, width: u32, height: u32) -> Result<(), String> {
        self.frames = None;
        self.newest = None;
        let made: Vec<Shared> = (0..2 * SLOTS).map(|_| shared(device, width, height)).collect::<Result<_, _>>()?;
        let surfaces: Vec<&IOSurfaceRef> = made.iter().map(|shared| &*shared.surface.0).collect();
        self.outbox.send(&surfaces)?;
        self.tell(&ToHost::Surfaces { width, height })?;
        let mut made = made.into_iter();
        let inputs = made.by_ref().take(SLOTS).collect();
        self.frames = Some(Frames { size: (width, height), inputs, outputs: made.collect(), ready: false });
        Ok(())
    }
}

/// Frames handed over before timing: the first sizes the surfaces and builds the plugin's own resources.
const WARM_UP: usize = 8;
/// Frames timed; the median is the plugin's cost (as `benchmark::measure`'s).
const TIMED: usize = 30;
/// How long measuring one plugin may take before it counts as one that never keeps up.
const MEASURE_WITHIN: Duration = Duration::from_secs(20);

/// What the plugin `bundle` costs a frame at `size`, in ms, at its default values: the median time
/// from a frame handed to its helper to its answer, the time the render thread's copy and the
/// helper's GL work take together (shortcut: wall-clock, so another program's GPU work shows in
/// it; read the helper's GL timer queries if costs read high). Err with why when it does not start
/// or is stopped while measured. Waits: call it on a thread of its own, one plugin at a time.
pub fn measure(device: &wgpu::Device, queue: &wgpu::Queue, bundle: &std::path::Path, size: (u32, u32)) -> Result<f32, String> {
    let mut helper = Helper::start(bundle)?;
    let values: Vec<f32> = helper.info.params.iter().map(|param| param.default).collect();
    let start = Instant::now();
    let (mut seen, mut times) = (0, Vec::with_capacity(TIMED));
    while times.len() < TIMED {
        helper.poll(device);
        if let Health::Stopped(why) = helper.health() {
            return Err(why.clone());
        }
        if let Some(took) = helper.took.take() {
            seen += 1;
            if seen > WARM_UP {
                times.push(took.as_secs_f32() * 1000.0);
            }
        }
        if helper.input(device, size.0, size.1).is_some() {
            // the input is left as it is: what it holds changes no plugin's work much
            queue.submit([]);
            let seconds = start.elapsed().as_secs_f64();
            helper.copied(queue, values.clone(), seconds, 120.0, (seconds * 0.5).fract() as f32);
        }
        if start.elapsed() > MEASURE_WITHIN {
            return Err(format!("{} did not keep up while it was measured", helper.name()));
        }
        // polled, never waited on: `PollType::Wait` holds the device lock the output's present needs
        drop(device.poll(wgpu::PollType::Poll));
        std::thread::sleep(Duration::from_millis(2));
    }
    times.sort_by(f32::total_cmp);
    Ok(times[times.len() / 2])
}

/// Core Video's pixel format 'RGhA': RGBA half floats, the composition's `Rgba16Float`.
const RGBA_HALF: i32 = 0x5247_6841;

/// A new IOSurface of `width` × `height` RGBA half floats, as a wgpu texture on `device` (Metal).
fn shared(device: &wgpu::Device, width: u32, height: u32) -> Result<Shared, String> {
    let keys: [&CFString; 4] =
        // SAFETY: IOSurface's constant keys, alive for the process
        unsafe { [kIOSurfaceWidth, kIOSurfaceHeight, kIOSurfaceBytesPerElement, kIOSurfacePixelFormat] };
    let values = [CFNumber::new_i32(width as i32), CFNumber::new_i32(height as i32), CFNumber::new_i32(8), CFNumber::new_i32(RGBA_HALF)];
    let values: Vec<&CFNumber> = values.iter().map(|value| &**value).collect();
    let properties = CFDictionary::from_slices(&keys, &values);
    // SAFETY: the properties are strings to numbers, as IOSurfaceCreate takes them
    let surface = unsafe { IOSurfaceRef::new(properties.as_ref()) }.ok_or("no shared picture (IOSurface)")?;
    // SAFETY: the device is wgpu's own Metal device; the texture is made on it, of the descriptor's
    // size and format, and its storage is the surface, which `Shared` keeps alive beside it
    let texture = unsafe {
        let hal = device.as_hal::<wgpu::hal::api::Metal>().ok_or("FFGL plugins need wgpu on Metal")?;
        let descriptor = MTLTextureDescriptor::texture2DDescriptorWithPixelFormat_width_height_mipmapped(
            MTLPixelFormat::RGBA16Float,
            width as usize,
            height as usize,
            false,
        );
        descriptor.setUsage(MTLTextureUsage::ShaderRead | MTLTextureUsage::ShaderWrite | MTLTextureUsage::RenderTarget);
        let raw = hal
            .raw_device()
            .newTextureWithDescriptor_iosurface_plane(&descriptor, &surface, 0)
            .ok_or("Metal refused the shared picture")?;
        let hal_texture = wgpu::hal::metal::Device::texture_from_raw(
            raw,
            wgpu::TextureFormat::Rgba16Float,
            MTLTextureType::Type2D,
            1,
            1,
            wgpu::hal::CopyExtent { width, height, depth: 1 },
            None,
        );
        device.create_texture_from_hal::<wgpu::hal::api::Metal>(
            hal_texture,
            &wgpu::TextureDescriptor {
                label: Some("ffgl shared"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            },
            wgpu::TextureUses::UNINITIALIZED,
        )
    };
    Ok(Shared { surface: Surface(surface), texture })
}
