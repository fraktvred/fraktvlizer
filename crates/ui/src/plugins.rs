//! FFGL plugins in the app (`engine::ffgl`): the folders looked in, the look through them on a
//! thread (at start and on Settings › Plugins › Look again), and what it found kept in `FILE` in the
//! settings folder, so a show's plugins play at start before the look ends. That file names this
//! computer's plugins: Move to another computer never carries it (`settings/carry.rs`).
use crate::App;
use crate::benchmark::Computer;
use crate::style::{ORANGE, RED};
use eframe::egui::Color32;
use eframe::wgpu;
use engine::ffgl::{self, Found, PluginKind};
use engine::{GENERATORS, GeneratorDef};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

pub const FILE: &str = "plugins.json";
/// What each plugin costs this GPU (`Costs`), measured when first found; never carried either.
pub const COSTS: &str = "plugin_costs.json";
/// The size plugins are measured at; Jam scales a cost to the show's by pixels, as the Benchmark's.
pub const MEASURED_AT: (u32, u32) = (1920, 1080);

#[derive(Default)]
pub struct Plugins {
    /// A look through the folders is under way.
    looking: Arc<AtomicBool>,
    costs: Arc<Mutex<Costs>>,
    /// The file of the plugin being measured now.
    measuring: Arc<Mutex<Option<String>>>,
    /// three.js scenes dropped into the app, until a look has read them (`App::scenes_found`).
    arriving: Vec<Arriving>,
    /// A look asked for while one was under way, which does not know what the ask was for.
    again: bool,
}

struct Arriving {
    path: PathBuf,
    /// The slot it was dropped on, by layer and column.
    slot: Option<(usize, usize)>,
}

/// The files of the three.js scenes `show` plays, on every deck, as found on this computer, and how many
/// of them were not found.
pub(crate) fn scenes_used(show: &engine::Show, found: &[Found]) -> (Vec<PathBuf>, usize) {
    let others = show.decks.iter().enumerate().filter(|(index, _)| *index != show.deck).flat_map(|(_, deck)| &deck.clips);
    let clips = show.layers.iter().map(|layer| &layer.clips).chain(others).flatten().flatten();
    let files: std::collections::BTreeSet<String> = clips
        .filter_map(|clip| ffgl::parse(&clip.generator))
        .map(|(_, file)| file.to_string())
        .filter(|file| ffgl::is_scene(file.as_ref()))
        .collect();
    let paths: Vec<PathBuf> =
        files.iter().filter_map(|file| found.iter().find(|found| &found.file() == file)).map(|found| found.path.clone()).collect();
    let there: Vec<PathBuf> = paths.into_iter().filter(|path| path.is_file()).collect();
    let missing = files.len() - there.len();
    (there, missing)
}

/// The scenes in the media folder of the show at `path`, where Package show puts them. Scenes only: a show
/// someone sends must not bring FFGL plugins, which are programs with the run of the computer.
fn scenes_beside(path: &Path) -> Vec<PathBuf> {
    let media = crate::media::media_dir(path);
    crate::package::files_below(&media).into_iter().map(|(file, _)| media.join(file)).filter(|file| ffgl::is_scene(file)).collect()
}

impl Plugins {
    pub fn looking(&self) -> bool {
        self.looking.load(Ordering::Relaxed)
    }

    /// The plugin `file`'s GPU ms a frame at `MEASURED_AT`, or why it was not measured; None until it was.
    pub fn cost(&self, file: &str) -> Option<Result<f32, String>> {
        engine::lock(&self.costs).of.get(file).cloned()
    }

    pub fn measuring(&self) -> Option<String> {
        engine::lock(&self.measuring).clone()
    }
}

/// What plugins cost the computer they were measured on (`App::computer`): a new GPU, driver or app
/// version measures them again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Costs {
    pub computer: Computer,
    /// By file: GPU ms a frame at `MEASURED_AT`, or why it could not be measured (it did not keep up,
    /// so Jam does not offer it; Look again does not measure it again, the next start does).
    pub of: BTreeMap<String, Result<f32, String>>,
}

