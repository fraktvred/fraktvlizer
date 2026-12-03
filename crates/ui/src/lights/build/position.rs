//! A position preset (board BuildPosition): aim each mover by hand at the venue and store it (Decided 7).
//! The AIM strip picks a light (or All), the field is its pan across and tilt up with the definition's
//! degrees and the light's limits, the docked Lights sheet lists every light's aim. An aim moved since
//! the last Store is a draft (`Building::draft`): the head follows it at once through the features
//! mapped inputs hold (`Rigging::held`, so the LIGHTS HELD chip shows meanwhile); Store writes the
//! drafts into the preset and lets go, so a slip while aiming never changes the show until stored.
use super::*;
use output::Aim;

/// The Lights sheet's width, docked right of the field.
const SHEET: f32 = 230.0;

/// A pan or tilt value (0..1 of the range) in degrees round the middle, when the range is known.
fn degrees(value: f32, range: Option<f32>) -> String {
    match range {
        Some(range) => format!("{:.0}°", (value - 0.5) * range),
        None => format!("{:.0}%", value * 100.0),
    }
}

impl Rigging {
    /// The movers a position preset aims: the lights of its groups that pan or tilt, in group order.
    pub(in crate::lights) fn aimed(rig: &Rig, groups: &[u32]) -> Vec<u32> {
        output::reached(rig, &output::Reach::All, groups)
            .into_iter()
            .filter(|l| rig.light(*l).and_then(|i| rig.mode_of(&rig.fixtures[i])).is_some_and(|(_, m)| moves_head(m)))
            .collect()
    }

    /// A light's aim as the field shows it: its draft, else what the preset stores.
    pub(in crate::lights) fn aim_now(&self, aims: &[Aim], light: u32) -> Option<[f32; 2]> {
        let draft = self.building.draft.iter().find(|a| a.light == light);
        draft.or_else(|| aims.iter().find(|a| a.light == light)).map(|a| [a.pan, a.tilt])
    }

    /// Light `light` aimed at `at` as a draft: held on the head at once, not yet in the preset.
    pub(in crate::lights) fn aim_draft(&mut self, rig: &Rig, light: u32, at: [f32; 2]) {
        let at = at.map(|v| v.clamp(0.0, 1.0));
        match self.building.draft.iter_mut().find(|a| a.light == light) {
            Some(aim) => (aim.pan, aim.tilt) = (at[0], at[1]),
            None => self.building.draft.push(Aim { light, pan: at[0], tilt: at[1] }),
        }
        let Some(index) = rig.light(light) else { return };
        let mut held = engine::lock(&self.held);
        held.retain(|h| !(h.light == index && matches!(h.feature, Feature::Pan | Feature::Tilt)));
        held.push(output::Held { light: index, feature: Feature::Pan, value: at[0] });
        held.push(output::Held { light: index, feature: Feature::Tilt, value: at[1] });
    }

    /// The drafts let go of on the heads (Store, or leaving the preset unstored).
    pub(crate) fn drop_drafts(&mut self, rig: &Rig) {
        if self.building.draft.is_empty() {
            return;
        }
        let places: Vec<usize> = self.building.draft.iter().filter_map(|a| rig.light(a.light)).collect();
        engine::lock(&self.held).retain(|h| !(places.contains(&h.light) && matches!(h.feature, Feature::Pan | Feature::Tilt)));
        self.building.draft.clear();
    }

    /// Store: the drafts into preset `id`.
    pub(in crate::lights) fn store_aims(&mut self, rig: &mut Rig, id: u32) {
        let drafts = self.building.draft.clone();
        self.drop_drafts(rig);
        if let Some(Look::Position { aims, .. }) = rig.presets.iter_mut().find(|p| p.id == id).map(|p| &mut p.look) {
            for draft in &drafts {
                aims.retain(|a| a.light != draft.light);
                aims.push(*draft);
            }
        }
        self.say(Ok(format!("Stored {}. ⌘Z undoes.", lights(drafts.len()))));
    }

