//! The output windows on the main thread: made, moved, filled and closed as the setup's screens
//! come and go (`Output::sync`), and their events.

use super::*;

/// What the window loop tells the render thread, in order. The render thread
/// keeps its surfaces in the order of the windows, so an index means the same
/// screen on both sides.
pub(super) enum Change {
    Open(wgpu::Surface<'static>, (u32, u32)),
    /// The last window closed.
    Close,
    Resized(usize, (u32, u32)),
}

pub struct Output {
    setup: SharedSetup,
    gpu: Gpu,
    /// One per screen of the setup, in its order, with the display it was last put on.
    windows: Vec<(Arc<Window>, Shown)>,
    /// Windows of removed screens, kept until the render thread has let go of
    /// their surface, so a window is always dropped on the main thread.
    closing: Vec<Arc<Window>>,
    /// When the last output window `sync` tried to open could not be made: warned once, tried again after `REOPEN`.
    opening_failed: Option<Instant>,
    changes: Sender<Change>,
    /// Handed to the render thread when it starts (`start`).
    threaded: Option<(Receiver<Change>, SharedShow, Preview, PreviewReady, SignalSource, SharedEditing)>,
    monitors: Vec<MonitorHandle>,
    /// The system's main display, as last listed.
    primary: Option<MonitorHandle>,
    displays: Vec<String>,
    /// Each display's own name (`display_names`), in the order of `monitors`.
    names: Vec<String>,
    listed: Instant,
    /// Whether the output windows should draw in HDR (`set_hdr`); the render thread reads it each frame.
    hdr: Arc<AtomicBool>,
    /// Whether the pointer hides over the output windows (`set_cursor_hidden`), and what `sync` last applied.
    hide_cursor: AtomicBool,
    /// Each window's size in pixels as the render thread was last told it (`Change::Resized`).
    /// `sync` compares it every turn: a size request winit applies at once (macOS) sends no
    /// `Resized`, so Fit window, snapping and the size put back after full screen left the surface
    /// at its old shape, stretched over the window (2026-12-05: the strip squeezed on a 4:5 output).
    told: HashMap<WindowId, (u32, u32)>,
    /// Per window, whether `sync` last hid the pointer over it.
    cursor_hidden: HashMap<WindowId, bool>,
    /// The pointer over each plain window, by screen index: the render thread draws its strip
    /// (`strip.rs`), and a press there moves or resizes the window or presses a strip button.
    hovers: crate::strip::SharedHovers,
    /// What the strips asked of the setup since the UI last took it (`take_asks`).
    asks: Vec<crate::StripAsk>,
    /// Screens Esc made windows again, kept windows here until the UI has written it into the setup:
    /// a fullscreen output covering the control window stops that window's frames (eframe runs no UI
    /// for a hidden window), so the change can't wait for it.
    leaving: std::collections::HashSet<usize>,
    /// For Fit window, the composition's shape.
    show: SharedShow,
    /// Each output window's size as a window before it last went fullscreen, and when it came back
    /// from fullscreen (`RESTORING`), to put that size back (see `window_event`).
    windowed: HashMap<WindowId, (winit::dpi::LogicalSize<f64>, Option<Instant>)>,
    /// What Capture wants grabbed from the composition (`capture`).
    capture: SharedCapture,
    /// The way from the render thread to the DMX sender, once started (`start_lights`).
    lights: crate::SharedLights,
}

/// How long after leaving fullscreen a window's scale change is taken as part of coming back.
const RESTORING: Duration = Duration::from_secs(2);

/// How long `sync` waits before it tries again to open an output window that could not be made.
const REOPEN: Duration = Duration::from_secs(5);

impl Output {
    pub fn new(
        gpu: Gpu,
        show: SharedShow,
        setup: SharedSetup,
        editing: SharedEditing,
        preview: Preview,
        preview_ready: PreviewReady,
        signals: SignalSource,
    ) -> Output {
        let (changes, receiver) = channel();
        Output {
            setup,
            gpu,
            windows: Vec::new(),
            closing: Vec::new(),
            opening_failed: None,
            changes,
            threaded: Some((receiver, show.clone(), preview, preview_ready, signals, editing)),
            hovers: Default::default(),
            asks: Vec::new(),
            leaving: Default::default(),
            show,
            monitors: Vec::new(),
            primary: None,
            displays: Vec::new(),
            names: Vec::new(),
            listed: Instant::now(),
            hdr: Arc::new(AtomicBool::new(false)),
            hide_cursor: AtomicBool::new(false),
            cursor_hidden: HashMap::new(),
            told: HashMap::new(),
            windowed: HashMap::new(),
            capture: Default::default(),
            lights: Default::default(),
        }
    }