impl Costs {
    /// What an earlier run measured, without what failed: a computer busy for a moment fails a plugin
    /// that keeps up, and Jam never offered it again.
    fn measured(mut self) -> Costs {
        self.of.retain(|_, cost| cost.is_ok());
        self
    }
}

/// Every folder looked in, each once: the default ones (Resolume's, then the settings folder's own),
/// then those added in Settings.
pub fn folders(settings: Option<&Path>, added: &[PathBuf]) -> Vec<PathBuf> {
    let mut folders = settings.map_or_else(Vec::new, |dir| ffgl::default_folders(&ffgl::own_folder(dir)));
    for folder in added {
        if !folders.contains(folder) {
            folders.push(folder.clone());
        }
    }
    folders
}

/// The few words beside an unusable plugin's name, from its `why` (`ffgl::not_for_this_computer`,
/// the scan's mixer refusal); the whole `why` goes in its Info text.
pub fn tag(why: &str) -> &'static str {
    if why.contains("Intel Macs only") {
        "Intel only"
    } else if why.starts_with("A 32-bit plugin") {
        "32-bit"
    } else if why.contains("Windows on Arm only") {
        "Arm only"
    } else if why.contains("for macOS") {
        "macOS"
    } else if why.contains("for Windows") {
        "Windows"
    } else if why.contains("for Linux") {
        "Linux"
    } else if why.starts_with("A mixer") {
        "mixer"
    } else {
        "won't load"
    }
}

/// A plugin's name: its own, or its file's without the extension where it does not load.
pub fn name(found: &Found) -> String {
    match &found.info {
        Ok(info) => info.name.clone(),
        Err(_) if ffgl::is_scene(&found.path) => found.file(),
        Err(_) => found.path.file_stem().map_or_else(|| found.file(), |stem| stem.to_string_lossy().into_owned()),
    }
}

/// Why the plugin `file` an effect names draws nothing, as its card says it.
pub struct Trouble {
    /// The few words beside its name, and their colour: RED for missing or stopped, ORANGE for a
    /// plugin that cannot run here (nothing is broken, it is the plugin's limit).
    pub tag: &'static str,
    pub colour: Color32,
    pub why: String,
    /// It stopped while playing: Try again starts it again.
    pub stopped: bool,
    /// No plugin folder has it: Find plugin… looks for it.
    pub missing: bool,
}

pub fn trouble(file: &str) -> Option<Trouble> {
    let found = ffgl::found();
    match found.iter().find(|found| found.file() == file).map(|found| &found.info) {
        None => Some(Trouble {
            tag: "missing",
            colour: RED,
            why: format!("{file} is in no plugin folder on this computer. Find plugin… points the show at it."),
            stopped: false,
            missing: true,
        }),
        Some(Err(why)) => Some(Trouble { tag: tag(why), colour: ORANGE, why: format!("{why}."), stopped: false, missing: false }),
        Some(Ok(_)) => ffgl::problems().into_iter().find(|problem| problem.file == file).map(|problem| Trouble {
            tag: "stopped",
            colour: RED,
            why: format!("{}, so the layer plays on without it.", problem.why),
            stopped: true,
            missing: false,
        }),
    }
}

/// The plugin file a Find plugin… asked for (an effect card's or a source clip's), taken by
/// `App::find_plugin` right after each place that draws a chain (`view::chain`) or a source clip,
/// in the frame the button was clicked: the buttons sit in free functions without the app.
static FIND: Mutex<Option<String>> = Mutex::new(None);

/// Ask the person to find the missing plugin `file` (`App::find_plugin`).
pub fn find_later(file: &str) {
    *engine::lock(&FIND) = Some(file.to_string());
}