    pub(super) fn position_editor(&mut self, ui: &mut Ui, rig: &mut Rig, id: u32) {
        // a draft belongs to the preset it was aimed for
        if self.building.draft_for != Some(id) {
            self.drop_drafts(rig);
            self.building.draft_for = Some(id);
        }
        let Some(Look::Position { aims, .. }) = rig.preset(id).map(|p| p.look.clone()) else { return };
        let groups = rig.preset(id).map(|p| p.groups.clone()).unwrap_or_default();
        let movers = Self::aimed(rig, &groups);
        if movers.is_empty() {
            let area = bounded(ui);
            ui.painter().rect_filled(area, 0.0, STAGE);
            let page = crate::widgets::Stage {
                title: "No moving heads here",
                sentence: "A position aims lights that pan and tilt. Give the preset a group of movers on the right.",
                button: None,
                lands: &[],
                sketch_height: 0.0,
            };
            page.show(ui, area, |_, _| {});
            return;
        }
        self.building.aim_light = self.building.aim_light.filter(|l| movers.contains(l));
        let area = bounded(ui);
        let field_area = Rect::from_min_max(area.min, Pos2::new(area.right() - SHEET, area.bottom()));
        let sheet_area = Rect::from_min_max(Pos2::new(area.right() - SHEET, area.top()), area.max);
        let mut field = ui.new_child(egui::UiBuilder::new().max_rect(field_area).layout(egui::Layout::top_down(egui::Align::Min)));
        self.aim_strip(&mut field, rig, &movers);
        self.aim_field(&mut field, rig, &aims, &movers, id);
        let mut sheet = ui.new_child(egui::UiBuilder::new().max_rect(sheet_area).layout(egui::Layout::top_down(egui::Align::Min)));
        sheet.painter().rect_filled(sheet_area, 0.0, PANEL);
        sheet.painter().vline(sheet_area.left() + 0.5, sheet_area.y_range(), Stroke::new(1.0, LINE));
        self.aim_sheet(&mut sheet, rig, &aims, &movers, id);
        ui.allocate_rect(area, Sense::hover());
    }

    /// The AIM strip: a chip per mover (its place in the group), All, and Fine.
    fn aim_strip(&mut self, ui: &mut Ui, rig: &Rig, movers: &[u32]) {
        ui.horizontal(|ui| {
            ui.set_height(ROW + 8.0);
            ui.add_space(10.0);
            ui.label(crate::widgets::caps_job("Aim"));
            ui.spacing_mut().item_spacing.x = 2.0;
            for &light in movers {
                let name = rig.light(light).map_or(String::new(), |i| rig.fixtures[i].name.clone());
                if Button::new(&name).picked(self.building.aim_light == Some(light)).show(ui).hint(ui, "desk-aim-light").clicked() {
                    self.building.aim_light = Some(light);
                }
            }
            let all = format!("All {}", movers.len());
            if Button::new(&all).picked(self.building.aim_light.is_none()).show(ui).hint(ui, "desk-aim-light").clicked() {
                self.building.aim_light = None;
            }
            ui.add_space(8.0);
            if Button::new("Fine").toggle(self.building.fine).show(ui).hint(ui, "desk-fine").clicked() {
                self.building.fine = !self.building.fine;
            }
        });
    }

