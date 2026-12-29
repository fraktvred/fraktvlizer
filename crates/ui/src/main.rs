//! The control window in egui, with four workspaces. Perform (`view.rs`): tempo, the clip deck,
//! generators, audio, master, the program monitor and the effects of the selected layer. Patch
//! (`patch.rs`): the node graph of a patch clip. Output (`mapping.rs`): the screens, slices and
//! masks the composition is mapped onto. Control (`controls.rs`): which MIDI, OSC and keyboard
//! inputs drive which controls. The Agent pane (`agent.rs`), beside any workspace, is a chat that
//! lets Claude operate the app. A video file dropped on the window becomes a clip. This file holds the
//! state and the edits to the show; `start.rs` starts the app and runs the one window loop all windows run on.
//!
//! `fraktvlizer [show.json] [output.json] [mappings.json]`: opens that show file if it exists, else
//! the demo show, that output setup if it exists, else one windowed screen showing the whole
//! composition, and those mappings if they exist; Save and Load use the same paths. `--screenshot out.png` saves one frame of the control
//! window and
//! exits; with `--patch`, `--output` or `--control` before it, of that workspace. `--agent` opens with the Agent pane showing, `--keys`
//! with the keyboard overview, `--map` in Map mode. `--profile out.txt` measures where a frame's time goes (profile.rs).
//! `--dev` turns on the maintainer's tools: ⇧F10 / ⇧F9 save a picture or a take of the control window (capture.rs).

// No console window beside the app on Windows. Release only: a dev build keeps the console for
// stderr; a release build's panics still reach crash.log.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// tests may `lock().unwrap()` (clippy.toml); the non-test build still lints the app's own code
#![cfg_attr(test, allow(clippy::disallowed_methods))]
mod agent;
#[cfg(test)]
mod app_tests;
mod arrange;
mod autopilot;
mod benchmark;
mod capture;
mod clips;
mod colour_picker;
mod companion;
mod controls;
mod deck;
mod dialog;
mod edit;
mod favourites;
mod files;
mod floating;
mod folders;
mod graph;
mod icons;
mod info;
mod jam;
mod keys;
mod layout;
mod lfo_editor;
mod lights;
mod mapping;
mod media;
mod menu;
mod messages;
mod meta;
mod package;
mod params;
mod patch;
mod people;
mod plugins;
mod profile;
mod script;
mod sends;
mod settings;
mod shape_fx;
mod shell;
mod start;
mod structure;
mod style;
mod text_clip;
mod text_looks;
mod three;
mod toolbar;
mod transitions;
mod transport;
#[cfg(test)]
mod ui_tests;
mod view;
mod widgets;
mod writer;

use control::{Event, Levels, Source as Input, Tempo};
use controls::Mapping;
use eframe::{egui, egui_wgpu, wgpu};
use engine::{Clip, Patch, SharedShow, Show, Signals};
#[cfg(test)]
use mapping::Picked;
use output::{Output, Preview, Setup, SharedSetup};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::WindowId;

impl App {
    /// Show a message in the status bar: `Err` for something that went wrong.
    fn say(&mut self, status: Result<String, String>) {
        self.tell(status, None);
    }

    /// `say`, and a click on the message in the bar or the list goes to `open`.
    fn say_opening(&mut self, status: Result<String, String>, open: messages::Open) {
        self.tell(status, Some(open));
    }

    /// Say that the app declined what was asked though nothing broke ("Pick a clip first"): orange, and gone a few
    /// seconds later like any message. Anything with an error from the system in it is a `say(Err(..))`.
    fn refuse(&mut self, text: impl Into<String>) {
        self.add_message(messages::Kind::Refused, text.into(), None);
    }

    fn tell(&mut self, status: Result<String, String>, open: Option<messages::Open>) {
        match status {
            Ok(text) => self.add_message(messages::Kind::Done, text, open),
            Err(text) => self.add_message(messages::Kind::Failed, text, open),
        }
    }

    fn add_message(&mut self, kind: messages::Kind, text: String, open: Option<messages::Open>) {
        // key symbols as this system names them
        let text = keys::os(&text).into_owned();
        // failures are written to crash.log at once, the rest only noted in the crash trail
        match kind {
            messages::Kind::Done => engine::trail::note(format!("said: {text}")),
            messages::Kind::Refused => engine::trail::note(format!("refused: {text}")),
            messages::Kind::Failed => engine::trail::warn(format!("the status bar said: {text}")),
        }
        self.messages.add(kind, text, self.start.elapsed().as_secs_f64(), local_clock(), open);
    }

    /// The last message as `say` was handed it (a refusal as `Err`), for tests.
    #[cfg(test)]
    fn status(&self) -> Result<String, String> {
        match self.messages.last() {
            None => Ok(String::new()),
            Some(last) if last.kind == messages::Kind::Done => Ok(last.text.clone()),
            Some(last) => Err(last.text.clone()),
        }
    }

    /// Put one dropped video or image file, or folder of images, into the slot under the pointer (a filled one keeps its
    /// effects); dropped anywhere else, files join the show's media and the browser shows them.
    // shortcut: the pointer is where it last was over the window; while a file is dragged in from the desktop some systems send no pointer
    // moves, so a drop can miss its slot and land in Media, from where it is dragged onto the slot
    fn place_videos(&mut self, paths: &[PathBuf], show: &mut Show, pointer: Option<egui::Pos2>) {
        let (paths, refused): (Vec<PathBuf>, Vec<PathBuf>) = paths.iter().cloned().partition(|path| clips::playable(path));
        self.place_playable(&paths, show, pointer);
        if let Some(path) = refused.first() {
            self.refuse(format!(
                "Can't play {}: drop a video, a PNG or JPEG image, a folder of images, a 3D model or a .three.js scene",
                path.display()
            ));
        }
    }

