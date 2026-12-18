//! The render thread's loop (`render_loop`): its state between turns (`RenderLoop`) and one method per phase.

use super::*;

/// A surface at `size`, or at the largest the GPU can draw to: a window bigger than that (a size
/// reported in passing, a window stretched over displays) gets a surface stretched over the window,
/// rather than a configure that panics.
fn fit((width, height): (u32, u32), largest: u32) -> (u32, u32) {
    (width.clamp(1, largest), height.clamp(1, largest))
}

/// An output window's surface, configured. One the GPU can't draw to (the app chose its GPU before
/// any window existed; on a machine with two it may be one a window's display can't show) is a
/// target with `trouble` that never draws, so window *i* still shows screen *i* and the others play on.
pub(super) fn new_target<S: Surface>(
    (adapter, device, largest, hdr): (&wgpu::Adapter, &wgpu::Device, u32, bool),
    surface: S,
    size: (u32, u32),
    paces: bool,
    unsynced: bool,
) -> Target<S> {
    let (width, height) = fit(size, largest);
    let supported = surface.supported(adapter);
    let mut config = surface.default_config(adapter, width, height).unwrap_or(wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format: wgpu::TextureFormat::Bgra8Unorm,
        color_space: wgpu::SurfaceColorSpace::Auto,
        width,
        height,
        present_mode: wgpu::PresentMode::Fifo,
        desired_maximum_frame_latency: 2,
        alpha_mode: wgpu::CompositeAlphaMode::Auto,
        view_formats: Vec::new(),
    });
    // Presenting to the first window waits for its display and so paces the loop. The others must
    // not wait too, or every extra display would slow all of them down.
    // shortcut: screens after the first can tear where the system allows it; give each window its own thread if that shows
    config.present_mode = present_mode(paces, unsynced);
    let mut target = Target { surface, config, configured: None, hdr: false, trouble: None, configuring: Duration::ZERO };
    target.pick_format(adapter, hdr);
    if supported {
        target.configure(device);
    } else {
        engine::trail::warn("the GPU the app chose cannot draw to an output window: it stays empty, the others play on");
        target.trouble = Some(("the GPU the app chose can't draw to its window (Settings › Output › GPU)".into(), Instant::now()));
    }
    target
}

/// What one turn of the render loop reads at its start (`RenderLoop::read`): snapshots of the show,
/// the setup and the editing, the time, the signals and the cap's period.
struct Frame {
    snapshot: Arc<Show>,
    mapping: Arc<Setup>,
    edited: Editing,
    now: Instant,
    signals: Signals,
    period: f32,
}

