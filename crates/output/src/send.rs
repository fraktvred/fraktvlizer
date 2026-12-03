//! Send screens (V0 of the plan's video out): a screen that is no window but is mapped like one
//! (slices, warp, masks, processing) into a picture of its own size, read back to the CPU without
//! the render thread ever waiting (Capture's `Grabber`, whole and unturned), and handed to a
//! "send" thread of its own that gives each frame to a `FrameSink`: NDI, Syphon or Spout under the
//! screen's name. Which kinds this build and install can send is `open`'s business; a kind it
//! can't (another platform's, a runtime not installed, a kind from a newer file) stays in the
//! setup, says why and draws nothing.
use crate::capture::{Framing, Grab, Grabber, SharedCapture, Turn, Wants};
use crate::{Light, Mapper, Setup, SliceSource};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The kinds a Send screen offers, in their order.
pub const SEND_KINDS: [&str; 3] = ["NDI", "Syphon", "Spout"];

/// Where a Send screen's picture goes (`Screen::send`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SendTo {
    /// One of `SEND_KINDS`, kept as a name so a kind this build doesn't know loads and saves again.
    pub kind: String,
    pub width: u32,
    pub height: u32,
}

/// Smallest and largest side of a Send screen's picture (Capture's grab holds it to 8192 too).
const SIDES: (u32, u32) = (16, 8192);

impl SendTo {
    pub fn new(kind: &str, (width, height): (u32, u32)) -> SendTo {
        let mut to = SendTo { kind: kind.into(), width, height };
        to.mend();
        to
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Its sides within `SIDES`.
    pub fn mend(&mut self) {
        self.width = self.width.clamp(SIDES.0, SIDES.1);
        self.height = self.height.clamp(SIDES.0, SIDES.1);
    }
}

/// Where one Send screen's frames go, on its "send" thread. `send` gets every frame the readback
/// hands on, tightly packed RGBA rows; an error says what is wrong in words for the status bar.
pub trait FrameSink: std::marker::Send {
    fn send(&mut self, grab: &Grab) -> Result<(), String>;
}

/// Opens the sink of a kind (`SEND_KINDS`) under a name, on the send thread; an error says why it
/// can't (another platform's kind, a runtime to install). Tests hand in their own.
pub type Opener = Arc<dyn Fn(&str, &str) -> Result<Box<dyn FrameSink>, String> + std::marker::Send + Sync>;

/// The app's opener: the senders this build has.
pub fn open(kind: &str, name: &str) -> Result<Box<dyn FrameSink>, String> {
    match kind {
        "NDI" => Ok(Box::new(ndi::Ndi::open(name)?)),
        #[cfg(target_os = "macos")]
        "Syphon" => Ok(Box::new(syphon::Syphon::open(name)?)),
        #[cfg(target_os = "windows")]
        "Syphon" => Err("Syphon sends to other Mac apps: on this computer use Spout or NDI".into()),
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        "Syphon" => Err("Syphon sends to other Mac apps: on this computer use NDI".into()),
        #[cfg(target_os = "windows")]
        "Spout" => Ok(Box::new(spout::Spout::open(name)?)),
        #[cfg(target_os = "macos")]
        "Spout" => Err("Spout sends to other Windows apps: on this computer use Syphon or NDI".into()),
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        "Spout" => Err("Spout sends to other Windows apps: on this computer use NDI".into()),
        other => Err(format!("{other} is unknown to this version of the app")),
    }
}

/// How a Send screen is doing, shared with its send thread.
#[derive(Default)]
pub struct SendStatus {
    /// Frames its sink took.
    pub sent: AtomicU64,
    /// Its sink opened: frames are worth drawing.
    pub opened: AtomicBool,
    /// Its thread is over (the sink wouldn't open, or panicked): nothing takes frames any more.
    pub ended: AtomicBool,
    /// Why it isn't sending (its sink wouldn't open, its last send failed); None while it sends.
    pub problem: Mutex<Option<String>>,
}

impl SendStatus {
    /// Whether a frame drawn now would reach a sink. A sink whose last send failed still gets
    /// frames: a receiver coming back makes it recover.
    fn taking(&self) -> bool {
        self.opened.load(Ordering::Acquire) && !self.ended.load(Ordering::Acquire)
    }
}

/// One Send screen's picture, readback and thread, for as long as its kind and name stay.
struct Out {
    /// (kind, name): a change starts a new thread. A new size only makes a new picture.
    key: (String, String),
    size: (u32, u32),
    view: wgpu::TextureView,
    grabber: Grabber,
    wants: SharedCapture,
    status: Arc<SendStatus>,
    /// `status.sent` when `take_sent` last read it.
    counted: u64,
}

/// Frames waiting for a send thread at most: one being sent, one ready. More would only add lag;
/// a slow sink drops frames instead (`Wants::dropped`).
const WAITING: usize = 2;

/// The render thread's half of the Send screens, by screen index.
pub(crate) struct Senders {
    device: wgpu::Device,
    queue: wgpu::Queue,
    open: Opener,
    outs: Vec<Option<Out>>,
}

impl Senders {
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue, open: Opener) -> Senders {
        Senders { device: device.clone(), queue: queue.clone(), open, outs: Vec::new() }
    }

