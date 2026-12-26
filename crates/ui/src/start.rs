//! Starting the app: `run` is `main`, from the environment and the files to the one winit loop
//! (`Windows`) all windows run on; and the local clock.

use super::*;

/// The window's and Dock's icon. macOS draws icons inside Apple's template (a margin and a shadow);
/// Windows gets the square picture cut to a squircle with see-through corners (user, 2026-11-25:
/// like other apps in the taskbar); Linux fills the square (also the AppImage's).
#[cfg(target_os = "macos")]
const ICON: &[u8] = include_bytes!("../icon-macos.png");
#[cfg(windows)]
const ICON: &[u8] = include_bytes!("../icon-windows.png");
#[cfg(not(any(target_os = "macos", windows)))]
const ICON: &[u8] = include_bytes!("../icon.png");

/// The one winit loop: the control window's events go to eframe, the output windows' to `Output`,
/// which also opens and closes its windows here as the setup's screens come and go.
struct Windows<'a> {
    control: eframe::EframeWinitApplication<'a>,
    output: Rc<RefCell<Output>>,
    /// The control window, known by its first event: keys typed on an output window go to it.
    control_id: Option<WindowId>,
    /// The control window's context, once eframe made it: where Esc finds the control window.
    context: Arc<OnceLock<egui::Context>>,
}

/// The control window's middle in pixels at its scale, as its last frame left it (`Output::escape`).
fn control_middle(context: &egui::Context) -> Option<((f64, f64), f64)> {
    let (rect, scale) = context.input(|input| (input.viewport().outer_rect, input.viewport().native_pixels_per_point));
    let middle = rect?.center() * context.pixels_per_point();
    Some(((middle.x as f64, middle.y as f64), scale? as f64))
}

impl ApplicationHandler<eframe::UserEvent> for Windows<'_> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // control window first: macOS centres a new window on the display of the focused one, so
        // after a fullscreen output window it would open on the projector, under that window
        self.control.resumed(event_loop);
        self.output.borrow_mut().sync(event_loop);
        // only now that the control window's surface is configured: see `Output::start`
        self.output.borrow_mut().start();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let screen = self.output.borrow().screen_of(id);
        if let WindowEvent::KeyboardInput { .. } = event {
            keys::TYPED_ON_SCREEN.store(screen.map_or(0, |screen| screen + 1), std::sync::atomic::Ordering::Relaxed);
        }
        // Esc out of full screen is done here, not in the control window's frame: an output covering
        // that window stops its frames, so the key would wait there for good (keys.rs writes the setup)
        if let WindowEvent::KeyboardInput { event: key, .. } = &event
            && key.state == winit::event::ElementState::Pressed
            && key.logical_key == winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape)
        {
            let control = self.context.get().and_then(control_middle);
            self.output.borrow_mut().escape(screen, control);
        }
        if screen.is_some() {
            // keys typed with an output window in front are the control window's (user, 2026-11-18:
            // Jam's ↑ / ↓ while watching the projector), so every live key works from either
            if let (WindowEvent::KeyboardInput { .. } | WindowEvent::ModifiersChanged(_), Some(control)) = (&event, self.control_id) {
                return self.control.window_event(event_loop, control, event);
            }
            return self.output.borrow_mut().window_event(id, &event);
        }
        let control = *self.control_id.get_or_insert(id);
        // a floating monitor's keys are the control window's too (floating.rs), as an output window's are;
        // the LFO editor's while a field of it has the focus or a drawn point is picked stay its own
        let keeps = id != control && crate::lfo_editor::keeps_keys();
        if id != control && !keeps && matches!(event, WindowEvent::KeyboardInput { .. } | WindowEvent::ModifiersChanged(_)) {
            // the editor's curve reads ⌥ and ⇧ on its own clicks and drags, so it sees the modifiers too
            if let (WindowEvent::ModifiersChanged(_), true) = (&event, crate::lfo_editor::is_open()) {
                self.control.window_event(event_loop, id, event.clone());
            }
            return self.control.window_event(event_loop, control, event);
        }
        output::configure_lost(); // only what this event loses counts
        self.control.window_event(event_loop, id, event);
        // eframe configured its surface (a resize, a new frame after a lost one) and lost the race
        // with the other threads' submits: have it configure again now, before it paints for a
        // size the surface does not have. It reads the size from the window, not from the event.
        for _ in 0..16 {
            if !output::configure_lost() {
                break;
            }
            self.control.window_event(event_loop, id, WindowEvent::Resized(winit::dpi::PhysicalSize::new(1, 1)));
        }
    }

    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        self.control.new_events(event_loop, cause);
    }
    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: eframe::UserEvent) {
        self.control.user_event(event_loop, event);
    }
    fn device_event(&mut self, event_loop: &ActiveEventLoop, id: DeviceId, event: DeviceEvent) {
        self.control.device_event(event_loop, id, event);
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let control = self.context.get().and_then(control_middle);
        let mut output = self.output.borrow_mut();
        output.sync(event_loop);
        output.hint_escape(control);
        drop(output);
        self.control.about_to_wait(event_loop);
    }
    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.control.suspended(event_loop);
    }
    fn exiting(&mut self, event_loop: &ActiveEventLoop) {
        self.control.exiting(event_loop);
    }
    fn memory_warning(&mut self, event_loop: &ActiveEventLoop) {
        self.control.memory_warning(event_loop);
    }
}

