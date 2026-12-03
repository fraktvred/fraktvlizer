//! The "dmx" thread: keeps the last sampled frames and, at each bridge's own rate, sends the newest
//! one at least the bridge's offset old, through the last stage.
use super::*;

/// A frame older than this is no longer the picture: the render thread has stopped sampling (no
/// lights, a stalled GPU), so the lights go dark rather than hold a stale look.
const STALE: Duration = Duration::from_secs(1);
/// The longest the thread waits for a frame between sends, so a rate or setup change takes hold.
const NAP: Duration = Duration::from_millis(5);

/// One bridge's state between sends.
struct Sending {
    due: Instant,
    last: Instant,
    values: Values,
    flashes: Vec<Flash>,
    /// What went out last, so a send without a fresh frame (or the dark one at closing) leaves pan,
    /// tilt and the rest where they were instead of swinging home.
    sent: Vec<(u16, [u8; 512])>,
    fog: FogClock,
}

pub(super) fn run(receiver: Receiver<Sampled>, newest: Newest, mut sink: Sink) {
    let started = Instant::now();
    let mut queue: std::collections::VecDeque<Sampled> = std::collections::VecDeque::new();
    let mut bridges: Vec<Sending> = Vec::new();
    let mut seen: Option<Arc<Setup>> = None;
    loop {
        match receiver.recv_timeout(NAP) {
            Ok(sampled) => queue.push_back(sampled),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        while let Ok(sampled) = receiver.try_recv() {
            queue.push_back(sampled);
        }
        let now = Instant::now();
        let kept = STALE + Duration::from_millis(crate::MOST_OFFSET as u64);
        // by age only: a count would hold less than `MOST_OFFSET` at a high frame rate (32 frames are
        // 133 ms at 240 fps), and every send would then find no frame old enough and go dark
        while queue.front().is_some_and(|f| now - f.at > kept) {
            queue.pop_front();
        }
        let ending = ENDING.load(Ordering::Acquire);
        // a panicking UI thread may still hold the setup's lock: the dark frame at a crash takes the
        // setup this thread saw last rather than wait for it
        let setup = match (ending, newest.setup.try_lock()) {
            (_, Ok(setup)) => setup.clone(),
            (_, Err(std::sync::TryLockError::Poisoned(poisoned))) => poisoned.into_inner().clone(),
            (0, Err(std::sync::TryLockError::WouldBlock)) => engine::lock(&newest.setup).clone(),
            (_, Err(std::sync::TryLockError::WouldBlock)) => seen.clone().unwrap_or_default(),
        };
        seen = Some(setup.clone());
        let rig = &setup.rig;
        if ending != 0 {
            let last: Vec<&[(u16, [u8; 512])]> = bridges.iter().map(|b| b.sent.as_slice()).collect();
            send_dark(rig, ending == DYING, &last, &mut sink);
            ENDED_DARK.store(true, Ordering::Release);
            return;
        }
        let (master, blackout) = {
            let show = engine::lock(&newest.show);
            (show.master.lights, show.master.blackout)
        };
        let live = *engine::lock(&newest.live);
        let mapped = engine::lock(&newest.held).clone();
        let pads = engine::lock(&newest.pads).clone();
        bridges.resize_with(rig.bridges.len(), || Sending {
            due: now,
            last: now,
            values: Values::default(),
            flashes: Vec::new(),
            sent: Vec::new(),
            fog: FogClock::default(),
        });
        let mut fog_held = Vec::new();
        for (index, bridge) in rig.bridges.iter().enumerate() {
            let sending = &mut bridges[index];
            if now < sending.due {
                continue;
            }
            let rate = bridge.rate.clamp(*crate::RATES.start(), *crate::RATES.end());
            sending.due = (sending.due + Duration::from_secs_f32(1.0 / rate)).max(now);
            let held = Duration::from_secs_f32(bridge.offset_ms.max(0.0) / 1000.0);
            let frame = queue.iter().rev().find(|f| now.duration_since(f.at) >= held).filter(|f| now.duration_since(f.at) <= STALE + held);
            let dt = now.duration_since(sending.last).as_secs_f32();
            sending.last = now;
            // the frame's own rig lays out its values, so cells and lights always match
            let (laid_out, mut universes, beat) = match frame {
                Some(frame) => {
                    // the pads on the frame's own beat, so they ride the offset with the picture
                    let layer = pad_layer(&frame.setup.rig, &pads, frame.signals.beat, frame.signals.kick_ago);
                    let input =
                        Frame { colours: &frame.colours, shapes: &frame.shapes, signals: frame.signals, held: &mapped, pads: &layer };
                    (&frame.setup.rig, universes(&frame.setup.rig, input, &mut sending.values, dt), Some(frame.signals.beat))
                }
                None => {
                    // no picture and no signals (no beat either, so no pads): dark, and movers stay where the
                    // last frame left them
                    let mut dark = universes(rig, Frame { held: &mapped, ..Frame::default() }, &mut sending.values, dt);
                    keep_still(rig, &sending.sent, &mut dark);
                    (rig, dark, None)
                }
            };
            let stage = Stage {
                live,
                master,
                blackout,
                now: now.duration_since(started).as_secs_f64(),
                cap: bridge.strobe_cap,
                flashes: &mut sending.flashes,
            };
            last_stage(laid_out, &mut universes, stage);
            if let Some(beat) = beat {
                scale_lights(laid_out, &mut universes, &pad_scales(laid_out, &pads, beat));
            }
            fog_held.extend(cut_fog(laid_out, &mut universes, &mut sending.fog, dt, bridge.fog_max_seconds));
            if let Ok(mut sent) = newest.sent.try_lock() {
                sent.keep(&universes);
                sent.fog_held.clone_from(&fog_held);
            }
            sending.sent.clone_from(&universes);
            sink(bridge, &ports(bridge, universes));
        }
    }
}

/// Universes by number into (port, channels) for one bridge, leaving out those it does not send.
fn ports(bridge: &Bridge, universes: Vec<(u16, [u8; 512])>) -> Vec<(u16, [u8; 512])> {
    universes
        .into_iter()
        .filter_map(|(number, channels)| Some((bridge.universes.iter().find(|u| u.number == number)?.port, channels)))
        .collect()
}

/// The last frame: dark on every bridge whose `OnClose` asks for it, or on all of them when dying.
/// The light channels at zero; pan, tilt and the rest where each bridge last sent them (`last`, by
/// bridge), so a mover never swings as the app goes.
fn send_dark(rig: &Rig, dying: bool, last: &[&[(u16, [u8; 512])]], sink: &mut Sink) {
    for (index, bridge) in rig.bridges.iter().enumerate().filter(|(_, b)| dying || b.on_close == crate::OnClose::SendDark) {
        let mut universes = universes(rig, Frame::default(), &mut Values::default(), 0.0);
        keep_still(rig, last.get(index).copied().unwrap_or_default(), &mut universes);
        let stage = Stage {
            live: LightsLive { dark: true, ..LightsLive::default() },
            master: 0.0,
            blackout: true,
            now: 0.0,
            cap: 3.0,
            flashes: &mut Vec::new(),
        };
        last_stage(rig, &mut universes, stage);
        sink(bridge, &ports(bridge, universes));
    }
}
