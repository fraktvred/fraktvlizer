//! Settings › Benchmark (user 2026-11-21): what each generator and
//! effect costs this computer's GPU (`engine::benchmark::measure`), kept in `benchmark.json` in the
//! settings folder, and the room Jam leaves out picks by (`Room`). The results describe this
//! computer, so Move to another computer never carries them (`settings/carry.rs` lists its files).
use crate::App;
use crate::info::{self, Info};
use crate::style::*;
use crate::widgets::Button;
use eframe::egui::{self, Sense, Ui, Vec2};
use engine::Show;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};

pub const FILE: &str = "benchmark.json";

/// What one Jam pick may bring the forecast frame up to, as a share of the frame budget. A guess:
/// it also covers some of what a short run on a cool GPU can't see (a laptop throttling at 3 am).
pub const ROOM: f32 = 0.8;

/// What makes results stale when it changes. The composition's size does not: costs scale by pixels.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Computer {
    pub gpu: String,
    pub driver: String,
    pub version: String,
    pub heavy_at_half: bool,
}

impl Computer {
    /// What changed from `self` to `now`, as the dialog says it ("The GPU changed."); None if nothing.
    pub fn changed(&self, now: &Computer) -> Option<&'static str> {
        if self.gpu != now.gpu {
            Some("The GPU changed.")
        } else if self.driver != now.driver {
            Some("The GPU driver changed.")
        } else if self.version != now.version {
            Some("The app was updated.")
        } else if self.heavy_at_half != now.heavy_at_half {
            Some("Heavy looks changed.")
        } else {
            None
        }
    }
}

/// One finished run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Results {
    pub computer: Computer,
    /// The composition's size it measured at.
    pub size: (u32, u32),
    /// The local date it ran, "2026-11-21".
    pub date: String,
    /// GPU milliseconds per frame of each look alone, by name.
    pub costs: BTreeMap<String, f32>,
}

impl Results {
    pub fn read(dir: &Path) -> Option<Results> {
        serde_json::from_str(&std::fs::read_to_string(dir.join(FILE)).ok()?).ok()
    }

    pub fn write(&self, dir: &Path) -> std::io::Result<()> {
        engine::write_whole(&dir.join(FILE), &serde_json::to_string_pretty(self).map_err(std::io::Error::from)?)
    }

    /// How a cost measured here grows at `show`'s size.
    fn scale(&self, show: &Show) -> f32 {
        let measured = (self.size.0 as f32 * self.size.1 as f32).max(1.0);
        show.width as f32 * show.height as f32 / measured
    }

    /// The looks by cost at `show`'s size, dearest first.
    pub fn dearest(&self, show: &Show) -> Vec<(&str, f32)> {
        let scale = self.scale(show);
        let mut costs: Vec<(&str, f32)> = self.costs.iter().map(|(name, ms)| (name.as_str(), ms * scale)).collect();
        costs.sort_by(|a, b| b.1.total_cmp(&a.1));
        costs
    }

    /// How many looks Jam never offers at `show`'s size, even with nothing else playing.
    pub fn too_heavy(&self, show: &Show) -> usize {
        let budget = budget(show);
        self.dearest(show).iter().filter(|(_, ms)| !fits(0.0, *ms, budget)).count()
    }