/// Every effect (a clip's, a layer's, a group's, the composition's) and every source clip in
/// `show`, on every deck, that names the plugin file `old` names `new` instead, its values and the
/// plugin's name kept; how many. shortcut: the name a show gives the plugin stays the old one, which
/// is what shows; read the new plugin's name after the look if a renamed file names another plugin.
pub fn relink(show: &mut engine::Show, old: &str, new: &str) -> usize {
    let mut changed = 0;
    let mut follow = |kind: &mut String| {
        if let Some((name, file)) = ffgl::parse(kind)
            && file == old
        {
            *kind = ffgl::kind(name, new);
            changed += 1;
        }
    };
    let shown = show.deck;
    let others = (show.decks.iter_mut().enumerate())
        .filter(|(index, _)| *index != shown)
        .flat_map(|(_, deck)| deck.clips.iter_mut().flatten().flatten());
    let clips = show.layers.iter_mut().flat_map(|layer| layer.clips.iter_mut().flatten()).chain(others);
    for clip in clips {
        follow(&mut clip.generator);
        clip.effects.iter_mut().for_each(|effect| follow(&mut effect.kind));
    }
    let chains = (show.layers.iter_mut().map(|layer| &mut layer.effects))
        .chain(show.groups.iter_mut().map(|group| &mut group.effects))
        .chain([&mut show.effects]);
    for chain in chains {
        chain.iter_mut().for_each(|effect| follow(&mut effect.kind));
    }
    changed
}

/// The effects the browser offers: the plugins found that are effects, and those that cannot run
/// here, listed with why (user, 2026-12-04: never hidden).
pub fn effects(found: &[Found]) -> impl Iterator<Item = &Found> {
    found.iter().filter(|found| found.info.as_ref().map_or(true, |info| info.kind == PluginKind::Effect))
}

/// The sources the browser offers: the plugins found that are sources (one that cannot run here is
/// listed among the effects, as its kind is unknown).
pub fn sources(found: &[Found]) -> impl Iterator<Item = &Found> {
    found.iter().filter(|found| found.info.as_ref().is_ok_and(|info| info.kind == PluginKind::Source))
}

/// `kind` kept for the rest of the run, so Jam can hold a plugin's kind among its built-in names.
/// shortcut: one string per plugin kind ever offered stays allocated, a few dozen; fine until plugins come and go by the thousand.
pub fn interned(kind: &str) -> &'static str {
    static KEPT: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut kept = engine::lock(&KEPT);
    if let Some(had) = kept.iter().find(|had| **had == kind) {
        return had;
    }
    let new: &'static str = Box::leak(kind.to_string().into_boxed_str());
    kept.push(new);
    new
}

/// The few words an effect kind goes by in a Jam tile's label: a plugin's name, not its kind string.
pub fn shown(kind: &str) -> &str {
    ffgl::parse(kind).map_or(kind, |(name, _)| name)
}

/// Each FFGL source made into a generator for Jam (`source_def`), with the places of the values Jam
/// leaves be (`fixed`) and of those read in whole steps (`jumps`); newest last.
static SOURCE_DEFS: Mutex<Vec<SourceDef>> = Mutex::new(Vec::new());

struct SourceDef {
    def: &'static GeneratorDef,
    fixed: Vec<usize>,
    stepped: Vec<usize>,
}

/// The newest stand-in made for the FFGL source `kind`, seen by `read`.
fn source<T>(kind: &str, read: impl FnOnce(&SourceDef) -> T) -> Option<T> {
    engine::lock(&SOURCE_DEFS).iter().rev().find(|source| source.def.name == kind).map(read)
}

