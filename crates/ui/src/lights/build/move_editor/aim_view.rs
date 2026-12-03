//! A move's focus view (board Move): the AIM strip (whose path the field shows, and its aim at the picked
//! point), the pan/tilt field between its rulers in degrees, the light's limits hatched, the path through
//! the points dashed (a glide the head can't make in time orange), the points as marks, and over the field
//! Play, Group and Length. A drag aims the picked point as a draft (`position.rs`): the head follows it at
//! once and the preset changes only by Update or Store as point… in the Focused sheet.
use super::*;

/// The rulers: tilt's left of the field, pan's under it.
const TILT_RULER: f32 = 36.0;
const PAN_RULER: f32 = 22.0;
/// A point's mark on the field.
const MARK: f32 = 22.0;
/// The lengths the Length picker offers, in beats.
const LENGTHS: [f32; 7] = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0];

/// Light `light`'s aim in position preset `preset`.
pub(super) fn aim_in(rig: &Rig, preset: u32, light: u32) -> Option<[f32; 2]> {
    match rig.preset(preset).map(|p| &p.look) {
        Some(Look::Position { aims, .. }) => aims.iter().find(|a| a.light == light).map(|a| [a.pan, a.tilt]),
        _ => None,
    }
}

/// A light's pan and tilt ranges in degrees (the generic mover's where its definition is silent).
pub(super) fn ranges(rig: &Rig, light: u32) -> (f32, f32) {
    rig.light(light)
        .and_then(|i| rig.mode_of(&rig.fixtures[i]))
        .map_or((540.0, 270.0), |(d, _)| (d.pan_degrees.unwrap_or(540.0), d.tilt_degrees.unwrap_or(270.0)))
}

/// The part of the heads' range the field shows for `light` ([pan from, to, tilt from, to], 0..1): its points
/// and path, padded by a sixth, at least 90° of pan and 45° of tilt, inside the whole range.
fn fitted(rig: &Rig, movement: &output::Move, light: u32) -> [f32; 4] {
    let (pan_range, tilt_range) = ranges(rig, light);
    let mut seen: Vec<[f32; 2]> = movement.points.iter().filter_map(|p| aim_in(rig, p.preset, light)).collect();
    if let Some(index) = rig.light(light) {
        seen.extend((0..32).filter_map(|k| {
            let t = movement.length() * k as f32 / 32.0;
            output::move_aims(rig, movement, t, 1.0).into_iter().find(|(_, i, _)| *i == index).map(|(_, _, a)| a)
        }));
    }
    if seen.is_empty() {
        return [0.0, 1.0, 0.0, 1.0];
    }
    let span = |axis: usize, least: f32| {
        let (low, high) = seen.iter().fold((f32::MAX, f32::MIN), |(l, h), a| (l.min(a[axis]), h.max(a[axis])));
        let pad = ((high - low) / 6.0).max(least / 2.0 - (high - low) / 2.0).max(0.0);
        let (low, high) = (low - pad, high + pad);
        // pushed back inside the range where it ran over one end
        let shift = (-low).max(0.0) - (high - 1.0).max(0.0);
        [(low + shift).max(0.0), (high + shift).min(1.0)]
    };
    let [p0, p1] = span(0, 90.0 / pan_range);
    let [t0, t1] = span(1, 45.0 / tilt_range);
    [p0, p1, t0, t1]
}

/// What a fitted view was fitted to: the move, its shape, its points, its group and the light shown. A
/// change of any fits the field again; a drag or a new Reach doesn't (Fit does).
fn view_key(movement: &output::Move, shown: u32) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (movement.id, movement.shape.name(), movement.group, shown).hash(&mut hasher);
    movement.points.iter().for_each(|p| p.preset.hash(&mut hasher));
    hasher.finish()
}

/// The ruler's step in degrees: the smallest of 15, 30, 45, 90, 180 that gives at most six lines.
fn step(span_degrees: f32) -> f32 {
    [15.0, 30.0, 45.0, 90.0, 180.0].into_iter().find(|s| span_degrees / s <= 6.0).unwrap_or(360.0)
}

/// Degrees as a ruler writes them, with a true minus.
pub(super) fn written(degrees: f32) -> String {
    let rounded = degrees.round();
    if rounded < 0.0 { format!("−{:.0}°", -rounded) } else { format!("{rounded:.0}°") }
}

