//! The side panel: audio meters and spectrum, the program monitor and preview, and the composition's settings.

use super::*;

/// The Composition panel; returns where its mappable controls are, for Map mode, and whether
/// its settings were asked for (a click on the size, or on the effects).
/// The dock's Lights row, while the output setup has lights: whether Dark is on and the DMX lamp's colour.
pub(crate) struct LightsRow {
    pub dark: bool,
    pub lamp: Color32,
}

/// Returns the map spots, whether the composition's settings were asked for, and whether Dark was pressed.
/// Without `master` (Settings › Master layer off) the Effects row is left out: the chain doesn't play.
pub(crate) fn composition_panel(
    ui: &mut Ui,
    show: &mut Show,
    map_mode: bool,
    lights: Option<LightsRow>,
    master: bool,
) -> (Vec<(Rect, Target)>, bool, bool) {
    let rect = strip(ui, "Composition", "");
    let room = crate::widgets::strip_room(ui, rect, crate::widgets::caps_job("Composition"));
    // narrow, the size and rate go first: Settings is the link
    let summary = |colour, full| {
        let meta = crate::meta::Meta::new();
        let meta = if full {
            meta.number(crate::widgets::size_label(show.width, show.height), colour).number(format!("{} fps", show.fps), colour)
        } else {
            meta
        };
        meta.item("Settings", colour)
    };
    let full = summary(DIM, true).width(ui.painter()) <= room.width();
    let summary = |colour| summary(colour, full);
    let width = summary(DIM).width(ui.painter());
    let link =
        Rect::from_min_size(Pos2::new(rect.right() - 10.0 - width, rect.center().y - META_HEIGHT / 2.0), Vec2::new(width, META_HEIGHT));
    let settings = ui.interact(link, ui.scope_id().with("composition-settings"), Sense::click());
    summary(if settings.hovered() { FG } else { DIM }).paint(ui.painter(), link.left_center(), Align2::LEFT_CENTER);
    reachable(ui, &settings, || WidgetInfo::labeled(Role::Button, true, "Composition settings"));
    let mut open = settings.hint(ui, "comp").clicked();
    let spots = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            // the strobe's speed sits here, not in a row of its own: the dock has room for no more rows
            // the ×2 / ×½ toggles share the row too, each SPEED_TOGGLE wide after a 5 px gap
            let third = (ui.available_width() - 10.0 - 2.0 * (SPEED_TOGGLE + 5.0)) / 3.0;
            let strobe_reading = engine::EFFECTS.iter().find(|def| def.name == "Strobe").map(|def| def.reading(0));
            let (double_lit, half_lit) = (crate::controls::speed_at(show, 2.0), crate::controls::speed_at(show, 0.5));
            let (opacity, (speed, double, half), strobe_rate) = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let rate = Value::new("Strobe", &mut show.master.strobe_rate, 0.0..=1.0).default(0.5);
                    let rate = match strobe_reading {
                        Some(reading) => rate.reading(reading),
                        None => rate,
                    };
                    (
                        Value::new("Opacity", &mut show.master.opacity, 0.0..=1.0)
                            .default(1.0)
                            .percent()
                            .show(ui, third)
                            .hint(ui, "master"),
                        (
                            Value::new("Speed", &mut show.master.speed, 0.0..=2.0)
                                .default(1.0)
                                .suffix("×")
                                .show(ui, third)
                                .hint(ui, "speed"),
                            Button::new("×2").toggle(double_lit).width(SPEED_TOGGLE).show(ui).hint(ui, "speed-double"),
                            Button::new("×½").toggle(half_lit).width(SPEED_TOGGLE).show(ui).hint(ui, "speed-half"),
                        ),
                        rate.show(ui, third).hint(ui, "strobe-rate"),
                    )
                })
                .inner;
            if master {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let names: Vec<String> = show
                        .effects
                        .iter()
                        .map(|effect| if effect.enabled { effect.kind.clone() } else { format!("{} (off)", effect.kind) })
                        .collect();
                    let list = if names.is_empty() { "none".to_string() } else { names.join(" → ") };
                    let width = ui.available_width() - ROW - 2.0;
                    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW), Sense::click());
                    ui.painter().rect_filled(rect, 0.0, CONTROL);
                    ui.painter().text(Pos2::new(rect.left() + 8.0, rect.center().y), Align2::LEFT_CENTER, "Effects", body(12.0), MUTE);
                    ui.painter().with_clip_rect(rect.shrink(1.0)).text(
                        Pos2::new(rect.right() - 8.0, rect.center().y),
                        Align2::RIGHT_CENTER,
                        list,
                        body(12.0),
                        if names.is_empty() { MUTE } else { FG },
                    );
                    reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, "Composition effects"));
                    let dropping = response.dnd_hover_payload::<Drag>().is_some_and(|drag| matches!(*drag, Drag::Effect(_)));
                    if dropping {
                        ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, focus()), StrokeKind::Inside);
                    }
                    if let Some(drag) = response.dnd_release_payload::<Drag>()
                        && let Drag::Effect(name) = &*drag
                    {
                        add_effect(&mut show.effects, name);
                    }
                    if response.hint(ui, "compfx").clicked() {
                        open = true;
                    }
                    let mut added = None;
                    let add = Button::new("+").width(ROW).show(ui).hint(ui, "compfx");
                    reachable(ui, &add, || WidgetInfo::labeled(Role::Button, true, "Add composition effect"));
                    egui::Popup::menu(&add).width(menu::WIDTH).show(|ui| effect_items(ui, |name| added = Some(name)));
                    if let Some(name) = added {
                        add_effect(&mut show.effects, name);
                    }
                });
            }
            let fader = crate::transitions::crossfader(ui, &mut show.crossfader);
            let (strobe, blackout) = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    // narrow, the two buttons give up width before the curve picker drops under 60
                    let button = ((ui.available_width() - 12.0 - 60.0) / 2.0).clamp(0.0, 110.0);
                    let width = ui.available_width() - 2.0 * (button + 6.0);
                    crate::transitions::curve_picker(ui, &mut show.crossfader, width);
                    let strobing = show.master.strobe || show.master.strobe_auto;
                    let strobe = if strobing { Button::new("STROBE").chip() } else { Button::new("Strobe") };
                    let strobe = strobe.key("S").width(button).show(ui).hint(ui, "strobe");
                    let blackout = if show.master.blackout { Button::new("BLACKOUT").chip() } else { Button::new("Blackout") };
                    (strobe, blackout.key("B").width(button).show(ui).hint(ui, "blackout"))
                })
                .inner;
            // lit by Autopilot's burst too, so a click on it ends that rather than switching the strobe on
            if strobe.clicked() && !map_mode {
                let off = show.master.strobe || show.master.strobe_auto;
                (show.master.strobe, show.master.strobe_auto) = (!off, false);
            }
            if blackout.clicked() && !map_mode {
                show.master.blackout = !show.master.blackout;
            }
            if double.clicked() && !map_mode {
                crate::controls::toggle_speed(show, 2.0);
            }
            if half.clicked() && !map_mode {
                crate::controls::toggle_speed(show, 0.5);
            }
            let mut spots = vec![
                (opacity.rect, Target::MasterOpacity),
                (speed.rect, Target::MasterSpeed),
                (double.rect, Target::SpeedDouble),
                (half.rect, Target::SpeedHalf),
                (strobe_rate.rect, Target::StrobeRate),
                (fader, Target::Crossfader),
                (strobe.rect, Target::StrobeToggle),
                (blackout.rect, Target::BlackoutToggle),
            ];
            let mut dark_pressed = false;
            // the Lights row (Decided 6): the one master, and Dark in Blackout's column
            if let Some(LightsRow { dark, lamp }) = lights {
                let (master, dark_button) = ui
                    .horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let width = ui.available_width() - 110.0 - 6.0;
                        let master = Value::new("Lights", &mut show.master.lights, 0.0..=1.0)
                            .default(1.0)
                            .percent()
                            .show(ui, width)
                            .hint(ui, "more-lights-master");
                        let label = ui.painter().layout_no_wrap("Lights".into(), body(12.0), MUTE).size().x;
                        ui.painter().circle_filled(Pos2::new(master.rect.left() + 8.0 + label + 9.0, master.rect.center().y), 3.0, lamp);
                        let button = if dark { Button::new("LIGHTS DARK").chip() } else { Button::new("Dark") };
                        let button = button.key("⇧B").width(110.0).show(ui).hint(ui, "more-dark");
                        (master, button)
                    })
                    .inner;
                dark_pressed = dark_button.clicked() && !map_mode;
                spots.push((master.rect, Target::Lights(crate::controls::LightsControl::Master)));
                spots.push((dark_button.rect, Target::Lights(crate::controls::LightsControl::Dark)));
            }
            (spots, dark_pressed)
        })
        .inner;
    (spots.0, open, spots.1)
}

