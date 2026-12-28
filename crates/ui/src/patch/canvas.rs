//! The patch canvas: nodes, ports and wires, dragging and wiring, and the graph around it.

use super::*;

/// Said when a wire dropped closed a loop, since nodes came with it (`graph::wire_up`).
const LOOPS: &str = "Made a loop through Last frame. Its Fade sets how long pictures go round. ⌘Z undoes.";
/// The code's share of the pane under the deck, and the least width its lines and buttons need.
const CODE_SHARE: f32 = 0.38;
pub(super) const CODE_LEAST: f32 = 400.0;

/// A wire's curve: leaves `from` to the right and enters `to` from the left.
pub(crate) fn curve(from: Pos2, to: Pos2) -> [Pos2; 4] {
    let bend = Vec2::new(((to.x - from.x).abs() * 0.5).max(30.0), 0.0);
    [from, from + bend, to - bend, to]
}

pub(crate) fn on_curve([a, b, c, d]: [Pos2; 4], t: f32) -> Pos2 {
    let u = 1.0 - t;
    (a.to_vec2() * u * u * u + b.to_vec2() * 3.0 * u * u * t + c.to_vec2() * 3.0 * u * t * t + d.to_vec2() * t * t * t).to_pos2()
}

/// The GPU time of the patch at `at` in the newest output frame timed: its passes on its layer ("Patch…", the
/// output shader, its passes, frames and media), while that layer plays it. Nothing on a GPU that can't time passes;
/// "not drawn" while the layer plays it but drew nothing (soloed out, bypassed, at opacity 0).
/// shortcut: the times come once a second and the playing column is read now, and in a transition between two patch
/// clips of one layer both count, so for up to a second after a launch it can show the clip before; tag passes by
/// column if that misleads.
pub(super) fn patch_gpu_time(times: &output::GpuTimes, show: &Show, (layer, column): (usize, usize)) -> String {
    if times.passes.is_empty() {
        return String::new();
    }
    if show.layers.get(layer).and_then(|layer| layer.playing) != Some(column) {
        return "not playing".into();
    }
    let ms: Vec<f32> = (times.passes.iter().zip(&times.pass_layers))
        .filter(|((label, _), tag)| **tag == Some(layer) && label.starts_with("Patch"))
        .map(|((_, ms), _)| *ms)
        .collect();
    if ms.is_empty() {
        return "not drawn".into();
    }
    format!("GPU {:.2} ms", ms.iter().sum::<f32>())
}

/// The canvas's ground and its dotted grid, every 20 points from `origin`, moving with the view.
pub(super) fn board(painter: &egui::Painter, area: Rect, origin: Pos2, zoom: f32) {
    painter.rect_filled(area, 0.0, STAGE);
    let step = 20.0 * zoom;
    if step > 6.0 {
        let start = origin - ((origin - area.min) / step).floor() * step;
        let mut y = start.y;
        while y < area.bottom() {
            let mut x = start.x;
            while x < area.right() {
                painter.circle_filled(Pos2::new(x, y), 0.6, LINE_STRONG);
                x += step;
            }
            y += step;
        }
    }
}

/// How far `point` is from a wire.
pub(crate) fn distance(points: [Pos2; 4], point: Pos2) -> f32 {
    (0..=24).map(|step| on_curve(points, step as f32 / 24.0).distance(point)).fold(f32::INFINITY, f32::min)
}