    /// What Jam may still add to `show` while the screens' mapping costs `mapping` GPU ms a frame.
    pub fn room(&self, show: &Show, mapping: f32) -> Room {
        let scale = self.scale(show);
        let costs: Vec<(&'static str, f32)> =
            engine::benchmark::looks().filter_map(|(name, _)| self.costs.get(name).map(|ms| (name, ms * scale))).collect();
        let cost = |name: &str| costs.iter().find(|(had, _)| *had == name).map_or(0.0, |(_, ms)| *ms);
        // shortcut: groups', the composition's and outgoing transitions' effects are not counted; count them if Jam still lags
        let playing: f32 = (show.layers.iter())
            .filter_map(|layer| Some((layer, layer.clips.get(layer.playing?)?.as_ref()?)))
            .map(|(layer, clip)| {
                cost(&clip.generator) + clip.effects.iter().chain(&layer.effects).map(|effect| cost(&effect.kind)).sum::<f32>()
            })
            .sum();
        Room { forecast: playing + mapping, budget: budget(show), costs, plugins: Vec::new(), sources: Vec::new() }
    }
}

/// The app's benchmark state.
#[derive(Default)]
pub struct Benchmark {
    /// The last finished run, fresh or stale.
    pub results: Option<Results>,
    /// The dialog, while it is open.
    pub dialog: Option<Dialog>,
    /// The run under way.
    run: Option<Run>,
    /// Whether the start's offer was weighed: once, after the window's first frame.
    offered: bool,
}

/// The Benchmark dialog's states (design V1). A test may set any of them; only `Measuring` needs a run.
#[derive(Clone, Debug, PartialEq)]
pub enum Dialog {
    Offer,
    /// The look being measured is the `at`-th of `of` (from 1).
    Measuring {
        at: usize,
        of: usize,
        name: String,
    },
    Done,
    /// Nothing kept: Blackout was lifted mid-run (`lifted`), or it was cancelled or failed.
    Stopped {
        lifted: bool,
    },
}

/// A run on the "benchmark" thread.
struct Run {
    stop: Arc<AtomicBool>,
    news: mpsc::Receiver<News>,
    size: (u32, u32),
    computer: Computer,
}

enum News {
    /// Measuring the look of this index and name now.
    At(usize, &'static str),
    Measured(Vec<(String, f32)>),
}

impl App {
    /// This computer as results are keyed by: the GPU and driver in use, the app's version, Heavy looks.
    pub(crate) fn computer(&self) -> Computer {
        let info = self.gpu.as_ref().map(|gpu| gpu.adapter.get_info());
        Computer {
            gpu: info.as_ref().map_or_else(String::new, |info| info.name.clone()),
            driver: info.as_ref().map_or_else(String::new, |info| format!("{} {}", info.driver, info.driver_info).trim().to_string()),
            version: env!("CARGO_PKG_VERSION").into(),
            heavy_at_half: self.prefs.heavy_at_half,
        }
    }

    /// The results while they describe this computer.
    pub(crate) fn fresh_results(&self) -> Option<&Results> {
        self.benchmark.results.as_ref().filter(|results| results.computer.changed(&self.computer()).is_none())
    }

    /// What Jam's next round may add to `show` (`Jam::turn`): nothing left out unless Jam offers What
    /// fits and the results are fresh.
    pub(crate) fn jam_room(&self, show: &Show) -> Room {
        let room = match self.fresh_results() {
            Some(results) if self.prefs.jam_fits => results.room(show, self.gpu_times.mapping.iter().sum()),
            _ => Room::default(),
        };
        room.with_plugins(self.offered_plugins(show)).with_sources(self.offered_sources(show))
    }

    /// Once a frame, before the dialog: the start's offer, the run's news, and Blackout lifted
    /// mid-run (a MIDI, OSC or DMX mapping still can), which stops it.
    pub(crate) fn benchmark_tend(&mut self, show: &Show) {
        // after the window's first frame, once: with no fresh results unless Not now was said for this computer.
        // Never in a screenshot run or without a GPU (tests), nor during a take. Results going stale later
        // in the run (Heavy looks switched) are said in Settings, not by a dialog over it.
        if !self.benchmark.offered && self.frame > 0 {
            self.benchmark.offered = true;
            let computer = self.computer();
            let quiet = self.prefs.benchmark_asked.as_ref() == Some(&computer) || self.fresh_results().is_some();
            if !quiet && self.gpu.is_some() && self.screenshot.is_none() && !self.scripted && !self.capture.recorder.recording() {
                self.benchmark.dialog = Some(Dialog::Offer);
            }
        }
        let Some(run) = &self.benchmark.run else { return };
        if !show.master.blackout {
            run.stop.store(true, Ordering::Relaxed);
            self.benchmark.run = None;
            self.benchmark.dialog = Some(Dialog::Stopped { lifted: true });
            engine::trail::note("Benchmark stopped: Blackout lifted");
            return;
        }
        loop {
            match run.news.try_recv() {
                Ok(News::At(index, name)) => {
                    self.benchmark.dialog = Some(Dialog::Measuring { at: index + 1, of: engine::benchmark::count(), name: name.into() });
                }
                Ok(News::Measured(costs)) => return self.benchmark_finished(costs),
                Err(mpsc::TryRecvError::Empty) => return,
                // the thread ended without results: it panicked (crash.log has it)
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.benchmark.run = None;
                    self.benchmark.dialog = Some(Dialog::Stopped { lifted: false });
                    return;
                }
            }
        }
    }

