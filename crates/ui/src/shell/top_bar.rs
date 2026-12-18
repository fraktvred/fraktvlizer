//! The 40 px top bar: workspaces, tempo, Launch, the chips, File / Map / Agent and Blackout, and
//! what leaves it as the window narrows.
use super::*;

/// Blackout's width, at rest and on alike, so pressing it moves nothing beside it.
const BLACKOUT: f32 = 96.0;
/// Between the bar's parts. The groups are told apart by `rule`, so the parts in one sit closer.
const GAP: f32 = 8.0;
/// The hairline between the bar's groups (workspaces, tempo, Launch, the show's own buttons,
/// Blackout) and the space it adds on each side, beyond `GAP`.
const RULE: f32 = 1.0 + 2.0 * RULE_SPACE;
const RULE_SPACE: f32 = 4.0;
/// The workspace tabs as one picker, when the bar has no room for them side by side.
const TABS_PICKER: f32 = 96.0;

/// A group's end in the bar: a LINE hairline as tall as a row.
fn rule(ui: &mut Ui) {
    ui.add_space(RULE_SPACE);
    let (rule, _) = ui.allocate_exact_size(Vec2::new(1.0, ROW), Sense::hover());
    ui.painter().rect_filled(rule, 0.0, LINE);
    ui.add_space(RULE_SPACE);
}

/// Blackout while it is off: a 1 px ORANGE outline, ORANGE text and its key chip, so the panic
/// button is told from File and Map before it is ever pressed. On, it is `Button::chip`.
/// `width` wide: the top bar's `BLACKOUT`, the MASTER lane's third of its header.
pub(crate) fn blackout_at_rest(ui: &mut Ui, width: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW), Sense::click());
    let hot = response.hovered() || response.has_focus();
    let ground = if response.is_pointer_button_down_on() {
        PANEL
    } else if hot {
        RAISED
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect(rect, 0.0, ground, Stroke::new(1.0, ORANGE), egui::StrokeKind::Inside);
    let text = painter.layout_no_wrap("Blackout".into(), body(12.0), ORANGE);
    let key = painter.layout_no_wrap(crate::keys::os("B").into_owned(), crate::widgets::key_font(), Color32::PLACEHOLDER);
    // laid out as `Button` lays out a text and its key
    let (gap, look) = (6.0, crate::widgets::KeyLook::Tint);
    let left = rect.center().x - (text.size().x + gap + look.width(&key)) / 2.0;
    let key_left = left + text.size().x + gap;
    painter.galley(Pos2::new(left, rect.center().y - text.size().y / 2.0), text, ORANGE);
    if !crate::widgets::key_hints_hidden(ui) {
        look.paint(painter, key, key_left, rect.center().y, ORANGE);
    }
    reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, "Blackout"));
    response
}

/// The DMX lamp's words: "DMX" and the first bridge's rate.
fn dmx_lamp_words(setup: &Setup) -> String {
    let rate = setup.rig.bridges.first().map_or(String::new(), |b| format!("{:.0} Hz", b.rate));
    format!("DMX {rate}")
}

/// The DMX lamp's width in the top bar, which `crowd` counts.
fn dmx_lamp_width(ui: &Ui, setup: &Setup) -> f32 {
    ui.painter().layout_no_wrap(dmx_lamp_words(setup), mono(11.0), DIM).size().x + 16.0
}

/// How crowded the top bar is, roomiest first. At each step one more part leaves the bar, into
/// its overflow menu (the wordmark is only hidden, the tabs become a picker). Blackout never
/// leaves: the bar must not run off the window or draw over itself (2026-11-20: at 1280 the show
/// name printed over Launch, below 1000 Blackout was off the window).
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Crowd {
    Roomy,
    Name,
    Launch,
    Tap,
    Buttons,
    Wordmark,
    Tabs,
    Tempo,
}

impl Crowd {
    const ALL: [Crowd; 8] =
        [Crowd::Roomy, Crowd::Name, Crowd::Launch, Crowd::Tap, Crowd::Buttons, Crowd::Wordmark, Crowd::Tabs, Crowd::Tempo];
}

