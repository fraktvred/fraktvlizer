//! From the composition to DMX: the render thread samples every light's cells into a small strip
//! (`sampler`), hands the readback to the "dmx" sender thread, and that thread turns it into channel
//! values (`values`) at each bridge's own rate and hands the universes to a `Sink`. Nothing here
//! touches a socket: the UI's sink forwards to `control`, which owns them. Nothing DMX runs inside
//! an output frame, so a slow or absent network never stalls the picture.
use crate::{Bridge, Rig, Setup, SharedSetup};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod cells;
mod live;
mod pads;
#[cfg(test)]
mod pads_tests;
mod sampler;
mod sender;
#[cfg(test)]
mod tests;
mod values;

pub use cells::{Cell, cells};
use live::keep_still;
pub use live::{Flash, LightTest, LightsLive, SharedLightsLive, Stage, last_stage};
use live::{FogClock, cut_fog, scale_lights};
pub use pads::{LightPads, chase_level, layer as pad_layer, move_aims, movers, reached, scales as pad_scales, shape_offset, way_round};
pub(crate) use sampler::Sampler;
pub use values::{Frame, Held, SharedHeld, Values, universes};

/// Hands one bridge's universes on, as (port, the 512 channels), at the bridge's rate. Called on the
/// "dmx" thread; it must not block for long.
pub type Sink = Box<dyn FnMut(&Bridge, &[(u16, [u8; 512])]) + Send>;

/// One sampled composition: each cell's colour (`cells` order) and the setup it was sampled with,
/// so the sender works out its values with the rig that placed the cells.
pub struct Sampled {
    pub at: Instant,
    pub setup: Arc<Setup>,
    pub colours: Vec<[u8; 3]>,
    /// Each light's shape effects this frame (`fixture_lights`), worked out where the show and the
    /// signals are, so they ride the offset with the picture.
    pub shapes: Vec<crate::Light>,
    /// The frame's beat and audio, for the lights' modulators and colour wheels: they ride the offset
    /// with the picture.
    pub signals: engine::Signals,
}

/// The render thread's way to the sender: None until the UI starts the lights (`Output::start_lights`).
pub type SharedLights = Arc<Mutex<Option<SyncSender<Sampled>>>>;

/// Sampled frames waiting in the channel for the sender, never waited on (the sender keeps its own
/// queue by age, long enough for `MOST_OFFSET` at any rate).
const QUEUE: usize = 32;

/// What the sender reads besides the frames: the newest setup and show, and the live controls; and
/// where it leaves what it sent.
pub(crate) struct Newest {
    pub setup: SharedSetup,
    pub show: engine::SharedShow,
    pub live: SharedLightsLive,
    pub sent: SharedSent,
    /// Features mapped inputs hold (`Held`).
    pub held: SharedHeld,
    /// The pads that are on, the reach and the masters (`desk::PadsLive`).
    pub pads: crate::SharedPadsLive,
}

/// The channels last sent, by universe number (after the last stage, so what the lights show), for the
/// Lights tab's grid and its lights drawn live. Written with `try_lock`: the sender never waits for it.
#[derive(Clone, Debug, Default)]
pub struct Sent {
    pub universes: Vec<(u16, [u8; 512])>,
    /// Fog machines (`Fixture::id`) the sender holds off: on past their bridge's `fog_max_seconds`
    /// until their pad lets go.
    pub fog_held: Vec<u32>,
}

impl Sent {
    /// Universe `number`'s channels, all zero when nothing was sent there.
    pub fn universe(&self, number: u16) -> [u8; 512] {
        self.universes.iter().find(|(n, _)| *n == number).map_or([0; 512], |(_, channels)| *channels)
    }

    fn keep(&mut self, universes: &[(u16, [u8; 512])]) {
        for (number, channels) in universes {
            match self.universes.iter_mut().find(|(n, _)| n == number) {
                Some((_, kept)) => *kept = *channels,
                None => self.universes.push((*number, *channels)),
            }
        }
    }
}

pub type SharedSent = Arc<Mutex<Sent>>;

/// Start the "dmx" thread; the render thread finds it through `lights`.
pub(crate) fn start(lights: &SharedLights, newest: Newest, sink: Sink) {
    let (sender, receiver) = sync_channel(QUEUE);
    // run once: the body takes its receiver and sink, and a stopped worker never runs it again
    let mut once = Some(move || sender::run(receiver, newest, sink));
    // the lights then hold or go dark, as their node does; the Lights tab says so (`sender_stopped`)
    let worker = engine::worker::named("dmx", engine::worker::After::Stop)
        .says_itself()
        .spawn(move || {
            if let Some(run) = once.take() {
                run();
            }
        })
        .expect("the dmx thread did not start");
    *engine::lock(&SENDER) = Some(worker);
    *engine::lock(lights) = Some(sender);
}

/// The "dmx" thread, once started: one per process, like the app.
static SENDER: Mutex<Option<engine::worker::Worker>> = Mutex::new(None);

/// Whether the "dmx" thread has died (a panic; crash.log has it): the lights get nothing more.
pub fn sender_stopped() -> bool {
    engine::lock(&SENDER).as_ref().is_some_and(engine::worker::Worker::stopped)
}
/// Sync flash (the Bridge view): the render thread draws the composition white for `FLASH_SHARE` of
/// each beat, so screens and lights flash together through their real paths; the sender lets it past
/// the strobe cap (at 180 BPM a flash a beat is the cap's 3 Hz). One per process, like the app.
pub static SYNC_FLASH: AtomicBool = AtomicBool::new(false);
pub const FLASH_SHARE: f32 = 0.15;
/// Asked of the sender: send dark where the bridge says so (`OnClose`), or dark everywhere when the
/// app is dying, then stop. `ENDED_DARK` is its answer.
static ENDING: AtomicU8 = AtomicU8::new(0);
static ENDED_DARK: AtomicBool = AtomicBool::new(false);
const CLOSING: u8 = 1;
const DYING: u8 = 2;
/// How long the app waits for the dark frame to go out before it goes.
const LAST_WORDS: Duration = Duration::from_millis(250);

/// The app is closing: each bridge does what its `OnClose` says. Waits (briefly) until that is sent.
pub fn lights_closing() {
    end(CLOSING);
}

/// The app is crashing: every light dark, whatever its bridge says (user, 2026-11-21: a watchdog sends
/// dark on a crash). Called from the panic hook; waits briefly for the frame to go out.
pub fn lights_dying() {
    end(DYING);
}

fn end(how: u8) {
    if sender_stopped() || ENDING.swap(how, Ordering::AcqRel) != 0 {
        return;
    }
    let deadline = Instant::now() + LAST_WORDS;
    while !ENDED_DARK.load(Ordering::Acquire) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(2));
    }
    // the sink only queued the dark frame for `control`'s network or USB thread; give it time to go out
    // before the process does. shortcut: a fixed grace, not a flush; add `Dmx::flush` if nodes miss it
    if ENDED_DARK.load(Ordering::Acquire) {
        std::thread::sleep(Duration::from_millis(30));
    }
}

/// Hand a sampled frame on; a full queue drops it (the sender is behind and takes the newest anyway).
pub(crate) fn hand_on(lights: &SharedLights, sampled: Sampled) {
    let mut lights = engine::lock(lights);
    if let Some(sender) = lights.as_ref()
        && let Err(TrySendError::Disconnected(_)) = sender.try_send(sampled)
    {
        *lights = None;
    }
}
