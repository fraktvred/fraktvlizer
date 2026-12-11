//! The 24 px status bar: the last message, output problems, missing files, and the readouts
//! (frame rates, GPU and CPU time with their Info View charts, the MIDI and OSC lights).
use super::*;
use crate::messages::{Kind, Message, Open};
use crate::settings::Category;

/// The session's messages, opened from the bar's message: wide enough for most on one line.
const MESSAGES_WIDTH: f32 = 520.0;
/// Past this the list scrolls (about 18 messages).
const MESSAGES_HEIGHT: f32 = 340.0;
/// The problems behind "+n more".
const PROBLEMS_WIDTH: f32 = 420.0;

/// Below this share of the show's frame rate a frame rate is a warning, and below `FPS_BAD` an error.
const FPS_WARN: f32 = 0.9;
const FPS_BAD: f32 = 0.5;

/// How a frame rate reads against the show's `target`: `ok`, orange or red.
pub fn fps_colour(fps: f32, target: u32, ok: Color32) -> Color32 {
    let target = target.max(1) as f32;
    if fps < target * FPS_BAD {
        RED
    } else if fps < target * FPS_WARN {
        ORANGE
    } else {
        ok
    }
}

/// A status bar readout in the mono font, padded to `width` characters on the left so the bar does
/// not shift as its digits change (the right side is laid out right to left).
fn readout(ui: &mut Ui, text: &str, width: usize, colour: Color32) -> egui::Response {
    ui.add(egui::Label::new(egui::RichText::new(format!("{text:>width$}")).font(mono(11.0)).color(colour)).selectable(false))
}
/// The show's frame rates under an fps readout, on a click or a right-click.
fn rate_menu(response: &egui::Response, show: &mut Show) {
    let rates = |ui: &mut Ui, show: &mut Show| {
        for fps in crate::deck::RATES {
            if crate::menu::choice(ui, &fps.to_string(), "fps", fps == show.fps) {
                show.fps = fps;
            }
        }
    };
    egui::Popup::menu(response).width(crate::menu::WIDTH).show(|ui| rates(ui, show));
    crate::menu::context(response, |ui| rates(ui, show));
}
/// How long a MIDI or OSC light stays lit after a message.
const LIGHT: f64 = 0.15;

/// Process CPU use, measured over the last second, as a percentage of one core: all of it, the
/// control window's thread alone (`update` runs on it), and its frames; plus the last minute of
/// the process and of the GPU frame time for the Info View's graphs.
pub struct Cpu {
    since: (Instant, cpu_time::ProcessTime, cpu_time::ThreadTime),
    frames: u32,
    pub percent: f32,
    /// The control window's thread: layout, tessellation and egui's paint.
    pub main: f32,
    /// Control-window frames a second.
    pub frame_rate: f32,
    pub history: VecDeque<f32>,
    pub gpu_history: VecDeque<f32>,
}

impl Default for Cpu {
    fn default() -> Cpu {
        Cpu {
            since: (Instant::now(), cpu_time::ProcessTime::now(), cpu_time::ThreadTime::now()),
            frames: 0,
            percent: 0.0,
            main: 0.0,
            frame_rate: 0.0,
            history: VecDeque::new(),
            gpu_history: VecDeque::new(),
        }
    }
}

/// Seconds of history the Info View's graphs show.
const HISTORY: usize = 60;

impl Cpu {
    /// Once a control-window frame, on the control window's thread; `gpu` is the GPU frame time.
    pub fn update(&mut self, gpu: Option<f32>) {
        self.frames += 1;
        let wall = self.since.0.elapsed().as_secs_f32();
        if wall < 1.0 {
            return;
        }
        self.percent = self.since.1.elapsed().as_secs_f32() / wall * 100.0;
        self.main = self.since.2.elapsed().as_secs_f32() / wall * 100.0;
        self.frame_rate = self.frames as f32 / wall;
        self.frames = 0;
        self.since = (Instant::now(), cpu_time::ProcessTime::now(), cpu_time::ThreadTime::now());
        for (history, value) in [(&mut self.history, Some(self.percent)), (&mut self.gpu_history, gpu)] {
            if let Some(value) = value {
                if history.len() == HISTORY {
                    history.pop_front();
                }
                history.push_back(value);
            }
        }
    }
}

