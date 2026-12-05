//! The composition with every light drawn on it, filled live with what it sends, and the gestures
//! that place them (see the module head of `lights.rs`).
use super::*;
use crate::arrange;
use crate::widgets::{Lands, SKETCH_EDGE, Stage, sketch_box, sketch_line};

/// What the empty Lights canvas holds: a truss with pars and a bar, each dropping a line to the spot
/// of the picture it samples, and a universe with its first channels taken, top to bottom the way
/// DMX travels. 576 × 180.
fn empty_rig(painter: &egui::Painter, rect: Rect) {
    let at = |x: f32, y: f32| rect.min + Vec2::new(x, y);
    let picture = Rect::from_min_size(at(108.0, 40.0), Vec2::new(360.0, 104.0));
    sketch_box(painter, picture);
    // the picture's bands, barely there
    for (x, width) in [(1.0, 96.0), (142.0, 44.0), (242.0, 70.0)] {
        let band = Rect::from_min_size(picture.min + Vec2::new(x, 1.0), Vec2::new(width, 102.0));
        painter.rect_filled(band, 0.0, FG.gamma_multiply(0.035));
    }
    painter.line_segment([at(96.0, 12.0), at(480.0, 12.0)], Stroke::new(2.0, SKETCH_EDGE));
    let line = sketch_line();
    // each light: where it hangs, its size, the spot it samples
    let lights = [
        (at(143.0, 14.0), Vec2::new(14.0, 12.0), at(150.0, 76.0)),
        (at(215.0, 14.0), Vec2::new(14.0, 12.0), at(210.0, 110.0)),
        (at(262.0, 14.0), Vec2::new(52.0, 9.0), at(288.0, 92.0)),
        (at(347.0, 14.0), Vec2::new(14.0, 12.0), at(372.0, 66.0)),
        (at(419.0, 14.0), Vec2::new(14.0, 12.0), at(430.0, 120.0)),
    ];
    for (hangs, size, spot) in lights {
        painter.line_segment([hangs + Vec2::new(size.x / 2.0, size.y), spot], Stroke::new(1.5, line));
        painter.circle_filled(spot, 3.5, line);
    }
    for (hangs, size, _) in lights {
        let body = Rect::from_min_size(hangs, size);
        painter.rect_filled(body, 0.0, GROUND);
        let edge = [body.left_top(), body.right_top(), body.right_bottom(), body.left_bottom(), body.left_top()];
        painter.extend(egui::Shape::dashed_line(&edge, Stroke::new(1.0, FAINT), 3.0, 3.0));
    }
    // a universe, its first address as the channel grid writes it, six channels taken
    painter.text(at(108.0, 164.5), Align2::LEFT_CENTER, "1.001", mono(TYPE_TAG), FAINT);
    for channel in 0..27 {
        let cell = Rect::from_min_size(at(146.0 + channel as f32 * 12.0, 160.0), Vec2::splat(9.0));
        if channel < 6 {
            painter.rect_filled(cell, 0.0, line);
        } else {
            sketch_box(painter, cell.shrink(0.5));
        }
    }
}

/// Where a light can be picked on the canvas, in canvas points.
#[derive(Clone, Copy)]
enum Hit {
    /// A point light's box (a mover's ring), at least 16 px whatever is drawn.
    Spot(Rect),
    Area(Rect),
    /// A pixel bar from its first end to its last.
    Bar(Pos2, Pos2),
}

impl Hit {
    fn contains(self, p: Pos2) -> bool {
        match self {
            Hit::Spot(rect) | Hit::Area(rect) => rect.contains(p),
            Hit::Bar(a, b) => distance_to_segment(p, a, b) <= HIT / 2.0,
        }
    }

    fn bounds(self) -> Rect {
        match self {
            Hit::Spot(rect) | Hit::Area(rect) => rect,
            Hit::Bar(a, b) => Rect::from_two_pos(a, b).expand(HIT / 2.0),
        }
    }
}

/// The idle page's words ("Nothing playing", a sentence, a line) as laid out by `widgets::Stage`
/// without a sketch, and how far its area's centre lies below theirs (half its 230 column, less
/// half the words).
const IDLE_WORDS: Vec2 = Vec2::new(440.0, 100.0);
const IDLE_BELOW: f32 = 65.0;
/// How far right of a light its name tag may reach.
const LABEL_REACH: f32 = 110.0;

/// Where the idle page's words go on the picture: the first of a few places, middle first, that
/// they fit inside without covering anything `taken`. Whether it is free; if none is, the middle.
pub(super) fn idle_spot(picture: Rect, taken: &[Rect]) -> (Rect, bool) {
    let inside = picture.shrink(8.0);
    let places = [0.5, 0.25, 0.75, 0.12, 0.88].into_iter().flat_map(|y| [0.5, 0.25, 0.75].map(|x| (x, y)));
    for (x, y) in places {
        let centre = inside.min + Vec2::new(x * inside.width(), y * inside.height());
        let words = Rect::from_center_size(centre, IDLE_WORDS);
        if inside.contains_rect(words) && !taken.iter().any(|rect| rect.intersects(words)) {
            return (words, true);
        }
    }
    (Rect::from_center_size(picture.center(), IDLE_WORDS), false)
}

/// The least side of anything that can be clicked or dragged on the canvas.
const HIT: f32 = 16.0;
/// A bar's thickness as drawn.
const BAR: f32 = 12.0;
/// How dark the picture is drawn under the lights, so they read.
const DIMMED: u8 = 115;