    fn place_playable(&mut self, paths: &[PathBuf], show: &mut Show, pointer: Option<egui::Pos2>) {
        if paths.is_empty() {
            return;
        }
        let (models, paths): (Vec<PathBuf>, Vec<PathBuf>) = paths.iter().cloned().partition(|path| {
            let text = path.to_string_lossy();
            engine::is_model(&text) || text.to_lowercase().ends_with(".fbx")
        });
        let slot = pointer.and_then(|pointer| self.slot_rects.iter().find(|(at, rect)| rect.contains(pointer) && at.0 < show.layers.len()));
        let slot = slot.map(|(at, _)| *at);
        let (scenes, paths): (Vec<PathBuf>, Vec<PathBuf>) = paths.into_iter().partition(|path| engine::ffgl::is_scene(path));
        let alone = models.len() + scenes.len() == 1 && paths.is_empty();
        let slot = slot.filter(|_| alone);
        for path in scenes {
            self.add_scene(path, slot);
        }
        for path in &models {
            self.import_model(path, show, slot);
        }
        if paths.is_empty() {
            return;
        }
        let paths = &paths[..];
        // pictures and HAP files are decoded in the app; any other video needs ffmpeg
        let videos = paths
            .iter()
            .map(|path| path.to_string_lossy())
            .any(|path| !engine::is_still(&path) && engine::hap::Movie::open(&path).is_none());
        if videos && !engine::program::available(engine::program::Program::Ffmpeg) {
            return self.say(Err("Video clips other than HAP need ffmpeg installed and on the PATH".into()));
        }
        if let (Some(pointer), [path]) = (pointer, paths)
            && let Some((at, _)) = self.slot_rects.iter().find(|(at, rect)| rect.contains(pointer) && at.0 < show.layers.len())
        {
            clips::replace_source(show, *at, Clip::video(path));
            return self.say(Ok(format!("Added {} to {}, column {}", path.display(), show.layers[at.0].name, at.1 + 1)));
        }
        self.add_media(paths, show);
    }