    /// One `Out` per Send screen of `setup`: started anew where its kind or name changed, its
    /// picture made anew where only its size did (so dragging the size never compiles a pipeline
    /// or starts a thread per frame). A dropped `Out` drops its frame channel, which ends its
    /// thread once the frames in flight land.
    fn follow(&mut self, setup: &Setup) {
        self.outs.resize_with(setup.screens.len(), || None);
        for (out, screen) in self.outs.iter_mut().zip(&setup.screens) {
            // a Send screen sent Nowhere keeps its kind but sends nothing
            let Some(to) = screen.send.as_ref().filter(|_| !screen.off) else {
                *out = None;
                continue;
            };
            let key = (to.kind.clone(), screen.name.clone());
            match out {
                Some(out) if out.key == key => {
                    if out.size != to.size() {
                        (out.size, out.view) = (to.size(), picture(&self.device, to.size()));
                        out.grabber.keep_only(out.size);
                    }
                }
                _ => *out = Some(Self::start((&self.device, &self.queue, &self.open), key, to.size())),
            }
        }
    }

    /// A Send screen's picture, readback and send thread; the thread opens the sink.
    fn start((device, queue, open): (&wgpu::Device, &wgpu::Queue, &Opener), key: (String, String), size: (u32, u32)) -> Out {
        let (frames, taken) = std::sync::mpsc::sync_channel::<Grab>(WAITING);
        let status = Arc::new(SendStatus::default());
        let (open, (kind, name), told) = (open.clone(), key.clone(), status.clone());
        let (stopped, stopped_kind) = (status.clone(), kind.clone());
        // run once: the body takes the frames' receiver, and a stopped worker never runs it again
        let mut once = Some(move || {
            let say = |problem: Option<String>| *engine::lock(&told.problem) = problem;
            match open(&kind, &name) {
                Err(why) => say(Some(why)),
                Ok(mut sink) => {
                    told.opened.store(true, Ordering::Release);
                    for grab in taken {
                        match sink.send(&grab) {
                            Ok(()) => {
                                told.sent.fetch_add(1, Ordering::Relaxed);
                                say(None);
                            }
                            Err(why) => say(Some(why)),
                        }
                    }
                }
            }
            told.ended.store(true, Ordering::Release);
        });
        // a sink that panics ends its own thread only: the screen then says so
        let started = engine::worker::named("send", engine::worker::After::Stop)
            .says_itself()
            .on_stop(move |_| {
                *engine::lock(&stopped.problem) = Some(format!("The {stopped_kind} sender stopped (crash.log has why)"));
                stopped.ended.store(true, Ordering::Release);
            })
            .spawn(move || {
                if let Some(run) = once.take() {
                    run();
                }
            });
        if let Err(e) = started {
            *engine::lock(&status.problem) = Some(format!("No send thread: {e}"));
            status.ended.store(true, Ordering::Release);
        }
        // whole: the grab takes the picture at whatever size it is handed, so the size here is unused
        let whole = Framing { size, turn: Turn::None, pan: 0.0, whole: true };
        Out {
            key,
            size,
            view: picture(device, size),
            grabber: Grabber::new(device, queue),
            wants: Arc::new(Mutex::new(Wants { frames: Some((whole, frames)), ..Wants::default() })),
            status,
            counted: 0,
        }
    }

    /// Hand on the frames the GPU has read back. Once per loop turn, like Capture's.
    pub(crate) fn take_finished(&mut self) {
        for out in self.outs.iter_mut().flatten() {
            out.grabber.take_finished(&out.wants);
        }
    }

    /// Map every Send screen of `setup` into its picture and grab it, into `encoder` behind the
    /// composition. A screen whose sink isn't open (yet, or any more) is left out.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn encode(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        mapper: &mut Mapper,
        setup: &Setup,
        composition: &wgpu::TextureView,
        sources: &[(SliceSource, &wgpu::TextureView)],
        lights: &[Vec<Light>],
        at: Instant,
    ) {
        self.follow(setup);
        for (index, out) in self.outs.iter_mut().enumerate() {
            let Some(out) = out.as_mut().filter(|out| out.status.taking()) else { continue };
            let lights = lights.get(index).map_or(&[][..], Vec::as_slice);
            mapper.encode(encoder, setup, index, composition, sources, lights, &out.view, FORMAT, out.size, &[]);
            out.grabber.encode(encoder, &out.view, out.size, &out.wants, at);
        }
    }

    /// Each screen's status: None for a window screen, else its problem or None while it sends.
    pub(crate) fn problems(&self) -> Vec<Option<Option<String>>> {
        self.outs.iter().map(|out| out.as_ref().map(|out| engine::lock(&out.status.problem).clone())).collect()
    }

    /// Frames each Send screen's sink took since the last call (None for a window screen): its
    /// fps is what reached the sink, not what was drawn, so frames a slow sink drops show.
    pub(crate) fn take_sent(&mut self) -> Vec<Option<u64>> {
        (self.outs.iter_mut())
            .map(|out| {
                let out = out.as_mut()?;
                let sent = out.status.sent.load(Ordering::Relaxed);
                Some(sent - std::mem::replace(&mut out.counted, sent))
            })
            .collect()
    }
}

/// A Send screen's picture: 8 bits, display-ready, as Capture's grab reads it.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The texture a Send screen is mapped into.
fn picture(device: &wgpu::Device, (width, height): (u32, u32)) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("send screen"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

mod ndi;
#[cfg(target_os = "windows")]
mod spout;
#[cfg(target_os = "macos")]
mod syphon;
#[cfg(test)]
mod tests;
