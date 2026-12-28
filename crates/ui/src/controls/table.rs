//! The Control workspace's mapping table and what an input does to the mappings (`App::control`).

use super::*;

/// The heading the built-in keys fold under (Decision 6), and the line beside it.
const BUILTIN_HEADING: &str = "Built-in keys";
const BUILTIN_LINE: &str = "change or turn off like your own";
/// The warning mark after a target, as the ControlTable board's 14 px.
const WARN_SIZE: f32 = 14.0;
/// Seconds the strobe's key is held before letting go turns it off again: shorter is a tap. A guess.
const STROBE_HELD: f64 = 0.3;

impl App {
    /// Where a switch target stands, for the Value cell; None for a target that is no switch.
    pub(crate) fn toggle_state(&self, target: Target, show: &Show) -> Option<bool> {
        if let Some(on) = target.switch(show) {
            return Some(on);
        }
        // the switches the app holds itself
        Some(match target {
            Target::AutoTempo => engine::lock(&self.tempo).auto,
            Target::AutoGain => self.levels.auto_gain(),
            Target::LargeProgram => self.prefs.program_large && !self.prefs.patch_under,
            Target::Panels => !self.prefs.dock_folded,
            Target::Jam(JamControl::Toggle) => self.jam.on,
            Target::Jam(JamControl::Lock(kind)) => *self.jam.locks.get(kind)?,
            Target::Autopilot(AutopilotControl::Toggle) => self.autopilot_on(),
            Target::Autopilot(AutopilotControl::CatchDrops) => self.prefs.autopilot.catch_drops,
            Target::Lights(control) if control.toggles() => {
                let live = engine::lock(&self.lights);
                match control {
                    LightsControl::Dark => live.dark,
                    LightsControl::House => live.house,
                    LightsControl::MoversOff => live.movers_off,
                    _ => live.strobes_off,
                }
            }
            _ => return None,
        })
    }

    /// Handle one control input: teach it to the mapping that is learning, else apply it to every
    /// target mapped to its source.
    pub fn control(&mut self, event: Event, show: &mut Show) {
        // our own echo coming back through a loopback port (IAC, Midi Through, loopMIDI) is no input
        if !self.echo.held.heard(&event) {
            return;
        }
        let now = self.start.elapsed().as_secs_f64();
        self.last_input = Some(event.clone());
        let before = self.input_values.get(&event.source).map(|(value, _)| *value);
        self.input_values.insert(event.source.clone(), (event.value, now));
        if !event.device.is_empty() {
            self.devices_seen.insert(event.device.clone(), now);
        }
        match event.source {
            Source::Cc { .. } | Source::Note { .. } => self.midi_seen = now,
            Source::Osc(_) => self.osc_seen = now,
            Source::Key(_) | Source::Dmx { .. } => {}
        }
        // a release (0) is not worth learning: it is the tail of whatever was pressed before Learn
        if let Some(learning) = self.learning.filter(|_| event.value > 0.0) {
            if self.conflict.is_some() {
                return;
            } // still waiting for Replace, Use both or Cancel
            let taken = self.mappings.iter().enumerate().any(|(row, m)| row != learning && m.source.as_ref() == Some(&event.source));
            if taken {
                self.conflict = Some(Conflict { row: learning, source: event.source });
                return;
            }
            if let Some(mapping) = self.mappings.get_mut(learning) {
                mapping.source = Some(event.source.clone());
                let said = format!("Mapped {} to {}", source_text(&event.source), mapping.target.label(show));
                self.say(Ok(said));
            }
            self.learning = None;
            return;
        }
        // in Jam a column input picks a tile, and a second press on the waiting tile calls it off: only a press counts
        let tiles = self.jam.on && self.workspace == crate::Workspace::Perform;
        // the last is the range, whose ends stand in for a value outside it: the control could never reach that
        let targets: Vec<(Target, f32, Option<f32>, [f32; 2])> = self
            .mappings
            .iter()
            .filter(|mapping| mapping.source.as_ref() == Some(&event.source))
            // a stepped input ("Acts as" Trigger or Steps) sends only when it reaches another step
            .filter(|mapping| mapping.steps.is_none() || before.is_none_or(|before| mapping.value(before) != mapping.value(event.value)))
            // a toggle flips only when the value crosses half, so a knob moving above half is one press
            .filter(|mapping| {
                !(mapping.target.presses_once() || tiles && matches!(mapping.target, Target::Column(_)))
                    || before.is_none_or(|before| mapping.value(before) <= 0.5)
            })
            .map(|mapping| (mapping.target, mapping.value(event.value), before.map(|before| mapping.value(before)), mapping.range))
            .collect();
        for (target, value, was, [from, to]) in targets {
            // Settings › Knobs and faders › Pick up: a knob takes over a value only once it reaches it
            if self.prefs.pickup
                && matches!(event.source, Source::Cc { .. })
                && let Some(level) = target.level(show).map(|level| level.max(from.min(to)).min(from.max(to)))
                && !catches(was, value, level)
            {
                self.say(Ok(format!("{} picks up at {level:.2}: move it past there", source_text(&event.source))));
                continue;
            }
            self.act_on(target, value, show, now);
        }
    }