/// The audio input's spectrum as bars, 30 Hz to 15 kHz on a log scale, coloured by level like the meters.
pub(crate) fn spectrum_view(ui: &mut Ui, spectrum: &[f32; engine::SPECTRUM_BINS]) {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 42.0), Sense::hover());
    response.hint(ui, "audio");
    let well = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 30.0));
    let painter = ui.painter();
    painter.rect_filled(well, 0.0, WELL);
    painter.rect_stroke(well, 0.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
    let inner = well.shrink(3.0);
    let step = inner.width() / spectrum.len() as f32;
    for (i, level) in spectrum.iter().map(|level| level.clamp(0.0, 1.0)).enumerate() {
        let x = inner.left() + i as f32 * step;
        let top = inner.bottom() - (inner.height() * level).max(1.0);
        painter.rect_filled(Rect::from_min_max(Pos2::new(x, top), Pos2::new(x + step - 1.0, inner.bottom())), 0.0, meter_colour(level));
    }
    // where each frequency sits: bin i is 30 Hz · 2^(9i/63), so a frequency's place is log2(hz/30)/9
    for (hz, label) in [(30.0_f32, "30"), (100.0, "100"), (1000.0, "1k"), (10000.0, "10k Hz")] {
        let x = inner.left() + inner.width() * (hz / 30.0).log2() / 9.0;
        let align = if hz <= 30.0 { Align2::LEFT_TOP } else { Align2::CENTER_TOP };
        painter.text(Pos2::new(x, well.bottom() + 2.0), align, label, mono(TYPE_TAG), FAINT);
    }
}

