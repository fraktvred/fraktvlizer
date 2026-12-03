//! The input and output canvases: the toolbar over them, drawing each screen's slices and masks, and scrolling.

use super::*;

impl OutputEditor {
    pub(crate) fn canvases(&mut self, ui: &mut Ui, show: &Show, setup: &mut Setup) {
        let index = self.screen;
        let (picked_name, sources) = match (self.picked, setup.screens.get(index)) {
            (Picked::Slice(i), Some(screen)) => (
                screen.slices.get(i).map_or(String::new(), |s| s.name.clone()),
                screen.slices.get(i).map_or("the composition".into(), |s| {
                    if s.source.is_composition() { "the composition".into() } else { self.source_name(s.source) }
                }),
            ),
            _ => (String::new(), String::new()),
        };
        let title = if picked_name.is_empty() { String::new() } else { format!("{picked_name} takes {sources}") };
        // dragging the frame and its corner is in their Info texts
        strip_named(ui, "Input", &title, "");
        let (input_area, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 196.0), Sense::hover());
        ui.painter().rect_filled(input_area, 0.0, STAGE);
        let mut input_ui =
            ui.new_child(egui::UiBuilder::new().max_rect(input_area.shrink(17.0)).layout(egui::Layout::left_to_right(egui::Align::Center)));
        if let Some(screen) = setup.screens.get_mut(index) {
            self.input_canvas(&mut input_ui, show, screen, setup.show_mode);
        }
        let header = strip_named(ui, "Output", setup.screens.get(index).map_or("", |s| s.name.as_str()), "");
        self.toolbar(ui, header, setup);
        let (area, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
        let show_mode = setup.show_mode;
        if let Some(screen) = setup.screens.get(index).cloned() {
            let mut edited = screen;
            let mut canvas_ui = ui.new_child(egui::UiBuilder::new().max_rect(area));
            canvas_ui.set_clip_rect(area);
            self.output_canvas(&mut canvas_ui, &mut edited, index, area, show_mode);
            if !show_mode {
                setup.screens[index] = edited;
            }
        }
    }