    fn benchmark_finished(&mut self, costs: Vec<(String, f32)>) {
        let Some(run) = self.benchmark.run.take() else { return };
        let date: String = crate::start::local_stamp().chars().take(10).collect();
        let results = Results { computer: run.computer, size: run.size, date, costs: costs.into_iter().collect() };
        if let Some(dir) = self.settings.clone()
            && let Err(e) = results.write(&dir)
        {
            self.say(Err(format!("The benchmark holds for this session only: could not write {FILE}: {e}")));
        }
        self.benchmark.results = Some(results);
        self.benchmark.dialog = Some(Dialog::Done);
        // a finished run switches Jam to What fits (design, decided)
        self.prefs.jam_fits = true;
        self.save_settings();
        engine::trail::note("Benchmark finished");
    }

    /// Measure every look on a "benchmark" thread with an engine of its own on the shared device.
    fn benchmark_start(&mut self, ctx: &egui::Context, show: &Show) {
        let Some(gpu) = &self.gpu else { return };
        let (device, queue) = (gpu.device.clone(), gpu.queue.clone());
        let (size, heavy) = ((show.width, show.height), self.prefs.heavy_at_half);
        let (tell, news) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (stopped, ctx) = (stop.clone(), ctx.clone());
        let looks: Vec<(&'static str, bool)> = engine::benchmark::looks().collect();
        // a panic hangs up `news`, which the dialog says as Stopped (`benchmark_tend`)
        let worker = engine::worker::named("benchmark", engine::worker::After::Stop).says_itself();
        let started = worker.spawn(move || {
            let measured = engine::benchmark::measure(&device, &queue, size, heavy, &looks, |index, _| {
                let _ = tell.send(News::At(index, looks[index].0));
                ctx.request_repaint();
                !stopped.load(Ordering::Relaxed)
            });
            if let Some(costs) = measured {
                let _ = tell.send(News::Measured(costs));
                ctx.request_repaint();
            }
        });
        match started {
            Ok(_) => {
                engine::trail::note(format!("Benchmark started at {}×{}", size.0, size.1));
                self.benchmark.run = Some(Run { stop, news, size, computer: self.computer() });
                let first = engine::benchmark::looks().next().map_or("", |(name, _)| name);
                self.benchmark.dialog = Some(Dialog::Measuring { at: 1, of: engine::benchmark::count(), name: first.into() });
            }
            Err(e) => self.say(Err(format!("Could not start the benchmark: {e}"))),
        }
    }

    /// The Benchmark dialog (design V1), a `dialog::Dialog`. Its Blackout sets the live state, no
    /// undo step and no unsaved mark.
    pub(crate) fn benchmark_dialog(&mut self, ctx: &egui::Context, show: &mut Show) {
        let Some(dialog) = self.benchmark.dialog.clone() else { return };
        #[derive(Clone)]
        enum Act {
            Blackout,
            Measure,
            NotNow,
            Cancel,
            Close,
        }
        let mut act = None;
        let stale = self.benchmark.results.as_ref().and_then(|results| results.computer.changed(&self.computer()));
        let had = self.benchmark.results.is_some();
        let mut footer = crate::dialog::Footer::new();
        match &dialog {
            Dialog::Offer => footer.cancel("Not now").default("Measure", Act::Measure).enabled(show.master.blackout),
            Dialog::Measuring { .. } => footer.cancel("Cancel"),
            Dialog::Done => footer.default("Done", Act::Close),
            Dialog::Stopped { .. } => footer.cancel("Close").button("Retry", Act::Measure),
        };
        let mut window = crate::dialog::Dialog::modal("benchmark", "Benchmark", &self.lit);
        if matches!(dialog, Dialog::Measuring { .. }) {
            // while measuring only Cancel ends it: a stray Escape or click must not throw minutes away
            window = window.held();
        }
        let shown = window.show(ctx, footer, |ui| {
            let title = |ui: &mut Ui, text: &str| {
                ui.label(egui::RichText::new(text).font(medium(12.0)).color(FG));
                ui.add_space(5.0);
            };
            let text = |ui: &mut Ui, text: &str| {
                ui.label(egui::RichText::new(text).font(body(11.5)).color(DIM));
            };
            match &dialog {
                Dialog::Offer => {
                    title(ui, if had { "Measure again?" } else { "Measure this computer?" });
                    match stale {
                        Some(changed) => text(ui, &format!("{changed} Jam offers everything until then.")),
                        None => text(ui, "Jam will only pick looks this GPU plays smoothly. Takes a few minutes."),
                    }
                    if !show.master.blackout {
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            ui.label(egui::RichText::new("Needs Blackout").font(mono(12.0)).color(ORANGE));
                            if Button::new("Blackout").show(ui).clicked() {
                                act = Some(Act::Blackout);
                            }
                        });
                    }
                }
                Dialog::Measuring { at, of, name } => {
                    title(ui, "Measuring");
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let count = format!("{at} of {of}");
                        let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width() - 80.0, 6.0), Sense::hover());
                        ui.painter().rect_filled(bar, 3.0, LINE);
                        let done = bar.width() * (*at as f32 - 1.0).max(0.0) / (*of).max(1) as f32;
                        ui.painter().rect_filled(egui::Rect::from_min_size(bar.min, Vec2::new(done, bar.height())), 3.0, focus());
                        ui.label(egui::RichText::new(count).font(mono(12.0)).color(MUTE));
                    });
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(name).font(mono(12.0)).color(DIM));
                }
                Dialog::Done => {
                    title(ui, "Measured");
                    let total = self.benchmark.results.as_ref().map_or(0, |results| results.costs.len());
                    let heavy = self.benchmark.results.as_ref().map_or(0, |results| results.too_heavy(show));
                    egui::Grid::new("benchmark facts").spacing([12.0, 2.0]).show(ui, |ui| {
                        for (name, value) in [
                            ("Too heavy", format!("{heavy} of {total}")),
                            ("At", format!("{}\t{} fps", crate::widgets::size_label(show.width, show.height), show.fps)),
                        ] {
                            ui.label(egui::RichText::new(name).font(body(12.0)).color(MUTE));
                            // painted, not `show`n: a grid cell offers too little width and the row wrapped
                            let row = crate::meta::Meta::split(&value, mono(12.0), FG);
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(row.width(ui.painter()), META_HEIGHT), Sense::hover());
                            row.place(ui, rect.left_center(), egui::Align2::LEFT_CENTER);
                            ui.end_row();
                        }
                    });
                    ui.add_space(10.0);
                    text(ui, "Blackout is still on.");
                }
                Dialog::Stopped { lifted } => {
                    title(ui, "Stopped");
                    text(ui, if *lifted { "Blackout was lifted. Nothing kept." } else { "Cancelled. Nothing kept." });
                }
            }
        });
        if act.is_none() {
            act = shown.picked;
        }
        if act.is_none() && shown.cancelled {
            act = Some(match dialog {
                Dialog::Offer => Act::NotNow,
                Dialog::Measuring { .. } => Act::Cancel,
                _ => Act::Close,
            });
        }
        match act {
            None => {}
            Some(Act::Blackout) => show.master.blackout = true,
            // Retry goes back to the offer while Blackout is off, so its button is there
            Some(Act::Measure) if show.master.blackout => self.benchmark_start(ctx, show),
            Some(Act::Measure) => self.benchmark.dialog = Some(Dialog::Offer),
            Some(Act::NotNow) => {
                self.prefs.benchmark_asked = Some(self.computer());
                self.save_settings();
                self.benchmark.dialog = None;
            }
            Some(Act::Cancel) => {
                if let Some(run) = self.benchmark.run.take() {
                    run.stop.store(true, Ordering::Relaxed);
                }
                self.benchmark.dialog = Some(Dialog::Stopped { lifted: false });
            }
            Some(Act::Close) => self.benchmark.dialog = None,
        }
    }
}