/// The render thread's state from one turn of its loop to the next. Each turn runs the phases the
/// slow-frames log names, one method each (`render_loop`).
struct RenderLoop {
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    largest: u32,
    changes: Receiver<Change>,
    show: SharedShow,
    setup: SharedSetup,
    editing: SharedEditing,
    hdr: Arc<AtomicBool>,
    capture: SharedCapture,
    preview: Preview,
    preview_ready: Arc<Mutex<PreviewReady>>,
    signals: SignalSource,
    targets: Vec<Target>,
    pipelines: engine::Pipelines,
    engine: Engine,
    /// The last thumbnail batch's GPU milliseconds and the batches drawn since this thread last took them.
    batch_time: Arc<Mutex<(f32, u32)>>,
    looks: SyncSender<(Vec<Clip>, Vec<engine::Object>)>,
    batches: SyncSender<Batch>,
    /// The program monitor's texture, which the UI shows.
    program: Option<(wgpu::Texture, wgpu::TextureView)>,
    knocked: Instant,
    mapper: Mapper,
    grabber: capture::Grabber,
    /// Capture's stills drawn larger than the composition, by an engine of their own.
    sharp: capture::Sharp,
    /// The signals of the last composition made: a sharp still asked during Freeze draws with them.
    drawn_signals: engine::Signals,
    /// The Send screens' pictures, readbacks and send threads (`send.rs`).
    senders: crate::send::Senders,
    /// The DMX lights' sampler and the way to their sender (`dmx`).
    sampler: dmx::Sampler,
    lights: dmx::SharedLights,
    /// This thread's compositions the GPU has not finished, oldest first, each a done report of its own.
    /// Not a counter: wgpu-core 30 drops the done reports it collected when a surface configure loses its race
    /// (`surface_race`), which stuck a counter higher for good (2026-11-17: it read 3 behind while one was, and the
    /// output made 0-2 compositions a second). Submissions finish in order, so one reported done finishes every one
    /// before it (`still_in_flight`). A lost report is asked for again by the newest `Done` while held back (`throttle`, `completion::REARM`):
    /// a resize that dropped all of them froze the output for good before that (2026-11-17).
    in_flight: std::collections::VecDeque<Done>,
    /// The most compositions in flight the throttle saw since `counted`; for `STATUS_FILE`.
    most_in_flight: usize,
    /// GPU milliseconds per output frame summed since `counted`, over `timed_frames` frames.
    frame_ms: f32,
    timed_frames: u32,
    /// Generator time: advances with the master speed, so changing speed never makes the picture
    /// jump. Kept in 64 bits and started over whenever nothing draws: the shaders get 32, in which
    /// a second is cut into steps of 2 ms after four and a half hours, 4 ms after nine.
    time: f64,
    /// Whether nothing drew in the last frame: the moment the output goes dark is when time starts
    /// over, where no picture can jump; it runs on from there, for the thumbnails.
    dark: bool,
    /// Whether the last composition made was blacked out, and whether Freeze holds the one before
    /// (`freeze_holds`).
    drew_black: bool,
    holding: bool,
    last: Instant,
    /// When the frame-rate cap lets the next new composition be made (`frame_due`).
    next_frame: Instant,
    /// The setup with its identify number on, for the screen Identify is held on, and the setup it was made from.
    identifying: Option<(Arc<Setup>, Setup)>,
    last_preview: Instant,
    last_program: Instant,
    /// `Wanted::slow` as last read: it is read only when something is due, so getting the focus
    /// back takes effect within one slow interval.
    slow: bool,
    /// `Wanted::preview_rate` and `Wanted::unsynced` as last read, with `slow`.
    preview_rate: f32,
    unsynced: bool,
    /// The first window's refresh interval, measured while its vsync paces the loop.
    last_tick: Instant,
    interval: f32,
    paced: bool,
    /// New compositions presented per window, and made, since `counted`; windows that were covered.
    presented: Vec<u32>,
    /// Each window's presents and the gaps between them since `counted` (`Gaps`), for `STATUS_FILE`.
    present_gaps: Vec<crate::Gaps>,
    counted: Instant,
    rendered: u32,
    covered: Vec<bool>,
    /// Loops of this thread since `counted`, and those the GPU being behind held back; for `STATUS_FILE`.
    loops: u32,
    held: u32,
    /// What `Previews::hdr` last said.
    shown_hdr: Vec<bool>,
    /// FRAKTVLIZER_SLOW_FRAMES: each loop slower than 50 ms, by phase, appended to `SLOW_FRAMES_FILE`.
    slow_log: bool,
    loop_start: Instant,
    phases: Vec<(&'static str, Instant)>,
    slow_layers: String,
    /// Each window's next frame and configure in this turn's "surfaces+map" (2026-12-05: two
    /// 1 s stalls there stopped every output, and the phase alone could not say which window or call).
    slow_windows: String,
}

pub(crate) fn render_loop(
    gpu: Gpu,
    changes: Receiver<Change>,
    show: SharedShow,
    (setup, editing, hdr, capture, lights): (SharedSetup, SharedEditing, Arc<AtomicBool>, SharedCapture, dmx::SharedLights),
    preview: Preview,
    preview_ready: Arc<Mutex<PreviewReady>>,
    signals: SignalSource,
) {
    let Ok(Change::Open(first, first_size)) = changes.recv() else { return };
    engine::trail::note(format!("output window 1 opened at {}×{}", first_size.0, first_size.1));
    let Gpu { adapter, device, queue, .. } = gpu;
    let largest = device.limits().max_texture_dimension_2d;
    let set_up_from = Instant::now();
    let targets = vec![new_target((&adapter, &device, largest, hdr.load(Ordering::Relaxed)), first, first_size, true, false)];

    let first = engine::lock(&show).clone();
    // built on a worker thread and shared by both engines: this thread never compiles a shader
    let pipelines = engine::Pipelines::in_background(&device);
    let mut engine = Engine::with_pipelines(device.clone(), queue.clone(), first.width, first.height, pipelines.clone());
    let batch_time = Arc::new(Mutex::new((0.0, 0)));
    let looks = looks_thread(device.clone(), queue.clone(), pipelines.clone(), preview.clone());
    let batches =
        picture_thread(device.clone(), queue.clone(), pipelines.clone(), preview.clone(), preview_ready.clone(), batch_time.clone());
    let mut mapper = Mapper::new(device.clone(), queue.clone());
    let grabber = capture::Grabber::new(&device, &queue);
    let sharp = capture::Sharp::new(&device, &queue, pipelines.clone());
    let senders = crate::send::Senders::new(&device, &queue, Arc::new(crate::send::open));
    let sampler = dmx::Sampler::new(&device, &queue);
    // GPU timings for the status bar; timestamp queries cost the GPU next to nothing
    engine.time_passes();
    mapper.time_passes();
    let mut state = RenderLoop {
        adapter,
        device,
        queue,
        largest,
        changes,
        show,
        setup,
        editing,
        hdr,
        capture,
        preview,
        preview_ready,
        signals,
        targets,
        pipelines,
        engine,
        batch_time,
        looks,
        batches,
        program: None,
        knocked: Instant::now(),
        mapper,
        grabber,
        sharp,
        drawn_signals: engine::Signals::default(),
        senders,
        sampler,
        lights,
        in_flight: std::collections::VecDeque::new(),
        most_in_flight: 0,
        frame_ms: 0.0,
        timed_frames: 0,
        time: 0.0,
        dark: false,
        drew_black: false,
        holding: false,
        last: Instant::now(),
        next_frame: Instant::now(),
        identifying: None,
        last_preview: Instant::now(),
        last_program: Instant::now(),
        slow: false,
        preview_rate: PREVIEW_RATE,
        unsynced: false,
        last_tick: Instant::now(),
        interval: 1.0 / 60.0,
        paced: false,
        presented: Vec::new(),
        present_gaps: Vec::new(),
        counted: Instant::now(),
        rendered: 0,
        covered: Vec::new(),
        loops: 0,
        held: 0,
        shown_hdr: Vec::new(),
        slow_log: std::env::var_os("FRAKTVLIZER_SLOW_FRAMES").is_some(),
        // the first turn counts from the set-up's start, so a slow one is timed too
        loop_start: set_up_from,
        phases: vec![("set up", Instant::now())],
        slow_layers: String::new(),
        slow_windows: String::new(),
    };
    loop {
        state.log_slow_frame();
        // the watchdog warns when this stops (`STUCK`)
        engine::worker::beat();
        state.take_changes();
        let frame = state.read();
        let fresh = state.throttle(&frame);
        if fresh {
            state.mark("wait");
            state.encode(&frame);
            state.mark("encode");
        }
        let (encoder, frames) = state.map(&frame, fresh);
        state.mark("surfaces+map");
        state.submit(encoder, fresh, !frames.is_empty());
        state.mark("submit");
        state.present(frames, fresh);
        state.mark("present");
        state.sleep(&frame, fresh);
        state.mark("sleep");
        state.count(&frame, fresh);
        state.previews(frame, fresh);
    }
}

impl RenderLoop {
    /// Notes when a phase of this turn ended, for the slow-frames log and a stuck turn's warning.
    fn mark(&mut self, phase: &'static str) {
        self.phases.push((phase, Instant::now()));
    }