    /// The tools over the output canvas, in its heading strip: Content | Outlines; Show mode, Snap, the
    /// switches the audience sees and Photo; Identify, Fit and the zoom at the right end.
    pub(crate) fn toolbar(&mut self, ui: &mut Ui, header: Rect, setup: &mut Setup) {
        let index = self.screen;
        let title = crate::widgets::named("Output", setup.screens.get(index).map_or("", |s| s.name.as_str()));
        let mut bar = crate::toolbar::Toolbar::new(ui, header, title);
        let pressed = |response: Option<egui::Response>| response.is_some_and(|response| response.clicked());
        let mut zoom = self.view.zoom;
        let zoomed = bar.end("zoom", |ui| {
            Value::new("Zoom", &mut zoom, 0.5..=16.0).default(1.0).percent().centred().show(ui, 54.0).hint(ui, "out-zoom")
        });
        if zoomed.is_some_and(|response| response.changed()) {
            self.view.zoom = zoom;
        }
        if pressed(bar.end("fit", |ui| Button::new("Fit").quiet().show(ui).hint(ui, "out-fit"))) {
            self.view = View { screen: index, ..View::default() };
        }
        // a quiet action, pressed to tell the displays apart, lit while the audience sees the numbers
        // as the switches they see are. By Fit, not after a hairline among the switches: there it did
        // not fit the 880 px column at 1440 (2026-11-23)
        if pressed(
            bar.end("identify", |ui| {
                Button::new("Identify").quiet().toggle(setup.identify).not_the_show().show(ui).hint(ui, "out-identify")
            }),
        ) {
            setup.identify = !setup.identify;
        }
        let outlines = self.outlines as usize;
        if let Some(Some(picked)) = bar.add("outlines", |ui| crate::widgets::segmented(ui, &["Content", "Outlines"], outlines, None)) {
            self.outlines = picked == 1;
        }
        bar.rule();
        // the switches by how much a gig needs them, since a narrow toolbar leaves out the last first:
        // Show mode is the only way to lock the setup (at 1100 wide Test pattern and Photo leave)
        if pressed(bar.add("show mode", |ui| {
            Button::new("Show mode").with_icon(Icon::Lock).toggle(setup.show_mode).show(ui).hint(ui, "out-showmode")
        })) {
            setup.show_mode = !setup.show_mode;
        }
        if pressed(bar.add("snap", |ui| Button::new("Snap").toggle(self.snap).show(ui).hint(ui, "out-snap"))) {
            self.snap = !self.snap;
        }
        let editing = engine::lock(&self.editing).all;
        if pressed(
            bar.add("edit on output", |ui| {
                Button::new("Edit on output").toggle(editing).not_the_show().show(ui).hint(ui, "out-editonoutput")
            }),
        ) {
            engine::lock(&self.editing).all = !editing;
        }
        // Photo does nothing until the screen has one, so then it goes last and is the first to leave;
        // with a photo it comes before Test pattern, its only switch (at 1440 one of the two leaves)
        let has_photo = setup.screens.get(index).is_some_and(|s| s.photo.is_some());
        let photo =
            |bar: &mut crate::toolbar::Toolbar, shown: &mut bool| {
                if pressed(bar.add("photo", |ui| {
                    Button::new("Photo").toggle(*shown && has_photo).enabled(has_photo).show(ui).hint(ui, "out-venuephoto")
                })) {
                    *shown = !*shown;
                }
            };
        if has_photo {
            photo(&mut bar, &mut self.show_photo);
        }
        if pressed(bar.add("test pattern", |ui| {
            Button::new("Test pattern").toggle(setup.test_pattern).not_the_show().show(ui).hint(ui, "out-testpattern")
        })) {
            setup.test_pattern = !setup.test_pattern;
        }
        if !has_photo {
            photo(&mut bar, &mut self.show_photo);
        }
    }