/// A light of the status bar: a small dot, `focus()` while lit, RAISED when not, RED when its input can't listen.
fn light(ui: &mut Ui, text: &str, dot: Color32, sense: Sense) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.to_string(), mono(11.0), MUTE);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(galley.size().x + 12.0, 16.0), sense);
    let top = rect.center().y - galley.size().y / 2.0;
    // the dot centres on the capitals, not the line box, whose middle sits above them
    // (Geist Mono's capitals are 0.71 em tall, and the font is drawn MONO_NUDGE lower than laid out)
    let baseline = galley.rows.first().and_then(|row| row.glyphs.first().map(|glyph| row.pos.y + glyph.pos.y));
    let caps = top + baseline.unwrap_or(galley.size().y * 0.8) + crate::style::MONO_NUDGE - 0.71 * 11.0 / 2.0;
    ui.painter().galley(Pos2::new(rect.left(), top), galley, MUTE);
    ui.painter().circle_filled(Pos2::new(rect.right() - 3.5, caps), 3.5, dot);
    response
}

/// A light's dot: `focus()` while lit.
fn lit(lit: bool) -> Color32 {
    if lit { focus() } else { RAISED }
}

/// The Info View chart of the status bar's GPU time: the frame's costliest passes and each
/// screen's mapping against the frame budget, and what it leaves out, so a low number is not read
/// as the whole app's load.
fn gpu_info(gpu: &output::GpuTimes, history: &VecDeque<f32>, budget: f32) -> Info {
    let frame = gpu.frame.unwrap_or(0.0);
    let mut passes = gpu.passes.clone();
    passes.sort_by(|a, b| b.1.total_cmp(&a.1));
    let ms = |value: f32| format!("{value:.2}");
    let mut rows: Vec<info::Row> = passes
        .iter()
        .take(3)
        .zip([GEN, FX, OP])
        .map(|((name, time), colour)| info::Row { label: name.clone(), value: ms(*time), part: Some(*time), colour })
        .collect();
    if passes.len() > 3 {
        let rest: f32 = passes[3..].iter().map(|(_, time)| time).sum();
        let label = format!("{} other passes", passes.len() - 3);
        rows.push(info::Row { label, value: ms(rest), part: Some(rest), colour: WGSL });
    }
    let mapping: f32 = gpu.mapping.iter().sum();
    let screens = gpu.mapping.len();
    let label = if screens == 1 { "Mapping".to_string() } else { format!("Mapping ({screens} screens)") };
    rows.push(info::Row { label, value: ms(mapping), part: Some(mapping), colour: focus() });
    if let Some((batch, count)) = gpu.thumbnails {
        rows.push(info::Row { label: format!("Thumbnails × {count}/s"), value: ms(batch), part: None, colour: FAINT });
    }
    Info {
        title: format!("GPU {frame:.2} of {budget:.1} ms"),
        body: "This window's drawing is not counted.".into(),
        chart: Some(info::Chart { history: history.iter().copied().collect(), limit: budget, unit: "ms", rows, mark: None }),
        ..Info::default()
    }
}

/// The Info View chart of the status bar's CPU: the control window's thread and the rest of the
/// process (output, pictures, video, the GPU driver's threads), in percent of one core.
fn cpu_info(cpu: &Cpu) -> Info {
    let rest = (cpu.percent - cpu.main).max(0.0);
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let rows = vec![
        info::Row { label: "Control window".into(), value: format!("{:.0} %", cpu.main), part: Some(cpu.main), colour: focus() },
        info::Row { label: "Output, pictures, driver".into(), value: format!("{rest:.0} %"), part: Some(rest), colour: FX },
        info::Row { label: "Window frames".into(), value: format!("{:.0}/s", cpu.frame_rate), part: None, colour: FAINT },
        info::Row {
            label: format!("Of all {cores} cores"),
            value: format!("{:.0} %", cpu.percent / cores as f32),
            part: None,
            colour: FAINT,
        },
    ];
    Info {
        title: format!("CPU {:.0} % of a core", cpu.percent),
        body: "100 % is one core, busy all the time.".into(),
        chart: Some(info::Chart { history: cpu.history.iter().copied().collect(), limit: 100.0, unit: "%", rows, mark: None }),
        ..Info::default()
    }
}