    /// The last turn, if it took over 50 ms, by phase into `SLOW_FRAMES_FILE`; then starts timing this one.
    /// A turn the watchdog warned about (`STUCK`) goes to `crash.log` by phase whatever the setting: the
    /// stall at start (2026-11-21 to 12-05, seven times, never reproduced by hand) said only that it stalled.
    fn log_slow_frame(&mut self) {
        let took = self.loop_start.elapsed();
        let stuck = took >= crate::STUCK;
        if stuck || (self.slow_log && took > Duration::from_millis(50)) {
            let mut from = self.loop_start;
            let parts: Vec<String> = (self.phases.iter())
                .map(|(name, at)| {
                    let part = format!("{name} {:.1}", (*at - from).as_secs_f32() * 1000.0);
                    from = *at;
                    part
                })
                .collect();
            if stuck {
                engine::trail::warn(format!(
                    "the render thread's turn took {:.1} s, in ms: {} | rest {:.1}",
                    took.as_secs_f32(),
                    parts.join(", "),
                    from.elapsed().as_secs_f32() * 1000.0
                ));
            }
            let line = format!(
                "{} ms {:.1}: {} | rest {:.1} | gpu {:.1} | windows{} | {}\n",
                RENDER_CLOCK.elapsed().as_millis(),
                took.as_secs_f32() * 1000.0,
                parts.join(", "),
                from.elapsed().as_secs_f32() * 1000.0,
                self.engine.gpu_time(),
                self.slow_windows,
                self.slow_layers,
            );
            use std::io::Write;
            if self.slow_log
                && let Ok(mut file) =
                    std::fs::OpenOptions::new().create(true).append(true).open(std::env::temp_dir().join(SLOW_FRAMES_FILE))
            {
                let _ = file.write_all(line.as_bytes());
            }
        }
        self.loop_start = Instant::now();
        self.phases.clear();
    }