    /// The composition with the picked slice's input rectangle on it.
    pub(crate) fn input_canvas(&mut self, ui: &mut Ui, show: &Show, screen: &mut Screen, locked: bool) {
        let aspect = show.width as f32 / show.height.max(1) as f32;
        let height = ui.available_height();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(height * aspect, height), Sense::hover());
        ui.painter().rect_filled(rect, 0.0, PANEL);
        if let Some(monitor) = self.monitor {
            ui.painter().image(monitor, rect, Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        let picked = match self.picked {
            Picked::Slice(i) => Some(i),
            Picked::Mask(_) => None,
        };
        let others: Vec<String> =
            screen.slices.iter().enumerate().filter(|(i, _)| Some(*i) != picked).map(|(_, s)| s.name.clone()).collect();
        let shift = ui.input(|input| input.modifiers.shift);
        if let Some(i) = picked
            && let Some(slice) = screen.slices.get_mut(i)
        {
            let [x, y, w, h] = slice.input;
            let area = Rect::from_min_size(rect.min + Vec2::new(x, y) * rect.size(), Vec2::new(w, h) * rect.size());
            let body = ui.interact(area, ui.scope_id().with(("input", i)), Sense::click_and_drag());
            let corner =
                ui.interact(Rect::from_center_size(area.max, Vec2::splat(16.0)), ui.scope_id().with(("input size", i)), Sense::drag());
            let (moved, sized) = (body.drag_delta() / rect.size(), corner.drag_delta() / rect.size());
            if (moved != Vec2::ZERO || sized != Vec2::ZERO) && !slice.locked && !locked {
                // ⇧ keeps the input's shape while sizing
                let sized = if shift {
                    Vec2::splat(if sized.x.abs() > sized.y.abs() { sized.x } else { sized.y * h / w.max(1e-4) })
                        * Vec2::new(1.0, h / w.max(1e-4))
                } else {
                    sized
                };
                let (w, h) = ((w + sized.x).clamp(0.02, 1.0), (h + sized.y).clamp(0.02, 1.0));
                slice.input = [(x + moved.x).clamp(0.0, 1.0 - w), (y + moved.y).clamp(0.0, 1.0 - h), w, h];
            }
            ui.painter().rect_stroke(area, 0.0, Stroke::new(2.0, focus()), StrokeKind::Inside);
            let label = Rect::from_min_size(
                area.min + Vec2::new(4.0, 3.0),
                Vec2::new(ui.painter().layout_no_wrap(slice.name.clone(), body_font(), FG).size().x + 8.0, 16.0),
            );
            ui.painter().rect_filled(label, 0.0, GROUND.gamma_multiply(0.7));
            ui.painter().text(label.left_center() + Vec2::new(4.0, 0.0), Align2::LEFT_CENTER, &slice.name, body_font(), FG);
            ui.painter().rect_filled(Rect::from_center_size(area.max, Vec2::splat(9.0)), 0.0, FG);
            body.hint(ui, "out-input");
            corner.hint(ui, "out-inputcorner");
        }
        ui.add_space(24.0);
        let note =
            if others.is_empty() { "The composition".to_string() } else { format!("The composition\nOther slices: {}", others.join(", ")) };
        ui.label(egui::RichText::new(note).font(body(11.0)).color(MUTE));
    }

    /// The screen with its slices as they land on it, its masks, and handles for what is picked.
    // shortcut: shows the warp only; edge blends are marked as zones and masks as shapes, the colour correction not at all. The output
    // window shows the real thing
    pub(crate) fn output_canvas(&mut self, ui: &mut Ui, screen: &mut Screen, index: usize, outer: Rect, locked: bool) {
        let pixels = Vec2::from(self.screen_size(screen, index).unwrap_or([1920.0, 1080.0]));
        self.handles.clear(); // a frame that returned early leaves last frame's
        self.edge_push = Vec2::ZERO;
        // its slice or mask was deleted, or its grid shrank, since it was picked: a point that is not there has no menu
        self.point = self.point.filter(|at| at.0 != index || point_in(screen, *at).is_some());
        let primary = self.point;
        self.points_also.retain(|at| {
            primary.is_some_and(|p| p.0 == at.0 && p.1 == at.1 && p != *at) && (at.0 != index || point_in(screen, *at).is_some())
        });
        self.leading = None;
        let canvas = ui.interact(outer, ui.scope_id().with("output canvas"), Sense::click_and_drag());
        let canvas = canvas.hint(ui, "out-canvas");
        if self.view.screen != index {
            self.view = View { screen: index, ..View::default() };
        }
        if canvas.hovered() || ui.rect_contains_pointer(outer) {
            let (zoom, pointer) = ui.input(|input| (input.zoom_delta(), input.pointer.hover_pos()));
            if zoom != 1.0
                && let Some(pointer) = pointer
            {
                // around the pointer: what is under it stays under it
                let zoomed = (self.view.zoom * zoom).clamp(0.5, 16.0);
                let from_centre = pointer - outer.center();
                self.view.pan = from_centre - (from_centre - self.view.pan) * (zoomed / self.view.zoom);
                self.view.zoom = zoomed;
            }
            // a two-finger drag on a trackpad (or a wheel) pans, taken before anything else reads it
            self.view.pan += ui.ctx().input_mut(|input| std::mem::take(&mut input.smooth_scroll_delta));
        }
        let space = ui.input(|input| input.key_down(Key::Space) || input.pointer.middle_down());
        if self.view.fit.is_none() || !ui.input(|input| input.pointer.any_down()) {
            self.view.fit = Some(extent(screen));
            self.view.pan -= std::mem::take(&mut self.edge_panned);
        }
        let fit = self.view.fit.unwrap_or(Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)));
        // in output pixels, so the screen keeps its shape, with a margin so the outermost handles are whole
        let fit =
            Rect::from_min_max((fit.min.to_vec2() * pixels).to_pos2(), (fit.max.to_vec2() * pixels).to_pos2()).expand(0.04 * pixels.x);
        let scale = (outer.width() / fit.width()).min(outer.height() / fit.height()) * self.view.zoom;
        let origin = outer.center() + self.view.pan;
        let at = |[x, y]: [f32; 2]| origin + (Vec2::new(x, y) * pixels - fit.center().to_vec2()) * scale;
        let from = |p: Pos2| {
            let v = ((p - origin) / scale + fit.center().to_vec2()) / pixels;
            [v.x, v.y]
        };
        // screen fractions per canvas pixel, for drags; and per arrow press, for nudges
        let per_pixel = Vec2::splat(1.0 / scale) / pixels;
        let step = Vec2::splat(if ui.input(|input| input.modifiers.shift) { 0.1 } else { 1.0 }) / pixels;
        let reach = [arrange::SNAP * per_pixel.x, arrange::SNAP * per_pixel.y];
        let snapping = self.snap && !ui.input(|input| input.modifiers.alt);

