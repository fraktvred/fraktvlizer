//! A move's timeline under its focus view (board Move): the strip (Snap, Add point at playhead, where the
//! playhead is), the ruler over one loop with the loop's brace, the points as keys with their holds and
//! glides (a glide too fast for a head orange, marked late), the shown light's Pan and Tilt as curves, and
//! a row per light with its points as it plays them, later by the spread. A key drags along the loop,
//! snapped; the playhead is where the move plays now.
use super::timing::{key_moved, point_added_at, starts};
use super::*;

/// The labels' column at the left.
const LABELS: f32 = 120.0;
/// Rows from the top of the timeline under its strip: the ruler, the keys' lane (keys on `KEY_Y`), Pan,
/// Tilt, the Lights heading, then a light every `LIGHT_ROW` from `LIGHTS_FROM`.
const RULER: f32 = 26.0;
const KEYS_END: f32 = 66.0;
const KEY_Y: f32 = 54.0;
const PAN: (f32, f32) = (67.0, 114.0);
const TILT: (f32, f32) = (115.0, 162.0);
const LIGHTS_HEAD: f32 = 164.0;
const LIGHTS_FROM: f32 = 188.0;
const LIGHT_ROW: f32 = 15.0;
/// What Snap offers, in beats (0: free).
const SNAPS: [(f32, &str); 5] = [(0.0, "Off"), (0.25, "¼ beat"), (0.5, "½ beat"), (1.0, "1 beat"), (4.0, "1 bar")];

/// A beat count as the ruler and readout write it: bar.beat.sixteenth, from 1.
fn bar_beat(t: f32) -> String {
    let per_bar = engine::beats_per_bar() as f32;
    let (bar, beat, sixteenth) = ((t / per_bar).floor() + 1.0, (t % per_bar).floor() + 1.0, (t.fract() * 4.0).floor() + 1.0);
    format!("{bar:.0}.{beat:.0}.{sixteenth:.0}")
}

/// A diamond round `at`.
fn diamond(at: Pos2, r: f32) -> Vec<Pos2> {
    vec![at + Vec2::new(0.0, -r), at + Vec2::new(r, 0.0), at + Vec2::new(0.0, r), at + Vec2::new(-r, 0.0)]
}