    /// Let an input of `value` (0..1) act on `target`, whatever sent it: a controller (`control`)
    /// or the phone (`companion_act`). `now` is the app's clock, for a tap.
    pub(crate) fn act_on(&mut self, target: Target, value: f32, show: &mut Show, now: f64) {
        let pressed = value > 0.5;
        // clips and columns fired from a controller wait for the beat like clicked ones
        match target {
            // so are they in the 3D tab's Jam
            Target::Column(tile) | Target::Jam(JamControl::Pick(tile))
                if self.three.jam.on && self.workspace == crate::Workspace::ThreeD =>
            {
                if pressed {
                    self.three_jam_pick(tile, show);
                }
            }
            // in Jam the column controls are the tiles: the eight keys and pads already under the hand
            Target::Column(tile) | Target::Jam(JamControl::Pick(tile)) if self.jam.on && self.workspace == crate::Workspace::Perform => {
                if pressed {
                    self.jam_pick(tile, show, false);
                }
            }
            Target::Clip { layer, column } if pressed && show.launch != crate::clips::Launch::Off => {
                self.fire(crate::clips::Fire::Clip((layer, column)), show, false)
            }
            Target::Column(column) if pressed && show.launch != crate::clips::Launch::Off => {
                self.fire(crate::clips::Fire::Column(column), show, false)
            }
            Target::GroupColumn { group, column } => {
                if pressed {
                    let now = show.launch == crate::clips::Launch::Off;
                    self.fire(crate::clips::Fire::GroupColumn(group, column), show, now);
                }
            }
            Target::Cue { cue, set } => {
                if pressed {
                    self.cue_point(show, cue, set);
                }
            }
            // a deck switch moves clips, pictures and picks along, which only the app can do
            Target::Deck(deck) => {
                if pressed && deck < crate::structure::deck_names(show).len() {
                    self.act(crate::deck::Act::SwitchDeck(deck), show);
                }
            }
            Target::ObjectDice { object, child } => {
                if pressed {
                    self.three_dice(object, child, show);
                }
            }
            Target::Jam(control) => self.jam_control(control, value, show),
            Target::Capture(control) => self.capture_control(control, value),
            Target::Autopilot(control) => self.autopilot_control(control, value, show),
            Target::Lights(control) if control != LightsControl::Master => self.lights_control(control, value),
            Target::LightFeature { light, feature } => self.light_feature(light, feature, value),
            Target::Gate(gate) => press_gate(&self.gates, gate, pressed),
            Target::AudioGain => {
                // a gain set by hand ends Auto, which would overwrite it at once
                self.levels.set_auto_gain(false);
                self.levels.set_gain(value * MAX_GAIN);
            }
            Target::AudioRelease => self.levels.set_release(egui::lerp(control::RELEASE_RANGE, value)),
            Target::AutoGain => {
                if pressed {
                    self.levels.set_auto_gain(!self.levels.auto_gain());
                }
            }
            Target::LargeProgram => match (pressed, self.jam.on) {
                (true, true) => self.refuse("Program is large in Classic only: Jam's tiles keep their room"),
                (true, false) => self.toggle_large_program(),
                _ => {}
            },
            Target::Panels => {
                if pressed {
                    self.toggle_panels();
                }
            }
            // fired at once by hand (Launch off): Autopilot counts from here
            Target::Clip { .. } | Target::Column(_) if pressed => self.fire(
                match target {
                    Target::Column(column) => crate::clips::Fire::Column(column),
                    Target::Clip { layer, column } => crate::clips::Fire::Clip((layer, column)),
                    _ => unreachable!("matched above"),
                },
                show,
                true,
            ),
            Target::StrobeToggle => self.strobe_pressed(pressed, show, now),
            _ => target.apply(value, show, &mut engine::lock(&self.tempo), now),
        }
    }

    /// The strobe's key or pad (user, 2026-12-07): a tap switches it on or off; held past `STROBE_HELD`
    /// after switching it on, it strobes only while held. A press repeated while held (a key's repeat)
    /// does nothing.
    pub(crate) fn strobe_pressed(&mut self, pressed: bool, show: &mut Show, now: f64) {
        match (pressed, self.strobe_press) {
            (true, None) => {
                show.master.strobe = !show.master.strobe;
                self.strobe_press = Some((now, show.master.strobe));
            }
            (false, Some((since, turned_on))) => {
                self.strobe_press = None;
                if turned_on && now - since >= STROBE_HELD {
                    show.master.strobe = false;
                }
            }
            _ => {}
        }
    }

    /// Tell every mapped controller its target's value where it changed (M1), once a frame after
    /// the frame's edits, whatever made them (a controller, the mouse, undo, the Agent, Autopilot).
    /// The first mapping of a source speaks for it.
    pub fn echo_mappings(&mut self, show: &mut Show) {
        if !self.echo.open() {
            return;
        }
        let mut told = std::collections::HashSet::new();
        // the tempo is the app's, not the show's, so `Target::shown` can't read it
        let bpm = bpm_value(engine::lock(&self.tempo).bpm);
        for mapping in &self.mappings {
            let Some(source) = mapping.source.as_ref().filter(|source| !told.contains(source)) else { continue };
            // the first mapping of a source that holds a value speaks for it (a button holds none)
            let shown = match mapping.target {
                Target::Bpm => Some(bpm),
                // the desk's state is the app's, not the show's (pad lights, D9)
                Target::Lights(LightsControl::Desk(code)) => self.desk_shown(code),
                target => target.shown(show),
            };
            if let Some(value) = shown {
                told.insert(source);
                self.echo.send(source, mapping.input_for(value));
            }
        }
    }

