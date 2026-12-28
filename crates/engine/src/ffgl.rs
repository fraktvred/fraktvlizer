//! FFGL plugins (Resolume's FreeFrame GL 2): effects and sources other people build, run on the
//! show's frames.
//!
//! Each plugin runs in a helper process of its own (user, 2026-12-04), so a plugin that crashes
//! or hangs stops only itself and the show plays on. The helper is this same program started with
//! `HOST_FLAG` (`serve_if_asked`, first thing in `main`), so a release bundles nothing new. On
//! macOS (`host`, `helper`): the helper holds an OpenGL 4.1 context and the plugin; the frames
//! cross as IOSurfaces both Metal and OpenGL see as textures, handed to the helper as mach ports
//! (`mach`; an IOSurface's global id needs the deprecated `kIOSurfaceIsGlobal`, which any process
//! could read), and the helper's stdin and stdout carry the rest as JSON lines (`ToHost`,
//! `FromHost`). On Windows and Linux (2026-12-04, `vulkan`, `memory`): wgpu's Vulkan device exports
//! each picture's memory, as an NT handle the app duplicates into the helper (`Handover`) on
//! Windows, as a file descriptor sent over a Unix socket (`fds`) on Linux, and the helper's OpenGL
//! (`wgl`, `egl`) takes it in (OpenGL's EXT_memory_object); the rest is as on macOS. Elsewhere
//! `serve_if_asked` refuses.
//!
//! A three.js scene (`scene`) runs in the same helper as a source, V8 in the plugin's place.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

mod scan;
pub use scan::{default_folders, not_for_this_computer, scan};

#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
mod abi;
#[cfg(target_os = "linux")]
mod egl;
#[cfg(target_os = "linux")]
mod fds;
#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
mod gl;
#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
mod helper;
#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
mod host;
#[cfg(target_os = "macos")]
mod mach;
#[cfg(any(windows, target_os = "linux"))]
mod memory;
#[cfg(target_os = "macos")]
mod metal;
#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
mod scene;
#[cfg(any(windows, target_os = "linux"))]
mod vulkan;
#[cfg(windows)]
mod wgl;

#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
pub use helper::{Health, Helper, measure};

/// The first argument that makes this program an FFGL helper; the second is where the helper takes
/// the pictures in: the mach service it checks in under on macOS, the socket it listens on on
/// Linux (on Windows only a name for it).
pub const HOST_FLAG: &str = "--ffgl-host";

/// The effect `kind` a show keeps for the plugin `name` in the file `file` (a `.bundle`'s file name,
/// not its folder, so a show finds the plugin on another computer wherever its folder is). Kept in
/// the one string the show has, so the Agent's schema, at its limit, grows by nothing.
pub fn kind(name: &str, file: &str) -> String {
    format!("FFGL {name} ({file})")
}

/// The plugin's name and file name in an effect `kind` made by `kind`; None for a built-in effect.
pub fn parse(kind: &str) -> Option<(&str, &str)> {
    let kind = kind.strip_prefix("FFGL ")?.strip_suffix(')')?;
    // the last " (" whose file closes what it opens: a second download is named "Scene (1).three.js"
    let whole = |file: &str| file.matches('(').count() == file.matches(')').count();
    kind.rmatch_indices(" (").map(|(at, opening)| (&kind[..at], &kind[at + opening.len()..])).find(|(_, file)| whole(file))
}

/// What a three.js scene's file name ends in (`scene.rs`): a source like a plugin's, found, named and
/// played as one.
const SCENE_EXTENSION: &str = ".three.js";

/// Whether `path` names a three.js scene.
pub fn is_scene(path: &Path) -> bool {
    path.to_string_lossy().to_ascii_lowercase().ends_with(SCENE_EXTENSION)
}

/// A new effect playing the plugin `info` in the file `file`, its values at the plugin's defaults.
pub fn effect(file: &str, info: &PluginInfo) -> crate::Effect {
    crate::Effect {
        kind: kind(&info.name, file),
        params: info.params.iter().map(|param| crate::Param::new(param.default)).collect(),
        enabled: true,
        colours: Vec::new(),
        device: None,
    }
}