/// The light hatched over the parts of `area` it can't reach (board Move: red stripes, faint).
fn hatch(painter: &egui::Painter, area: Rect) {
    if area.width() <= 0.5 || area.height() <= 0.5 {
        return;
    }
    let painter = painter.with_clip_rect(area);
    let stroke = Stroke::new(4.0, RED.gamma_multiply(0.12));
    let mut x = area.left() - area.height();
    while x < area.right() {
        painter.line_segment([Pos2::new(x, area.bottom()), Pos2::new(x + area.height(), area.top())], stroke);
        x += 9.0;
    }
}

/// What the controls over the field asked for, done once the field is drawn.
#[derive(Default)]
pub(super) struct FieldAsks {
    pub plays_on: Option<PlaysOn>,
    pub length: Option<f32>,
}

impl Rigging {
    /// The AIM strip: the shown light as a chip with its name, the others by their place in the group
    /// (orange where they lack an aim for the picked point), All; at the right the path's key and the shown
    /// light's aim at the picked point.
    pub(super) fn move_aim_strip(&mut self, ui: &mut Ui, rig: &Rig, movers: &[u32], missing: &[u32], readout: &str) {
        let (strip, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
        let painter = ui.painter().clone();
        painter.rect_filled(strip, 0.0, PANEL);
        painter.hline(strip.x_range(), strip.bottom() - 0.5, Stroke::new(1.0, LINE));
        let title = painter.layout_job(crate::widgets::caps_job("Aim"));
        let mut x = strip.left() + 10.0;
        painter.galley(Pos2::new(x, strip.center().y - title.size().y / 2.0), title.clone(), MUTE);
        x += title.size().x + 8.0;
        let mut chips: Vec<(Option<u32>, String)> = movers
            .iter()
            .enumerate()
            .map(|(n, l)| {
                let name = rig.light(*l).map_or(String::new(), |i| rig.fixtures[i].name.clone());
                (Some(*l), if self.building.aim_light == Some(*l) { name } else { (n + 1).to_string() })
            })
            .collect();
        chips.push((None, format!("All {}", movers.len())));
        for (n, (light, text)) in chips.iter().enumerate() {
            let picked = self.building.aim_light == *light;
            let dot = picked && light.is_some();
            let width = painter.layout_no_wrap(text.clone(), body(TYPE_NOTE), FG).size().x + 18.0 + if dot { 12.0 } else { 0.0 };
            let chip = Rect::from_min_size(Pos2::new(x, strip.center().y - 10.0), Vec2::new(width, 20.0));
            let response = ui.interact(chip, ui.scope_id().with(("aim chip", n)), Sense::click()).hint(ui, "desk-move-light");
            painter.rect_filled(
                chip,
                0.0,
                if picked {
                    RAISED
                } else if response.hovered() {
                    CONTROL
                } else {
                    WELL
                },
            );
            if picked {
                crate::widgets::picked_tab(&painter, chip);
            }
            let mut at = chip.left() + 9.0;
            if dot {
                painter.circle_filled(Pos2::new(at + 3.0, chip.center().y), 3.0, LIGHT_MOVER);
                at += 12.0;
            }
            let colour = if picked {
                FG
            } else if light.is_some_and(|l| missing.contains(&l)) {
                ORANGE
            } else {
                MUTE
            };
            painter.text(Pos2::new(at, chip.center().y), Align2::LEFT_CENTER, text, body(TYPE_NOTE), colour);
            reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, picked, text));
            if response.clicked() {
                self.building.aim_light = *light;
            }
            x += width;
        }
        // the key to the dashed path, then the aim
        let right = strip.right() - 10.0;
        let aim = painter.text(Pos2::new(right, strip.center().y), Align2::RIGHT_CENTER, readout, mono(11.0), focus());
        let words = painter.text(Pos2::new(aim.left() - 10.0, strip.center().y), Align2::RIGHT_CENTER, "its path", body(TYPE_NOTE), MUTE);
        let y = strip.center().y;
        painter.extend(egui::Shape::dashed_line(
            &[Pos2::new(words.left() - 20.0, y), Pos2::new(words.left() - 6.0, y)],
            Stroke::new(1.5, focus()),
            3.0,
            2.0,
        ));
    }

    /// The field between its rulers, and the controls over it.
    pub(super) fn move_field(&mut self, ui: &mut Ui, rig: &mut Rig, movement: &output::Move, movers: &[u32], late: &[Late]) -> FieldAsks {
        let area = ui.available_rect_before_wrap();
        let shown = self.building.aim_light.or(movers.first().copied()).unwrap_or(0);
        let (pan_range, tilt_range) = ranges(rig, shown);
        let key = view_key(movement, shown);
        let view = match self.building.move_view {
            Some((fitted_to, view)) if fitted_to == key => view,
            _ => fitted(rig, movement, shown),
        };
        self.building.move_view = Some((key, view));
        let painter = ui.painter_at(area);
        let tilt_ruler = Rect::from_min_max(area.min, Pos2::new(area.left() + TILT_RULER, area.bottom()));
        let pan_ruler = Rect::from_min_max(Pos2::new(area.left() + TILT_RULER, area.bottom() - PAN_RULER), area.max);
        let field = Rect::from_min_max(Pos2::new(tilt_ruler.right() + 1.0, area.top()), Pos2::new(area.right(), pan_ruler.top() - 1.0));
        painter.rect_filled(tilt_ruler, 0.0, PANEL);
        painter.rect_filled(pan_ruler, 0.0, PANEL);
        painter.vline(tilt_ruler.right() + 0.5, area.y_range(), Stroke::new(1.0, LINE));
        painter.hline(pan_ruler.x_range(), pan_ruler.top() - 0.5, Stroke::new(1.0, LINE));
        painter.rect_filled(field, 0.0, WELL);
        let at = |aim: [f32; 2]| {
            Pos2::new(
                field.left() + (aim[0] - view[0]) / (view[1] - view[0]).max(1e-4) * field.width(),
                field.bottom() - (aim[1] - view[2]) / (view[3] - view[2]).max(1e-4) * field.height(),
            )
        };
        let deg = |v: f32, range: f32| (v - 0.5) * range;
        // the rulers: a line through the field and a tick and label in the ruler, 0° a little stronger
        let pan_step = step(deg(view[1], pan_range) - deg(view[0], pan_range));
        let (from, to) = ((deg(view[0], pan_range) / pan_step).ceil() as i32, (deg(view[1], pan_range) / pan_step).floor() as i32);
        for k in from..=to {
            let degrees = k as f32 * pan_step;
            let x = at([0.5 + degrees / pan_range, view[2]]).x;
            painter.vline(x, field.y_range(), Stroke::new(1.0, if k == 0 { LINE } else { LINE_FAINT }));
            painter.vline(x, pan_ruler.top()..=pan_ruler.top() + 6.0, Stroke::new(1.0, LINE_STRONG));
            painter.text(Pos2::new(x, pan_ruler.bottom() - 4.0), Align2::CENTER_BOTTOM, written(degrees), mono(TYPE_TAG), MUTE);
        }
        let tilt_step = step(deg(view[3], tilt_range) - deg(view[2], tilt_range));
        let (from, to) = ((deg(view[2], tilt_range) / tilt_step).ceil() as i32, (deg(view[3], tilt_range) / tilt_step).floor() as i32);
        for k in from..=to {
            let degrees = k as f32 * tilt_step;
            let y = at([view[0], 0.5 + degrees / tilt_range]).y;
            painter.hline(field.x_range(), y, Stroke::new(1.0, LINE_FAINT));
            painter.hline(tilt_ruler.right() - 6.0..=tilt_ruler.right(), y, Stroke::new(1.0, LINE_STRONG));
            painter.text(Pos2::new(tilt_ruler.right() - 8.0, y), Align2::RIGHT_CENTER, written(degrees), mono(TYPE_TAG), MUTE);
        }
        // where the shown light can't go
        if let Some(fixture) = rig.light(shown).map(|i| &rig.fixtures[i]) {
            let (low, high) = (at([fixture.pan_limits[0], fixture.tilt_limits[0]]), at([fixture.pan_limits[1], fixture.tilt_limits[1]]));
            let parts = [
                Rect::from_min_max(field.min, Pos2::new(low.x.min(field.right()), field.bottom())),
                Rect::from_min_max(Pos2::new(high.x.max(field.left()), field.top()), field.max),
                Rect::from_min_max(Pos2::new(field.left(), low.y.max(field.top())), field.max),
                Rect::from_min_max(field.min, Pos2::new(field.right(), high.y.min(field.bottom()))),
            ];
            let mut first = None;
            for part in parts.iter().filter(|p| p.width() > 0.5 && p.height() > 0.5) {
                hatch(&painter, *part);
                first = first.or(Some(*part));
            }
            if let Some(part) = first {
                painter.text(part.left_bottom() + Vec2::new(7.0, -7.0), Align2::LEFT_BOTTOM, "limit", body(TYPE_NOTE), ORANGE);
            }
        }
        painter.text(field.left_top() + Vec2::new(7.0, 7.0), Align2::LEFT_TOP, "Tilt", body(TYPE_NOTE), MUTE);
        painter.text(field.right_bottom() - Vec2::new(8.0, 7.0), Align2::RIGHT_BOTTOM, "Pan", body(TYPE_NOTE), MUTE);
        let field_painter = painter.with_clip_rect(field);
        // the path: through the points in order, or the shape's, sampled round the loop
        let picked_preset = movement.points.get(self.building.point).map(|p| p.preset);
        let draft_or = |j: usize, preset: u32| {
            let stored: Vec<output::Aim> = match rig.preset(preset).map(|p| &p.look) {
                Some(Look::Position { aims, .. }) => aims.clone(),
                _ => Vec::new(),
            };
            if j == self.building.point { self.aim_now(&stored, shown) } else { aim_in(rig, preset, shown) }
        };
        let aims: Vec<Option<[f32; 2]>> = movement.points.iter().enumerate().map(|(j, p)| draft_or(j, p.preset)).collect();
        let dashed =
            |points: &[Pos2], colour: Color32| field_painter.extend(egui::Shape::dashed_line(points, Stroke::new(1.5, colour), 5.0, 5.0));
        if movement.shape == MoveShape::Own {
            for j in 0..aims.len() {
                let next = (j + 1) % aims.len();
                if let (Some(a), Some(b)) = (aims[j], aims[next]) {
                    let slow = late.iter().any(|l| l.light == shown && l.point == next);
                    dashed(&[at(a), at(b)], if slow { ORANGE } else { focus() });
                }
            }
        } else if let Some(index) = rig.light(shown) {
            let path: Vec<Pos2> = (0..=64)
                .filter_map(|k| {
                    let t = movement.length() * k as f32 / 64.0;
                    output::move_aims(rig, movement, t, 1.0).into_iter().find(|(_, i, _)| *i == index).map(|(_, _, a)| at(a))
                })
                .collect();
            dashed(&path, focus());
        }
        if let Some(now) = self.move_playhead(movement)
            && let Some(index) = rig.light(shown)
            && let Some((_, _, aim)) = output::move_aims(rig, movement, now, 1.0).into_iter().find(|(_, i, _)| *i == index)
        {
            field_painter.circle_stroke(at(aim), 16.0, Stroke::new(2.0, focus()));
        }
        // the marks: every point of an Own move, a shape's centre
        let marked = if movement.shape == MoveShape::Own { aims.len() } else { aims.len().min(1) };
        for (j, aim) in aims.iter().enumerate().take(marked) {
            let Some(aim) = aim else { continue };
            let p = at(*aim);
            let picked = j == self.building.point;
            let slow = late.iter().any(|l| l.light == shown && l.point == j);
            let mark = Rect::from_center_size(p, Vec2::splat(MARK));
            let (ground, edge, text) = if picked {
                (focus(), None, GROUND)
            } else if slow {
                (ARMED, Some(ORANGE), ORANGE)
            } else {
                (RAISED, Some(focus()), FG)
            };
            field_painter.rect_filled(mark, 0.0, ground);
            if let Some(edge) = edge {
                field_painter.rect_stroke(mark, 0.0, Stroke::new(1.0, edge), StrokeKind::Inside);
            }
            field_painter.text(p, Align2::CENTER_CENTER, (j + 1).to_string(), mono(11.0), text);
            let name = movement.points.get(j).and_then(|pt| rig.preset(pt.preset)).map_or(String::new(), |p| p.name.clone());
            // right of the mark, or left of it where the field ends first
            let colour = if slow { ORANGE } else { FG };
            let width = field_painter.layout_no_wrap(name.clone(), body(TYPE_TEXT), colour).size().x;
            let (x, align) =
                if p.x + 20.0 + width > field.right() - 4.0 { (-20.0, Align2::RIGHT_CENTER) } else { (20.0, Align2::LEFT_CENTER) };
            field_painter.text(p + Vec2::new(x, 0.0), align, name, body(TYPE_TEXT), colour);
        }
        // a click picks a point; a drag aims the picked point (All: every light by the same move) as a draft
        let response = ui.interact(field, ui.scope_id().with("move field"), Sense::click_and_drag()).hint(ui, "desk-move-field");
        if response.clicked()
            && let Some(p) = response.interact_pointer_pos()
            && let Some(j) = aims.iter().take(marked).position(|a| a.is_some_and(|a| at(a).distance(p) < MARK / 2.0 + 2.0))
        {
            self.building.point = j;
        }
        if response.dragged()
            && let Some(preset) = picked_preset
        {
            let scale = if self.building.fine || ui.input(|i| i.modifiers.shift) { 0.1 } else { 1.0 };
            let delta = response.drag_delta() * scale;
            let by = [delta.x / field.width() * (view[1] - view[0]), -delta.y / field.height() * (view[3] - view[2])];
            let stored: Vec<output::Aim> = match rig.preset(preset).map(|p| &p.look) {
                Some(Look::Position { aims, .. }) => aims.clone(),
                _ => Vec::new(),
            };
            let moved: Vec<u32> = self.building.aim_light.map_or_else(|| movers.to_vec(), |l| vec![l]);
            for light in moved {
                let from = self.aim_now(&stored, light).unwrap_or([0.5, 0.5]);
                self.aim_draft(rig, light, [from[0] + by[0], from[1] + by[1]]);
            }
        }
        self.field_controls(ui, rig, movement, field)
    }

    /// Play, Group and Length over the field's bottom left (board Move).
    fn field_controls(&mut self, ui: &mut Ui, rig: &Rig, movement: &output::Move, field: Rect) -> FieldAsks {
        let groups: Vec<(u32, String)> =
            groups_with(rig, moves_head).into_iter().filter_map(|g| rig.group(g).map(|x| (g, x.name.clone()))).collect();
        let row = Rect::from_min_size(Pos2::new(field.left() + 8.0, field.bottom() - 8.0 - ROW), Vec2::new(field.width() - 16.0, ROW));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)));
        child.spacing_mut().item_spacing.x = 4.0;
        let mut asks = FieldAsks::default();
        // Play is Send while building, where the move is watched (A21)
        let (play, response) = child.allocate_exact_size(Vec2::splat(ROW), Sense::click());
        let sending = self.building.send;
        child.painter().rect_filled(
            play,
            0.0,
            if sending {
                on()
            } else if response.hovered() {
                RAISED
            } else {
                CONTROL
            },
        );
        crate::icons::Icon::Play.paint(child.painter(), Rect::from_center_size(play.center(), Vec2::new(8.0, 10.0)), FG);
        reachable(&child, &response, || WidgetInfo::selected(Role::Button, true, sending, "Play"));
        if response.hint(&child, "desk-play").clicked() {
            self.building.send = !sending;
        }
        asks.plays_on = plays_on_picker(&mut child, "Group", &groups, movement.group, 180.0, self.picked.len());
        let length = movement.length();
        crate::widgets::picker(&mut child, "Length", &length_words(length), 124.0, |ui| {
            for beats in LENGTHS {
                if crate::menu::choice(ui, &length_words(beats), "", (beats - length).abs() < 1e-3) {
                    asks.length = Some(beats);
                }
            }
        })
        .hint(&child, "desk-move-length");
        asks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rulers_step_so_a_few_lines_show() {
        assert_eq!(step(90.0), 15.0);
        assert_eq!(step(270.0), 45.0);
        assert_eq!(step(540.0), 90.0);
        assert_eq!(written(-45.0), "−45°");
        assert_eq!(written(0.0), "0°");
    }
}