/// The FFGL source `kind`, made from `info`, as a generator Jam and Dice read like a built-in one
/// (user, 2026-12-04: Jam moves a plugin source's own values): its values' names and defaults, no
/// WGSL, so it takes no own colours and follows no audio by itself in Jam's eyes. One per kind and
/// list of values, kept for the run, as a `GeneratorDef` is all `'static`. shortcut: a few hundred
/// bytes stay allocated per source and changed list of values; fine unless plugins change their
/// values by the thousand.
pub fn source_def(kind: &str, info: &ffgl::PluginInfo) -> &'static GeneratorDef {
    let mut kept = engine::lock(&SOURCE_DEFS);
    let same = |def: &GeneratorDef| {
        def.name == kind
            && def.params.iter().map(|(name, default)| (*name, *default)).eq(info.params.iter().map(|p| (p.name.as_str(), p.default)))
    };
    if let Some(source) = kept.iter().rev().find(|source| same(source.def)) {
        return source.def;
    }
    let params: Vec<(&'static str, f32)> =
        info.params.iter().map(|param| (&*Box::leak(param.name.clone().into_boxed_str()), param.default)).collect();
    let def: &'static GeneratorDef =
        Box::leak(Box::new(GeneratorDef { name: interned(kind), params: params.leak(), look: "", about: "", wgsl: "" }));
    let fixed = (info.params.iter().enumerate())
        .filter(|(_, param)| matches!(param.kind, ffgl::ParamKind::Event | ffgl::ParamKind::Unsupported(_)))
        .map(|(at, _)| at)
        .collect();
    let stepped = (info.params.iter().enumerate())
        .filter(|(_, param)| matches!(param.kind.reading(), Some(engine::Reading::Steps(_))))
        .map(|(at, _)| at)
        .collect();
    kept.push(SourceDef { def, fixed, stepped });
    def
}

/// The generator `name` names: a built-in one, or an FFGL source as `source_def` makes it, from the
/// plugin found here, else as it was last made (a Jam room's, a test's).
pub fn generator(name: &str) -> Option<&'static GeneratorDef> {
    if let Some(def) = GENERATORS.iter().find(|def| def.name == name) {
        return Some(def);
    }
    let (_, file) = ffgl::parse(name)?;
    if let Some((_, info)) = ffgl::usable(file).filter(|(_, info)| info.kind == PluginKind::Source) {
        return Some(source_def(name, &info));
    }
    source(name, |source| source.def)
}

/// Whether Jam and Dice leave value `index` of the generator `owner` be: an FFGL source's event (a
/// button held while over a half) or a value no slider shows (text, a file).
pub fn fixed(owner: &str, index: usize) -> bool {
    ffgl::parse(owner).is_some() && source(owner, |source| source.fixed.contains(&index)) == Some(true)
}

/// Whether value `index` of the FFGL source `owner` is read in whole steps (a whole number, a toggle, a
/// choice): the plugin never glides between them, so Jam sets no such value moving (`taste::jumps`).
pub fn jumps(owner: &str, index: usize) -> bool {
    ffgl::parse(owner).is_some() && source(owner, |source| source.stepped.contains(&index)) == Some(true)
}

impl App {
    /// The FFGL effects Jam may offer (user, 2026-12-04: like built-in effects, once measured): each
    /// usable, measured one that is not stopped, at its defaults, with its cost at `show`'s size.
    pub(crate) fn offered_plugins(&self, show: &engine::Show) -> Vec<(engine::Effect, f32)> {
        self.offered(show, PluginKind::Effect, ffgl::effect)
    }

    /// The FFGL sources Jam may offer, as `offered_plugins` the effects: as generators (`source_def`).
    pub(crate) fn offered_sources(&self, show: &engine::Show) -> Vec<(&'static GeneratorDef, f32)> {
        self.offered(show, PluginKind::Source, |file, info| source_def(&ffgl::kind(&info.name, file), info))
    }

    /// Each usable, measured plugin of `kind` that is not stopped, made by `make`, with its cost at
    /// `show`'s size.
    fn offered<T>(&self, show: &engine::Show, kind: PluginKind, make: impl Fn(&str, &ffgl::PluginInfo) -> T) -> Vec<(T, f32)> {
        let scale = show.width as f32 * show.height as f32 / (MEASURED_AT.0 as f32 * MEASURED_AT.1 as f32);
        let stopped = ffgl::problems();
        (ffgl::found().iter())
            .filter_map(|found| {
                let info = found.info.as_ref().ok().filter(|info| info.kind == kind)?;
                let file = found.file();
                let Ok(ms) = self.plugins.cost(&file)? else { return None };
                (!stopped.iter().any(|problem| problem.file == file)).then(|| (make(&file, info), ms * scale))
            })
            .collect()
    }