/// A plugin file in a plugin folder, and what it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Found {
    pub path: PathBuf,
    /// When the file last changed (seconds since 1970), so a scan loads only what changed.
    pub modified: u64,
    /// What the plugin says about itself, or why it cannot be used here, in words for the person.
    pub info: Result<PluginInfo, String>,
}

impl Found {
    /// Its file name, as shows name it (`kind`).
    pub fn file(&self) -> String {
        self.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
    }
}

/// The plugins the last scan found, for the render thread to start them by file name.
static FOUND: Mutex<Vec<Found>> = Mutex::new(Vec::new());

/// Counts scans, so a plugin missing before one is looked for again after it.
static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Makes `found` the plugins the app knows (after a scan).
pub fn set_found(found: Vec<Found>) {
    *crate::lock(&FOUND) = found;
    GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn generation() -> u64 {
    GENERATION.load(std::sync::atomic::Ordering::Relaxed)
}

/// The plugins the app knows.
pub fn found() -> Vec<Found> {
    crate::lock(&FOUND).clone()
}

/// The plugin a show names by `file`, when a plugin folder has it and it loads here.
pub fn usable(file: &str) -> Option<(PathBuf, PluginInfo)> {
    let found = crate::lock(&FOUND);
    let plugin = found.iter().find(|found| found.file() == file)?;
    Some((plugin.path.clone(), plugin.info.clone().ok()?))
}

/// Why a show's plugin `file` cannot run here: not in any plugin folder, or found and unusable.
pub fn why_not(file: &str) -> String {
    let found = crate::lock(&FOUND);
    match found.iter().find(|found| found.file() == file) {
        Some(Found { info: Err(why), .. }) => why.clone(),
        Some(_) => String::new(),
        None => format!("{file} is in no plugin folder on this computer"),
    }
}

/// What went wrong with a plugin playing in the show, for the status bar and its effect's row.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    /// The plugin's file, as the show names it.
    pub file: String,
    pub why: String,
}

/// The problems of plugins playing now, as the render thread last saw them.
static PROBLEMS: Mutex<Vec<Problem>> = Mutex::new(Vec::new());

pub(crate) fn set_problems(problems: Vec<Problem>) {
    let mut kept = crate::lock(&PROBLEMS);
    if *kept != problems {
        *kept = problems;
    }
}

/// The problems of plugins playing now: a stopped plugin, one missing or unusable here.
pub fn problems() -> Vec<Problem> {
    crate::lock(&PROBLEMS).clone()
}

/// Plugins asked to start again (the effect row's Try again), by file; the render thread takes them.
static RETRY: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Start the plugin `file` again wherever it stopped.
pub fn try_again(file: &str) {
    crate::lock(&RETRY).push(file.to_string());
}

pub(crate) fn take_retries() -> Vec<String> {
    std::mem::take(&mut *crate::lock(&RETRY))
}

/// The settings folder's own plugin folder, where the app looks besides Resolume's.
pub fn own_folder(settings: &Path) -> PathBuf {
    settings.join("FFGL plugins")
}

/// What a plugin says about itself once loaded.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PluginInfo {
    pub name: String,
    /// The four characters a plugin is known by (`PluginInfoStruct::PluginUniqueID`).
    pub id: String,
    pub kind: PluginKind,
    pub params: Vec<ParamInfo>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PluginKind {
    Effect,
    Source,
    /// Mixes two inputs: not offered (the app's transitions are its own).
    Mixer,
}

/// One of a plugin's parameters, in its order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ParamInfo {
    pub name: String,
    pub kind: ParamKind,
    /// 0..1, as the show keeps every value; an option's is its choice's place (`ParamKind::to_plugin`).
    pub default: f32,
}

/// How a parameter is shown and what its 0..1 value means to the plugin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ParamKind {
    /// From `min` to `max` (FFGL 2's range; 0..1 for most, colour channels and positions).
    Number { min: f32, max: f32 },
    /// Whole numbers from `min` to `max`.
    Whole { min: f32, max: f32 },
    /// Off below a half.
    Toggle,
    /// Fires while the value is over a half (a button held).
    Event,
    /// One of named choices, each with the value the plugin takes for it.
    Choice { names: Vec<String>, values: Vec<f32> },
    /// Text, a file or a buffer: kept at the plugin's default, not shown (FFGL type number).
    Unsupported(u32),
}