impl Results {
    /// The Info View of the results (design V3): the dearest looks at `show`'s size against the
    /// frame budget, a tick at what one Jam pick may cost, orange for those Jam never offers.
    pub(crate) fn info(&self, show: &Show, now: &Computer) -> Info {
        let budget = budget(show);
        let dearest = self.dearest(show);
        let bar = |label: String, value: String, ms: f32| info::Row {
            label,
            value,
            part: Some(ms),
            colour: if fits(0.0, ms, budget) { focus() } else { ORANGE },
        };
        let mut rows: Vec<info::Row> = dearest.iter().take(4).map(|(name, ms)| bar(name.to_string(), format!("{ms:.2}"), *ms)).collect();
        if let Some((_, most)) = dearest.get(4) {
            rows.push(bar(format!("{} others", dearest.len() - 4), format!("≤ {most:.2}"), *most));
        }
        let (w, h) = self.size;
        let note = match self.computer.changed(now) {
            Some(changed) => format!("Out of date: {changed} Measured {} at {w}×{h}.", self.date),
            None => format!("{}, {}, at {w}×{h}.", self.computer.gpu, self.date),
        };
        Info {
            title: format!("Benchmark at {}×{}, budget {budget:.1} ms", show.width, show.height),
            body: note,
            chart: Some(info::Chart { history: Vec::new(), limit: budget, unit: "ms", rows, mark: Some(ROOM * budget) }),
            ..Info::default()
        }
    }
}