fn distance_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let along = b - a;
    let t = if along.length_sq() > 0.0 { ((p - a).dot(along) / along.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    (p - (a + along * t)).length()
}

/// How the composition sits on the canvas this frame.
#[derive(Clone, Copy)]
struct Frame {
    area: Rect,
}

impl Frame {
    fn at(self, [x, y]: [f32; 2]) -> Pos2 {
        self.area.min + Vec2::new(x * self.area.width(), y * self.area.height())
    }

    /// A move on the canvas in composition fractions.
    fn fractions(self, by: Vec2) -> [f32; 2] {
        [by.x / self.area.width(), by.y / self.area.height()]
    }
}

/// Every light's hit shape, in fixture order.
fn hits(rig: &Rig, frame: Frame) -> Vec<Hit> {
    rig.fixtures
        .iter()
        .map(|fixture| match fixture.sample {
            Sample::Point(p) => Hit::Spot(Rect::from_center_size(frame.at(p), Vec2::splat(HIT))),
            Sample::Area([x, y, w, h]) => {
                let rect = Rect::from_two_pos(frame.at([x, y]), frame.at([x + w, y + h])).expand(4.0);
                // never under 16 px, however small it is drawn
                Hit::Area(rect.union(Rect::from_center_size(rect.center(), Vec2::splat(HIT))))
            }
            Sample::Line { from, to } => Hit::Bar(frame.at(from), frame.at(to)),
        })
        .collect()
}

/// What a dragged point snaps to: the slices' inputs (their corners and edge middles, so lights line
/// up with what the screens show), the other lights and their ends, the other lines' ends. The
/// composition's edges are `arrange::snap`'s own. `except` are the lights being moved.
fn targets(setup: &Setup, rig: &Rig, except: &[usize]) -> Vec<[f32; 2]> {
    let mut points = Vec::new();
    for [x, y, w, h] in setup.screens.iter().flat_map(|s| s.slices.iter().map(|slice| slice.input)) {
        for (s, t) in [(0.0, 0.0), (0.5, 0.0), (1.0, 0.0), (1.0, 0.5), (1.0, 1.0), (0.5, 1.0), (0.0, 1.0), (0.0, 0.5)] {
            points.push([x + w * s, y + h * t]);
        }
    }
    for (_, fixture) in rig.fixtures.iter().enumerate().filter(|(i, _)| !except.contains(i)) {
        points.push(fixture.sample.centre());
        if let Sample::Line { from, to } = fixture.sample {
            points.extend([from, to]);
        }
    }
    for line in &rig.lines {
        if !rig.on_line(line.id).iter().all(|i| except.contains(i)) {
            points.extend([line.from, line.to]);
        }
    }
    points
}

impl Rigging {
    /// The toolbar in the canvas's heading strip: Picture | Outlines, Snap and Slices, Fit and the zoom.
    fn toolbar(&mut self, ui: &mut Ui, header: Rect) {
        // "Lights" alone, as Build's and Play live's strips, so the view segment stays put across views
        let title = crate::widgets::caps_job("Lights");
        let mut bar = crate::toolbar::Toolbar::new(ui, header, title);
        let mut zoom = self.view.zoom;
        let zoomed = bar.end("zoom", |ui| {
            Value::new("Zoom", &mut zoom, 0.5..=16.0).default(1.0).percent().centred().show(ui, 54.0).hint(ui, "lights-zoom")
        });
        if zoomed.is_some_and(|r| r.changed()) {
            self.view.zoom = zoom;
        }
        let clicked = |r: Option<egui::Response>| r.is_some_and(|r| r.clicked());
        if clicked(bar.end("fit", |ui| Button::new("Fit").quiet().show(ui).hint(ui, "lights-fit"))) {
            self.view = View::default();
        }
        self.desk_segment(&mut bar);
        bar.rule();
        let shown = self.outlines as usize;
        if let Some(Some(picked)) = bar.add("outlines", |ui| crate::widgets::segmented(ui, &["Picture", "Outlines"], shown, None)) {
            self.outlines = picked == 1;
        }
        bar.rule();
        if clicked(bar.add("draw group", |ui| Button::new("Draw group").toggle(self.drawing).show(ui).hint(ui, "lights-draw-group"))) {
            self.drawing = !self.drawing;
        }
        // Snap first, as in Output's toolbar
        if clicked(bar.add("snap", |ui| Button::new("Snap").toggle(self.snap).show(ui).hint(ui, "lights-snap"))) {
            self.snap = !self.snap;
        }
        if clicked(bar.add("slices", |ui| Button::new("Slices").toggle(self.slices).show(ui).hint(ui, "lights-slices"))) {
            self.slices = !self.slices;
        }
    }

    pub(super) fn canvas(&mut self, ui: &mut Ui, show: &Show, setup: &Setup, rig: &mut Rig, height: f32) {
        let header = crate::widgets::strip(ui, "Lights", "");
        self.toolbar(ui, header);
        let (outer, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(outer));
        ui.set_clip_rect(outer);
        let ui = &mut ui;
        let locked = setup.show_mode;
        let canvas = ui.interact(outer, ui.scope_id().with("lights canvas"), Sense::click_and_drag());
        reachable(ui, &canvas, || WidgetInfo::labeled(Role::Canvas, true, "Lights on the composition"));
        self.zoom_and_pan(ui, outer, &canvas);
        let aspect = show.width.max(1) as f32 / show.height.max(1) as f32;
        let room = Rect::from_min_max(outer.min + Vec2::new(24.0, 18.0), outer.max - Vec2::new(24.0, 30.0));
        let fitted = if room.width() / room.height().max(1.0) > aspect {
            Vec2::new(room.height() * aspect, room.height())
        } else {
            Vec2::new(room.width(), room.width() / aspect)
        };
        let frame = Frame { area: Rect::from_center_size(room.center() + self.view.pan, fitted * self.view.zoom) };
        self.drawn = frame.area;
        let painter = ui.painter().with_clip_rect(outer);
        painter.rect_filled(outer, 0.0, STAGE);
        painter.rect_filled(frame.area, 0.0, WELL);
        if let Some(monitor) = self.monitor.filter(|_| !self.outlines) {
            painter.image(monitor, frame.area, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::from_gray(DIMMED));
        }
        painter.rect_stroke(frame.area, 0.0, Stroke::new(1.0, LINE_STRONG), StrokeKind::Outside);
        if self.slices {
            for slice in setup.screens.iter().flat_map(|s| &s.slices) {
                let [x, y, w, h] = slice.input;
                let rect = Rect::from_two_pos(frame.at([x, y]), frame.at([x + w, y + h]));
                painter.rect_stroke(rect, 0.0, Stroke::new(1.0, FG.gamma_multiply(0.35)), StrokeKind::Inside);
                painter.text(rect.left_bottom() + Vec2::new(4.0, -4.0), Align2::LEFT_BOTTOM, &slice.name, body(TYPE_CAPS), MUTE);
            }
        }

        self.gestures(ui, &canvas, frame, setup, rig, locked);
        let grips = self.handles(ui, frame, setup, rig, locked);
        self.focus_lights(ui, frame, rig);
        let sent = engine::lock(&self.sent).clone();
        self.draw_lights(&painter, frame, rig, &sent, true);
        for (square, hot) in grips {
            painter.rect(square, 0.0, if hot { focus() } else { FG }, Stroke::new(1.0, WELL), StrokeKind::Outside);
        }
        self.empty_state(ui, outer, frame, show, rig);
        self.group_chip(ui, outer, frame, rig, locked);
        self.typed_place(ui, outer, rig, locked);
        // with no lights the empty page stands in for the picture, so there is nothing to describe
        if !rig.fixtures.is_empty() {
            let mode = if self.outlines { "Outlines" } else { "Picture dimmed so lights read" };
            let footer = format!("{}   {mode}", crate::widgets::size_label(show.width, show.height));
            let footer = painter.layout_job(crate::widgets::words_and_numbers(&footer, 11.0, MUTE));
            painter.galley(Pos2::new(outer.left() + 12.0, outer.bottom() - 10.0 - footer.size().y), footer, MUTE);
        }
        // how to move them is in the canvas's Info text; that Show mode locks them is state, so it stays in sight
        if locked {
            let said = "Show mode is on: the lights are locked";
            painter.text(Pos2::new(outer.right() - 12.0, outer.bottom() - 10.0), Align2::RIGHT_BOTTOM, said, body(11.0), MUTE);
        }
        let hovered = canvas.hover_pos().and_then(|p| hits(rig, frame).iter().rposition(|hit| hit.contains(p)));
        if hovered.is_some() && locked {
            ui.ctx().set_cursor_icon(egui::CursorIcon::NotAllowed);
        }
        let picked_one = self.picked.first().copied();
        let canvas = canvas.hint_with(ui, || match hovered.and_then(|i| Some((i, rig.fixtures.get(i)?))) {
            Some((_, fixture)) if rig.mode_of(fixture).is_some_and(|(d, _)| d.kind == LightKind::Mover) => Info::new(
                &fixture.name,
                "Where this moving head takes its colour, not where it aims: aim is its Pan and Tilt (Features, to come).",
            ),
            Some((i, fixture)) => Info::new(
                &fixture.name,
                format!(
                    "{} takes its colour here. {}",
                    address(fixture.universe, fixture.address),
                    if locked { "Show mode locks it." } else { "Drag to move it; a line moves whole." }
                ),
            )
            .key("Click", if fixture.line.is_some() && picked_one != Some(i) { "Pick its line" } else { "Pick" })
            .key("⌘ Click", "Pick one light"),
            None => crate::info::text("lights-canvas"),
        });
        self.canvas_menu(&canvas, setup, rig, frame, locked);
    }

    /// Two or more lights picked that are no group yet: each numbered in the pick's order, and under them
    /// a chip that makes them a group in that order (G), or turns the order round first (board EasyRig).
    fn group_chip(&mut self, ui: &mut Ui, outer: Rect, frame: Frame, rig: &mut Rig, locked: bool) {
        if locked || self.drag.is_some() || self.picked.len() < 2 || self.renaming_group.is_some() {
            return;
        }
        let ids: Vec<u32> = self.picked.iter().filter_map(|i| rig.fixtures.get(*i)).map(|f| f.id).collect();
        // the same lights in another order are worth a group of their own: a chase runs the other way
        if rig.groups.iter().any(|g| g.lights == ids) {
            return;
        }
        let shapes = hits(rig, frame);
        let painter = ui.painter().with_clip_rect(outer);
        let mut around = Rect::NOTHING;
        for (n, i) in self.picked.iter().enumerate() {
            let Some(hit) = shapes.get(*i) else { continue };
            let bounds = hit.bounds();
            around = around.union(bounds);
            let tag = Rect::from_min_size(bounds.left_top() - Vec2::new(0.0, 15.0), Vec2::new(14.0, 13.0));
            painter.rect_filled(tag, 0.0, focus());
            painter.text(tag.center(), Align2::CENTER_CENTER, (n + 1).to_string(), mono(TYPE_TAG), GROUND);
        }
        if !around.is_positive() {
            return;
        }
        let size = Vec2::new(250.0, ROW + 8.0);
        let left = (around.center().x - size.x / 2.0).clamp(outer.left() + 8.0, outer.right() - size.x - 8.0);
        let top = (around.bottom() + 12.0).min(outer.bottom() - size.y - 30.0);
        let chip = Rect::from_min_size(Pos2::new(left, top), size);
        ui.painter().rect(chip, 0.0, RAISED, Stroke::new(1.0, LINE_STRONG), StrokeKind::Inside);
        let mut row = ui.new_child(
            egui::UiBuilder::new().max_rect(chip.shrink2(Vec2::new(8.0, 4.0))).layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        row.spacing_mut().item_spacing.x = 4.0;
        row.label(egui::RichText::new(lights(ids.len())).font(body(TYPE_TEXT)).color(FG));
        row.add_space(4.0);
        if Button::new("Reverse").quiet().show(&mut row).hint(&row, "lights-reverse-pick").clicked() {
            self.picked.reverse();
        }
        if Button::new("Group these").key("G").default().show(&mut row).hint(&row, "lights-new-group").clicked() {
            self.group_picked(rig);
        }
    }

    /// A new group of the picked lights in the pick's order, its name typed next.
    pub(super) fn group_picked(&mut self, rig: &mut Rig) {
        let id = groups::new_group(rig, &self.picked);
        self.renaming_group = rig.group(id).map(|g| (id, g.name.clone()));
        self.say(Ok(format!("Made a group of {}. Type its name; ⌘Z undoes.", lights(self.picked.len()))));
    }

    /// Each light as a widget Tab reaches (`widgets::reachable`): focus picks that one light, so the
    /// arrows nudge it (held from egui's focus moves) and ↵ types its place. Focusable only, so the
    /// canvas under it keeps every click and drag.
    fn focus_lights(&mut self, ui: &Ui, frame: Frame, rig: &Rig) {
        for (i, hit) in hits(rig, frame).into_iter().enumerate() {
            let id = ui.scope_id().with(("light", i));
            let response = ui.interact(hit.bounds(), id, Sense::focusable_noninteractive());
            if response.gained_focus() {
                (self.picked, self.universe) = (vec![i], rig.fixtures[i].universe);
            }
            if response.has_focus() {
                ui.memory_mut(|memory| {
                    memory.set_focus_lock_filter(
                        id,
                        egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() },
                    )
                });
            }
            let fixture = &rig.fixtures[i];
            let label = format!("{}, {}", fixture.name, address(fixture.universe, fixture.address));
            reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, self.picked.contains(&i), &label));
        }
    }

    /// ⌘ scroll and pinch zoom round the pointer; two fingers or a wheel pan.
    fn zoom_and_pan(&mut self, ui: &Ui, outer: Rect, canvas: &egui::Response) {
        if !(canvas.hovered() || ui.rect_contains_pointer(outer)) {
            return;
        }
        let (zoom, pointer) = ui.input(|input| (input.zoom_delta(), input.pointer.hover_pos()));
        if zoom != 1.0
            && let Some(pointer) = pointer
        {
            let zoomed = (self.view.zoom * zoom).clamp(0.5, 16.0);
            let from_centre = pointer - outer.center();
            self.view.pan = from_centre - (from_centre - self.view.pan) * (zoomed / self.view.zoom);
            self.view.zoom = zoomed;
        }
        self.view.pan += ui.ctx().input_mut(|input| std::mem::take(&mut input.smooth_scroll_delta));
    }

    /// Clicks, boxes and drags on the canvas itself (the handles are their own).
    fn gestures(&mut self, ui: &Ui, canvas: &egui::Response, frame: Frame, setup: &Setup, rig: &mut Rig, locked: bool) {
        let shapes = hits(rig, frame);
        let under = |p: Pos2| shapes.iter().rposition(|hit| hit.contains(p));
        let (shift, command, alt) = ui.input(|input| (input.modifiers.shift, input.modifiers.command, input.modifiers.alt));
        let space = ui.input(|input| input.key_down(Key::Space) || input.pointer.middle_down());
        if canvas.drag_started()
            && let Some(p) = ui.input(|input| input.pointer.press_origin())
        {
            self.drag = match under(p) {
                _ if space => Some(Drag::Pan),
                // Draw group draws wherever it starts, over a light too: the lights stay put
                _ if self.drawing => Some(Drag::Stroke { points: vec![p], crossed: Vec::new() }),
                Some(i) => {
                    if !self.picked.contains(&i) {
                        self.pick(rig, i, shift, command);
                    }
                    (!locked).then(|| Drag::Lights { from: rig.clone(), lead: rig.fixtures[i].sample.centre() })
                }
                None => Some(Drag::Box { start: p, adding: if shift || command { self.picked.clone() } else { Vec::new() } }),
            };
        }
        if canvas.dragged() {
            let pointer = ui.input(|input| input.pointer.hover_pos());
            let origin = ui.input(|input| input.pointer.press_origin());
            match self.drag.clone() {
                Some(Drag::Pan) => self.view.pan += canvas.drag_delta(),
                Some(Drag::Lights { from, lead }) => {
                    if let (Some(pointer), Some(origin)) = (pointer, origin) {
                        let total = frame.fractions(pointer - origin);
                        let target = [lead[0] + total[0], lead[1] + total[1]];
                        let reach = frame.fractions(Vec2::splat(arrange::SNAP));
                        let snapped =
                            if self.snap && !alt { arrange::snap(target, &targets(setup, &from, &self.picked), reach) } else { target };
                        *rig = from;
                        shift_picked(rig, &self.picked, [snapped[0] - lead[0], snapped[1] - lead[1]]);
                    }
                }
                Some(Drag::Box { start, adding }) => {
                    let rect = Rect::from_two_pos(start, pointer.unwrap_or(start));
                    ui.painter().rect(rect, 0.0, focus().gamma_multiply(0.06), Stroke::new(1.0, focus()), StrokeKind::Inside);
                    let mut picked = adding;
                    let mut boxed = Vec::new();
                    for (i, hit) in shapes.iter().enumerate() {
                        // a box picks lines whole, as a click does; ⌘ picks single lights
                        if rect.intersects(hit.bounds()) {
                            for j in if command { vec![i] } else { line_of(rig, i) } {
                                if !picked.contains(&j) && !boxed.contains(&j) {
                                    boxed.push(j);
                                }
                            }
                        }
                    }
                    // in the order the box was drawn: dragged right to left picks right to left, so a group
                    // made of it (G) runs that way (user, 2026-12-01: the way you draw is the order)
                    let way = pointer.unwrap_or(start) - start;
                    let way = if way.length() > 0.0 { way.normalized() } else { Vec2::X };
                    let along = |j: &usize| shapes.get(*j).map_or(0.0, |hit| hit.bounds().center().to_vec2().dot(way));
                    boxed.sort_by(|a, b| along(a).total_cmp(&along(b)));
                    picked.extend(boxed);
                    self.picked = picked;
                }
                Some(Drag::Stroke { mut points, mut crossed }) => {
                    if let Some(pointer) = pointer
                        && points.last() != Some(&pointer)
                    {
                        let from = *points.last().expect("a stroke starts with its first point");
                        // a fast stroke jumps: every light on the way from the last point counts, in order
                        let steps = (from.distance(pointer) / 3.0).ceil().max(1.0) as usize;
                        for step in 1..=steps {
                            let at = from.lerp(pointer, step as f32 / steps as f32);
                            if let Some(i) = under(at)
                                && !crossed.contains(&i)
                            {
                                crossed.push(i);
                            }
                        }
                        points.push(pointer);
                    }
                    ui.painter().add(egui::Shape::line(points.clone(), Stroke::new(2.0, focus())));
                    self.picked = crossed.clone();
                    self.drag = Some(Drag::Stroke { points, crossed });
                }
                _ => {}
            }
        }
        if canvas.drag_stopped() {
            self.drag = None;
        }
        if canvas.double_clicked()
            && let Some(p) = canvas.interact_pointer_pos()
        {
            match under(p) {
                Some(i) => self.picked = vec![i],
                None => self.view = View::default(),
            }
        } else if canvas.clicked()
            && let Some(p) = canvas.interact_pointer_pos()
        {
            match under(p) {
                Some(i) => self.pick(rig, i, shift, command),
                None if !shift && !command => self.picked.clear(),
                None => {}
            }
        }
    }

    /// A click on light `i`: its whole line (⇧ adds it), or with ⌘ that one light, added or let go.
    fn pick(&mut self, rig: &Rig, i: usize, shift: bool, command: bool) {
        if command {
            match self.picked.iter().position(|p| *p == i) {
                Some(at) => _ = self.picked.remove(at),
                None => self.picked.insert(0, i),
            }
        } else if shift {
            for j in line_of(rig, i) {
                if !self.picked.contains(&j) {
                    self.picked.push(j);
                }
            }
        } else {
            let mut whole = line_of(rig, i);
            // the light clicked first, so the inspector shows it
            whole.retain(|j| *j != i);
            whole.insert(0, i);
            self.picked = whole;
        }
        self.universe = rig.fixtures[i].universe;
    }

    /// The handles of what is picked: a whole line's two ends, the inspector's bar's two ends or area's
    /// corners. 8 px drawn, 16 px to grab. A line's grips sit just past its ends, so its first and last
    /// lights can still be grabbed to move the line. Returns the grips to paint over the lights.
    fn handles(&mut self, ui: &Ui, frame: Frame, setup: &Setup, rig: &mut Rig, locked: bool) -> Vec<(Rect, bool)> {
        let mut painted = Vec::new();
        if locked || matches!(self.drag, Some(Drag::Box { .. } | Drag::Stroke { .. })) {
            return painted;
        }
        // each grip: what it drags, the place it moves, and how far out its handle sits on the canvas
        let mut grips: Vec<(Drag, [f32; 2], Vec2)> = Vec::new();
        for line in rig.lines.clone() {
            let members = rig.on_line(line.id);
            if !members.is_empty() && members.iter().all(|i| self.picked.contains(i)) {
                let along = frame.at(line.to) - frame.at(line.from);
                let out = if along.length() > 0.0 { along.normalized() * 18.0 } else { Vec2::new(18.0, 0.0) };
                grips.push((Drag::LineEnd { from: Rig::default(), line: line.id, end: 0 }, line.from, -out));
                grips.push((Drag::LineEnd { from: Rig::default(), line: line.id, end: 1 }, line.to, out));
            }
        }
        if let Some(&i) = self.picked.first()
            && rig.fixtures[i].line.is_none()
        {
            match rig.fixtures[i].sample {
                Sample::Line { from, to } => {
                    grips.push((Drag::BarEnd { from: Rig::default(), fixture: i, end: 0 }, from, Vec2::ZERO));
                    grips.push((Drag::BarEnd { from: Rig::default(), fixture: i, end: 1 }, to, Vec2::ZERO));
                }
                Sample::Area([x, y, w, h]) => {
                    for (corner, at) in [[x, y], [x + w, y], [x + w, y + h], [x, y + h]].into_iter().enumerate() {
                        grips.push((Drag::Corner { from: Rig::default(), fixture: i, corner }, at, Vec2::ZERO));
                    }
                }
                Sample::Point(_) => {}
            }
        }
        let alt = ui.input(|input| input.modifiers.alt);
        let pointer = ui.input(|input| input.pointer.hover_pos());
        for (n, (grip, place, out)) in grips.into_iter().enumerate() {
            let centre = frame.at(place) + out;
            let id = ui.scope_id().with(("light grip", n));
            let response = ui.interact(Rect::from_center_size(centre, Vec2::splat(HIT)), id, Sense::drag());
            reachable(ui, &response, || WidgetInfo::labeled(Role::Button, true, "End"));
            if response.drag_started() {
                self.drag = Some(match grip {
                    Drag::LineEnd { line, end, .. } => Drag::LineEnd { from: rig.clone(), line, end },
                    Drag::BarEnd { fixture, end, .. } => Drag::BarEnd { from: rig.clone(), fixture, end },
                    Drag::Corner { fixture, corner, .. } => Drag::Corner { from: rig.clone(), fixture, corner },
                    other => other,
                });
            }
            if response.dragged()
                && let (Some(pointer), Some(origin)) = (pointer, ui.input(|input| input.pointer.press_origin()))
            {
                let total = frame.fractions(pointer - origin);
                // from where the grip was as the drag began: this frame's rig has last frame's move in it
                let place = self.drag.as_ref().and_then(grip_start).unwrap_or(place);
                let target = [place[0] + total[0], place[1] + total[1]];
                self.drag_grip(setup, rig, target, frame, alt);
            }
            if response.drag_stopped() {
                self.drag = None;
            }
            painted.push((Rect::from_center_size(centre, Vec2::splat(8.0)), response.hovered() || response.dragged()));
            response.hint(ui, "lights-end");
        }
        painted
    }

    /// A grip dragged to `target` (before snapping): the frame's rig from the rig as the drag began.
    fn drag_grip(&mut self, setup: &Setup, rig: &mut Rig, target: [f32; 2], frame: Frame, alt: bool) {
        let reach = frame.fractions(Vec2::splat(arrange::SNAP));
        let snap = |from: &Rig, except: &[usize]| {
            if self.snap && !alt { arrange::snap(target, &targets(setup, from, except), reach) } else { target }
        };
        match self.drag.clone() {
            Some(Drag::LineEnd { from, line, end }) => {
                let p = snap(&from, &from.on_line(line));
                *rig = from;
                if let Some(line) = rig.lines.iter_mut().find(|l| l.id == line) {
                    *(if end == 0 { &mut line.from } else { &mut line.to }) = p;
                }
                rig.space();
            }
            Some(Drag::BarEnd { from, fixture, end }) => {
                let p = snap(&from, &[fixture]);
                *rig = from;
                if let Sample::Line { from, to } = &mut rig.fixtures[fixture].sample {
                    *(if end == 0 { from } else { to }) = p;
                }
            }
            Some(Drag::Corner { from, fixture, corner }) => {
                let p = snap(&from, &[fixture]);
                *rig = from;
                if let Sample::Area([x, y, w, h]) = &mut rig.fixtures[fixture].sample {
                    let opposite = [[*x + *w, *y + *h], [*x, *y + *h], [*x, *y], [*x + *w, *y]][corner];
                    let (low, high) = ([p[0].min(opposite[0]), p[1].min(opposite[1])], [p[0].max(opposite[0]), p[1].max(opposite[1])]);
                    (*x, *y, *w, *h) = (low[0], low[1], (high[0] - low[0]).max(0.002), (high[1] - low[1]).max(0.002));
                }
            }
            _ => {}
        }
    }

    /// Every light as it samples: a box (a mover a ring), an area, a bar of cells; filled with what it
    /// sends now; picked ones outlined violet, the inspector's with a faint outline of what it really
    /// samples (Spread). Labels after, hidden while dragging or where they would cover another light.
    /// The rig as the sender last sent it, the composition fitted into `area` (Build's sheet and Play
    /// live's strip, boards EasyBuild and EasyPlay): what a tried look or a pad does, without the Rig view.
    pub(super) fn rig_strip(&self, ui: &Ui, area: Rect, aspect: f32, rig: &Rig) {
        let painter = ui.painter_at(area);
        painter.rect_filled(area, 0.0, STAGE);
        let room = area.shrink2(Vec2::new(12.0, 8.0));
        let size = if room.width() / room.height().max(1.0) > aspect {
            Vec2::new(room.height() * aspect, room.height())
        } else {
            Vec2::new(room.width(), room.width() / aspect)
        };
        let frame = Frame { area: Rect::from_center_size(room.center(), size) };
        painter.rect_filled(frame.area, 0.0, WELL);
        let sent = engine::lock(&self.sent).clone();
        // no labels: they would cover the lights at this size
        self.draw_lights(&painter, frame, rig, &sent, false);
    }

    fn draw_lights(&self, painter: &egui::Painter, frame: Frame, rig: &Rig, sent: &output::Sent, labels: bool) {
        let clashes = rig.clashes();
        for line in &rig.lines {
            let members = rig.on_line(line.id);
            let Some(first) = members.first().map(|i| &rig.fixtures[*i]) else { continue };
            let (a, b) = (frame.at(line.from), frame.at(line.to));
            let whole = members.iter().all(|i| self.picked.contains(i));
            let colour = if whole { focus() } else { swatch(rig, first).gamma_multiply(0.6) };
            painter.extend(egui::Shape::dashed_line(&[a, b], Stroke::new(1.0, colour), 4.0, 3.0));
            first_mark(painter, a, b);
        }
        let shapes = hits(rig, frame);
        for (i, fixture) in rig.fixtures.iter().enumerate() {
            let colour = swatch(rig, fixture);
            let picked = self.picked.contains(&i);
            let edge = Stroke::new(if picked { 2.0 } else { 1.0 }, if picked { focus() } else { colour });
            let lit = shown(rig, fixture, sent);
            let first = lit.first().copied().unwrap_or(WELL);
            match fixture.sample {
                Sample::Point(p) => {
                    let centre = frame.at(p);
                    if rig.mode_of(fixture).is_some_and(|(d, _)| d.kind == LightKind::Mover) {
                        painter.circle(centre, 6.5, WELL, edge);
                        painter.circle_filled(centre, 4.0, first);
                    } else {
                        let rect = Rect::from_center_size(centre, Vec2::splat(12.0));
                        painter.rect(rect, 0.0, WELL, edge, StrokeKind::Outside);
                        painter.rect_filled(rect.shrink(2.5), 0.0, first);
                    }
                }
                Sample::Area([x, y, w, h]) => {
                    let rect = Rect::from_two_pos(frame.at([x, y]), frame.at([x + w, y + h]));
                    painter.rect(rect, 0.0, first.gamma_multiply(0.5), edge, StrokeKind::Inside);
                    // a panel or a bar shows each pixel where it samples
                    if lit.len() > 1
                        && let Some((definition, _)) = rig.mode_of(fixture)
                    {
                        let alone = Rig { fixtures: vec![fixture.clone()], definitions: vec![definition.clone()], ..Rig::default() };
                        for (cell, colour) in output::cells(&alone).iter().zip(&lit) {
                            let [x, y, w, h] = cell.rect;
                            let at = Rect::from_two_pos(frame.at([x, y]), frame.at([x + w, y + h])).shrink(1.0);
                            painter.rect_filled(at, 0.0, colour.gamma_multiply(0.5));
                        }
                    }
                }
                Sample::Line { from, to } => {
                    let (a, b) = (frame.at(from), frame.at(to));
                    // a grid's pixels sample by column along the line, from its wired start
                    let grid = rig.mode_of(fixture).and_then(|(d, _)| d.grid).filter(|g| lit.len() > 1 && lit.len() <= g.pixels());
                    let along: Vec<Color32> = match grid {
                        Some(grid) => (0..grid.columns as usize)
                            .map(|column| (0..lit.len()).find(|n| grid.place(*n).0 == column).map_or(WELL, |n| lit[n]))
                            .collect(),
                        None => lit.clone(),
                    };
                    bar(painter, a, b, &along, edge);
                    first_mark(painter, a, b);
                }
            }
            if self.picked.first() == Some(&i) {
                let alone = Rig { fixtures: vec![fixture.clone()], definitions: rig.definitions.clone(), ..Rig::default() };
                for cell in output::cells(&alone) {
                    let [x, y, w, h] = cell.rect;
                    let rect = Rect::from_two_pos(frame.at([x, y]), frame.at([x + w, y + h]));
                    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, focus().gamma_multiply(0.45)), StrokeKind::Inside);
                }
            }
        }
        let dragging = matches!(self.drag, Some(Drag::Lights { .. } | Drag::LineEnd { .. } | Drag::BarEnd { .. } | Drag::Corner { .. }));
        if dragging || !labels {
            return;
        }
        for (i, fixture) in rig.fixtures.iter().enumerate() {
            // a line's label rides on its first light
            let on_line = fixture.line.map(|id| rig.on_line(id));
            if on_line.as_ref().is_some_and(|members| members.first() != Some(&i)) {
                continue;
            }
            let clashing = clashes.iter().any(|c| c.fixtures.contains(&i));
            let tag = match &on_line {
                Some(members) => format!("line of {}", members.len()),
                None if clashing => address(fixture.universe, fixture.address),
                None => match rig.mode_of(fixture) {
                    Some((d, m)) if matches!(d.kind, LightKind::PixelBar | LightKind::Panel) => {
                        format!("{} px", m.channels.iter().map(|c| c.cell + 1).max().unwrap_or(1))
                    }
                    _ => String::new(),
                },
            };
            let corner = shapes[i].bounds().left_top();
            let wrong = clashing || rig.mode_of(fixture).is_none();
            let name = painter.layout_no_wrap(fixture.name.clone(), body(11.0), if wrong { RED } else { FG });
            let tagged = painter.layout_no_wrap(tag, mono(10.0), MUTE);
            let width = name.size().x + tagged.size().x + 30.0;
            let chip = Rect::from_min_size(corner - Vec2::new(0.0, 21.0), Vec2::new(width, 18.0));
            if shapes
                .iter()
                .enumerate()
                .any(|(j, hit)| j != i && on_line.as_ref().is_none_or(|m| !m.contains(&j)) && chip.intersects(hit.bounds()))
            {
                continue;
            }
            let picked = self.picked.first() == Some(&i);
            if picked {
                crate::widgets::picked_row(painter, chip);
            } else {
                painter.rect_filled(chip, 0.0, GROUND.gamma_multiply(0.92));
            }
            painter.rect_filled(Rect::from_min_size(chip.min + Vec2::new(6.0, 5.0), Vec2::splat(8.0)), 0.0, swatch(rig, fixture));
            painter.galley(chip.min + Vec2::new(20.0, (18.0 - name.size().y) / 2.0), name.clone(), FG);
            painter.galley(chip.min + Vec2::new(26.0 + name.size().x, (18.0 - tagged.size().y) / 2.0), tagged, MUTE);
        }
    }

    /// What the canvas says when there is nothing to see (design canvas "Fraktvlizer empty states",
    /// Stage, 2026-11-24): with no lights, a sketch of a rig over the picture it samples and + Light,
    /// the picture coming back with the first light; with nothing playing, the real lights unlit and
    /// a quieter page with no button.
    fn empty_state(&mut self, ui: &mut Ui, outer: Rect, frame: Frame, show: &Show, rig: &mut Rig) {
        // pads light the rig with nothing playing (lights desk Decided 3), so they count as playing here
        let playing = show.layers.iter().any(|layer| layer.playing.is_some()) || !engine::lock(&self.pads).on.is_empty();
        if rig.fixtures.is_empty() {
            ui.painter().rect_filled(outer, 0.0, STAGE);
            let page = Stage {
                title: "No lights in this output setup",
                sentence: "Lights placed on the picture take its colours and send them to the rig over Art-Net, sACN or USB.",
                button: Some("+ Light"),
                lands: &[Lands::Words("Saved with "), Lands::Name("the output setup"), Lands::Words(", not the show")],
                sketch_height: 180.0,
            };
            let answer = page.show(ui, outer, empty_rig);
            let clicked = answer.button.is_some_and(|button| button.hint(ui, "lights-empty-add").clicked());
            if clicked || answer.enter {
                self.adding = Some(add::Adding::new(self.universe));
            }
        } else if !playing {
            // the words go where no light, its label or its line is, so the rig they explain stays in sight
            let mut taken: Vec<Rect> = hits(rig, frame)
                .into_iter()
                .map(|hit| {
                    let bounds = hit.bounds();
                    // the name tag sits above a light and runs to its right
                    Rect::from_min_max(bounds.min - Vec2::new(0.0, 24.0), bounds.max + Vec2::new(LABEL_REACH, 0.0))
                })
                .collect();
            taken.extend(rig.lines.iter().map(|line| Rect::from_two_pos(frame.at(line.from), frame.at(line.to)).expand(8.0)));
            let (block, free) = idle_spot(frame.area, &taken);
            if !free {
                // nowhere is clear: a plate keeps the words readable over the lights
                ui.painter().rect_filled(block.expand(12.0), 0.0, GROUND.gamma_multiply(0.92));
            }
            let page = Stage {
                title: "Nothing playing",
                sentence: "The lights are dark because the composition is black.",
                button: None,
                lands: &[Lands::Words("Play a clip in "), Lands::Name("Perform"), Lands::Words(" to light them")],
                sketch_height: 0.0,
            };
            // `Stage` lays its words out from the top of a column centred in the area it is given
            page.show(ui, Rect::from_center_size(block.center() + Vec2::new(0.0, IDLE_BELOW), outer.size()), |_, _| {});
        }
    }

    /// ↵ on a picked light: its place as two numbers in the canvas's corner, moving the pick with it.
    fn typed_place(&mut self, ui: &mut Ui, outer: Rect, rig: &mut Rig, locked: bool) {
        let (Some(mut typed), Some(&first)) = (self.typing, self.picked.first()) else { return };
        let panel = Rect::from_min_size(Pos2::new(outer.left() + 12.0, outer.bottom() - 62.0), Vec2::new(204.0, ROW + 8.0));
        ui.painter().rect_filled(panel, 0.0, PANEL);
        let mut inner =
            ui.new_child(egui::UiBuilder::new().max_rect(panel.shrink(4.0)).layout(egui::Layout::left_to_right(egui::Align::Center)));
        inner.spacing_mut().item_spacing.x = 4.0;
        let [x, y] = &mut typed;
        Value::new("X", x, -1.0..=2.0).show(&mut inner, 96.0);
        Value::new("Y", y, -1.0..=2.0).show(&mut inner, 96.0);
        if typed != self.typing.unwrap_or(typed) && !locked {
            let centre = rig.fixtures[first].sample.centre();
            shift_picked(rig, &self.picked, [typed[0] - centre[0], typed[1] - centre[1]]);
        }
        self.typing = Some(typed);
    }

    /// The right-click menu on a light: Reverse, Take out of line, Snap to nearest, Duplicate, Remove.
    fn canvas_menu(&mut self, canvas: &egui::Response, setup: &Setup, rig: &mut Rig, frame: Frame, locked: bool) {
        if canvas.secondary_clicked()
            && let Some(p) = canvas.interact_pointer_pos()
            && let Some(i) = hits(rig, frame).iter().rposition(|hit| hit.contains(p))
            && !self.picked.contains(&i)
        {
            self.pick(rig, i, false, false);
        }
        let Some(&i) = self.picked.first() else { return };
        if locked {
            return;
        }
        let mut done: Option<&str> = None;
        crate::menu::context(canvas, |ui| {
            let reversible = rig.fixtures[i].line.is_some() || matches!(rig.fixtures[i].sample, Sample::Line { .. });
            if reversible && crate::menu::item(ui, "Reverse", "", "Turns the order round: the last pixel or light becomes the first.") {
                done = Some("reverse");
            }
            if rig.fixtures[i].line.is_some() && crate::menu::item(ui, "Take out of line", "", "Places this light by hand from now on.") {
                done = Some("out");
            }
            if crate::menu::item(ui, "Snap to nearest", "", "Jumps onto the nearest slice corner or edge middle, or another light.") {
                done = Some("snap");
            }
            if crate::menu::item(ui, "Duplicate", &crate::keys::os("⌘D"), "A copy beside it, picked, at the next free address.") {
                done = Some("copy");
            }
            if crate::menu::danger(ui, "Remove", &crate::keys::os("⌫"), "Takes the picked lights out of the rig.") {
                done = Some("remove");
            }
        });
        match done {
            Some("reverse") => inspector::reverse_light(rig, i),
            Some("out") => {
                rig.fixtures[i].line = None;
                self.picked = vec![i];
            }
            Some("snap") => snap_to_nearest(setup, rig, &self.picked),
            Some("copy") => self.picked = duplicate(rig, &self.picked),
            Some("remove") => _ = remove_picked(rig, &mut self.picked),
            _ => {}
        }
    }
}

