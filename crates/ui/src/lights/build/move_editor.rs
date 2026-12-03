//! A move (board Move): the focus view on top (`aim_view.rs`: the shown light's path through the points
//! over the pan/tilt field), the docked Focused sheet (`focused.rs`), the timeline under them
//! (`timeline.rs`; the points in time are `timing.rs`). The inspector: Shape, the points, the picked
//! point, Across the group, Heads and the travel warnings.
use super::*;
use output::{Between, MovePoint, MoveShape};

mod aim_view;
mod focused;
mod timeline;
mod timing;
use aim_view::*;

/// The timeline's height under the focus view (board Move).
const TIMELINE: f32 = 272.0;
/// The Focused sheet's width.
const SHEET: f32 = 302.0;

/// A glide a head can't make in time (the Primer: "moves faster than a head can travel").
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Late {
    pub light: u32,
    /// The point glided to, from 0.
    pub point: usize,
    pub degrees: f32,
    pub has: f32,
    pub needs: f32,
    /// The definition gives no speed: `GUESSED_SECONDS` stands in.
    pub guess: bool,
}

/// Every glide of an Own move too fast for its head at `bpm` (speed 1): the turn in degrees against the
/// head's time across its whole range, pan and tilt each, the slower of the two.
pub(super) fn late_glides(rig: &Rig, movement: &output::Move, bpm: f32) -> Vec<Late> {
    if movement.shape != MoveShape::Own || movement.points.len() < 2 {
        return Vec::new();
    }
    let mut late = Vec::new();
    for light in output::movers(rig, movement.group) {
        let fixture = &rig.fixtures[light];
        let Some((definition, _)) = rig.mode_of(fixture) else { continue };
        let aim = |preset: u32| match rig.preset(preset).map(|p| &p.look) {
            Some(Look::Position { aims, .. }) => aims.iter().find(|a| a.light == fixture.id).map(|a| [a.pan, a.tilt]),
            _ => None,
        };
        let (pan_range, tilt_range) = (definition.pan_degrees.unwrap_or(540.0), definition.tilt_degrees.unwrap_or(270.0));
        let guess = definition.pan_seconds.is_none() || definition.tilt_seconds.is_none();
        let (pan_s, tilt_s) =
            (definition.pan_seconds.unwrap_or(output::GUESSED_SECONDS), definition.tilt_seconds.unwrap_or(output::GUESSED_SECONDS));
        let count = movement.points.len();
        for (j, point) in movement.points.iter().enumerate() {
            let next = (j + 1) % count;
            let (Some(from), Some(to)) = (aim(point.preset), aim(movement.points[next].preset)) else { continue };
            let to_pan = output::way_round(from[0], to[0], point.way_round, pan_range);
            let (dpan, dtilt) = ((to_pan - from[0]).abs(), (to[1] - from[1]).abs());
            let needs = (dpan * pan_s).max(dtilt * tilt_s);
            let has = if movement.between == Between::Snap { 0.0 } else { point.glide_beats * 60.0 / bpm.max(1.0) };
            if needs > has + 1e-3 && needs > 0.05 {
                let degrees = (dpan * pan_range).max(dtilt * tilt_range);
                late.push(Late { light: fixture.id, point: next, degrees, has, needs, guess });
            }
        }
    }
    late
}

/// The late glides in words, one sentence a glide (the slowest head's numbers, and how many more are late
/// there), only the glide into point `into` where given.
pub(super) fn late_words(rig: &Rig, late: &[Late], bpm: f32, into: Option<usize>) -> Vec<String> {
    let mut points: Vec<usize> = late.iter().map(|l| l.point).filter(|p| into.is_none_or(|i| i == *p)).collect();
    points.dedup();
    points
        .into_iter()
        .filter_map(|point| {
            let here: Vec<&Late> = late.iter().filter(|l| l.point == point).collect();
            let worst = here.iter().max_by(|a, b| (a.needs - a.has).total_cmp(&(b.needs - b.has)))?;
            let name = rig.light(worst.light).map_or(String::new(), |i| rig.fixtures[i].name.clone());
            let beats = (worst.needs * bpm / 60.0).ceil().max(1.0);
            let guess = if worst.guess { " (a guess)" } else { "" };
            let more = match here.len() - 1 {
                0 => String::new(),
                1 => " So is 1 more head.".into(),
                n => format!(" So are {n} more heads."),
            };
            Some(format!(
                "{name} turns {:.0}° to point {} in {:.2} s and needs about {:.1} s{guess}. Give the glide {beats:.0} beats.{more}",
                worst.degrees,
                point + 1,
                worst.has,
                worst.needs
            ))
        })
        .collect()
}