/// One output frame's time at the show's frame rate, in ms (as the status bar's GPU readout).
pub fn budget(show: &Show) -> f32 {
    1000.0 / show.fps.max(1) as f32
}

/// Whether a look costing `cost` ms fits on a frame forecast at `forecast` ms within `budget`. The
/// look going out is not taken off: both draw while the transition runs.
pub fn fits(forecast: f32, cost: f32, budget: f32) -> bool {
    forecast + cost <= ROOM * budget
}

/// What Jam may still add this round (`Jam::room`, taken at each new seed so the tiles on offer
/// never change under the pointer). The default leaves nothing out: no results, stale results,
/// or Settings › Jam offers › Everything.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Room {
    forecast: f32,
    budget: f32,
    /// Each look's cost at today's size; one missing (added since the run) costs 0.
    costs: Vec<(&'static str, f32)>,
    /// The FFGL effects on offer (`App::offered_plugins`), each at its defaults. Kept here, not read
    /// from `engine::ffgl::found` by Jam, so a round's tiles are made from what this room holds.
    plugins: Vec<engine::Effect>,
    /// The FFGL sources on offer (`App::offered_sources`), by kind; each made a generator by
    /// `plugins::source_def` (which keeps it), so a source's own values move as a built-in's do.
    sources: Vec<&'static str>,
}