    /// A Find plugin… asked for this frame: the person picks the plugin; its folder is looked in from
    /// now on (Settings › Plugins), and when it is named otherwise than the show has it, every effect
    /// and clip naming the old file follows it (`relink`).
    pub(crate) fn find_plugin(&mut self, show: &mut engine::Show) {
        let Some(old) = engine::lock(&FIND).take() else { return };
        let picked = rfd::FileDialog::new()
            .set_title(format!("Find {old}"))
            .add_filter("Plugin or three.js scene", &["bundle", "dll", "so", "js"])
            .pick_file();
        // a scene is looked for by itself (`add_scene`)
        let Some((folder, new)) = picked.and_then(|path| {
            let folder = if ffgl::is_scene(&path) { path.clone() } else { path.parent()?.to_path_buf() };
            Some((folder, path.file_name()?.to_string_lossy().into_owned()))
        }) else {
            return;
        };
        if !folders(self.settings.as_deref(), &self.prefs.plugin_folders).contains(&folder) {
            self.prefs.plugin_folders.push(folder);
            self.save_settings();
        }
        let changed = if new == old { 0 } else { relink(show, &old, &new) };
        // shortcut: a look already under way misses the new folder; Look again in Settings › Plugins finds it
        self.look_for_plugins(false, &self.prefs.plugin_folders.clone());
        self.say(Ok(match changed {
            0 => format!("Looking for {new}"),
            n => format!("{n} effect{} or clip{} of {old} now play {new}", if n == 1 { "" } else { "s" }, if n == 1 { "" } else { "s" }),
        }));
    }

    /// Take in the three.js scene `path`, dropped on `slot` or beside the slots: it is looked for where
    /// it is from now on (as a plugin folder of its own; nothing is copied), and played once read.
    pub(crate) fn add_scene(&mut self, path: PathBuf, slot: Option<(usize, usize)>) {
        if !self.prefs.plugin_folders.contains(&path) {
            self.prefs.plugin_folders.push(path.clone());
            self.save_settings();
        }
        self.say(Ok(format!("Reading {}…", path.display())));
        self.plugins.arriving.push(Arriving { path, slot });
        self.look_for_plugins(false, &self.prefs.plugin_folders.clone());
    }

    /// Before the show is saved under another path: the scenes it plays out of its media folder, which is
    /// looked in only while the show lies beside it, are looked for by themselves from now on.
    pub(crate) fn keep_scenes_beside(&mut self, show: &engine::Show) {
        let media = crate::media::media_dir(&self.path);
        let (used, _) = scenes_used(show, &ffgl::found());
        let folders = &mut self.prefs.plugin_folders;
        let before = folders.len();
        for path in used.into_iter().filter(|path| path.starts_with(&media)) {
            if !folders.contains(&path) {
                folders.push(path);
            }
        }
        if folders.len() > before {
            self.save_settings();
        }
    }

    /// Put each dropped scene a look has read in its slot, in the frame's edit, so it is one undo step.
    pub(crate) fn scenes_found(&mut self, show: &mut engine::Show) {
        if self.plugins.looking() {
            return;
        }
        if std::mem::take(&mut self.plugins.again) {
            return self.look_for_plugins(false, &self.prefs.plugin_folders.clone());
        }
        if self.plugins.arriving.is_empty() {
            return;
        }
        let found = ffgl::found();
        // taken: `say` needs the whole App, and every one of them is done with
        for Arriving { path, slot } in std::mem::take(&mut self.plugins.arriving) {
            let said = arrived(show, &found, &path, slot);
            if said.is_ok() && slot.is_none() {
                self.browser_tab = 0;
            }
            self.say(said);
        }
    }