        let painter = ui.painter().with_clip_rect(outer);
        painter.rect_filled(outer, 0.0, STAGE);
        let area = Rect::from_min_max(at([0.0, 0.0]), at([1.0, 1.0]));
        painter.rect_filled(area, 0.0, PANEL);
        if self.show_photo
            && let Some(texture) = screen.photo.as_ref().and_then(|path| self.photo(ui.ctx(), path))
        {
            painter.image(
                texture.id(),
                area,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE.gamma_multiply(screen.photo_strength),
            );
            painter.text(
                area.min + Vec2::new(6.0, 6.0),
                Align2::LEFT_TOP,
                format!("venue photo at {:.0}%", screen.photo_strength * 100.0),
                body(TYPE_CAPS),
                FAINT,
            );
        }
        painter.rect_stroke(area, 0.0, Stroke::new(1.0, LINE_STRONG), StrokeKind::Outside);

        // each slice's and mask's outline on the canvas, in drawing order, for picking by click
        let mut outlines: Vec<(Picked, Vec<Pos2>)> = Vec::new();
        let selection = if self.slices_picked.is_empty() {
            match self.picked {
                Picked::Slice(i) if i < screen.slices.len() => arrange::with_group(screen, i),
                _ => Vec::new(),
            }
        } else {
            self.slices_picked.clone()
        };
        for (i, slice) in screen.slices.iter().enumerate() {
            let picked = self.picked == Picked::Slice(i);
            let selected = picked || selection.contains(&i);
            let colour = label_colour(slice, i);
            if let Some(monitor) = (!self.outlines && !slice.hidden).then_some(self.monitor).flatten() {
                let mut mesh = egui::Mesh::with_texture(monitor);
                let tint = Color32::from_gray(if selected { 255 } else { 150 });
                // shortcut: the editor drops whole triangles outside the shape, so a shaped slice's picture has a stepped edge here (the
                // outline is smooth, and so is the output); clip per pixel if that misleads
                let shape: Vec<Pos2> = slice.shape.outline().into_iter().map(|[s, t]| Pos2::new(s, t)).collect();
                for triangle in slice.vertices().chunks(3) {
                    let centre = triangle.iter().fold(Pos2::ZERO, |sum, v| sum + Vec2::new(v[4], v[5]) / 3.0);
                    if !slice.shape.is_quad() && !inside(centre, &shape) {
                        continue;
                    }
                    for [x, y, u, v, ..] in triangle.iter().copied() {
                        mesh.indices.push(mesh.vertices.len() as u32);
                        mesh.vertices.push(egui::epaint::Vertex { pos: at([x, y]), uv: Pos2::new(u, v), color: tint });
                    }
                }
                painter.add(Shape::mesh(mesh));
            }
            let edge: Vec<Pos2> = output::outline(slice).into_iter().map(at).collect();
            if picked && !slice.locked {
                let grid = Stroke::new(1.0, FG.gamma_multiply(0.3));
                let run = |from: [f32; 2], to: [f32; 2]| {
                    (0..=16).map(move |step| {
                        let f = step as f32 / 16.0;
                        at(slice.place(from[0] + (to[0] - from[0]) * f, from[1] + (to[1] - from[1]) * f))
                    })
                };
                for column in 1..slice.mesh.columns {
                    let s = column as f32 / slice.mesh.columns as f32;
                    painter.add(Shape::line(run([s, 0.0], [s, 1.0]).collect(), grid));
                }
                for row in 1..slice.mesh.rows {
                    let t = row as f32 / slice.mesh.rows as f32;
                    painter.add(Shape::line(run([0.0, t], [1.0, t]).collect(), grid));
                }
            }
            let stroke = Stroke::new(
                if picked { 2.0 } else { 1.5 },
                if picked {
                    focus()
                } else if slice.hidden {
                    colour.gamma_multiply(0.4)
                } else {
                    colour
                },
            );
            painter.add(Shape::line(edge.clone(), stroke));
            let corner = at(slice.place(0.0, 0.0)) + Vec2::new(5.0, 5.0);
            let galley = painter.layout_no_wrap(slice.name.clone(), body(11.0), FG);
            let chip = Rect::from_min_size(corner, Vec2::new(galley.size().x + 22.0 + if slice.locked { 14.0 } else { 0.0 }, 16.0));
            painter.rect_filled(chip, 0.0, GROUND.gamma_multiply(0.75));
            painter.rect_filled(Rect::from_min_size(chip.min + Vec2::new(4.0, 4.0), Vec2::splat(8.0)), 0.0, colour);
            painter.galley(chip.min + Vec2::new(16.0, (16.0 - galley.size().y) / 2.0), galley, FG);
            if slice.locked {
                Icon::Lock.paint(
                    &painter,
                    Rect::from_center_size(Pos2::new(chip.right() - 9.0, chip.center().y), Vec2::new(9.0, 11.0)),
                    DIM,
                );
            }
            let mut closed = edge;
            closed.pop();
            outlines.push((Picked::Slice(i), closed));
        }
        for (i, mask) in screen.masks.iter().enumerate() {
            let selected = self.picked == Picked::Mask(i);
            let points: Vec<Pos2> = output::smooth(&mask.points, &mask.curved, output::OUTLINE_POINTS).into_iter().map(at).collect();
            if !mask.invert && points.len() >= 3 {
                painter.add(Shape::convex_polygon(points.clone(), Color32::from_black_alpha(230), Stroke::NONE));
            }
            let mut ring = points.clone();
            if let Some(first) = ring.first().copied() {
                ring.push(first);
            }
            painter.extend(Shape::dashed_line(
                &ring,
                Stroke::new(if selected { 2.0 } else { 1.0 }, if selected { focus() } else { FG.gamma_multiply(0.45) }),
                4.0,
                3.0,
            ));
            outlines.push((Picked::Mask(i), points));
        }