impl Rigging {
    pub(super) fn move_timeline(&mut self, ui: &mut Ui, rig: &mut Rig, movement: &output::Move, movers: &[u32], late: &[Late]) {
        let now = self.move_playhead(movement);
        let own = movement.shape == MoveShape::Own;
        self.timeline_strip(ui, rig, movement, movers, now);
        let area = ui.available_rect_before_wrap();
        let painter = ui.painter_at(area);
        let at_y = |y: f32| area.top() + y;
        let labels = Rect::from_min_max(area.min, Pos2::new(area.left() + LABELS, area.bottom()));
        let ruler = Rect::from_min_max(Pos2::new(labels.right() + 1.0, area.top()), Pos2::new(area.right(), at_y(RULER)));
        let track = Rect::from_min_max(Pos2::new(ruler.left(), ruler.bottom() + 1.0), area.max);
        painter.rect_filled(labels, 0.0, PANEL);
        painter.vline(labels.right() + 0.5, area.y_range(), Stroke::new(1.0, LINE));
        painter.rect_filled(ruler, 0.0, PANEL);
        painter.hline(ruler.x_range(), ruler.bottom() + 0.5, Stroke::new(1.0, LINE));
        painter.rect_filled(track, 0.0, WELL);
        let length = movement.length().max(0.25);
        let span = track.width() - 20.0;
        let x = |t: f32| track.left() + 10.0 + t / length * span;
        let time_at = |px: f32| ((px - track.left() - 10.0) / span * length).clamp(0.0, length);
        // the loop's brace, then ticks every quarter beat where there is room, labels on beats and bars
        painter.rect_filled(
            Rect::from_x_y_ranges(x(0.0)..=x(length), ruler.top() + 2.0..=ruler.top() + 6.0),
            0.0,
            focus().gamma_multiply(0.45),
        );
        let per_bar = engine::beats_per_bar() as usize;
        let beat_width = span / length;
        for q in 0..=(length * 4.0).round() as usize {
            let t = q as f32 / 4.0;
            let (bar, on_beat) = (q % (4 * per_bar) == 0, q % 4 == 0);
            if !on_beat && beat_width < 16.0 {
                continue;
            }
            let (top, colour) = if bar {
                (ruler.top(), LINE_STRONG)
            } else if on_beat {
                (ruler.bottom() - 11.0, LINE_STRONG)
            } else {
                (ruler.bottom() - 5.0, LINE)
            };
            painter.vline(x(t), top..=ruler.bottom(), Stroke::new(1.0, colour));
            if on_beat && t < length {
                painter.vline(x(t), track.y_range(), Stroke::new(1.0, if bar { LINE } else { LINE_FAINT }));
                let beat = q / 4;
                if bar {
                    let label = (beat / per_bar + 1).to_string();
                    painter.text(Pos2::new(x(t) + 5.0, ruler.top() + 9.0), Align2::LEFT_TOP, label, semibold(TYPE_TEXT), FG);
                } else if beat_width >= 30.0 {
                    let label = format!("{}.{}", beat / per_bar + 1, beat % per_bar + 1);
                    painter.text(Pos2::new(x(t) + 4.0, ruler.top() + 10.0), Align2::LEFT_TOP, label, mono(TYPE_TAG), MUTE);
                }
            }
        }
        for y in [KEYS_END, PAN.1, TILT.1] {
            painter.hline(track.x_range(), at_y(y), Stroke::new(1.0, LINE_FAINT));
        }
        // the labels
        let left = labels.left() + 10.0;
        let right = labels.right() - 10.0;
        let shown = self.building.aim_light.or(movers.first().copied()).unwrap_or(0);
        let place = movers.iter().position(|l| *l == shown).map_or(1, |n| n + 1);
        painter.text(Pos2::new(left, at_y((RULER + KEYS_END) / 2.0)), Align2::LEFT_CENTER, "Points", medium(TYPE_GROUP), DIM);
        painter.text(
            Pos2::new(right, at_y((RULER + KEYS_END) / 2.0)),
            Align2::RIGHT_CENTER,
            movement.points.len().to_string(),
            mono(TYPE_TAG),
            MUTE,
        );
        // the shown light's pan and tilt over the loop, at the playhead (else the picked key) in the labels
        let index = rig.light(shown);
        let aim_at =
            |t: f32| index.and_then(|i| output::move_aims(rig, movement, t, 1.0).into_iter().find(|(_, j, _)| *j == i).map(|(.., a)| a));
        let samples: Vec<(f32, [f32; 2])> =
            (0..=96).filter_map(|k| aim_at(length * k as f32 / 96.0).map(|a| (length * k as f32 / 96.0, a))).collect();
        let keys = if own { starts(&movement.points) } else { Vec::new() };
        let read_at = now.or(keys.get(self.building.point).copied()).unwrap_or(0.0);
        let (pan_range, tilt_range) = aim_view::ranges(rig, shown);
        for (axis, (top, bottom), name, range) in [(0, PAN, "Pan", pan_range), (1, TILT, "Tilt", tilt_range)] {
            let lane = Rect::from_x_y_ranges(track.x_range(), at_y(top)..=at_y(bottom));
            let y_mid = lane.center().y;
            let words = painter.text(Pos2::new(left, y_mid), Align2::LEFT_CENTER, name, body(TYPE_TEXT), DIM);
            painter.text(Pos2::new(words.right() + 4.0, y_mid), Align2::LEFT_CENTER, place.to_string(), body(TYPE_NOTE), MUTE);
            if let Some(aim) = aim_at(read_at) {
                let degrees = ((aim[axis] - 0.5) * range).round();
                let text = if degrees < 0.0 { format!("−{:.0}°", -degrees) } else { format!("{degrees:.0}°") };
                painter.text(Pos2::new(right, y_mid), Align2::RIGHT_CENTER, text, mono(11.0), focus());
            }
            if samples.is_empty() {
                continue;
            }
            // the lane fits the curve, at least 20° high
            let (low, high) = samples.iter().fold((f32::MAX, f32::MIN), |(l, h), (_, a)| (l.min(a[axis]), h.max(a[axis])));
            let least = 20.0 / range;
            let pad = ((least - (high - low)) / 2.0).max(0.0);
            let (low, high) = (low - pad, high + pad);
            let y = |v: f32| lane.bottom() - 6.0 - (v - low) / (high - low).max(1e-4) * (lane.height() - 12.0);
            let line: Vec<Pos2> = samples.iter().map(|(t, a)| Pos2::new(x(*t), y(a[axis]))).collect();
            painter.add(egui::Shape::line(line, Stroke::new(1.5, focus())));
            for t in &keys {
                if let Some(a) = aim_at(*t) {
                    painter.circle(Pos2::new(x(*t), y(a[axis])), 3.0, FG, Stroke::new(1.0, WELL));
                }
            }
        }
        // the keys: a hold bar, the glide on to the next, the key and its name
        let key_y = at_y(KEY_Y);
        for (j, point) in movement.points.iter().enumerate().filter(|_| own) {
            let (h0, h1, g1) = (x(keys[j]), x(keys[j] + point.hold_beats), x(keys[j] + point.hold_beats + point.glide_beats));
            let picked = j == self.building.point;
            let slow_into = late.iter().any(|l| l.point == j);
            let slow_out = late.iter().any(|l| l.point == (j + 1) % movement.points.len());
            let hold = if picked { focus().gamma_multiply(0.45) } else { FILL_ACTIVE };
            if h1 > h0 + 7.0 {
                painter.line_segment([Pos2::new(h0 + 7.0, key_y), Pos2::new(h1, key_y)], Stroke::new(5.0, hold));
            }
            if g1 - 7.0 > h1 {
                painter.line_segment(
                    [Pos2::new(h1, key_y), Pos2::new(g1 - 7.0, key_y)],
                    Stroke::new(1.5, if slow_out { ORANGE } else { focus() }),
                );
            }
            if slow_out {
                // on the glide where it has room, else the warning alone above it
                let mid = Pos2::new((h1 + g1) / 2.0, key_y);
                if g1 - h1 >= 52.0 {
                    let tag = Rect::from_center_size(mid, Vec2::new(38.0, 12.0));
                    painter.rect_filled(tag, 0.0, WELL);
                    let icon = Rect::from_center_size(Pos2::new(tag.left() + 6.0, mid.y), Vec2::splat(10.0));
                    crate::icons::Icon::Warn.paint(&painter, icon, ORANGE);
                    painter.text(Pos2::new(tag.left() + 14.0, mid.y), Align2::LEFT_CENTER, "late", mono(TYPE_TAG), ORANGE);
                } else {
                    crate::icons::Icon::Warn.paint(&painter, Rect::from_center_size(mid - Vec2::new(0.0, 11.0), Vec2::splat(10.0)), ORANGE);
                }
            }
            let (fill, edge) = if picked {
                (focus(), focus())
            } else if slow_into {
                (ARMED, ORANGE)
            } else {
                (RAISED, DIM)
            };
            painter.add(egui::Shape::convex_polygon(diamond(Pos2::new(h0, key_y), 6.0), fill, Stroke::new(1.3, edge)));
            let name = rig.preset(point.preset).map_or(String::new(), |p| p.name.clone());
            let colour = if picked {
                FG
            } else if slow_into {
                ORANGE
            } else {
                DIM
            };
            painter.text(Pos2::new(h0 + 10.0, at_y(31.0)), Align2::LEFT_TOP, format!("{}  {name}", j + 1), body(TYPE_NOTE), colour);
        }
        if !own {
            let words = format!("{} turns round its centre: no keys of its own.", movement.shape.name());
            painter.text(Pos2::new(track.left() + 10.0, key_y - 8.0), Align2::LEFT_CENTER, words, body(TYPE_NOTE), MUTE);
        }
        self.timeline_lights(ui, &painter, rig, movement, movers, late, (area, labels), &x);
        if let Some(t) = now {
            painter.vline(x(t), track.y_range(), Stroke::new(1.0, focus()));
            let p = x(t);
            let handle = vec![
                Pos2::new(p - 5.5, ruler.bottom() - 9.0),
                Pos2::new(p + 5.5, ruler.bottom() - 9.0),
                Pos2::new(p + 5.5, ruler.bottom() - 6.0),
                Pos2::new(p, ruler.bottom()),
                Pos2::new(p - 5.5, ruler.bottom() - 6.0),
            ];
            painter.add(egui::Shape::convex_polygon(handle, focus(), Stroke::NONE));
        }
        // a key clicked is picked; a key dragged (not the first, which starts the loop) moves along the loop
        let response = ui.interact(track, ui.scope_id().with("move timeline"), Sense::click_and_drag()).hint(ui, "desk-timeline");
        let key_under = |p: Pos2| keys.iter().position(|t| (x(*t) - p.x).abs() < 8.0 && (p.y - key_y).abs() < 10.0);
        if response.clicked()
            && let Some(j) = response.interact_pointer_pos().and_then(key_under)
        {
            self.building.point = j;
        }
        if response.drag_started()
            && let Some(j) = response.interact_pointer_pos().and_then(key_under)
        {
            self.building.point = j;
            self.building.key_drag = (j > 0).then(|| (j, movement.points.clone()));
        }
        if let Some((j, before)) = &self.building.key_drag
            && let Some(p) = response.interact_pointer_pos().filter(|_| response.dragged())
            && let Some(m) = rig.moves.iter_mut().find(|m| m.id == movement.id)
        {
            m.points = key_moved(before, *j, time_at(p.x), self.building.snap);
        }
        if response.drag_stopped() {
            self.building.key_drag = None;
        }
    }

