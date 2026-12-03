//! Points on the canvas: picking and dragging them, the selection's handles and bar, their menus and readout,
//! and the free functions that find, move and delete a point of a slice or mask.

use super::*;

/// Where a picked point is on its screen.
pub(crate) fn point_in(screen: &Screen, (_, picked, point): PointAt) -> Option<[f32; 2]> {
    match (picked, point) {
        (Picked::Slice(i), Point::Corner(c)) => screen.slices.get(i).map(|s| s.corners[c]),
        (Picked::Slice(i), Point::Mesh(c, r)) => {
            screen.slices.get(i).filter(|s| c <= s.mesh.columns.max(1) && r <= s.mesh.rows.max(1)).map(|s| {
                let (columns, rows) = (s.mesh.columns.max(1), s.mesh.rows.max(1));
                s.place(c as f32 / columns as f32, r as f32 / rows as f32)
            })
        }
        (Picked::Mask(i), Point::Mask(p)) => screen.masks.get(i).and_then(|m| m.points.get(p).copied()),
        (Picked::Slice(i), Point::Shape(p)) => screen.slices.get(i).and_then(|s| match &s.shape {
            output::Shape::Polygon { points, .. } => points.get(p).map(|[a, b]| s.place(*a, *b)),
            _ => None,
        }),
        _ => None,
    }
}

/// Move the picked points other than `lead` by as much as `lead` moved this frame, from where
/// they were (`before`). Corners and mask points first, then grid points by where they land (the
/// corners move them too), then polygon points, which are placed through both.
pub(crate) fn follow(screen: &mut Screen, lead: PointAt, before: &[(PointAt, [f32; 2])]) {
    let (Some((_, from)), Some(to)) = (before.iter().find(|(at, _)| *at == lead), point_in(screen, lead)) else { return };
    let by = [to[0] - from[0], to[1] - from[1]];
    if by == [0.0; 2] {
        return;
    }
    let mut rest: Vec<(PointAt, [f32; 2])> = before.iter().filter(|(at, _)| *at != lead).copied().collect();
    rest.sort_by_key(|(at, _)| match at.2 {
        Point::Mesh(..) => 1,
        Point::Shape(_) => 2,
        _ => 0,
    });
    for (at, from) in rest {
        let wanted = [from[0] + by[0], from[1] + by[1]];
        match at {
            (_, Picked::Slice(i), Point::Mesh(column, row)) => {
                let Some(now) = point_in(screen, at) else { continue };
                if let Some(slice) = screen.slices.get_mut(i) {
                    let offset = slice.mesh.point_mut(column, row);
                    *offset = [(offset[0] + wanted[0] - now[0]).clamp(-1.0, 1.0), (offset[1] + wanted[1] - now[1]).clamp(-1.0, 1.0)];
                }
            }
            _ => set_point(screen, at, wanted),
        }
    }
    // a grid or polygon point that leads moved again with the corners that followed it: back to where it was taken
    match lead {
        (_, Picked::Slice(i), Point::Mesh(column, row)) => {
            if let (Some(now), Some(slice)) = (point_in(screen, lead), screen.slices.get_mut(i)) {
                let offset = slice.mesh.point_mut(column, row);
                *offset = [(offset[0] + to[0] - now[0]).clamp(-1.0, 1.0), (offset[1] + to[1] - now[1]).clamp(-1.0, 1.0)];
            }
        }
        (_, _, Point::Shape(_)) => set_point(screen, lead, to),
        _ => {}
    }
}