/// The local date and time for a file name: "2026-11-17_23-41-05".
pub fn local_stamp() -> String {
    #[cfg(unix)]
    {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let seconds = now.as_secs() as libc::time_t;
        // SAFETY: localtime_r only writes the `tm` handed to it, and reads the time handed to it
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        if unsafe { libc::localtime_r(&seconds, &mut tm) }.is_null() {
            return now.as_secs().to_string();
        }
        format!("{}-{:02}-{:02}_{:02}-{:02}-{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec)
    }
    #[cfg(windows)]
    {
        // SAFETY: GetLocalTime only fills the SYSTEMTIME handed to it
        let time = unsafe {
            let mut time = std::mem::zeroed();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut time);
            time
        };
        let time: windows_sys::Win32::Foundation::SYSTEMTIME = time;
        format!("{}-{:02}-{:02}_{:02}-{:02}-{:02}", time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond)
    }
}

/// Seconds since local midnight, with the time zone and summer time the system has now.
pub fn local_clock() -> f32 {
    #[cfg(unix)]
    {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let seconds = now.as_secs() as libc::time_t;
        // SAFETY: localtime_r only writes the `tm` handed to it, and reads the time handed to it
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        if unsafe { libc::localtime_r(&seconds, &mut tm) }.is_null() {
            return (now.as_secs() % 86_400) as f32;
        }
        (tm.tm_hour * 3600 + tm.tm_min * 60 + tm.tm_sec) as f32 + now.subsec_millis() as f32 / 1000.0
    }
    #[cfg(windows)]
    {
        // SAFETY: GetLocalTime only fills the SYSTEMTIME handed to it
        let time = unsafe {
            let mut time = std::mem::zeroed();
            windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut time);
            time
        };
        let time: windows_sys::Win32::Foundation::SYSTEMTIME = time;
        (time.wHour as u32 * 3600 + time.wMinute as u32 * 60 + time.wSecond as u32) as f32 + time.wMilliseconds as f32 / 1000.0
    }
}