    /// The strip: TIMELINE, Snap, Add point at playhead; where the playhead is at the right.
    fn timeline_strip(&mut self, ui: &mut Ui, rig: &mut Rig, movement: &output::Move, movers: &[u32], now: Option<f32>) {
        let header = crate::widgets::strip(ui, "Timeline", "");
        if let Some(t) = now {
            ui.painter().text(header.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, bar_beat(t), mono(11.0), focus());
        }
        let room = crate::widgets::strip_room(ui, header, crate::widgets::caps_job("Timeline"));
        let room =
            Rect::from_min_max(Pos2::new(room.left() - 8.0, header.top() + 2.0), Pos2::new(room.right() - 60.0, header.bottom() - 2.0));
        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(room).layout(egui::Layout::left_to_right(egui::Align::Center)));
        bar.spacing_mut().item_spacing.x = 4.0;
        let current = SNAPS.iter().find(|(b, _)| (*b - self.building.snap).abs() < 1e-4).map_or("1 beat", |(_, n)| n);
        let mut snap = None;
        crate::widgets::picker_sized(&mut bar, "Snap", current, Vec2::new(112.0, 20.0), true, |ui| {
            for (beats, name) in SNAPS {
                if crate::menu::choice(ui, name, "", (beats - self.building.snap).abs() < 1e-4) {
                    snap = Some(beats);
                }
            }
        })
        .hint(&bar, "desk-snap");
        if let Some(beats) = snap {
            self.building.snap = beats;
        }
        let can_add = movement.shape == MoveShape::Own && now.is_some();
        let add =
            Button::new("Add point at playhead").quiet().height(20.0).enabled(can_add).show(&mut bar).hint(&bar, "desk-add-at-playhead");
        if add.clicked()
            && let Some(t) = now
        {
            let aims: Vec<output::Aim> = output::move_aims(rig, movement, t, 1.0)
                .into_iter()
                .map(|(_, i, [pan, tilt])| output::Aim { light: rig.fixtures[i].id, pan, tilt })
                .filter(|a| movers.contains(&a.light))
                .collect();
            let names: Vec<String> = rig.presets.iter().map(|p| p.name.clone()).collect();
            let name = (1..).map(|n| format!("Spot {n}")).find(|n| !names.contains(n)).expect("a free name");
            let id = output::fresh_id();
            let look = Look::Position { aims, way_round: output::WayRound::Shortest };
            rig.presets.push(output::Preset { id, name: name.clone(), groups: vec![movement.group], arrive: output::Arrive::Snap, look });
            if let Some(m) = rig.moves.iter_mut().find(|m| m.id == movement.id) {
                let (points, at) = point_added_at(&m.points, t, id);
                m.points = points;
                self.building.point = at;
                self.say(Ok(format!("Added {name} as point {} at {}. ⌘Z undoes.", at + 1, bar_beat(t))));
            }
        }
    }

    /// The Lights rows: each light by its place, later by the spread, with its points as it plays them; the
    /// shown light's row picked. A click on a row shows that light.
    #[allow(clippy::too_many_arguments)]
    fn timeline_lights(
        &mut self,
        ui: &mut Ui,
        painter: &egui::Painter,
        rig: &Rig,
        movement: &output::Move,
        movers: &[u32],
        late: &[Late],
        (area, labels): (Rect, Rect),
        x: &dyn Fn(f32) -> f32,
    ) {
        let at_y = |y: f32| area.top() + y;
        let open = !self.folded.contains(&"Timeline lights");
        let head = Rect::from_min_size(Pos2::new(labels.left(), at_y(LIGHTS_HEAD)), Vec2::new(LABELS, 20.0));
        let (icon, size) =
            if open { (crate::icons::Icon::Down, Vec2::new(8.0, 5.0)) } else { (crate::icons::Icon::Right, Vec2::new(5.0, 8.0)) };
        icon.paint(painter, Rect::from_center_size(Pos2::new(head.left() + 14.0, head.center().y), size), MUTE);
        painter.text(Pos2::new(head.left() + 24.0, head.center().y), Align2::LEFT_CENTER, "Lights", medium(TYPE_GROUP), DIM);
        // the rows that fit; the count says so where some don't (shortcut: no scrolling, a group past four
        // movers shows its first)
        let fit = (((area.bottom() - at_y(LIGHTS_FROM) - 14.0) / LIGHT_ROW).floor() as usize + 1).min(movers.len());
        let counted = if fit < movers.len() { format!("{fit} of {}", movers.len()) } else { movers.len().to_string() };
        painter.text(Pos2::new(head.right() - 10.0, head.center().y), Align2::RIGHT_CENTER, counted, mono(TYPE_TAG), MUTE);
        let fold = ui.interact(head, ui.scope_id().with("timeline lights fold"), Sense::click()).hint(ui, "desk-timeline-lights");
        reachable(ui, &fold, || WidgetInfo::selected(Role::Button, true, open, "Lights"));
        if fold.clicked() {
            match open {
                true => self.folded.push("Timeline lights"),
                false => self.folded.retain(|f| *f != "Timeline lights"),
            }
        }
        if !open {
            return;
        }
        let length = movement.length().max(0.25);
        let keys = if movement.shape == MoveShape::Own { starts(&movement.points) } else { vec![0.0] };
        let shown = self.building.aim_light.or(movers.first().copied());
        let count = movers.len();
        let mut picked = None;
        for (n, &light) in movers.iter().enumerate().take(fit) {
            let top = at_y(LIGHTS_FROM) + n as f32 * LIGHT_ROW;
            let row = Rect::from_min_size(Pos2::new(labels.left(), top), Vec2::new(LABELS, 14.0));
            let is_shown = shown == Some(light);
            if is_shown {
                crate::widgets::picked_row(painter, row);
            }
            painter.circle_filled(Pos2::new(row.left() + 27.0, row.center().y), 3.0, LIGHT_MOVER);
            let name = rig.light(light).map_or(String::new(), |i| rig.fixtures[i].name.clone());
            let words = painter.text(
                Pos2::new(row.left() + 34.0, row.center().y),
                Align2::LEFT_CENTER,
                &name,
                body(TYPE_NOTE),
                if is_shown { FG } else { MUTE },
            );
            let place = if movement.mirror { n.min(count - 1 - n) } else { n };
            let lag = (place as f32 * movement.spread_degrees / 360.0 * length).rem_euclid(length);
            if lag > 1e-3 {
                let text = if lag.fract() < 1e-3 { format!("+{lag:.0}") } else { format!("+{lag:.1}") };
                painter.text(Pos2::new(words.right() + 5.0, row.center().y), Align2::LEFT_CENTER, text, mono(TYPE_TAG), FAINT);
            }
            // its points as it plays them; the stretches wrap round the loop's end
            let cy = row.center().y;
            for (k, start) in keys.iter().enumerate() {
                let t = (start + lag).rem_euclid(length);
                if let Some(point) = movement.points.get(k).filter(|_| movement.shape == MoveShape::Own) {
                    let hold_end = (t + point.hold_beats).min(length);
                    if x(hold_end) > x(t) + 18.0 {
                        painter.line_segment([Pos2::new(x(t) + 18.0, cy), Pos2::new(x(hold_end), cy)], Stroke::new(3.0, FILL_ACTIVE));
                    }
                    let glide_end = (t + point.hold_beats + point.glide_beats).min(length);
                    let slow = late.iter().any(|l| l.light == light && l.point == (k + 1) % movement.points.len());
                    if x(glide_end) - 4.0 > x(hold_end) {
                        let colour = if slow { ORANGE } else { focus().gamma_multiply(0.6) };
                        painter.line_segment([Pos2::new(x(hold_end), cy), Pos2::new(x(glide_end) - 4.0, cy)], Stroke::new(1.0, colour));
                    }
                    let late_into = late.iter().any(|l| l.light == light && l.point == k);
                    painter.text(
                        Pos2::new(x(t) + 7.0, cy),
                        Align2::LEFT_CENTER,
                        (k + 1).to_string(),
                        mono(TYPE_TAG),
                        if late_into { ORANGE } else { MUTE },
                    );
                }
                painter.add(egui::Shape::convex_polygon(diamond(Pos2::new(x(t), cy), 3.5), DIM, Stroke::NONE));
            }
            // the labels' part only: the track's own click and drag take its keys
            let response = ui.interact(row, ui.scope_id().with(("light row", n)), Sense::click());
            if response.hint(ui, "desk-move-light").clicked() {
                picked = Some(light);
            }
        }
        if let Some(light) = picked {
            self.building.aim_light = Some(light);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_readout_counts_bars_beats_and_sixteenths_from_one() {
        assert_eq!(bar_beat(0.0), "1.1.1");
        assert_eq!(bar_beat(2.5), "1.3.3");
        assert_eq!(bar_beat(4.0), "2.1.1");
    }
}