    /// Let go of a flash a key holds once no key is down or the window lost the focus: its release
    /// never comes while a text field has the keys (`App::keys` returns early) or another window has
    /// them, and a frame left white is the worst a lost release can do. A pad's or note's hold stays.
    pub fn release_lost_flash(&mut self, ctx: &egui::Context, show: &mut Show) {
        if !show.master.flash || ctx.input(|input| input.focused && !input.keys_down.is_empty()) {
            return;
        }
        let held_by_key =
            |mapping: &&crate::controls::Mapping| mapping.target == Target::Flash && matches!(mapping.source, Some(Source::Key(_)));
        let keys: Vec<Source> = self.mappings.iter().filter(held_by_key).filter_map(|mapping| mapping.source.clone()).collect();
        let mut released = false;
        for key in keys {
            if let Some((value, _)) = self.input_values.get_mut(&key).filter(|(value, _)| *value > 0.5) {
                (*value, released) = (0.0, true);
            }
        }
        if released {
            show.master.flash = false;
        }
    }

    /// Let go of every envelope gate no mapping holds any more (its row deleted or relearnt, another
    /// mappings file loaded while a pad was down), or nothing could ever release it.
    pub fn release_lost_gates(&mut self) {
        for gate in 0..engine::GATES {
            if !self.mappings.iter().any(|m| m.target == Target::Gate(gate) && m.source.is_some()) {
                press_gate(&self.gates, gate, false);
            }
        }
    }

    /// Answer the Learn conflict: Replace takes the source off every other row (a built-in one is
    /// then off), Use both keeps it there too; Cancel keeps learning.
    pub fn resolve(&mut self, answer: Option<bool>) {
        let Some(Conflict { row, source }) = self.conflict.take() else { return };
        let Some(replace) = answer else { return };
        if replace {
            for (other, mapping) in self.mappings.iter_mut().enumerate() {
                if other != row && mapping.source.as_ref() == Some(&source) {
                    mapping.source = None;
                }
            }
        }
        if let Some(mapping) = self.mappings.get_mut(row) {
            mapping.source = Some(source);
        }
        self.learning = None;
    }

    /// The whole Control workspace under the top bar.
    pub fn controlling(&mut self, ui: &mut Ui, show: &Show) {
        crate::shell::columns(
            self,
            ui,
            &mut (),
            crate::shell::Sides::new("Devices", "Mapping"),
            |app, ui, _| app.devices(ui, show),
            |app, ui, _| app.mapping_inspector(ui, show),
            |app, ui, _| app.mapping_table(ui, show),
        );
    }