    /// Output windows opened, closed or resized by the window thread.
    fn take_changes(&mut self) {
        for change in self.changes.try_iter() {
            match change {
                Change::Open(surface, size) => {
                    engine::trail::note(format!("output window {} opened at {}×{}", self.targets.len() + 1, size.0, size.1));
                    let gpu = (&self.adapter, &self.device, self.largest, self.hdr.load(Ordering::Relaxed));
                    self.targets.push(new_target(gpu, surface, size, false, self.unsynced))
                }
                Change::Close => {
                    engine::trail::note(format!("output window {} closed", self.targets.len()));
                    self.targets.pop();
                }
                Change::Resized(index, (width, height)) => {
                    engine::trail::note(format!("output window {} resized to {width}×{height}", index + 1));
                    if let Some(target) = self.targets.get_mut(index).filter(|_| width > 0 && height > 0) {
                        (target.config.width, target.config.height) = fit((width, height), self.largest);
                        target.configure(&self.device);
                    }
                }
            }
        }
    }

    /// The phase "locks": snapshots of the show, the setup and the editing, the signals.
    fn read(&mut self) -> Frame {
        // snapshots: a pointer to each, not a copy, since the UI puts a new one in rather than changing it
        let snapshot = engine::lock(&self.show).clone();
        let mapping = engine::lock(&self.setup).clone();
        let edited = engine::lock(&self.editing).clone();
        let now = Instant::now();
        if self.slow_log {
            self.phases.push(("locks", now));
            self.slow_layers = (snapshot.layers.iter())
                .filter_map(|layer| {
                    let clip = layer.live()?;
                    let effects: Vec<&str> = clip.effects.iter().map(|effect| effect.kind.as_str()).collect();
                    Some(format!("{}{} [{}]", if layer.fade.is_some() { "FADING " } else { "" }, clip.generator, effects.join(" ")))
                })
                .collect::<Vec<_>>()
                .join("; ");
        }
        if self.paced {
            self.interval += ((now - self.last_tick).as_secs_f32().min(0.1) - self.interval) * 0.1;
        }
        self.last_tick = now;
        // once a frame: it locks the tempo and reads every audio level
        let signals = (self.signals)();
        let period = 1.0 / snapshot.fps.clamp(1, 240) as f32;
        Frame { snapshot, mapping, edited, now, signals, period }
    }

    /// Whether this turn makes a new composition: when the cap lets it and the GPU is not behind.
    fn throttle(&mut self, frame: &Frame) -> bool {
        // No new composition while the GPU is `MOST_IN_FLIGHT` behind. Without a window's vsync to
        // wait on (none open, covered, unsynced) only a sleep paced this loop, so a composition costing
        // more than a frame queued up on the GPU, and the control window's frames behind it (user,
        // 2026-11-17: Oil paint over a Tunnel wrap in a patch froze the whole app for 40 s). Now the
        // frame rate drops instead. `Poll` never waits, so it holds no lock `present` needs.
        // The older reports only check: the newest alone asks again when its report was lost or is late
        // (`Done::is_done`), and only while held back, since its report comes once all work so far is
        // done and so finishes every one before it. Each asking again registers a callback with wgpu,
        // which drops them by the handful during a drag-resize.
        if still_in_flight(&mut self.in_flight, |done| done.answered()) >= MOST_IN_FLIGHT {
            if let Some(newest) = self.in_flight.back_mut() {
                newest.is_done();
            }
            let _ = self.device.poll(wgpu::PollType::Poll);
        }
        let pending = still_in_flight(&mut self.in_flight, |done| done.answered());
        self.most_in_flight = self.most_in_flight.max(pending);
        let behind = pending >= MOST_IN_FLIGHT;
        self.loops += 1;
        self.held += u32::from(behind);
        !behind && frame_due(frame.now, &mut self.next_frame, frame.period, self.paced.then_some(self.interval))
    }

