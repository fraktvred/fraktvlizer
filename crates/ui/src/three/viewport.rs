//! The middle of the 3D tab (board B): the View strip, the view itself with its counts and clip overlay, and the Alone view's floor.

use super::sources::NEW_WIDTH;
use super::*;
use crate::widgets::{Lands, SKETCH_EDGE, Stage, dashed_outline, sketch_line};

/// The presets drawer's height under the view: its strip, a row of tiles and their margins.
const DRAWER: f32 = 24.0 + 8.0 + 88.0 + 8.0;

/// The Alone view's floor (board B, "alone on a dark floor"): faint lines on the ground under the
/// object, seen by the audience's fixed camera (`engine` three.rs: z 4, 30° field), from the front
/// edge of the picture back to 8 units off. Painted here, never drawn by an engine, so no output or
/// picture has it.
fn floor(ui: &Ui, picture: Rect) {
    // the ground a little under the unit ball at the placement's default Size (0.6 across)
    const GROUND: f32 = 0.7;
    let tan = (15.0f32).to_radians().tan();
    let aspect = picture.width() / picture.height();
    // a point on the ground `distance` in front of the camera, `across` to the side
    let at = |across: f32, distance: f32| {
        let (x, y) = (across / (distance * tan * aspect), -GROUND / (distance * tan));
        Pos2::new(picture.center().x + x * picture.width() / 2.0, picture.center().y - y * picture.height() / 2.0)
    };
    let painter = ui.painter().with_clip_rect(picture);
    let stroke = Stroke::new(1.0, LINE);
    let (near, far) = (GROUND / tan, 8.0);
    for distance in [near, 3.0, 3.5, 4.2, 5.0, 6.2, far] {
        painter.line_segment([Pos2::new(picture.left(), at(0.0, distance).y), Pos2::new(picture.right(), at(0.0, distance).y)], stroke);
    }
    for across in -8..=8 {
        painter.line_segment([at(across as f32, far), at(across as f32, near)], stroke);
    }
}

/// A point on the ellipse round `centre` with radii `radius` at `angle` (0 = right, π/2 = front).
fn on_ellipse(centre: Pos2, radius: Vec2, angle: f32) -> Pos2 {
    centre + Vec2::new(radius.x * angle.cos(), radius.y * angle.sin())
}

/// The ellipse round `centre` from angle `from` to `to`, as points for a line.
fn ellipse_arc(centre: Pos2, radius: Vec2, from: f32, to: f32) -> Vec<Pos2> {
    (0..=48).map(|step| on_ellipse(centre, radius, from + (to - from) * step as f32 / 48.0)).collect()
}