        let pointer = ui.input(|input| input.pointer.hover_pos());
        let shift = ui.input(|input| input.modifiers.shift);
        let under = |p: Pos2| outlines.iter().rev().find(|(_, outline)| inside(p, outline)).map(|(picked, _)| *picked);
        // empty space: box select, or pan with Space; a picked slice: move the selection
        // judged where the press began, not where the pointer is once it counts as a drag
        if canvas.drag_started()
            && let Some(p) = ui.input(|input| input.pointer.press_origin())
        {
            // a box from empty space picks the picked slice's or mask's points it holds, else slices;
            // ⌥ makes a box that picks points only, starting anywhere
            let alt = ui.input(|input| input.modifiers.alt);
            let has_points = !locked && !points_of(screen, index, self.picked).is_empty() && selection.len() <= 1;
            self.point_box = (!space && has_points && (alt || under(p).is_none())).then_some((p, shift, alt, self.picked));
            let kept: Vec<PointAt> = self.point.into_iter().chain(self.points_also.iter().copied()).collect();
            ui.data_mut(|data| data.insert_temp(ui.scope_id().with("point box kept"), kept));
            let forced = self.point_box.is_some_and(|(.., forced, _)| forced);
            self.dragging_selection = !space && !forced && matches!(under(p), Some(Picked::Slice(i)) if selection.contains(&i));
            self.slice_box = (!space && !forced && under(p).is_none()).then_some(p);
            if self.slice_box.is_some() && !shift {
                self.slices_picked.clear();
            }
        }
        if canvas.dragged() {
            let mut boxed_points = false;
            if let Some((start, adding, forced, picked)) = self.point_box {
                let rect = Rect::from_two_pos(start, pointer.unwrap_or(start));
                let mut inside: Vec<PointAt> = points_of(screen, index, picked)
                    .into_iter()
                    .filter(|point_at| point_in(screen, *point_at).is_some_and(|position| rect.contains(at(position))))
                    .collect();
                let kept: Vec<PointAt> = ui.data(|data| data.get_temp(ui.scope_id().with("point box kept"))).unwrap_or_default();
                // a box reaching another slice picks slices; one round a mask's points picks those
                let other_slice = outlines.iter().any(|(owner, outline)| {
                    matches!(owner, Picked::Slice(_)) && *owner != picked && outline.iter().any(|p| rect.contains(*p))
                });
                let points_win = !inside.is_empty() && (matches!(picked, Picked::Mask(_)) || !other_slice);
                if forced || points_win {
                    boxed_points = true;
                    painter.rect(rect, 0.0, focus().gamma_multiply(0.06), Stroke::new(1.0, focus()), StrokeKind::Inside);
                    // the slice box may have picked other slices on the way: the points' owner stays picked
                    (self.picked, self.slices_picked) = (picked, Vec::new());
                    // ⇧ keeps the points picked when the box began
                    for at in kept.into_iter().rev().filter(|_| adding) {
                        if !inside.contains(&at) {
                            inside.insert(0, at);
                        }
                    }
                    self.point = inside.first().copied();
                    self.points_also = inside.into_iter().skip(1).collect();
                    self.nudged = None;
                } else {
                    // no point in it (yet): it picks slices, and the points are as they were
                    self.point = kept.first().copied();
                    self.points_also = kept.into_iter().skip(1).collect();
                }
            }
            if boxed_points {
            } else if self.dragging_selection && !locked {
                let by = canvas.drag_delta() * per_pixel;
                arrange::shift(screen, &selection, [by.x, by.y]);
            } else if let Some(start) = self.slice_box.filter(|_| !space) {
                let now = pointer.unwrap_or(start);
                let rect = Rect::from_two_pos(start, now);
                painter.rect(rect, 0.0, focus().gamma_multiply(0.06), Stroke::new(1.0, focus()), StrokeKind::Inside);
                self.slices_picked = outlines
                    .iter()
                    .filter_map(|(picked, outline)| match picked {
                        Picked::Slice(i) if outline.iter().any(|p| rect.contains(*p)) => Some(*i),
                        _ => None,
                    })
                    .collect();
                if let Some(first) = self.slices_picked.first() {
                    self.picked = Picked::Slice(*first);
                }
            } else {
                self.view.pan += canvas.drag_delta();
            }
        }
        if canvas.drag_stopped() {
            (self.slice_box, self.dragging_selection, self.point_box) = (None, false, None);
        }
        if canvas.double_clicked() && pointer.is_some_and(|p| under(p).is_none()) {
            self.view = View { screen: index, ..View::default() };
        }
        if let Some(points) = &mut self.drawing {
            if canvas.clicked()
                && let Some(p) = canvas.interact_pointer_pos()
            {
                points.push(from(p));
            }
            let mut line: Vec<Pos2> = points.iter().map(|point| at(*point)).collect();
            if let Some(p) = pointer.filter(|p| outer.contains(*p)) {
                line.push(p);
            }
            painter.add(Shape::line(line, Stroke::new(1.5, focus())));
            for point in points.iter() {
                painter.circle_filled(at(*point), 4.0, focus());
            }
            painter.text(
                Pos2::new(outer.left() + 10.0, outer.bottom() - 8.0),
                Align2::LEFT_BOTTOM,
                format!("polygon of {} points. ↵ closes, Esc stops", points.len()),
                mono(10.5),
                focus(),
            );
            return;
        }
        // a click picks what is on top under the pointer; a click on nothing just drops the picked point
        if canvas.clicked()
            && let Some(p) = canvas.interact_pointer_pos()
        {
            match under(p) {
                Some(Picked::Slice(i)) => {
                    let ui_ref: &Ui = ui;
                    self.pick_slice(ui_ref, index, i);
                }
                Some(picked) => {
                    self.picked = picked;
                    self.slices_picked.clear();
                }
                None => {
                    if !shift {
                        self.slices_picked.clear();
                    }
                }
            }
            self.point = None;
        }
        if canvas.secondary_clicked() {
            self.canvas_menu_at = pointer.and_then(under);
        }
        self.canvas_context(&canvas, screen, index, locked);