    /// Add files to the show's media and show them in the browser.
    fn add_media(&mut self, paths: &[PathBuf], show: &mut Show) {
        let known: Vec<String> = media::media(show, &self.path).into_iter().map(|media| media.path).collect();
        let new: Vec<String> = paths.iter().map(|path| path.to_string_lossy().into_owned()).filter(|path| !known.contains(path)).collect();
        self.browser_tab = 2;
        self.say(Ok(match (new.as_slice(), paths) {
            ([], [path]) => format!("{} is already in Media", path.display()),
            ([], _) => "These files are already in Media".into(),
            ([path], _) => format!("Added {path} to Media: drag it onto a slot to play it"),
            (new, _) => format!("Added {} files to Media: drag one onto a slot to play it", new.len()),
        }));
        for path in new {
            if !show.media.contains(&path) {
                show.media.push(path);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Workspace {
    Perform,
    Patch,
    /// The 3D tab: the show's 3D sources (`three.rs`).
    ThreeD,
    Output,
    /// The DMX lights (`lights.rs`).
    Lights,
    Capture,
    Control,
}

struct App {
    /// When the trackpad's current glide (the scroll macOS keeps sending after the fingers lift)
    /// started, on egui's clock; see `damp_glide`.
    glide: Option<f64>,
    show: SharedShow,
    setup: SharedSetup,
    workspace: Workspace,
    agent: agent::Agent,
    /// Layer and column of the clip whose patch the Patch workspace edits, and the node picked in it.
    patch_at: (usize, usize),
    node: Option<u32>,
    /// A wire being dragged from this node's output, and where the pointer is.
    wiring: Option<(u32, egui::Pos2)>,
    /// The shape (`Patch::shape_hash`: all a compile reads) of the patch last checked and whether it
    /// compiles, so a slider or a node dragged does not parse the whole shader again every frame.
    checked: Option<(u64, Result<(), String>)>,
    /// Undo and redo in the Patch workspace, and the text of its library search.
    history: patch::History<Patch>,
    find: String,
    /// The library's tab: Sources, Effects, Tools (`patch::library_tab`); a search looks in all three.
    library_tab: usize,
    mappings: Vec<Mapping>,
    mappings_path: PathBuf,
    /// The mappings and DMX in's port as last written to or read from `mappings_path`, which
    /// `keep_mappings` writes again when they differ; None never writes (tests, an unreadable file).
    mappings_written: Option<(Vec<Mapping>, Option<control::DeskPort>)>,
    /// DMX in's port (Art-Net or an sACN universe; saved with the mappings), None off; and the port
    /// `dmx` listens to now.
    dmx_in: Option<control::DeskPort>,
    dmx_listening: Option<control::DeskPort>,
    /// DMX in's port being typed in Control's Inputs, and whether it is an sACN universe.
    dmx_port_draft: Option<(String, bool)>,
    /// The one Art-Net socket and its threads, opened by the first light sent or by DMX in.
    dmx: std::sync::Arc<std::sync::OnceLock<control::Dmx>>,
    /// Index of the mapping that takes the next input as its source.
    learning: Option<usize>,
    /// Control inputs from MIDI and OSC arrive here; the keyboard's are added through `feed`.
    inputs: Receiver<Event>,
    feed: Sender<Event>,
    last_input: Option<Event>,
    /// For the Control workspace's device list.
    midi_inputs: Vec<String>,
    /// A known pad controller's ready layout waiting for its answer (lights desk D9): its port and layout.
    layout_offer: Option<(String, controls::layouts::Layout)>,
    /// The last venue's rig and setup name, offered to a newly opened setup without a desk (lights desk D10).
    venue_offer: Option<(output::Rig, String)>,
    osc_status: String,
    /// The Output workspace (`mapping.rs`).
    out: mapping::OutputEditor,
    /// The Capture workspace's recorder and grabs (`capture.rs`); its settings are in `prefs`.
    capture: capture::Capture,
    /// The DMX lights' live controls (Dark, Full white, House, Movers off, Strobes off), shared with
    /// the "dmx" thread; not in the setup, so never saved and never an undo step.
    lights: output::SharedLightsLive,
    /// The Lights tab (`lights.rs`): its picks, canvas view and what the sender last sent.
    rigging: lights::Rigging,
    preview: Preview,
    /// The GPU the control window draws with, which the render thread shares; None in tests.
    gpu: Option<egui_wgpu::RenderState>,
    /// The GPU in use and every GPU there is, by name, for Settings › GPU.
    gpus: (String, Vec<String>),
    /// The program monitor's texture, as the render thread made it and egui knows it.
    monitor: Option<(wgpu::Texture, egui::TextureId)>,
    /// The 3D tab's view (`output::Previews::view`), registered with egui.
    view_picture: Option<(wgpu::Texture, egui::TextureId)>,
    /// The triangles the 3D tab's view drew last (`output::Previews::view_triangles`).
    view_triangles: Option<u32>,
    /// The pictures (clip thumbnails by slot, `output::PREVIEW_SLOT`, node pictures) the same way.
    /// Each is a cut-out of `atlas`: where it is in that texture.
    thumbnails: HashMap<(usize, usize), egui::Rect>,
    /// The one texture the render side draws every picture into, as egui knows it.
    atlas: Option<(wgpu::Texture, egui::TextureId)>,
    /// The previews this frame shows, so far; handed to the render thread when the frame ends
    /// (`App::ask_for_previews`), so it draws only those. A cell, since drawing asks from `&self`.
    wanted: RefCell<output::Wanted>,
    /// What a click on an empty slot places: an index of `GENERATORS`, or one past them for a patch (`clips::source`).
    armed: usize,
    /// Layer the inspector shows, unless it shows a group or the composition (`inspect`).
    selected: usize,
    /// Layers selected besides `selected` (⇧-click a range from it, ⌘-click one), for ⌘G; a plain
    /// click or any structure change clears it.
    also_selected: Vec<usize>,
    inspect: view::Inspect,
    /// Structure changes the deck's menus and drops asked for this frame (`deck::Act`).
    pending: Vec<deck::Act>,
    /// A deck whose delete waits for a yes, since clips from it are on the output.
    deleting_deck: Option<usize>,
    /// The people finder's download dialog (`people.rs`).
    people: people::Asking,
    /// Settings › Kinect's test, running or with its verdict.
    kinect_test: Option<settings::kinect_page::KinectTest>,
    /// Snapshot pictures by (patch's slot, B), copies of its thumbnail at Store. shortcut: not saved, so a loaded show's snapshots have
    /// none until stored again; save them beside the show if that bites.
    snapshot_pictures: HashMap<(clips::Slot, bool), (wgpu::Texture, egui::TextureId)>,
    /// The show was replaced or its layers renumbered this frame, so a changed clip is no transition.
    cut: bool,
    tempo: Arc<Mutex<Tempo>>,
    levels: Levels,
    /// Zero of the clock the tempo runs on.
    start: Instant,
    path: PathBuf,
    setup_path: PathBuf,
    /// Where each screen is sent back once the displays are known (`sends.rs`); None once done.
    sends_restore: Option<Vec<sends::SentTo>>,
    /// The screens' Send to as last written to the settings folder.
    sends_kept: Option<Vec<sends::SentTo>>,
    /// The status bar's messages, the last one in the bar and the session's behind a click. Added with `say` and `refuse`.
    messages: messages::Messages,
    /// None in headless tests.
    output: Option<Rc<RefCell<Output>>>,
    /// Map mode: badges show what every control is mapped to (⌘M).
    map_mode: bool,
    /// What was last published and saved, Perform's undo steps and the unsaved mark (`edit.rs`).
    edits: edit::Edits,
    /// When the last MIDI and OSC input arrived, on `start`'s clock, for the status bar lights.
    midi_seen: f64,
    osc_seen: f64,
    osc_port: u16,
    /// New compositions per second each output window presented, the windows covered for the last
    /// second, and the compositions the engine made per second (`output::Previews`).
    fps: Vec<f32>,
    hidden: Vec<bool>,
    rendered: f32,
    /// GPU time the render thread measured, for the status bar.
    gpu_times: output::GpuTimes,
    /// Settings › Benchmark: the last run's results, which Jam leaves heavy picks out by.
    benchmark: benchmark::Benchmark,
    /// The look through the FFGL plugin folders.
    plugins: plugins::Plugins,
    cpu: shell::Cpu,
    /// Whether each media file exists, and when that was looked up; see `App::file_exists`.
    files_seen: Arc<Mutex<HashMap<String, (bool, Instant)>>>,
    /// What is wrong with the GPU (`output::Previews::gpu_problems`); the status bar says so.
    gpu_problems: Vec<(String, bool)>,
    /// The browser's Media tab as last read from the disk: when, for which files, the list (`App::media_listed`).
    media_seen: RefCell<Option<media::Listed>>,
    /// The Media manager is open.
    media_manager: bool,
    /// File › Package show…'s dialog while it is open, and the package while it is written.
    package: Option<package::Draft>,
    packaging: Option<package::Run>,
    /// The keyboard overview is open (`?`).
    keyboard: bool,
    /// The Program and Preview monitors drawn this frame, and last frame's: a modal's scrim leaves those lit.
    monitors: Vec<egui::Rect>,
    lit: Vec<egui::Rect>,
    /// Perform has room for the large Program this frame (`view/dock.rs`).
    program_room: bool,
    /// The patch under the deck was clicked last, not the deck: it has the keys while it shows
    /// (`App::pane_has_keys`).
    pane_clicked: bool,
    /// The patch it showed last: the way back from a clip that is none.
    patch_back: Option<clips::Slot>,
    /// Perform: the cued clip (Preview), the picked clip (what ⌘C and ⌫ act on, and what the
    /// inspector shows), the clips ⇧- or ⌘-picked with it, the copied clips.
    cue: Option<clips::Slot>,
    clip_picked: Option<clips::Slot>,
    also_picked: Vec<clips::Slot>,
    /// The master effect picked in the MASTER lane, by its place in the chain: what ⌫ removes while no
    /// clip is picked (a clip picked after it wins, and the cell then draws unpicked).
    master_picked: Option<usize>,
    clipboard: clips::Copied,
    /// Launch quantize, and what was fired and waits for its beat.
    queued: Vec<(f64, clips::Fire)>,
    /// Perform's Jam mode (`jam.rs`).
    jam: jam::Jam,
    /// Perform playing the set by itself on the phrase (`autopilot.rs`).
    autopilot: autopilot::Autopilot,
    /// What the Preview monitor's caption says this frame when Autopilot shows its plan there.
    preview_caption: Option<String>,
    /// Program and Preview in windows of their own (`floating.rs`).
    floating: floating::Floats,
    /// A clip or layer being renamed in place, and one just renamed, for the frame to apply.
    renaming: Option<(view::Rename, String)>,
    renamed: Option<(view::Rename, String)>,
    /// The browser's tab and search text, and a submenu's filter text.
    browser_tab: usize,
    browser_find: String,
    /// The browser folders that are folded, by name.
    browser_folded: std::collections::BTreeSet<&'static str>,
    /// Fold (false) or unfold (true) every folder heading drawn in the given frame: an Alt-click
    /// or the heading's menu asks for it, and the folders above the one clicked are already drawn.
    browser_fold_all: Option<(bool, u64)>,
    menu_find: String,
    /// Where each clip slot was drawn last frame, for a file dropped from the desktop.
    slot_rects: Vec<(clips::Slot, egui::Rect)>,
    /// What the 3D tab shows: the object picked, the view.
    three: three::Three,
    /// When the last control input came in (egui's time), so a controller sweep is one undo step.
    controlled_at: f64,
    /// The settings folder (None in tests), the recent shows, the autosave.
    settings: Option<PathBuf>,
    recent: Vec<PathBuf>,
    recoverable: bool,
    /// The show has no file of its own at `path` yet (New show, or the file there could not be
    /// read at start), so Save asks where to instead of writing over what is there.
    no_file: bool,
    autosaved_at: f64,
    /// The newest autosave, as the writer's thread wrote it.
    autosaved: Arc<Mutex<files::Autosaved>>,
    /// Writes the taste profile, the favourites, the settings and the autosaves off the UI thread.
    writer: writer::Writer,
    /// A question before unsaved changes would be lost.
    asking: Option<files::Ask>,
    /// The person agreed to quit (`files::Ask::Quit`): the next close request goes through.
    quitting: bool,
    /// This computer's settings (File › Settings…, `settings.rs`), kept in the settings folder.
    prefs: files::Settings,
    /// The Settings window is open, and whether ffmpeg and claude were found (looked up on a
    /// thread when it opens; None meanwhile).
    settings_open: bool,
    /// Its category, and what its search field holds.
    settings_category: crate::settings::Category,
    settings_find: String,
    tools_found: Option<Arc<Mutex<Option<[bool; 2]>>>>,
    /// The cameras Settings offers, looked up on a thread (ffmpeg takes a moment); None until it answers.
    cameras: Arc<Mutex<Option<Vec<String>>>>,
    cameras_asked: bool,
    /// The Media manager's filter and search text.
    media_filter: usize,
    media_find: String,
    /// Patch: the box-selected nodes (with `node`, the picked one), a wire dragged out of an
    /// empty input, the view, the node search at the pointer, a box being dragged, copied nodes.
    nodes_picked: Vec<u32>,
    wiring_into: Option<(u32, usize, egui::Pos2)>,
    patch_view: patch::PatchView,
    fit: bool,
    quick: Option<patch::Quick>,
    boxing: Option<egui::Pos2>,
    node_clipboard: Option<Patch>,
    /// The node the monitor shows alone, and whether it shows the patch alone ("This patch").
    solo_node: Option<u32>,
    monitor_patch: bool,
    /// The stop picked on a Ramp node's bar, from 0; clamped where used.
    ramp_stop: usize,
    /// Each shader node's code and whether it compiles, checked once per version.
    shader_checks: HashMap<String, Result<(), (Option<usize>, String)>>,
    /// Ask Agent on a shader node: the bar above its code, and the rewrite shown until Keep or Discard.
    shader_ask: patch::ShaderAsk,
    proposal: Option<patch::Proposal>,
    rng: graph::Rng,
    /// Patches the user chose to start blank, so New patch does not show again for them.
    started_blank: Vec<(usize, usize)>,
    /// The user's own templates (Save as template…), from the settings folder.
    templates: Vec<(String, Patch)>,
    /// Looks the user marked as good (`favourites`), from the settings folder.
    favourites: Vec<favourites::Favourite>,
    /// The user's LFO presets (`lfo_editor::presets::FILE`).
    lfo_presets: Vec<engine::lfo::Preset>,
    /// Jam's taste profile, learning from what is done in Jam (`jam::profile`).
    taste: jam::profile::Learner,
    /// While the taste is made again from the log on a thread (`App::read_taste`): where it
    /// arrives, and the lines logged since, which it has not read.
    taste_remaking: Option<(std::sync::mpsc::Receiver<jam::profile::Learner>, Vec<jam::log::Line>)>,
    /// The favourites' browser folders, with the count and times they were worked out for.
    favourite_folders: ((usize, u64), Vec<favourites::Group>),
    /// The folders and rows of near-duplicates unfolded in the browser, by `Group::key` and
    /// the row's first look's time. They start folded, unlike `browser_folded`'s folders.
    favourites_open: std::collections::BTreeSet<u64>,
    /// Your folders (`folders::FILE`), from the settings folder, and those unfolded in the Yours tab, by id.
    folders: Vec<folders::Folder>,
    folders_open: std::collections::BTreeSet<u64>,
    /// A pinned folder clicked: opened and scrolled to as the tree is drawn.
    folder_reveal: Option<u64>,
    /// The folder and place of the row being dragged out of a folder, so a drop on another folder moves it.
    folder_dragged: Option<(u64, usize)>,
    /// When filed media were last looked for on the disk, and those gone (`App::look_for_missing_media`).
    folders_missing: (Option<std::time::Instant>, std::collections::BTreeSet<String>),
    /// The wire a right-click on the canvas was on, and where the menu opened.
    wire_menu: Option<engine::Wire>,
    menu_at: egui::Pos2,
    /// A parameter shown in Perform being renamed: node, port, text.
    port_renaming: Option<(u32, usize, String)>,
    /// Focus the picked node's Name field on the next frame (its menu's Rename).
    name_node: bool,
    /// The user template being renamed in New patch (its index in `templates`) and the text so far.
    template_renaming: Option<(usize, String)>,
    /// Video files' lengths in seconds, read by background threads (`App::duration`).
    durations: Arc<Mutex<HashMap<String, Option<f32>>>>,
    /// A still per video file, for its slot (`App::still`); None while it is read or if it cannot be.
    stills: Arc<Mutex<HashMap<String, Option<egui::TextureHandle>>>>,
    /// The patch nodes on screen this frame, whose pictures the render thread draws.
    visible_nodes: Vec<u32>,
    /// Control: the MIDI connections, the OSC listener and the audio input (dropping one stops
    /// it), the audio inputs to pick from and the picked one (None: the default), when each input
    /// device last sent, the wake a listener calls, a new OSC port being typed.
    midi: Vec<control::MidiInputConnection<()>>,
    /// Up when the MIDI inputs plugged in changed (`control::watch_midi`); None in tests.
    midi_changed: Option<Arc<std::sync::atomic::AtomicBool>>,
    osc: Option<control::Osc>,
    audio: Option<control::AudioStream>,
    audio_inputs: Vec<String>,
    audio_input: Option<String>,
    /// The input's block count and when it last moved, and whether a stall was said (`audio_tend`).
    audio_heard: (u64, Instant),
    audio_stalled: bool,
    devices_seen: HashMap<String, f64>,
    wake: Option<control::Wake>,
    osc_port_draft: Option<String>,
    /// Mapped values sent back to the controllers (`App::echo_mappings`, M1).
    echo: control::Echo,
    /// The phone companion's server while Settings › Phone remote is on (`companion.rs`).
    companion: companion::Companion,
    /// The envelope gates mappings hold (A1), shared with the render thread's signals.
    gates: controls::Gates,
    /// The strobe's key or pad held down: since when (the app's clock) and whether that press turned it on
    /// (`App::strobe_pressed`).
    strobe_press: Option<(f64, bool)>,
    /// A patch value (node, port) Map to control… was asked for, learnt at the next frame's start
    /// (`App::map_patch_param`).
    map_node: Option<(u32, usize)>,
    /// What Learn found that another row already uses, until the user answers.
    conflict: Option<controls::Conflict>,
    /// Mappings whose layer or group was deleted, until undo or the Agent brings it back.
    parked: Vec<controls::Parked>,
    /// The mapping table's filter (`controls::FILTERS`), its search text, and the row picked.
    mapping_filter: usize,
    mapping_find: String,
    mapping_picked: Option<usize>,
    /// A mappings file read by Load, waiting for the user to confirm it.
    pending_load: Option<Result<controls::Loaded, String>>,
    /// The last value of each control input and when it came, for the table's lamps and bars.
    input_values: HashMap<Input, (f32, f64)>,
    /// Where `--screenshot` saves a frame.
    screenshot: Option<PathBuf>,
    /// A `--script` run (`script.rs`): no benchmark offer, as in a screenshot run.
    scripted: bool,
    frame: u32,
}

impl App {
    /// An app with nothing loaded from files and no output windows, as tests use it; `main` fills in the rest.
    fn new(show: SharedShow, setup: SharedSetup, preview: Preview, (feed, inputs): (Sender<Event>, Receiver<Event>)) -> App {
        let edits = edit::Edits::new(engine::lock(&show).clone(), engine::lock(&setup).clone());
        // one live state for the app and the Lights tab (Test limits), as `start` hands both the sender's
        let lights: output::SharedLightsLive = Default::default();
        App {
            show,
            setup,
            workspace: Workspace::Perform,
            agent: Default::default(),
            jam: Default::default(),
            autopilot: Default::default(),
            preview_caption: None,
            floating: Default::default(),
            patch_at: (0, 0),
            node: None,
            wiring: None,
            checked: None,
            history: Default::default(),
            find: String::new(),
            library_tab: 0,
            mappings: controls::defaults(),
            mappings_path: "mappings.json".into(),
            mappings_written: None,
            dmx_in: None,
            dmx_listening: None,
            dmx_port_draft: None,
            dmx: Default::default(),
            learning: None,
            inputs,
            feed,
            last_input: None,
            midi_inputs: Vec::new(),
            layout_offer: None,
            venue_offer: None,
            osc_status: String::new(),
            out: Default::default(),
            capture: Default::default(),
            rigging: lights::Rigging::new(Default::default(), Default::default(), lights.clone(), Default::default(), Default::default()),
            lights,
            preview,
            gpu: None,
            gpus: Default::default(),
            monitor: None,
            view_picture: None,
            view_triangles: None,
            thumbnails: HashMap::new(),
            atlas: None,
            wanted: Default::default(),
            armed: 0,
            selected: 0,
            also_selected: Vec::new(),
            inspect: view::Inspect::Layer,
            pending: Vec::new(),
            deleting_deck: None,
            people: people::Asking::default(),
            kinect_test: None,
            cut: false,
            snapshot_pictures: HashMap::new(),
            tempo: Default::default(),
            levels: Default::default(),
            start: Instant::now(),
            path: "show.json".into(),
            setup_path: "output.json".into(),
            sends_restore: None,
            sends_kept: None,
            messages: Default::default(),
            output: None,
            screenshot: None,
            scripted: false,
            frame: 0,
            map_mode: false,
            edits,
            midi_seen: f64::NEG_INFINITY,
            osc_seen: f64::NEG_INFINITY,
            osc_port: 9000,
            fps: Vec::new(),
            hidden: Vec::new(),
            rendered: 0.0,
            gpu_times: Default::default(),
            benchmark: Default::default(),
            plugins: Default::default(),
            cpu: Default::default(),
            files_seen: Default::default(),
            gpu_problems: Vec::new(),
            media_seen: Default::default(),
            media_manager: false,
            package: None,
            packaging: None,
            keyboard: false,
            monitors: Vec::new(),
            lit: Vec::new(),
            program_room: false,
            pane_clicked: false,
            patch_back: None,
            conflict: None,
            parked: Vec::new(),
            mapping_filter: 0,
            mapping_find: String::new(),
            mapping_picked: None,
            pending_load: None,
            input_values: HashMap::new(),
            cue: None,
            clip_picked: None,
            master_picked: None,
            also_picked: Vec::new(),
            clipboard: Vec::new(),
            queued: Vec::new(),
            renaming: None,
            renamed: None,
            browser_tab: 0,
            browser_find: String::new(),
            // Favourites start folded (user, 2026-12-04): hundreds of looks below the sources
            browser_folded: ["Favourites"].into(),
            browser_fold_all: None,
            menu_find: String::new(),
            slot_rects: Vec::new(),
            three: Default::default(),
            controlled_at: f64::NEG_INFINITY,
            settings: None,
            recent: Vec::new(),
            recoverable: false,
            no_file: false,
            autosaved_at: 0.0,
            autosaved: Default::default(),
            writer: writer::Writer::default(),
            asking: None,
            quitting: false,
            prefs: Default::default(),
            settings_open: false,
            settings_category: Default::default(),
            settings_find: String::new(),
            tools_found: None,
            cameras: Default::default(),
            cameras_asked: false,
            media_filter: 0,
            media_find: String::new(),
            nodes_picked: Vec::new(),
            wiring_into: None,
            patch_view: Default::default(),
            fit: false,
            quick: None,
            boxing: None,
            node_clipboard: None,
            solo_node: None,
            monitor_patch: false,
            ramp_stop: 0,
            shader_checks: HashMap::new(),
            shader_ask: patch::ShaderAsk::default(),
            proposal: None,
            rng: graph::Rng(0x9e37_79b9_7f4a_7c15 ^ std::process::id() as u64),
            started_blank: Vec::new(),
            templates: Vec::new(),
            favourites: Vec::new(),
            lfo_presets: Vec::new(),
            taste: jam::profile::Learner::new(),
            taste_remaking: None,
            favourite_folders: Default::default(),
            favourites_open: Default::default(),
            folders: Vec::new(),
            folders_open: Default::default(),
            folder_reveal: None,
            folder_dragged: None,
            folders_missing: Default::default(),
            wire_menu: None,
            menu_at: egui::Pos2::ZERO,
            port_renaming: None,
            name_node: false,
            template_renaming: None,
            durations: Default::default(),
            stills: Default::default(),
            visible_nodes: Vec::new(),
            midi: Vec::new(),
            midi_changed: None,
            osc: None,
            audio: None,
            audio_inputs: Vec::new(),
            audio_input: None,
            audio_heard: (0, Instant::now()),
            audio_stalled: false,
            devices_seen: HashMap::new(),
            wake: None,
            osc_port_draft: None,
            echo: Default::default(),
            companion: Default::default(),
            gates: Default::default(),
            strobe_press: None,
            map_node: None,
            glide: None,
        }
    }
}

impl eframe::App for App {
    fn on_exit(&mut self) {
        let show = engine::lock(&self.show).clone();
        self.night_flush(&show);
        self.jam_log(jam::log::Event::Quit);
        // the taste and favourites last handed over, still on their way to the disk
        self.writer.flush();
        // a take or a Last still being written; a GIF of 30 s takes some seconds
        self.capture.recorder.finish_all(std::time::Duration::from_secs(30));
        // each bridge does what its When the app closes says (send dark, or nothing)
        output::lights_closing();
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.frame_ui(ui);
    }

    fn raw_input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
        damp_glide(&mut self.glide, input);
    }
}

/// How fast a trackpad glide is faded out on top of the system's own slowing, in seconds to 1/e.
/// egui passes the macOS glide through 1:1, which in the deck, the browser and the canvases
/// overshoots far past where the swipe aimed (user, 2026-11-13: "very light").
const GLIDE_FADE: f64 = 0.10;

/// Scales every glide scroll event by how long the glide has run, starting at full speed so the
/// hand-over from the fingers does not jump. Scrolling with the fingers on is left as it is.
fn damp_glide(glide: &mut Option<f64>, input: &mut egui::RawInput) {
    let now = input.time.unwrap_or(0.0);
    for event in &mut input.events {
        if let egui::Event::MouseWheel { delta, source, .. } = event {
            if *source == egui::MouseWheelSource::Momentum {
                let start = *glide.get_or_insert(now);
                *delta *= (-(now - start) / GLIDE_FADE).exp() as f32;
            } else {
                *glide = None;
            }
        }
    }
}

/// Seconds after a control input during which its changes join one undo step.
const CONTROL_GESTURE: f64 = 0.3;

impl App {
    /// One frame of the control window; apart from `eframe::App` so tests can run it.
    fn frame_ui(&mut self, ui: &mut egui::Ui) {
        profiling::scope!("frame_ui");
        // a dialog drawn before this frame's monitors still knows where they are
        std::mem::swap(&mut self.lit, &mut self.monitors);
        self.monitors.clear();
        self.taste_remade();
        crate::widgets::set_map_mode(ui.ctx(), self.map_mode);
        let (program, atlas, pictures, view) = {
            let previews = engine::lock(&self.preview);
            self.fps.clone_from(&previews.fps);
            self.hidden.clone_from(&previews.hidden);
            self.out.send_problems.clone_from(&previews.send_problems);
            self.gpu_problems.clone_from(&previews.gpu_problems);
            self.rendered = previews.rendered;
            self.view_triangles = previews.view_triangles;
            self.gpu_times.clone_from(&previews.gpu);
            (previews.program.clone(), previews.atlas.clone(), previews.pictures.clone(), previews.view.clone())
        };
        self.cpu.update(self.gpu_times.frame);
        if let Some(problem) = self.levels.take_problem() {
            self.say(Err(format!("The audio input stopped ({problem}): pick it again in Control or File › Settings…")));
        }
        self.audio_tend();
        self.companion_tend();
        self.take_pictures(program, atlas, pictures, view);
        let shown = info::current(ui.ctx());
        let look = shown.look.and_then(|_| self.shown_picture((output::CLIP_SLOT, favourites::PREVIEW)));
        info::picture(ui.ctx(), look.or_else(|| shown.source.and_then(|index| self.shown_picture((output::SOURCE_SLOT, index)))));
        self.tend_sends();
        // every writer of the frame edits this copy; `commit` publishes it at the end (edit.rs)
        let mut edit = self.begin_edit();
        profile::frame(self.frame, ui.input(|input| input.focused), &self.fps, &mut edit.show);
        let modes_were = (self.workspace, self.jam.on, self.autopilot_on());
        let (dropped, pointer): (Vec<PathBuf>, _) =
            ui.input(|input| (input.raw.dropped_files.iter().map(|file| file.path().to_path_buf()).collect(), input.pointer.latest_pos()));
        self.place_videos(&dropped, &mut edit.show, pointer);
        // Autopilot first, so a plan due this frame lands with the rest of the queue
        let beat = self.beat_now();
        self.autopilot_step(&mut edit.show, beat);
        self.launch_queued(&mut edit.show);
        self.jam_due(ui.ctx(), &mut edit.show);
        self.jam_stealing(ui.ctx());
        self.lights_tend(&mut edit.show, beat as f32);
        self.dmx_in_tend();
        if self.midi_changed.as_ref().is_some_and(|changed| changed.swap(false, std::sync::atomic::Ordering::Relaxed)) {
            self.rescan_midi();
        }
        if std::mem::take(&mut self.autopilot.landed) {
            edit.landed();
        }
        // keys count as control inputs unless typed into a text field or owned where they are pressed (keys.rs)
        let patch_was = self.patch_at;
        self.keys(ui.ctx(), &mut edit.show, &mut edit.setup);
        while let Ok(event) = self.inputs.try_recv() {
            self.controlled_at = ui.input(|input| input.time);
            self.control(event, &mut edit.show);
        }
        self.release_lost_flash(ui.ctx(), &mut edit.show);
        self.companion_act(&mut edit.show);
        self.agent_answers(ui.ctx(), &mut edit.show, &mut edit.setup);
        self.imports_done(&mut edit.show);
        self.scenes_found(&mut edit.show);
        self.capture_frame(ui.ctx(), &edit.show);
        self.draw(ui, &mut edit.show, &mut edit.setup);
        self.floating_windows(ui.ctx(), &edit.show);
        self.echo_mappings(&mut edit.show);
        self.companion_publish(&edit.show);
        self.keep_recent_colours(ui.ctx());
        self.release_lost_gates();
        profiling::scope!("after draw: commit, previews");
        self.apply_rename(&mut edit.show);
        // before a video's end or a fade changes the show by itself, which no hand did
        self.night_watch(ui.ctx(), &edit.before.0, edit.base(), &edit.show);
        let now = self.signals();
        clips::stop_finished(&mut edit.show, &now, |path| self.duration(path));
        if !std::mem::take(&mut self.cut) {
            clips::start_fades(&edit.before.0, &mut edit.show, &now, self.prefs.effect_transition);
        }
        if clips::finish_fades(&mut edit.show, &now) {
            ui.ctx().request_repaint();
        }
        // a clip held from another deck lasts until its layer plays another
        for layer in edit.show.layers.iter_mut().filter(|layer| layer.playing.is_some()) {
            layer.held = None;
        }
        self.keyboard_overview(ui.ctx());
        self.conflict_modal(ui.ctx(), &edit.show);
        self.media_window(ui.ctx(), &mut edit.show);
        self.package_window(ui.ctx(), &mut edit.show);
        self.settings_window(ui.ctx(), &mut edit.show);
        // Closing the control window ends the app and with it every output. It asks first while
        // there are unsaved changes, and always with File › Ask before quitting on (off by
        // default, user 2026-11-13: a question at every quit is one click too many for most).
        let closing = ui.input(|input| input.viewport().close_requested());
        if closing && !self.quitting && (self.prefs.ask_before_quit || self.edits.dirty) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.asking = Some(files::Ask::Quit);
        } else if closing && !self.quitting && self.capture.recorder.busy() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.quitting = true;
        }
        self.asking(ui.ctx(), &mut edit.show);
        self.benchmark_tend(&edit.show);
        self.benchmark_dialog(ui.ctx(), &mut edit.show);
        self.layout_tend();
        self.layout_dialog(ui.ctx());
        self.lfo_tend(ui.ctx(), &mut edit.show);
        self.venue_dialog(ui.ctx(), &mut edit.setup);
        self.people_dialog(ui.ctx());
        if self.quitting {
            // a take or a save still being written finishes first, said in the status bar (a GIF takes seconds)
            if self.capture.recorder.busy() {
                if closing {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
                }
                self.finish_captures_to_quit();
            } else {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        // a controller's fader sweep is a gesture like a drag: one undo step, not one per frame
        let controlled = ui.input(|input| input.time) - self.controlled_at < CONTROL_GESTURE;
        let holding = ui.input(|input| input.pointer.any_down()) || ui.ctx().text_edit_focused() || controlled || self.companion.holding()
            // a drag in the LFO editor's window, which this window's pointer does not see
            || lfo_editor::holding(ui.ctx());
        self.commit(edit, patch_was, holding);
        self.keep_mappings();
        // a question answered with Save first goes on in the next frame, which no input may bring
        if self.edits.answer_next.is_some() {
            ui.ctx().request_repaint();
        }
        self.tell_failed_writes();
        if !self.queued.is_empty() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
        }
        // a floating window in front counts as the app's: its monitor must not drop to the slow rate
        let focused = ui.ctx().input(|input| input.focused || input.raw.viewports.values().any(|viewport| viewport.focused == Some(true)));
        self.wanted.get_mut().slow = self.prefs.slow_previews && !focused;
        self.wanted.get_mut().heavy_full = !self.prefs.heavy_at_half;
        self.wanted.get_mut().master_off = !self.prefs.master_layer;
        self.wanted.get_mut().keep_size = !self.prefs.lower_over_budget;
        (self.wanted.get_mut().preview_rate, self.wanted.get_mut().unsynced) = (self.prefs.preview_rate, !self.prefs.sync_display);
        info::set_hover_help(ui.ctx(), self.prefs.hover_help);
        self.info_card(ui.ctx());
        // Settings › Booth dimming: a veil over everything the window draws, menus too; it takes no input
        if self.prefs.brightness < 1.0 {
            let veil = egui::LayerId::new(egui::Order::Debug, egui::Id::unique("booth dimming"));
            let shade = ((1.0 - self.prefs.brightness.max(crate::settings::DIMMEST)) * 255.0).round() as u8;
            ui.ctx().layer_painter(veil).rect_filled(ui.ctx().content_rect(), 0.0, egui::Color32::from_black_alpha(shade));
        }
        self.ask_for_previews(ui.ctx());
        if (self.workspace, self.jam.on, self.autopilot_on()) != modes_were {
            engine::trail::note(format!("{:?} workspace, Jam {}, Autopilot {}", self.workspace, self.jam.on, self.autopilot_on()));
        }
        // Autopilot steps in this frame, but eframe runs none while the window is covered (an output full screen
        // over it) or minimised, and no preview wakes it then: Autopilot stood still on one look (2026-11-17). The
        // command holds for the next frame only, so it goes with every one.
        if self.autopilot.on.contains(&true) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }

        // winit activates the app at launch, before eframe shows the window (after its first paint);
        // macOS 14+ activation is cooperative and the late window opened behind the others (user, 2026-12-04)
        if cfg!(target_os = "macos") && self.frame == 1 && self.screenshot.is_none() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        self.frame += 1;
        // a workspace without previews (Control) redraws only on input, so it would never get there
        if self.screenshot.is_some() {
            ui.ctx().request_repaint();
        }
        // a few frames in, so fonts are laid out and a preview has arrived
        if self.frame == 20
            && let Some(path) = self.screenshot.clone()
        {
            ui.ctx().request_screenshot(move |image| {
                let rgba: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                let size = (image.size[0] as u32, image.size[1] as u32);
                if let Err(error) = engine::save_picture(&path, size, &rgba) {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
                std::process::exit(0);
            });
        }
    }
}

impl App {
    /// Bring the textures egui knows in line with what the render thread has drawn: register new
    /// ones once, free those it dropped or that belong to an older epoch.
    fn take_pictures(
        &mut self,
        program: Option<wgpu::Texture>,
        atlas: Option<wgpu::Texture>,
        pictures: HashMap<(usize, usize), ([f32; 4], u64)>,
        view: Option<wgpu::Texture>,
    ) {
        let Some(gpu) = &self.gpu else { return };
        let mut renderer = gpu.renderer.write();
        let mut register = |texture: &wgpu::Texture| {
            renderer.register_native_texture(&gpu.device, &texture.create_view(&Default::default()), wgpu::FilterMode::Linear)
        };
        let mut gone = Vec::new();
        if let Some(texture) = program
            && self.monitor.as_ref().is_none_or(|(had, _)| *had != texture)
        {
            let id = register(&texture);
            gone.extend(self.monitor.replace((texture, id)).map(|(_, old)| old));
        }
        match view {
            Some(texture) if self.view_picture.as_ref().is_none_or(|(had, _)| *had != texture) => {
                let id = register(&texture);
                gone.extend(self.view_picture.replace((texture, id)).map(|(_, old)| old));
            }
            // not drawn: the view shows nothing rather than the object picked before
            None => gone.extend(self.view_picture.take().map(|(_, old)| old)),
            Some(_) => {}
        }
        if let Some(texture) = atlas
            && self.atlas.as_ref().is_none_or(|(had, _)| *had != texture)
        {
            let id = register(&texture);
            gone.extend(self.atlas.replace((texture, id)).map(|(_, old)| old));
        }
        // pictures of an older epoch belong to other clips (`forget_pictures`)
        let epoch = self.wanted.get_mut().epoch;
        self.thumbnails = pictures
            .into_iter()
            .filter(|(_, (_, drawn_in))| *drawn_in == epoch)
            .map(|(key, ([left, top, right, bottom], _))| (key, egui::Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom))))
            .collect();
        for id in gone {
            renderer.free_texture(&id);
        }
    }