/// What the empty 3D view holds (design canvas "Fraktvlizer empty states", Stage, 2026-11-24): the
/// floor in perspective, a dashed sphere, cube and "Aa" for a model, a shape and words, an orbit ring
/// with the camera on its front (a drag turns the view), and an axis mark. 576 × 170.
fn empty_stage(painter: &egui::Painter, rect: Rect) {
    let at = |x: f32, y: f32| rect.min + Vec2::new(x, y);
    // LINE_FAINT vanished on the view's black ground (user, 2026-11-24)
    let floor = Stroke::new(1.0, LINE_STRONG.gamma_multiply(0.4));
    let vanish = at(288.0, 104.0);
    let inside = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
    for x in [-60.0, 60.0, 174.0, 288.0, 402.0, 516.0, 636.0] {
        inside.line_segment([vanish, at(x, 170.0)], floor);
    }
    for (y, from, to) in [(118.0, 40.0, 536.0), (134.0, 0.0, 576.0), (168.0, 0.0, 576.0)] {
        painter.line_segment([at(from, y), at(to, y)], floor);
    }
    let line = sketch_line();
    let orbit = (at(288.0, 128.0), Vec2::new(140.0, 26.0));
    let back = ellipse_arc(orbit.0, orbit.1, std::f32::consts::PI, std::f32::consts::TAU);
    painter.extend(egui::Shape::dashed_line(&back, Stroke::new(1.5, line), 4.0, 4.0));
    // a model, as a ball with two rings
    let ball = (at(186.0, 108.0), 20.0);
    painter.circle_filled(ball.0, ball.1, GROUND);
    for radius in [Vec2::splat(20.0), Vec2::new(20.0, 7.0), Vec2::new(7.0, 20.0)] {
        dashed_outline(painter, &ellipse_arc(ball.0, radius, 0.0, std::f32::consts::TAU));
    }
    // a shape, as a cube seen from a corner
    let cube = [at(288.0, 38.0), at(330.0, 60.0), at(330.0, 108.0), at(288.0, 130.0), at(246.0, 108.0), at(246.0, 60.0)];
    painter.add(egui::Shape::convex_polygon(cube.to_vec(), GROUND, Stroke::NONE));
    let edge = Stroke::new(1.0, FAINT);
    let mut hull = cube.to_vec();
    hull.push(cube[0]);
    painter.extend(egui::Shape::dashed_line(&hull, edge, 3.0, 3.0));
    painter.extend(egui::Shape::dashed_line(&[at(246.0, 60.0), at(288.0, 82.0), at(330.0, 60.0)], edge, 3.0, 3.0));
    painter.extend(egui::Shape::dashed_line(&[at(288.0, 82.0), at(288.0, 130.0)], edge, 3.0, 3.0));
    // words; a drawing, so its size is the sketch's, not the type scale's
    painter.text(at(378.0, 128.0), Align2::LEFT_BOTTOM, "Aa", semibold(40.0), SKETCH_EDGE);
    let front = ellipse_arc(orbit.0, orbit.1, 0.0, std::f32::consts::PI);
    painter.add(egui::Shape::line(front, Stroke::new(2.0, line)));
    painter.circle_filled(on_ellipse(orbit.0, orbit.1, 0.69), 4.0, line);
    let axis = at(24.0, 152.0);
    painter.line_segment([axis, at(44.0, 152.0)], Stroke::new(1.5, FAINT));
    painter.line_segment([axis, at(24.0, 132.0)], Stroke::new(1.5, FAINT));
    painter.line_segment([axis, at(12.0, 160.0)], Stroke::new(1.5, SKETCH_EDGE));
}