/// Every point the output canvas gives `picked` a handle for: a slice's corners, grid points and
/// polygon points, a mask's points.
pub(crate) fn points_of(screen: &Screen, index: usize, picked: Picked) -> Vec<PointAt> {
    match picked {
        Picked::Slice(i) => {
            let Some(slice) = screen.slices.get(i).filter(|slice| !slice.locked) else { return Vec::new() };
            let (columns, rows) = (slice.mesh.columns.max(1), slice.mesh.rows.max(1));
            let mut points: Vec<PointAt> = (0..4).map(|c| (index, picked, Point::Corner(c))).collect();
            points.extend(
                (0..=rows)
                    .flat_map(|row| (0..=columns).map(move |column| (column, row)))
                    .filter(|(column, row)| (*column != 0 && *column != columns) || (*row != 0 && *row != rows))
                    .map(|(column, row)| (index, picked, Point::Mesh(column, row))),
            );
            if let output::Shape::Polygon { points: shape, .. } = &slice.shape {
                points.extend((0..shape.len()).map(|k| (index, picked, Point::Shape(k))));
            }
            points
        }
        Picked::Mask(i) => {
            screen.masks.get(i).map_or(Vec::new(), |mask| (0..mask.points.len()).map(|p| (index, picked, Point::Mask(p))).collect())
        }
    }
}

/// Put a picked point at `position` on its screen; a polygon point goes to the place of its slice
/// that lands there. A mesh point is an offset, not a position, and stays.
pub(crate) fn set_point(screen: &mut Screen, at: PointAt, position: [f32; 2]) {
    if let (_, Picked::Slice(i), Point::Shape(p)) = at
        && let Some(slice) = screen.slices.get_mut(i)
    {
        let st = slice.locate(position);
        if let output::Shape::Polygon { points, .. } = &mut slice.shape
            && let Some(point) = points.get_mut(p)
        {
            *point = st;
        }
        return;
    }
    if let Some(target) = point_in_mut(screen, at) {
        *target = position;
    }
}

/// The curve list of the polygon or mask a picked point belongs to.
pub(crate) fn curved_of(screen: &mut Screen, (_, picked, point): PointAt) -> Option<&mut Vec<usize>> {
    match (picked, point) {
        (Picked::Mask(i), Point::Mask(_)) => screen.masks.get_mut(i).map(|m| &mut m.curved),
        (Picked::Slice(i), Point::Shape(_)) => match &mut screen.slices.get_mut(i)?.shape {
            output::Shape::Polygon { curved, .. } => Some(curved),
            _ => None,
        },
        _ => None,
    }
}

/// Whether a picked point can go: a polygon or mask keeps at least three.
pub(crate) fn deletable(screen: &Screen, (_, picked, point): PointAt) -> bool {
    match (picked, point) {
        (Picked::Mask(i), Point::Mask(_)) => screen.masks.get(i).is_some_and(|m| m.points.len() > 3),
        (Picked::Slice(i), Point::Shape(_)) => {
            screen.slices.get(i).is_some_and(|s| matches!(&s.shape, output::Shape::Polygon { points, .. } if points.len() > 3))
        }
        _ => false,
    }
}

pub(crate) fn delete_point(screen: &mut Screen, (_, picked, point): PointAt) {
    match (picked, point) {
        (Picked::Mask(i), Point::Mask(p)) => {
            if let Some(mask) = screen.masks.get_mut(i) {
                output::remove_point(&mut mask.points, &mut mask.curved, p);
            }
        }
        (Picked::Slice(i), Point::Shape(p)) => {
            if let Some(output::Shape::Polygon { points, curved }) = screen.slices.get_mut(i).map(|s| &mut s.shape) {
                output::remove_point(points, curved, p);
            }
        }
        _ => {}
    }
}

/// A polygon slice through `points` (screen fractions): its corners the points' bounding box, its
/// shape the points within it, showing the whole composition. None for fewer than three points
/// or points with no width or height.
pub(crate) fn polygon_slice(points: &[[f32; 2]], number: usize) -> Option<Slice> {
    if points.len() < 3 {
        return None;
    }
    let (min, max) = points
        .iter()
        .fold(([f32::MAX; 2], [f32::MIN; 2]), |(min, max), p| ([min[0].min(p[0]), min[1].min(p[1])], [max[0].max(p[0]), max[1].max(p[1])]));
    let size = [max[0] - min[0], max[1] - min[1]];
    if size[0] < 1e-3 || size[1] < 1e-3 {
        return None;
    }
    let points = points.iter().map(|p| [(p[0] - min[0]) / size[0], (p[1] - min[1]) / size[1]]).collect();
    Some(Slice {
        name: format!("Slice {number}"),
        corners: [min, [max[0], min[1]], max, [min[0], max[1]]],
        shape: output::Shape::Polygon { points, curved: Vec::new() },
        ..Slice::default()
    })
}