/// Where the bar, beat and sixteenth step are at `beat` beats, with bars of `bar` beats:
/// "17.1.2", each counted from 1.
pub fn counter(beat: f64, bar: u64) -> String {
    let (beat, bar) = (beat.max(0.0), bar.max(1));
    format!("{}.{}.{}", (beat / bar as f64).floor() as u64 + 1, (beat.floor() as u64) % bar + 1, ((beat.fract() * 4.0).floor() as u64) + 1)
}

impl App {
    pub(super) fn top_bar(&mut self, ui: &mut Ui, show: &mut Show, setup: &mut Setup) {
        if show.master.blackout {
            // readable from across the booth: under the whole bar, past the panel's 12 px margins
            let line = Rect::from_x_y_ranges(ui.ctx().content_rect().x_range(), ui.max_rect().bottom() - 2.0..=ui.max_rect().bottom());
            ui.ctx().layer_painter(ui.layer_id()).rect_filled(line, 0.0, ORANGE);
        }
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            let tabs = [
                ("Perform", Workspace::Perform),
                ("Patch", Workspace::Patch),
                ("3D", Workspace::ThreeD),
                ("Output", Workspace::Output),
                ("Lights", Workspace::Lights),
                ("Capture", Workspace::Capture),
                ("Control", Workspace::Control),
            ];
            let now = self.start.elapsed().as_secs_f64();
            let (bpm, beat, auto) = {
                let tempo = engine::lock(&self.tempo);
                (tempo.bpm, tempo.beat(now), tempo.auto)
            };
            // a chip for each running, whichever mode is shown (user, 2026-12-18: both play at once); in
            // short words where the bar has nothing left to give up, so none is cut off
            let owning = self.own_autopilots(show).len();
            let words = |short: bool| {
                let chip = |jam: bool, name: &str, short_name: &str| {
                    let name = if short { short_name } else { name };
                    self.autopilot.on[jam as usize].then(|| format!("{name} {}", self.autopilot_readout(jam, beat as f64)))
                };
                let own = (owning > 0).then(|| if short { format!("Own {owning}") } else { format!("Own autopilot {owning}") });
                ([chip(false, "Classic autopilot", "Classic"), chip(true, "Jam autopilot", "Jam")], own)
            };
            let (mut autopilots, mut own) = words(false);
            let recording = self.recording_now().map(|(time, _)| format!("REC {time}"));
            let editing = {
                let editing = engine::lock(&self.out.editing);
                editing.all || !editing.screens.is_empty()
            };
            let lights_chips = self.lights_chips();
            let others: Vec<Option<&str>> = [
                setup.test_pattern.then_some("TEST PATTERN"),
                setup.identify.then_some("IDENTIFY"),
                recording.as_deref(),
                editing.then_some("EDITING ON OUTPUT"),
                (show.master.strobe || show.master.strobe_auto).then_some("STROBE"),
                show.master.flash.then_some("FLASH"),
                show.master.freeze.then_some("FROZEN"),
            ]
            .into_iter()
            .chain(lights_chips.iter().map(|(words, _)| Some(*words)))
            .collect();
            let lamp = (!setup.rig.fixtures.is_empty()).then(|| dmx_lamp_width(ui, setup));
            let crowd_with = |autopilots: &[Option<String>; 2], own: &Option<String>| {
                let ours = [autopilots[0].as_deref(), autopilots[1].as_deref(), own.as_deref()];
                let chips: Vec<Option<&str>> = ours.into_iter().chain(others.iter().copied()).collect();
                self.crowd(ui, &tabs, auto, &chips, lamp)
            };
            let mut crowd = crowd_with(&autopilots, &own);
            if crowd == Crowd::Tempo {
                (autopilots, own) = words(true);
                crowd = crowd_with(&autopilots, &own);
            }

            if crowd < Crowd::Wordmark {
                ui.label(egui::RichText::new("FRAKTVLIZER").font(display(15.0)).color(FG));
            }
            let open = tabs.iter().position(|(_, workspace)| *workspace == self.workspace).unwrap_or(0);
            if crowd < Crowd::Tabs {
                let names: Vec<&str> = tabs.iter().map(|(name, _)| *name).collect();
                let before = ui.cursor().min;
                if let Some(picked) = segmented(ui, &names, open, None) {
                    self.workspace = tabs[picked].1;
                }
                info::over(ui, Rect::from_min_max(before, Pos2::new(ui.cursor().min.x, before.y + ROW)), || info::text("workspaces"));
            } else {
                let mut picked = None;
                picker(ui, "", tabs[open].0, TABS_PICKER, |ui| {
                    for (index, (name, _)) in tabs.iter().enumerate() {
                        if menu::choice(ui, name, "", index == open) {
                            picked = Some(index);
                        }
                    }
                })
                .hint(ui, "workspaces");
                if let Some(picked) = picked {
                    self.workspace = tabs[picked].1;
                }
            }
            rule(ui);

            if crowd < Crowd::Tempo {
                self.tempo_fields(ui, bpm, auto, show);
            }
            if auto {
                // the tempo moves by itself: draw again when the next estimate may be in
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
            }
            if crowd < Crowd::Tap {
                // in Auto a tap only places the bar's first beat, so the button is named for that
                // its built-in key shown as Blackout's is; in Map mode the badge takes that room
                let tap = if auto {
                    Button::new("Downbeat").key("T").show(ui).hint(ui, "tap-bar")
                } else {
                    Button::new("Tap").key("T").show(ui).hint(ui, "tap")
                };
                if !self.map_spot(ui, tap.rect, crate::controls::Target::Tap, show) && tap.clicked() {
                    engine::lock(&self.tempo).tap(now);
                }
                menu::context(&tap, |ui| self.map_item(ui, crate::controls::Target::Tap, show));
                beat_lamp(ui, beat).hint(ui, "tap");
                // padded on the right, so bar 10 and 100 do not push what follows
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!("{:<8}", counter(beat as f64, engine::beats_per_bar() as u64)))
                            .font(mono(11.0))
                            .color(MUTE),
                    )
                    .selectable(false),
                )
                .hint(ui, "counter");
            }
            if crowd < Crowd::Launch {
                rule(ui);
                self.launch_picker(ui, show);
            }
            // Autopilot plays on in every workspace, so what it does next stays in sight
            for (jam, said) in [false, true].into_iter().zip(&autopilots) {
                let Some(said) = said else { continue };
                let readout = Button::new(said).on(true).show(ui).hint(ui, if jam { "autopilot-jam" } else { "autopilot" });
                // only the mode shown's is the mapped Toggle's spot: the Toggle acts on that one
                let mapped = jam == self.jam.on
                    && self.map_spot(ui, readout.rect, crate::controls::Target::Autopilot(crate::controls::AutopilotControl::Toggle), show);
                if !mapped {
                    // its controls, so the one playing unseen is reached without showing its mode
                    self.autopilot_chip_menu(&readout, jam, show);
                }
                // the count moves with the beat, which nothing else redraws for
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
            // layers and groups stepping by their own Autopilot, in sight whichever mode's is on (user,
            // 2026-12-18: what changed by itself was easy to lose track of); a pick shows it in the inspector
            if let Some(said) = &own {
                let chip = Button::new(said).on(true).show(ui).hint(ui, "own-autopilot-chip");
                let (mut go, mut all_off) = (None, false);
                egui::Popup::menu(&chip).width(menu::WIDTH).show(|ui| {
                    for (name, at, group, held) in self.own_autopilots(show) {
                        // Jam holds the layer (or one of the group's): it steps without it, or not at all
                        let side = match (group, held) {
                            (false, false) => "layer",
                            (false, true) => "paused",
                            (true, false) => "group",
                            (true, true) => "group, part paused",
                        };
                        if menu::choice(ui, &name, side, false) {
                            go = Some((at, group));
                        }
                    }
                    menu::separator(ui);
                    all_off = menu::danger(ui, "Turn all off", "", "Every clip, layer and group plays on as it is. ⌘Z brings them back.");
                });
                if all_off {
                    show.groups.iter_mut().for_each(|group| group.autopilot = None);
                    for layer in &mut show.layers {
                        layer.autopilot = None;
                        layer.clips.iter_mut().flatten().for_each(|clip| clip.autopilot = None);
                    }
                    self.say(Ok("Own autopilots off. ⌘Z brings them back.".into()));
                }
                if let Some((at, group)) = go {
                    self.workspace = Workspace::Perform;
                    if group {
                        self.inspect = crate::view::Inspect::Group(at);
                    } else {
                        (self.selected, self.inspect) = (at, crate::view::Inspect::Layer);
                        self.also_selected.clear();
                    }
                }
            }
            // what the audience sees is not the show: always in sight, a click turns it off
            if setup.test_pattern && Button::new("TEST PATTERN").chip().show(ui).hint(ui, "chip").clicked() {
                setup.test_pattern = false;
            }
            if setup.identify && Button::new("IDENTIFY").chip().show(ui).hint(ui, "chip").clicked() {
                setup.identify = false;
            }
            // a take runs: in sight on every workspace, a click stops it
            if let Some(rec) = &recording {
                let rec = Button::new(rec).with_icon(crate::icons::Icon::Record).show(ui).hint(ui, "more-recording-chip");
                if rec.clicked() {
                    self.record(None);
                }
            }
            if editing && Button::new("EDITING ON OUTPUT").chip().show(ui).hint(ui, "more-editing-chip").clicked() {
                let mut editing = engine::lock(&self.out.editing);
                (editing.all, editing.screens) = (false, Vec::new());
            }
            // in sight from every workspace, as Blackout is: the composition panel's button is only in Perform
            // Autopilot's burst too, which a click ends as well
            let strobing = show.master.strobe || show.master.strobe_auto;
            if strobing && Button::new("STROBE").chip().show(ui).hint(ui, "more-strobe-chip").clicked() {
                (show.master.strobe, show.master.strobe_auto) = (false, false);
            }
            // a flash outlives its hold only when the release was lost; the chip lets it go
            if show.master.flash && Button::new("FLASH").chip().show(ui).hint(ui, "more-flash-chip").clicked() {
                show.master.flash = false;
            }
            if show.master.freeze && Button::new("FROZEN").chip().show(ui).hint(ui, "more-freeze-chip").clicked() {
                show.master.freeze = false;
            }
            // the lights' live controls: what the room's lights do is not the show
            for (words, control) in lights_chips {
                if Button::new(words)
                    .chip()
                    .show(ui)
                    .hint_with(ui, || Info::new(words, "The lights do not follow the show while this is on.").key("Click", "Turn off"))
                    .clicked()
                {
                    self.lights_chip_off(control);
                }
            }

            // an id of its own: as a child of the bar its widgets' ids counted on from the chips before it, so
            // in the frame a chip came or went they all changed and a click there (Blackout!) was lost
            let right =
                egui::UiBuilder::new().scope_id(egui::Id::unique("top bar right")).layout(egui::Layout::right_to_left(egui::Align::Center));
            ui.scope_builder(right, |ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                let blackout = if show.master.blackout {
                    Button::new("BLACKOUT").chip().width(BLACKOUT).show(ui)
                } else {
                    blackout_at_rest(ui, BLACKOUT)
                };
                let blackout = blackout.hint(ui, "blackout");
                if !self.map_spot(ui, blackout.rect, crate::controls::Target::BlackoutToggle, show) && blackout.clicked() {
                    show.master.blackout = !show.master.blackout;
                }
                menu::context(&blackout, |ui| self.map_item(ui, crate::controls::Target::BlackoutToggle, show));
                rule(ui);
                // they open a menu or a pane and never change the output, so they stay quiet
                if crowd < Crowd::Buttons {
                    if Button::new("Agent").quiet().on(self.agent.open).show(ui).hint(ui, "agent").clicked() {
                        self.agent.open = !self.agent.open;
                        self.agent.focus = self.agent.open;
                    }
                    if Button::new("Map").quiet().on(self.map_mode).show(ui).hint(ui, "map").clicked() {
                        self.map_mode = !self.map_mode;
                    }
                    let file = Button::new("File").quiet().show(ui).hint(ui, "file");
                    egui::Popup::menu(&file).width(menu::WIDTH).show(|ui| {
                        ui.set_min_width(menu::WIDTH);
                        self.file_menu(ui, show, setup);
                    });
                }
                if crowd < Crowd::Buttons
                    && let Some(lamp) = self.lights_lamp(show, setup)
                {
                    self.dmx_lamp(ui, lamp, setup);
                }
                if crowd < Crowd::Name {
                    self.show_name(ui);
                } else {
                    let more = Button::new("…").named("More").show(ui).hint(ui, "more");
                    egui::Popup::menu(&more).width(menu::WIDTH).show(|ui| {
                        ui.set_min_width(menu::WIDTH);
                        self.crowded_out(ui, crowd, (now, bpm, auto), show, setup);
                    });
                }
            });
        });
    }

    /// The DMX lamp and the first bridge's rate; a click opens the Lights tab.
    fn dmx_lamp(&mut self, ui: &mut Ui, lamp: Color32, setup: &Setup) {
        let words = dmx_lamp_words(setup);
        let width = dmx_lamp_width(ui, setup);
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW), Sense::click());
        ui.painter().circle_filled(Pos2::new(rect.left() + 3.5, rect.center().y), 3.5, lamp);
        let colour = if response.hovered() { FG } else { DIM };
        ui.painter().text(Pos2::new(rect.left() + 12.0, rect.center().y), Align2::LEFT_CENTER, words, mono(11.0), colour);
        reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, "DMX lights"));
        let state = match lamp {
            RED => self.dmx_trouble().unwrap_or_default(),
            ORANGE => "Dark or Blackout holds the lights back.".into(),
            _ => "Sending the picture to the lights.".into(),
        };
        if response.hint_with(ui, || Info::new("DMX lights", state).key("Click", "Lights tab")).clicked() {
            self.workspace = Workspace::Lights;
        }
    }

    /// BPM and Auto, in the top bar or its overflow menu.
    fn tempo_fields(&mut self, ui: &mut Ui, bpm: f64, auto: bool, show: &Show) {
        let mut typed = bpm as f32;
        // one decimal: Auto and Tap move it by hundredths every half second, which only flickers
        if Value::new("BPM", &mut typed, 20.0..=400.0).default(120.0).number().decimals(1).show(ui, 92.0).hint(ui, "bpm").changed() {
            let now = self.start.elapsed().as_secs_f64();
            engine::lock(&self.tempo).set_bpm(f64::from(typed), now);
        }
        let auto_button = Button::new("Auto").on(auto).show(ui).hint(ui, "auto-bpm");
        if !self.map_spot(ui, auto_button.rect, crate::controls::Target::AutoTempo, show) && auto_button.clicked() {
            engine::lock(&self.tempo).auto = !auto;
        }
    }

    /// How crowded the top bar is at this window width: the first step at which what is left fits.
    /// `chips` are the buttons that never leave it (Autopilot's readout and what makes the output
    /// differ from the show), with Blackout. `lamp` is the DMX lamp's width when it shows: it leaves
    /// with File, Map and Agent.
    fn crowd(&self, ui: &Ui, tabs: &[(&str, Workspace)], auto: bool, chips: &[Option<&str>], lamp: Option<f32>) -> Crowd {
        let gap = GAP;
        let width = |text: &str, font| ui.painter().layout_no_wrap(text.to_string(), font, FG).size().x;
        // what `Button::show` allocates for a text, chips' semibold and REC's icon taken as their few points more
        let button = |text: &str| width(text, body(12.0)) + 20.0 + gap;
        let name = self.path.file_name().map_or_else(|| "Untitled".into(), |name| name.to_string_lossy().into_owned());
        // the rules after the tabs and before Blackout, Blackout, then the chips
        let always = 2.0 * (RULE + gap) + BLACKOUT + gap + chips.iter().flatten().map(|chip| button(chip) + 20.0).sum::<f32>();
        // each part's width and the step at which it leaves the bar
        let parts = [
            (width("FRAKTVLIZER", display(15.0)) + gap, Crowd::Wordmark),
            (tabs.iter().map(|(name, _)| button(name) - gap).sum::<f32>() + gap, Crowd::Tabs),
            (92.0 + gap + button("Auto"), Crowd::Tempo),
            (
                // its key "T" as `Button` lays a Tint key out: 10 px of pill and a 6 px gap
                button(if auto { "Downbeat" } else { "Tap" })
                    + width("T", crate::widgets::key_font())
                    + 16.0
                    + engine::beats_per_bar() as f32 * 13.0
                    - 3.0
                    + gap
                    + width("00000000", mono(11.0))
                    + gap,
                Crowd::Tap,
            ),
            (RULE + gap + crate::view::LAUNCH_WIDTH + gap, Crowd::Launch),
            (button("Agent") + button("Map") + button("File") + lamp.map_or(0.0, |lamp| lamp + gap), Crowd::Buttons),
            (width(&name, body(12.0)) + 12.0 + gap, Crowd::Name),
        ];
        let room = ui.available_width();
        let need = |crowd: Crowd| {
            let picker = if crowd >= Crowd::Tabs { TABS_PICKER + gap } else { 0.0 };
            let more = if crowd >= Crowd::Name { button("…") } else { 0.0 };
            always + picker + more + parts.iter().filter(|(_, leaves)| crowd < *leaves).map(|(width, _)| width).sum::<f32>()
        };
        Crowd::ALL.into_iter().find(|crowd| need(*crowd) <= room).unwrap_or(Crowd::Tempo)
    }

    /// The top bar's overflow menu: what `crowd` left out of the bar, in the bar's order.
    fn crowded_out(&mut self, ui: &mut Ui, crowd: Crowd, (now, bpm, auto): (f64, f64, bool), show: &mut Show, setup: &mut Setup) {
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            self.show_name(ui);
        });
        menu::separator(ui);
        if crowd >= Crowd::Tempo {
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                self.tempo_fields(ui, bpm, auto, show);
            });
        }
        if crowd >= Crowd::Tap {
            let (label, name) = if auto { ("Downbeat", "tap-bar") } else { ("Tap", "tap") };
            if menu::item(ui, label, "", &info::text(name).body) {
                engine::lock(&self.tempo).tap(now);
            }
        }
        if crowd >= Crowd::Launch {
            menu::submenu(ui, "Launch", &info::text("quant").body, |ui| {
                for launch in engine::Launch::ALL {
                    if menu::choice(ui, launch.label(), "", launch == show.launch) {
                        show.launch = launch;
                    }
                }
            });
        }
        if crowd >= Crowd::Buttons {
            menu::submenu(ui, "File", &info::text("file").body, |ui| {
                ui.set_min_width(menu::WIDTH);
                self.file_menu(ui, show, setup);
            });
            if menu::choice(ui, "Map", "", self.map_mode) {
                self.map_mode = !self.map_mode;
            }
            if menu::choice(ui, "Agent", "", self.agent.open) {
                self.agent.open = !self.agent.open;
                self.agent.focus = self.agent.open;
            }
        }
    }

    /// The show's file name and, while there are unsaved changes, a dot.
    fn show_name(&self, ui: &mut Ui) {
        let name = self.path.file_name().map_or_else(|| "Untitled".into(), |name| name.to_string_lossy().into_owned());
        let galley = ui.painter().layout_no_wrap(name, body(12.0), DIM);
        let (rect, response) = ui.allocate_exact_size(galley.size() + Vec2::new(12.0, 0.0), Sense::hover());
        ui.painter().galley(Pos2::new(rect.left(), rect.center().y - galley.size().y / 2.0), galley, DIM);
        if self.edits.dirty {
            ui.painter().circle_filled(Pos2::new(rect.right() - 3.0, rect.center().y), 3.0, FG);
        }
        response.hint(ui, "unsaved");
    }
}