    /// The program monitor's texture, for a frame that shows it. Asking is what makes the render
    /// thread draw it.
    fn monitor(&self) -> Option<egui::TextureId> {
        self.wanted.borrow_mut().program = true;
        self.monitor.as_ref().map(|(_, id)| *id)
    }

    /// The picture under `key` for a frame that shows it at `rect`: the atlas and the picture's
    /// place in it (`widgets::thumbnail` draws that). A clip slot's thumbnail is
    /// drawn only while one is on screen; `output::PREVIEW_SLOT` and node pictures are asked for
    /// by the patch editor (`Wanted::patch`, `Wanted::nodes`).
    fn picture(&self, ui: &egui::Ui, key: (usize, usize), rect: egui::Rect) -> Option<(egui::TextureId, egui::Rect)> {
        if key.0 < output::NODE_SLOT && ui.is_rect_visible(rect) {
            let live = match self.prefs.thumbnails {
                files::Thumbnails::Live => true,
                files::Thumbnails::Hover => ui.rect_contains_pointer(rect),
                files::Thumbnails::Still => false,
            };
            let mut wanted = self.wanted.borrow_mut();
            if live { &mut wanted.slots } else { &mut wanted.stills }.push(key);
        }
        self.shown_picture(key)
    }

    /// `picture` without asking for it.
    fn shown_picture(&self, key: (usize, usize)) -> Option<(egui::TextureId, egui::Rect)> {
        Some((self.atlas.as_ref()?.1, *self.thumbnails.get(&key)?))
    }