    /// Look through the plugin folders (the default ones and `added`) and the show's media folder on a
    /// thread, after the look under way if there is one. At start (`kept`), what the last look found is
    /// put in place first.
    pub fn look_for_plugins(&mut self, kept: bool, added: &[PathBuf]) {
        if self.plugins.looking.swap(true, Ordering::Relaxed) {
            self.plugins.again = true;
            return;
        }
        let dir = self.settings.clone();
        if kept
            && let Some(dir) = &dir
            && let Ok(text) = std::fs::read_to_string(dir.join(FILE))
            && let Ok(found) = serde_json::from_str::<Vec<Found>>(&text)
        {
            ffgl::set_found(found);
        }
        let computer = self.computer();
        if kept
            && let Some(dir) = &dir
            && let Ok(text) = std::fs::read_to_string(dir.join(COSTS))
            && let Ok(costs) = serde_json::from_str::<Costs>(&text)
            && costs.computer == computer
        {
            *engine::lock(&self.plugins.costs) = costs.measured();
        }
        engine::lock(&self.plugins.costs).computer = computer;
        let gpu = self.gpu.as_ref().map(|gpu| (gpu.device.clone(), gpu.queue.clone()));
        let (costs, measuring) = (self.plugins.costs.clone(), self.plugins.measuring.clone());
        let folders = folders(dir.as_deref(), added);
        let show_path = (!self.no_file).then(|| self.path.clone());
        let (looking, wake) = (self.plugins.looking.clone(), self.wake.clone());
        let started = std::thread::Builder::new().name("plugin look".into()).spawn(move || {
            // there, so Settings' Show finds the folder to drop plugins into
            if let Some(dir) = &dir {
                let _ = std::fs::create_dir_all(ffgl::own_folder(dir));
            }
            // the show's own first: of two scenes of one name it plays the one it came with
            let mut all = show_path.as_deref().map_or_else(Vec::new, scenes_beside);
            all.extend(folders);
            let found = ffgl::scan(&all, &ffgl::found());
            if let Some(dir) = &dir
                && let Ok(text) = serde_json::to_string_pretty(&found)
                && let Err(e) = engine::write_whole(&dir.join(FILE), &text)
            {
                engine::trail::warn(format!("the plugins found were not kept: {e}"));
            }
            engine::trail::note(format!("{} FFGL plugins found", found.len()));
            ffgl::set_found(found.clone());
            looking.store(false, Ordering::Relaxed);
            if let Some(wake) = &wake {
                wake();
            }
            if let Some((device, queue)) = gpu {
                measure_new(&found, &device, &queue, &costs, &measuring, dir.as_deref(), wake.as_deref());
            }
        });
        if started.is_err() {
            self.plugins.looking.store(false, Ordering::Relaxed);
        }
    }
}

/// The scene `path` as the look found it, put in `slot`: what to say.
fn arrived(show: &mut engine::Show, found: &[Found], path: &Path, slot: Option<(usize, usize)>) -> Result<String, String> {
    let file = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    // a show names a plugin by its file alone, so the first of two is the one that plays
    let first = found.iter().find(|found| found.file() == file).ok_or_else(|| format!("{} is gone", path.display()))?;
    if first.path != path {
        return Err(format!("{file} is already played from {}: rename one of the two", first.path.display()));
    }
    let info = first.info.as_ref().map_err(|why| format!("Can't play {file}: {why}"))?;
    match slot.filter(|(layer, _)| *layer < show.layers.len()) {
        Some(at) => {
            crate::clips::replace_source(show, at, engine::Clip::new(&ffgl::kind(&info.name, &file)));
            Ok(format!("Added {} to {}, column {}", info.name, show.layers[at.0].name, at.1 + 1))
        }
        None => Ok(format!("Added {} to Sources: drag it onto a slot to play it", info.name)),
    }
}

