//! The Focused sheet docked right of a move's field (board Move): a row per point and a column per light,
//! each cell that light's aim there in degrees ("focus" where it has none); under it the catches (a glide
//! too fast for a head, a light without an aim) with their way out; Store as point… and Update at its foot.
use super::*;

/// The point names' column.
const NAME_COLUMN: f32 = 94.0;
/// shortcut: the sheet shows the first eight lights of a group and doesn't scroll sideways; give it a
/// scroll when a group of movers passes eight.
const MOST_COLUMNS: usize = 8;

/// An aim as a cell writes it: pan and tilt in whole degrees, a true minus, no units ("−45 70").
fn cell_words(aim: [f32; 2], (pan_range, tilt_range): (f32, f32)) -> String {
    let one = |v: f32, range: f32| {
        let d = ((v - 0.5) * range).round();
        if d < 0.0 { format!("−{:.0}", -d) } else { format!("{d:.0}") }
    };
    format!("{} {}", one(aim[0], pan_range), one(aim[1], tilt_range))
}

impl Rigging {
    pub(super) fn focused_sheet(&mut self, ui: &mut Ui, rig: &mut Rig, movement: &output::Move, movers: &[u32], late: &[Late]) {
        let area = ui.max_rect();
        let columns = &movers[..movers.len().min(MOST_COLUMNS)];
        let picked_preset = movement.points.get(self.building.point).map(|p| p.preset);
        let aim_at = |this: &Self, j: usize, preset: u32, light: u32| {
            if j == this.building.point {
                let stored: Vec<output::Aim> = match rig.preset(preset).map(|p| &p.look) {
                    Some(Look::Position { aims, .. }) => aims.clone(),
                    _ => Vec::new(),
                };
                this.aim_now(&stored, light)
            } else {
                aim_in(rig, preset, light)
            }
        };
        let total = movement.points.len() * movers.len();
        let focused: usize = movement
            .points
            .iter()
            .enumerate()
            .map(|(j, p)| movers.iter().filter(|l| aim_at(self, j, p.preset, **l).is_some()).count())
            .sum();
        let header = crate::widgets::strip(ui, "Focused", "");
        let count = format!("{focused} of {total}");
        crate::widgets::tag_coloured(
            ui.painter(),
            header.right_center() - Vec2::new(10.0, 0.0),
            Align2::RIGHT_CENTER,
            &count,
            if focused < total { ORANGE } else { MUTE },
        );
        // the column heads: each light by its place in the group
        let (head, _) = ui.allocate_exact_size(Vec2::new(area.width(), 24.0), Sense::hover());
        let painter = ui.painter().clone();
        painter.hline(head.x_range(), head.bottom() - 0.5, Stroke::new(1.0, LINE_FAINT));
        let caps = painter.layout_job(crate::widgets::caps_job("Point"));
        painter.galley(Pos2::new(head.left() + 10.0, head.center().y - caps.size().y / 2.0), caps, MUTE);
        let cell_width = (area.width() - 20.0 - NAME_COLUMN) / columns.len().max(1) as f32;
        let column = |c: usize| head.left() + 10.0 + NAME_COLUMN + c as f32 * cell_width;
        let lacks = |light: u32| movement.points.iter().enumerate().any(|(j, p)| aim_at(self, j, p.preset, light).is_none());
        for (c, &light) in columns.iter().enumerate() {
            let colour = if self.building.aim_light == Some(light) {
                FG
            } else if lacks(light) {
                ORANGE
            } else {
                MUTE
            };
            painter.text(
                Pos2::new(column(c) + cell_width / 2.0, head.center().y),
                Align2::CENTER_CENTER,
                (c + 1).to_string(),
                mono(TYPE_TAG),
                colour,
            );
        }
        let mut picked = None;
        let mut missing = None;
        for (j, point) in movement.points.iter().enumerate() {
            let (row, response) = ui.allocate_exact_size(Vec2::new(area.width(), 24.0), Sense::click());
            let is_picked = j == self.building.point;
            if is_picked {
                crate::widgets::picked_row(&painter, row);
            } else if response.hovered() {
                painter.rect_filled(row, 0.0, CONTROL);
            }
            let slow = late.iter().any(|l| l.point == j);
            let name = rig.preset(point.preset).map_or(String::new(), |p| p.name.clone());
            let colour = if slow {
                ORANGE
            } else if is_picked {
                FG
            } else {
                DIM
            };
            let job = egui::text::LayoutJob::single_section(name.clone(), egui::TextFormat::simple(body(TYPE_TEXT), colour));
            let galley = painter.layout_job(crate::widgets::one_line(job, NAME_COLUMN - 6.0));
            painter.galley(Pos2::new(row.left() + 10.0, row.center().y - galley.size().y / 2.0), galley, colour);
            let mut clicked_light = None;
            for (c, &light) in columns.iter().enumerate() {
                let cell = Rect::from_min_size(Pos2::new(column(c) + 1.0, row.top() + 2.0), Vec2::new(cell_width - 2.0, 20.0));
                match aim_at(self, j, point.preset, light) {
                    Some(aim) => {
                        let here = is_picked && self.building.aim_light == Some(light);
                        if here {
                            crate::widgets::picked_tab(&painter, cell);
                        }
                        let words = cell_words(aim, ranges(rig, light));
                        painter.text(cell.center(), Align2::CENTER_CENTER, words, mono(TYPE_TAG), if here { FG } else { MUTE });
                    }
                    None => {
                        painter.rect_filled(cell, 0.0, ARMED);
                        painter.rect_stroke(cell, 0.0, Stroke::new(1.0, ORANGE), StrokeKind::Inside);
                        painter.text(cell.center(), Align2::CENTER_CENTER, "focus", mono(TYPE_TAG), ORANGE);
                        missing = missing.or(Some((j, light)));
                    }
                }
                if response.clicked() && response.interact_pointer_pos().is_some_and(|p| cell.x_range().contains(p.x)) {
                    clicked_light = Some(light);
                }
            }
            reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, is_picked, &name));
            if response.hint(ui, "desk-move-point").clicked() {
                picked = Some((j, clicked_light));
            }
        }
        if let Some((j, light)) = picked {
            self.building.point = j;
            if light.is_some() {
                self.building.aim_light = light;
            }
        }
        if movement.points.is_empty() {
            egui::Frame::new().inner_margin(10.0).show(ui, |ui| {
                let words = if movement.shape == MoveShape::Own {
                    "No points yet. Aim the heads, then Store as point…, or add one in the inspector."
                } else {
                    "The shape turns round the middle of the range. Store as point… makes where the heads are its centre."
                };
                crate::widgets::note(ui, words);
            });
        }
        self.sheet_catches(ui, rig, movement, late, missing);
        self.sheet_foot(ui, rig, movement, movers, area, picked_preset);
    }

    /// Under the grid: each glide too fast for a head, the first light without an aim with Focus, and Copy
    /// for this move when the picked point is shared (Q1).
    fn sheet_catches(&mut self, ui: &mut Ui, rig: &mut Rig, movement: &output::Move, late: &[Late], missing: Option<(usize, u32)>) {
        let name_of = |light: u32| rig.light(light).map_or(String::new(), |i| rig.fixtures[i].name.clone());
        let point_name = |j: usize| movement.points.get(j).and_then(|p| rig.preset(p.preset)).map_or(String::new(), |p| p.name.clone());
        let shared = movement
            .points
            .get(self.building.point)
            .is_some_and(|p| rig.moves.iter().filter(|m| m.points.iter().any(|q| q.preset == p.preset)).count() > 1);
        if late.is_empty() && missing.is_none() && !shared {
            return;
        }
        ui.add_space(6.0);
        ui.painter().hline(ui.max_rect().x_range(), ui.cursor().top(), Stroke::new(1.0, LINE));
        let mut focus = None;
        let mut copy = false;
        egui::Frame::new().inner_margin(10.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            let catch = |ui: &mut Ui, words: String| {
                ui.horizontal_top(|ui| {
                    let (icon, _) = ui.allocate_exact_size(Vec2::new(12.0, 14.0), Sense::hover());
                    crate::icons::Icon::Warn.paint(ui.painter(), Rect::from_center_size(icon.center(), Vec2::splat(12.0)), ORANGE);
                    ui.add(egui::Label::new(egui::RichText::new(words).font(body(TYPE_NOTE)).color(DIM)).wrap());
                });
            };
            for words in late_words(rig, late, self.bpm, None) {
                catch(ui, words);
            }
            if let Some((j, light)) = missing {
                let before = point_name((j + movement.points.len() - 1) % movement.points.len());
                catch(ui, format!("{} has no aim for {}; it holds {before} there.", name_of(light), point_name(j)));
                let label = format!("Focus {} on {}", name_of(light), point_name(j));
                if Button::new(&label).default().width(ui.available_width()).show(ui).hint(ui, "desk-focus-light").clicked() {
                    focus = Some((movement.points[j].preset, light));
                }
            }
            if shared && Button::new("Copy for this move").quiet().show(ui).hint(ui, "desk-copy-point").clicked() {
                copy = true;
            }
        });
        if let Some((preset, light)) = focus {
            (self.building.picked, self.building.aim_light) = (Some(Item::Preset(preset)), Some(light));
        }
        if copy {
            self.copy_point(rig, movement.id, self.building.point);
        }
    }

    /// The sheet's foot: Store as point… (where the heads point now, as a new point after the picked one)
    /// and Update (the drafts into the picked point; refused for a point other moves share, Q1).
    fn sheet_foot(&mut self, ui: &mut Ui, rig: &mut Rig, movement: &output::Move, movers: &[u32], area: Rect, picked: Option<u32>) {
        let foot = Rect::from_min_max(Pos2::new(area.left(), area.bottom() - 42.0), area.max);
        ui.painter().rect_filled(foot, 0.0, PANEL);
        ui.painter().hline(foot.x_range(), foot.top() + 0.5, Stroke::new(1.0, LINE));
        let row = foot.shrink(10.0);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Center)));
        child.spacing_mut().item_spacing.x = 4.0;
        let half = (row.width() - 4.0) / 2.0;
        if Button::new("Store as point…").width(half).show(&mut child).hint(&child, "desk-store-as-point").clicked() {
            self.store_as_point(rig, movement, movers);
        }
        let name = picked.and_then(|p| rig.preset(p)).map_or("point".to_string(), |p| p.name.clone());
        let drafted = !self.building.draft.is_empty();
        let update = Button::new(&format!("Update {name}")).width(half).enabled(drafted && picked.is_some()).show(&mut child);
        if update.hint(&child, "desk-update-point").clicked()
            && let Some(preset) = picked
        {
            let users = rig.moves.iter().filter(|m| m.points.iter().any(|p| p.preset == preset)).count();
            if users > 1 {
                self.say(Err(format!("{name} is in {users} moves: Copy for this move first, or change it in its preset.")));
            } else {
                self.store_aims(rig, preset);
            }
        }
    }

    /// The heads' aims at the picked point (the drafts over what it stores; where none is picked, where the
    /// move has them now) kept as a new position preset, put in after the picked point and named in the
    /// Library ("…": its rename starts).
    fn store_as_point(&mut self, rig: &mut Rig, movement: &output::Move, movers: &[u32]) {
        let mut aims: Vec<output::Aim> = match movement.points.get(self.building.point).and_then(|p| rig.preset(p.preset)).map(|p| &p.look)
        {
            Some(Look::Position { aims, .. }) => aims.clone(),
            _ => {
                let now = self.move_playhead(movement).unwrap_or(0.0);
                output::move_aims(rig, movement, now, 1.0)
                    .into_iter()
                    .map(|(_, i, [pan, tilt])| output::Aim { light: rig.fixtures[i].id, pan, tilt })
                    .collect()
            }
        };
        for draft in &self.building.draft {
            aims.retain(|a| a.light != draft.light);
            aims.push(*draft);
        }
        aims.retain(|a| movers.contains(&a.light));
        let names: Vec<String> = rig.presets.iter().map(|p| p.name.clone()).collect();
        let name = (1..).map(|n| format!("Spot {n}")).find(|n| !names.contains(n)).expect("a free name");
        let id = output::fresh_id();
        let look = Look::Position { aims, way_round: output::WayRound::Shortest };
        rig.presets.push(output::Preset { id, name: name.clone(), groups: vec![movement.group], arrive: output::Arrive::Snap, look });
        let at = if movement.points.is_empty() { 0 } else { self.building.point + 1 };
        if let Some(m) = rig.moves.iter_mut().find(|m| m.id == movement.id) {
            let point = MovePoint { preset: id, hold_beats: 1.0, glide_beats: 1.0, way_round: output::WayRound::Shortest };
            m.points.insert(at.min(m.points.len()), point);
        }
        self.drop_drafts(rig);
        self.building.point = at;
        self.building.renaming = Some((Item::Preset(id), name.clone()));
        self.say(Ok(format!("Stored {name} as point {}. ⌘Z undoes.", at + 1)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_writes_degrees_round_the_middle() {
        assert_eq!(cell_words([0.5 - 45.0 / 540.0, 0.5 + 70.0 / 270.0], (540.0, 270.0)), "−45 70");
    }
}