impl Room {
    /// `self` offering `sources` as well, each with its cost, as `with_plugins` the effects.
    pub(crate) fn with_sources(mut self, sources: Vec<(&'static engine::GeneratorDef, f32)>) -> Room {
        for (def, ms) in sources {
            if !self.costs.is_empty() {
                self.costs.push((def.name, ms));
            }
            self.sources.push(def.name);
        }
        self
    }

    /// The FFGL sources on offer, as generators.
    pub(crate) fn sources(&self) -> impl Iterator<Item = &'static engine::GeneratorDef> + '_ {
        self.sources.iter().filter_map(|kind| crate::plugins::generator(kind))
    }

    /// `self` offering `plugins` as well, each with its cost at the show's size, which counts only
    /// where the built-in looks' costs do (fresh results and What fits).
    pub(crate) fn with_plugins(mut self, plugins: Vec<(engine::Effect, f32)>) -> Room {
        for (effect, ms) in plugins {
            if !self.costs.is_empty() {
                self.costs.push((crate::plugins::interned(&effect.kind), ms));
            }
            self.plugins.push(effect);
        }
        self
    }

    /// The kinds of the FFGL effects on offer.
    pub(crate) fn plugins(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.plugins.iter().map(|effect| crate::plugins::interned(&effect.kind))
    }

    /// The FFGL effect of `kind` on offer, at its defaults.
    pub(crate) fn plugin(&self, kind: &str) -> Option<&engine::Effect> {
        self.plugins.iter().find(|effect| effect.kind == kind)
    }
    fn cost(&self, name: &str) -> f32 {
        self.costs.iter().find(|(had, _)| *had == name).map_or(0.0, |(_, ms)| *ms)
    }

    /// The names of `of` that fit stacked onto `with` (the rest of the tile's clip as the tile has made
    /// it so far, so a tile's picks count together), or the cheapest alone when none does; draws no
    /// random number, so with nothing left out the tiles are exactly those without it. A stack costs
    /// the sum of its looks: measured 2026-11-22 (M3 Pro, 1080p), pairs of the dearest generators and
    /// effects came within 0.25 ms of their sum, Pixel sort a ms under it on a real picture.
    pub fn keep<'a>(&self, of: Vec<&'a str>, with: &[&str]) -> Vec<&'a str> {
        if self.costs.is_empty() {
            return of;
        }
        let forecast = self.forecast + with.iter().map(|name| self.cost(name)).sum::<f32>();
        let fit: Vec<&str> = of.iter().copied().filter(|name| fits(forecast, self.cost(name), self.budget)).collect();
        if !fit.is_empty() || of.is_empty() {
            return fit;
        }
        of.into_iter().min_by(|a, b| self.cost(a).total_cmp(&self.cost(b))).into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pick_fits_while_the_frame_stays_under_the_room() {
        // 60 fps: 16.67 ms, of which a pick may bring the frame to 13.33
        let budget = 1000.0 / 60.0;
        assert!(fits(0.0, 13.0, budget));
        assert!(!fits(0.0, 14.0, budget));
        assert!(fits(5.0, 8.0, budget));
        assert!(!fits(5.0, 9.0, budget), "what plays already counts");
    }

    fn results(costs: &[(&str, f32)]) -> Results {
        Results {
            computer: Computer::default(),
            size: (1920, 1080),
            date: "2026-11-21".into(),
            costs: costs.iter().map(|(name, ms)| (name.to_string(), *ms)).collect(),
        }
    }

    fn show(size: (u32, u32), playing: Option<&str>) -> Show {
        let mut show = Show { width: size.0, height: size.1, fps: 60, ..Show::new() };
        if let Some(generator) = playing {
            show.layers =
                vec![engine::Layer { clips: vec![Some(engine::Clip::new(generator))], playing: Some(0), ..engine::Layer::new("A", 1) }];
        }
        show
    }

    #[test]
    fn the_room_leaves_out_what_would_go_over_and_never_offers_nothing() {
        let results = results(&[("Mandelbox", 20.0), ("Plasma", 2.0), ("Rings", 6.0)]);
        let room = results.room(&show((1920, 1080), None), 0.0);
        assert_eq!(room.keep(vec!["Mandelbox", "Plasma", "Rings", "New one"], &[]), ["Plasma", "Rings", "New one"], "unmeasured costs 0");
        // Rings plays: 6 ms of the 13.3 are taken
        let room = results.room(&show((1920, 1080), Some("Rings")), 0.0);
        assert_eq!(room.keep(vec!["Mandelbox", "Plasma", "Rings"], &[]), ["Plasma", "Rings"]);
        // the screens' mapping counts too
        let room = results.room(&show((1920, 1080), Some("Rings")), 6.0);
        assert_eq!(room.keep(vec!["Mandelbox", "Rings", "Plasma"], &[]), ["Plasma"]);
        // nothing fits: the cheapest alone
        assert_eq!(room.keep(vec!["Mandelbox", "Rings"], &[]), ["Rings"]);
        assert!(room.keep(Vec::new(), &[]).is_empty());
    }

    #[test]
    fn a_pick_counts_with_what_the_tile_stacks_it_on() {
        let results = results(&[("Rings", 6.0), ("Dilate", 4.0), ("Noise mosh", 4.0), ("Hue", 0.1)]);
        let room = results.room(&show((1920, 1080), None), 0.0);
        // each fits alone, but not onto Rings and Dilate: 6 + 4 + 4 is over 13.3
        assert_eq!(room.keep(vec!["Noise mosh", "Hue"], &[]), ["Noise mosh", "Hue"]);
        assert_eq!(room.keep(vec!["Noise mosh", "Hue"], &["Rings", "Dilate"]), ["Hue"]);
        assert_eq!(Room::default().keep(vec!["Noise mosh"], &["Rings", "Dilate"]), ["Noise mosh"], "no results leave nothing out");
    }