/// Where the output's DMX sender hands each bridge's universes: Art-Net through `control::Dmx`, whose
/// socket opens with the first light sent, so a run without lights never takes port 6454.
fn lights_sink(dmx: Arc<std::sync::OnceLock<control::Dmx>>, status: control::SharedDmxStatus) -> output::Sink {
    // USB interfaces by port, opened by their first frame; one that would not open, or failed since, is
    // tried again once a second (`tried`), not 40 times, so a device plugged back in comes back
    const RETRY: std::time::Duration = std::time::Duration::from_secs(1);
    let mut usb: std::collections::HashMap<String, control::Usb> = Default::default();
    let mut tried: std::collections::HashMap<String, std::time::Instant> = Default::default();
    Box::new(move |bridge, universes| {
        let node = bridge.node.as_deref().and_then(|node| node.parse().ok());
        let net = || dmx.get_or_init(|| control::Dmx::reporting(status.clone()));
        match bridge.protocol {
            output::Protocol::ArtNet => net().send_artnet(node, universes, bridge.sync),
            output::Protocol::Sacn => net().send_sacn(node, universes, bridge.priority),
            output::Protocol::Usb => {
                let Some(path) = bridge.device.clone() else { return };
                if !usb.contains_key(&path) && tried.get(&path).is_none_or(|at| at.elapsed() >= RETRY) {
                    tried.insert(path.clone(), std::time::Instant::now());
                    if let Some(opened) = control::Usb::open(&path, status.clone()) {
                        usb.insert(path.clone(), opened);
                    }
                }
                // an interface has one universe: the bridge's first
                if let (Some(device), Some((_, channels))) = (usb.get(&path), universes.first())
                    && !device.send(channels)
                {
                    usb.remove(&path);
                }
            }
        }
    })
}

/// Before anything else runs: the overlay layers kept out, and every panic written to `crash.log`.
fn guard_the_process() {
    // Game overlays (Overwolf, Steam, Epic, GOG) put Vulkan layers into every program on the
    // machine; Overwolf's is on whatever started the app. They draw onto the swapchain, which here
    // is the projector, and run inside every present (one of them crashed a release build,
    // 2026-11-14). Turned off by name; capture layers (OBS game capture) stay, since sets are
    // streamed. Only where nobody chose the layers already.
    if std::env::var_os("VK_LOADER_LAYERS_DISABLE").is_none() {
        // SAFETY: the first thing `main` does: no other thread exists yet to read the environment
        unsafe { std::env::set_var("VK_LOADER_LAYERS_DISABLE", "*overlay*") };
    }
    // a panic in a window callback aborts the app with its message on stderr only, which a start
    // from the Finder or the Dock loses: keep it in the settings folder too, with what this run is and
    // what it did last (`engine::trail`)
    if let Some(dir) = files::settings_dir() {
        engine::trail::set_log(dir.join("crash.log"));
        // where the people finder's model is downloaded to (`engine::people`)
        engine::people::set_folder(dir.join("models"));
    }
    engine::trail::about(format!(
        "Fraktvlizer {} ({}), {} {}",
        env!("CARGO_PKG_VERSION"),
        env!("FRAKTVLIZER_COMMIT"),
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
    let print = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        engine::trail::write(&crash_entry(&thread, &info.to_string()));
        // the window's thread is the app: its panic ends it, so the lights go dark first (user, 2026-11-21).
        // Other threads' panics are caught and the app plays on.
        if thread == "main" {
            output::lights_dying();
        }
        print(info);
    }));
}

/// What `crash.log` gets for a panic of `thread` saying `message`: when, the head, the message, a
/// backtrace and the trail.
fn crash_entry(thread: &str, message: &str) -> String {
    // follows the panic that made it, already written whole: one line says it
    if message.contains("panic in a function that cannot unwind") {
        return format!("--- then, in thread '{thread}': {}\n\n", message.lines().last().unwrap_or_default());
    }
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    format!(
        "--- crash at {} (unix {unix}) in thread '{thread}'\n{}\n{message}\n{}\nWhat the app did last, oldest first:\n{}\n\n",
        local_stamp(),
        engine::trail::head(),
        std::backtrace::Backtrace::force_capture(),
        engine::trail::recent()
    )
}

/// What the command line asks for besides the files (see `main.rs`); the file paths are left in `args`.
struct Flags {
    args: Vec<String>,
    screenshot: Option<PathBuf>,
    workspace: Workspace,
    agent_open: bool,
    keyboard: bool,
    settings_category: Option<crate::settings::Category>,
    settings_open: bool,
    map_mode: bool,
    jam: bool,
    dev: bool,
    /// `--script <file>`'s commands (`script.rs`), read before the window opens so a bad line stops the start.
    script: Option<Vec<(usize, crate::script::Command)>>,
}