impl ParamKind {
    /// The value the plugin is sent for the show's 0..1 `value`.
    pub fn to_plugin(&self, value: f32) -> f32 {
        let value = value.clamp(0.0, 1.0);
        match self {
            ParamKind::Unsupported(_) => value,
            ParamKind::Number { min, max } => min + value * (max - min),
            ParamKind::Whole { min, max } => (min + value * (max - min)).round(),
            ParamKind::Toggle | ParamKind::Event => f32::from(u8::from(value >= 0.5)),
            ParamKind::Choice { values, .. } => match values.len() {
                0 => 0.0,
                n => values[((value * (n - 1) as f32).round() as usize).min(n - 1)],
            },
        }
    }

    /// How its value box reads, agreeing with `to_plugin`; None for one not shown (`Unsupported`).
    pub fn reading(&self) -> Option<crate::Reading> {
        use crate::reading::Steps;
        Some(match self {
            ParamKind::Unsupported(_) => return None,
            ParamKind::Number { min: 0.0, max: 1.0 } => crate::Reading::Plain,
            ParamKind::Number { min, max } => crate::Reading::Range { min: *min, max: *max },
            ParamKind::Whole { min, max } => crate::Reading::Steps(Steps::round((max - min).max(1.0), *min, 1.0)),
            ParamKind::Toggle | ParamKind::Event => crate::Reading::Steps(Steps::names(&["Off", "On"])),
            ParamKind::Choice { names, .. } if names.len() > 1 => crate::Reading::Steps(Steps::names(leaked(names))),
            ParamKind::Choice { .. } => crate::Reading::Plain,
        })
    }

    /// The show's 0..1 value for a value the plugin gave (its default).
    pub fn from_plugin(&self, plugin: f32) -> f32 {
        let value = match self {
            ParamKind::Toggle | ParamKind::Event | ParamKind::Unsupported(_) => plugin,
            ParamKind::Number { min, max } | ParamKind::Whole { min, max } if max > min => (plugin - min) / (max - min),
            ParamKind::Number { .. } | ParamKind::Whole { .. } => 0.0,
            ParamKind::Choice { values, .. } => {
                let nearest = values.iter().enumerate().min_by(|a, b| (a.1 - plugin).abs().total_cmp(&(b.1 - plugin).abs()));
                match (nearest, values.len()) {
                    (Some((at, _)), n) if n > 1 => at as f32 / (n - 1) as f32,
                    _ => 0.0,
                }
            }
        };
        if value.is_finite() { value.clamp(0.0, 1.0) } else { 0.0 }
    }
}

/// `names` as a list that lives as long as the app, kept once per list: `Steps` names are `'static`.
/// shortcut: grows by each plugin's choices once (a few kilobytes), give `Reading` owned names if
/// plugins change their lists while the app runs.
fn leaked(names: &[String]) -> &'static [&'static str] {
    static KEPT: Mutex<Vec<&'static [&'static str]>> = Mutex::new(Vec::new());
    let mut kept = crate::lock(&KEPT);
    if let Some(list) = kept.iter().find(|list| list.iter().eq(names.iter())) {
        return list;
    }
    let list: &'static [&'static str] = Box::leak(names.iter().map(|name| &*Box::leak(name.clone().into_boxed_str())).collect());
    kept.push(list);
    list
}

/// What the app tells a helper, one JSON line each. (The helper and its wire are built for macOS,
/// Windows and Linux alone, hence the `allow`s off them.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(not(any(target_os = "macos", windows, target_os = "linux")), allow(dead_code))]
pub(crate) enum ToHost {
    /// Load the plugin at `path` (a `.bundle`, a `.dll`, a `.so`); answered by `Loaded` or `Failed`.
    Load { path: String },
    /// `SLOTS` input then `SLOTS` output surfaces of this size: on macOS they follow as one mach
    /// message, on Linux as one socket message, on Windows `handover` carries them. Answered by
    /// `Ready`; sent again when the size changes.
    Surfaces {
        width: u32,
        height: u32,
        #[serde(default)]
        handover: Handover,
    },
    /// Draw input surface `slot` through the plugin into output surface `slot`; answered by `Done`.
    Frame { number: u64, slot: usize, values: Vec<f32>, time: f64, bpm: f32, bar_phase: f32 },
}

