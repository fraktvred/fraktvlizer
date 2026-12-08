//! Send screens' tests: frames at the screen's size, a sink that never takes them, unknown kinds.

use super::*;
use crate::Screen;
use engine::{Clip, Engine, Layer, Show, Signals};
use std::time::Duration;

/// Each frame a sink took: its size and centre pixel.
type Frames = Arc<Mutex<Vec<((u32, u32), [u8; 4])>>>;

/// A sink that keeps the size and centre pixel of every frame, after `delay`.
struct Kept {
    frames: Frames,
    delay: Duration,
}

impl FrameSink for Kept {
    fn send(&mut self, grab: &Grab) -> Result<(), String> {
        std::thread::sleep(self.delay);
        let (width, height) = grab.size;
        let at = ((height / 2 * width + width / 2) * 4) as usize;
        let pixel = [grab.rgba[at], grab.rgba[at + 1], grab.rgba[at + 2], grab.rgba[at + 3]];
        engine::lock(&self.frames).push((grab.size, pixel));
        Ok(())
    }
}

struct Rig {
    device: wgpu::Device,
    queue: wgpu::Queue,
    engine: Engine,
    mapper: Mapper,
    senders: Senders,
    frames: Frames,
}

fn rig(delay: Duration) -> Rig {
    let engine::Gpu { device, queue, .. } = engine::Gpu::open();
    let mut engine = Engine::new(device.clone(), queue.clone(), 64, 36);
    let white = Layer { clips: vec![Some(Clip::new("Solid"))], playing: Some(0), ..Layer::new("White", 1) };
    engine.render(&Show { width: 64, height: 36, layers: vec![white], ..Show::new() }, 0.0, &Signals::default());
    let frames: Frames = Default::default();
    let kept = frames.clone();
    let open: Opener = Arc::new(move |kind: &str, _name: &str| -> Result<Box<dyn FrameSink>, String> {
        match kind {
            "Test" => Ok(Box::new(Kept { frames: kept.clone(), delay })),
            other => Err(format!("{other} can't be opened here")),
        }
    });
    let senders = Senders::new(&device, &queue, open);
    Rig { mapper: Mapper::new(device.clone(), queue.clone()), device, queue, engine, senders, frames }
}

impl Rig {
    /// One loop turn as the render thread runs it: hand on what was read back, map and grab.
    fn turn(&mut self, setup: &Setup) {
        self.senders.take_finished();
        let mut encoder = self.device.create_command_encoder(&Default::default());
        self.senders.encode(&mut encoder, &mut self.mapper, setup, self.engine.composition(), &[], &[], Instant::now());
        engine::submit(&self.queue, [encoder.finish()]);
        let _ = self.device.poll(wgpu::PollType::Poll);
    }

