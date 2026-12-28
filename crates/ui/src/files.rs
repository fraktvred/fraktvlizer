//! The File menu and what it does with show, output setup and mappings files: real file dialogs
//! (`rfd`), recent shows, an autosave (every 30 seconds by default) and Recover after a crash.
//!
//! The recent list and the autosave live in the app's settings folder (`settings_dir`), never next
//! to the user's files. Tests run without one (`App::settings` is None), so they never touch it.
use crate::edit::{Cause, Load, Save};
use crate::icons::Icon;
use crate::info::Info;
use crate::{App, menu};
use eframe::egui::{self, Ui};
use engine::Show;
use output::Setup;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Shows the recent list keeps.
const RECENT: usize = 5;

/// The app's own settings folder, created on first use: Application Support on macOS, APPDATA on
/// Windows, XDG_CONFIG_HOME or ~/.config elsewhere.
pub fn settings_dir() -> Option<PathBuf> {
    let base = if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library/Application Support"))
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
    }?;
    let dir = base.join("fraktvlizer");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

/// What the autosave file holds: which show it is a copy of, and the copy.
#[derive(Serialize, Deserialize)]
pub struct Autosave {
    pub path: PathBuf,
    pub show: engine::ShowFile,
}

/// How each show's autosave files are named: `autosave-<hash>.json` (`App::autosave_file`).
pub const AUTOSAVE_PREFIX: &str = "autosave-";

/// The autosave as the writer's thread last left it, shared with the UI. Locked while a copy is
/// written and rotated, and while Save deletes the copies, so the two never interleave.
#[derive(Default)]
pub struct Autosaved {
    /// What the newest copy holds, so an unchanged show is not written (and rotated) again.
    json: String,
    /// When it was written (`App::start`'s seconds), for the status bar.
    at: Option<f64>,
    /// Counted up by each Save: a copy handed over before it is not written, or it would bring
    /// back what Save just forgot.
    saves: u64,
}

/// Settings › Thumbnails: how much GPU time the deck's clip thumbnails take.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Thumbnails {
    /// Every one on screen moves.
    Live,
    /// Only the one under the pointer moves.
    Hover,
    /// None moves; each is drawn again only when its clip changes.
    Still,
}

/// Settings › Info View: how the Info View at the left column's foot shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum InfoView {
    /// Folded to one line; a card rises over the column's foot while a control is pointed at.
    #[default]
    Rises,
    /// Always open at the column's foot, as before the UI refresh; the card's pin sets it too.
    Open,
}