/// A clickable item of the status bar with an id of its own (`name`): what stands before it comes and goes, and
/// egui finds a click by last frame's ids (crates/ui "Widgets after something that comes and goes").
fn status_item(ui: &mut Ui, text: &str, colour: Color32, name: &str) -> egui::Response {
    // painted, not a Label: a Label would be a second node of the same name beside the button for a screen reader
    let galley = ui.painter().layout_no_wrap(text.to_string(), body(TYPE_NOTE), colour);
    let (rect, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
    ui.painter().galley(rect.min, galley, colour);
    let response = ui.interact(rect, egui::Id::unique(("status bar", name)), Sense::click());
    reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, text));
    response
}

/// A message's colour in the bar and the list.
fn message_colour(kind: Kind) -> Color32 {
    match kind {
        Kind::Done => MUTE,
        Kind::Refused => ORANGE,
        Kind::Failed => RED,
    }
}

/// A message as the bar and the list show it: "×3" after one said three times in a row.
fn message_text(message: &Message) -> String {
    if message.times > 1 { format!("{} ×{}", message.text, message.times) } else { message.text.clone() }
}

/// The words a problem that crash.log explains ends its Info View card with.
const IN_THE_LOG: &str = "crash.log in the settings folder has the reason.";

/// What is wrong now, as the status bar shows it until it is gone.
pub struct Problem {
    pub text: String,
    /// RED for an error, ORANGE for a warning.
    pub colour: Color32,
    pub info: Info,
    pub open: Option<Open>,
    /// Steady enough for the phone: no number in it that changes from second to second.
    pub steady: bool,
}

impl Problem {
    fn new(text: impl Into<String>, error: bool, title: &str, open: Open, does: &str) -> Problem {
        let text = text.into();
        let info = Info::new(title, crate::info::literal(&text)).key("Click", does);
        Problem {
            colour: if error { RED } else { ORANGE },
            info: if error { info.error() } else { info },
            text,
            open: Some(open),
            steady: true,
        }
    }

    /// A problem crash.log has the reason for: a click shows the settings folder, which holds it.
    pub(super) fn logged(text: impl Into<String>, error: bool) -> Problem {
        let text = text.into();
        let mut problem = Problem::new(text, error, "Output problem", Open::SettingsFolder, "Show the settings folder");
        problem.info.body = format!("{} {}", problem.info.body, crate::info::literal(IN_THE_LOG));
        problem
    }

    /// One the Info View already has a text for.
    fn texted(text: impl Into<String>, error: bool, name: &str, open: Open) -> Problem {
        let info = info::text(name);
        Problem {
            text: text.into(),
            colour: if error { RED } else { ORANGE },
            info: if error { info.error() } else { info },
            open: Some(open),
            steady: true,
        }
    }
}

/// Errors first, then warnings, each kind in the order found: the bar has room for the first only.
pub(super) fn worst_first(problems: &mut [Problem]) {
    problems.sort_by_key(|problem| problem.colour != RED);
}

