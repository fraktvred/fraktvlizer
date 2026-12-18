//! The deck in the middle: layer lanes, their headers, column buttons and renaming.

use super::*;

/// How tall the deck's lanes are: + Layer's row, the column row, the layers shown, the group rows.
pub(crate) fn lanes_height(show: &Show) -> f32 {
    let shown =
        show.layers.iter().filter(|layer| layer.group.and_then(|group| show.groups.get(group)).is_none_or(|group| !group.folded)).count();
    let groups = show.groups.len() as f32 * (GROUP_ROW + GAP + 4.0);
    20.0 + GAP + (LANE + GAP) * shown as f32 + groups + ROW + 4.0
}

impl App {
    pub(crate) fn middle(&mut self, ui: &mut Ui, show: &mut Show, wide: bool) {
        let columns = show.layers.iter().map(|layer| layer.clips.len()).max().unwrap_or(0);
        if self.map_mode {
            let rect = strip(ui, "Map mode", "");
            ui.painter().rect_filled(rect, 0.0, on());
            ui.painter().text(
                Pos2::new(rect.left() + 10.0, rect.center().y),
                Align2::LEFT_CENTER,
                "MAP MODE",
                semibold(10.5),
                Color32::WHITE,
            );
            ui.painter().text(
                Pos2::new(rect.right() - 10.0, rect.center().y),
                Align2::RIGHT_CENTER,
                "Click a control, then move a knob, press a pad or a key. Esc ends.",
                body(11.0),
                Color32::WHITE,
            );
        } else {
            let launch = match show.launch {
                Launch::Off => "launch now".to_string(),
                Launch::Beat => "launch on the next beat".into(),
                Launch::Bar => "launch on the next bar".into(),
            };
            // Jam plays the selected layer, and with the lanes gone its name opens a menu of the others
            let layers = self.jam.on && show.layers.len() > 1;
            let said = match show.layers.get(self.selected).filter(|_| self.jam.on && !layers) {
                Some(layer) => crate::meta::Meta::new().item(format!("Jam on {}", layer.name), MUTE),
                None if layers => crate::meta::Meta::new(),
                None => {
                    crate::meta::Meta::new().item(format!("{} layers", show.layers.len()), MUTE).item(format!("{columns} columns"), MUTE)
                }
            };
            let said = said.item(launch, MUTE);
            let rect = strip(ui, "", "");
            // Classic or Jam at the strip's right end, the deck tabs from the left up to it, and
            // what the deck is about between them where there is room
            let options = ["Classic", "Jam"];
            let mut toggle = ui.new_child(
                // a ROW 1 px off the 24 px strip's edges, as every toolbar (`toolbar::Toolbar`)
                egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(4.0, 1.0))).layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            // each mode's Autopilot beside it, its own button (user, 2026-12-18: one button showing the mode
            // shown's state hid a Jam Autopilot still on); ⇧A and the mapping act on the mode shown, so only its
            // button is a mapping spot (the Agent's schema has no room for a target per mode)
            let jam_auto = self.autopilot_button(&mut toggle, true);
            let picked = segmented_sized(&mut toggle, &options, usize::from(self.jam.on), None, ROW);
            // laid right to left: the segments run from the strip's new left edge up to the Jam button
            let switch = Rect::from_x_y_ranges(toggle.min_rect().left()..=jam_auto.rect.left() - 1.0, jam_auto.rect.y_range());
            if !self.map_spot(ui, switch, Target::Jam(crate::controls::JamControl::Toggle), show)
                && picked.is_some_and(|picked| (picked == 1) != self.jam.on)
            {
                self.jam_control(crate::controls::JamControl::Toggle, 1.0, show);
            }
            let classic_auto = self.autopilot_button(&mut toggle, false);
            let shown = if self.jam.on { &jam_auto } else { &classic_auto };
            let mapped = self.map_spot(ui, shown.rect, Target::Autopilot(crate::controls::AutopilotControl::Toggle), show);
            for (jam, button) in [(true, &jam_auto), (false, &classic_auto)] {
                if !(mapped && jam == self.jam.on) && button.clicked() {
                    self.autopilot_switch(jam, show);
                }
            }
            let left = toggle.min_rect().left();
            info::over(ui, toggle.min_rect(), || info::text("jam"));
            let tabs_end = self.deck_tabs(ui, show, Rect::from_min_max(rect.min, Pos2::new(left - 8.0, rect.bottom())));
            let room = left - 10.0 - (tabs_end + 16.0);
            let name = show.layers.get(self.selected).map_or("", |layer| layer.name.as_str());
            let label = crate::meta::Meta::new().item(format!("Jam on {name}"), MUTE);
            // the layer menu is a control, so the readouts give way to it first
            let menu = if layers { label.width(ui.painter()) + 14.0 + 16.0 } else { 0.0 };
            let said = said.fit(ui.painter(), room - menu);
            let launch = said.place(ui, Pos2::new(left - 10.0, rect.center().y), Align2::RIGHT_CENTER);
            if layers && menu - 16.0 <= room {
                let end = launch.rect.left() - 16.0;
                let placed = label.place(ui, Pos2::new(end - 14.0, rect.center().y), Align2::RIGHT_CENTER);
                let chevron = Rect::from_center_size(Pos2::new(end - 4.0, rect.center().y), Vec2::new(8.0, 5.0));
                crate::icons::Icon::Down.paint(ui.painter(), chevron, MUTE);
                let open = ui
                    .interact(placed.rect.union(chevron), placed.id.with("jam layer"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                crate::widgets::reachable(ui, &open, || egui::WidgetInfo::labeled(egui::Role::ComboBox, true, "Jam on layer"));
                let mut chosen = None;
                egui::Popup::menu(&open).width(crate::menu::WIDTH).show(|ui| {
                    // the top layer first, as the lanes show them
                    for (index, layer) in show.layers.iter().enumerate().rev() {
                        if crate::menu::choice(ui, &layer.name, "", index == self.selected) {
                            chosen = Some(index);
                        }
                    }
                });
                if let Some(index) = chosen.filter(|index| *index != self.selected) {
                    (self.selected, self.inspect) = (index, Inspect::Layer);
                    self.also_selected.clear();
                    let waiting = if self.jam_drop_queued() { "; the pick waiting for its beat is dropped" } else { "" };
                    self.say(Ok(format!("Jam on {}{waiting}", show.layers[index].name)));
                }
            }
        }
        // the Autopilot bar, one row under the strip while it is on
        if self.autopilot_on() {
            let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), crate::autopilot::BAR), Sense::hover());
            self.autopilot_bar(ui, show, bar);
        }
        // Jam's MASTER strip over the tiles; Classic's lane is a row of the deck's grid (`lanes`)
        if self.jam.on && self.prefs.master_layer {
            let (strip, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
            self.master_strip(ui, show, strip, true);
        }
        // the dock is laid out first, at the bottom, so the deck gets exactly what is left
        let full = ui.available_rect_before_wrap();
        // `wide` is the window's width, as the shell stacks by it: this column alone is under
        // `NARROW` in any window short of full screen, and the dock then left the bottom
        let deck_height = if !wide { lanes_height(show) + 60.0 } else { (full.height() - DOCK).max(LANE * 2.0) };
        let deck = Rect::from_min_size(full.min, Vec2::new(full.width(), deck_height));
        let rect = Rect::from_min_size(Pos2::new(full.left(), deck.bottom()), Vec2::new(full.width(), DOCK));
        ui.allocate_rect(deck.union(rect), Sense::hover());
        let mut deck_ui = ui.new_child(egui::UiBuilder::new().max_rect(deck));
        if self.jam.on {
            self.slot_rects.clear();
            self.jam_view(&mut deck_ui, show, deck);
        } else {
            egui::ScrollArea::both().id_salt("deck").auto_shrink([false, false]).show_viewport(&mut deck_ui, |ui, viewport| {
                egui::Frame::new().inner_margin(8).show(ui, |ui| {
                    profiling::scope!("deck");
                    self.lanes(ui, show, columns, viewport)
                });
            });
        }
        ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, LINE));
        let audio = Rect::from_min_max(rect.min, Pos2::new(rect.left() + rect.width() / 2.3, rect.bottom()));
        let composition = Rect::from_min_max(Pos2::new(audio.right(), rect.top()), rect.max);
        ui.painter().vline(audio.right(), rect.y_range(), Stroke::new(1.0, LINE));
        let mut audio_ui = ui.new_child(egui::UiBuilder::new().max_rect(audio.shrink2(Vec2::new(0.5, 0.5))));
        {
            profiling::scope!("audio panel");
            let gain = self.audio(&mut audio_ui, show);
            self.map_spot(ui, gain, Target::AudioGain, show);
        }
        let mut composition_ui = ui.new_child(egui::UiBuilder::new().max_rect(composition.shrink2(Vec2::new(0.5, 0.5))));
        let (spots, settings, dark) = {
            profiling::scope!("composition panel");
            // last frame's setup: the dock only asks whether there is a rig and lights its lamp
            let setup = engine::lock(&self.setup).clone();
            let lights =
                self.lights_lamp(show, &setup).map(|lamp| crate::view::side::LightsRow { dark: engine::lock(&self.lights).dark, lamp });
            composition_panel(&mut composition_ui, show, self.map_mode, lights)
        };
        if settings {
            self.inspect = Inspect::Composition;
        }
        if dark {
            self.lights_control(crate::controls::LightsControl::Dark, 1.0);
        }
        for (rect, target) in spots {
            self.map_spot(ui, rect, target, show);
        }
        self.acts(show);
    }

    /// The add buttons (+ Layer, + Column), the column buttons, then one lane per layer: its header and its clip
    /// slots. Laid out by hand on a grid, because every slot is one painted, clickable box. The left
    /// column (+ Layer, Stop all, the layer headers) and the group rows stay put while the columns scroll
    /// sideways under them: `viewport` is the part of the deck in view.
    pub(crate) fn lanes(&mut self, ui: &mut Ui, show: &mut Show, columns: usize, viewport: Rect) {
        let origin = ui.cursor().min;
        let pin = origin.x + viewport.left();
        // columns and slots are cut off (paint and clicks) where the pinned headers end
        let all = ui.clip_rect();
        let scrolled = Rect::from_min_max(Pos2::new(all.left().max(pin + HEADER), all.top()), all.max);
        let slot = ((ui.available_width() - HEADER - GAP * columns as f32) / columns.max(1) as f32).max(72.0);
        let column_x = |column: usize| origin.x + HEADER + GAP + column as f32 * (slot + GAP);
        let head = 20.0;
        let full = HEADER + (slot + GAP) * columns as f32;
        // + Layer and + Column above the lanes, so a show of many layers needn't scroll down to them
        let add = Rect::from_min_size(Pos2::new(pin, origin.y), Vec2::new(HEADER, ROW));
        if ui
            .put(add, |ui: &mut Ui| Button::new("+ Layer").quiet().key("⇧⌘L").width(HEADER).height(ROW).show(ui))
            .hint(ui, "addlayer")
            .clicked()
        {
            self.pending.push(Act::AddLayer);
        }
        // pinned to the right edge of the deck in view (less the frame's 8 px margin on both sides,
        // as the group rows), so columns scrolled off never hide it; as wide as + Layer, so adding
        // a column (which narrows every column) never resizes it
        let right = (origin.x + full).min(origin.x + viewport.right() - 16.0);
        let add_column = Rect::from_min_size(Pos2::new(right - HEADER, origin.y), Vec2::new(HEADER, ROW));
        ui.set_clip_rect(scrolled);
        if ui
            .put(add_column, |ui: &mut Ui| Button::new("+ Column").quiet().width(HEADER).height(ROW).show(ui))
            .hint(ui, "more-add-column")
            .clicked()
        {
            self.pending.push(Act::AddColumn);
        }
        ui.set_clip_rect(all);
        let top = origin.y + ROW + 4.0;

        let stop_all = ui.put(Rect::from_min_size(Pos2::new(pin, top), Vec2::new(HEADER, head)), |ui: &mut Ui| {
            Button::new("Stop all").with_icon(Icon::Stop).width(HEADER).height(head).show(ui)
        });
        let stop_all = stop_all.hint(ui, "stopall");
        if !self.map_spot(ui, stop_all.rect, Target::StopAll, show) && stop_all.clicked() {
            show.layers.iter_mut().for_each(engine::Layer::stop);
        }
        ui.set_clip_rect(scrolled);
        for column in 0..columns {
            let rect = Rect::from_min_size(Pos2::new(column_x(column), top), Vec2::new(slot, head));
            self.column_button(ui, show, column, rect);
        }
        ui.set_clip_rect(all);
        self.slot_rects.clear();
        let mut y = top + head + GAP + 4.0;
        // the MASTER lane above the top layer: its header pinned with theirs, its cells in the columns
        if self.prefs.master_layer {
            let height = self.master_height();
            let header = Rect::from_min_size(Pos2::new(pin, y), Vec2::new(HEADER, height));
            let cell = |index: usize| Rect::from_min_size(Pos2::new(column_x(index), y), Vec2::new(slot, height));
            let strip = Rect::from_min_max(Pos2::new(pin, y), Pos2::new(right, y + height));
            self.master_lane(ui, show, header, &cell, scrolled, strip);
            y += height + 8.0;
            ui.painter().hline(pin..=right, y - 4.5, Stroke::new(1.0, LINE_STRONG));
        }
        // top layer first, as it is drawn last; a group's row above its top layer
        for index in (0..show.layers.len()).rev() {
            let group = show.layers[index].group.filter(|group| *group < show.groups.len());
            if let Some(group) = group
                && show.layers.get(index + 1).is_none_or(|above| above.group != Some(group))
            {
                y += 4.0;
                self.layer_group_row(ui, show, group, Rect::from_min_size(Pos2::new(pin, y), Vec2::new(HEADER, GROUP_ROW)));
                ui.set_clip_rect(scrolled);
                for column in 0..columns {
                    let rect = Rect::from_min_size(Pos2::new(column_x(column), y), Vec2::new(slot, GROUP_ROW));
                    self.group_column_button(ui, show, group, column, rect);
                }
                ui.set_clip_rect(all);
                y += GROUP_ROW + GAP;
            }
            if group.is_some_and(|group| show.groups[group].folded) {
                continue;
            }
            let indent = if group.is_some() { INDENT } else { 0.0 };
            self.layer_header(ui, show, index, Rect::from_min_size(Pos2::new(pin + indent, y), Vec2::new(HEADER - indent, LANE)));
            ui.set_clip_rect(scrolled);
            for column in 0..show.layers[index].clips.len() {
                let rect = Rect::from_min_size(Pos2::new(column_x(column), y), Vec2::new(slot, LANE));
                self.slot_rects.push(((index, column), rect));
                self.slot(ui, show, (index, column), rect);
            }
            ui.set_clip_rect(all);
            y += LANE + GAP;
        }
        ui.allocate_rect(Rect::from_min_max(origin, Pos2::new(origin.x + full, y)), Sense::hover());
    }

    /// A column's fire button in a group's row: fires only the group's layers. Dim where none of
    /// them has a clip in the column.
    fn group_column_button(&mut self, ui: &mut Ui, show: &mut Show, group: usize, column: usize, rect: Rect) {
        let response = ui.interact(rect, ui.scope_id().with(("group column", group, column)), Sense::click());
        let filled = show.layers.iter().any(|layer| layer.group == Some(group) && layer.clips.get(column).is_some_and(Option::is_some));
        let hot = response.hovered() && filled;
        ui.painter().rect_filled(rect, 0.0, if hot { RAISED } else { CONTROL });
        let colour = match (filled, hot) {
            (false, _) => FAINT,
            (true, true) => FG,
            (true, false) => MUTE,
        };
        let label = (column + 1).to_string();
        let width = ui.painter().layout_no_wrap(label.clone(), mono(10.0), colour).size().x + 10.0;
        let left = rect.center().x - width / 2.0;
        Icon::Play.paint(ui.painter(), Rect::from_center_size(Pos2::new(left, rect.center().y), Vec2::new(5.0, 6.0)), colour);
        ui.painter().text(Pos2::new(left + 7.0, rect.center().y), Align2::LEFT_CENTER, label, mono(10.0), colour);
        let fire = Fire::GroupColumn(group, column);
        if self.queued.iter().any(|(_, queued)| *queued == fire) {
            ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, focus()), StrokeKind::Inside);
        }
        let name = &show.groups[group].name;
        reachable(ui, &response, || WidgetInfo::labeled(Role::Button, filled, format!("Fire column {} in {name}", column + 1)));
        let response = response.hint(ui, "group-column");
        let target = Target::GroupColumn { group, column };
        if self.map_spot(ui, rect, target, show) {
            return;
        }
        if response.clicked() && filled {
            let now = ui.input(|input| input.modifiers.shift);
            self.fire(fire, show, now);
        }
        menu::context(&response, |ui| {
            if menu::item(ui, "Fire column in group", "Click", "Plays the group's clips in it; layers outside the group play on.") {
                self.fire(fire, show, false);
            }
            menu::separator(ui);
            self.map_item(ui, target, show);
        });
    }

    pub(crate) fn column_button(&mut self, ui: &mut Ui, show: &mut Show, column: usize, rect: Rect) {
        let response = ui.interact(rect, ui.scope_id().with(("column", column)), Sense::click());
        let hot = response.hovered();
        ui.painter().rect_filled(rect, 0.0, if hot { RAISED } else { PANEL });
        let colour = if hot { FG } else { MUTE };
        let label = (column + 1).to_string();
        let width = ui.painter().layout_no_wrap(label.clone(), mono(11.0), colour).size().x + 10.0;
        // with Autopilot's energy dots on the right, the number moves left, out of their way
        let centre = if self.autopilot_on() { rect.left() + 6.0 + width / 2.0 } else { rect.center().x };
        Icon::Play.paint(
            ui.painter(),
            Rect::from_center_size(Pos2::new(centre - width / 2.0, rect.center().y), Vec2::new(6.0, 7.0)),
            colour,
        );
        ui.painter().text(Pos2::new(centre - width / 2.0 + 8.0, rect.center().y), Align2::LEFT_CENTER, label, mono(11.0), colour);
        if self.queued.iter().any(|(_, fire)| *fire == Fire::Column(column)) {
            ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, focus()), StrokeKind::Inside);
        }
        // Autopilot: the energy as four dots, the playing column underlined, the next one outlined
        if self.autopilot_on() {
            let energy = self.autopilot_energies(show).get(column).copied().flatten();
            if let Some(energy) = energy {
                for dot in 0..4u8 {
                    let at = Pos2::new(rect.right() - 6.0 - (3 - dot) as f32 * 7.0 - 2.5, rect.center().y);
                    let fill = if dot < energy.step { METER_HIGH } else { RAISED };
                    ui.painter().rect_filled(Rect::from_center_size(at, Vec2::splat(5.0)), 0.0, fill);
                }
            }
            if crate::autopilot::playing_column(show) == Some(column) {
                ui.painter().rect_filled(Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 2.0), rect.max), 0.0, focus());
            }
            if self.autopilot_column() == Some(column) {
                ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, focus()), StrokeKind::Inside);
            }
        }
        reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, format!("Fire column {}", column + 1)));
        let response = response.hint(ui, "column");
        if self.map_spot(ui, rect, Target::Column(column), show) {
            return;
        }
        if response.clicked() {
            let now = ui.input(|input| input.modifiers.shift);
            self.fire(Fire::Column(column), show, now);
        }
        menu::context(&response, |ui| {
            if menu::item(ui, "Fire column", "Click", "Plays every clip in it, on the beat if *Launch* says so.") {
                self.fire(Fire::Column(column), show, false);
            }
            menu::separator(ui);
            self.autopilot_column_items(ui, show, column);
            menu::separator(ui);
            self.map_item(ui, Target::Column(column), show);
            self.ask_about_item(ui, || format!("column {} (every layer's clip in it)", column + 1));
            menu::separator(ui);
            self.column_structure_items(ui, column);
            if menu::danger(ui, "Clear column", "", "Empties every slot in it; [⌘Z] brings the clips back.") {
                for layer in 0..show.layers.len() {
                    clips::clear(show, (layer, column));
                }
            }
            if crate::structure::columns(show) > 1 {
                if menu::danger(ui, "Delete column", "", "Removes the column; the ones after it move left.") {
                    self.pending.push(Act::DeleteColumn(column));
                }
            } else {
                menu::disabled(ui, "Delete column", "", "A show keeps at least one column.");
            }
        });
    }

    /// While its grip is dragged the header is drawn half see-through on a layer of its own that
    /// follows the pointer from where it was grabbed (as egui's `dnd_drag_source` does), and its
    /// place in the deck stays empty.
    pub(crate) fn layer_header(&mut self, ui: &mut Ui, show: &mut Show, index: usize, rect: Rect) {
        let grip = ui.scope_id().with(("layer-grip", index));
        if !ui.ctx().is_being_dragged(grip) {
            return self.layer_header_body(ui, show, index, rect, grip);
        }
        egui::DragAndDrop::set_payload(ui.ctx(), Drag::Layer(index));
        ui.painter().rect_filled(rect, 0.0, PANEL);
        let layer = egui::LayerId::new(egui::Order::Tooltip, grip);
        let mut ghost = ui.new_child(egui::UiBuilder::new().layer_id(layer).max_rect(rect));
        ghost.multiply_opacity(0.6);
        self.layer_header_body(&mut ghost, show, index, rect, grip);
        if let (Some(pointer), Some(origin)) = ui.input(|input| (input.pointer.interact_pos(), input.pointer.press_origin())) {
            ui.ctx().transform_layer_shapes(layer, egui::emath::TSTransform::from_translation(pointer - origin));
        }
    }

    pub(crate) fn layer_header_body(&mut self, ui: &mut Ui, show: &mut Show, index: usize, rect: Rect, grip_id: Id) {
        let response = ui.interact(rect, ui.scope_id().with(("layer", index)), Sense::click());
        let modifiers = ui.input(|input| input.modifiers);
        if response.clicked() && modifiers.shift {
            // ⇧-click selects from the anchor (`selected`) to here, leaving out layers in folded groups
            let shown = |i: &usize| show.layers[*i].group.and_then(|g| show.groups.get(g)).is_none_or(|group| !group.folded);
            self.also_selected =
                (self.selected.min(index)..=self.selected.max(index)).filter(|i| *i != self.selected).filter(shown).collect();
            self.inspect = Inspect::Layer;
        } else if response.clicked() && modifiers.command {
            // ⌘-click (Ctrl elsewhere) adds or removes this one layer
            if let Some(at) = self.also_selected.iter().position(|i| *i == index) {
                self.also_selected.remove(at);
            } else if index != self.selected {
                self.also_selected.push(index);
            }
            self.inspect = Inspect::Layer;
        } else if response.clicked() {
            (self.selected, self.inspect) = (index, Inspect::Layer);
            self.also_selected.clear();
        }
        let selected = (index == self.selected && self.inspect == Inspect::Layer) || self.also_selected.contains(&index);
        if response.double_clicked() {
            self.renaming = Some((Rename::Layer(index), show.layers[index].name.clone()));
        }
        let hovering = response.dnd_hover_payload::<Drag>();
        let dropping = hovering.as_ref().is_some_and(|drag| matches!(**drag, Drag::Effect(_)));
        // a dragged layer lands past this one (`move_layer_to`): above it from below, below it from
        // above (higher indices are drawn higher); the line marks that gap
        let lands = hovering.and_then(|drag| match *drag {
            Drag::Layer(from) if from != index => Some(if from < index { rect.top() - GAP * 0.5 } else { rect.bottom() + GAP * 0.5 }),
            _ => None,
        });
        if let Some(drag) = response.dnd_release_payload::<Drag>() {
            match &*drag {
                Drag::Effect(name) => add_effect(&mut show.layers[index].effects, name),
                Drag::Layer(from) => self.pending.push(Act::MoveLayerTo(*from, index)),
                _ => {}
            }
        }
        if selected {
            crate::widgets::picked_row(ui.painter(), rect);
        } else {
            ui.painter().rect_filled(rect, 0.0, PANEL);
        }
        if dropping {
            drop_look(ui, rect);
        }
        if let Some(y) = lands {
            ui.painter().hline(rect.x_range(), y, Stroke::new(2.0, focus()));
        }
        let soloing = show.layers.iter().any(|layer| layer.solo);
        let layer = &mut show.layers[index];
        let name = layer.name.clone();
        reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, selected, format!("Layer {name}")));
        let response = response.hint(ui, "layer");
        let inner = rect.shrink2(Vec2::new(6.0, 5.0));
        let renaming = self.renaming.as_ref().is_some_and(|(what, _)| *what == Rename::Layer(index));
        // the transition and side at the right of the name line, drawn first so the name stops short of them;
        // its whole name only where the layer's name and FX count keep theirs (grip, play mark and gaps: 30)
        let name_width = ui.painter().layout_no_wrap(layer.name.clone(), medium(12.0), FG).size().x;
        let fx_width = if layer.effects.is_empty() { 0.0 } else { 44.0 };
        let room = inner.width() - name_width - fx_width - 30.0;
        let label = crate::transitions::header_label(ui, Pos2::new(inner.right(), inner.top() + 8.0), &layer.transition, layer.side, room);
        ui.interact(label, ui.scope_id().with(("layer-transition", index)), Sense::hover())
            .hint_with(ui, || crate::transitions::kind_info(Some(crate::transitions::shown_kind(&layer.transition))));
        // the layer's own effects, so a look that comes from the layer and not its clips shows here:
        // how many are on, in MUTE as the group row's count (not the FX colour, which is the playing
        // ring's blue in the blue accents); all off it stays, faint
        let mut label = label;
        if !layer.effects.is_empty() {
            let on = layer.effects.iter().filter(|effect| effect.enabled).count();
            let colour = if on > 0 { MUTE } else { FAINT };
            let at = Pos2::new(label.left() - 8.0, label.center().y);
            let tag = ui.painter().text(at, egui::Align2::RIGHT_CENTER, format!("FX {on}"), mono(10.0), colour);
            ui.interact(tag, ui.scope_id().with(("layer-fx", index)), Sense::hover()).hint(ui, "layerfx");
            label = label.union(tag);
        }
        // three fixed rows (16, 18, 18 with 2 between fill the 56 inside the lane): `horizontal`
        // would give each row egui's 22 px interact height and push Opacity out of the box
        let row = |top: f32, height: f32, right: f32| {
            let rect = Rect::from_min_max(Pos2::new(inner.left(), inner.top() + top), Pos2::new(right, inner.top() + top + height));
            egui::UiBuilder::new()
                .id_salt(("layer-ui", index, top as u32))
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center))
        };
        let mut line = ui.new_child(row(0.0, 16.0, label.left() - 6.0));
        line.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
        line.scope(|ui| {
            let (grip, _) = ui.allocate_exact_size(Vec2::new(8.0, 14.0), Sense::hover());
            let grip_response = ui.interact(grip, grip_id, Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
            Icon::Grip.paint(ui.painter(), grip, if grip_response.hovered() || grip_response.dragged() { FG } else { FAINT });
            grip_response.dnd_set_drag_payload(Drag::Layer(index));
            grip_response.hint(ui, "reorder");
            ui.add_space(4.0);
            // the slot's play mark, repeated here: an effect clip's slot shows no picture, so the header says the layer is live
            if layer.playing.and_then(|column| layer.clips.get(column)).is_some_and(Option::is_some) {
                let (mark, _) = ui.allocate_exact_size(Vec2::new(8.0, 14.0), Sense::hover());
                Icon::Play.paint(ui.painter(), Rect::from_center_size(mark.center(), Vec2::new(6.0, 7.0)), focus());
            }
            if renaming {
                let width = ui.available_width() - 4.0;
                self.rename_field(ui, width);
            } else {
                ui.add(
                    egui::Label::new(egui::RichText::new(&layer.name).font(medium(12.0)).color(if layer.shown(soloing) {
                        FG
                    } else {
                        MUTE
                    }))
                    .truncate(),
                );
            }
        });
        let mut solo_only = false;
        let mut spots = Vec::new();
        let mut controls = ui.new_child(row(18.0, 18.0, inner.right()));
        controls.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
        controls.scope(|ui| {
            let width = ui.available_width() - 3.0 * 20.0;
            blend_picker(ui, "", &mut layer.blend, Vec2::new(width, 18.0));
            let bypass = Button::new("B").on(layer.bypass).small().show(ui).hint(ui, "bypass");
            if bypass.clicked() && !self.map_mode {
                layer.bypass = !layer.bypass;
            }
            spots.push((bypass.rect, Target::Bypass(index)));
            let solo = Button::new("S").on(layer.solo).small().show(ui).hint(ui, "solo");
            spots.push((solo.rect, Target::Solo(index)));
            if solo.clicked() && !self.map_mode {
                if ui.input(|input| input.modifiers.alt) {
                    solo_only = true;
                } else {
                    layer.solo = !layer.solo;
                }
            }
            let stop = Button::icon(Icon::Stop, "Stop layer").small().show(ui).hint(ui, "stop");
            if stop.clicked() && !self.map_mode {
                layer.stop();
            }
            spots.push((stop.rect, Target::Stop(index)));
        });
        let mut bottom = ui.new_child(row(38.0, 18.0, inner.right()));
        let opacity = Value::new("Opacity", &mut layer.opacity.value, 0.0..=1.0)
            .default(1.0)
            .percent()
            .quiet()
            .height(18.0)
            .show(&mut bottom, inner.width())
            .hint(ui, "opacity");
        spots.push((opacity.rect, Target::LayerOpacity(index)));
        if solo_only {
            for (i, layer) in show.layers.iter_mut().enumerate() {
                layer.solo = i == index;
            }
        }
        for (rect, target) in spots {
            self.map_spot(ui, rect, target, show);
        }
        menu::context(&response, |ui| {
            // with this layer among several picked, effects, transition and Delete go to all of them
            let layers = self.picked_layers(show);
            let layers = if layers.len() > 1 && layers.contains(&index) { layers } else { vec![index] };
            let (stop, body) = if layers.len() > 1 {
                (format!("Stop {} layers", layers.len()), "Stops the picked layers’ clips, each fading out with its layer’s transition.")
            } else {
                ("Stop layer".to_string(), "Stops the layer’s clip, fading it out with the layer’s transition.")
            };
            if menu::item(ui, &stop, "", body) {
                layers.iter().for_each(|i| show.layers[*i].stop());
            }
            if menu::item(ui, "Generate visuals", "", "Fills every empty slot with a random look, by Jam's taste; filled ones stay.") {
                let slots: Vec<Slot> =
                    layers.iter().flat_map(|&layer| (0..show.layers[layer].clips.len()).map(move |column| (layer, column))).collect();
                self.generate_clips(show, &slots);
            }
            self.layer_structure_items(ui, show, index);
            if layers.len() > 1 {
                menu::submenu(ui, "Add effect", "Adds an effect to the end of each picked layer’s chain.", |ui| {
                    effect_items(ui, |name| {
                        for i in &layers {
                            add_effect(&mut show.layers[*i].effects, name);
                        }
                    })
                });
            } else {
                effect_submenu(ui, &mut show.layers[index].effects, "Adds an effect to this layer’s chain.");
            }
            let mixed = crate::transitions::Mixed::of(layers.iter().map(|i| (&show.layers[*i].transition, show.layers[*i].side)));
            let body = if layers.len() > 1 {
                "How the picked layers change from one clip to the next."
            } else {
                "How this layer changes from one clip to the next."
            };
            let current = (!mixed.kind).then_some(&show.layers[index].transition);
            if let Some(kind) = crate::transitions::layer_submenu(ui, current, body) {
                for i in &layers {
                    crate::transitions::with_kind(&mut show.layers[*i].transition, kind);
                }
            }
            if menu::item(ui, "Rename", "↵", "Names the layer.") {
                self.renaming = Some((Rename::Layer(index), show.layers[index].name.clone()));
            }
            self.map_item(ui, Target::LayerOpacity(index), show);
            self.ask_about_item(ui, || format!("layer {} › {}", index + 1, show.layers[index].name));
            menu::separator(ui);
            let clear = if layers.len() > 1 { format!("Clear {} layers", layers.len()) } else { "Clear layer".to_string() };
            if menu::danger(ui, &clear, "", "Empties every slot in this deck; the layer stays. [⌘Z] brings the clips back.") {
                self.clear_layers(show, &layers);
            }
            if layers.len() > 1 {
                if menu::danger(
                    ui,
                    &format!("Delete {} layers", layers.len()),
                    "",
                    "Removes the picked layers, their clips and their mappings; [⌘Z] brings back the layers, not the mappings.",
                ) {
                    self.pending.push(Act::DeleteSelected);
                }
            } else if menu::danger(
                ui,
                "Delete layer",
                "",
                "Removes the layer, its clips and its mappings; [⌘Z] brings back the layer, not the mappings.",
            ) {
                self.pending.push(Act::DeleteLayer(index));
            }
        });
    }

    /// The text field of a clip or layer being renamed: Enter or leaving it keeps the name, Esc drops it.
    pub(crate) fn rename_field(&mut self, ui: &mut Ui, width: f32) {
        let Some((_, text)) = &mut self.renaming else { return };
        let id = Id::unique("rename");
        // egui grows a framed TextEdit to the font's row height plus its frame, past the 16 px line
        // the name sits on, so the field goes in unframed and the box is painted at the line's size.
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 16.0), Sense::hover());
        let background = ui.painter().add(Shape::Noop);
        const PAD: i8 = 3;
        // without a width egui uses its default, wider than the box, and centres it over the left
        // edge; with a frame of our own egui ignores `.margin()`, so the padding is the frame's
        let edit = egui::TextEdit::singleline(text)
            .id(id)
            .font(medium(12.0))
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(PAD, 0)))
            .desired_width(rect.width() - 2.0 * f32::from(PAD));
        let response = ui.put(rect, edit);
        ui.painter().set(background, Shape::rect_filled(rect, 0.0, GROUND));
        ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, FG), StrokeKind::Inside);
        if !response.has_focus() && !response.lost_focus() {
            response.request_focus();
        }
        if ui.input(|input| input.key_pressed(Key::Escape)) {
            self.renaming = None;
        } else if response.lost_focus() {
            self.renamed = self.renaming.take();
        }
    }
}