impl App {
    /// The middle (board B): the View strip (Alone / In composition, the layer), the view filling
    /// the column with Frame and Reset view over its corner, and the presets drawer under it.
    pub(super) fn three_view(&mut self, ui: &mut Ui, show: &mut Show) {
        ui.spacing_mut().item_spacing.y = 0.0;
        // Jam keeps the strip, so Edit | Jam stays where it was and the counts go on (user, 2026-11-20)
        let jam = self.three.jam.on && self.three.picked.is_some();
        let header = strip(ui, if jam { "Jam" } else { "View" }, "");
        self.view_counts(ui, header, jam);
        if jam {
            return self.three_jam(ui, show);
        }
        let mut bar = ui.new_child(
            egui::UiBuilder::new()
                // a ROW 1 px off the 24 px strip's edges, as every toolbar (`toolbar::Toolbar`)
                .max_rect(Rect::from_min_max(header.min + Vec2::new(58.0, 1.0), header.max - Vec2::new(10.0, 1.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        bar.spacing_mut().item_spacing.x = 8.0;
        let before = bar.cursor().min;
        if let Some(picked) = crate::widgets::segmented(&mut bar, &["Alone", "In composition"], self.three.composition as usize, None) {
            self.three.composition = picked == 1;
        }
        crate::info::over(&bar, Rect::from_min_max(before, Pos2::new(bar.cursor().min.x, header.bottom())), || {
            crate::info::text("3d-view-mode")
        });
        let names: Vec<String> = show.layers.iter().map(|layer| layer.name.clone()).collect();
        // what it is for, not which layer the view shows (user, 2026-11-19: the view stays the whole program)
        let current = names.get(self.three.layer).map_or_else(|| "No layer".into(), |name| format!("Add to {name}"));
        crate::widgets::picker_sized(&mut bar, "", &current, Vec2::new(130.0, ROW), self.three.composition, |ui| {
            for (index, name) in names.iter().enumerate() {
                if menu::choice(ui, name, "", index == self.three.layer) {
                    self.three.layer = index;
                }
            }
        })
        .hint(ui, "3d-layer");
        let drawer = if self.three.picked.is_some() { DRAWER } else { 0.0 };
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), (ui.available_height() - drawer).max(60.0)), Sense::drag());
        // black, as the pictures are round the object, so no 16:9 box shows where the column is wider
        ui.painter().rect_filled(rect, 0.0, Color32::BLACK);
        // the picture, 16:9 as the audience sees it, as large as fits
        let fit = (rect.width() / 16.0).min(rect.height() / 9.0);
        let picture = Rect::from_center_size(rect.center(), Vec2::new(fit * 16.0, fit * 9.0));
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        if self.three.composition {
            if let Some(monitor) = self.monitor() {
                ui.painter().image(monitor, picture, whole, Color32::WHITE);
            }
            self.monitors.push(picture);
        } else if self.three.picked.is_some() {
            floor(ui, picture);
            if let Some((_, view)) = &self.view_picture {
                // over the floor: see-through round the object (`Engine::pictures_keep_alpha`), so the object hides the lines
                ui.painter().image(view.to_owned(), picture, whole, Color32::WHITE);
            }
            if response.dragged() {
                let delta = response.drag_delta();
                if self.three.moves {
                    // one undo step a drag: `record_histories` holds while the pointer is down
                    let roll = ui.input(|input| input.modifiers.shift);
                    if let Some(object) = self.three.picked.and_then(|id| show.object_mut(id)) {
                        drag_object(object, delta, roll);
                    }
                } else {
                    self.three.orbit[0] += delta.x * 0.01;
                    self.three.orbit[1] = (self.three.orbit[1] + delta.y * 0.01).clamp(-1.5, 1.5);
                }
            }
        } else if show.objects.is_empty() {
            let page = Stage {
                title: "No 3D sources in this show",
                sentence: "A 3D source is a shape, a model or words, moved and lit by presets. \
                           A clip plays it like any other source.",
                button: Some("New 3D source"),
                lands: &[Lands::Words("Then "), Lands::Name("Add to Look"), Lands::Words(" plays it in Perform")],
                sketch_height: 170.0,
            };
            let answer = page.show(ui, rect, empty_stage);
            if let Some(button) = answer.button {
                // the same New panel as the list's New, opened from here (↵ too)
                if answer.enter {
                    egui::Popup::open_id(ui.ctx(), egui::Popup::default_response_id(&button));
                }
                egui::Popup::menu(&button.hint(ui, "3d-new")).width(NEW_WIDTH).show(|ui| self.new_panel(ui, show));
            }
        } else {
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Pick a 3D source in the list", body(TYPE_TEXT), MUTE);
        }
        let moves = self.three.moves;
        response.hint_with(ui, || {
            let info = crate::info::text("3d-view");
            if moves {
                info.key("Drag", "Turn and tilt the object").key("⇧ Drag", "Roll it")
            } else {
                info.key("Drag", "Turn the view round it")
            }
        });
        if self.three.picked.is_none() {
            return;
        }
        let corner = Rect::from_min_max(rect.max - Vec2::new(300.0, ROW + 8.0), rect.max - Vec2::splat(8.0));
        let mut buttons = ui.new_child(egui::UiBuilder::new().max_rect(corner).layout(egui::Layout::right_to_left(egui::Align::Center)));
        buttons.spacing_mut().item_spacing.x = 2.0;
        if Button::new("Reset view").show(&mut buttons).hint(ui, "3d-reset-view").clicked() {
            (self.three.orbit, self.three.framed) = ([0.0; 2], false);
        }
        if Button::new("Frame").toggle(self.three.framed).show(&mut buttons).hint(ui, "3d-frame").clicked() {
            self.three.framed = !self.three.framed;
        }
        if Button::new("Move object").toggle(self.three.moves).show(&mut buttons).hint(ui, "3d-move-object").clicked() {
            self.three.moves = !self.three.moves;
        }
        if !self.three.composition {
            self.clip_overlay(ui, show, rect);
        }
        self.three_drawer(ui, show);
    }

    /// The right end of the View strip, in Edit and Jam alike: Edit | Jam last, then how often the
    /// view (in Jam the tiles) is drawn, then the triangles the source draws, its copies counted.
    pub(super) fn view_counts(&mut self, ui: &mut Ui, header: Rect, jam: bool) {
        if self.three.picked.is_none() {
            return;
        }
        let composition = self.three.composition && !jam;
        let rate = if composition { Some(self.rendered) } else { self.gpu_times.thumbnails.map(|(_, batches)| batches as f32) };
        let counts = Rect::from_min_max(Pos2::new(header.center().x, header.top()), header.max - Vec2::new(10.0, 0.0));
        let mut right = ui.new_child(egui::UiBuilder::new().max_rect(counts).layout(egui::Layout::right_to_left(egui::Align::Center)));
        right.spacing_mut().item_spacing.x = 16.0;
        self.three_jam_switch(&mut right, ROW);
        if let Some(rate) = rate {
            right.label(egui::RichText::new(format!("{rate:.0} fps")).font(mono(11.0)).color(FG));
        }
        if let Some(triangles) = self.view_triangles.filter(|_| !composition) {
            let count = if triangles >= 1000 { format!("{:.1}k", triangles as f32 / 1000.0) } else { triangles.to_string() };
            right.spacing_mut().item_spacing.x = 6.0;
            right.label(egui::RichText::new(count).font(mono(11.0)).color(FG));
            right.label(caps("Triangles"));
        }
        crate::info::over(ui, counts, || {
            let fps = if jam {
                "*fps*: batches of the tiles' pictures a second."
            } else {
                "*fps*: pictures of the view a second; In composition, compositions the output made."
            };
            Info::new("View", format!("*Triangles*: what the picked object draws, its copies counted. {fps}"))
        });
    }

    /// Over the view's bottom left corner, for an imported model with animations (board B): Pause,
    /// the animation its Clip plays and the Loop. Pause holds the view's copy only (`Three::held`):
    /// what the audience sees never stops unless the Clip itself is changed.
    pub(super) fn clip_overlay(&mut self, ui: &mut Ui, show: &mut Show, view: Rect) {
        let Some(id) = self.three.picked else { return };
        let clips = match show.object(id) {
            Some(object) if object.children.iter().any(|child| child.kind == "Clip" && child.enabled) => self.clip_names(object),
            _ => return,
        };
        let Some(object) = show.object_mut(id).filter(|_| !clips.is_empty()) else { return };
        let signals = self.signals();
        let phase = object.clip_phase(&signals);
        let Some(child) = object.children.iter_mut().find(|child| child.kind == "Clip" && child.enabled) else { return };
        let def = engine::preset("Clip").expect("a built-in preset");
        while child.params.len() < def.params.len() {
            child.params.push(engine::Param::new(def.params[child.params.len()].1));
        }
        let corner = Rect::from_min_max(Pos2::new(view.left() + 8.0, view.bottom() - ROW - 8.0), view.max - Vec2::splat(8.0));
        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(corner).layout(egui::Layout::left_to_right(egui::Align::Center)));
        bar.spacing_mut().item_spacing.x = 2.0;
        let paused = self.three.held.is_some_and(|(held, _)| held == id);
        let label = if paused { "Play imported animation" } else { "Pause imported animation" };
        let pause = Button::icon(crate::icons::Icon::Play, label).on(!paused).show(&mut bar).hint(ui, "3d-pause");
        if pause.clicked() {
            self.three.held = if paused { None } else { phase.map(|phase| (id, phase)) };
        }
        let which = engine::WHICH.index(child.params[2].value);
        let current = clips.get(which).map_or("Rest pose", String::as_str);
        crate::widgets::picker(&mut bar, "Clip", current, 150.0, |ui| {
            for (index, name) in clips.iter().enumerate() {
                if menu::choice(ui, name, "", index == which) {
                    child.params[2].value = engine::WHICH.value(index);
                }
            }
        })
        .hint(ui, "3d-clip");
        let steps = engine::EVERY_STEPS;
        let every = steps.index(child.params[0].value);
        crate::widgets::picker(&mut bar, "Loop", &steps.label(every), 120.0, |ui| {
            for index in 0..steps.count() {
                if menu::choice(ui, &steps.label(index), "", index == every) {
                    child.params[0].value = steps.value(index);
                }
            }
        })
        .hint(ui, "3d-loop");
    }
}