    fn mapping_table(&mut self, ui: &mut Ui, show: &Show) {
        // the count is in the All filter; the bar would cover it here
        let header = strip(ui, "Mappings", "");
        // the filters and Keyboard from the left; the search, + Mapping and the file's actions at the right end
        let mut bar = crate::toolbar::Toolbar::new(ui, header, crate::widgets::caps_job("Mappings"));
        let clicked = |response: Option<egui::Response>| response.is_some_and(|response| response.clicked());
        if clicked(bar.end("load", |ui| Button::new("Load…").quiet().show(ui).hint(ui, "loadwarn"))) {
            self.pending_load =
                Some(read(&self.mappings_path).map_err(|e| format!("Could not load {}: {e}", self.mappings_path.display())));
        }
        if clicked(bar.end("save", |ui| Button::new("Save").quiet().show(ui).hint(ui, "mapfile"))) {
            let said = match save(&self.mappings, self.dmx_in, &self.mappings_path) {
                Ok(()) => {
                    self.mappings_written = Some((self.mappings.clone(), self.dmx_in));
                    self.remember_files();
                    Ok(format!("Saved {}", self.mappings_path.display()))
                }
                Err(e) => Err(format!("Could not save {}: {e}", self.mappings_path.display())),
            };
            self.say(said);
        }
        if clicked(bar.end("add", |ui| Button::new("+ Mapping").show(ui).hint(ui, "addmap"))) {
            self.mappings.push(Mapping::new(None, Target::MasterOpacity));
            self.learning = Some(self.mappings.len() - 1);
            self.mapping_picked = self.learning;
        }
        bar.end("find", |ui| {
            let id = ui.make_persistent_id("mapping find");
            let width = ui.available_width().clamp(80.0, 120.0);
            crate::widgets::search_field(ui, &mut self.mapping_find, id, "Filter", "", Vec2::new(width, ROW)).hint(ui, "filters")
        });
        let counts: Vec<String> = FILTERS
            .iter()
            .enumerate()
            .map(|(i, name)| if i == 0 { format!("{name} {}", self.mappings.len()) } else { name.to_string() })
            .collect();
        let names: Vec<&str> = counts.iter().map(String::as_str).collect();
        if let Some(Some(picked)) = bar.add("filters", |ui| crate::widgets::segmented(ui, &names, self.mapping_filter, None)) {
            self.mapping_filter = picked;
        }
        // after the filters, the first to leave a narrow toolbar: ? opens it anywhere
        bar.rule();
        if clicked(bar.add("keyboard", |ui| Button::new("Keyboard").quiet().key("?").show(ui).hint(ui, "keymap"))) {
            self.keyboard = true;
        }

        self.load_banner(ui);
        let mut columns = [28.0, 190.0, 0.0, 150.0, 110.0, 64.0];
        let width = ui.available_width();
        // narrow, the Value meter goes (the Inputs panel shows what comes in) and Source gives
        // some room, so Target keeps some and Learn stays on the panel as long as it can
        if width - 20.0 - columns.iter().sum::<f32>() < 80.0 {
            (columns[1], columns[3]) = (150.0, 0.0);
        }
        let flexible = (width - 20.0 - columns.iter().sum::<f32>()).max(60.0);
        columns[2] = flexible;
        let xs: Vec<f32> = columns
            .iter()
            .scan(10.0, |x, w| {
                let at = *x;
                *x += w;
                Some(at)
            })
            .collect();
        let (head, _) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::hover());
        ui.painter().hline(head.x_range(), head.bottom() - 0.5, Stroke::new(1.0, LINE));
        for ((x, title), _) in xs.iter().zip(["", "Source", "Target", "Value", "Range", ""]).zip(columns).filter(|(_, w)| *w > 0.0) {
            let galley = ui.painter().layout_job(crate::widgets::caps_job(title));
            ui.painter().galley(Pos2::new(head.left() + x, head.center().y - galley.size().y / 2.0), galley, MUTE);
        }
        let now = self.start.elapsed().as_secs_f64();
        let find = self.mapping_find.trim().to_lowercase();
        let mut remove = None;
        let mut folded = self.prefs.builtins_folded;
        let (mut heading_drawn, mut in_block) = (false, false);
        egui::ScrollArea::vertical().id_salt("mapping rows").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for row in 0..self.mappings.len() {
                let mapping = &self.mappings[row];
                let source = mapping
                    .source
                    .as_ref()
                    .map_or_else(|| if with_key(mapping) { "Off".to_string() } else { "No source yet".to_string() }, source_text);
                let target = mapping.target.label(show);
                // a row without a key that learnt nothing stands aside while another row drives its target
                let stands_aside = mapping.builtin.is_some()
                    && !with_key(mapping)
                    && mapping.source.is_none()
                    && self.mappings.iter().any(|other| other.target == mapping.target && other.source.is_some());
                if stands_aside
                    || !passes(mapping, self.mapping_filter)
                    || !(find.is_empty() || source.to_lowercase().contains(&find) || target.to_lowercase().contains(&find))
                {
                    continue;
                }
                // the built-in keys under one heading, said once instead of a tag on every row
                if with_key(mapping) {
                    if !heading_drawn {
                        heading_drawn = true;
                        in_block = true;
                        let mut fold = if folded { vec![BUILTIN_HEADING] } else { Vec::new() };
                        crate::mapping::section_caps(ui, &mut fold, BUILTIN_HEADING, BUILTIN_LINE, |ui| {
                            ui.label(egui::RichText::new(BUILTIN_LINE).font(body(11.0)).color(MUTE));
                        });
                        folded = !fold.is_empty();
                    }
                    // a row learning or asking about a conflict stays out, or its question could not be answered
                    if folded && self.learning != Some(row) && self.conflict.as_ref().is_none_or(|c| c.row != row) {
                        continue;
                    }
                } else if std::mem::take(&mut in_block) {
                    // the end of the heading's rows: what follows is not built-in keys
                    let (gap, _) = ui.allocate_exact_size(Vec2::new(width, 8.0), Sense::hover());
                    ui.painter().hline(gap.x_range(), gap.bottom() - 0.5, Stroke::new(1.0, LINE));
                }
                let learning = self.learning == Some(row);
                let conflict = self.conflict.as_ref().filter(|c| c.row == row).cloned();
                let picked = self.mapping_picked == Some(row);
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, ROW), Sense::hover());
                // an id of its own: Learn comes and goes on the rows above, which would renumber this one
                let response = ui.interact(rect, ui.scope_id().with(("mapping row", row)), Sense::click());
                // under the pointer even while it is on the row's Learn
                let pointed = response.contains_pointer();
                if picked {
                    crate::widgets::picked_row(ui.painter(), rect);
                } else if conflict.is_some() {
                    ui.painter().rect_filled(rect, 0.0, ARMED);
                } else if pointed {
                    ui.painter().rect_filled(rect, 0.0, CONTROL);
                }
                ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE_FAINT));
                let is_key = matches!(mapping.source, Some(Source::Key(_)));
                let value = mapping.source.as_ref().and_then(|source| self.input_values.get(source)).copied();
                let lit = value.is_some_and(|(_, at)| now - at < 0.15);
                ui.painter().circle_filled(
                    Pos2::new(rect.left() + xs[0] + 3.5, rect.center().y),
                    3.5,
                    if lit { focus() } else { LAMP_OFF },
                );
                let source_colour = if conflict.is_some() {
                    ORANGE
                } else if picked {
                    FG
                } else if learning {
                    focus()
                } else if mapping.source.is_none() {
                    MUTE
                } else {
                    DIM
                };
                let waiting = learning && conflict.is_none();
                let shown = if waiting { "Waiting for input…".to_string() } else { source.clone() };
                // a source is a code ("CC 7 ch 1"), so mono; "No source yet", "Off" and waiting are words, quieter,
                // so the rows that are set stand out of a hundred that are not
                let font = if mapping.source.is_some() && !waiting { mono(11.5) } else { body(TYPE_TEXT) };
                let galley = ui.painter().layout_no_wrap(shown, font, source_colour);
                ui.painter()
                    .with_clip_rect(Rect::from_x_y_ranges((rect.left() + xs[1])..=(rect.left() + xs[2] - 8.0), rect.y_range()))
                    .galley(Pos2::new(rect.left() + xs[1], rect.center().y - galley.size().y / 2.0), galley, source_colour);
                // a key another control takes first: a mark after the target, the sentence in the Info View
                let warning = match &mapping.source {
                    Some(Source::Key(name)) => crate::keys::context_caption(name)
                        .map(|caption| format!("{} {caption}; there this mapping does not fire.", crate::keys::pretty(name))),
                    _ => None,
                };
                let target_end = rect.left() + xs[3] - 8.0;
                let galley = ui.painter().layout_no_wrap(target.clone(), body(12.0), FG);
                let mark_x = warning.as_ref().map(|_| (rect.left() + xs[2] + galley.size().x + 6.0).min(target_end - WARN_SIZE));
                ui.painter()
                    .with_clip_rect(Rect::from_x_y_ranges((rect.left() + xs[2])..=mark_x.map_or(target_end, |x| x - 4.0), rect.y_range()))
                    .galley(Pos2::new(rect.left() + xs[2], rect.center().y - galley.size().y / 2.0), galley, FG);
                if let Some(x) = mark_x {
                    let mark = Rect::from_min_size(Pos2::new(x, rect.center().y - WARN_SIZE / 2.0), Vec2::splat(WARN_SIZE));
                    crate::icons::Icon::Warn.paint(ui.painter(), mark, ORANGE);
                }
                if columns[3] > 0.0 {
                    if let Some(on) = self.toggle_state(mapping.target, show) {
                        // a switch says where it stands, as the board's Autopilot row; off is blank
                        if on {
                            let at = Pos2::new(rect.left() + xs[3], rect.center().y);
                            ui.painter().text(at, Align2::LEFT_CENTER, "on", mono(11.0), FG);
                        }
                    } else if let Some(level) = value.filter(|_| !is_key).map(|(level, _)| mapping.value(level)) {
                        // a key is pressed or not: no level to show
                        let track =
                            Rect::from_min_size(Pos2::new(rect.left() + xs[3], rect.center().y - 3.0), Vec2::new(columns[3] - 44.0, 6.0));
                        crate::widgets::meter_plain(ui, track, level);
                        ui.painter().text(
                            Pos2::new(rect.left() + xs[4] - 8.0, rect.center().y),
                            Align2::RIGHT_CENTER,
                            format!("{level:.2}"),
                            mono(10.5),
                            MUTE,
                        );
                    }
                }
                // a key has no range to spread: its cell stays blank rather than a dash
                if !(is_key && is_full(&mapping.range) && !mapping.invert) {
                    mapping.range_meta().paint(ui.painter(), Pos2::new(rect.left() + xs[4] + 14.0, rect.center().y), Align2::LEFT_CENTER);
                }
                let hint = if with_key(mapping) { "builtin" } else { "row" };
                // a column of 100 alike buttons outweighed the mappings: Learn shows where the hand is
                if learning || picked || pointed || response.has_focus() {
                    let learn_rect = Rect::from_min_size(Pos2::new(rect.left() + xs[5], rect.center().y - 9.0), Vec2::new(60.0, 18.0));
                    let label = if learning { "Learning" } else { "Learn" };
                    // a one-shot action, so quiet: a resting button's CONTROL ground vanished on the hovered row's CONTROL
                    let button = |ui: &mut Ui| Button::new(label).quiet().on(learning).height(18.0).width(60.0).show(ui);
                    // a child, not `put`: `put` moves the list's cursor to the button's edge, so the pointed row grew
                    let learn = button(&mut ui.new_child(egui::UiBuilder::new().max_rect(learn_rect))).hint(ui, "learn");
                    if learn.clicked() {
                        self.learning = if learning { None } else { Some(row) };
                        self.conflict = None;
                    }
                }
                crate::widgets::reachable(ui, &response, || {
                    egui::WidgetInfo::selected(egui::Role::Button, true, picked, format!("{source} to {target}"))
                });
                let response = match warning {
                    Some(sentence) => response.hint_with(ui, || {
                        let mut info = crate::info::text(hint);
                        (info.title, info.body) = (source.clone(), sentence);
                        info
                    }),
                    None => response.hint(ui, hint),
                };
                if response.clicked() {
                    self.mapping_picked = Some(row);
                }
                let builtin_row = self.mappings[row].builtin.is_some();
                let mut shown = None;
                crate::menu::context(&response, |ui| {
                    if crate::menu::item(ui, "Learn", "L", "Takes the next knob, pad or key you move as the source.") {
                        self.learning = Some(row);
                    }
                    if crate::menu::item(ui, "Duplicate", "⌘D", "A copy below, so one control can drive two targets.") {
                        let copy = Mapping { builtin: None, ..self.mappings[row].clone() };
                        self.mappings.insert(row + 1, copy);
                    }
                    if crate::menu::choice(ui, "Invert", "I", self.mappings[row].invert) {
                        self.mappings[row].invert = !self.mappings[row].invert;
                    }
                    if crate::menu::item(ui, "Reset range", "", "Spreads the control over the full 0 to 1 again.") {
                        self.mappings[row].range = [0.0, 1.0];
                    }
                    crate::menu::separator(ui);
                    if crate::menu::item(ui, "Show target", "", "Opens Perform and selects the target's layer or clip.") {
                        shown = Some(self.mappings[row].target);
                    }
                    if crate::menu::item(
                        ui,
                        "Reset built-in keys",
                        "",
                        "Puts every built-in key back as it came, cue keys too. Your own mappings stay.",
                    ) {
                        let own: Vec<Mapping> = self.mappings.iter().filter(|m| m.builtin.is_none()).cloned().collect();
                        (self.mappings, self.parked) = (with_builtins(own), Vec::new());
                    }
                    crate::menu::separator(ui);
                    let (label, body) = if with_key(&self.mappings[row]) {
                        ("Turn off", "Turns this built-in key off; *Reset built-in keys* brings it back.")
                    } else if builtin_row {
                        ("Clear source", "Lets go of the learnt control; the row stays, to learn another.")
                    } else {
                        ("Delete", "Removes the mapping; the control does nothing then.")
                    };
                    if crate::menu::danger(ui, label, "⌫", body) {
                        remove = Some(row);
                    }
                });
                if let Some(target) = shown {
                    self.show_target(target, show);
                }
                if let Some(conflict) = conflict {
                    self.conflict_line(ui, width, &conflict, show);
                }
            }
        });
        if folded != self.prefs.builtins_folded {
            self.prefs.builtins_folded = folded;
            self.save_settings();
        }
        if let Some(row) = remove {
            if self.mappings[row].builtin.is_some() {
                self.mappings[row].source = None;
            } else {
                self.mappings.remove(row);
            }
            (self.learning, self.conflict, self.mapping_picked) = (None, None, None); // the rows moved
        }
    }

    /// The line under a learning row whose new source another row already has.
    fn conflict_line(&mut self, ui: &mut Ui, width: f32, conflict: &Conflict, show: &Show) {
        let (line, _) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::hover());
        ui.painter().rect_filled(line, 0.0, ARMED);
        crate::info::over(ui, line, || crate::info::text("conflict"));
        let other = self
            .mappings
            .iter()
            .enumerate()
            .find(|(row, m)| *row != conflict.row && m.source.as_ref() == Some(&conflict.source))
            .map(|(_, m)| m.clone());
        let what =
            other.map_or_else(String::new, |m| format!("{}{}", m.target.label(show), if m.builtin.is_some() { " (built-in)" } else { "" }));
        let key = match &conflict.source {
            Source::Key(name) => crate::keys::pretty(name),
            other => source_text(other),
        };
        let mut row = ui.new_child(
            egui::UiBuilder::new().max_rect(line.shrink2(Vec2::new(10.0, 6.0))).layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        row.add_space(38.0);
        row.label(egui::RichText::new(format!("{key} is already {what}. Use it for this too?")).font(body(12.0)).color(ORANGE));
        row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if Button::new("Cancel").quiet().show(ui).clicked() {
                self.resolve(None);
            }
            if Button::new("Use both").show(ui).clicked() {
                self.resolve(Some(false));
            }
            if Button::new("Replace").chip().show(ui).clicked() {
                self.resolve(Some(true));
            }
        });
    }

    /// Asks before Load replaces the mappings, and names the built-in keys the file turns off.
    fn load_banner(&mut self, ui: &mut Ui) {
        let loaded = match &self.pending_load {
            None => return,
            Some(Ok(loaded)) => loaded,
            Some(Err(_)) => {
                // a file that could not be read is said once and gone
                let failed = self.pending_load.take().and_then(Result::err).unwrap_or_default();
                return self.say(Err(failed));
            }
        };
        let name = self.mappings_path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let own = self.mappings.iter().filter(|m| m.builtin.is_none()).count();
        let off: Vec<String> = loaded.off.iter().map(|name| builtin_label(name)).collect();
        let text = if off.is_empty() {
            format!("Load {name}? It replaces your {own} mappings. Built-in keys it does not mention stay as they are.")
        } else {
            format!(
                "Load {name}? It replaces your {own} mappings and turns off a \
                    built-in key: {}. Built-in keys it does not mention stay as \
                    they are.",
                off.join(", ")
            )
        };
        let mut answer = None;
        egui::Frame::new()
            .fill(ARMED)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let buttons = if off.is_empty() { 120.0 } else { 300.0 };
                    ui.add_sized(
                        Vec2::new(ui.available_width() - buttons, 32.0),
                        egui::Label::new(egui::RichText::new(&text).font(body(12.0)).color(ORANGE)).wrap(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if Button::new("Cancel").quiet().show(ui).clicked() || ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                            answer = Some(0);
                        }
                        if off.is_empty() {
                            if Button::new("Load").chip().show(ui).clicked() {
                                answer = Some(2);
                            }
                        } else {
                            if Button::new("Load as is").show(ui).clicked() {
                                answer = Some(2);
                            }
                            let keep = if off.len() == 1 {
                                format!("Load, keep {}", off[0].split(" (").next().unwrap_or_default())
                            } else {
                                "Load, keep built-ins".into()
                            };
                            if Button::new(&keep).chip().show(ui).clicked() {
                                answer = Some(1);
                            }
                        }
                    });
                });
            })
            .response
            .hint(ui, "loadwarn");
        match answer {
            None => {}
            Some(0) => self.pending_load = None,
            Some(keep) => {
                let Some(Ok(loaded)) = self.pending_load.take() else { return };
                let off_said = (!off.is_empty() && keep == 2).then(|| format!(". Built-in key off: {}", off.join(", ")));
                self.dmx_in = loaded.dmx_in;
                self.mappings = if keep == 1 { loaded.keep_builtins() } else { loaded.mappings };
                self.mappings_written = Some((self.mappings.clone(), self.dmx_in));
                self.parked.clear();
                (self.learning, self.conflict, self.mapping_picked) = (None, None, None);
                self.say(Ok(format!("Loaded {name}{}", off_said.unwrap_or_default())));
            }
        }
    }

    /// Show where a target lives: Perform with its layer picked and its clip picked.
    fn show_target(&mut self, target: Target, show: &Show) {
        self.workspace = crate::Workspace::Perform;
        let (layer, column) = match target.of_value() {
            Target::Clip { layer, column }
            | Target::ClipEffect { layer, column, .. }
            | Target::ClipParam { layer, column, .. }
            | Target::PatchParam { layer, column, .. } => (Some(layer), Some(column)),
            Target::Stop(layer) | Target::LayerOpacity(layer) | Target::LayerEffect { layer, .. } => (Some(layer), None),
            Target::Colour { layer, column, .. } => (layer, column),
            _ => (None, None),
        };
        if let Some(layer) = layer.filter(|l| *l < show.layers.len()) {
            self.selected = layer;
        }
        if let (Some(layer), Some(column)) = (layer, column) {
            self.pick_clip((layer, column));
        }
        let said = format!("Target: {}", target.label(show));
        self.say(Ok(said));
    }

    /// Start Learn for `target` from wherever it was asked (a menu's Map to control…, Map mode): a
    /// new mapping that takes the next input as its source.
    pub fn map_to(&mut self, target: Target, show: &Show) {
        self.mappings.push(Mapping { range: target.start_range(show), ..Mapping::new(None, target) });
        self.learning = Some(self.mappings.len() - 1);
        self.mapping_picked = self.learning;
        let said = format!("Learning: move a knob, press a pad or key for {}. Esc cancels.", target.label(show));
        self.say(Ok(said));
    }

    /// Stop learning; a mapping made only to learn, still without a source, goes again.
    pub fn cancel_learning(&mut self) {
        let Some(row) = self.learning.take() else {
            self.conflict = None;
            return;
        };
        if self.mappings.get(row).is_some_and(|m| m.source.is_none() && m.builtin.is_none()) {
            self.mappings.remove(row);
            self.mapping_picked = None;
        }
        self.conflict = None;
        // the status still read "Learning: … Esc cancels", so Learn looked stuck after Esc (user, 2026-12-03)
        self.say(Ok("Learn cancelled".into()));
    }

    /// The Map to control… item of a context menu.
    pub fn map_item(&mut self, ui: &mut Ui, target: Target, show: &Show) {
        if crate::menu::item(ui, "Map to control…", "", "Move a knob, press a pad or key next: it then drives this.") {
            self.map_to(target, show);
        }
    }

    /// The source a target is mapped to, short, for a Map mode badge: "B", "CC 21", "N36", "/fx".
    /// The newest mapping wins, so a link just made shows over a built-in key.
    pub fn badge_for(&self, target: Target) -> Option<String> {
        let mapping = self.mappings.iter().rev().find(|m| m.target == target && m.source.is_some())?;
        Some(match mapping.source.as_ref()? {
            Source::Key(name) => crate::keys::pretty(name),
            Source::Cc { number, .. } => format!("CC {number}"),
            Source::Note { number, .. } => format!("N{number}"),
            Source::Osc(address) => address.chars().take(8).collect(),
            Source::Dmx { channel } => format!("D{channel}"),
        })
    }

    /// In Map mode, a control's tint and badge, and a click that learns for it instead of using it.
    /// Returns whether Map mode took the click.
    pub fn map_spot(&mut self, ui: &Ui, rect: Rect, target: Target, show: &Show) -> bool {
        if !self.map_mode {
            return false;
        }
        let badge = self.badge_for(target);
        let learning = self.learning.and_then(|row| self.mappings.get(row)).is_some_and(|m| m.target == target);
        let response = ui.interact(rect, ui.scope_id().with(("map spot", format!("{target:?}"))), Sense::click());
        let painter = ui.painter();
        if badge.is_some() || learning || response.hovered() {
            painter.rect_filled(rect, 0.0, focus_band());
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(1.0, if learning { focus() } else { focus().gamma_multiply(0.6) }),
                egui::StrokeKind::Inside,
            );
        } else {
            // every mappable control is outlined, so Map mode shows what can be mapped before a hover
            painter.rect_stroke(rect, 0.0, Stroke::new(1.0, focus().gamma_multiply(0.45)), egui::StrokeKind::Inside);
        }
        if let Some(badge) = &badge {
            crate::widgets::map_badge(painter, rect, badge.trim());
        }
        crate::widgets::reachable(ui, &response, || {
            egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Map {}", target.label(show)))
        });
        let label = target.label(show);
        let response = response.hint_with(ui, || {
            Info::new(
                format!("Map {label}"),
                match &badge {
                    Some(badge) => {
                        format!("Mapped to *{}*. Learn adds a second control; the first one stays.", crate::info::literal(badge))
                    }
                    None => "Not mapped. After the click, move a knob, press a pad or key to link it.".into(),
                },
            )
            .key("Click", "Learn")
            .key("Esc", "End Map mode")
        });
        if response.clicked() {
            self.map_to(target, show);
        }
        true
    }

    /// Asks Replace, Use both or Cancel when Learn outside Control finds a taken source.
    pub fn conflict_modal(&mut self, ctx: &egui::Context, show: &Show) {
        if self.workspace == crate::Workspace::Control {
            return;
        }
        let Some(conflict) = self.conflict.clone() else { return };
        let other = self
            .mappings
            .iter()
            .enumerate()
            .find(|(row, m)| *row != conflict.row && m.source.as_ref() == Some(&conflict.source))
            .map(|(_, m)| m.target.label(show))
            .unwrap_or_default();
        let mut footer = crate::dialog::Footer::new();
        // Replace takes the source from the other mapping: the risky answer, never the default
        footer.cancel("Cancel").danger("Replace", true).default("Use both", false);
        let source = source_text(&conflict.source);
        let shown = crate::dialog::Dialog::modal("learn conflict", "Source in use", &self.lit).width(420.0).show(ctx, footer, |ui| {
            crate::dialog::says(ui, &format!("{source} would do two things"), &format!("It is already {other}. Use it for this too?"));
        });
        let answer = if shown.cancelled { Some(None) } else { shown.picked.map(Some) };
        match answer {
            Some(None) => self.cancel_learning(),
            Some(answer) => self.resolve(answer),
            None => {}
        }
    }

    /// The picked mapping: its source, its target, its range, Invert, Learn.
    fn mapping_inspector(&mut self, ui: &mut Ui, show: &Show) {
        let picked = self.mapping_picked.filter(|row| *row < self.mappings.len());
        strip(ui, "Mapping", &picked.map_or("none picked".into(), |row| format!("row {}", row + 1)));
        if picked.is_none() {
            // as the Lights inspector says it
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                crate::widgets::note(ui, "Pick a mapping in the list.");
            });
        }
        if let Some(row) = picked {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                let width = ui.available_width();
                let source = self.mappings[row].source.as_ref().map_or("No source yet".into(), source_text);
                crate::widgets::picker_sized(ui, "Source", &source, Vec2::new(width, ROW), false, |_| {}).hint(ui, "row");
                let targets = Target::all(show);
                let mut chosen = None;
                let current = self.mappings[row].target;
                picker(ui, "", &current.label(show), width, |ui| {
                    for target in &targets {
                        if menu::choice(ui, &target.label(show), "", *target == current) {
                            chosen = Some(*target);
                        }
                    }
                })
                .hint(ui, "target");
                if let Some(target) = chosen {
                    self.mappings[row].target = target;
                }
                let half = (width - 4.0) / 2.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let [low, high] = &mut self.mappings[row].range;
                    crate::widgets::Value::new("Min", low, 0.0..=1.0).default(0.0).show(ui, half).hint(ui, "range");
                    crate::widgets::Value::new("Max", high, 0.0..=1.0).default(1.0).show(ui, half).hint(ui, "range");
                });
                // "Acts as": how a desk fader (or any input) reaches the target
                let steps = self.mappings[row].steps;
                let acts = match steps {
                    None => "Fader".to_string(),
                    Some(1) => "Trigger".into(),
                    Some(n) => format!("{n} steps"),
                };
                let mut chosen: Option<Option<u8>> = None;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    crate::widgets::picker(ui, "Acts as", &acts, if steps.is_some_and(|n| n >= 2) { half } else { width }, |ui| {
                        for (words, option) in [("Fader", None), ("Trigger", Some(1)), ("Steps", Some(4))] {
                            let on = match option {
                                Some(4) => steps.is_some_and(|n| n >= 2),
                                other => other == steps,
                            };
                            if crate::menu::choice(ui, words, "", on) {
                                chosen = Some(option);
                            }
                        }
                    })
                    .hint(ui, "actsas");
                    if let Some(n) = steps.filter(|n| *n >= 2) {
                        let mut count = n as f32;
                        crate::widgets::Value::new("Steps", &mut count, 2.0..=16.0)
                            .integer()
                            .default(4.0)
                            .show(ui, half)
                            .hint(ui, "actsas");
                        self.mappings[row].steps = Some(count.round() as u8);
                    }
                });
                if let Some(option) = chosen {
                    self.mappings[row].steps = option;
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let invert = self.mappings[row].invert;
                    if Button::new("Invert").toggle(invert).show(ui).hint(ui, "invert").clicked() {
                        self.mappings[row].invert = !invert;
                    }
                    let learning = self.learning == Some(row);
                    if Button::new(if learning { "Learning…" } else { "Learn" }).on(learning).show(ui).hint(ui, "learn").clicked() {
                        self.learning = if learning { None } else { Some(row) };
                    }
                });
            });
        }
    }
}