    /// The phase "encode": the new composition, and every part a slice shows on its own.
    fn encode(&mut self, frame: &Frame) {
        let snapshot = &frame.snapshot;
        // Freeze: the composition texture keeps its last picture, which every screen, Send, Capture
        // and the lights go on reading as fresh. shortcut: master opacity, the strobe and composition
        // effects don't act on the held picture; hold a copy before the master dim if that matters.
        self.holding = freeze_holds(snapshot.master.freeze, snapshot.master.blackout, self.drew_black);
        if self.holding {
            // time stands with the picture, so letting go goes on from it
            self.last = frame.now;
            // a sharp still of the held moment: its time and signals, the memory effects only near it
            // (they fill over `WARM` copies of one moment, not the frames that led to it)
            self.sharp.draw(&self.capture, snapshot, self.time as f32, &self.drawn_signals, self.largest);
            return;
        }
        self.drew_black = snapshot.master.blackout;
        let nothing = snapshot.layers.iter().all(|layer| layer.live().is_none() && layer.fade.is_none());
        if nothing && !self.dark {
            self.time = 0.0;
        }
        self.dark = nothing;
        self.time += (frame.now - self.last).as_secs_f64() * snapshot.master.speed as f64;
        let time = self.time as f32;
        self.last = frame.now;
        // a layer or group a slice shows on its own is drawn in the same pass, into a texture of its own
        let parts: Vec<engine::Part> = (frame.mapping.screens.iter())
            .flat_map(|screen| &screen.slices)
            .filter(|slice| !slice.hidden)
            .filter_map(|slice| slice.source.part())
            .collect();
        self.engine.encode_with_parts(snapshot, time, &frame.signals, &parts);
        self.rendered += 1;
        self.drawn_signals = frame.signals;
        self.sharp.draw(&self.capture, snapshot, time, &frame.signals, self.largest);
    }

    /// The phase "surfaces+map": Capture's grabs and every screen's mapping, encoded behind the
    /// composition into one submission, and the window frames they draw into.
    fn map(&mut self, frame: &Frame, fresh: bool) -> (wgpu::CommandEncoder, Vec<(usize, wgpu::SurfaceTexture)>) {
        let (snapshot, mapping) = (&frame.snapshot, &frame.mapping);
        let mut encoder = self.engine.take_encoder();
        // Sync flash: the composition white on each beat, before anything reads it, so the lights'
        // flash travels the picture's own path and the offset tunes the whole lag
        // (never over a held picture, which nothing would draw again)
        if fresh
            && !self.holding
            && crate::dmx::SYNC_FLASH.load(Ordering::Relaxed)
            && frame.signals.beat.rem_euclid(1.0) < crate::dmx::FLASH_SHARE
        {
            let _ = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("sync flash"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: self.engine.composition(),
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::WHITE), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
        }
        // Capture's grabs of the new composition, in the same submission; finished ones go on first
        self.grabber.take_finished(&self.capture);
        self.sharp.take_finished();
        if fresh {
            self.grabber.encode(&mut encoder, self.engine.composition(), (snapshot.width, snapshot.height), &self.capture, frame.now);
        }
        // the lights' cells, read back like the grabs; only once the UI has started the lights
        self.sampler.take_finished(&self.lights);
        if fresh && !mapping.rig.fixtures.is_empty() && engine::lock(&self.lights).is_some() {
            let shapes = crate::light::fixture_lights(snapshot, &mapping.rig, &frame.signals);
            self.sampler.encode(&mut encoder, self.engine.composition(), (mapping, shapes, frame.signals), frame.now);
        }
        let sources: Vec<(SliceSource, &wgpu::TextureView)> = (mapping.screens.iter())
            .flat_map(|screen| &screen.slices)
            .filter_map(|slice| Some((slice.source, self.engine.part(slice.source.part()?)?)))
            .collect();
        let lit = lights(snapshot, mapping, &frame.signals);
        self.paced = false;
        self.presented.resize(self.targets.len(), 0);
        self.present_gaps.resize(self.targets.len(), crate::Gaps::default());
        self.covered.resize(self.targets.len(), false);
        // the Send screens, mapped into their own pictures and read back for their send threads
        self.senders.take_finished();
        if fresh {
            self.senders.encode(&mut encoder, &mut self.mapper, mapping, self.engine.composition(), &sources, &lit, frame.now);
        }
        // HDR turned on or off in Settings: each window picks its format again
        let want_hdr = self.hdr.load(Ordering::Relaxed);
        for target in self.targets.iter_mut().filter(|target| target.hdr != want_hdr) {
            target.pick_format(&self.adapter, want_hdr);
            target.configure(&self.device);
        }
        let drawing_hdr: Vec<bool> = self.targets.iter().map(|target| target.config.format == wgpu::TextureFormat::Rgba16Float).collect();
        if drawing_hdr != self.shown_hdr {
            self.shown_hdr = drawing_hdr.clone();
            engine::lock(&self.preview).hdr = drawing_hdr;
        }
        let mut frames = Vec::new();
        self.slow_windows.clear();
        for (index, target) in self.targets.iter_mut().enumerate() {
            // shortcut: a screen that is off leaves the loop without vsync pacing when it is the first one, so the others fall back to the
            // sleep and its judder; make the first shown window the vsync one if that matters
            // a Send screen's window is hidden too: its picture went to its sender above
            let screen = mapping.screens.get(index);
            // off or hidden, its time away is no gap in its presents
            if screen.is_some_and(|screen| screen.windowless() || screen.off)
                && let Some(gaps) = self.present_gaps.get_mut(index)
            {
                gaps.pause();
            }
            if screen.is_some_and(Screen::windowless) {
                continue;
            }
            let asked = Instant::now();
            let acquired = target.frame(&self.device);
            if self.slow_log {
                use std::fmt::Write as _;
                // every configure since the last turn's is counted in: a resize's (phase "locks") and the HDR re-format's above
                let configure = std::mem::take(&mut target.configuring);
                let next_frame = asked.elapsed().saturating_sub(configure);
                let got = match acquired {
                    Acquired::Frame(_) => "frame",
                    Acquired::Covered => "covered",
                    Acquired::Stale | Acquired::Skip => "none",
                };
                let ms = |time: Duration| time.as_secs_f32() * 1000.0;
                let _ = write!(self.slow_windows, " {index}: next {:.1} configure {:.1} {got};", ms(next_frame), ms(configure));
            }
            match acquired {
                Acquired::Frame((texture, size, format)) => {
                    let view = texture.texture.create_view(&Default::default());
                    // copied only when the setup changes, not every frame Identify is held
                    let identified = if frame.edited.identify == Some(index) && !mapping.identify {
                        if !self.identifying.as_ref().is_some_and(|(of, _)| Arc::ptr_eq(of, mapping)) {
                            self.identifying = Some((mapping.clone(), Setup { identify: true, ..(**mapping).clone() }));
                        }
                        self.identifying.as_ref().map(|(_, setup)| setup)
                    } else {
                        None
                    };
                    self.mapper.encode(
                        &mut encoder,
                        identified.unwrap_or(mapping),
                        index,
                        self.engine.composition(),
                        &sources,
                        lit.get(index).map_or(&[][..], Vec::as_slice),
                        &view,
                        format,
                        size,
                        &overlay(mapping, &frame.edited, index, size),
                    );
                    frames.push((index, texture));
                }
                Acquired::Covered => {
                    self.covered[index] = true;
                    if let Some(gaps) = self.present_gaps.get_mut(index) {
                        gaps.pause();
                    }
                }
                Acquired::Stale | Acquired::Skip => {}
            }
        }
        (encoder, frames)
    }