/// The app's own settings, `settings.json` in the settings folder: this computer's, not the
/// show's (File › Settings…, `settings.rs`). Every field defaults, so a file from an older build
/// still loads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Closing the control window asks even with nothing unsaved.
    pub ask_before_quit: bool,
    /// A start without a show file named opens the most recent show (if it is still there)
    /// instead of the welcome show.
    pub open_last: bool,
    /// Seconds between autosaves while there are unsaved changes; 0 = off.
    pub autosave: u32,
    /// The control window's scale (egui's zoom factor).
    pub zoom: f32,
    /// Previews at `output::SLOW_RATE` while the control window has no focus.
    pub slow_previews: bool,
    /// The output windows draw in HDR where their display can (`output::Output::set_hdr`).
    pub hdr_output: bool,
    /// The heaviest 3D and fractal generators draw at half size and are scaled up
    /// (`engine::GeneratorDef::half_size`): a quarter of their GPU time, a little softer.
    pub heavy_at_half: bool,
    /// While the GPU keeps going over the frame budget, the costliest layers draw smaller
    /// (`engine::Engine::budget_ms`) until it fits; off, the output keeps the show's size and drops frames.
    pub lower_over_budget: bool,
    /// What adding, removing, reordering or switching an effect on the clip a layer plays runs
    /// (`clips::start_fades`): its own kind and time, apart from the layers' clip transitions
    /// (user, 2026-12-18); a Cut shows the change at once. Replaced the `effect_changes` switch,
    /// which ran the layer's transition; its old value is ignored on load.
    pub effect_transition: engine::Transition,
    /// The pointer hides over the output windows (`output::Output::set_cursor_hidden`).
    pub hide_cursor: bool,
    /// The audio input by name; None = the system's default.
    pub audio_input: Option<String>,
    pub osc_port: u16,
    /// The camera camera clips and Camera nodes show, by name as `engine::cameras` lists it; None = the first.
    pub camera: Option<String>,
    /// What the Agent passes to `claude --model`.
    pub model: String,
    /// The output setup and mappings files last in use: Open at start › Last show opens them too,
    /// since without them a venue's show comes back on one screen set to None.
    pub last_setup: Option<PathBuf>,
    pub last_mappings: Option<PathBuf>,
    /// How the top bar's Auto tempo listens.
    pub auto_tempo: control::AutoTempo,
    /// Steps back Undo keeps in Perform, Patch and Output (`patch::History::steps`).
    pub undo_steps: usize,
    /// Pictures a second for the preview monitor and thumbnails (`output::Wanted::preview_rate`).
    pub preview_rate: f32,
    /// Which clip thumbnails move (`App::picture`); the others stand still (`output::Wanted::stills`).
    pub thumbnails: Thumbnails,
    /// Which of the 3D tab's pictures move (source wells, New and preset tiles; `App::clip_picture`).
    pub thumbnails_3d: Thumbnails,
    /// Settings › Theme: the accent by its name in `style::ACCENTS`, so reordering the list keeps
    /// the choice; an unknown name is the first, Violet (user, 2026-11-23).
    pub accent: String,
    /// Settings › Info View (UI refresh, 2026-11-23).
    #[serde(default)]
    pub info_view: InfoView,
    /// Control's mapping table: the BUILT-IN KEYS heading folded (it starts open).
    #[serde(default)]
    pub builtins_folded: bool,
    /// Perform's MASTER lane folded to one strip (it starts open).
    #[serde(default)]
    pub master_folded: bool,
    /// The master layer in use (user, 2026-12-18): off hides the MASTER lane and the output skips the
    /// master chain, which stays in the show for when it is on again.
    pub master_layer: bool,
    /// Perform's Program under the deck, its picture's height there (none until dragged: it goes by the
    /// window), and Audio and Composition folded to a line (`view/dock.rs`; user, 2026-12-24: large and
    /// unfolded for everyone at first).
    pub program_large: bool,
    pub program_height: Option<f32>,
    /// While `program_large`: the picked clip's patch is there instead of Program, and how tall, as
    /// `program_height` (`patch/pane.rs`; user, 2026-12-28).
    pub patch_under: bool,
    pub patch_height: Option<f32>,
    pub dock_folded: bool,
    /// The first output window waits for its display (vsync); off for the least latency.
    pub sync_display: bool,
    /// Where the bass band ends and the high band begins, in Hz (`control::Levels::set_crossovers`).
    pub crossovers: [f32; 2],
    /// Seconds of taps Tap tempo averages (`control::Tempo::tap_window`).
    pub tap_window: f32,
    /// The GPU by name (`engine::Gpu::names`), opened at the next start; None = the fastest.
    pub gpu: Option<String>,
    /// Pointing at a control explains it in the Info View (`info::set_hover_help`).
    pub hover_help: bool,
    /// The control window's brightness, for a dark booth: 1 as the system draws it, down to `DIMMEST`.
    pub brightness: f32,
    /// The app starts in Blackout, so a restart mid-set never flashes a show onto the projector.
    pub dark_at_start: bool,
    /// Screens start sent nowhere, instead of going back where they were sent (`sends.rs`).
    pub screens_nowhere_at_start: bool,
    /// OSC is taken from this computer only, not the whole network (`control::listen_osc`).
    pub osc_local: bool,
    /// Where mapped values go back over OSC, "host:port" (`control::Echo::osc_to`); empty: nowhere.
    pub osc_echo: String,
    /// MIDI inputs by name not listened to (`control::listen_midi`).
    pub midi_off: Vec<String>,
    /// The camera picture's height asked of the camera, 16:9 (`engine::choose_camera_size`); None = its own.
    pub camera_height: Option<u32>,
    /// The ffmpeg program to start (`engine::program::choose_ffmpeg`); None = beside the app, else the PATH's.
    pub ffmpeg: Option<PathBuf>,
    /// FFGL plugin folders looked in besides the default ones (`engine::ffgl::default_folders`;
    /// Settings › Plugins). This computer's, never carried (`carry.rs`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub plugin_folders: Vec<PathBuf>,
    /// The Agent looks at the columns its answer made and fixes them before you see it.
    pub look_check: bool,
    /// Each Agent request carries the program picture.
    pub send_picture: bool,
    /// A MIDI knob or fader takes over a value only once it reaches it, so nothing jumps (`controls::catches`).
    pub pickup: bool,
    /// How many autosaves of each show are kept, newest first (`App::autosave_files`).
    pub autosaves_kept: usize,
    /// Beats in a bar, for every bar the app counts (`engine::set_beats_per_bar`, `control::Tempo::beats_per_bar`).
    pub beats_per_bar: u32,
    /// The Capture workspace's frame, file and folder (`capture::Prefs`).
    pub capture: crate::capture::Prefs,
    /// Autopilot's phrase lengths, Catch drops, what follows the music and Classic's Order.
    pub autopilot: crate::autopilot::Prefs,
    /// Settings › Jam offers › What fits: Jam leaves out picks the benchmark says would push the
    /// frame over its budget, while its results are fresh (`benchmark::Room`).
    pub jam_fits: bool,
    /// The computer whose Benchmark offer was answered Not now: it isn't offered by itself again
    /// until the results go stale for another. This computer's, never carried (`carry.rs`).
    pub benchmark_asked: Option<crate::benchmark::Computer>,
    /// MIDI inputs whose ready layout (lights desk D9) was offered once and answered: never asked again.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub layouts_asked: Vec<String>,
    /// The colour pickers' Recent row, newest first, at most `colour_picker::RECENT_MOST` (user, 2026-11-23:
    /// app-wide, not per show). Lives in egui's memory while the app runs (`App::keep_recent_colours`).
    pub recent_colours: Vec<[f32; 3]>,
    /// The phone companion's server runs (`companion.rs`); off by default, since its first
    /// listen can raise the system's firewall question.
    pub phone: bool,
    /// The pairing token the QR code carries; empty until the companion is first switched on.
    /// This computer's, never carried (`carry.rs`): a carried one would pair phones with two computers.
    pub phone_token: String,
    /// The floating monitors open at the last quit, by display name (`floating.rs`): this
    /// computer's displays, never carried.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub floating: Vec<crate::floating::Kept>,
    /// The people finder's model loads at start, where it is downloaded (`engine::people::load`), so People cuts
    /// out from the first frame instead of after the load's seconds (user, 2026-12-04).
    pub people_at_start: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            // user, 2026-11-16: quitting makes every output go dark
            ask_before_quit: true,
            // a restart comes back to the show, output and mappings last in use (user, 2026-11-15)
            open_last: true,
            autosave: 30,
            zoom: 1.0,
            slow_previews: true,
            hdr_output: false,
            // user, 2026-11-16: 3D looks and fractals tanked the frame rate in Jam
            heavy_at_half: true,
            lower_over_budget: true,
            // user, 2026-11-16: a Tunnel wrap coming or going jumped; 2026-12-18: the layer's
            // transition (Difference, 8 beats) was too slow for it. One beat is a guess.
            effect_transition: engine::Transition { kind: engine::TransitionKind::Fade, length: 1.0, beats: true },
            // user, 2026-11-16
            hide_cursor: true,
            audio_input: None,
            osc_port: 9000,
            camera: None,
            model: "sonnet".into(),
            last_setup: None,
            last_mappings: None,
            auto_tempo: Default::default(),
            undo_steps: crate::patch::HISTORY,
            preview_rate: output::PREVIEW_RATE,
            // user, 2026-11-16: only the hovered thumbnail moves by default, to save GPU time
            thumbnails: Thumbnails::Hover,
            // user, 2026-11-19: the 3D tab's pictures all move, apart from the deck's setting
            thumbnails_3d: Thumbnails::Live,
            accent: crate::style::ACCENTS[0].name.into(),
            info_view: InfoView::Rises,
            builtins_folded: false,
            master_folded: false,
            master_layer: true,
            program_large: true,
            program_height: None,
            patch_under: false,
            patch_height: None,
            dock_folded: false,
            sync_display: true,
            crossovers: control::CROSSOVERS,
            tap_window: control::TAP_WINDOW as f32,
            gpu: None,
            hover_help: true,
            brightness: 1.0,
            dark_at_start: false,
            screens_nowhere_at_start: false,
            osc_local: false,
            osc_echo: String::new(),
            midi_off: Vec::new(),
            camera_height: None,
            ffmpeg: None,
            plugin_folders: Vec::new(),
            look_check: true,
            send_picture: true,
            pickup: true,
            beats_per_bar: control::BEATS_PER_BAR as u32,
            autosaves_kept: 5,
            capture: Default::default(),
            autopilot: Default::default(),
            jam_fits: true,
            benchmark_asked: None,
            layouts_asked: Vec::new(),
            recent_colours: Vec::new(),
            phone: false,
            phone_token: String::new(),
            floating: Vec::new(),
            // only where the model was downloaded, which only someone who uses People did
            people_at_start: true,
        }
    }
}