    /// Drop every picture: slots were renumbered, so each belongs to another clip now. The render
    /// thread drops its own on the next epoch.
    fn forget_pictures(&mut self) {
        self.wanted.get_mut().epoch += 1;
        self.thumbnails.clear();
        // a snapshot's tile is keyed by its slot, which may now hold another clip
        for (_, (_, id)) in std::mem::take(&mut self.snapshot_pictures) {
            self.free_picture(id);
        }
    }

    /// A copy of the picture under `key` as it is now, in a texture of its own: a snapshot's tile.
    fn keep_picture(&self, key: (usize, usize)) -> Option<(wgpu::Texture, egui::TextureId)> {
        let gpu = self.gpu.as_ref()?;
        let ((atlas, _), at) = (self.atlas.as_ref()?, self.thumbnails.get(&key)?);
        let copy = engine::preview_texture(&gpu.device, output::THUMBNAIL_SIZE);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        // the picture's cell: its place is given half a texel inside it
        let origin = wgpu::Origin3d { x: (at.left() * atlas.width() as f32) as u32, y: (at.top() * atlas.height() as f32) as u32, z: 0 };
        encoder.copy_texture_to_texture(wgpu::TexelCopyTextureInfo { origin, ..atlas.as_image_copy() }, copy.as_image_copy(), copy.size());
        engine::submit(&gpu.queue, [encoder.finish()]);
        let id =
            gpu.renderer.write().register_native_texture(&gpu.device, &copy.create_view(&Default::default()), wgpu::FilterMode::Linear);
        Some((copy, id))
    }