    /// The phase "submit": the composition and the mappings in one submission. The reads encoded into it
    /// (timings, Capture's, the Send screens', the lights') are mapped by the submit itself (`engine::completion`).
    fn submit(&mut self, encoder: wgpu::CommandEncoder, fresh: bool, framed: bool) {
        // nothing drawn and no window to show it (all off or covered): nothing to send
        if fresh || framed {
            self.engine.submit_encoder(encoder);
            if fresh {
                self.in_flight.push_back(Done::after(&self.queue));
            }
        }
    }

    /// The phase "present": each window's frame shown.
    fn present(&mut self, frames: Vec<(usize, wgpu::SurfaceTexture)>, fresh: bool) {
        for (index, texture) in frames {
            self.queue.present(texture); // the first window's waits for its display's refresh
            // unsynced, nothing waited: the sleep below holds the frame-rate cap
            self.paced |= index == 0 && !self.unsynced;
            self.presented[index] += u32::from(fresh);
            // a window held back at presenting comes back late: two and a half refreshes is a hitch
            if let Some(gaps) = self.present_gaps.get_mut(index) {
                gaps.mark(Instant::now(), self.interval * 2500.0);
            }
        }
    }

    /// The phase "sleep". With no window waiting for a display (none open, off, covered, unsynced) a sleep holds the
    /// cap: to `frame_due`'s deadline, which moves on by whole periods. A period from the loop's start overslept by
    /// the sleep's own lateness and the work after it every frame: 51 fps on a 60 cap (2026-11-17). Held back, a
    /// quarter period: soon enough to catch the GPU finishing, without re-mapping an unsynced window at 1 kHz.
    fn sleep(&self, frame: &Frame, fresh: bool) {
        if !self.paced {
            let until = if fresh { self.next_frame } else { frame.now + Duration::from_secs_f32(frame.period / 4.0) };
            std::thread::sleep(until.saturating_duration_since(Instant::now()));
        }
    }