    /// The pan/tilt field: rulers in degrees, the light's limits, each mover's aim; drag or the arrows aim.
    pub(in crate::lights) fn aim_field(&mut self, ui: &mut Ui, rig: &Rig, aims: &[Aim], movers: &[u32], id: u32) {
        let outer = ui.available_rect_before_wrap().shrink2(Vec2::new(12.0, 8.0));
        // room left for the tilt labels, right for half the last pan label, under for the pan labels
        let field = Rect::from_min_max(outer.min + Vec2::new(34.0, 0.0), outer.max - Vec2::new(18.0, 22.0));
        let response = ui.allocate_rect(field, Sense::click_and_drag()).hint(ui, "desk-aim-field");
        let painter = ui.painter_at(outer.expand(4.0));
        painter.rect_filled(field, 0.0, GROUND);
        painter.rect_stroke(field, 0.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
        let first = movers.first().and_then(|l| rig.light(*l));
        let (pan_range, tilt_range) =
            first.and_then(|i| rig.mode_of(&rig.fixtures[i])).map_or((None, None), |(d, _)| (d.pan_degrees, d.tilt_degrees));
        let at = |aim: [f32; 2]| Pos2::new(field.left() + aim[0] * field.width(), field.bottom() - aim[1] * field.height());
        // rulers every 45° of pan and 30° of tilt (else every quarter)
        let steps = |range: Option<f32>, every: f32| -> Vec<f32> {
            match range {
                Some(range) => {
                    let half = (range / 2.0 / every).floor() as i32;
                    (-half..=half).map(|n| 0.5 + n as f32 * every / range).collect()
                }
                None => vec![0.25, 0.5, 0.75],
            }
        };
        for x in steps(pan_range, 45.0) {
            let p = at([x, 0.0]);
            painter.vline(p.x, field.y_range(), Stroke::new(1.0, if (x - 0.5).abs() < 1e-4 { LINE } else { LINE_FAINT }));
            painter.text(Pos2::new(p.x, field.bottom() + 4.0), Align2::CENTER_TOP, degrees(x, pan_range), mono(TYPE_TAG), MUTE);
        }
        for y in steps(tilt_range, 30.0) {
            let p = at([0.0, y]);
            painter.hline(field.x_range(), p.y, Stroke::new(1.0, LINE_FAINT));
            painter.text(Pos2::new(field.left() - 4.0, p.y), Align2::RIGHT_CENTER, degrees(y, tilt_range), mono(TYPE_TAG), MUTE);
        }
        painter.text(field.left_top() + Vec2::new(6.0, 4.0), Align2::LEFT_TOP, "Tilt", body(TYPE_NOTE), MUTE);
        painter.text(field.right_bottom() - Vec2::new(6.0, 4.0), Align2::RIGHT_BOTTOM, "Pan", body(TYPE_NOTE), MUTE);
        // the picked light's limits: outside them it can't go
        if let Some(i) = self.building.aim_light.and_then(|l| rig.light(l)) {
            let fixture = &rig.fixtures[i];
            let inside = Rect::from_two_pos(
                at([fixture.pan_limits[0], fixture.tilt_limits[0]]),
                at([fixture.pan_limits[1], fixture.tilt_limits[1]]),
            );
            if inside != field {
                crate::widgets::dashed_outline(
                    &painter,
                    &[inside.left_top(), inside.right_top(), inside.right_bottom(), inside.left_bottom(), inside.left_top()],
                );
                painter.text(inside.left_top() + Vec2::new(4.0, 2.0), Align2::LEFT_TOP, "limit", body(TYPE_NOTE), MUTE);
            }
            // its other positions, hollow, by name
            for other in rig.presets.iter().filter(|p| p.id != id) {
                if let Look::Position { aims, .. } = &other.look
                    && let Some(aim) = aims.iter().find(|a| a.light == fixture.id)
                {
                    let p = at([aim.pan, aim.tilt]);
                    painter.rect_stroke(
                        Rect::from_center_size(p, Vec2::splat(10.0)),
                        0.0,
                        Stroke::new(1.0, LINE_STRONG),
                        StrokeKind::Inside,
                    );
                    painter.text(p + Vec2::new(9.0, 0.0), Align2::LEFT_CENTER, &other.name, body(TYPE_NOTE), MUTE);
                }
            }
        }
        for (n, &light) in movers.iter().enumerate() {
            let Some(aim) = self.aim_now(aims, light) else { continue };
            let p = at(aim);
            let picked = self.building.aim_light == Some(light);
            let drafted = self.building.draft.iter().any(|a| a.light == light);
            let dot = Rect::from_center_size(p, Vec2::splat(20.0));
            painter.rect_filled(dot, 0.0, if picked { focus() } else { RAISED });
            if !picked {
                painter.rect_stroke(dot, 0.0, Stroke::new(1.0, if drafted { focus() } else { LIGHT_MOVER }), StrokeKind::Inside);
            }
            painter.text(p, Align2::CENTER_CENTER, (n + 1).to_string(), mono(TYPE_TAG), if picked { GROUND } else { FG });
        }
        // a click picks the light under it; a drag aims the picked one (All: every one by the same move)
        if response.clicked()
            && let Some(p) = response.interact_pointer_pos()
            && let Some(&light) = movers.iter().find(|l| self.aim_now(aims, **l).is_some_and(|a| at(a).distance(p) < 12.0))
        {
            self.building.aim_light = Some(light);
        }
        if response.dragged() {
            let scale = if self.building.fine || ui.input(|i| i.modifiers.shift) { 0.1 } else { 1.0 };
            let delta = response.drag_delta() * scale;
            let by = [delta.x / field.width(), -delta.y / field.height()];
            let moved: Vec<u32> = match self.building.aim_light {
                Some(light) => vec![light],
                None => movers.to_vec(),
            };
            for light in moved {
                let from = self.aim_now(aims, light).unwrap_or([0.5, 0.5]);
                self.aim_draft(rig, light, [from[0] + by[0], from[1] + by[1]]);
            }
        }
        // arrows: a degree (Fine: a tenth) on the picked light
        if response.has_focus() || response.hovered() {
            let step = |range: Option<f32>| range.map_or(0.01, |r| 1.0 / r) * if self.building.fine { 0.1 } else { 1.0 };
            let (dp, dt) = (step(pan_range), step(tilt_range));
            let nudge =
                [(Key::ArrowLeft, [-dp, 0.0]), (Key::ArrowRight, [dp, 0.0]), (Key::ArrowUp, [0.0, dt]), (Key::ArrowDown, [0.0, -dt])]
                    .into_iter()
                    .find(|(key, _)| ui.input(|i| i.key_pressed(*key)))
                    .map(|(_, by)| by);
            if let (Some(by), Some(light)) = (nudge, self.building.aim_light) {
                let from = self.aim_now(aims, light).unwrap_or([0.5, 0.5]);
                self.aim_draft(rig, light, [from[0] + by[0], from[1] + by[1]]);
            }
        }
    }

    /// The docked Lights sheet: each mover's aim ("focus" where it has none), Aim it, Copy to all, Store.
    fn aim_sheet(&mut self, ui: &mut Ui, rig: &mut Rig, aims: &[Aim], movers: &[u32], id: u32) {
        let focused = movers.iter().filter(|l| self.aim_now(aims, **l).is_some()).count();
        crate::widgets::strip(ui, "Lights", &format!("{focused} of {} focused", movers.len()));
        let first = movers.first().and_then(|l| rig.light(*l));
        let (pan_range, tilt_range) =
            first.and_then(|i| rig.mode_of(&rig.fixtures[i])).map_or((None, None), |(d, _)| (d.pan_degrees, d.tilt_degrees));
        let mut missing = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        for &light in movers {
            let name = rig.light(light).map_or(String::new(), |i| rig.fixtures[i].name.clone());
            let aim = self.aim_now(aims, light);
            let tag = match aim {
                Some([pan, tilt]) => format!("{}\t{}", degrees(pan, pan_range), degrees(tilt, tilt_range)),
                None => {
                    missing = missing.or(Some((light, name.clone())));
                    "focus".to_string()
                }
            };
            let shown = tree::Row {
                indent: 10.0,
                swatch: Some(LIGHT_MOVER),
                name: &name,
                tag: &tag,
                picked: self.building.aim_light == Some(light),
                marked: false,
                wrong: aim.is_none(),
                strong: false,
            };
            if tree::row(ui, shown, "light's aim").hint(ui, "desk-aim-row").clicked() {
                self.building.aim_light = Some(light);
            }
        }
        egui::Frame::new().inner_margin(10.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            if let Some((light, name)) = missing {
                ui.label(
                    egui::RichText::new(format!("{name} has no aim here yet. Aim it, then store.")).font(body(TYPE_NOTE)).color(ORANGE),
                );
                if Button::new(&format!("Aim {name}")).show(ui).clicked() {
                    // from where the picked light points, the nearest guess of where it should
                    let from = self.building.aim_light.and_then(|l| self.aim_now(aims, l)).unwrap_or([0.5, 0.5]);
                    self.aim_draft(rig, light, from);
                    self.building.aim_light = Some(light);
                }
            }
            crate::widgets::note(ui, "Store keeps the aims you moved since the last store; the rest keep theirs.");
            ui.horizontal(|ui| {
                let picked = self.building.aim_light.and_then(|l| self.aim_now(aims, l));
                if Button::new("Copy to all").quiet().enabled(picked.is_some()).show(ui).hint(ui, "desk-copy-aim").clicked()
                    && let Some(at) = picked
                {
                    for &light in movers {
                        self.aim_draft(rig, light, at);
                    }
                }
                let drafts = !self.building.draft.is_empty();
                if Button::new("Store").key("⌘↵").default().enabled(drafts).show(ui).hint(ui, "desk-store").clicked() {
                    self.store_aims(rig, id);
                }
            });
        });
        // ⌘↵ stores (the board's ↵ alone renames in Build, as everywhere in the app)
        if !self.building.draft.is_empty()
            && !ui.ctx().text_edit_focused()
            && ui.input(|i| i.key_pressed(Key::Enter) && i.modifiers.command)
        {
            self.store_aims(rig, id);
        }
    }
}