    #[test]
    fn costs_scale_by_pixels_and_no_results_leave_nothing_out() {
        let results = results(&[("Rings", 6.0)]);
        // at 4K Rings costs four times as much: 24 ms
        assert!(results.room(&show((3840, 2160), None), 0.0).keep(vec!["Rings", "Plasma"], &[]) == ["Plasma"]);
        assert_eq!(results.too_heavy(&show((3840, 2160), None)), 1);
        assert_eq!(results.too_heavy(&show((1920, 1080), None)), 0);
        assert_eq!(Room::default().keep(vec!["Mandelbox", "Rings"], &[]), ["Mandelbox", "Rings"]);
    }

    #[test]
    fn results_go_stale_with_the_gpu_driver_version_or_heavy_looks() {
        let here = Computer { gpu: "M3".into(), driver: "1".into(), version: "0.11.0".into(), heavy_at_half: true };
        assert_eq!(here.changed(&here), None);
        assert_eq!(here.changed(&Computer { gpu: "RTX".into(), ..here.clone() }), Some("The GPU changed."));
        assert!(here.changed(&Computer { driver: "2".into(), ..here.clone() }).is_some());
        assert!(here.changed(&Computer { version: "0.12.0".into(), ..here.clone() }).is_some());
        assert!(here.changed(&Computer { heavy_at_half: false, ..here.clone() }).is_some());
    }

    /// A run as `benchmark_start` leaves it, with the thread's end of the channel handed back.
    fn running(app: &mut App) -> (mpsc::Sender<News>, Arc<AtomicBool>) {
        let (tell, news) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        app.benchmark.run = Some(Run { stop: stop.clone(), news, size: (1920, 1080), computer: app.computer() });
        app.benchmark.dialog = Some(Dialog::Measuring { at: 1, of: engine::benchmark::count(), name: "Solid".into() });
        (tell, stop)
    }

    #[test]
    fn a_run_reports_finishes_and_stops() {
        let mut app = crate::test_app(crate::Workspace::Perform);
        app.prefs.jam_fits = false;
        let mut dark = Show::new();
        dark.master.blackout = true;
        let (tell, stop) = running(&mut app);
        tell.send(News::At(4, "Rings")).unwrap();
        app.benchmark_tend(&dark);
        assert_eq!(app.benchmark.dialog, Some(Dialog::Measuring { at: 5, of: engine::benchmark::count(), name: "Rings".into() }));
        tell.send(News::Measured(vec![("Rings".into(), 3.0)])).unwrap();
        app.benchmark_tend(&dark);
        assert_eq!(app.benchmark.dialog, Some(Dialog::Done));
        assert!(app.prefs.jam_fits, "a finished run switches Jam to What fits");
        assert!(app.fresh_results().is_some_and(|results| results.costs["Rings"] == 3.0));
        assert!(!stop.load(Ordering::Relaxed));

        // Blackout lifted mid-run (a mapping still can): stopped, nothing kept
        app.benchmark.results = None;
        let (tell, stop) = running(&mut app);
        app.benchmark_tend(&Show::new());
        assert_eq!(app.benchmark.dialog, Some(Dialog::Stopped { lifted: true }));
        assert!(stop.load(Ordering::Relaxed) && app.benchmark.run.is_none());
        let _ = tell.send(News::Measured(Vec::new()));
        app.benchmark_tend(&dark);
        assert!(app.benchmark.results.is_none(), "a stopped run's results never land");

        // the thread died without results
        let (tell, _) = running(&mut app);
        drop(tell);
        app.benchmark_tend(&dark);
        assert_eq!(app.benchmark.dialog, Some(Dialog::Stopped { lifted: false }));
    }

    #[test]
    fn results_are_written_and_read_back() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-benchmark-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let written = results(&[("Rings", 6.0)]);
        written.write(&dir).unwrap();
        assert_eq!(Results::read(&dir), Some(written));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