impl App {
    pub(super) fn status_bar(&mut self, ui: &mut Ui, show: &mut Show, setup: &Setup) {
        let now = self.start.elapsed().as_secs_f64();
        let mut open = None;
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            open = self.message_line(ui, now);
            let problems = self.problems(show, setup);
            if let Some(first) = problems.first() {
                let response = status_item(ui, &first.text, first.colour, "problem").hint_with(ui, || first.info.clone());
                if response.clicked() {
                    open = first.open.clone();
                }
            }
            if problems.len() > 1 {
                let rest = &problems[1..];
                let colour = if rest.iter().any(|problem| problem.colour == RED) { RED } else { ORANGE };
                let response = status_item(ui, &format!("+{} more", rest.len()), colour, "more problems").hint(ui, "status-more");
                egui::Popup::menu(&response).width(PROBLEMS_WIDTH).show(|ui| {
                    for problem in rest {
                        let row = ui.add(
                            egui::Label::new(egui::RichText::new(&problem.text).font(body(TYPE_NOTE)).color(problem.colour))
                                .wrap()
                                .sense(Sense::click()),
                        );
                        if row.hint_with(ui, || problem.info.clone()).clicked() {
                            open = problem.open.clone();
                            ui.close();
                        }
                    }
                });
            }
            self.people_status(ui);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                readout(ui, &format!("CPU {:.0}%", self.cpu.percent), 8, MUTE).hint_with(ui, || cpu_info(&self.cpu));
                if let Some((time, frame)) = self.recording_now() {
                    let (rect, response) = ui.allocate_exact_size(Vec2::new(96.0, 16.0), Sense::click());
                    ui.painter().circle_filled(Pos2::new(rect.left() + 4.0, rect.center().y), 3.5, RED);
                    ui.painter().text(
                        Pos2::new(rect.left() + 12.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        format!("REC {time} {frame}"),
                        mono(11.0),
                        FG,
                    );
                    if response.hint(ui, "more-recording").clicked() {
                        self.workspace = Workspace::Capture;
                    }
                }
                // a GPU that cannot time passes never has any: the readout stays away there
                if self.gpu_times.frame.is_some() || !self.gpu_times.passes.is_empty() {
                    // the share of one output frame's time at the show's frame rate
                    let budget = 1000.0 / show.fps.max(1) as f32;
                    let (text, colour) = match self.gpu_times.frame {
                        Some(frame) if frame > budget => (format!("GPU {frame:.1} ms"), RED),
                        Some(frame) if frame > budget * 0.75 => (format!("GPU {frame:.1} ms"), ORANGE),
                        Some(frame) => (format!("GPU {frame:.1} ms"), MUTE),
                        None => ("GPU – ms".to_string(), MUTE),
                    };
                    readout(ui, &text, 11, colour).hint_with(ui, || gpu_info(&self.gpu_times, &self.cpu.gpu_history, budget));
                }
                // the warning colour: what the output shows is not the show
                if let Some(least) = self.gpu_times.lowered.iter().map(|(_, scale)| *scale).min_by(f32::total_cmp) {
                    let text = format!("Drawn at {:.0} %", least * 100.0);
                    let layers: Vec<String> = (self.gpu_times.lowered.iter())
                        .map(|(layer, scale)| {
                            let name = show.layers.get(*layer).map_or_else(|| format!("Layer {}", layer + 1), |layer| layer.name.clone());
                            format!("{name} at {:.0} %", scale * 100.0)
                        })
                        .collect();
                    readout(ui, &text, 14, ORANGE).hint_with(ui, || {
                        Info::new("Drawn smaller", crate::info::literal(&format!("Over the frame budget: {}.", layers.join(", "))))
                    });
                }
                let target = show.fps;
                let off = |index: usize| setup.screens.get(index).is_some_and(|screen| screen.off);
                let hidden = |index: usize| self.hidden.get(index).copied().unwrap_or(false);
                let width = format!("Out {target}/{target} fps").len();
                if self.workspace == Workspace::Output {
                    // per screen, last first: the layout runs right to left
                    for (index, fps) in self.fps.iter().enumerate().rev() {
                        let (text, colour) = if off(index) {
                            ("not sent".to_string(), MUTE)
                        } else if self.out.send_problems.get(index).is_some_and(Option::is_some) {
                            ("not sending".to_string(), ORANGE)
                        } else if hidden(index) {
                            ("hidden".to_string(), MUTE)
                        } else {
                            (format!("{fps:.0}/{target} fps"), fps_colour(*fps, target, MUTE))
                        };
                        // padded like the other readouts, so the numbers don't jitter the bar
                        let text = format!("{text:>width$}", width = width - 4);
                        let response = crate::meta::Meta::new().keyed(&format!("Screen {}", index + 1), text, colour).show(ui);
                        rate_menu(&response.interact(Sense::click()).hint(ui, "fps"), show);
                    }
                    if setup.show_mode {
                        ui.add(
                            egui::Label::new(egui::RichText::new("Show mode (output setup locked)").font(body(11.0)).color(focus()))
                                .selectable(false),
                        )
                        .hint(ui, "more-show-mode");
                    }
                } else if !self.output_stopped() {
                    // the slowest screen someone can see; off and covered screens say so instead of 0
                    let seen = (0..setup.screens.len()).filter(|index| !off(*index) && !hidden(*index));
                    let slowest = seen.filter_map(|index| self.fps.get(index).copied()).fold(f32::INFINITY, f32::min);
                    let (text, colour) = if (0..setup.screens.len()).all(off) {
                        ("Out not sent".to_string(), MUTE)
                    } else if slowest.is_finite() {
                        (format!("Out {slowest:.0}/{target} fps"), fps_colour(slowest, target, MUTE))
                    } else if self.fps.is_empty() {
                        ("Out –".to_string(), MUTE)
                    } else {
                        ("Out hidden".to_string(), MUTE)
                    };
                    rate_menu(&readout(ui, &text, width, colour).interact(Sense::click()).hint(ui, "fps"), show);
                }
                let osc = format!("OSC :{}", self.osc_port);
                match self.osc_refused() {
                    None => light(ui, &osc, lit(now - self.osc_seen < LIGHT), Sense::hover()).hint(ui, "osc"),
                    Some((words, _)) => light(ui, &osc, RED, Sense::hover()).hint_with(ui, || {
                        let why = format!("Not listening: {words}.\n{}", self.osc_status);
                        Info::new("OSC", info::literal(&why)).error()
                    }),
                };
                light(ui, "MIDI", lit(now - self.midi_seen < LIGHT), Sense::hover()).hint(ui, "midi");
                if self.prefs.phone {
                    self.phone_light(ui);
                }
            });
        });
        // the lights go out again without any input
        if now - self.midi_seen.max(self.osc_seen) < LIGHT {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(LIGHT));
        }
        if let Some(open) = open {
            self.open(open);
        }
    }

    /// The bar's message: the last one while it is new or an error (with its age once that is worth saying), else
    /// when the show was autosaved; then how many errors it no longer shows. A click on any of them opens the
    /// session's messages. Returns where a click in that list goes.
    fn message_line(&mut self, ui: &mut Ui, now: f64) -> Option<Open> {
        let shown = self.messages.shown(now).cloned();
        let mut clicked = Vec::new();
        match &shown {
            Some(message) => {
                clicked.push(status_item(ui, &message_text(message), message_colour(message.kind), "message").hint(ui, "status"));
                if let Some(age) = message.age(now) {
                    clicked.push(status_item(ui, &age, MUTE, "message age").hint(ui, "status"));
                }
            }
            None => {
                if let Some(note) = self.autosave_note() {
                    let title = note.title.clone();
                    clicked.push(status_item(ui, &title, MUTE, "message").hint_with(ui, || note));
                }
            }
        }
        let unseen = self.messages.unseen(now);
        if unseen > 0 {
            let text = format!("{unseen} error{}", if unseen == 1 { "" } else { "s" });
            clicked.push(status_item(ui, &text, RED, "unseen errors").hint(ui, "status-errors"));
        }
        let mut open = None;
        let mut listed = false;
        for response in &clicked {
            if self.messages.is_empty() {
                break;
            }
            egui::Popup::menu(response).width(MESSAGES_WIDTH).show(|ui| {
                // the popup's width is only where it starts: the header's right-to-left Clear took all the
                // room it was given and the list grew each frame to the window's width (user, 2026-12-11)
                ui.set_width(MESSAGES_WIDTH);
                listed = true;
                open = self.messages_list(ui);
            });
        }
        if !listed {
            self.messages.closed();
        }
        open
    }

    /// The session's messages, newest first, each with its time; one that leads somewhere is a link.
    fn messages_list(&mut self, ui: &mut Ui) -> Option<Open> {
        self.messages.opened();
        let mut open = None;
        ui.horizontal(|ui| {
            crate::menu::heading(ui, "This session");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if Button::new("Clear").quiet().show(ui).hint(ui, "status-clear").clicked() {
                    self.messages.clear();
                    ui.close();
                }
            });
        });
        egui::ScrollArea::vertical().max_height(MESSAGES_HEIGHT).show(ui, |ui| {
            for message in self.messages.newest_first() {
                ui.horizontal_top(|ui| {
                    // a menu row's text inset
                    ui.add_space(7.0);
                    ui.add(egui::Label::new(egui::RichText::new(message.time()).font(mono(TYPE_TAG)).color(FAINT)).selectable(false));
                    let text = egui::RichText::new(message_text(message)).font(body(TYPE_NOTE)).color(message_colour(message.kind));
                    let link = message.open.is_some();
                    let row =
                        ui.add(egui::Label::new(text).wrap().selectable(false).sense(if link { Sense::click() } else { Sense::hover() }));
                    if link && row.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        open = message.open.clone();
                        ui.close();
                    }
                });
            }
        });
        open
    }

    /// Go where a message or problem leads.
    pub(crate) fn open(&mut self, open: Open) {
        match open {
            Open::Folder(folder) => {
                if let Err(e) = engine::program::reveal(&folder) {
                    self.say(Err(format!("Could not open {}: {e}", folder.display())));
                }
            }
            Open::SettingsFolder => self.show_settings_folder(),
            Open::Settings(category) => (self.settings_open, self.settings_category) = (true, category),
            Open::Workspace(workspace) => self.workspace = workspace,
            Open::MediaManager => self.media_manager = true,
        }
    }

    /// Everything wrong now, worst first: the output's problems, then Auto tempo, plugins, layers drawn smaller
    /// and missing files. The people finder's line stays apart: it is a download's progress as often as a problem.
    pub fn problems(&self, show: &Show, setup: &Setup) -> Vec<Problem> {
        let mut problems = self.output_problems(setup, show.fps);
        let outside = {
            let tempo = engine::lock(&self.tempo);
            tempo.outside.filter(|_| tempo.auto)
        };
        if let Some(heard) = outside {
            let range = self.prefs.auto_tempo;
            let text = format!("Auto tempo hears {heard:.0} BPM, outside {:.0}–{:.0}. Tempo kept.", range.min, range.max);
            problems.push(Problem::texted(text, false, "auto-outside", Open::Settings(Category::AudioTempo)));
        }
        // a plugin playing that draws nothing: stopped or missing in red, one that can't run here in orange
        for problem in engine::ffgl::problems() {
            let Some(trouble) = crate::plugins::trouble(&problem.file) else { continue };
            // stopped and missing name the plugin themselves
            let text = if trouble.colour == ORANGE { format!("{}: {}", problem.file, trouble.why) } else { trouble.why.clone() };
            let open = Open::Settings(Category::Plugins);
            problems.push(Problem::new(text, trouble.colour == RED, "FFGL plugin", open, "Open Settings › Plugins"));
        }
        // over budget the output draws layers smaller (Settings › Over budget): not the show either.
        // Down here, not a top-bar chip: the top bar clips it on small windows (user, 2026-11-19)
        if !self.gpu_times.lowered.is_empty() {
            let open = Open::Settings(Category::Output);
            problems.push(Problem::texted("Layers drawn smaller, over the frame budget", false, "smaller", open));
        }
        let missing = self.missing_media(show);
        if missing > 0 {
            let text = format!("{missing} missing file{}: open the Media manager", if missing == 1 { "" } else { "s" });
            problems.push(Problem::texted(text, true, "missing", Open::MediaManager));
        }
        worst_first(&mut problems);
        problems
    }

    /// While Phone remote is on: "Phone n", lit while a phone is connected, red when nothing listens
    /// (UI review P3). A click opens its Settings page, as the top bar's DMX lamp opens Lights.
    fn phone_light(&mut self, ui: &mut Ui) {
        let phones = self.companion.server.as_ref().map_or(0, crate::companion::Server::phones);
        let text = if phones == 0 { "Phone".to_string() } else { format!("Phone {phones}") };
        let dot = if self.companion.problem.is_some() { RED } else { lit(phones > 0) };
        let rect = light(ui, &text, dot, Sense::hover()).rect;
        // an id of its own: REC, GPU and "Drawn at" before it come and go
        let response = ui.interact(rect, egui::Id::unique("status bar phone light"), Sense::click());
        reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, "Phone remote"));
        let response = match &self.companion.problem {
            Some(problem) => response.hint_with(ui, || Info::new("Phone remote", info::literal(problem)).key("Click", "Settings").error()),
            None => response.hint(ui, "phonestatus"),
        };
        if response.clicked() {
            (self.settings_open, self.settings_category) = (true, crate::settings::Category::Phone);
        }
    }

    /// Whether the render thread has died (a panic; crash.log has it): the output windows keep their
    /// last frame for good, which the control window must say, since nothing else would.
    pub fn output_stopped(&self) -> bool {
        engine::worker::stopped().iter().any(|name| name == output::RENDER)
    }

    /// What is wrong with the output. Those crash.log explains lead to the settings folder, the rest to Output.
    pub fn output_problems(&self, setup: &Setup, target: u32) -> Vec<Problem> {
        let mut problems = Vec::new();
        let output =
            |text: String, error: bool| Problem::new(text, error, "Output problem", Open::Workspace(Workspace::Output), "Go to Output");
        for name in engine::worker::stopped() {
            problems.push(match name.as_str() {
                output::RENDER => Problem::logged("The output has stopped and shows its last frame: save and restart", true),
                output::PICTURES => Problem::logged("Thumbnails have stopped; the output plays on. Restart when you can", false),
                name => Problem::logged(format!("The {name} thread has stopped; the output plays on. Restart when you can"), false),
            });
        }
        if let Some(bytes) = engine::memory::warned() {
            let gb = engine::memory::gb(bytes);
            problems.push(Problem::logged(
                format!("The app holds {gb} of memory and grows: save and restart before the computer runs out"),
                true,
            ));
        }
        problems.extend(self.gpu_problems.iter().map(|(text, error)| output(text.clone(), *error)));
        let names = self.output.as_ref().map(|output| output.borrow().display_names().to_vec());
        for (index, screen) in setup.screens.iter().enumerate() {
            if let (Some(display), Some(names)) = (screen.display, &names)
                && screen.display_in(names).is_none()
                && !screen.off
            {
                problems.push(output(format!("Screen {}: display {} missing, showing in a window", index + 1, display + 1), true));
            }
        }
        for (index, fps) in self.fps.iter().enumerate() {
            // a covered window plays on: hidden is not a problem
            if setup.screens.get(index).is_some_and(|screen| screen.off) || self.hidden.get(index).copied().unwrap_or(false) {
                continue;
            }
            // a Send screen that can't send says why, not a 0 fps
            if let Some(Some(problem)) = self.out.send_problems.get(index) {
                problems.push(output(format!("Screen {}: {problem}", index + 1), false));
                continue;
            }
            let colour = fps_colour(*fps, target, MUTE);
            if colour != MUTE && self.fps.len() > 1 {
                let mut slow = output(format!("Screen {} at {fps:.0} of {target} fps", index + 1), colour == RED);
                slow.steady = false;
                problems.push(slow);
            }
        }
        problems
    }

    /// How many files the show's clips play, on any deck, are not where it expects them, each file
    /// once (the Media manager also counts files no clip plays).
    pub fn missing_media(&self, show: &Show) -> usize {
        // not `media::used`, which names every slot's place: this runs every frame
        let on_decks =
            show.decks.iter().enumerate().filter(|(index, _)| *index != show.deck).flat_map(|(_, deck)| deck.clips.iter().flatten());
        let paths: std::collections::BTreeSet<&str> = (show.layers.iter().flat_map(|layer| layer.clips.iter()))
            .chain(on_decks)
            .flatten()
            .flat_map(crate::media::clip_paths)
            .collect();
        paths.into_iter().filter(|path| !self.file_exists(path)).count()
    }

    /// Whether a media file exists, as last looked up; looked up again at most once a second per file.
    pub fn file_exists(&self, path: &str) -> bool {
        let mut known = engine::lock(&self.files_seen);
        let now = Instant::now();
        // not known yet counts as there; the answer is in by the next frame or two
        let (exists, fresh) = known.get(path).map_or((true, false), |(exists, at)| (*exists, now.duration_since(*at).as_secs_f32() < 1.0));
        if !fresh {
            // Asked on a thread of its own: on a stick pulled out or a network drive gone the
            // question can hang for seconds, and this frame is where the control inputs are applied.
            // Marked as asked a minute ahead, so a check that hangs is not joined by another every
            // second (a dead network drive piled up threads); the thread writes the real time back.
            known.insert(path.to_string(), (exists, now + std::time::Duration::from_secs(59)));
            let (seen, path) = (self.files_seen.clone(), path.to_string());
            // not started: the file counts as there, and is asked about again in a minute
            let _ = std::thread::Builder::new().name("file check".into()).spawn(move || {
                let exists = std::path::Path::new(&path).exists();
                engine::lock(&seen).insert(path, (exists, Instant::now()));
            });
        }
        exists
    }
}