    /// Free a texture this app registered with egui.
    fn free_picture(&self, id: egui::TextureId) {
        if let Some(gpu) = &self.gpu {
            gpu.renderer.write().free_texture(&id);
        }
    }

    /// Hand the previews this frame showed to the render thread, and start the next frame's list.
    fn ask_for_previews(&mut self, ctx: &egui::Context) {
        let epoch = self.wanted.get_mut().epoch;
        let mut wanted = std::mem::replace(self.wanted.get_mut(), output::Wanted { epoch, ..Default::default() });
        wanted.at = Some(Instant::now());
        // Perform's large Program has asked for its own while it drew (`App::large_program`)
        wanted.large |= matches!(self.workspace, Workspace::Output | Workspace::Lights | Workspace::Capture)
            || self.floating.shows(floating::View::Program);
        wanted.view_program |= self.workspace == Workspace::ThreeD && self.three.composition;
        wanted.whole_program = self.floating.shows_pixels();
        let shown = info::current(ctx);
        wanted.source = shown.source;
        // the hovered favourite's picture, live like every thumbnail
        wanted.clips.extend(shown.look.map(|look| (favourites::PREVIEW, look)));
        let mut previews = engine::lock(&self.preview);
        // how evenly this window's frames come while it shows the picture, for the status file
        previews.control.mark_control(Instant::now(), wanted.program, wanted.slow);
        previews.wanted = wanted;
    }
}

pub use start::{local_clock, local_stamp};

fn main() {
    // an FFGL plugin's helper is this program again: it serves and exits before any window
    engine::ffgl::serve_if_asked();
    start::run()
}

/// An app on the demo show with no files, output windows or settings, for tests.
#[cfg(test)]
pub(crate) fn test_app(workspace: Workspace) -> App {
    let mut app = App::new(Arc::new(Mutex::new(Arc::new(Show::demo()))), Default::default(), Default::default(), channel());
    (app.workspace, app.armed, app.selected) = (workspace, 2, 1);
    (app.path, app.setup_path, app.mappings_path) = ("unused.json".into(), "unused-output.json".into(), "unused-mappings.json".into());
    app
}