pub(crate) fn point_position(setup: &Setup, at: PointAt) -> Option<[f32; 2]> {
    point_in(setup.screens.get(at.0)?, at)
}

/// The position of a picked point to set: a corner or a mask point (a mesh point is an offset).
pub(crate) fn point_in_mut(screen: &mut Screen, (_, picked, point): PointAt) -> Option<&mut [f32; 2]> {
    match (picked, point) {
        (Picked::Slice(i), Point::Corner(c)) => screen.slices.get_mut(i).map(|s| &mut s.corners[c]),
        (Picked::Mask(i), Point::Mask(p)) => screen.masks.get_mut(i)?.points.get_mut(p),
        _ => None,
    }
}

impl OutputEditor {
    /// The picked point: ringed, a crosshair across the canvas, its exact place and what the last
    /// nudge was; the line at the bottom left; and ↵'s field to type the position.
    pub(crate) fn readout(
        &mut self,
        ui: &mut Ui,
        painter: &Painter,
        screen: &mut Screen,
        index: usize,
        outer: Rect,
        at: impl Fn([f32; 2]) -> Pos2,
    ) {
        let Some(point_at) = self.point.filter(|(on, ..)| *on == index) else { return };
        let Some(position) = point_in(screen, point_at) else { return };
        let centre = at(position);
        painter.line_segment(
            [Pos2::new(centre.x, outer.top()), Pos2::new(centre.x, outer.bottom())],
            Stroke::new(1.0, focus().gamma_multiply(0.35)),
        );
        painter.line_segment(
            [Pos2::new(outer.left(), centre.y), Pos2::new(outer.right(), centre.y)],
            Stroke::new(1.0, focus().gamma_multiply(0.35)),
        );
        painter.circle_stroke(centre, 11.0, Stroke::new(2.0, focus()));
        let place = crate::meta::Meta::new().keyed("x", format!("{:.4}", position[0]), FG).keyed("y", format!("{:.4}", position[1]), FG);
        // the data first, the keys under it: how far the last nudge went, or that the arrows nudge
        let also = match self.points_also.len() {
            0 => String::new(),
            more => format!("+{more} points"),
        };
        let nudge = crate::meta::Meta::new().item(also, MUTE);
        let nudge = match &self.nudged {
            Some(px) => nudge.item(format!("nudged {px} px"), MUTE),
            None => nudge.key("Arrows", "nudge 1 px"),
        };
        let wide = place.width(painter).max(nudge.width(painter)) + 16.0;
        let label = Rect::from_min_size(centre + Vec2::new(16.0, 8.0), Vec2::new(wide.max(140.0), 38.0));
        painter.rect(label, 0.0, CONTROL, Stroke::new(1.0, LINE_STRONG), StrokeKind::Inside);
        place.paint(painter, label.min + Vec2::new(8.0, 10.0), Align2::LEFT_CENTER);
        nudge.paint(painter, label.min + Vec2::new(8.0, 27.0), Align2::LEFT_CENTER);
        info::over(ui, Rect::from_center_size(centre, Vec2::splat(30.0)), || info::text("out-pickedpoint"));
        let (owner, which, of) = match point_at {
            (_, Picked::Slice(i), Point::Corner(c)) => (screen.slices.get(i).map_or(String::new(), |s| s.name.clone()), c + 1, 4),
            (_, Picked::Slice(i), Point::Mesh(c, r)) => (
                screen.slices.get(i).map_or(String::new(), |s| s.name.clone()),
                r * (screen.slices[i].mesh.columns + 1) + c + 1,
                (screen.slices[i].mesh.columns + 1) * (screen.slices[i].mesh.rows + 1),
            ),
            (_, Picked::Mask(i), Point::Mask(p)) => {
                (screen.masks.get(i).map_or(String::new(), |m| m.name.clone()), p + 1, screen.masks.get(i).map_or(0, |m| m.points.len()))
            }
            (_, Picked::Slice(i), Point::Shape(p)) => (
                screen.slices.get(i).map_or(String::new(), |s| s.name.clone()),
                p + 1,
                match screen.slices.get(i).map(|s| &s.shape) {
                    Some(output::Shape::Polygon { points, .. }) => points.len(),
                    _ => 0,
                },
            ),
            _ => (String::new(), 0, 0),
        };
        painter.text(
            Pos2::new(outer.left() + 10.0, outer.bottom() - 8.0),
            Align2::LEFT_BOTTOM,
            crate::keys::os(&format!("{owner} › point {which} of {of}. Arrows nudge 1 px, ⇧ 0.1 px.")).into_owned(),
            mono(10.5),
            MUTE,
        );
        if let Some(mut typed) = self.typing_point {
            let mut done = false;
            egui::Area::new(egui::Id::unique("type position"))
                .order(egui::Order::Foreground)
                .fixed_pos(label.left_bottom() + Vec2::new(0.0, 4.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::menu(ui.style()).inner_margin(6).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            Value::new("x", &mut typed[0], -REACH..=1.0 + REACH).decimals(4).show(ui, 100.0);
                            Value::new("y", &mut typed[1], -REACH..=1.0 + REACH).decimals(4).show(ui, 100.0);
                            done = Button::new("Done").default().show(ui).clicked() || ui.input(|input| input.key_pressed(Key::Escape));
                        });
                    });
                });
            set_point(screen, point_at, typed);
            self.typing_point = (!done).then_some(typed);
        }
    }

    /// The box around several picked slices: corner squares scale them, the round handle turns them.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn selection_handles(
        &mut self,
        ui: &Ui,
        painter: &Painter,
        screen: &mut Screen,
        selection: &[usize],
        at: impl Fn([f32; 2]) -> Pos2,
        from: impl Fn(Pos2) -> [f32; 2],
        pixels: Vec2,
    ) {
        let Some([left, top, right, bottom]) = arrange::bounds(selection.iter().filter_map(|i| screen.slices.get(*i))) else { return };
        let (min, max) = (at([left, top]), at([right, bottom]));
        let frame = Rect::from_min_max(min, max).expand(8.0);
        painter.extend(Shape::dashed_line(
            &[frame.left_top(), frame.right_top(), frame.right_bottom(), frame.left_bottom(), frame.left_top()],
            Stroke::new(1.0, focus()),
            5.0,
            4.0,
        ));
        let corners = [
            (frame.left_top(), [right, bottom]),
            (frame.right_top(), [left, bottom]),
            (frame.right_bottom(), [left, top]),
            (frame.left_bottom(), [right, top]),
        ];
        for (number, (handle, pivot)) in corners.into_iter().enumerate() {
            let response =
                ui.interact(Rect::from_center_size(handle, Vec2::splat(14.0)), ui.scope_id().with(("scale handle", number)), Sense::drag());
            painter.rect_filled(Rect::from_center_size(handle, Vec2::splat(10.0)), 0.0, if response.hovered() { focus() } else { FG });
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("Scale handle {}", number + 1)));
            if let Some(p) = response.interact_pointer_pos().filter(|_| response.dragged()) {
                let (now, was) = (from(p), from(handle));
                let factor = |axis: usize| {
                    let span = was[axis] - pivot[axis];
                    if span.abs() < 1e-4 { 1.0 } else { ((now[axis] - pivot[axis]) / span).clamp(0.2, 5.0) }
                };
                arrange::scale(screen, selection, pivot, [factor(0), factor(1)]);
            }
        }
        let knob = Pos2::new(frame.center().x, frame.top() - 18.0);
        painter.line_segment([knob + Vec2::new(0.0, 5.0), Pos2::new(knob.x, frame.top())], Stroke::new(1.0, FG));
        let response = ui.interact(Rect::from_center_size(knob, Vec2::splat(14.0)), ui.scope_id().with("rotate handle"), Sense::drag());
        painter.circle_stroke(knob, 5.0, Stroke::new(1.5, if response.hovered() { focus() } else { FG }));
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Rotate handle"));
        if response.dragged()
            && let Some(p) = response.interact_pointer_pos()
        {
            let centre = frame.center();
            let angle = |q: Pos2| (q.y - centre.y).atan2(q.x - centre.x);
            let turned = angle(p) - angle(p - response.drag_delta());
            arrange::rotate(screen, selection, from(centre), turned, pixels.x / pixels.y);
        }
    }

    /// The bar under several picked slices: align, distribute, paste warp, group.
    pub(crate) fn selection_bar(&mut self, ui: &mut Ui, screen: &mut Screen, selection: &[usize], outer: Rect, locked: bool) {
        let rect = Rect::from_min_size(Pos2::new(outer.center().x - 230.0, outer.bottom() - 34.0), Vec2::new(460.0, ROW));
        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
        bar.spacing_mut().item_spacing.x = 2.0;
        bar.label(egui::RichText::new(format!("{} slices", selection.len())).font(body(11.5)).color(DIM));
        bar.add_space(6.0);
        for (how, name, text) in [
            (Align::Left, "Align left", "out-align-left"),
            (Align::Centre, "Align centre", "out-align-centre"),
            (Align::Top, "Align top", "out-align-top"),
            (Align::Distribute, "Distribute across", "out-distribute"),
        ] {
            let response = Button::new(name.split(' ').nth(1).unwrap_or(name)).show(&mut bar).hint(ui, text);
            if response.clicked() && !locked {
                arrange::align(screen, selection, how);
            }
        }
        if let Some(warp) = self.warp_clipboard.clone()
            && Button::new("Paste warp").key("⌥⌘V").show(&mut bar).clicked()
            && !locked
        {
            arrange::paste_warp(screen, selection, &warp);
        }
        if Button::new("Group").key("⌘G").show(&mut bar).clicked() && !locked {
            arrange::group(screen, selection);
        }
    }

    /// The canvas's right-click menu: the slice's under the pointer, or a point's.
    pub(crate) fn canvas_context(&mut self, canvas: &egui::Response, screen: &mut Screen, index: usize, locked: bool) {
        let target = self.canvas_menu_at;
        menu::context(canvas, |ui| match target {
            Some(Picked::Slice(i)) => {
                let lock = screen.slices.get(i).is_some_and(|s| s.locked);
                if menu::choice(ui, "Lock", "⌘L", lock)
                    && !locked
                    && let Some(slice) = screen.slices.get_mut(i)
                {
                    slice.locked = !lock;
                }
                if menu::item(ui, "Copy warp", "⌥⌘C", "Copies its corners and mesh bend.")
                    && let Some(slice) = screen.slices.get(i)
                {
                    self.warp_clipboard = Some(arrange::copy_warp(slice));
                }
                if let Some(warp) = self.warp_clipboard.clone()
                    && menu::item(ui, "Paste warp", "⌥⌘V", "Gives this slice the copied warp.")
                    && !locked
                {
                    arrange::paste_warp(screen, &[i], &warp);
                }
                if menu::item(ui, "Duplicate", "⌘D", "Copies the slice, slightly offset, on this screen.")
                    && !locked
                    && let Some(copy) = arrange::duplicate(screen, i)
                {
                    self.picked = Picked::Slice(copy);
                }
            }
            _ => match self.point.filter(|(on, ..)| *on == index) {
                Some(point_at) => {
                    self.point_menu(ui, screen, point_at, locked);
                }
                None => {
                    if menu::item(ui, "Select all", "⌘A", "Picks every slice on this screen.") {
                        self.slices_picked = (0..screen.slices.len()).collect();
                    }
                    if menu::item(ui, "Fit view", "F", "Shows the screen and every point on it.") {
                        self.view = View { screen: index, ..View::default() };
                    }
                }
            },
        });
    }

    /// The menu of a point on the output canvas: from a right-click on its handle, or on the canvas
    /// while it is the picked point.
    pub(crate) fn point_menu(&mut self, ui: &mut Ui, screen: &mut Screen, point_at: PointAt, locked: bool) {
        if menu::item(ui, "Type position…", "↵", "Type x and y as fractions of the screen, 0 to 1.") {
            self.typing_point = point_in(screen, point_at);
        }
        match (curved_of(screen, point_at), point_at.2) {
            (Some(curved), Point::Shape(p) | Point::Mask(p)) => {
                let on = curved.contains(&p);
                if menu::item(
                    ui,
                    if on { "Make corner" } else { "Make curve" },
                    "",
                    if on { "The outline turns sharply at this point." } else { "The outline bends smoothly through this point." },
                ) && !locked
                {
                    output::set_curved(curved, p, !on);
                }
            }
            _ => menu::disabled(ui, "Make curve", "", "Only polygon and mask points can be curves."),
        }
        if menu::item(ui, "Snap to nearest", "", "Jumps onto the nearest corner, edge middle or mask point of another slice.") && !locked {
            let except = match point_at.1 {
                Picked::Slice(i) => Some(i),
                Picked::Mask(_) => None,
            };
            let targets = arrange::targets(screen, except);
            if let Some(position) = point_in(screen, point_at)
                && let Some(nearest) = targets
                    .iter()
                    .min_by(|a, b| {
                        (a[0] - position[0]).hypot(a[1] - position[1]).total_cmp(&(b[0] - position[0]).hypot(b[1] - position[1]))
                    })
                    .copied()
            {
                set_point(screen, point_at, nearest);
            }
        }
        match point_at {
            (_, Picked::Slice(i), Point::Corner(c)) => {
                if menu::item(ui, "Reset point", "Double-click", "Puts the corner back where a new slice has it.") && !locked {
                    screen.slices[i].corners[c] = Slice::default().corners[c];
                }
            }
            (_, Picked::Slice(i), Point::Mesh(c, r)) => {
                if menu::item(ui, "Reset point", "Double-click", "Takes the bend out of this grid point.") && !locked {
                    *screen.slices[i].mesh.point_mut(c, r) = [0.0; 2];
                }
            }
            _ => menu::disabled(ui, "Reset point", "", "Polygon and mask points have no place to go back to."),
        }
        menu::separator(ui);
        if deletable(screen, point_at) {
            if menu::danger(ui, "Delete point", "⌫", "Removes the point; [⌘Z] brings it back.") && !locked {
                delete_point(screen, point_at);
                self.point = None;
            }
        } else {
            menu::disabled(ui, "Delete point", "⌫", "Only polygon and mask points, and each keeps at least 3.");
        }
    }

    /// One handle on the output canvas. Grabbing it, or reaching it with Tab, makes it the picked
    /// point, which the arrows nudge by `step` while no other control has keyboard focus. Returns
    /// how far it moved this frame in screen fractions, or None when it was double-clicked.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn grab(
        &mut self,
        ui: &Ui,
        painter: &Painter,
        at: PointAt,
        centre: Pos2,
        square: bool,
        per_pixel: Vec2,
        step: Vec2,
    ) -> Option<Vec2> {
        let id = ui.scope_id().with(("output point", at));
        // zoomed or scrolled out of view; one being dragged keeps its handle, or the drag is lost
        if !painter.clip_rect().contains(centre) && !ui.ctx().is_being_dragged(id) {
            return Some(Vec2::ZERO);
        }
        let response = ui.interact(Rect::from_center_size(centre, Vec2::splat(16.0)), id, Sense::click_and_drag());
        if response.drag_started() || response.clicked() || response.gained_focus() {
            let adding = ui.input(|input| input.modifiers.shift || input.modifiers.command);
            let in_set = self.point == Some(at) || self.points_also.contains(&at);
            if adding && response.clicked() && in_set {
                self.points_also.retain(|p| *p != at);
                if self.point == Some(at) {
                    self.point = self.points_also.pop();
                }
            } else if (adding || (in_set && response.drag_started())) && self.point.is_some_and(|p| p.1 == at.1) {
                // ⇧-click adds it; a drag of a picked point keeps the others: either way it leads
                self.points_also.retain(|p| *p != at);
                self.points_also.extend(self.point.filter(|p| *p != at));
                self.point = Some(at);
            } else {
                (self.point, self.points_also) = (Some(at), Vec::new());
            }
            self.nudged = None;
        }
        let picked = self.point == Some(at);
        let also = self.points_also.contains(&at);
        if response.has_focus() {
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() })
            });
        }
        // a picked point is filled violet with a white edge, so every one of several picked shows
        let chosen = picked || also;
        let hot = response.hovered() || response.dragged();
        if square {
            let square = Rect::from_center_size(centre, Vec2::splat(if chosen { 12.0 } else { 10.0 }));
            if chosen {
                painter.rect(square, 0.0, focus(), Stroke::new(1.5, FG), StrokeKind::Outside);
            } else {
                painter.rect_filled(square, 0.0, FG);
                if hot {
                    painter.rect_stroke(square, 0.0, Stroke::new(1.5, focus()), StrokeKind::Outside);
                }
            }
        } else if chosen {
            painter.circle(centre, 6.0, focus(), Stroke::new(1.5, FG));
        } else {
            painter.circle_filled(centre, 4.5, if hot { focus() } else { FG });
        }
        reachable(ui, &response, || {
            WidgetInfo::labeled(
                Role::Button,
                true,
                match at.2 {
                    Point::Corner(corner) => format!("Corner {}", corner + 1),
                    Point::Mesh(column, row) => format!("Grid point {}, {}", column + 1, row + 1),
                    Point::Mask(point) => format!("Mask point {}", point + 1),
                    Point::Shape(point) => format!("Shape point {}", point + 1),
                },
            )
        });
        response.clone().hint(ui, "out-point");
        if response.secondary_clicked() {
            (self.point, self.canvas_menu_at) = (Some(at), None);
        }
        // the handle takes the right-click from the canvas under it, so it carries the point's menu
        self.handles.push((at, response.clone()));
        if response.double_clicked() {
            return None;
        }
        // where the pointer is, at the offset it grabbed the point by, rather than this frame's
        // movement added on: a snap or the reach clamp would otherwise keep what they took for the
        // rest of the drag, and a point on a snap target (a default slice's corners are on the
        // screen's) never got away while each frame moved it less than the snap distance, which a
        // steady mouse on Windows does (user, 2026-11-14)
        let grabbed = id.with("grabbed at");
        if response.drag_started()
            && let Some(origin) = ui.input(|input| input.pointer.press_origin())
        {
            ui.data_mut(|data| data.insert_temp(grabbed, centre - origin));
        }
        let mut by = match (response.dragged(), response.interact_pointer_pos(), ui.data(|data| data.get_temp::<Vec2>(grabbed))) {
            (true, Some(pointer), Some(offset)) => {
                // held inside the canvas, so it stays in sight; past the edge the view scrolls instead
                let inside = painter.clip_rect().shrink(2.0);
                let wanted = pointer + offset;
                let kept = wanted.clamp(inside.min, inside.max);
                self.edge_push = pointer - pointer.clamp(inside.min, inside.max);
                (kept - centre) * per_pixel
            }
            _ => response.drag_delta() * per_pixel,
        };
        let focus = ui.memory(|memory| memory.focused());
        if picked && (focus.is_none() || focus == Some(id)) {
            let arrows = ui.input(|input| {
                let arrow = |key| if input.key_pressed(key) { 1.0 } else { 0.0 };
                Vec2::new(arrow(Key::ArrowRight) - arrow(Key::ArrowLeft), arrow(Key::ArrowDown) - arrow(Key::ArrowUp))
            });
            if arrows != Vec2::ZERO {
                self.nudged = Some(if ui.input(|input| input.modifiers.shift) { "0.1".into() } else { "1".into() });
                by += arrows * step;
            }
        }
        if picked && by != Vec2::ZERO {
            self.leading = Some(at);
        }
        Some(by)
    }
}