        // handles; the picked points as they were, for the others to follow the one dragged or nudged
        let before: Vec<(PointAt, [f32; 2])> = self
            .point
            .into_iter()
            .chain(self.points_also.iter().copied())
            .filter(|at| at.0 == index)
            .filter_map(|at| Some((at, point_in(screen, at)?)))
            .collect();
        if selection.len() > 1 && !locked {
            self.selection_handles(ui, &painter, screen, &selection, at, from, pixels);
        }
        match self.picked {
            Picked::Slice(i) if selection.len() <= 1 => {
                let Some(slice) = screen.slices.get(i).cloned() else { return };
                if slice.locked || locked {
                    return self.readout(ui, &painter, screen, index, outer, at);
                }
                let targets = arrange::targets(screen, Some(i));
                let slice = &mut screen.slices[i];
                // the points first: dragging one moves where the others are drawn
                let (columns, rows) = (slice.mesh.columns.max(1), slice.mesh.rows.max(1));
                let inner: Vec<(usize, usize, Pos2)> = (0..=rows)
                    .flat_map(|row| (0..=columns).map(move |column| (column, row)))
                    // the corners have their own handles
                    .filter(|(column, row)| (*column != 0 && *column != columns) || (*row != 0 && *row != rows))
                    .map(|(column, row)| (column, row, at(slice.place(column as f32 / columns as f32, row as f32 / rows as f32))))
                    .collect();
                for (column, row, centre) in inner {
                    let point = slice.mesh.point_mut(column, row);
                    match self.grab(ui, &painter, (index, Picked::Slice(i), Point::Mesh(column, row)), centre, false, per_pixel, step) {
                        Some(by) => *point = [(point[0] + by.x).clamp(-1.0, 1.0), (point[1] + by.y).clamp(-1.0, 1.0)],
                        None => *point = [0.0; 2],
                    }
                }
                for (corner, place) in slice.corners.iter_mut().enumerate() {
                    *place = match self.grab(
                        ui,
                        &painter,
                        (index, Picked::Slice(i), Point::Corner(corner)),
                        at(*place),
                        true,
                        per_pixel,
                        step,
                    ) {
                        Some(by) if by != Vec2::ZERO => {
                            let dragged = moved(*place, by);
                            let dragging = ui.input(|input| input.pointer.any_down());
                            if snapping && dragging { arrange::snap(dragged, &targets, reach) } else { dragged }
                        }
                        Some(_) => *place,
                        None => Slice::default().corners[corner],
                    };
                }
                // a polygon's own points over the corners: where one sits on a corner, the point is what is meant
                if let output::Shape::Polygon { points, .. } = &slice.shape {
                    let mut points = points.clone();
                    for (k, point) in points.iter_mut().enumerate() {
                        let centre = at(slice.place(point[0], point[1]));
                        let by = self
                            .grab(ui, &painter, (index, Picked::Slice(i), Point::Shape(k)), centre, false, per_pixel, step)
                            .unwrap_or_default();
                        if by != Vec2::ZERO {
                            *point = slice.locate(moved(slice.place(point[0], point[1]), by));
                        }
                    }
                    if let output::Shape::Polygon { points: kept, .. } = &mut slice.shape {
                        *kept = points;
                    }
                }
            }
            Picked::Mask(i) if !locked => {
                let targets = arrange::targets(screen, None);
                let Some(mask) = screen.masks.get_mut(i) else { return };
                for (p, point) in mask.points.iter_mut().enumerate() {
                    // a mask point has no place to go back to, so a double-click leaves it
                    let by = self
                        .grab(ui, &painter, (index, Picked::Mask(i), Point::Mask(p)), at(*point), true, per_pixel, step)
                        .unwrap_or_default();
                    if by != Vec2::ZERO {
                        let dragged = moved(*point, by);
                        *point = if snapping && ui.input(|input| input.pointer.any_down()) {
                            arrange::snap(dragged, &targets, reach)
                        } else {
                            dragged
                        };
                    }
                }
            }
            _ => {}
        }
        if let Some(lead) = self.leading.take()
            && !locked
        {
            follow(screen, lead, &before);
        }
        // taken: the menu needs the whole editor, and the handles are gathered anew each frame
        for (point_at, handle) in std::mem::take(&mut self.handles) {
            menu::context(&handle, |ui| self.point_menu(ui, screen, point_at, locked));
        }
        self.scroll_with_point(ui, outer, &at);
        self.readout(ui, &painter, screen, index, outer, at);
        if selection.len() > 1 {
            self.selection_bar(ui, screen, &selection, outer, locked);
        }
    }

    /// While a dragged point is pushed past the canvas's edge, scroll the view that way, faster the
    /// further out the pointer is, until the area points can reach (`REACH`) is in view.
    pub(crate) fn scroll_with_point(&mut self, ui: &Ui, outer: Rect, at: &impl Fn([f32; 2]) -> Pos2) {
        if self.edge_push == Vec2::ZERO {
            return;
        }
        let reachable = Rect::from_min_max(at([-REACH, -REACH]), at([1.0 + REACH, 1.0 + REACH]));
        let speed = self.edge_push * 8.0;
        let speed = if speed.length() > 1500.0 { speed.normalized() * 1500.0 } else { speed };
        let by = -speed * ui.input(|input| input.stable_dt).min(0.1);
        // content moves by `by`: no further than the reachable area's edge coming into view
        // towards the far side (`by` < 0) until its end is at the canvas's, the near side likewise
        let limit = |by: f32, low: f32, high: f32, start: f32, end: f32| by.clamp((high - end).min(0.0), (low - start).max(0.0));
        let by = Vec2::new(
            limit(by.x, outer.left(), outer.right(), reachable.left(), reachable.right()),
            limit(by.y, outer.top(), outer.bottom(), reachable.top(), reachable.bottom()),
        );
        self.view.pan += by;
        self.edge_panned += by;
        ui.ctx().request_repaint();
    }

    /// The venue photo at `path` as a texture, loaded once.
    pub(crate) fn photo(&mut self, ctx: &egui::Context, path: &str) -> Option<egui::TextureHandle> {
        if let Some(texture) = self.photos.get(path) {
            return texture.clone();
        }
        let texture = image::open(path).ok().map(|image| {
            let image = image.thumbnail(1920, 1920).to_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            ctx.load_texture(
                format!("photo {path}"),
                egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()),
                egui::TextureOptions::LINEAR,
            )
        });
        if texture.is_none() {
            self.say(Err(format!("Could not read the venue photo {path}")));
        }
        self.photos.insert(path.to_string(), texture.clone());
        texture
    }
}