/// What `Surfaces` says of the shared pictures beyond their size: on Windows each picture's memory
/// as a handle already in the helper's process, `SLOTS` inputs then `SLOTS` outputs (on Linux the
/// socket carries them); each allocation's `bytes`; the app's GPU (`vulkan::gpu`: its LUID on
/// Windows, its UUID on Linux; empty where unknown) for the helper to check its OpenGL draws on that
/// one. Empty on macOS.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Handover {
    pub handles: Vec<u64>,
    pub bytes: u64,
    pub gpu: Vec<u8>,
}

/// What a helper answers, one JSON line each.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(not(any(target_os = "macos", windows, target_os = "linux")), allow(dead_code))]
pub(crate) enum FromHost {
    Loaded(PluginInfo),
    Failed(String),
    Ready,
    /// The frame is drawn and OpenGL has finished it.
    Done {
        number: u64,
    },
}

/// Input and output surfaces each; frame n uses slot n % SLOTS. Three, so the app copies frame n
/// while the helper draws n − 1 and the layer shows n − 2, each in a surface of its own
/// (`helper.rs` says why that holds).
#[cfg_attr(not(any(target_os = "macos", windows, target_os = "linux")), allow(dead_code))]
pub(crate) const SLOTS: usize = 3;

/// Run as an FFGL helper and exit, when this program was started as one (`HOST_FLAG`); else return.
/// Called first thing in `main`, before any window or GPU.
pub fn serve_if_asked() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(HOST_FLAG) {
        return;
    }
    let service = args.next().unwrap_or_default();
    #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
    std::process::exit(host::serve(&service));
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    {
        eprintln!("FFGL plugins are not built for this system yet (service {service})");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_reach_the_plugin_in_its_own_terms() {
        let whole = ParamKind::Whole { min: 2.0, max: 10.0 };
        assert_eq!(whole.to_plugin(0.5), 6.0);
        assert_eq!(whole.from_plugin(6.0), 0.5);
        let choice = ParamKind::Choice { names: vec!["A".into(), "B".into(), "C".into()], values: vec![0.0, 0.25, 1.0] };
        assert_eq!(choice.to_plugin(0.5), 0.25);
        assert_eq!(choice.to_plugin(1.0), 1.0);
        assert_eq!(choice.from_plugin(0.25), 0.5);
        assert_eq!(ParamKind::Toggle.to_plugin(0.49), 0.0);
        assert_eq!(ParamKind::Number { min: 0.0, max: 1.0 }.from_plugin(f32::NAN), 0.0);
        assert_eq!(ParamKind::Number { min: -1.0, max: 1.0 }.to_plugin(0.25), -0.5);
        assert_eq!(ParamKind::Whole { min: 1.0, max: 1.0 }.from_plugin(1.0), 0.0);
    }

    #[test]
    fn a_kind_names_the_plugin_and_its_file() {
        let kind = kind("Kaleido (Pro)", "Kaleido Pro.bundle");
        assert_eq!(parse(&kind), Some(("Kaleido (Pro)", "Kaleido Pro.bundle")));
        assert_eq!(parse("FFGL Cubes (1) (Cubes (1).three.js)"), Some(("Cubes (1)", "Cubes (1).three.js")));
        assert_eq!(parse("Blur"), None);
        assert!(crate::EFFECTS.iter().all(|def| parse(def.name).is_none()));
    }

    #[test]
    fn messages_are_one_line_each() {
        let frame = ToHost::Frame { number: 7, slot: 1, values: vec![0.5], time: 1.5, bpm: 128.0, bar_phase: 0.25 };
        let line = serde_json::to_string(&frame).unwrap();
        assert!(!line.contains('\n'));
        assert_eq!(serde_json::from_str::<ToHost>(&line).unwrap(), frame);
    }
}