/// A position preset's inspector below its strip: the groups it sets, how a pad glides there, which way.
pub(super) fn position_inspector(
    ui: &mut Ui,
    folded: &mut Vec<&'static str>,
    all: &GroupList,
    groups: &mut Vec<u32>,
    arrive: &mut output::Arrive,
    way_round: &mut output::WayRound,
    can: &[u32],
) {
    sets_groups(ui, folded, all, groups, can, "movers");
    arriving(ui, folded, arrive, "Glide", |ui| {
        way_round_picker(ui, way_round);
        crate::widgets::note(ui, "Used when a pad sends the heads here; inside a move the move's timing wins.");
    });
}

/// Way round: which way pan turns to get somewhere it can reach twice (Q6).
pub(super) fn way_round_picker(ui: &mut Ui, way_round: &mut output::WayRound) {
    use output::WayRound;
    let ways = [
        (WayRound::Shortest, "Shortest"),
        (WayRound::Clockwise, "Clockwise"),
        (WayRound::Anticlockwise, "Anticlockwise"),
        (WayRound::KeepTurning, "Keep turning"),
    ];
    let current = ways.iter().find(|(w, _)| w == way_round).map_or("Shortest", |(_, n)| n);
    let mut chosen = None;
    let width = ui.available_width();
    crate::widgets::picker(ui, "Way round", current, width, |ui| {
        for (way, name) in ways {
            if crate::menu::choice(ui, name, "", way == *way_round) {
                chosen = Some(way);
            }
        }
    })
    .hint(ui, "desk-way-round");
    if let Some(way) = chosen {
        *way_round = way;
    }
}