/// The settings' file in the settings folder.
pub const SETTINGS_FILE: &str = "settings.json";

impl Settings {
    /// The settings in the settings folder `dir`, mended: an imported or hand-edited file may hold a
    /// zoom of 0 (egui draws nothing), a brightness of 0 (a black window) or NaN.
    pub fn read(dir: Option<&Path>) -> Settings {
        let mut prefs: Settings = read_setting(dir, SETTINGS_FILE);
        prefs.mend();
        prefs
    }

    /// Numbers that would break the window, the previews or a take back within a range that works
    /// (wider than Settings' choices, so a hand-set 1.5 zoom stays).
    pub fn mend(&mut self) {
        // the recorder divides by it
        self.capture.fps = self.capture.fps.max(1);
        let fallback = Settings::default();
        let within =
            |x: f32, range: std::ops::RangeInclusive<f32>, or: f32| if x.is_finite() { x.clamp(*range.start(), *range.end()) } else { or };
        self.zoom = within(self.zoom, 0.5..=3.0, fallback.zoom);
        self.brightness = within(self.brightness, crate::settings::DIMMEST..=1.0, fallback.brightness);
        for kept in [&mut self.program_height, &mut self.patch_height] {
            *kept = kept.filter(|height| height.is_finite()).map(|height| within(height, crate::view::PROGRAM_HEIGHTS, height));
        }
        // 0 is the output's own rate
        self.preview_rate = within(self.preview_rate, 0.0..=240.0, fallback.preview_rate);
        self.floating.iter_mut().filter_map(|kept| kept.home.as_mut()).for_each(crate::floating::Home::mend);
    }
}

/// A JSON file in the settings folder, or its default when there is none or it does not read.
/// One that does not read is copied aside first (`settings.unread.json`), since the next save
/// writes the default over it: a single value of the wrong type drops the whole file.
pub fn read_setting<T: serde::de::DeserializeOwned + Default>(dir: Option<&Path>, file: &str) -> T {
    let Some(path) = dir.map(|dir| dir.join(file)) else { return T::default() };
    let Ok(text) = std::fs::read_to_string(&path) else { return T::default() };
    serde_json::from_str(&text).unwrap_or_else(|e| {
        keep_unread(&path, &e.to_string());
        T::default()
    })
}

/// What `read_setting` could not read this run, said in the status bar by the next frame.
#[cfg(not(test))]
static UNREAD: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
// One list per test thread: every UI test's App drains the list each frame (`tell_failed_writes`),
// so with one list a test running beside another lost its message to it.
#[cfg(test)]
thread_local! {
    static UNREAD: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn with_unread<R>(f: impl FnOnce(&mut Vec<String>) -> R) -> R {
    #[cfg(not(test))]
    return f(&mut engine::lock(&UNREAD));
    #[cfg(test)]
    return UNREAD.with(|unread| f(&mut unread.borrow_mut()));
}

fn keep_unread(path: &Path, problem: &str) {
    let aside = path.with_extension("unread.json");
    let name = |path: &Path| path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let text = match std::fs::copy(path, &aside) {
        Ok(_) => format!("{} did not read ({problem}); the defaults are in use and the old file is kept as {}", name(path), name(&aside)),
        Err(e) => format!("{} did not read ({problem}) and could not be kept aside ({e}); the defaults are in use", name(path)),
    };
    engine::trail::warn(&text);
    with_unread(|unread| unread.push(text));
}

/// The files `read_setting` could not read since the last call.
pub fn take_unread() -> Vec<String> {
    with_unread(std::mem::take)
}

/// A question the app asks before it throws unsaved changes away.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    New,
    /// The first-start show with its preset deck, as an untitled show.
    Welcome,
    Open(PathBuf),
    /// Put back an autosave: 0 the newest, 1 the one before (Settings › Autosaves kept).
    Recover(usize),
    /// The control window was asked to close: asked while there are unsaved changes, and always
    /// with `App::ask_before_quit` on, since quitting makes every output go dark.
    Quit,
}