    /// GPU time per frame summed up, and once a second the numbers for the status bar and `STATUS_FILE`.
    fn count(&mut self, frame: &Frame, fresh: bool) {
        let mapping = &frame.mapping;
        // a screen that is off draws nothing, though its last time stays behind
        let mapping_ms: Vec<f32> = (0..self.targets.len())
            .map(|index| {
                if mapping.screens.get(index).is_some_and(|screen| screen.off) { 0.0 } else { self.mapper.pass_time(index).unwrap_or(0.0) }
            })
            .collect();
        if fresh && !self.engine.pass_times().is_empty() {
            self.frame_ms += self.engine.gpu_time() + mapping_ms.iter().sum::<f32>();
            self.timed_frames += 1;
        }
        if self.counted.elapsed() < Duration::from_secs(1) {
            return;
        }
        let seconds = self.counted.elapsed().as_secs_f32();
        let mut previews = engine::lock(&self.preview);
        // a Send screen's fps is the frames its sink took, so frames a slow sink drops show
        let sent = self.senders.take_sent();
        previews.fps = (self.presented.iter().enumerate())
            .map(|(index, frames)| sent.get(index).copied().flatten().unwrap_or(u64::from(*frames)) as f32 / seconds)
            .collect();
        previews.hidden = self.presented.iter().zip(&self.covered).map(|(frames, covered)| *frames == 0 && *covered).collect();
        previews.rendered = self.rendered as f32 / seconds;
        previews.send_problems = self.senders.problems().into_iter().map(Option::flatten).collect();
        let troubles = self.targets.iter().map(|target| target.trouble.as_ref().map(|(trouble, _)| trouble.as_str()));
        previews.gpu_problems = gpu_problems(GPU_LOST.load(Ordering::Relaxed), GPU_ERRORS_CAUGHT.load(Ordering::Relaxed), troubles);
        let (batch, drawn) = std::mem::take(&mut *engine::lock(&self.batch_time));
        previews.gpu = GpuTimes {
            passes: self.engine.pass_times().to_vec(),
            pass_layers: self.engine.pass_layers().to_vec(),
            frame: (self.timed_frames > 0).then(|| self.frame_ms / self.timed_frames as f32),
            mapping: mapping_ms,
            thumbnails: (drawn > 0 && batch > 0.0).then_some((batch, drawn)),
            lowered: self.engine.lowered().to_vec(),
        };
        // an off screen draws nothing on purpose: "off", not a 0 that reads as stuck
        let screens: Vec<String> = (previews.fps.iter().zip(&previews.hidden).enumerate())
            .map(|(index, (fps, hidden))| match mapping.screens.get(index) {
                Some(screen) if screen.off => "off".into(),
                Some(screen) if screen.send.is_some() => match previews.send_problems.get(index) {
                    Some(Some(problem)) => format!("not sending ({problem})"),
                    _ => format!("{fps:.1} sent"),
                },
                _ if *hidden => "covered".into(),
                _ => format!("{fps:.1}"),
            })
            .collect();
        let control = previews.control.take();
        let windows: Vec<String> = self.present_gaps.iter_mut().map(|gaps| gaps.take().said(seconds)).collect();
        let status = format!(
            "written at unix {}\nshow fps cap {}\noutput fps by screen [{}]\n\
             frames reaching the screen: control window (Program showing) {}; output windows [{}]\n\
             compositions made {:.1}/s\n\
             render loops {:.1}/s, held back by the GPU being behind {:.1}/s\ncompositions in flight at the throttle, most {}\n\
             gpu ms per frame {:?}\nmapping ms by screen {:.2?}\nthumbnail batch (ms, count) {:?}\npasses ms {:.2?}\n\
             drawn smaller, over budget (layer, scale) {:?}\npipelines built off this thread {:?}\n",
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs()),
            frame.snapshot.fps,
            screens.join(", "),
            control.said(seconds),
            windows.join("; "),
            previews.rendered,
            self.loops as f32 / seconds,
            self.held as f32 / seconds,
            std::mem::take(&mut self.most_in_flight),
            previews.gpu.frame,
            previews.gpu.mapping,
            previews.gpu.thumbnails,
            previews.gpu.passes,
            previews.gpu.lowered,
            self.pipelines.builds(),
        );
        drop(previews);
        // shortcut: one file for every running app, the last writer wins; name it per process if two ever run at once
        let _ = std::fs::write(std::env::temp_dir().join(STATUS_FILE), status);
        (self.loops, self.held) = (0, 0);
        (self.presented, self.counted, self.rendered) = (vec![0; self.targets.len()], Instant::now(), 0);
        self.covered = vec![false; self.targets.len()];
        (self.frame_ms, self.timed_frames) = (0.0, 0);
    }

    /// Tells the control window a picture is in.
    fn preview_ready(&self) {
        (engine::lock(&self.preview_ready))();
    }