    /// Start sending the rig's lights through `sink` (the "dmx" thread). Until then the render thread
    /// samples nothing.
    pub fn start_lights(
        &self,
        sink: crate::Sink,
        show: SharedShow,
        live: crate::SharedLightsLive,
        sent: crate::SharedSent,
        held: crate::SharedHeld,
        pads: crate::SharedPadsLive,
    ) {
        crate::dmx::start(&self.lights, crate::dmx::Newest { setup: self.setup.clone(), show, live, sent, held, pads }, sink);
    }

    /// What Capture asks the render thread to grab: frames for a take or the replay buffer, stills.
    pub fn capture(&self) -> SharedCapture {
        self.capture.clone()
    }

    /// Draw the output windows in HDR where their display can (`Previews::hdr` says whether one
    /// does), so a picture brighter than white (HDR boost) shows brighter; else as before.
    pub fn set_hdr(&self, on: bool) {
        self.hdr.store(on, Ordering::Relaxed);
    }

    /// Hide the pointer while it is over an output window, so it never shows on a projector.
    pub fn set_cursor_hidden(&self, hide: bool) {
        self.hide_cursor.store(hide, Ordering::Relaxed);
    }

    /// Bring the windows in line with the setup: one per screen, each on the
    /// display its screen names. Cheap when nothing changed, so the window
    /// loop calls it on every turn.
    pub fn sync(&mut self, event_loop: &ActiveEventLoop) {
        // a display can be plugged in at any time
        let relisted = self.windows.is_empty() || self.listed.elapsed() > Duration::from_secs(1);
        if relisted {
            self.listed = Instant::now();
            self.monitors = event_loop.available_monitors().collect();
            self.primary = event_loop.primary_monitor();
            self.names = self.monitors.iter().map(|monitor| monitor.name().unwrap_or_default()).collect();
            self.displays = self
                .monitors
                .iter()
                .zip(&self.names)
                .enumerate()
                .map(|(i, (monitor, name))| {
                    let size = monitor.size();
                    format!("Display {}: {name} {}×{}", i + 1, size.width, size.height)
                })
                .collect();
        }
        let mut wanted: Vec<(Option<usize>, bool, bool)> =
            // a Send screen's window stays hidden like an off one's (`Screen::windowless`)
            engine::lock(&self.setup).screens.iter().map(|screen| (screen.display_in(&self.names), screen.windowless(), screen.on_top)).collect();
        // until the setup says so too
        self.leaving.retain(|index| wanted.get(*index).is_some_and(|(display, ..)| display.is_some()));
        for index in &self.leaving {
            wanted[*index].0 = None;
        }
        let count = wanted.len().max(1); // the render thread needs a window to start
        let hide_cursor = self.hide_cursor.load(Ordering::Relaxed);
        while self.windows.len() > count {
            if let Some((window, _)) = self.windows.last() {
                self.windowed.remove(&window.id());
                self.cursor_hidden.remove(&window.id());
                self.told.remove(&window.id());
            }
            engine::lock(&self.hovers).remove(&(self.windows.len() - 1));
            self.closing.extend(self.windows.pop().map(|(window, _)| window));
            let _ = self.changes.send(Change::Close);
        }
        self.closing.retain(|window| Arc::strong_count(window) > 1);
        // a window made and dropped every turn would flash: a failed one is tried again after a while
        let retry = self.opening_failed.is_none_or(|failed| failed.elapsed() > REOPEN);
        while retry && self.windows.len() < count {
            // made hidden when its screen is off, so it never flashes up
            let off = wanted.get(self.windows.len()).is_some_and(|(_, off, _)| *off);
            let attributes = Window::default_attributes()
                .with_title(format!("Fraktvlizer output {}", self.windows.len() + 1))
                .with_inner_size(winit::dpi::LogicalSize::new(960, 540))
                // no system frame (user, 2026-12-05): moved and resized by the picture itself (`window_event`)
                .with_decorations(false)
                .with_min_inner_size(winit::dpi::LogicalSize::new(160, 90))
                .with_visible(!off)
                // never takes the keys from the control window
                .with_active(false);
            // one that can't be made is tried again at the next sync, and the screens after it wait,
            // since window i shows screen i; warned once, the windows there play on
            let made = event_loop.create_window(attributes).map_err(|error| error.to_string()).and_then(|window| {
                let window = Arc::new(window);
                let surface = self.gpu.instance.create_surface(window.clone()).map_err(|error| error.to_string())?;
                Ok((window, surface))
            });
            let (window, surface) = match made {
                Ok(made) => made,
                Err(error) => {
                    if self.opening_failed.is_none() {
                        engine::trail::warn(format!("output window {} could not be opened: {error}", self.windows.len() + 1));
                    }
                    self.opening_failed = Some(Instant::now());
                    break;
                }
            };
            self.opening_failed = None;
            let size = window.inner_size();
            self.told.insert(window.id(), (size.width, size.height));
            let _ = self.changes.send(Change::Open(surface, (size.width, size.height)));
            self.windows.push((window, (None, off, false, false)));
        }
        let primary = event_loop.primary_monitor();
        for (index, ((window, shown), (display, off, on_top))) in self.windows.iter_mut().zip(wanted).enumerate() {
            let (display, on_top) = placed(display, self.monitors.len(), off, on_top);
            let monitor = display.map(|display| &self.monitors[display]);
            if let Some(strayed) = sending(shown, display, relisted, monitor.is_some_and(|monitor| on(window, monitor))) {
                // back to the normal level first: on macOS `fill` then sets its own, elsewhere on top goes with the window
                if shown.2 {
                    window.set_window_level(WindowLevel::Normal);
                    shown.2 = false;
                }
                if shown.0.is_none() {
                    self.windowed.insert(window.id(), (window.inner_size().to_logical(window.scale_factor()), None));
                }
                if !strayed {
                    engine::trail::note(match display {
                        Some(display) => format!("output window {} goes full screen on display {}", index + 1, display + 1),
                        None => format!("output window {} goes back to a window", index + 1),
                    });
                }
                if landed(shown, display, fill(window, monitor, primary.as_ref())) {
                    engine::trail::warn(format!(
                        "output window {} did not reach display {}: it stays a window and is sent again each second",
                        index + 1,
                        display.map_or(0, |display| display + 1)
                    ));
                }
                if display.is_none()
                    && let Some((size, restored)) = self.windowed.get_mut(&window.id())
                {
                    *restored = Some(Instant::now());
                    let _ = window.request_inner_size(*size);
                }
            }
            if shown.1 != off {
                window.set_visible(!off);
                shown.1 = off;
            }
            if shown.2 != on_top {
                window.set_window_level(if on_top { WindowLevel::AlwaysOnTop } else { WindowLevel::Normal });
                shown.2 = on_top;
            }
            // only over a window that fills a display: a plain one has no frame, so the pointer is
            // what moves and resizes it
            let hide = hide_cursor && shown.0.is_some();
            if self.cursor_hidden.insert(window.id(), hide) != Some(hide) {
                window.set_cursor_visible(!hide);
            }
            let size = window.inner_size();
            if size.width > 0
                && size.height > 0
                && self.told.insert(window.id(), (size.width, size.height)) != Some((size.width, size.height))
            {
                let _ = self.changes.send(Change::Resized(index, (size.width, size.height)));
            }
            // a window filling a display never shows a strip
            if shown.0.is_some() || shown.1 {
                engine::lock(&self.hovers).remove(&index);
            }
        }
    }
}

/// Where a screen's window goes: the display it names (one of `displays`) unless it is off or
/// that display is gone, and whether it stays on top, which only a plain window does (`fill` sets
/// the level of one that fills a display).
pub(crate) fn placed(display: Option<usize>, displays: usize, off: bool, on_top: bool) -> (Option<usize>, bool) {
    let display = display.filter(|display| *display < displays && !off);
    (display, on_top && display.is_none())
}

/// Whether `sync` sends a window (`shown`) to `display` this turn: Some(false) when it is to go
/// somewhere new, Some(true) when it strayed from where it should be. A display that blinks out and
/// back (a loose HDMI cable) moves a filling window to another one, and a move can fall short: once
/// a second (`relisted`) a window not `on_its_display` is sent again. A missed window is sent again
/// even once it is there (macOS may name its display a turn late).
pub(crate) fn sending(shown: &Shown, display: Option<usize>, relisted: bool, on_its_display: bool) -> Option<bool> {
    let strayed = relisted && shown.0 == display && display.is_some() && (shown.3 || !on_its_display);
    (shown.0 != display || strayed).then_some(strayed)
}

/// After a window was sent to `display`, whether it `landed` there; true when it is a new miss,
/// warned about once while it keeps missing.
pub(crate) fn landed(shown: &mut Shown, display: Option<usize>, landed: bool) -> bool {
    let new_miss = !landed && !shown.3;
    (shown.0, shown.3) = (display, !landed);
    new_miss
}

/// Whether a display (left, top, width, height in pixels at its `display_scale`) holds the point
/// `at` (pixels at `scale`, the scale of the window it belongs to). `in_points`: the desktop is laid
/// out in points (macOS), where each side's pixels are its points times its own scale.
pub(crate) fn holds(display: (f64, f64, f64, f64), display_scale: f64, at: (f64, f64), scale: f64, in_points: bool) -> bool {
    let (display_scale, scale) = if in_points { (display_scale, scale) } else { (1.0, 1.0) };
    let (left, top, width, height) =
        (display.0 / display_scale, display.1 / display_scale, display.2 / display_scale, display.3 / display_scale);
    let (x, y) = (at.0 / scale, at.1 / scale);
    (left..left + width).contains(&x) && (top..top + height).contains(&y)
}

/// The band along each edge of a plain output window that resizes it, in points.
const EDGE: f64 = 6.0;

/// The edge or corner of a window of `size` under `at` (both pixels), within `reach` of it.
pub(crate) fn edge(at: (f64, f64), size: (f64, f64), reach: f64) -> Option<ResizeDirection> {
    let (west, east) = (at.0 < reach, at.0 > size.0 - reach);
    let (north, south) = (at.1 < reach, at.1 > size.1 - reach);
    Some(match (north, south, west, east) {
        (true, _, true, _) => ResizeDirection::NorthWest,
        (true, _, _, true) => ResizeDirection::NorthEast,
        (_, true, true, _) => ResizeDirection::SouthWest,
        (_, true, _, true) => ResizeDirection::SouthEast,
        (true, ..) => ResizeDirection::North,
        (_, true, ..) => ResizeDirection::South,
        (_, _, true, _) => ResizeDirection::West,
        (.., true) => ResizeDirection::East,
        _ => return None,
    })
}

/// Whether `window` is on `monitor`; a platform that cannot tell (Wayland) counts as yes.
fn on(window: &Window, monitor: &MonitorHandle) -> bool {
    window.current_monitor().is_none_or(|current| current == *monitor)
}

/// Make `window` fill `monitor`, or go back to a plain window with `None`. False when the window
/// did not reach `monitor`: it is then left a window rather than fill the display it is on, which
/// may be the control window's (2026-11-22: an output meant for the projector covered the laptop
/// above the menu bar, and only quitting got the control window back).
#[cfg(target_os = "macos")]
fn fill(window: &Window, monitor: Option<&MonitorHandle>, primary: Option<&MonitorHandle>) -> bool {
    // Native fullscreen opens its own Space, which blanks the other displays when "Displays have
    // separate Spaces" is off and takes the control window out of sight; simple fullscreen covers
    // the display in place. It fills the window's current display, so move the window there first.
    use winit::platform::macos::WindowExtMacOS;
    window.set_simple_fullscreen(false);
    if let Some(monitor) = monitor {
        // In points, by the display's own scale: winit turns a physical position into points by the
        // window's scale, so from a 2× laptop the 1× projector's origin landed half way, on the laptop.
        window.set_outer_position(monitor.position().to_logical::<f64>(monitor.scale_factor()));
    }
    let landed = monitor.is_none_or(|monitor| on(window, monitor));
    let filled = landed && monitor.is_some();
    // Simple fullscreen only drops the title bar; the remaining window style keeps the rounded
    // corners and the light 1 px window rim (seen as a white line top and right), and the shadow
    // can spill onto a neighbouring display. A borderless, shadowless window covers it exactly. As
    // a plain window it stays borderless too (user, 2026-12-05), keeping its shadow.
    window.set_decorations(false);
    window.set_has_shadow(!filled);
    if filled {
        window.set_simple_fullscreen(true);
    }
    // Simple fullscreen hides the menu bar only while this app is active; with another app in
    // front, each display's menu bar draws over a normal-level window. Above it (NSMainMenuWindowLevel
    // 24 + 1) it stays covered. Not on the main display: there it would bury the control window.
    set_level(window, if filled && window.current_monitor().as_ref() != primary { 25 } else { 0 });
    landed
}

#[cfg(target_os = "macos")]
fn set_level(window: &Window, level: isize) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = window.window_handle() else { return };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return };
    // SAFETY: winit's AppKit handle is a live NSView on the main thread (`sync` runs there).
    unsafe {
        let view: &objc2::runtime::AnyObject = handle.ns_view.cast().as_ref();
        let ns_window: *mut objc2::runtime::AnyObject = objc2::msg_send![view, window];
        if !ns_window.is_null() {
            let _: () = objc2::msg_send![ns_window, setLevel: level];
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn fill(window: &Window, monitor: Option<&MonitorHandle>, _primary: Option<&MonitorHandle>) -> bool {
    // borderless fullscreen names its display, so it always lands; `on` repairs a later stray
    window.set_fullscreen(monitor.map(|monitor| Fullscreen::Borderless(Some(monitor.clone()))));
    true
}

impl Output {
    /// Start the render thread, once. Call it after the control window has opened: a surface's
    /// first configure fails while another thread submits (`surface_race`), and wgpu 30 then
    /// panics at that surface's first frame instead of reporting it. The render thread retries
    /// its own surfaces (`Target::configure`); eframe's first configure of the control window is
    /// out of reach, so nothing may submit from another thread until it is done.
    pub fn start(&mut self) {
        if let Some((receiver, show, preview, preview_ready, signals, editing)) = self.threaded.take() {
            let (gpu, setup, hovers, hdr, capture, lights) =
                (self.gpu.clone(), self.setup.clone(), self.hovers.clone(), self.hdr.clone(), self.capture.clone(), self.lights.clone());
            // both threads tell the window; a mutex because the callback need not be `Sync`
            let preview_ready = Arc::new(Mutex::new(preview_ready));
            let (previews, ready) = (preview.clone(), preview_ready.clone());
            // run once: `render_loop` takes what it is handed, and a stopped worker never runs it again
            let mut once = Some(move || {
                render_loop(gpu, receiver, show, (setup, editing, hovers, hdr, capture, lights), preview, preview_ready, signals)
            });
            engine::worker::named(RENDER, engine::worker::After::Stop)
                .stuck_after(STUCK)
                .on_stop(move |_| {
                    // the panic hook has written it down and the status bar lists it (`worker::stopped`); tell
                    // the window, which would otherwise show the last fps for ever
                    let mut previews = engine::lock(&previews);
                    (previews.fps, previews.rendered) = (Vec::new(), 0.0);
                    drop(previews);
                    (engine::lock(&ready))();
                })
                .spawn(move || {
                    if let Some(run) = once.take() {
                        run();
                    }
                })
                .expect("the render thread did not start");
        }
    }

    /// The screen whose output window `id` is, if it is one; its events belong in `window_event`.
    pub fn screen_of(&self, id: WindowId) -> Option<usize> {
        self.windows.iter().position(|(window, _)| window.id() == id)
    }

    pub fn window_event(&mut self, id: WindowId, event: &WindowEvent) {
        if let Some(index) = self.screen_of(id) {
            let (window, shown) = &self.windows[index];
            let (window, plain, filling) = (window.clone(), shown.0.is_none() && !shown.1, shown.0.is_some());
            match event {
                WindowEvent::CursorMoved { position, .. } if plain => {
                    let hover = Hover { at: (position.x, position.y), moved: Instant::now(), scale: window.scale_factor() };
                    engine::lock(&self.hovers).insert(index, hover);
                }
                // the way back from Full screen, whose window has no strip
                WindowEvent::KeyboardInput { event, .. }
                    if filling
                        && event.state == winit::event::ElementState::Pressed
                        && event.logical_key == winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape) =>
                {
                    self.leaving.insert(index);
                    self.asks.push(StripAsk::Window(index));
                }
                WindowEvent::CursorLeft { .. } => {
                    engine::lock(&self.hovers).remove(&index);
                }
                WindowEvent::MouseInput { state: winit::event::ElementState::Pressed, button: winit::event::MouseButton::Left, .. }
                    if plain =>
                {
                    self.press(index, &window)
                }
                _ => {}
            }
        }
        // closing an output window is ignored: the show must not go dark by accident
        if let WindowEvent::Resized(size) = event
            && let Some(index) = self.windows.iter().position(|(window, _)| window.id() == id)
            && self.told.insert(id, (size.width, size.height)) != Some((size.width, size.height))
        {
            let _ = self.changes.send(Change::Resized(index, (size.width, size.height)));
        }
        // Leaving fullscreen on a display of another scale, winit on Windows scales the size it
        // restores once more as the window lands, so it grew 1.5 times per round trip between a 100 %
        // and a 150 % display: 11057 wide after five, past the GPU's limit (a crash, 2026-11-15).
        // Its own size from before fullscreen, at the new scale, is put back instead.
        if let WindowEvent::ScaleFactorChanged { scale_factor, inner_size_writer } = event
            && let Some((size, Some(restored))) = self.windowed.get(&id)
            && restored.elapsed() < RESTORING
        {
            let _ = inner_size_writer.clone().request_inner_size(size.to_physical(*scale_factor));
        }
    }

    /// A press on plain window `index`, which has no frame: near an edge it resizes the window, on
    /// a strip button it does what that says, anywhere else it moves the window.
    fn press(&mut self, index: usize, window: &Window) {
        let Some(hover) = engine::lock(&self.hovers).get(&index).copied() else { return };
        let size = window.inner_size();
        // winit can't start a resize on macOS, where the system resizes a borderless resizable
        // window at its edges itself; there the press does nothing (a move would fight it)
        if let Some(direction) = edge(hover.at, (size.width as f64, size.height as f64), EDGE * hover.scale) {
            let _ = window.drag_resize_window(direction);
            return;
        }
        match hover.button(size.width as f64, Instant::now()) {
            Some(StripButton::Fit) => {
                let show = engine::lock(&self.show).clone();
                let height = size.width as f64 * show.height.max(1) as f64 / show.width.max(1) as f64;
                let _ = window.request_inner_size(winit::dpi::PhysicalSize::new(size.width, height.round() as u32));
            }
            Some(StripButton::OnTop) => self.asks.push(StripAsk::OnTop(index)),
            Some(StripButton::FullScreen) => {
                // the display it is on; one the system can't name (Wayland) leaves it a window
                let here = window.current_monitor();
                if let Some(display) = self.monitors.iter().position(|monitor| Some(monitor) == here.as_ref()) {
                    self.asks.push(StripAsk::FullScreen(index, display));
                }
            }
            None => {
                let _ = window.drag_window();
            }
        }
    }

    /// What the output windows' strips asked of the setup since the last call, oldest first: the
    /// UI applies them to its frame's setup.
    pub fn take_asks(&mut self) -> Vec<StripAsk> {
        std::mem::take(&mut self.asks)
    }

    /// The screen whose window fills the display under `at`, the control window's middle in pixels
    /// at its `scale`: that output buries the control window, and Esc anywhere makes it a window.
    pub fn covering(&self, at: (f64, f64), scale: f64) -> Option<usize> {
        self.windows.iter().position(|(window, shown)| {
            shown.0.is_some()
                && !shown.1
                && window.current_monitor().is_some_and(|monitor| {
                    let (position, size) = (monitor.position(), monitor.size());
                    let display = (position.x as f64, position.y as f64, size.width as f64, size.height as f64);
                    holds(display, monitor.scale_factor(), at, scale, cfg!(target_os = "macos"))
                })
        })
    }

    /// The connected displays, named for a list; a screen's `display` is an index into it.
    pub fn displays(&self) -> &[String] {
        &self.displays
    }

    /// The connected displays' own names, in the same order: what `Screen::display_in` and
    /// `Screen::send_to` take.
    pub fn display_names(&self) -> &[String] {
        &self.names
    }

    /// Width and height in pixels of the window of screen `index`.
    pub fn size(&self, index: usize) -> Option<[f32; 2]> {
        let size = self.windows.get(index)?.0.inner_size();
        (size.width > 0 && size.height > 0).then_some([size.width as f32, size.height as f32])
    }

    /// Where each connected display lies, by its own name, in `DisplayPlace`'s units.
    pub fn display_places(&self) -> Vec<DisplayPlace> {
        self.monitors
            .iter()
            .zip(&self.names)
            .map(|(monitor, name)| {
                let (position, size) = (monitor.position(), monitor.size());
                // in points by the display's own scale on macOS, as `fill` places windows
                let scale = if cfg!(target_os = "macos") { monitor.scale_factor() as f32 } else { 1.0 };
                DisplayPlace {
                    name: name.clone(),
                    min: [position.x as f32 / scale, position.y as f32 / scale],
                    size: [size.width as f32 / scale, size.height as f32 / scale],
                    main: self.primary.as_ref() == Some(monitor),
                }
            })
            .collect()
    }

    /// Each shown output window that is a plain window (not filling a display), by screen index,
    /// as top left corner and size in `DisplayPlace`'s units: what floating windows snap to and
    /// what `place_window` takes.
    pub fn window_places(&self) -> Vec<(usize, [f32; 2], [f32; 2])> {
        let units = |window: &Window| if cfg!(target_os = "macos") { window.scale_factor() } else { 1.0 };
        self.windows
            .iter()
            .enumerate()
            .filter(|(_, (_, shown))| shown.0.is_none() && !shown.1)
            .filter_map(|(index, (window, _))| {
                let (at, size, by) = (window.outer_position().ok()?, window.outer_size(), units(window));
                Some((
                    index,
                    [(at.x as f64 / by) as f32, (at.y as f64 / by) as f32],
                    [(size.width as f64 / by) as f32, (size.height as f64 / by) as f32],
                ))
            })
            .collect()
    }

    /// Moves and sizes the window of screen `index` (`window_places`' units), unless it fills a display.
    pub fn place_window(&self, index: usize, at: [f32; 2], size: [f32; 2]) {
        let Some((window, (None, ..))) = self.windows.get(index) else { return };
        // on macOS in points, which winit places by the display under them (`fill`'s 2026-11-22 lesson)
        if cfg!(target_os = "macos") {
            window.set_outer_position(winit::dpi::LogicalPosition::new(at[0], at[1]));
            let _ = window.request_inner_size(winit::dpi::LogicalSize::new(size[0], size[1]));
        } else {
            window.set_outer_position(winit::dpi::PhysicalPosition::new(at[0], at[1]));
            let _ = window.request_inner_size(winit::dpi::PhysicalSize::new(size[0], size[1]));
        }
    }
}

/// A connected display's place on the desktop: in points (each display by its own scale) on
/// macOS, in pixels elsewhere, the units each system places windows in.
#[derive(Clone, Debug, PartialEq)]
pub struct DisplayPlace {
    pub name: String,
    pub min: [f32; 2],
    pub size: [f32; 2],
    /// The system's main display (on macOS the one with the menu bar in front).
    pub main: bool,
}

/// Sets the stacking level of this app's window titled `title` (macOS only; elsewhere nothing):
/// a floating monitor filling a display other than the main one goes over that display's menu
/// bar, as an output window does (`fill`). eframe hands out no window of its own viewports, so it
/// is found by its title. Main thread only.
#[cfg(target_os = "macos")]
pub fn set_level_of(title: &str, level: isize) {
    use objc2::runtime::{AnyClass, AnyObject};
    let Some(class) = AnyClass::get("NSApplication") else { return };
    // SAFETY: AppKit's shared application and its window list, read on the main thread (the UI's
    // frame); every object is checked for null before use.
    unsafe {
        let app: *mut AnyObject = objc2::msg_send![class, sharedApplication];
        if app.is_null() {
            return;
        }
        let windows: *mut AnyObject = objc2::msg_send![app, windows];
        if windows.is_null() {
            return;
        }
        let count: usize = objc2::msg_send![windows, count];
        for i in 0..count {
            let window: *mut AnyObject = objc2::msg_send![windows, objectAtIndex: i];
            let named: *mut AnyObject = if window.is_null() { std::ptr::null_mut() } else { objc2::msg_send![window, title] };
            if named.is_null() {
                continue;
            }
            let text: *const std::ffi::c_char = objc2::msg_send![named, UTF8String];
            if !text.is_null() && std::ffi::CStr::from_ptr(text).to_str() == Ok(title) {
                let _: () = objc2::msg_send![window, setLevel: level];
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn set_level_of(_title: &str, _level: isize) {}

/// A window's surface on the render thread.
/// How a window presents: the first waits for its display (Fifo) and so paces the loop, unless
/// `unsynced`; the others never wait, or every extra display would slow all of them down.
pub(super) fn present_mode(paces: bool, unsynced: bool) -> wgpu::PresentMode {
    if paces && !unsynced { wgpu::PresentMode::Fifo } else { wgpu::PresentMode::AutoNoVsync }
}