/// A light that glows violet (modulation) as `level` rises, with its name.
/// A light for a hit: it lights only on the strong part of `level` and fades over a quarter
/// second, so it blinks once per kick instead of flickering with every frame (user, 2026-11-15).
pub(crate) fn lamp(ui: &mut Ui, rect: Rect, name: &str, level: f32) {
    let id = ui.scope_id().with(("lamp", name));
    ui.interact(rect, id, Sense::hover()).hint(ui, "audio");
    let now = ui.input(|input| input.time);
    let (held, then): (f32, f64) = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    let held = level.clamp(0.0, 1.0).max(held * (-(now - then) as f32 / 0.25).exp());
    ui.data_mut(|data| data.insert_temp(id, (held, now)));
    let light = Rect::from_center_size(Pos2::new(rect.left() + 5.0, rect.center().y), Vec2::splat(10.0));
    ui.painter().rect_filled(light, 0.0, RAISED.lerp_to_gamma(focus(), ((held - 0.6) / 0.4).clamp(0.0, 1.0)));
    ui.painter().text(Pos2::new(light.right() + 6.0, rect.center().y), Align2::LEFT_CENTER, name, semibold(10.5), MUTE);
}

impl App {
    /// The Audio panel; returns the Gain box's place for Map mode.
    pub fn audio(&mut self, ui: &mut Ui, show: &Show) -> Rect {
        let header = strip(ui, "Audio", "");
        let current = self.audio_input.as_deref().unwrap_or("Default input");
        let text = ui.painter().layout_no_wrap(current.to_string(), body(11.0), FG).size().x;
        let room = crate::widgets::strip_room(ui, header, crate::widgets::caps_job("Audio"));
        let width = (text + 30.0).min(header.width() / 2.0).min(header.right() - 4.0 - room.left());
        let spot = Rect::from_min_max(
            Pos2::new(header.right() - 4.0 - width, header.top() + 2.0),
            Pos2::new(header.right() - 4.0, header.bottom() - 3.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(spot), |ui| self.audio_picker(ui, spot.size()));
        let (bands, spectrum) = (self.levels.bands(), self.levels.spectrum());
        // the same reading as the Kick and Hats modulators, in the header beside the name
        let signals = Signals { bands, spectrum, ..Signals::default() };
        for (index, (name, (low, high))) in [("KICK", engine::KICK_HZ), ("HATS", engine::HATS_HZ)].into_iter().enumerate() {
            let lamp_spot =
                Rect::from_min_size(Pos2::new(header.left() + 70.0 + index as f32 * 56.0, header.top()), Vec2::new(48.0, header.height()));
            // the lamps only show what the meters below show too, so they give way to the input picker
            if lamp_spot.right() + 8.0 <= spot.left() {
                lamp(ui, lamp_spot, name, signals.loudest(low, high));
            }
        }
        egui::Frame::new()
            .inner_margin(10)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                spectrum_view(ui, &spectrum);
                // peaks hold 1.5 s, then drop to the level; the panel redraws with every preview, so they move live
                let id = ui.scope_id().with("audio peaks");
                let now = ui.input(|input| input.time);
                let mut peaks: [(f32, f64); 3] = ui.data(|data| data.get_temp(id)).unwrap_or_default();
                for (peak, level) in peaks.iter_mut().zip(bands) {
                    if level >= peak.0 || now - peak.1 > 1.5 {
                        *peak = (level, now);
                    }
                }
                ui.data_mut(|data| data.insert_temp(id, peaks));
                crate::widgets::band_meters(ui, bands, peaks.map(|(peak, _)| peak)).hint(ui, "audio");
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let room = (ui.available_width() - 4.0 * 2.0 - 44.0).max(160.0);
                    let response = self.gain_value(ui, room * 0.55);
                    let mut release = self.levels.release();
                    Value::new("Release", &mut release, control::RELEASE_RANGE)
                        .default(control::RELEASE)
                        .decimals(2)
                        .suffix(" s")
                        .show(ui, room * 0.45)
                        .hint(ui, "release");
                    if release != self.levels.release() {
                        self.levels.set_release(release);
                    }
                    self.auto_gain_button(ui, show);
                    response.rect
                })
                .inner
            })
            .inner
    }

    /// The audio input's Gain box; a hand on it ends Auto gain, which would overwrite it at once.
    pub(crate) fn gain_value(&mut self, ui: &mut Ui, width: f32) -> egui::Response {
        // Auto moves the gain from the audio thread: compare with what was read, not a fresh read
        let before = self.levels.gain();
        let mut gain = before;
        let response = Value::new("Gain", &mut gain, 0.0..=crate::controls::MAX_GAIN)
            .default(2.0)
            .decimals(1)
            .suffix("×")
            .show(ui, width)
            .hint(ui, "gain");
        if gain != before {
            self.levels.set_auto_gain(false);
            self.levels.set_gain(gain);
        }
        response
    }

    /// Auto gain on or off, a Map mode spot.
    pub(crate) fn auto_gain_button(&mut self, ui: &mut Ui, show: &Show) {
        let auto = self.levels.auto_gain();
        let auto_button = Button::new("Auto").on(auto).show(ui).hint(ui, "autogain");
        if !self.map_spot(ui, auto_button.rect, Target::AutoGain, show) && auto_button.clicked() {
            self.levels.set_auto_gain(!auto);
        }
    }

    /// The monitor of what the output shows, the newest preview of the composition.
    pub fn program(&mut self, ui: &mut Ui, width: f32) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, width * 9.0 / 16.0), Sense::hover());
        // with its 2 px edge
        self.monitors.push(rect.expand(2.0));
        ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
        // the texture is the composition squeezed to 16:9; drawn at the composition's shape it is right again
        let picture = composition_in(rect, &engine::lock(&self.show));
        if let Some(monitor) = self.monitor() {
            ui.painter().image(monitor, picture, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        ui.painter().rect_stroke(rect, 0.0, Stroke::new(2.0, focus()), StrokeKind::Outside);
        response
    }

    /// The Preview monitor: the cued clip alone (its thumbnail); a click fires it.
    pub(crate) fn preview_monitor(&mut self, ui: &mut Ui, show: &mut Show, width: f32) {
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, width * 9.0 / 16.0), Sense::click());
        self.monitors.push(rect.expand(1.0));
        ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
        // while Autopilot has a plan, Preview shows it; the cue comes back once it lands
        let picture = composition_in(rect, show);
        let auto = self.autopilot_preview(ui, show, picture);
        if let Some(cue) = self.cue.filter(|_| auto.is_none()) {
            thumbnail(ui, picture, self.picture(ui, cue, picture), Color32::WHITE);
        }
        self.preview_caption = auto;
        ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, LINE_STRONG), StrokeKind::Outside);
        reachable(ui, &response, || WidgetInfo::labeled(Role::Button, self.cue.is_some(), "Preview, fire the clip in preview"));
        let response = response.hint(ui, "preview");
        if response.clicked()
            && let Some(cue) = self.cue
        {
            let now = ui.input(|input| input.modifiers.shift);
            self.fire(Fire::Clip(cue), show, now);
        }
    }

    /// The fps readout at the strip's right end, a button (user, 2026-12-03): either click opens
    /// the frame rate caps the output's formats use, Freeze, and each of them to map.
    fn frame_rate_menu(&mut self, ui: &mut Ui, strip: Rect, (shown, colour): (&str, Color32), show: &mut Show) {
        const FORMATS: [(u32, &str); 6] =
            [(24, "Film"), (25, "PAL video"), (30, "NTSC, web"), (50, "PAL broadcast"), (60, "Screens"), (120, "High refresh")];
        let galley = ui.painter().layout_no_wrap(shown.to_string(), body(11.0), colour);
        let text =
            Rect::from_min_size(Pos2::new(strip.right() - 10.0 - galley.size().x, strip.center().y - galley.size().y / 2.0), galley.size());
        let response = ui.interact(text.expand2(Vec2::new(6.0, 3.0)), egui::Id::unique("fps cap"), Sense::click());
        if response.hovered() || response.has_focus() {
            ui.painter().rect_filled(response.rect, 2.0, CONTROL);
        }
        ui.painter().galley(text.min, galley, colour);
        reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, format!("Frame rate, {shown}")));
        let response = response.hint(ui, "fps-cap").on_hover_cursor(egui::CursorIcon::PointingHand);
        // one menu for both buttons: egui's click menu and context menu share an id, and each closes the other
        let open = (response.clicked() || response.secondary_clicked()).then_some(egui::SetOpenCommand::Bool(true));
        egui::Popup::context_menu(&response).open_memory(open).width(menu::WIDTH).show(|ui| {
            menu::heading(ui, "Frame rate");
            for (fps, format) in FORMATS {
                if menu::choice(ui, &format!("{fps} fps"), format, show.fps == fps && !show.master.freeze) {
                    (show.fps, show.master.freeze) = (fps, false);
                }
            }
            if menu::choice(ui, "Freeze", "0 fps", show.master.freeze) {
                show.master.freeze = !show.master.freeze;
            }
            menu::submenu(ui, "Map to control", "Move a knob, press a pad or key next: it then picks this.", |ui| {
                for fps in FORMATS.map(|(fps, _)| fps).into_iter().chain([0]) {
                    let name = if fps == 0 { "Freeze".to_string() } else { format!("{fps} fps") };
                    if menu::item(ui, &name, "", "A press picks it; Freeze turns on and off.") {
                        self.map_to(Target::FrameRate(fps), show);
                    }
                }
            });
        });
    }

    pub(crate) fn side(&mut self, ui: &mut Ui, show: &mut Show) {
        // what the engine makes, not what a screen shows: with every screen at None it still renders
        let (fps, colour) = if self.output_stopped() {
            ("stopped".to_string(), RED)
        } else if show.master.freeze {
            ("frozen".to_string(), ORANGE)
        } else {
            (format!("{:.0} fps", self.rendered), crate::shell::fps_colour(self.rendered, show.fps, MUTE))
        };
        let rect = strip(ui, "Preview and program", "");
        self.frame_rate_menu(ui, rect, (&fps, colour), show);
        egui::Frame::new().inner_margin(8).show(ui, |ui| {
            profiling::scope!("monitors");
            let half = (ui.available_width() - 6.0) / 2.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.vertical(|ui| {
                    ui.set_width(half);
                    self.preview_monitor(ui, show, half);
                    let cued = self.preview_caption.take().unwrap_or_else(|| {
                        self.cue.and_then(|cue| clips::clip(show, cue)).map_or("empty".into(), |clip| clip.title().to_string())
                    });
                    self.monitor_caption(ui, crate::floating::View::Preview, DIM, &cued);
                });
                ui.vertical(|ui| {
                    ui.set_width(half);
                    self.program(ui, half).hint(ui, "monitor");
                    self.monitor_caption(ui, crate::floating::View::Program, FG, &crate::widgets::size_label(show.width, show.height));
                });
            });
        });
        if self.autopilot_on() && !self.jam.on {
            self.autopilot_next_panel(ui, show);
        }
        match self.inspect {
            Inspect::Composition => {
                let heading = strip_named(ui, "Master", &show.name, "");
                // the way back to the layer: in Jam the lanes, whose headers pick a layer, are not shown
                let mut bar = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(heading.shrink2(Vec2::new(4.0, 3.0)))
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                if Button::new("Close").quiet().height(18.0).show(&mut bar).hint(ui, "comp-close").clicked() {
                    self.inspect = Inspect::Layer;
                }
                egui::ScrollArea::vertical().id_salt("inspector").show(ui, |ui| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin { left: 8, right: 8, top: 4, bottom: 8 })
                        .show(ui, |ui| self.composition_inspector(ui, show));
                });
                return;
            }
            Inspect::Group(group) if group < show.groups.len() => {
                strip_named(ui, "Group", &show.groups[group].name, &format!("{} layers", crate::structure::members(show, group).len()));
                egui::ScrollArea::vertical().id_salt("inspector").show(ui, |ui| {
                    egui::Frame::new()
                        .inner_margin(egui::Margin { left: 8, right: 8, top: 4, bottom: 8 })
                        .show(ui, |ui| self.group_inspector(ui, show, group));
                });
                return;
            }
            _ => {}
        }
        let layers = self.picked_layers(show);
        if layers.len() > 1 {
            let names: Vec<&str> = layers.iter().map(|i| show.layers[*i].name.as_str()).collect();
            strip(ui, &format!("{} layers", layers.len()), &names.join(", "));
            egui::ScrollArea::vertical().id_salt("inspector").show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin { left: 8, right: 8, top: 4, bottom: 8 })
                    .show(ui, |ui| self.layers_inspector(ui, show, &layers));
            });
            return;
        }
        let selected = self.selected.min(show.layers.len().saturating_sub(1));
        let Some(layer) = show.layers.get(selected) else { return };
        let shown = self.inspected_column(show, selected);
        let clip = shown.and_then(|column| Some((column, layer.clips.get(column)?.as_ref()?.title().to_string())));
        let right = match clip {
            None => "nothing playing".into(),
            Some((column, name)) if shown == layer.playing => format!("{name} in column {}", column + 1),
            Some((column, name)) => format!("{name} in column {}, not playing", column + 1),
        };
        strip_named(ui, "Layer", &layer.name, &right);
        egui::ScrollArea::vertical().id_salt("inspector").show(ui, |ui| {
            egui::Frame::new()
                .inner_margin(egui::Margin { left: 8, right: 8, top: 4, bottom: 8 })
                .show(ui, |ui| self.inspector(ui, show, selected));
        });
    }
}

/// The largest rect of the composition's shape centred in `rect`, for a monitor of another shape.
fn composition_in(rect: Rect, show: &Show) -> Rect {
    let aspect = show.width.max(1) as f32 / show.height.max(1) as f32;
    let size = if aspect >= rect.aspect_ratio() {
        Vec2::new(rect.width(), rect.width() / aspect)
    } else {
        Vec2::new(rect.height() * aspect, rect.height())
    };
    Rect::from_center_size(rect.center(), size)
}

const SPEED_TOGGLE: f32 = 40.0;