/// A points menu with no position presets to offer says where they come from, never opens empty.
fn no_positions(ui: &mut Ui, positions: &[(u32, String)]) {
    if positions.is_empty() {
        crate::menu::disabled(ui, "No position presets yet", "", "Make one in the Library: New › Position preset, then focus it.");
    }
}

impl Rigging {
    pub(super) fn move_editor(&mut self, ui: &mut Ui, rig: &mut Rig, id: u32) {
        let Some(movement) = rig.moves_by_id(id).cloned() else { return };
        let movers: Vec<u32> = output::movers(rig, movement.group).into_iter().map(|i| rig.fixtures[i].id).collect();
        if movers.is_empty() {
            let area = bounded(ui);
            ui.painter().rect_filled(area, 0.0, STAGE);
            let any_mover = rig.fixtures.iter().any(|f| rig.mode_of(f).is_some_and(|(_, m)| moves_head(m)));
            let (title, sentence) = if !any_mover {
                ("No moving heads in the rig", "Moves aim lights that pan and tilt. Chases work without movers.")
            } else if rig.group(movement.group).is_none() {
                ("It plays on no group yet", "Pick the group of movers it aims in Plays on, at the right.")
            } else {
                ("No moving heads in this group", "Moves aim lights that pan and tilt. Pick a group of movers in Plays on.")
            };
            let page = crate::widgets::Stage { title, sentence, button: Some("Go to Rig"), lands: &[], sketch_height: 0.0 };
            if page.show(ui, area, |_, _| {}).pressed {
                self.desk = Desk::Rig;
            }
            return;
        }
        // None is All: the field shows the first light's path and a drag aims every light
        self.building.aim_light = self.building.aim_light.filter(|l| movers.contains(l));
        self.building.point = self.building.point.min(movement.points.len().saturating_sub(1));
        let late = late_glides(rig, &movement, self.bpm);
        let area = bounded(ui);
        let top = Rect::from_min_max(area.min, Pos2::new(area.right(), area.bottom() - TIMELINE));
        let field = Rect::from_min_max(top.min, Pos2::new(top.right() - SHEET, top.bottom()));
        let sheet = Rect::from_min_max(Pos2::new(top.right() - SHEET, top.top()), top.max);
        let timeline = Rect::from_min_max(Pos2::new(area.left(), top.bottom()), area.max);
        let shown = self.building.aim_light.or(movers.first().copied()).unwrap_or(0);
        let picked = movement.points.get(self.building.point).map(|p| p.preset);
        let missing: Vec<u32> = movers.iter().copied().filter(|l| picked.is_some_and(|p| aim_in(rig, p, *l).is_none())).collect();
        // the drafts are the picked point's (`build` drops them when the point changes)
        let draft = self.building.draft.iter().find(|a| a.light == shown).map(|a| [a.pan, a.tilt]);
        let readout = draft.or_else(|| picked.and_then(|p| aim_in(rig, p, shown))).map_or(String::new(), |[pan, tilt]| {
            let (pan_range, tilt_range) = ranges(rig, shown);
            format!("{}  {}", written((pan - 0.5) * pan_range), written((tilt - 0.5) * tilt_range))
        });
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field).layout(egui::Layout::top_down(egui::Align::Min)));
        self.move_aim_strip(&mut child, rig, &movers, &missing, &readout);
        let asks = self.move_field(&mut child, rig, &movement, &movers, &late);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(sheet).layout(egui::Layout::top_down(egui::Align::Min)));
        child.painter().rect_filled(sheet, 0.0, PANEL);
        child.painter().vline(sheet.left() + 0.5, sheet.y_range(), Stroke::new(1.0, LINE_STRONG));
        self.focused_sheet(&mut child, rig, &movement, &movers, &late);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(timeline).layout(egui::Layout::top_down(egui::Align::Min)));
        child.painter().hline(timeline.x_range(), timeline.top() + 0.5, Stroke::new(1.0, LINE_STRONG));
        self.move_timeline(&mut child, rig, &movement, &movers, &late);
        ui.allocate_rect(area, Sense::hover());
        self.field_asks(rig, &movement, asks);
    }

    /// Group and Length from over the field: Length sets a shape's loop, and stretches an Own move's holds
    /// and glides alike to fill it (its length is theirs added up).
    fn field_asks(&mut self, rig: &mut Rig, movement: &output::Move, asks: FieldAsks) {
        let group = asks.plays_on.and_then(|choice| self.plays_on(rig, choice));
        let Some(m) = rig.moves.iter_mut().find(|m| m.id == movement.id) else { return };
        if let Some(group) = group {
            m.group = group;
        }
        if let Some(beats) = asks.length {
            let length = m.length();
            if m.shape == MoveShape::Own && !m.points.is_empty() && length > 0.0 {
                let by = beats / length;
                for point in &mut m.points {
                    (point.hold_beats, point.glide_beats) = (point.hold_beats * by, point.glide_beats * by);
                }
            } else {
                m.length_beats = beats;
            }
        }
    }

    /// Where the move is now, on its loop (None while it doesn't play).
    fn move_playhead(&self, movement: &output::Move) -> Option<f32> {
        let pads = engine::lock(&self.pads);
        let on = pads.on.iter().chain(pads.building.as_ref()).find(|o| o.does == output::Does::Move(movement.id))?;
        let length = movement.length();
        (length > 0.0).then(|| ((self.beat - on.start).max(0.0) * pads.speed).rem_euclid(length))
    }

    /// Q1's "Only this move": the picked point's preset copied ("Crowd left 2") and this move's point
    /// pointed at the copy, so changing it leaves the other moves as they are.
    fn copy_point(&mut self, rig: &mut Rig, move_id: u32, point: usize) {
        let Some(preset) = rig.moves_by_id(move_id).and_then(|m| m.points.get(point)).and_then(|p| rig.preset(p.preset)).cloned() else {
            return;
        };
        let names: Vec<String> = rig.presets.iter().map(|p| p.name.clone()).collect();
        let name = (2..).map(|n| format!("{} {n}", preset.name)).find(|n| !names.contains(n)).expect("a free name");
        let id = output::fresh_id();
        rig.presets.push(output::Preset { id, name: name.clone(), ..preset });
        if let Some(m) = rig.moves.iter_mut().find(|m| m.id == move_id) {
            m.points[point].preset = id;
        }
        self.say(Ok(format!("This move's point is now {name}. ⌘Z undoes.")));
    }

    pub(super) fn move_inspector(&mut self, ui: &mut Ui, rig: &mut Rig, id: u32) {
        self.item_strip(ui, rig, "Move", Item::Move(id));
        let positions: Vec<(u32, String)> =
            rig.presets.iter().filter(|p| p.look.kind() == PresetKind::Position).map(|p| (p.id, p.name.clone())).collect();
        let late = rig.moves_by_id(id).map(|m| late_glides(rig, m, self.bpm)).unwrap_or_default();
        let count = rig.moves_by_id(id).map_or(0, |m| m.points.len()).max(1);
        let late_out = late_words(rig, &late, self.bpm, Some((self.building.point + 1) % count));
        let head =
            rig.moves_by_id(id).and_then(|m| output::movers(rig, m.group).first().copied()).and_then(|i| rig.mode_of(&rig.fixtures[i]));
        let heads = head.map(|(d, _)| {
            let seconds = d.pan_seconds.unwrap_or(output::GUESSED_SECONDS);
            let guess = if d.pan_seconds.is_none() { ", a guess" } else { "" };
            format!("{:.0}° in {seconds:.1} s{guess}", d.pan_degrees.unwrap_or(540.0))
        });
        let point = self.building.point;
        let beat = self.beat;
        let folded = &mut self.folded;
        let Some(movement) = rig.moves.iter_mut().find(|m| m.id == id) else { return };
        let mut picked_point = None;
        // Plays on and Length are on the field (Group, Length), as the board has them
        let shapes: Vec<(MoveShape, &str)> = MoveShape::ALL.iter().map(|s| (*s, s.name())).collect();
        fold(ui, folded, "Shape", movement.shape.name(), movement.shape.name(), |ui| {
            let width = ui.available_width();
            let current = movement.shape;
            let picture = |painter: &egui::Painter, well: Rect, shape: MoveShape, hovered: bool| {
                move_picture(painter, well, shape, shape == current, hovered.then_some(beat));
            };
            if let Some(shape) = shape_tiles(ui, &shapes, movement.shape, "desk-move-shape", picture) {
                movement.shape = shape;
            }
            if ui.rect_contains_pointer(ui.min_rect()) {
                // a tile's dot goes round on the beat while pointed at
                ui.ctx().request_repaint();
            }
            ui.add_space(4.0);
            if movement.shape != MoveShape::Own {
                Value::new("Reach", &mut movement.reach_degrees, 0.0..=180.0)
                    .default(30.0)
                    .suffix("°")
                    .decimals(0)
                    .show(ui, width)
                    .hint(ui, "desk-reach");
            }
        });
        let heading = if movement.shape == MoveShape::Own { "Points" } else { "Centre" };
        let count = movement.points.len().to_string();
        fold(ui, folded, heading, &count, &count, |ui| {
            let width = ui.available_width();
            let mut remove = None;
            for (j, pt) in movement.points.iter_mut().enumerate() {
                if movement.shape != MoveShape::Own && j > 0 {
                    break;
                }
                ui.horizontal(|ui| {
                    let current = positions.iter().find(|(p, _)| *p == pt.preset).map_or("none", |(_, n)| n.as_str());
                    let label = format!("{}", j + 1);
                    let mut chosen = None;
                    let response = crate::widgets::picker(ui, &label, current, width - 48.0, |ui| {
                        no_positions(ui, &positions);
                        for (p, name) in &positions {
                            if crate::menu::choice(ui, name, "", *p == pt.preset) {
                                chosen = Some(*p);
                            }
                        }
                    });
                    if response.clicked() {
                        picked_point = Some(j);
                    }
                    if let Some(p) = chosen {
                        pt.preset = p;
                    }
                    if Button::new("").with_icon(crate::icons::Icon::Cross).named("Remove point").quiet().show(ui).clicked() {
                        remove = Some(j);
                    }
                });
            }
            if let Some(j) = remove {
                movement.points.remove(j);
            }
            let mut add = None;
            let add_label = if movement.shape == MoveShape::Own || movement.points.is_empty() { "+ Point" } else { "" };
            if !add_label.is_empty() {
                crate::widgets::picker(ui, "", add_label, width, |ui| {
                    no_positions(ui, &positions);
                    for (p, name) in &positions {
                        if crate::menu::choice(ui, name, "", false) {
                            add = Some(*p);
                        }
                    }
                })
                .hint(ui, "desk-add-point");
            }
            if let Some(preset) = add {
                movement.points.push(MovePoint { preset, hold_beats: 1.0, glide_beats: 1.0, way_round: output::WayRound::Shortest });
            }
        });
        if movement.shape == MoveShape::Own
            && let Some(pt) = movement.points.get_mut(point)
        {
            let name = positions.iter().find(|(p, _)| *p == pt.preset).map_or("", |(_, n)| n.as_str());
            let detail = format!("{}\t{name}", point + 1);
            fold(ui, folded, "Point", &detail, &(point + 1).to_string(), |ui| {
                let width = ui.available_width();
                Value::new("Holds", &mut pt.hold_beats, 0.0..=16.0)
                    .default(1.0)
                    .suffix(" beats")
                    .decimals(2)
                    .show(ui, width)
                    .hint(ui, "desk-hold");
                Value::new("Glides", &mut pt.glide_beats, 0.0..=16.0)
                    .default(1.0)
                    .suffix(" beats")
                    .decimals(2)
                    .show(ui, width)
                    .hint(ui, "desk-glide");
                position::way_round_picker(ui, &mut pt.way_round);
            });
        }
        // the glide out of the picked point, if a head can't make it (all of them are in the Focused sheet)
        if !late_out.is_empty() {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 4)).show(ui, |ui| {
                for words in &late_out {
                    ui.label(egui::RichText::new(words).font(body(TYPE_NOTE)).color(ORANGE));
                }
            });
        }
        fold(ui, folded, "Across the group", "", &format!("{:.0}°", movement.spread_degrees), |ui| {
            let width = ui.available_width();
            Value::new("Spread", &mut movement.spread_degrees, 0.0..=360.0)
                .default(0.0)
                .suffix("°")
                .decimals(0)
                .show(ui, width)
                .hint(ui, "desk-spread");
            Value::new("Size", &mut movement.size, 0.0..=2.0).default(1.0).percent().show(ui, width).hint(ui, "desk-size");
            if Button::new("Mirror").toggle(movement.mirror).width(width).show(ui).hint(ui, "desk-mirror").clicked() {
                movement.mirror = !movement.mirror;
            }
            let betweens = [Between::Snap, Between::Glide, Between::Curve];
            let at = betweens.iter().position(|b| *b == movement.between).unwrap_or(1);
            if let Some(picked) = crate::widgets::segmented(ui, &["Snap", "Glide", "Curve"], at, Some(width)) {
                movement.between = betweens[picked];
            }
        });
        if let Some(heads) = &heads {
            // what the travel warnings go by; folded it says it all (board Move)
            fold(ui, folded, "Heads", heads, heads, |ui| {
                crate::widgets::note(ui, "How far a head turns and in how long, from its fixture definition.");
            });
        }
        if let Some(j) = picked_point {
            self.building.point = j;
        }
        self.players(ui, rig, Item::Move(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lights::desk_tests::desk_rig;

    /// The desk rig's move glides its heads in a beat; a turn of the whole range is too far for the
    /// guessed 2.4 s at 120 BPM, and a longer glide makes it.
    #[test]
    fn a_glide_too_fast_for_the_head_is_late_and_a_longer_one_is_not() {
        let mut rig = desk_rig();
        let movers: Vec<u32> = rig.group(9003).unwrap().lights.clone();
        let far = output::Preset {
            id: 9099,
            name: "Far".into(),
            groups: vec![9003],
            arrive: output::Arrive::Snap,
            look: Look::Position {
                aims: movers.iter().map(|&light| output::Aim { light, pan: 1.0, tilt: 0.7 }).collect(),
                way_round: output::WayRound::Shortest,
            },
        };
        rig.presets.push(far);
        let point = |preset, glide| MovePoint { preset, hold_beats: 1.0, glide_beats: glide, way_round: output::WayRound::Shortest };
        rig.moves[0].points = vec![point(9011, 1.0), point(9099, 8.0)];
        let late = late_glides(&rig, &rig.moves[0], 120.0);
        // Crowd right's two focused heads turn 0.6 and 0.55 of the range in half a second
        assert_eq!(late.len(), 2, "{late:?}");
        assert!(late.iter().all(|l| l.point == 1 && l.guess && (l.has - 0.5).abs() < 1e-4));
        rig.moves[0].points[0].glide_beats = 4.0;
        assert!(late_glides(&rig, &rig.moves[0], 120.0).is_empty());
    }
}