    /// Turns until the sink has taken `frames` frames in all, or 10 s.
    fn until(&mut self, setup: &Setup, frames: usize) {
        let started = Instant::now();
        while engine::lock(&self.frames).len() < frames && started.elapsed() < Duration::from_secs(10) {
            self.turn(setup);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The Send screen's status (screen 1 of `sending`).
    fn status(&self) -> Arc<SendStatus> {
        self.senders.outs[1].as_ref().unwrap().status.clone()
    }
}

fn sending(kind: &str, size: (u32, u32)) -> Setup {
    let window = Screen::new("Projector");
    let send = Screen { send: Some(SendTo::new(kind, size)), ..Screen::new("Stream") };
    Setup { screens: vec![window, send], ..Setup::default() }
}

/// Needs a GPU. A Send screen's frames reach its sink at its own size, mapped like a window's
/// (the white composition comes out white); a window screen sends nothing.
#[test]
fn a_send_screens_frames_arrive_at_its_size() {
    let mut rig = rig(Duration::ZERO);
    let setup = sending("Test", (40, 24));
    rig.until(&setup, 3);
    let frames = engine::lock(&rig.frames).clone();
    assert!(frames.len() >= 3, "{} frames", frames.len());
    assert!(frames.iter().all(|(size, pixel)| *size == (40, 24) && pixel[0] > 250 && pixel[3] == 255), "{frames:?}");
    assert_eq!(rig.senders.problems(), vec![None, Some(None)]);
    let sent = rig.senders.take_sent();
    assert!(sent[0].is_none() && sent[1].is_some_and(|sent| sent >= 3), "{sent:?}");
    // a new size: frames at it from the same thread
    let status = rig.status();
    let resized = sending("Test", (32, 16));
    let had = engine::lock(&rig.frames).len();
    rig.until(&resized, had + 3);
    assert_eq!(engine::lock(&rig.frames).last().unwrap().0, (32, 16));
    assert!(Arc::ptr_eq(&status, &rig.status()), "a size change keeps the sender");
}

/// Needs a GPU. A sink far slower than the frames never holds the loop up: frames it has no
/// room for are dropped, and each turn returns at once.
#[test]
fn a_slow_sink_never_holds_up_the_render_thread() {
    let mut rig = rig(Duration::from_millis(300));
    let setup = sending("Test", (40, 24));
    let started = Instant::now();
    for _ in 0..60 {
        rig.turn(&setup);
    }
    assert!(started.elapsed() < Duration::from_secs(3), "60 turns took {:?}", started.elapsed());
    let out = rig.senders.outs[1].as_ref().unwrap();
    assert!(engine::lock(&out.wants).dropped > 0, "frames past the waiting room are dropped");
}

/// Needs a GPU. A kind that can't be opened says why and is not drawn; a size change starts the
/// screen's sender again at the new size.
#[test]
fn a_kind_that_cant_send_says_why_and_draws_nothing() {
    let mut rig = rig(Duration::ZERO);
    let setup = sending("Spout", (40, 24));
    rig.turn(&setup);
    let started = Instant::now();
    while rig.senders.problems()[1] == Some(None) && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(rig.senders.problems()[1], Some(Some("Spout can't be opened here".into())));
    let status = rig.status();
    assert!(status.ended.load(Ordering::Acquire) && !status.taking(), "not drawn");
    // another kind starts a sender of its own
    rig.until(&sending("Test", (32, 16)), 1);
    assert_eq!(engine::lock(&rig.frames)[0].0, (32, 16));
}

/// Needs a GPU. A sink that panics after sending ends its thread, says so, and is drawn no more.
#[test]
fn a_sink_that_panics_says_so_and_is_drawn_no_more() {
    struct Panics(u32);
    impl FrameSink for Panics {
        fn send(&mut self, _: &Grab) -> Result<(), String> {
            self.0 += 1;
            assert!(self.0 < 3, "a sink gone wrong");
            Ok(())
        }
    }
    let mut rig = rig(Duration::ZERO);
    rig.senders.open = Arc::new(|_: &str, _: &str| -> Result<Box<dyn FrameSink>, String> { Ok(Box::new(Panics(0))) });
    let setup = sending("Test", (40, 24));
    let started = Instant::now();
    while !rig.senders.outs.get(1).and_then(Option::as_ref).is_some_and(|out| out.status.ended.load(Ordering::Acquire))
        && started.elapsed() < Duration::from_secs(10)
    {
        rig.turn(&setup);
        std::thread::sleep(Duration::from_millis(5));
    }
    let status = rig.status();
    assert!(!status.taking());
    assert_eq!(*engine::lock(&status.problem), Some("The Test sender stopped (crash.log has why)".into()));
}

/// A setup with a Send screen of a kind this version doesn't know loads, keeps it and saves it
/// again; a setup without one writes no `send` key.
#[test]
fn a_setup_with_an_unknown_kind_loads_and_saves_again() {
    let mut setup = sending("Holo", (1920, 1080));
    setup.screens[1].send.as_mut().unwrap().width = 99_999; // a hand-edited file
    let written = serde_json::to_string(&setup).unwrap();
    let mut read: Setup = serde_json::from_str(&written).unwrap();
    read.mend();
    assert_eq!(read.screens[1].send, Some(SendTo { kind: "Holo".into(), width: 8192, height: 1080 }));
    assert!(read.screens[1].windowless() && !read.screens[0].windowless());
    assert_eq!(serde_json::from_str::<Setup>(&serde_json::to_string(&read).unwrap()).unwrap(), read);
    assert!(open("Holo", "x").is_err());
    let plain = Setup { screens: vec![Screen::new("Projector")], ..Setup::default() };
    assert!(!serde_json::to_string(&plain).unwrap().contains("\"send\""));
}

/// Needs a GPU with Direct3D 11. Through the app's own opener a Spout screen opens, takes the
/// mapped frames and reports no problem (`send::spout`'s tests read them back as a receiver).
#[cfg(target_os = "windows")]
#[test]
fn a_spout_screen_sends_through_the_apps_opener() {
    let mut rig = rig(Duration::ZERO);
    rig.senders.open = Arc::new(open);
    let mut setup = sending("Spout", (40, 24));
    setup.screens[1].name = format!("Fraktvlizer send test {}", std::process::id());
    let started = Instant::now();
    while rig.senders.outs.get(1).and_then(Option::as_ref).is_none_or(|out| out.status.sent.load(Ordering::Acquire) < 3)
        && started.elapsed() < Duration::from_secs(10)
    {
        rig.turn(&setup);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(rig.senders.problems(), vec![None, Some(None)]);
    assert!(rig.status().sent.load(Ordering::Acquire) >= 3);
}