fn flags() -> Flags {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let screenshot = args.iter().position(|a| a == "--screenshot").map(|i| {
        args.remove(i);
        PathBuf::from(if i < args.len() { args.remove(i) } else { "ui.png".into() })
    });
    let mut workspace = Workspace::Perform;
    for (flag, named) in [
        ("--patch", Workspace::Patch),
        ("--3d", Workspace::ThreeD),
        ("--output", Workspace::Output),
        ("--lights", Workspace::Lights),
        ("--capture", Workspace::Capture),
        ("--control", Workspace::Control),
    ] {
        if let Some(i) = args.iter().position(|a| a == flag) {
            args.remove(i);
            workspace = named;
        }
    }
    if let Some(i) = args.iter().position(|a| a == "--profile") {
        args.remove(i);
        profile::start(PathBuf::from(if i < args.len() { args.remove(i) } else { "profile.txt".into() }));
    }
    let agent_open = args.iter().position(|a| a == "--agent").map(|i| args.remove(i)).is_some();
    let keyboard = args.iter().position(|a| a == "--keys").map(|i| args.remove(i)).is_some();
    // `--settings` opens File › Settings…, `--settings-show` its Show category, `--settings=<category>`
    // any category by its name, lower case without spaces or "&" (`--settings=audiotempo`), for `--screenshot`
    let settings_category = args.iter().position(|a| a == "--settings-show" || a.starts_with("--settings=")).map(|i| {
        let arg = args.remove(i);
        let name = arg.strip_prefix("--settings=").unwrap_or("show").to_string();
        crate::settings::Category::ALL
            .into_iter()
            .find(|category| category.name().to_lowercase().replace([' ', '&'], "") == name)
            .unwrap_or_default()
    });
    let settings_open = settings_category.is_some() || args.iter().position(|a| a == "--settings").map(|i| args.remove(i)).is_some();
    let map_mode = args.iter().position(|a| a == "--map").map(|i| args.remove(i)).is_some();
    let jam = args.iter().position(|a| a == "--jam").map(|i| args.remove(i)).is_some();
    let dev = args.iter().position(|a| a == "--dev").map(|i| args.remove(i)).is_some();
    let script = args.iter().position(|a| a == "--script").map(|i| {
        args.remove(i);
        let path = PathBuf::from(if i < args.len() { args.remove(i) } else { "script.txt".into() });
        crate::script::read(&path).unwrap_or_else(|error| {
            eprintln!("{error}");
            std::process::exit(1)
        })
    });
    Flags { args, screenshot, workspace, agent_open, keyboard, settings_category, settings_open, map_mode, jam, dev, script }
}

/// The show, output setup and mappings the app opens with, where they are saved, and what the status
/// bar says of them; `failed` when any could not be read.
struct Opened {
    path: PathBuf,
    setup_path: PathBuf,
    mappings_path: PathBuf,
    show: Show,
    bpm: Option<f32>,
    setup: Setup,
    mappings: Vec<Mapping>,
    /// DMX in's port from the mappings file.
    dmx_in: Option<control::DeskPort>,
    /// The mappings file was read or is not there yet: changes may be written to it. Never over a
    /// file that could not be read (a hand edit's typo, a newer build's file).
    mappings_writable: bool,
    status: String,
    failed: bool,
    no_file: bool,
    /// Where each screen is sent back to (`sends::to_restore`).
    sends: Vec<crate::sends::SentTo>,
}