    /// The program monitor and the pictures, when due: the monitor copied here, the pictures handed
    /// to their thread. Also what the window last asked for: rates, sync, heavy looks, Jam's measures.
    fn previews(&mut self, frame: Frame, fresh: bool) {
        let Frame { snapshot, now, signals, period, .. } = frame;
        // half a frame of slack, as for the cap: frames at exactly 1/60 s met a 1/30 s wait every
        // second or third frame at random, which made the monitor judder
        let due = |since: Instant, rate: f32| fresh && (now - since).as_secs_f32() >= 1.0 / rate - period * 0.5;
        let (program_rate, pictures_rate) = if self.slow { (SLOW_RATE, SLOW_RATE) } else { (PROGRAM_RATE, self.preview_rate) };
        let (program_due, pictures_due) = (due(self.last_program, program_rate), due(self.last_preview, pictures_rate));
        if !program_due && !pictures_due {
            return;
        }
        let (wanted, unmeasured) = {
            let previews = engine::lock(&self.preview);
            let unmeasured: Vec<Clip> =
                (previews.wanted.measure.iter()).filter(|clip| !previews.looks.iter().any(|(had, _)| had == *clip)).cloned().collect();
            (previews.wanted.clone(), unmeasured)
        };
        self.slow = wanted.slow;
        self.preview_rate = if wanted.preview_rate > 0.0 { wanted.preview_rate.clamp(1.0, PROGRAM_RATE) } else { PREVIEW_RATE };
        if wanted.unsynced != self.unsynced {
            self.unsynced = wanted.unsynced;
            if let Some(first) = self.targets.first_mut() {
                first.config.present_mode = present_mode(true, self.unsynced);
                first.configure(&self.device);
            }
        }
        self.engine.heavy_at_half = !wanted.heavy_full;
        (self.engine.master_off, self.sharp.master_off) = (wanted.master_off, wanted.master_off);
        self.engine.budget_ms = (!wanted.keep_size).then_some(period * 1000.0);
        // the looks thread takes one at a time, only while it is idle: a tile takes it a quarter second, and the
        // list changes with every round, so the new round's tiles go next rather than after the old one's
        if let Some(next) = unmeasured.into_iter().next() {
            let _ = self.looks.try_send((vec![next], snapshot.objects.clone()));
        }
        // while the monitor shows, thumbnails wait for its next picture: every new picture redraws
        // the whole control window, so thumbnails on ticks of their own would add redraws
        let pictures_due = pictures_due && (program_due || !wanted.program);
        let current = wanted.at.is_some_and(|at| at.elapsed() < STALE);
        if !current {
            // the window is hidden or the UI has stopped asking: draw nothing, but knock now and then
            // while it last wanted something, so it can say so again once it shows
            let asked = wanted.program
                || !wanted.slots.is_empty()
                || !wanted.stills.is_empty()
                || wanted.patch.is_some()
                || !wanted.nodes.is_empty()
                || wanted.source.is_some()
                || !wanted.clips.is_empty()
                || wanted.view.is_some();
            if asked && self.knocked.elapsed() >= KNOCK {
                self.knocked = Instant::now();
                self.preview_ready();
            }
            return;
        }
        let mut drew = false;
        if program_due && wanted.program {
            self.last_program = now;
            let size = if wanted.whole_program {
                (snapshot.width.max(1), snapshot.height.max(1))
            } else if wanted.view_program {
                VIEW_SIZE
            } else if wanted.large {
                LARGE_PROGRAM
            } else {
                engine::PREVIEW_SIZE
            };
            // a new texture when the size asked for changes; the UI registers whichever it is handed
            if self.program.as_ref().is_some_and(|(texture, _)| (texture.width(), texture.height()) != size) {
                self.program = None;
            }
            let device = &self.device;
            let (texture, view) = self.program.get_or_insert_with(|| {
                let texture = engine::preview_texture(device, size);
                let view = texture.create_view(&Default::default());
                (texture, view)
            });
            self.engine.copy_to(view);
            let mut previews = engine::lock(&self.preview);
            if previews.program.as_ref() != Some(&*texture) {
                previews.program = Some(texture.clone());
            }
            drew = true;
        }
        // The pictures are drawn on their own thread, so a big deck's batch never makes an output
        // frame late. That thread tells the window when they are in, which shows the program's new
        // picture too: one window frame for both. While it is still busy with the last batch this
        // one is left out and tried again at the next tick.
        if pictures_due && self.batches.try_send(Batch { show: snapshot.clone(), wanted, time: self.time as f32, signals, drew }).is_ok() {
            self.last_preview = now;
            return;
        }
        if drew {
            self.preview_ready();
        }
    }
}