impl App {
    /// The bar, the canvas and the picked shader's code; `pane` under Perform's deck (`pane.rs`), where its tabs
    /// lead the bar and the code goes beside the nodes.
    pub(crate) fn graph(&mut self, ui: &mut Ui, show: &mut Show, patches: &[((usize, usize), String)], pane: bool) {
        let at = self.patch_at;
        let header = strip(ui, if pane { "" } else { "Patch" }, "");
        let room = if pane {
            self.under_bar(ui, header, show)
        } else {
            // a ROW 1 px off the 24 px strip's edges, as every toolbar (`toolbar::Toolbar`)
            Rect::from_min_max(Pos2::new(header.left() + 62.0, header.top() + 1.0), Pos2::new(header.right() - 10.0, header.bottom() - 1.0))
        };
        let mut bar = ui
            .new_child(egui::UiBuilder::new().max_rect(room).layout(egui::Layout::left_to_right(egui::Align::Center)).id_salt("patch bar"));
        bar.spacing_mut().item_spacing.x = 4.0;
        // the pane beside both side columns in a small window
        let narrow = pane && room.width() < 420.0;
        let current = patches.iter().find(|(place, _)| *place == at).map_or("no patch".to_string(), |(_, name)| name.clone());
        let (mut picked, mut new, mut template, mut delete) = (None, false, false, None);
        let mine: Vec<String> = self.templates.iter().map(|(name, _)| name.clone()).collect();
        picker_sized(&mut bar, "", &current, Vec2::new(if narrow { 120.0 } else { 170.0 }, ROW), true, |ui| {
            for (place, name) in patches {
                if menu::choice(ui, name, "", *place == at) {
                    picked = Some(*place);
                }
            }
            menu::separator(ui);
            if menu::item(
                ui,
                "New patch…",
                "",
                "A new patch clip on the layer selected in Perform: blank, from a template or converted from a clip.",
            ) {
                new = true;
            }
            if patches.iter().any(|(place, _)| *place == at)
                && menu::item(ui, "Save as template…", "", "Adds this patch to *New patch*'s templates, then asks its name.")
            {
                template = true;
            }
            if !mine.is_empty() {
                menu::submenu(ui, "Your templates", "Rename or delete the templates you saved.", |ui| {
                    for (index, name) in mine.iter().enumerate() {
                        menu::submenu(ui, name, "", |ui| {
                            if menu::item(ui, "Rename", "", "Gives your template another name.") {
                                self.template_renaming = Some((index, name.clone()));
                            }
                            if menu::danger(ui, "Delete template", "", "Removes it from *New patch*; patches made from it stay.") {
                                delete = Some(index);
                            }
                        });
                    }
                });
            }
        })
        .hint(ui, "patch-pick");
        if let Some(index) = delete {
            self.delete_template(index);
        }
        if let Some(place) = picked {
            self.open_patch(place);
        }
        if new {
            self.new_patch_clip(show);
        }
        if pane {
            if picked.is_some() || new {
                // the pane shows the picked clip's patch, so the pick goes with it
                self.pick_clip(self.patch_at);
                self.selected = self.patch_at.0;
            }
            // its room stays while the deck has the keys, so the buttons after it don't move
            let (tag, _) = bar.allocate_exact_size(Vec2::new(KEYS_TAG - 8.0, ROW), Sense::hover());
            if self.pane_has_keys() {
                crate::widgets::tag_coloured(ui.painter(), tag.center(), Align2::CENTER_CENTER, "keys", focus());
            }
        }
        // a template is named after its clip; "Patch" (an unnamed clip's title) says nothing
        let clip_name =
            show.layers.get(self.patch_at.0).and_then(|layer| layer.clips.get(self.patch_at.1)?.as_ref()).map(|clip| clip.title());
        let template_name = clip_name.filter(|name| *name != "Patch").map_or_else(|| "Template".to_string(), |name| name.to_string());
        let gpu_time = patch_gpu_time(&self.gpu_times, show, self.patch_at);
        if pane && patch_in(show, self.patch_at).is_none() && crate::clips::clip(show, self.patch_at).is_some() {
            return self.not_a_patch(ui, show);
        }
        let Some(patch) = patch_at(show, self.patch_at) else {
            self.no_patch(ui, show);
            return;
        };
        if template {
            let taken = |name: &String| self.templates.iter().any(|(had, _)| had == name);
            let name = (1..).map(|n| if n == 1 { template_name.clone() } else { format!("{template_name} {n}") }).find(|name| !taken(name));
            let name = name.unwrap_or(template_name);
            self.templates.push((name.clone(), patch.clone()));
            let saved = self.save_templates().map(|()| format!("Saved as the template {name}. Type its name, ↵ keeps it."));
            self.say(saved);
            // saved at once under the clip's name, so a name never typed still leaves the template
            self.template_renaming = Some((self.templates.len() - 1, name));
            return;
        }
        // checking parses the whole shader, so only when the patch changed
        let shape = patch.shape_hash();
        if self.checked.as_ref().is_none_or(|(checked, _)| *checked != shape) {
            self.checked = Some((shape, check_patch(patch)));
        }
        let problem = self.checked.as_ref().and_then(|(_, result)| result.clone().err());
        let empty = graph::empty(patch) && !self.started_blank.contains(&self.patch_at);
        // the actions after the patch picker, quiet as one press each; the readout at the right end.
        // None while the start page shows: there are no nodes to act on yet
        if !empty {
            // the start page names a template on its tile; elsewhere it is named here, beside the picker
            if let Some((index, typed)) = &mut self.template_renaming {
                let index = *index;
                if crate::widgets::draft_field(&mut bar, typed, "Template name", 170.0) {
                    let name = typed.trim().to_string();
                    self.rename_template(index, name);
                }
            }
            if pane {
                let add = Button::new("+ Node").quiet().show(&mut bar).hint(ui, "patch-add-node");
                if add.clicked() {
                    self.open_quick_after_picked(add.rect.left_bottom() + Vec2::new(0.0, 4.0));
                }
            } else {
                crate::toolbar::hairline(&mut bar);
            }
            // both have a key, so they are what a narrow pane leaves out
            if !narrow && Button::new("Tidy").quiet().show(&mut bar).hint(ui, "patch-tidy").clicked() {
                graph::tidy(patch, &self.nodes_picked);
            }
            if !narrow && Button::new("Mutate").quiet().show(&mut bar).hint(ui, "patch-mutate").clicked() {
                let changed = graph::mutate(patch, &mut self.rng);
                self.say(Ok(format!("Mutate moved {changed} values. ⌘Z undoes.")));
            }
            bar.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                // the values only show once they near the room the shader has for them
                let slots = patch.slots();
                let room =
                    if slots > engine::PATCH_PARAMS * 3 / 4 { format!("{slots}/{} values", engine::PATCH_PARAMS) } else { String::new() };
                let said = crate::meta::Meta::new();
                let past = patch.passes_past_room().len();
                let past = if past > 0 { format!("{past} past {} passes", engine::MOST_PASSES) } else { String::new() };
                let said = match &problem {
                    None => {
                        let colour = if slots > engine::PATCH_PARAMS { ORANGE } else { DIM };
                        let said = said.item(format!("{} nodes", patch.nodes.len()), DIM).item(room, colour).item(past, ORANGE);
                        // "not playing" is words, not a number
                        let said = if gpu_time.starts_with("GPU") { said.number(gpu_time, DIM) } else { said.item(gpu_time, DIM) };
                        said.item("compiles", DIM)
                    }
                    Some(_) => said.item("Does not compile", RED),
                };
                let said = said.fit(ui.painter(), ui.available_width() - 13.0);
                let width = said.width(ui.painter());
                let (rect, response) = ui.allocate_exact_size(Vec2::new(width + 13.0, META_HEIGHT), Sense::hover());
                ui.painter().circle_filled(
                    Pos2::new(rect.left() + 3.5, rect.center().y),
                    3.5,
                    if problem.is_some() { RED } else { COMPILES },
                );
                said.paint(ui.painter(), Pos2::new(rect.left() + 13.0, rect.center().y), Align2::LEFT_CENTER);
                let spoken = said.spoken();
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, &spoken));
                let failing = problem.is_some();
                response.hint_with(ui, || if failing { info::text("patch-failing").error() } else { info::text("patch-compiles") });
            });
        }
        if let Some(problem) = &problem {
            let mut rows = self.faults_by_node(patch);
            // the patch's own error repeats a shader node's, but stands alone beside faults a compile doesn't refuse
            let shader_fault =
                patch.nodes.iter().any(|n| n.kind == SHADER && self.shader_checks.get(&n.code).is_some_and(|check| check.is_err()));
            if !shader_fault {
                rows.insert(0, (None, String::new(), problem.clone()));
            }
            let mut picked = None;
            egui::Frame::new().fill(RED.gamma_multiply(0.1)).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 2.0;
                for (id, name, why) in &rows {
                    let first = why.lines().next().unwrap_or_default();
                    let line = if name.is_empty() { first.to_string() } else { format!("{name}: {first}") };
                    let text = egui::RichText::new(line).font(body(11.5)).color(FG);
                    let row = ui.add(egui::Label::new(text).truncate().sense(if id.is_some() { Sense::click() } else { Sense::hover() }));
                    let title = if name.is_empty() { "Does not compile".to_string() } else { name.clone() };
                    let row = row.hint_with(ui, || Info::new(title, info::literal(why)).error());
                    if row.clicked() {
                        picked = *id;
                    }
                }
            });
            if let Some(id) = picked.filter(|id| patch.node(*id).is_some()) {
                self.frame_node(patch, id);
            }
        }
        let shader = self.node.and_then(|id| patch.node(id)).filter(|node| node.kind == SHADER).map(|node| node.id);
        let room = ui.available_rect_before_wrap();
        // the pane is too low for the code under the nodes
        let beside = (pane && shader.is_some())
            .then(|| room.with_min_x(room.right() - (room.width() * CODE_SHARE).max(CODE_LEAST).min(room.width() / 2.0)));
        let size = match beside {
            Some(code) => Vec2::new(room.width() - code.width(), room.height()),
            None if pane => room.size(),
            None => {
                // the Ask bar sits above the code and takes its room from the canvas, so the code keeps its rows
                let height = room.height() - if shader.is_some() { 206.0 + self.shader_ask_height() } else { 0.0 };
                Vec2::new(room.width(), height.max(160.0))
            }
        };
        let (area, _) = ui.allocate_exact_size(size, Sense::hover());
        let mut canvas_ui = ui.new_child(egui::UiBuilder::new().max_rect(area));
        canvas_ui.set_clip_rect(area);
        if empty {
            return self.new_patch(&mut canvas_ui, show, area);
        }
        let Some(patch) = patch_at(show, self.patch_at) else { return };
        self.canvas(&mut canvas_ui, patch, area);
        match (shader, beside) {
            (Some(id), Some(code)) => {
                let mut code_ui = ui.new_child(egui::UiBuilder::new().max_rect(code).id_salt("code beside"));
                code_ui.set_clip_rect(code.intersect(ui.clip_rect()));
                self.shader_editor(&mut code_ui, show, id);
                ui.painter().vline(code.left() + 0.5, code.y_range(), Stroke::new(1.0, LINE_STRONG));
            }
            (Some(id), None) => self.shader_editor(ui, show, id),
            _ => {}
        }
    }

    /// The nodes and wires, and the dragging that edits them.
    pub(crate) fn canvas(&mut self, ui: &mut Ui, patch: &mut Patch, area: Rect) {
        if self.patch_view.at != self.patch_at {
            (self.patch_view, self.fit) = (PatchView { at: self.patch_at, ..PatchView::default() }, true);
        }
        if let Some((size, zoom, pan)) = self.patch_view.fitted
            && size != area.size()
            && (zoom, pan) == (self.patch_view.zoom, self.patch_view.pan)
        {
            self.fit = true;
        }
        let background = ui.interact(area, ui.scope_id().with("patch canvas"), Sense::click_and_drag());
        let pointer = ui.input(|input| input.pointer.hover_pos());
        // zoom around the pointer with ⌘ scroll or a pinch, pan with two fingers
        if ui.rect_contains_pointer(area) {
            let (zoom, scroll) = ui.input(|input| (input.zoom_delta(), input.smooth_scroll_delta));
            if zoom != 1.0
                && let Some(pointer) = pointer
            {
                let zoomed = (self.patch_view.zoom * zoom).clamp(0.3, 2.5);
                let from = pointer - area.min - self.patch_view.pan;
                self.patch_view.pan += from - from * (zoomed / self.patch_view.zoom);
                self.patch_view.zoom = zoomed;
            } else if scroll != Vec2::ZERO {
                self.patch_view.pan += ui.ctx().input_mut(|input| std::mem::take(&mut input.smooth_scroll_delta));
            }
        }
        // a shader's own error first, else what the patch knows is wrong there (a loop, a missing kind, no room)
        let faults = patch.faults();
        let fault = |id: u32| faults.iter().find(|(at, _)| *at == id).map(|(_, why)| (None, why.clone()));
        let errors: Vec<(u32, Option<ShaderError>)> =
            patch.nodes.iter().map(|node| (node.id, self.shader_error(node).or_else(|| fault(node.id)))).collect();
        let error_of = |id: u32| errors.iter().find(|(other, _)| *other == id).and_then(|(_, error)| error.clone());
        // orange, the node's inspector says why: memory effects that read only now on the output (past the rings a
        // patch keeps), media nodes past the media it draws
        let forgetful = [patch.forgetful(), patch.media_past_room(), patch.passes_past_room()].concat();
        if std::mem::take(&mut self.fit) && !patch.nodes.is_empty() {
            let mut bounds = Rect::NOTHING;
            for node in &patch.nodes {
                bounds = bounds.union(Rect::from_min_size(
                    Pos2::from(node.pos),
                    self.node_rect(Pos2::ZERO, node, error_of(node.id).is_some()).size() / self.patch_view.zoom,
                ));
            }
            // the pane under the deck is low: nodes need its height more than air
            let air = if area.height() < 480.0 { 32.0 } else { 80.0 };
            let zoom = ((area.width() - air) / bounds.width()).min((area.height() - air) / bounds.height()).clamp(0.3, 1.25);
            self.patch_view.zoom = zoom;
            self.patch_view.pan = area.size() / 2.0 - bounds.center().to_vec2() * zoom;
            self.patch_view.fitted = Some((area.size(), zoom, self.patch_view.pan));
        }
        let zoom = self.patch_view.zoom;
        let origin = area.min + self.patch_view.pan;
        self.patch_view.area = area;
        let space = ui.input(|input| input.key_down(Key::Space));
        let painter = ui.painter_at(area);
        board(&painter, area, origin, zoom);
        // id, box, inputs: fixed for this frame, so the edits below can change the patch freely
        let boxes: Vec<(u32, Rect, usize)> =
            patch.nodes.iter().map(|node| (node.id, self.node_rect(origin, node, error_of(node.id).is_some()), node.inputs())).collect();
        let rect_of = |id: u32| boxes.iter().find(|(other, _, _)| *other == id).map(|(_, rect, _)| *rect);
        let input_at = |rect: Rect, input: usize, error: bool| {
            Pos2::new(rect.left(), rect.top() + (HEAD + PICTURE + if error { ERROR } else { 0.0 } + PORT * (input as f32 + 0.5)) * zoom)
        };
        let output_at = |rect: Rect, inputs: usize, error: bool| {
            Pos2::new(rect.right(), rect.top() + (HEAD + PICTURE + if error { ERROR } else { 0.0 } + PORT * (inputs as f32 + 0.5)) * zoom)
        };
        let wire_points = |wire: &Wire| -> Option<[Pos2; 4]> {
            let (from, to) = (rect_of(wire.from)?, rect_of(wire.to)?);
            let inputs = boxes.iter().find(|(id, _, _)| *id == wire.from).map_or(0, |(_, _, inputs)| *inputs);
            Some(curve(output_at(from, inputs, error_of(wire.from).is_some()), input_at(to, wire.input, error_of(wire.to).is_some())))
        };
        let hovered_wire = pointer.filter(|p| area.contains(*p) && !boxes.iter().any(|(_, rect, _)| rect.contains(*p))).and_then(|p| {
            patch
                .wires
                .iter()
                .filter_map(|wire| Some((wire.clone(), distance(wire_points(wire)?, p))))
                .filter(|(_, d)| *d < REACH * 0.6)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(wire, _)| wire)
        });

        // the background: pan with Space or the middle button, else box select; double-click adds
        if background.drag_started() && !space && !ui.input(|input| input.pointer.middle_down()) {
            self.boxing = ui.input(|input| input.pointer.press_origin()).or(background.interact_pointer_pos());
            if !ui.input(|input| input.modifiers.shift) {
                self.nodes_picked.clear();
            }
        }
        if background.dragged() && (space || self.boxing.is_none()) {
            self.patch_view.pan += background.drag_delta();
        }
        if let Some(start) = self.boxing
            && let Some(now) = pointer.filter(|_| background.dragged())
        {
            let selection = Rect::from_two_pos(start, now);
            painter.rect(selection, 0.0, focus().gamma_multiply(0.06), Stroke::new(1.0, focus()), StrokeKind::Inside);
            for (id, rect, _) in &boxes {
                if selection.intersects(*rect) && !self.nodes_picked.contains(id) {
                    self.nodes_picked.push(*id);
                }
            }
        }
        if background.drag_stopped() {
            self.boxing = None;
        }
        if background.clicked() {
            (self.node, self.quick) = (None, None);
            self.nodes_picked.clear();
        }
        if background.double_clicked()
            && let Some(p) = pointer
        {
            self.open_quick(p, origin, None, None, None);
        }
        if background.secondary_clicked() {
            self.wire_menu = hovered_wire.clone();
            self.menu_at = pointer.unwrap_or(area.center());
        }
        let over_wire = hovered_wire.is_some();
        let background = background.hint_with(ui, || info::text(if over_wire { "patch-wire" } else { "patch-canvas" }));
        if let Some(drop) = background.dnd_release_payload::<LibraryNode>()
            && let Some(p) = pointer
        {
            let place = (p - origin) / zoom;
            let id = patch.add(drop.0, [place.x - NODE_WIDTH / 2.0, place.y - 10.0]);
            if let Some(wire) = hovered_wire.clone() {
                graph::insert(patch, &wire, id);
            }
            (self.node, self.nodes_picked) = (Some(id), Vec::new());
        }
        self.canvas_menu(&background, patch, origin);

        // the wire a lone, unwired node dropped where it is would go into (`graph::insert`)
        let wire_under = |patch: &Patch, id: u32| -> Option<Wire> {
            let rect = rect_of(id)?;
            if patch.wires.iter().any(|w| w.to == id || w.from == id) || !patch.node(id).is_some_and(graph::changes_picture) {
                return None;
            }
            patch
                .wires
                .iter()
                .find(|wire| wire_points(wire).is_some_and(|points| distance(points, rect.center()) < rect.height() / 2.0))
                .cloned()
        };
        let landing = boxes
            .iter()
            .map(|(id, _, _)| *id)
            .find(|id| ui.ctx().is_being_dragged(ui.scope_id().with(("node", *id))))
            .filter(|_| self.picked_nodes().len() <= 1)
            .and_then(|id| wire_under(patch, id));
        let wiring_from = self.wiring.map(|(from, _)| from);
        for wire in &patch.wires {
            let Some(points) = wire_points(wire) else { continue };
            if landing.as_ref() == Some(wire) {
                // a glow under the wire: the dragged node goes in here when let go
                painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    points,
                    false,
                    Color32::TRANSPARENT,
                    Stroke::new(8.0 * zoom.max(0.6), focus().gamma_multiply(0.35)),
                ));
            }
            let picked = self.node == Some(wire.from)
                || self.node == Some(wire.to)
                || hovered_wire.as_ref() == Some(wire)
                || landing.as_ref() == Some(wire);
            let stroke = Stroke::new(2.0 * zoom.max(0.6), if picked { focus() } else { MUTE });
            // dashed: what it brings shows in the next frame
            if graph::to_next_frame(patch, wire) {
                let line: Vec<Pos2> = (0..=48).map(|step| on_curve(points, step as f32 / 48.0)).collect();
                painter.extend(egui::Shape::dashed_line(&line, stroke, 7.0 * zoom, 5.0 * zoom));
            } else {
                painter.add(egui::epaint::CubicBezierShape::from_points_stroke(points, false, Color32::TRANSPARENT, stroke));
            }
        }

        let mut dropped_node = None;
        let signals = self.signals();
        for (index, (id, rect, inputs)) in boxes.iter().copied().enumerate() {
            let error = error_of(id);
            let body_response = ui.interact(rect, ui.scope_id().with(("node", id)), Sense::click_and_drag());
            let shift = ui.input(|input| input.modifiers.shift);
            // Tab walks the nodes and picks each, so the keys work without a mouse
            if body_response.clicked() || body_response.gained_focus() {
                if shift {
                    if let Some(i) = self.nodes_picked.iter().position(|n| *n == id) {
                        self.nodes_picked.remove(i);
                    } else {
                        self.nodes_picked.push(id);
                    }
                } else {
                    self.nodes_picked.clear();
                }
                self.node = Some(id);
            }
            if body_response.drag_started() {
                if !self.picked_nodes().contains(&id) {
                    self.nodes_picked.clear();
                }
                self.node = Some(id);
            }
            if body_response.dragged() {
                let moved = body_response.drag_delta() / zoom;
                let moving = self.picked_nodes();
                for node in patch.nodes.iter_mut().filter(|node| moving.contains(&node.id)) {
                    node.pos = [node.pos[0] + moved.x, node.pos[1] + moved.y];
                }
            }
            if body_response.drag_stopped() && self.picked_nodes().len() <= 1 {
                dropped_node = Some(id);
            }
            let node = &patch.nodes[index];
            let picked = self.node == Some(id) || self.nodes_picked.contains(&id);
            let target = self.wiring.is_some_and(|(from, pointer)| from != id && inputs > 0 && rect.contains(pointer));
            let (colour, tag) = category(&node.kind);
            // a generator's one input colours it (its `vivid`, through a Ramp or any picture)
            let generator = GENERATORS.iter().any(|def| def.name == node.kind);
            let bypass = node.bypass;
            let fade = |c: Color32| if bypass { c.gamma_multiply(0.45) } else { c };
            let border = if error.is_some() {
                RED
            } else if forgetful.contains(&id) {
                ORANGE
            } else if picked || target {
                focus()
            } else if body_response.hovered() {
                LINE_STRONG
            } else {
                Color32::from_rgba_premultiplied(35, 34, 34, 36)
            };
            let node_painter = painter.with_clip_rect(rect.intersect(area));
            node_painter.rect_filled(rect, 0.0, fade(CONTROL));
            node_painter.rect_filled(Rect::from_min_size(rect.min, Vec2::new(rect.width(), HEAD * zoom)), 0.0, fade(RAISED));
            node_painter.rect_filled(Rect::from_min_size(rect.min, Vec2::new(rect.width(), 3.0 * zoom)), 0.0, fade(colour));
            node_painter.rect_stroke(rect, 0.0, Stroke::new(1.0, border), StrokeKind::Inside);
            let head_y = rect.top() + (3.0 + (HEAD - 3.0) / 2.0) * zoom;
            node_painter.text(
                Pos2::new(rect.left() + 8.0 * zoom, head_y),
                Align2::LEFT_CENTER,
                node.title(),
                medium(11.5 * zoom),
                fade(FG),
            );
            let output_node = node.kind == OUTPUT;
            if !output_node {
                let tag_right = if inputs > 0 { 46.0 } else { 26.0 };
                node_painter.text(
                    Pos2::new(rect.right() - tag_right * zoom, head_y),
                    Align2::RIGHT_CENTER,
                    tag,
                    mono(9.5 * zoom),
                    fade(colour),
                );
            }
            let kind = node.kind.clone();
            reachable(ui, &body_response, || WidgetInfo::selected(Role::Button, true, picked, format!("{kind} node")));
            let body_response = body_response.hint_with(ui, || {
                if output_node {
                    info::text("patch-output-node")
                } else {
                    Info::new(format!("{kind} node"), "Its values are in the inspector while it is picked.")
                        .key("Drag", "Move")
                        .key("Drop on wire", "Insert")
                        .key("⌫", "Delete")
                        .key("⌘D", "Duplicate")
                        .key("⌘R", "Dice")
                }
            });
            self.node_menu(&body_response, patch, id);
            // the menu deleted this node: `boxes` and its indices are of the patch before, so the rest waits a frame
            if patch.nodes.len() < boxes.len() {
                break;
            }
            if !output_node && inputs > 0 {
                let bypass_button = Rect::from_center_size(Pos2::new(rect.right() - 32.0 * zoom, head_y), Vec2::splat(18.0 * zoom));
                let bypass_response = ui.interact(bypass_button, ui.scope_id().with(("bypass", id)), Sense::click());
                node_painter.rect_filled(
                    bypass_button,
                    0.0,
                    if bypass {
                        on()
                    } else if bypass_response.hovered() {
                        FILL
                    } else {
                        Color32::TRANSPARENT
                    },
                );
                Icon::Bypass.paint(
                    &node_painter,
                    bypass_button,
                    if bypass {
                        Color32::WHITE
                    } else if bypass_response.hovered() {
                        FG
                    } else {
                        MUTE
                    },
                );
                reachable(ui, &bypass_response, || WidgetInfo::selected(Role::Button, true, bypass, format!("Bypass {kind}")));
                if bypass_response.hint(ui, "patch-bypass").clicked()
                    && let Some(node) = patch.nodes.iter_mut().find(|node| node.id == id)
                {
                    node.bypass = !node.bypass;
                }
            }
            if !output_node {
                let eye = Rect::from_center_size(Pos2::new(rect.right() - 13.0 * zoom, head_y), Vec2::splat(18.0 * zoom));
                let eye_response = ui.interact(eye, ui.scope_id().with(("eye", id)), Sense::click());
                let soloed = self.solo_node == Some(id);
                node_painter.rect_filled(
                    eye,
                    0.0,
                    if soloed {
                        on()
                    } else if eye_response.hovered() {
                        FILL
                    } else {
                        Color32::TRANSPARENT
                    },
                );
                Icon::Eye.paint(
                    &node_painter,
                    eye,
                    if soloed {
                        Color32::WHITE
                    } else if eye_response.hovered() {
                        FG
                    } else {
                        MUTE
                    },
                );
                reachable(ui, &eye_response, || WidgetInfo::selected(Role::Button, true, soloed, format!("Solo {kind} in monitor")));
                if eye_response.hint(ui, "patch-solo").clicked() {
                    self.solo_node = if soloed { None } else { Some(id) };
                }
            }
            let mut y = rect.top() + HEAD * zoom;
            // what this node draws, live; only nodes in view are drawn (`visible_nodes`), so the others pause
            let picture = Rect::from_min_size(Pos2::new(rect.left() + 1.0, y), Vec2::new(rect.width() - 2.0, PICTURE * zoom));
            if picture.intersects(area) {
                self.visible_nodes.push(id);
                let texture = self.shown_picture((output::NODE_SLOT, id as usize));
                // a 16:9 picture centred in the strip, as the thumbnail is
                let shown =
                    Rect::from_center_size(picture.center(), Vec2::new(picture.width(), picture.width() * 9.0 / 16.0)).intersect(picture);
                node_painter.rect_filled(picture, 0.0, WELL);
                if let Some((texture, place)) = texture {
                    let crop = (1.0 - shown.height() / (picture.width() * 9.0 / 16.0)) * place.height() / 2.0;
                    node_painter.image(
                        texture,
                        shown,
                        place.shrink2(Vec2::new(0.0, crop)),
                        if bypass { Color32::from_gray(110) } else { Color32::WHITE },
                    );
                }
                info::over(ui, picture, || info::text("patch-node-preview"));
            }
            y += PICTURE * zoom;
            if let Some((line, message)) = &error {
                let text = match line {
                    Some(line) => format!("line {line}: {message}"),
                    None => message.clone(),
                };
                let box_rect = Rect::from_min_size(Pos2::new(rect.left() + 1.0, y), Vec2::new(rect.width() - 2.0, ERROR * zoom));
                node_painter.rect_filled(box_rect, 0.0, WELL);
                let galley = node_painter.layout(text.clone(), mono(9.0 * zoom), RED, box_rect.width() - 10.0 * zoom);
                node_painter.with_clip_rect(box_rect).galley(box_rect.min + Vec2::splat(5.0 * zoom), galley, RED);
                info::over(ui, box_rect, || Info::new("Does not compile", info::literal(&text)).error());
                y += ERROR * zoom;
            }
            for input in 0..inputs {
                let dot = input_at(rect, input, error.is_some());
                let wired = patch.source(id, input).map(|source| source.id);
                let label = match (inputs, input, output_node) {
                    (_, _, true) => "image",
                    (1, _, _) if generator => "colour",
                    (1, _, _) => "in",
                    (_, 0, _) => "a",
                    _ => "b",
                };
                node_painter.text(dot + Vec2::new(10.0 * zoom, 0.0), Align2::LEFT_CENTER, label, body(11.0 * zoom), fade(MUTE));
                let response = ui.interact(
                    Rect::from_center_size(dot, Vec2::splat(REACH * 1.4)),
                    ui.scope_id().with(("input", id, input)),
                    Sense::click_and_drag(),
                );
                painter.circle(
                    dot,
                    4.5 * zoom,
                    if wired.is_some() { DIM } else { GROUND },
                    Stroke::new(2.0 * zoom, if response.hovered() { focus() } else { GROUND }),
                );
                if response.drag_started() {
                    match wired {
                        // dragging out of a wired input lifts the wire off it, to drop elsewhere or into nothing
                        Some(source) => {
                            patch.disconnect(id, input);
                            self.wiring = response.interact_pointer_pos().map(|p| (source, p));
                        }
                        None => self.wiring_into = response.interact_pointer_pos().map(|p| (id, input, p)),
                    }
                }
                if response.clicked() && wired.is_some() {
                    patch.disconnect(id, input);
                }
                reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, format!("{kind} input {label}")));
                response.hint(ui, "patch-input");
            }
            y += inputs as f32 * PORT * zoom;
            if !output_node {
                let dot = output_at(rect, inputs, error.is_some());
                node_painter.text(dot - Vec2::new(10.0 * zoom, 0.0), Align2::RIGHT_CENTER, "out", body(11.0 * zoom), fade(MUTE));
                let response =
                    ui.interact(Rect::from_center_size(dot, Vec2::splat(REACH * 1.4)), ui.scope_id().with(("output", id)), Sense::drag());
                if response.drag_started() {
                    self.wiring = response.interact_pointer_pos().map(|p| (id, p));
                }
                painter.circle(
                    dot,
                    4.5 * zoom,
                    if response.hovered() || wiring_from == Some(id) { focus() } else { DIM },
                    Stroke::new(2.0 * zoom, GROUND),
                );
                response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{kind} out")));
                response.hint(ui, "patch-out");
                y += PORT * zoom;
            }
            // the main values, on the node
            if zoom >= 0.7 {
                let names = patch.nodes[index].params();
                let readings = patch.nodes[index].readings();
                for port_index in Self::on_node(&patch.nodes[index]) {
                    let value_rect = Rect::from_min_size(
                        Pos2::new(rect.left() + 4.0 * zoom, y + 2.0 * zoom),
                        Vec2::new(rect.width() - 8.0 * zoom, 18.0),
                    );
                    if !area.contains_rect(value_rect) {
                        y += ON_NODE * zoom;
                        continue;
                    }
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(value_rect).id_salt(("on node", id, port_index)));
                    let (name, default) = names.get(port_index).cloned().unwrap_or_default();
                    let port = &mut patch.nodes[index].ports[port_index];
                    let band = port.param.range().map(|(low, high)| ((low.clamp(0.0, 1.0), high.clamp(0.0, 1.0)), port.param.at(&signals)));
                    let reading = readings.get(port_index).copied().unwrap_or(engine::Reading::Plain);
                    let mut value = Value::new(&name, &mut port.param.value, 0.0..=1.0).default(default).height(18.0).reading(reading);
                    if let Some((band, live)) = band {
                        value = value.modulated(band, live);
                    }
                    value.show(&mut child, value_rect.width()).hint(ui, "patch-node-value");
                    y += ON_NODE * zoom;
                }
            }
        }
        if let Some(id) = dropped_node
            && let Some(wire) = wire_under(patch, id)
        {
            graph::insert(patch, &wire, id);
        }
        // the wire being dragged out of an output, or into an input
        let down = ui.input(|input| input.pointer.any_down());
        if let Some((from, start)) = self.wiring {
            let now = pointer.unwrap_or(start);
            match rect_of(from) {
                Some(rect) if down => {
                    let inputs = boxes.iter().find(|(id, _, _)| *id == from).map_or(0, |(_, _, n)| *n);
                    painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                        curve(output_at(rect, inputs, error_of(from).is_some()), now),
                        false,
                        Color32::TRANSPARENT,
                        Stroke::new(2.0, focus()),
                    ));
                    self.wiring = Some((from, now));
                }
                _ => {
                    self.wiring = None;
                    // dropped on an input: wired there; elsewhere on a node: its first free input; on nothing: pick what comes next
                    let on_dot = boxes
                        .iter()
                        .flat_map(|(to, rect, inputs)| (0..*inputs).map(move |input| (*to, input, *rect)))
                        .find(|(to, input, rect)| input_at(*rect, *input, error_of(*to).is_some()).distance(now) <= REACH)
                        .map(|(to, input, _)| (to, input));
                    let on_body = || {
                        boxes
                            .iter()
                            .find(|(to, rect, inputs)| *to != from && *inputs > 0 && rect.contains(now))
                            .map(|(to, _, inputs)| (*to, (0..*inputs).find(|input| patch.source(*to, *input).is_none()).unwrap_or(0)))
                    };
                    match on_dot.or_else(on_body) {
                        Some((to, input)) => {
                            if graph::wire_up(patch, from, to, input) {
                                self.say(Ok(LOOPS.into()));
                            }
                        }
                        None if area.contains(now) && !boxes.iter().any(|(_, rect, _)| rect.contains(now)) => {
                            self.open_quick(now, origin, Some(from), None, None)
                        }
                        None => {}
                    }
                }
            }
        }
        if let Some((to, input, start)) = self.wiring_into {
            let now = pointer.unwrap_or(start);
            match rect_of(to) {
                Some(rect) if down => {
                    painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                        curve(now, input_at(rect, input, error_of(to).is_some())),
                        false,
                        Color32::TRANSPARENT,
                        Stroke::new(2.0, focus()),
                    ));
                    self.wiring_into = Some((to, input, now));
                }
                _ => {
                    self.wiring_into = None;
                    match boxes
                        .iter()
                        .find(|(from, rect, _)| *from != to && rect.contains(now) && patch.node(*from).is_some_and(|n| n.kind != OUTPUT))
                    {
                        Some((from, _, _)) => {
                            if graph::wire_up(patch, *from, to, input) {
                                self.say(Ok(LOOPS.into()));
                            }
                        }
                        None if area.contains(now) => self.open_quick(now, origin, None, Some((to, input)), None),
                        None => {}
                    }
                }
            }
        }
        self.quick_add(ui, patch);
        // Fit and the zoom, bottom right
        let tools = Rect::from_min_size(area.right_bottom() - Vec2::new(8.0 + 96.0, 30.0), Vec2::new(96.0, ROW));
        let mut tools_ui = ui.new_child(egui::UiBuilder::new().max_rect(tools).layout(egui::Layout::left_to_right(egui::Align::Center)));
        tools_ui.spacing_mut().item_spacing.x = 2.0;
        if Button::new("Fit").show(&mut tools_ui).hint(ui, "patch-view").clicked() {
            self.fit = true;
        }
        let mut percent = self.patch_view.zoom;
        if Value::new("Zoom", &mut percent, 0.3..=2.5)
            .default(1.0)
            .percent()
            .centred()
            .show(&mut tools_ui, 60.0)
            .hint(ui, "patch-view")
            .changed()
        {
            let centre = area.size() / 2.0;
            self.patch_view.pan = centre - (centre - self.patch_view.pan) * (percent / self.patch_view.zoom);
            self.patch_view.zoom = percent;
        }
    }
}