/// The most autosaves of one show that are kept (Settings › Autosaves kept at its highest).
pub const MOST_AUTOSAVES: usize = 20;

/// The autosave `back` places before the newest, `newest` being the newest's file: `.1.json`, `.2.json`…
fn older(newest: &Path, back: usize) -> PathBuf {
    if back == 0 { newest.to_path_buf() } else { newest.with_extension(format!("{back}.json")) }
}

/// On the writer's thread: `copy` as the newest autosave at `file`, the ones before moved back a
/// place, `kept` in all, unless it is what the newest holds already or a Save came after it was
/// handed over (`saves` behind). `now` is when it was asked for, for the status bar.
fn write_autosave(file: &Path, copy: &Autosave, kept: usize, state: &Mutex<Autosaved>, saves: u64, now: f64) -> std::io::Result<()> {
    let json = serde_json::to_string(copy)?;
    // held to the end, so a Save (`forget_autosave`) waits for this copy and then deletes it
    let mut state = engine::lock(state);
    // dirty stays on until Save, so an unchanged show would fill every kept place with one copy
    if state.saves != saves || json == state.json {
        return Ok(());
    }
    // written aside first: a failed write leaves the kept ones where they were, the newest still Recover's
    let next = file.with_extension("next.json");
    engine::write_whole(&next, &json)?;
    // the ones before move one place back; the oldest kept goes, and any past a lowered count
    for back in (kept..MOST_AUTOSAVES).rev() {
        let _ = std::fs::remove_file(older(file, back));
    }
    for back in (1..kept).rev() {
        let _ = std::fs::rename(older(file, back - 1), older(file, back));
    }
    std::fs::rename(&next, file)?;
    (state.json, state.at) = (json, Some(now));
    Ok(())
}

/// "2 min ago", "1 h 5 min ago", for an autosave in the Recover menu.
fn ago(seconds: u64) -> String {
    match seconds {
        0..60 => "Under a minute ago".into(),
        60..3600 => format!("{} min ago", seconds / 60),
        _ => format!("{} h {} min ago", seconds / 3600, seconds / 60 % 60),
    }
}

/// The recent list with `path` put first, without doubles, at most `RECENT` long.
pub fn remember(recent: &[PathBuf], path: &Path) -> Vec<PathBuf> {
    std::iter::once(path.to_path_buf()).chain(recent.iter().filter(|p| !same(p, path)).cloned()).take(RECENT).collect()
}

/// `path` from the root, as compared: Windows' file names ignore case, so "C:\Shows\Club.json"
/// and "c:\shows\club.json" are one file there (one autosave, one recent entry).
fn folded(path: &Path) -> Vec<u8> {
    let full = full(path);
    if cfg!(windows) { full.to_string_lossy().to_lowercase().into_bytes() } else { full.as_os_str().as_encoded_bytes().to_vec() }
}

/// Whether `a` and `b` name the same file, as far as their names tell.
pub(crate) fn same(a: &Path, b: &Path) -> bool {
    folded(a) == folded(b)
}