/// The picked lights moved together so the first one's place lands on the nearest snap target, however
/// far (Output's "Snap to nearest"). Nothing to snap to leaves them.
pub(super) fn snap_to_nearest(setup: &Setup, rig: &mut Rig, picked: &[usize]) {
    let Some(lead) = picked.first().and_then(|i| rig.fixtures.get(*i)).map(|f| f.sample.centre()) else { return };
    let distance = |p: &[f32; 2]| (p[0] - lead[0]).hypot(p[1] - lead[1]);
    // a target where the light already is (a line's end under its own end light) is no move
    let away = targets(setup, rig, picked).into_iter().filter(|p| distance(p) > 1e-5);
    if let Some(nearest) = away.min_by(|a, b| distance(a).total_cmp(&distance(b))) {
        shift_picked(rig, picked, [nearest[0] - lead[0], nearest[1] - lead[1]]);
    }
}

/// A pixel bar from `a` to `b`: one cell per colour in `cells`, outlined with `edge`.
fn bar(painter: &egui::Painter, a: Pos2, b: Pos2, cells: &[Color32], edge: Stroke) {
    let along = b - a;
    let across = if along.length() > 0.0 { along.normalized().rot90() * (BAR / 2.0) } else { Vec2::new(0.0, BAR / 2.0) };
    let count = cells.len().max(1);
    for k in 0..count {
        let (s, t) = (a + along * (k as f32 / count as f32), a + along * ((k + 1) as f32 / count as f32));
        let colour = cells.get(k).copied().unwrap_or(WELL);
        painter.add(egui::Shape::convex_polygon(vec![s - across, t - across, t + across, s + across], colour, Stroke::NONE));
    }
    painter.add(egui::Shape::closed_line(vec![a - across, b - across, b + across, a + across], edge));
}

/// Where a grip's point was in the rig as its drag began; None for other drags.
fn grip_start(drag: &Drag) -> Option<[f32; 2]> {
    match drag {
        Drag::LineEnd { from, line, end } => from.lines.iter().find(|l| l.id == *line).map(|l| if *end == 0 { l.from } else { l.to }),
        Drag::BarEnd { from, fixture, end } => match from.fixtures.get(*fixture)?.sample {
            Sample::Line { from, to } => Some(if *end == 0 { from } else { to }),
            _ => None,
        },
        Drag::Corner { from, fixture, corner } => match from.fixtures.get(*fixture)?.sample {
            Sample::Area([x, y, w, h]) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]].get(*corner).copied(),
            _ => None,
        },
        _ => None,
    }
}

/// The small "1" before the first pixel or light of a line, so its order shows.
fn first_mark(painter: &egui::Painter, a: Pos2, b: Pos2) {
    let back = if (b - a).length() > 0.0 { (a - b).normalized() } else { Vec2::new(-1.0, 0.0) };
    painter.text(a + back * 14.0, Align2::CENTER_CENTER, "1", mono(10.0), FG);
}