/// Measure each effect of `found` that `costs` has no cost for yet, one after another (user,
/// 2026-12-04: in the background when first found; Jam leaves a plugin out until then), keeping the
/// costs in `COSTS` after each.
#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
fn measure_new(
    found: &[Found],
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    costs: &Mutex<Costs>,
    measuring: &Mutex<Option<String>>,
    dir: Option<&Path>,
    wake: Option<&(dyn Fn() + Send + Sync)>,
) {
    let new = found.iter().filter(|found| {
        found.info.as_ref().is_ok_and(|info| info.kind != PluginKind::Mixer) && !engine::lock(costs).of.contains_key(&found.file())
    });
    for plugin in new {
        let file = plugin.file();
        *engine::lock(measuring) = Some(file.clone());
        let cost = ffgl::measure(device, queue, &plugin.path, MEASURED_AT);
        engine::trail::note(format!("ffgl: {file} measured: {cost:?}"));
        let kept = {
            let mut costs = engine::lock(costs);
            costs.of.insert(file, cost);
            serde_json::to_string_pretty(&*costs)
        };
        if let Some(dir) = dir
            && let Ok(text) = kept
            && let Err(e) = engine::write_whole(&dir.join(COSTS), &text)
        {
            engine::trail::warn(format!("the plugins' costs were not kept: {e}"));
        }
    }
    *engine::lock(measuring) = None;
    if let Some(wake) = wake {
        wake();
    }
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
fn measure_new(
    _: &[Found],
    _: &wgpu::Device,
    _: &wgpu::Queue,
    _: &Mutex<Costs>,
    _: &Mutex<Option<String>>,
    _: Option<&Path>,
    _: Option<&(dyn Fn() + Send + Sync)>,
) {
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_measure_is_not_kept_over_a_restart() {
        let of = [("Fast.dll".to_string(), Ok(1.5)), ("Late.dll".to_string(), Err("Late took longer than a frame".to_string()))];
        let costs = Costs { of: of.into(), ..Default::default() };
        let read: Costs = serde_json::from_str(&serde_json::to_string(&costs).unwrap()).unwrap();
        assert_eq!(read.measured().of, [("Fast.dll".to_string(), Ok(1.5))].into());
    }

    #[test]
    fn each_reason_a_plugin_cannot_run_gets_its_tag() {
        assert_eq!(tag("Built for Intel Macs only: ask its maker for an Apple silicon version"), "Intel only");
        assert_eq!(tag("A plugin for Windows, which cannot run on a Mac"), "Windows");
        assert_eq!(tag("A plugin for macOS, which cannot run on Windows"), "macOS");
        assert_eq!(tag("A 32-bit plugin, which cannot run in a 64-bit app: ask its maker for a 64-bit version"), "32-bit");
        assert_eq!(tag("A mixer, which takes two pictures: not offered"), "mixer");
        assert_eq!(tag("Not an FFGL plugin: the bundle holds no program"), "won't load");
    }

    /// A dropped scene is placed once it was read; one that can't run, one named as another already
    /// found, and one gone meanwhile say so and leave the show alone.
    #[test]
    fn a_dropped_scene_is_placed_or_says_why_not() {
        let at = |path: &str, info| Found { path: path.into(), modified: 0, info };
        let info = |name: &str| ffgl::PluginInfo { name: name.into(), id: "3js".into(), kind: PluginKind::Source, params: Vec::new() };
        let found = [
            at("/a/Cubes.three.js", Ok(info("Cubes"))),
            at("/b/Cubes.three.js", Ok(info("Cubes"))),
            at("/a/Bad.three.js", Err("SyntaxError: no".into())),
        ];
        let mut show = engine::Show::demo();
        let before = show.clone();
        for (path, why) in [("/b/Cubes.three.js", "/a/Cubes.three.js"), ("/a/Bad.three.js", "SyntaxError"), ("/a/Gone.three.js", "gone")] {
            let said = arrived(&mut show, &found, Path::new(path), Some((0, 0)));
            assert!(said.as_ref().is_err_and(|said| said.contains(why)), "{path}: {said:?}");
        }
        assert!(arrived(&mut show, &found, Path::new("/a/Cubes.three.js"), None).is_ok());
        assert!(show == before, "nothing was to be placed");
        arrived(&mut show, &found, Path::new("/a/Cubes.three.js"), Some((0, 0))).unwrap();
        assert_eq!(show.layers[0].clips[0].as_ref().unwrap().generator, "FFGL Cubes (Cubes.three.js)");
    }

    /// The scenes a show plays are listed for its package from every deck, each once, a lost one counted;
    /// those in a show's media folder are looked for with it, and an FFGL plugin there is not.
    #[test]
    fn a_show_s_scenes_are_packed_and_found_beside_it() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-scenes-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("media/deep")).unwrap();
        for file in ["A.three.js", "media/deep/B.three.js", "media/Evil.dll"] {
            std::fs::write(dir.join(file), b"x").unwrap();
        }
        let at = |path: PathBuf| Found { path, modified: 0, info: Err(String::new()) };
        let found = [at(dir.join("A.three.js")), at(dir.join("media/deep/B.three.js")), at(dir.join("Gone.three.js"))];
        let clip = |file: &str| Some(engine::Clip::new(&ffgl::kind("Scene", file)));
        let mut show = engine::Show::welcome();
        show.layers[0].clips[0] = clip("A.three.js");
        show.layers[0].clips[1] = clip("A.three.js");
        show.layers[0].clips[2] = clip("Aurora.bundle");
        let other = (0..show.decks.len()).find(|deck| *deck != show.deck).unwrap();
        show.decks[other].clips[0][0] = clip("B.three.js");
        show.decks[other].clips[0][1] = clip("Gone.three.js");
        assert_eq!(scenes_used(&show, &found), (vec![dir.join("A.three.js"), dir.join("media/deep/B.three.js")], 1));
        assert_eq!(scenes_beside(&dir.join("club.json")), [dir.join("media/deep/B.three.js")]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every chain and source clip, on the deck shown and the others, follows a plugin found under
    /// another file name; a plugin of the same name in another file, and built-in effects, stay.
    #[test]
    fn a_plugin_found_under_another_name_is_followed_through_the_show() {
        let old = ffgl::kind("Kaleido", "Kaleido.bundle");
        let other = ffgl::kind("Kaleido", "Kaleido Other.bundle");
        let effect = |kind: &str| engine::Effect {
            kind: kind.into(),
            params: vec![engine::Param::new(0.3)],
            enabled: true,
            colours: Vec::new(),
            device: None,
        };
        let mut show = engine::Show::new();
        show.effects = vec![effect(&old), effect("Blur")];
        let source = engine::Clip { effects: vec![effect(&old)], ..engine::Clip::new(&old) };
        show.layers = vec![engine::Layer { clips: vec![Some(source)], effects: vec![effect(&other)], ..engine::Layer::new("L", 1) }];
        // deck 0 is the one shown, whose clips are the layers'
        let deck = |clips| engine::Deck { name: String::new(), clips, autopilot: Vec::new() };
        let elsewhere = engine::Clip { effects: vec![effect(&old)], ..engine::Clip::new("Solid") };
        show.decks = vec![deck(Vec::new()), deck(vec![vec![Some(elsewhere)]])];
        assert_eq!(relink(&mut show, "Kaleido.bundle", "Kaleido 2.bundle"), 4);
        let new = ffgl::kind("Kaleido", "Kaleido 2.bundle");
        assert_eq!(show.effects[0].kind, new);
        assert_eq!(show.effects[0].params[0].value, 0.3, "values are kept");
        assert_eq!(show.effects[1].kind, "Blur");
        assert_eq!(show.layers[0].effects[0].kind, other);
        let clip = show.layers[0].clips[0].as_ref().unwrap();
        assert_eq!((clip.generator.as_str(), clip.effects[0].kind.as_str()), (new.as_str(), new.as_str()));
        assert_eq!(show.decks[1].clips[0][0].as_ref().unwrap().effects[0].kind, new);
    }

    #[test]
    fn added_folders_follow_the_defaults_once() {
        let dir = Path::new("/settings");
        let own = ffgl::own_folder(dir);
        let listed = folders(Some(dir), &[own.clone(), PathBuf::from("/vj/plugins")]);
        assert_eq!(listed.iter().filter(|folder| **folder == own).count(), 1);
        assert_eq!(listed.last(), Some(&PathBuf::from("/vj/plugins")));
    }
}