/// `path` from the root of the disk. Autosaves are matched to their show by this: by the path as
/// typed, a start without a file name is `show.json` in whatever folder, and an autosave of one
/// folder's `show.json` was offered for (and could be saved over) another's.
fn full(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The folder a show file's relative media paths start from (`media::with_paths_relative_to`).
pub fn show_dir(show_path: &Path) -> PathBuf {
    full(show_path).parent().map(Path::to_path_buf).unwrap_or_default()
}

fn name(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

impl App {
    fn settings_file(&self, file: &str) -> Option<PathBuf> {
        self.settings.as_ref().map(|dir| dir.join(file))
    }

    /// Read the recent list and look for an autosave of the show just opened.
    pub fn load_settings(&mut self, show: &Show) {
        self.recent = read_setting(self.settings.as_deref(), "recent.json");
        self.benchmark.results = self.settings.as_deref().and_then(crate::benchmark::Results::read);
        self.read_kept();
        self.look_for_autosave(show);
    }

    /// The templates, favourites and Jam's taste from the settings folder: at start, and after
    /// Settings › Import put others there.
    pub(crate) fn read_kept(&mut self) {
        self.templates = read_setting(self.settings.as_deref(), "templates.json");
        self.favourites = read_setting(self.settings.as_deref(), crate::favourites::FILE);
        self.favourites_without_strobe();
        self.folders = read_setting(self.settings.as_deref(), crate::folders::FILE);
        crate::folders::mend(&mut self.folders);
        self.read_lfo_presets();
        self.read_taste();
        self.jam.homes = self.taste.profile.homes();
    }

    /// Written by the settings writer: a slider drag saves every frame, and an fsync in the frame
    /// waited on the disk. A failure is said by the next frame (`tell_failed_writes`).
    pub fn save_settings(&mut self) {
        let Some(file) = self.settings_file(SETTINGS_FILE) else { return };
        let prefs = self.prefs.clone();
        self.writer.write(file, move || serde_json::to_string_pretty(&prefs));
    }

    /// Write the mappings to their file whenever they change (user, 2026-12-03: Learned rows were
    /// lost at every quit, since only Control's Save wrote them). Through the writer: a fader in
    /// the mapping inspector changes them every frame of a drag.
    pub fn keep_mappings(&mut self) {
        let Some((mappings, dmx_in)) = &self.mappings_written else { return };
        if (mappings.as_slice(), *dmx_in) == (self.mappings.as_slice(), self.dmx_in) {
            return;
        }
        let (mappings, dmx_in, path) = (self.mappings.clone(), self.dmx_in, self.mappings_path.clone());
        self.mappings_written = Some((mappings.clone(), dmx_in));
        // remembered now: `remember_files` looks for the file, which the writer may not have made yet
        let remembered = Some(full(&path));
        self.writer.run(path.clone(), move || crate::controls::save(&mappings, dmx_in, &path));
        if self.prefs.last_mappings != remembered {
            self.prefs.last_mappings = remembered;
            self.save_settings();
        }
    }

    /// Keep the output setup and mappings files in use for Open at start › Last show (a file not
    /// on the disk yet keeps the one remembered before).
    pub fn remember_files(&mut self) {
        let there = |path: &Path, before: &Option<PathBuf>| if path.exists() { Some(full(path)) } else { before.clone() };
        let setup = there(&self.setup_path, &self.prefs.last_setup);
        let mappings = there(&self.mappings_path, &self.prefs.last_mappings);
        if (&setup, &mappings) != (&self.prefs.last_setup, &self.prefs.last_mappings) {
            (self.prefs.last_setup, self.prefs.last_mappings) = (setup, mappings);
            self.save_settings();
        }
    }

    /// Whether the show just opened has an autosave with changes it lacks, and say so. At start
    /// and at every Open: asked only at start, a crash was recoverable only by starting the app
    /// again with the same path on the command line.
    fn look_for_autosave(&mut self, show: &Show) {
        // what plays alone is no change worth recovering
        self.recoverable = self.autosave().is_some_and(|saved| saved.show.into_show().saved_part() != show.saved_part());
        if self.recoverable {
            self.say(Ok(format!("The autosave of {} differs from the file: File › Recover autosave…", name(&self.path))));
        }
    }

    /// The autosave file of the show at `self.path`: one per full path (an FNV hash of it, the same in
    /// every build), so working on another show never overwrites what a crash left of this one.
    fn autosave_file(&self) -> Option<PathBuf> {
        let hash =
            folded(&self.path).iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, byte| (hash ^ *byte as u64).wrapping_mul(0x100_0000_01b3));
        self.settings_file(&format!("{AUTOSAVE_PREFIX}{hash:016x}.json"))
    }

    /// This show's newest autosave: its own file, else the one file for all shows that builds
    /// before 2026-11-13 wrote (`autosave.json`), if that is of this show.
    fn autosave(&self) -> Option<Autosave> {
        self.autosave_at(0).or_else(|| self.read_autosave(&self.settings_file("autosave.json")?))
    }

    /// The autosave `back` saves before the newest (0 is the newest) of this show.
    fn autosave_at(&self, back: usize) -> Option<Autosave> {
        self.read_autosave(self.autosave_files().get(back)?)
    }

    fn read_autosave(&self, file: &Path) -> Option<Autosave> {
        serde_json::from_str::<Autosave>(&std::fs::read_to_string(file).ok()?).ok().filter(|saved| same(&saved.path, &self.path))
    }

    /// This show's autosave files there are, newest first: `autosave-<hash>.json`, then `.1.json`, `.2.json`…
    pub(crate) fn autosave_files(&self) -> Vec<PathBuf> {
        let Some(newest) = self.autosave_file() else { return Vec::new() };
        (0..MOST_AUTOSAVES).map(|back| older(&newest, back)).take_while(|file| file.is_file()).collect()
    }

    /// Every `Settings::autosave` seconds while there are unsaved changes, a copy into the settings
    /// folder. `show` is the frame's published (mended) snapshot: the writer's thread serializes,
    /// compares, writes and rotates it (`write_autosave`), since all night under Jam or Autopilot
    /// the show is dirty and that work in the frame delayed the controller inputs landing in it.
    /// "Autosaved" and a failure are told a frame or so later.
    pub fn autosave_now(&mut self, show: Arc<Show>) {
        let now = self.start.elapsed().as_secs_f64();
        if !self.edits.dirty || self.prefs.autosave == 0 || now - self.autosaved_at < self.prefs.autosave as f64 {
            return;
        }
        self.autosaved_at = now;
        let Some(file) = self.autosave_file() else { return };
        let (path, bpm, kept) = (full(&self.path), self.bpm_now(), self.prefs.autosaves_kept.clamp(1, MOST_AUTOSAVES));
        let state = self.autosaved.clone();
        let saves = engine::lock(&state).saves;
        let to = file.clone();
        self.writer.run(file, move || {
            let copy = Autosave { path, show: engine::ShowFile { bpm: Some(bpm), ..(&*show).into() } };
            write_autosave(&to, &copy, kept, &state, saves, now)
        });
    }

    fn forget_autosave(&mut self) {
        // held while the copies go: one being written finishes first, one still waiting is not written
        let state = self.autosaved.clone();
        let mut autosaved = engine::lock(&state);
        (autosaved.json, autosaved.at) = (String::new(), None);
        autosaved.saves += 1;
        // the old one-for-all file too, while it is this show's
        if let Some(old) = self.settings_file("autosave.json")
            && std::fs::read_to_string(&old)
                .ok()
                .and_then(|text| serde_json::from_str::<Autosave>(&text).ok())
                .is_some_and(|saved| same(&saved.path, &self.path))
        {
            let _ = std::fs::remove_file(old);
        }
        for file in self.autosave_files() {
            let _ = std::fs::remove_file(file);
        }
        drop(autosaved);
        self.recoverable = false;
    }

    fn remember(&mut self, path: &Path) {
        self.recent = remember(&self.recent, path);
        self.write_recent();
    }

    pub fn write_recent(&mut self) {
        // not said when it fails: the list is a convenience, and this runs right after a Save or Open that has its own message
        if let Some(file) = self.settings_file("recent.json")
            && !self.scripted
            && let Ok(json) = serde_json::to_string(&self.recent)
        {
            let _ = engine::write_whole(&file, &json);
        }
    }

    /// The tempo playing, which a save keeps with the show.
    pub(crate) fn bpm_now(&self) -> f32 {
        engine::lock(&self.tempo).bpm as f32
    }

    /// The tempo a show was saved with, unless it keeps the one playing (`Show::keep_tempo`) or
    /// Auto is on, which finds its own.
    pub(crate) fn take_tempo(&mut self, show: &Show, bpm: Option<f32>) {
        let mut tempo = engine::lock(&self.tempo);
        if let Some(bpm) = bpm.filter(|_| !show.keep_tempo && !tempo.auto) {
            tempo.bpm = bpm as f64;
        }
    }

    /// Save the show and the output setup to their paths and remember the show as saved. The frame
    /// asks for it with `ask_save`, so it gets the committed show and setup (`edit.rs`).
    pub fn save_show(&mut self, show: &Show, setup: &Setup) {
        // nothing of this show is at the path yet (New show, or the file there could not be read):
        // a plain Save would replace whatever is there, so it asks where to
        if self.no_file {
            return self.save_show_as(show, setup);
        }
        let written = crate::media::with_paths_relative_to(show, &show_dir(&self.path));
        let said = match written.save_with_tempo(&self.path, self.bpm_now()) {
            Ok(()) => {
                self.mark_saved(show);
                self.forget_autosave();
                let path = self.path.clone();
                self.remember(&path);
                // the output goes with the show (user, 2026-11-15), so a restart brings back the whole rig
                match setup.save(&self.setup_path) {
                    Ok(()) => {
                        self.remember_files();
                        Ok(format!("Saved {} and output setup {}", name(&self.path), name(&self.setup_path)))
                    }
                    Err(e) => {
                        Err(format!("Saved {}, but could not save output setup {}: {e}", name(&self.path), self.setup_path.display()))
                    }
                }
            }
            Err(e) => Err(format!("Could not save {}: {e}", self.path.display())),
        };
        self.say(said);
    }

    /// Save the output setup to its path, or to `to` from now on.
    pub fn save_setup(&mut self, setup: &Setup, to: Option<PathBuf>) {
        if let Some(path) = to {
            self.setup_path = path;
        }
        let said = match setup.save(&self.setup_path) {
            Ok(()) => {
                self.remember_files();
                Ok(format!("Saved output setup {}", name(&self.setup_path)))
            }
            Err(e) => Err(format!("Could not save {}: {e}", self.setup_path.display())),
        };
        self.say(said);
    }

    pub fn save_show_as(&mut self, show: &Show, setup: &Setup) {
        let Some(path) = rfd::FileDialog::new().add_filter("Show", &["json", "show"]).set_file_name(name(&self.path)).save_file() else {
            return;
        };
        self.keep_scenes_beside(show);
        (self.path, self.no_file) = (path, false);
        self.save_show(show, setup);
    }

    /// Open the show at `path`; what plays stops, as on any load.
    pub fn open_show(&mut self, show: &mut Show, path: PathBuf) {
        engine::trail::note(format!("opening show {}", path.display()));
        match Show::load_with_tempo(&path) {
            Ok((loaded, bpm)) => {
                let loaded = crate::media::with_whole_paths(loaded, &show_dir(&path));
                self.replace_show(show, loaded, Cause::Load(Load::Opened { bpm }));
                (self.path, self.no_file) = (path.clone(), false);
                self.remember(&path);
                // a packaged show brings its three.js scenes in its media folder
                self.look_for_plugins(false, &self.prefs.plugin_folders.clone());
                self.say(Ok(format!("Opened {}", name(&path))));
                self.look_for_autosave(show);
            }
            Err(e) => self.say(Err(format!("Could not open {}: {e}", path.display()))),
        }
    }

    /// Do what `ask` asks, now that the user has agreed (or there was nothing unsaved).
    pub fn answer(&mut self, ask: Ask, show: &mut Show) {
        match ask {
            Ask::New | Ask::Welcome => {
                let welcome = ask == Ask::Welcome;
                let mut new = if welcome { Show::welcome() } else { Show::demo() };
                if !welcome {
                    for layer in &mut new.layers {
                        layer.clips.iter_mut().for_each(|clip| *clip = None);
                        layer.playing = None;
                    }
                    new.effects = engine::Effect::correction();
                }
                self.replace_show(show, new, Cause::Load(Load::Fresh));
                (self.path, self.no_file) = (PathBuf::from("untitled.json"), true);
                self.recoverable = false;
                self.say(Ok(if welcome { "Opened the welcome show" } else { "New show" }.into()));
            }
            Ask::Open(path) => self.open_show(show, path),
            Ask::Recover(back) => {
                if let Some(saved) = if back == 0 { self.autosave() } else { self.autosave_at(back) } {
                    let bpm = saved.show.bpm;
                    self.replace_show(show, saved.show.into_show(), Cause::Load(Load::Recovered { bpm }));
                    self.recoverable = false;
                    self.say(Ok(format!("Recovered the autosave of {}", name(&self.path))));
                }
            }
            Ask::Quit => self.quitting = true,
        }
    }

    /// Ask first if there are unsaved changes, else do it at once.
    pub fn ask(&mut self, ask: Ask, show: &mut Show) {
        if self.edits.dirty && !matches!(ask, Ask::Recover(_)) {
            self.asking = Some(ask);
        } else {
            self.answer(ask, show);
        }
    }

    pub fn pick_show(&mut self, show: &mut Show) {
        if let Some(path) = rfd::FileDialog::new().add_filter("Show", &["json", "show"]).pick_file() {
            self.ask(Ask::Open(path), show);
        }
    }

    /// The modal that asks before unsaved changes are lost.
    pub fn asking(&mut self, ctx: &egui::Context, show: &mut Show) {
        let Some(ask) = self.asking.clone() else { return };
        let quit = ask == Ask::Quit;
        let unsaved = format!("{} has changes since it was last saved. They are lost unless you save first.", name(&self.path));
        let dirty = self.edits.dirty;
        let (title, lead, text) = match (quit, dirty) {
            (true, true) => ("Quit", "Every output goes dark", unsaved),
            (true, false) => ("Quit", "Every output goes dark", String::new()),
            _ => ("Unsaved changes", "The changes will be lost", unsaved),
        };
        let mut footer = crate::dialog::Footer::new();
        footer.cancel("Cancel");
        let discard = match (quit, dirty) {
            (true, true) => "Quit without saving",
            (true, false) => "Quit",
            _ => "Discard changes",
        };
        footer.danger(discard, false);
        if dirty {
            footer.default(if quit { "Save and quit" } else { "Save first" }, true);
        }
        let shown = crate::dialog::Dialog::modal("unsaved", title, &self.lit).show(ctx, footer, |ui| crate::dialog::says(ui, lead, &text));
        let answer = if shown.cancelled { Some(None) } else { shown.picked.map(Some) };
        match answer {
            None => {}
            Some(None) => self.asking = None,
            Some(Some(save)) => {
                self.asking = None;
                // saved once the frame is committed; what was asked goes on the next frame if the save went through
                if save {
                    self.save_then(ask);
                } else {
                    self.answer(ask, show);
                }
            }
        }
    }

    pub fn file_menu(&mut self, ui: &mut Ui, show: &mut Show, setup: &mut Setup) {
        let file = name(&self.path);
        menu::icons(ui);
        if menu::item_with(ui, Icon::Plus, "New show", "⌘N", "Starts an empty show; asks first if there are unsaved changes.") {
            self.ask(Ask::New, show);
        }
        if menu::item(
            ui,
            "Open welcome show",
            "",
            "Opens the first-start show with its preset deck, untitled; asks first if there are \
             unsaved changes.",
        ) {
            self.ask(Ask::Welcome, show);
        }
        if menu::item_with(ui, Icon::Folder, "Open…", "⌘O", "Opens a show file; asks first if there are unsaved changes.") {
            self.pick_show(show);
        }
        if menu::item_with(
            ui,
            Icon::Save,
            "Save",
            "⌘S",
            &format!("Saves to {}, with what plays, and the output setup.", crate::info::literal(&file)),
        ) {
            self.ask_save(Save::Here);
        }
        if menu::item(ui, "Save as…", "⇧⌘S", "Saves to a new file and goes on working in that one.") {
            self.ask_save(Save::As);
        }
        if !self.recent.is_empty() {
            menu::separator(ui);
            menu::heading(ui, "Recent");
            for path in self.recent.clone() {
                if menu::item(ui, &name(&path), "", &crate::info::literal(&path.display().to_string())) {
                    self.ask(Ask::Open(path), show);
                }
            }
        }
        menu::separator(ui);
        if menu::item_with(ui, Icon::Picture, "Media manager…", "⇧⌘M", "Lists every file the show uses; finds and relinks missing ones.")
        {
            self.media_manager = true;
        }
        if menu::item_with(ui, Icon::Package, "Package show…", "", "Puts the show and its media folder into one zip to hand on.") {
            self.open_package();
        }
        if menu::item(ui, "Composition settings…", "", "Opens the composition inspector: name, size, frame rate, background, effects.") {
            (self.workspace, self.inspect) = (crate::Workspace::Perform, crate::view::Inspect::Composition);
        }
        menu::submenu_with(ui, Icon::Detach, "Windows", "Opens Program or Preview in a window of its own, for a second display.", |ui| {
            for view in crate::floating::View::ALL {
                let shown = self.floating.shows(view);
                if menu::choice(ui, &format!("{} in a window", view.name()), "", shown) {
                    self.floating.toggle(view);
                }
            }
        });
        let older = self.autosave_files();
        if self.recoverable && older.len() <= 1 {
            if menu::item(ui, "Recover autosave…", "", "Puts back the show as last autosaved, from after a crash or a quit without saving.")
            {
                self.ask(Ask::Recover(0), show);
            }
        } else if older.len() > 1 {
            let picked = menu::submenu(ui, "Recover autosave", "Puts back the show as one of its autosaves, newest first.", |ui| {
                let mut picked = None;
                for (back, file) in older.iter().enumerate() {
                    let age = std::fs::metadata(file).and_then(|meta| meta.modified()).ok().and_then(|at| at.elapsed().ok());
                    let label = age.map_or_else(|| "Autosave".to_string(), |age| ago(age.as_secs()));
                    if menu::item(ui, &label, "", "Puts back the show as autosaved then; Save keeps it.") {
                        picked = Some(back);
                    }
                }
                picked
            });
            if let Some(back) = picked.flatten() {
                self.ask(Ask::Recover(back), show);
            }
        } else {
            menu::disabled(ui, "Recover autosave…", "", "No autosave differs from this show, so there is nothing to recover.");
        }
        let setup_name = name(&self.setup_path);
        if menu::item(ui, "Save output setup", "", &format!("Saves screens, slices and masks to {}.", crate::info::literal(&setup_name))) {
            self.save_setup(setup, None);
        }
        if menu::item(ui, "Save output setup as…", "", "Saves the output setup to a new file and goes on in that one.")
            && let Some(path) = rfd::FileDialog::new().add_filter("Output setup", &["json"]).set_file_name(&setup_name).save_file()
        {
            self.save_setup(setup, Some(path));
        }
        if menu::item(ui, "Open output setup…", "", "Loads a venue's screens, slices and masks; [⌘Z] in Output takes it back.")
            && let Some(path) = rfd::FileDialog::new().add_filter("Output setup", &["json"]).pick_file()
        {
            let said = match Setup::load(&path) {
                Ok(loaded) => {
                    // a venue with lights but no desk of its own is offered the last venue's (Decided 10)
                    if !loaded.rig.fixtures.is_empty() && !loaded.rig.has_desk() && setup.rig.has_desk() {
                        self.venue_offer = Some((setup.rig.clone(), name(&self.setup_path)));
                    }
                    *setup = Setup { test_pattern: setup.test_pattern, identify: setup.identify, ..loaded };
                    self.setup_path = path.clone();
                    self.remember_files();
                    Ok(format!("Opened output setup {}. ⌘Z in Output undoes it.", name(&path)))
                }
                Err(e) => Err(format!("Could not open {}: {e}", path.display())),
            };
            self.say(said);
        }
        if menu::item(ui, "Open mappings…", "", "Loads a controller layout; asks first, since it replaces every row.")
            && let Some(path) = rfd::FileDialog::new().add_filter("Mappings", &["json"]).pick_file()
        {
            self.mappings_path = path;
            self.remember_files();
            // the rows in use are not that file's: never written over it before its Load is confirmed
            // shortcut: Cancel leaves the rows unwritten until Save or a Load, fine while Open… is rare
            self.mappings_written = None;
            self.pending_load = Some(
                crate::controls::read(&self.mappings_path).map_err(|e| format!("Could not open {}: {e}", self.mappings_path.display())),
            );
            self.workspace = crate::Workspace::Control; // where Load asks
        }
        menu::separator(ui);
        if menu::item_with(
            ui,
            Icon::Gear,
            "Settings…",
            "⌘,",
            "Settings of this computer (start, autosave, inputs, Agent model) and of this show.",
        ) {
            self.settings_open = true;
        }
    }

    /// The status bar's quiet line when nothing else is said: when the last autosave was.
    pub fn autosave_note(&self) -> Option<Info> {
        let at = engine::lock(&self.autosaved).at?;
        let minutes = ((self.start.elapsed().as_secs_f64() - at) / 60.0).floor();
        let when = if minutes < 1.0 { "just now".to_string() } else { format!("{minutes:.0} min ago") };
        Some(Info::new(format!("Autosaved {when}"), crate::info::text("unsaved").body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A settings file that does not read is kept aside and said, not left for the next save to overwrite.
    #[test]
    fn a_settings_file_that_does_not_read_is_kept_aside() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-unread-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("settings.json"), r#"{"autosave": "often"}"#).unwrap();
        let read: Settings = read_setting(Some(&dir), "settings.json");
        assert_eq!(read, Settings::default());
        assert_eq!(std::fs::read_to_string(dir.join("settings.unread.json")).unwrap(), r#"{"autosave": "often"}"#);
        assert!(take_unread().iter().any(|text| text.contains("settings.unread.json")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A hand-edited or imported settings file can't zoom the window to nothing or turn it black.
    #[test]
    fn settings_read_are_mended() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-mended-settings-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(SETTINGS_FILE), r#"{"zoom": 0, "brightness": -1, "preview_rate": 1e9, "capture": {"fps": 0}}"#).unwrap();
        let read = Settings::read(Some(&dir));
        assert_eq!((read.zoom, read.brightness, read.preview_rate, read.capture.fps), (0.5, crate::settings::DIMMEST, 240.0, 1));
        let mut sound = Settings::default();
        sound.mend();
        assert_eq!(sound, Settings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_recent_list_puts_the_newest_first_once() {
        let recent: Vec<PathBuf> = ["a", "b", "c", "d", "e"].iter().map(PathBuf::from).collect();
        assert_eq!(remember(&recent, Path::new("c")), ["c", "a", "b", "d", "e"].iter().map(PathBuf::from).collect::<Vec<_>>());
        assert_eq!(remember(&recent, Path::new("f")).len(), RECENT);
    }

    /// Autosaves and recents match a show by its file from the root: a typed relative path is the
    /// same file, one folder's `show.json` is not another's, and case matters only off Windows.
    #[test]
    fn a_show_is_matched_by_its_whole_path() {
        let here = std::env::current_dir().unwrap();
        assert!(same(Path::new("show.json"), &here.join("show.json")), "relative and absolute");
        assert!(!same(&here.join("a").join("show.json"), &here.join("b").join("show.json")), "another folder's show.json");
        assert_eq!(same(&here.join("Club.json"), &here.join("club.json")), cfg!(windows), "case folds on Windows only");
        let recent = vec![here.join("Club.json")];
        assert_eq!(remember(&recent, &here.join("club.json")).len(), if cfg!(windows) { 1 } else { 2 }, "one recent entry per file");
    }

    /// Save asks where to after New show: a plain Save would write over whatever `untitled.json` is there.
    #[test]
    fn a_new_show_has_no_file_of_its_own() {
        let mut app = crate::test_app(crate::Workspace::Perform);
        let mut show = Show::demo();
        assert!(!app.no_file);
        app.answer(Ask::New, &mut show);
        assert!(app.no_file && show.layers.iter().all(|layer| layer.clips.iter().all(Option::is_none)));
        app.answer(Ask::Welcome, &mut show);
        // ids are new each time a show is made
        let names = |show: &Show| show.layers.iter().map(|layer| (layer.name.clone(), layer.clips.clone())).collect::<Vec<_>>();
        assert!(app.no_file && names(&show) == names(&Show::welcome()));
    }
}