fn open_files(args: &[String], settings: Option<&std::path::Path>, prefs: &files::Settings, scripted: bool) -> Opened {
    // File › Settings… › Open at start › Last show: the newest recent show, while it is still there
    let last = || files::read_setting::<Vec<PathBuf>>(settings, "recent.json").into_iter().next().filter(|path| path.exists());
    // Welcome show opens the welcome show with no file, as File › Welcome does: a show.json in the
    // working folder would otherwise be loaded and the setting ignored. A script run without a show
    // gets it too, whatever the setting, so its clicks never land in the user's last show
    let welcome = args.is_empty() && (!prefs.open_last || scripted);
    let path = match args.first() {
        Some(path) => PathBuf::from(path),
        None if welcome => "untitled.json".into(),
        None => last().unwrap_or_else(|| "show.json".into()),
    };
    // Last show also brings back the output setup last in use, while it is there
    let rig = |given: Option<&String>, last: &Option<PathBuf>, default: &str| match given {
        Some(path) => PathBuf::from(path),
        None => last.clone().filter(|path| prefs.open_last && path.exists()).unwrap_or_else(|| default.into()),
    };
    let setup_path = rig(args.get(1), &prefs.last_setup, "output.json");
    // any failure at start makes the whole start message an error
    let mut failed = false;
    let (show, bpm, status) = if welcome {
        (Show::welcome(), None, "Opened the welcome show".into())
    } else {
        match Show::load_with_tempo(&path) {
            Ok((show, bpm)) => {
                (crate::media::with_whole_paths(show, &crate::files::show_dir(&path)), bpm, format!("Loaded {}", path.display()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Show::welcome(), None, format!("New show, saves to {}", path.display())),
            Err(e) => {
                failed = true;
                (Show::welcome(), None, format!("Could not load {}: {e}. Showing the demo show; Save will ask where to", path.display()))
            }
        }
    };
    // the file is there but unreadable (a typo from a hand edit, a newer build's file): never save the demo show over it
    let no_file = failed || welcome;
    let (mut setup, status) = match Setup::load(&setup_path) {
        Ok(setup) => (setup, format!("{status}, output setup {}", setup_path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Setup::default(), status),
        Err(e) => {
            failed = true;
            (Setup::default(), format!("{status}. Could not load {}: {e}. Using one windowed screen", setup_path.display()))
        }
    };
    // every screen starts as Send to › None (user, 2026-11-19; until then only windowed ones) and is
    // sent back where it was once the displays are listed (user, 2026-12-08; `sends.rs`)
    let sends = crate::sends::to_restore(settings, &setup_path, &setup);
    for screen in &mut setup.screens {
        screen.off = true;
    }
    // a controller's mappings belong to no show: the file last in use comes back whatever Open at
    // start says (user, 2026-12-03: with Welcome show, they were looked for in the launch folder)
    let mappings_path = args
        .get(2)
        .map(PathBuf::from)
        .or_else(|| prefs.last_mappings.clone().filter(|path| path.exists()))
        .unwrap_or_else(|| "mappings.json".into());
    let read = controls::read(&mappings_path);
    let dmx_in = read.as_ref().ok().and_then(|loaded| loaded.dmx_in);
    let mappings_writable = read.as_ref().map_or_else(|e| e.kind() == std::io::ErrorKind::NotFound, |_| true);
    let (mappings, status) = match read {
        Ok(loaded) if loaded.off.is_empty() => (loaded.mappings, format!("{status}, mappings {}", mappings_path.display())),
        Ok(loaded) => {
            let off: Vec<String> = loaded.off.iter().map(|name| controls::builtin_label(name)).collect();
            (loaded.mappings, format!("{status}, mappings {}. Built-in key off: {}", mappings_path.display(), off.join(", ")))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (controls::defaults(), status),
        Err(e) => {
            failed = true;
            (controls::defaults(), format!("{status}. Could not load {}: {e}", mappings_path.display()))
        }
    };
    Opened { path, setup_path, mappings_path, show, bpm, setup, mappings, dmx_in, mappings_writable, status, failed, no_file, sends }
}

pub(crate) fn run() {
    guard_the_process();
    let Flags { args, screenshot, workspace, agent_open, keyboard, settings_category, settings_open, map_mode, jam, dev, script } = flags();
    let settings = files::settings_dir();
    let prefs = files::Settings::read(settings.as_deref());
    let Opened {
        path,
        setup_path,
        mappings_path,
        mut show,
        bpm,
        setup,
        mappings,
        dmx_in,
        mappings_writable,
        status,
        mut failed,
        no_file,
        sends,
    } = open_files(&args, settings.as_deref(), &prefs, script.is_some());
    // Settings › Outputs at start: Dark
    show.master.blackout |= prefs.dark_at_start;
    let show: SharedShow = Arc::new(Mutex::new(Arc::new(show)));
    let setup: SharedSetup = Arc::new(Mutex::new(Arc::new(setup)));
    let preview: Preview = Default::default();
    let mut tempo = Tempo::default();
    tempo.tap_window = prefs.tap_window as f64;
    // the tempo the show was saved with (a fresh start has none playing to keep)
    if let Some(bpm) = bpm {
        tempo.bpm = bpm as f64;
    }
    engine::set_beats_per_bar(prefs.beats_per_bar);
    tempo.beats_per_bar = engine::beats_per_bar() as f64;
    let (tempo, levels, start) = (Arc::new(Mutex::new(tempo)), Levels::default(), Instant::now());
    // kept until exit: dropping the stream stops the audio input
    // the remembered input, else the default one (the remembered one may be unplugged)
    levels.set_auto_tempo(prefs.auto_tempo);
    levels.set_crossovers(prefs.crossovers);
    engine::choose_camera(prefs.camera.clone());
    engine::choose_camera_size(prefs.camera_height);
    engine::program::choose_ffmpeg(prefs.ffmpeg.clone());
    engine::random::warm();
    if prefs.people_at_start {
        engine::people::load();
    }
    let wanted = control::listen(levels.clone(), prefs.audio_input.as_deref());
    // a remembered input that is not there (the interface left at home) is said, not swapped for the laptop's microphone quietly
    let missing = prefs.audio_input.clone().filter(|_| wanted.is_err());
    let opened = wanted.or_else(|_| control::listen(levels.clone(), None));
    let (audio, status) = match opened {
        Ok(stream) if let Some(name) = &missing => {
            failed = true;
            (Some(stream), format!("Audio input {name} isn\u{2019}t there: the bands listen to the default input. {status}"))
        }
        Ok(stream) => (Some(stream), status),
        Err(e) => {
            failed = true;
            (None, format!("{status}. No audio input: {e}"))
        }
    };
    let status = if failed { Err(status) } else { Ok(status) };
    let gates: crate::controls::Gates = Default::default();
    let signals = {
        let (tempo, levels, gates) = (tempo.clone(), levels.clone(), gates.clone());
        Box::new(move || {
            let seconds = start.elapsed().as_secs_f64();
            let mut tempo = engine::lock(&tempo);
            // here, not in the control window's frame: Auto keeps following while that window draws nothing
            tempo.follow(&levels, start, seconds);
            Signals {
                beat: tempo.beat(seconds),
                seconds: seconds as f32,
                bands: levels.bands(),
                spectrum: levels.spectrum(),
                bpm: tempo.bpm as f32,
                clock: local_clock(),
                kick_ago: levels.kick_ago(engine::NEVER),
                gates: crate::controls::gate_ages(&gates),
            }
        })
    };
    // The control window redraws when the render thread has drawn a preview it shows (the program
    // monitor up to 60 a second, thumbnails 30) and on input, not on every display refresh. The context exists only once eframe has made
    // the window.
    let context: Arc<OnceLock<egui::Context>> = Default::default();
    // A new preview asks eframe for the redraw itself, not `Context::request_repaint`: egui answers
    // that with two frames ("to give some things time to settle"), and the second showed nothing
    // new, which on a 120 Hz display was 95 frames a second for 60 pictures (profile.rs).
    let redraw: Arc<OnceLock<winit::event_loop::EventLoopProxy<eframe::UserEvent>>> = Default::default();
    let preview_ready = {
        let (context, redraw) = (context.clone(), redraw.clone());
        Box::new(move || {
            if let (Some(context), Some(redraw)) = (context.get(), redraw.get()) {
                // eframe passes over a request made more than a pass ago; the next preview asks again
                let _ = redraw.send_event(eframe::UserEvent::RequestRepaint {
                    viewport_id: egui::ViewportId::ROOT,
                    when: Instant::now(),
                    cumulative_pass_nr: context.cumulative_pass_nr(),
                });
            }
        })
    };
    // A control input wakes the control window too, so it is applied at once and not at the next preview.
    // shortcut: inputs are applied by the control window's frame, so they wait while that window cannot draw (minimised); apply them on a
    // thread of their own if that bites
    let wake: control::Wake = {
        let context = context.clone();
        Arc::new(move || {
            if let Some(context) = context.get() {
                context.request_repaint();
            }
        })
    };
    let (feed, inputs) = channel();
    let channel_pair = (feed.clone(), inputs);
    // kept in the app: dropping a connection stops that MIDI input
    let (midi, midi_inputs) = control::listen_midi(feed.clone(), wake.clone(), &prefs.midi_off)
        .unwrap_or_else(|e| (Vec::new(), vec![format!("MIDI is not available: {e}")]));
    // after listen_midi, so CoreMIDI's first client is the main thread's (`watch_midi`)
    let midi_changed = control::watch_midi(wake.clone());
    // also on the main thread, after listen_midi
    let mut echo = control::Echo::default();
    echo.open_midi(&midi_inputs);
    // a host that no longer resolves sends nothing; typing it again in Control says why
    let _ = echo.osc_to(&prefs.osc_echo);
    let port = prefs.osc_port;
    // the system's error, kept whole for the hovers; `controls::osc_trouble` words it
    let (osc, osc_status) = match control::listen_osc(port, prefs.osc_local, feed.clone(), wake.clone()) {
        Ok(listener) => (Some(listener), String::new()),
        Err(e) => (None, e),
    };
    let editing: output::SharedEditing = Default::default();
    // One GPU device for the engine, the output windows and the control window, so the previews
    // are textures egui draws as they are, with no copy back to the CPU and up again.
    let gpu = output::open_gpu(prefs.gpu.as_deref());
    let gpus = (gpu.adapter.get_info().name, gpu.names());
    let status = match (&prefs.gpu, status) {
        (Some(name), said) if *name != gpus.0 => {
            Err(format!("GPU {name} isn\u{2019}t there: drawing with {}. {}", gpus.0, said.unwrap_or_else(|e| e)))
        }
        (_, said) => said,
    };
    let output = Rc::new(RefCell::new(Output::new(
        gpu.clone(),
        show.clone(),
        setup.clone(),
        editing.clone(),
        preview.clone(),
        preview_ready,
        signals,
    )));
    output.borrow().set_hdr(prefs.hdr_output);
    output.borrow().set_cursor_hidden(prefs.hide_cursor);
    let lights: output::SharedLightsLive = Default::default();
    let lights_sent: output::SharedSent = Default::default();
    let dmx_status: control::SharedDmxStatus = Default::default();
    let lights_held: output::SharedHeld = Default::default();
    // the one Art-Net socket, opened by the first light sent or by DMX in, whichever comes first
    let dmx: Arc<std::sync::OnceLock<control::Dmx>> = Default::default();
    let sink = lights_sink(dmx.clone(), dmx_status.clone());
    let pads: output::SharedPadsLive = Default::default();
    output.borrow().start_lights(sink, show.clone(), lights.clone(), lights_sent.clone(), lights_held.clone(), pads.clone());

    let event_loop = EventLoop::<eframe::UserEvent>::with_user_event().build().expect("could not start the window system");
    let _ = redraw.set(event_loop.create_proxy());
    let existing = egui_wgpu::WgpuSetupExisting { instance: gpu.instance, adapter: gpu.adapter, device: gpu.device, queue: gpu.queue };
    // a configure that lost a race with the render thread's submits (`output::surface_race`) shows
    // as Validation at the next frame, which configures the surface again; egui would skip the frame
    let usual = egui_wgpu::WgpuConfiguration::default().on_surface_status;
    let on_surface_status = Arc::new(move |status: &wgpu::CurrentSurfaceTexture| match status {
        wgpu::CurrentSurfaceTexture::Validation => egui_wgpu::SurfaceErrorAction::Reconfigure,
        other => usual(other),
    });
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            // the 16:10 step after 1440 × 900 (user, 2026-12-05); a smaller display shrinks it to fit
            .with_inner_size([1680.0, 1050.0])
            .with_min_inner_size([480.0, 400.0])
            .with_title("Fraktvlizer")
            .with_icon(eframe::icon_data::from_png_bytes(ICON).expect("the app icon is a PNG")),
        wgpu_options: egui_wgpu::WgpuConfiguration {
            wgpu_setup: egui_wgpu::WgpuSetup::Existing(existing),
            on_surface_status,
            ..Default::default()
        },
        ..Default::default()
    };
    let app_output = output.clone();
    let escape_context = context.clone();
    let control = eframe::create_native(
        "fraktvlizer",
        options,
        Box::new(move |cc| {
            style::set_accent(&prefs.accent);
            style::theme(&cc.egui_ctx);
            cc.egui_ctx.set_zoom_factor(prefs.zoom);
            let _ = context.set(cc.egui_ctx.clone());
            let scripted = script.is_some();
            if let Some(lines) = script {
                // the script finds widgets by the accessibility tree, which egui builds only when asked
                cc.egui_ctx.enable_accesskit();
                let tempo = tempo.clone();
                let bpm = Arc::new(move || engine::lock(&tempo).bpm as f32);
                cc.egui_ctx.add_plugin(crate::script::Script::new(lines, show.clone(), bpm));
            }
            let shown = engine::lock(&show).clone();
            let capture_wants = app_output.borrow().capture();
            let mut app = App {
                workspace,
                agent: agent::Agent { open: agent_open, ..Default::default() },
                mappings_written: mappings_writable.then(|| (mappings.clone(), dmx_in)),
                mappings,
                mappings_path,
                dmx_in,
                dmx,
                midi_inputs,
                osc_status,
                path,
                setup_path,
                // a screenshot or script run never sends a screen to a display
                sends_restore: (screenshot.is_none() && !scripted && !prefs.screens_nowhere_at_start).then_some(sends),
                scripted,
                // nor writes to the settings folder or the mappings file
                writer: if scripted { crate::writer::Writer::off() } else { Default::default() },
                out: mapping::OutputEditor::new(editing, app_output.clone()),
                capture: capture::Capture::new(capture_wants, dev),
                rigging: crate::lights::Rigging::new(lights_sent, dmx_status, lights.clone(), lights_held, pads),
                lights,
                output: Some(app_output),
                screenshot,
                tempo,
                levels,
                start,
                keyboard,
                settings_open,
                settings_category: settings_category.unwrap_or_default(),
                midi,
                midi_changed: Some(midi_changed),
                echo,
                gates,
                osc,
                audio,
                wake: Some(wake),
                map_mode,
                jam: jam::Jam { on: jam, ..Default::default() },
                no_file,
                gpu: cc.wgpu_render_state.clone(),
                gpus,
                settings,
                osc_port: prefs.osc_port,
                audio_input: if missing.is_some() { None } else { prefs.audio_input.clone() },
                prefs,
                ..App::new(show, setup, preview, channel_pair)
            };
            app.say(status);
            app.load_settings(&shown);
            app.remember_files();
            app.look_for_plugins(true, &app.prefs.plugin_folders.clone());
            Ok(Box::new(app))
        }),
        &event_loop,
    );
    event_loop.run_app(&mut Windows { control, output, control_id: None, context: escape_context }).expect("the window loop failed");
    std::process::exit(0); // the render thread never returns
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A crash entry names its thread and says the message and what the app did last; the abort
    /// that follows a panic in a function that cannot unwind is one line under it.
    #[test]
    fn a_crash_entry_names_the_thread_and_keeps_the_trail() {
        engine::trail::note("a note before the crash");
        let entry = crash_entry("render", "panicked at src/x.rs:1:1:\nthe texture is gone");
        assert!(entry.starts_with("--- crash at ") && entry.contains("in thread 'render'"), "{entry}");
        assert!(entry.contains("the texture is gone") && entry.contains("What the app did last"), "{entry}");
        assert!(entry.contains("a note before the crash"), "{entry}");
        let then = crash_entry("main", "panic in a function that cannot unwind\nat winit::run");
        assert_eq!(then, "--- then, in thread 'main': at winit::run\n\n");
    }
}
