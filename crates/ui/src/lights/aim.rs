//! Aim (board EasyAim, user 2026-12-01): spots on the left (position presets, named places in the room),
//! one head at a time in the middle, what the spots give on the right. The head being aimed is lit alone
//! in open white and the other movers of the spot are dark, held through `Rigging::held` as a mapped
//! input holds a feature (so the LIGHTS HELD chip shows); `App::lights_tend` lets go off Aim. An aim
//! moved is a draft on the head until ⇥ stores it and goes to the next head, as Build's focusing does.
use super::*;
use build::Item;
use output::Look;

/// The features the view holds to light one head alone: level and open white.
const LIGHT: [Feature; 5] = [Feature::Dimmer, Feature::Red, Feature::Green, Feature::Blue, Feature::White];

/// A new spot on the movers (their kind's group, else every group that pans or tilts); returns its id.
pub(super) fn new_spot(rig: &mut Rig) -> u32 {
    let movers = rig.groups.iter().find(|g| g.kind == Some(LightKind::Mover)).map(|g| vec![g.id]);
    let groups = movers.unwrap_or_else(|| build::groups_with(rig, build::moves_head));
    let names: Vec<String> = rig.presets.iter().map(|p| p.name.clone()).collect();
    let name = (1..).map(|n| format!("Spot {n}")).find(|n| !names.contains(n)).expect("a free name");
    let id = output::fresh_id();
    let look = Look::Position { aims: Vec::new(), way_round: output::WayRound::Shortest };
    rig.presets.push(output::Preset { id, name, groups, arrive: output::Arrive::Fade(1.0), look });
    // on a pad of the Spots row at once, so Play live has it (board EasyPlay)
    build::put_on_pad(rig, output::PadRow::Position, output::Does::Preset(id));
    id
}

/// The spots: every position preset, in the rig's order.
fn spots(rig: &Rig) -> Vec<(u32, String, Vec<output::Aim>, Vec<u32>)> {
    rig.presets
        .iter()
        .filter_map(|p| match &p.look {
            Look::Position { aims, .. } => Some((p.id, p.name.clone(), aims.clone(), p.groups.clone())),
            _ => None,
        })
        .collect()
}

impl Rigging {
    pub(super) fn aim(&mut self, ui: &mut Ui, show: &Show, setup: &Setup, rig: &mut Rig) {
        let _ = show;
        // Show mode: nothing lit alone, nothing aimed, as Build is locked (EdgeCases board)
        self.building.locked = setup.show_mode;
        // set again below while a head is shown
        self.building.aiming = false;
        let all = spots(rig);
        self.building.spot = self.building.spot.filter(|s| all.iter().any(|(id, ..)| id == s)).or(all.first().map(|(id, ..)| *id));
        // a draft belongs to the spot it was aimed for
        if self.building.draft_for != self.building.spot {
            self.drop_drafts(rig);
            self.building.draft_for = self.building.spot;
        }
        crate::shell::columns(
            self,
            ui,
            &mut *rig,
            crate::shell::Sides::new("Spots", "Spots give").left_second(),
            |tab, ui, rig| tab.spot_list(ui, rig),
            |tab, ui, rig| tab.spots_give(ui, rig),
            |tab, ui, rig| tab.aim_middle(ui, rig),
        );
        self.apply_item_rename(rig);
    }

    /// The left column: SPOTS, each with how many of its heads are aimed; + Spot.
    fn spot_list(&mut self, ui: &mut Ui, rig: &mut Rig) {
        let all = spots(rig);
        let count = all.len().to_string();
        let header = crate::widgets::strip(ui, "Spots", &count);
        let mut bar = crate::widgets::StripBar::new(ui, crate::widgets::strip_room_before(ui, header, "Spots", &count), 4.0);
        let add = bar.add("new spot", |ui| Button::new("New spot").quiet().height(18.0).show(ui).hint(ui, "desk-new-spot"));
        if add.is_some_and(|r| r.clicked()) {
            self.add_spot(rig);
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        for (id, name, aims, groups) in &all {
            if let Some((Item::Preset(renaming), typed)) = &mut self.building.renaming
                && renaming == id
            {
                let mut done = false;
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    done = crate::widgets::draft_field(ui, typed, "Spot name", ui.available_width() - 10.0);
                });
                if done {
                    let typed = typed.trim().to_string();
                    if !typed.is_empty() {
                        self.building.renamed_to = Some((Item::Preset(*id), typed));
                    }
                    self.building.renaming = None;
                }
                continue;
            }
            let movers = Self::aimed(rig, groups);
            let aimed = movers.iter().filter(|l| aims.iter().any(|a| a.light == **l)).count();
            let tag = format!("{aimed} of {}", movers.len());
            let shown = tree::Row {
                indent: 10.0,
                swatch: Some(LIGHT_MOVER),
                name,
                tag: &tag,
                picked: self.building.spot == Some(*id),
                marked: false,
                wrong: false,
                strong: false,
            };
            let response = tree::row(ui, shown, "spot").hint(ui, "desk-spot");
            if response.clicked() {
                self.building.spot = Some(*id);
                self.building.aim_light = None;
            }
            if response.double_clicked() {
                self.building.renaming = Some((Item::Preset(*id), name.clone()));
            }
        }
        if all.is_empty() {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| crate::widgets::note(ui, "No spots yet."));
        }
    }

    fn add_spot(&mut self, rig: &mut Rig) {
        let id = new_spot(rig);
        self.building.spot = Some(id);
        self.building.aim_light = None;
        self.building.renaming = rig.preset(id).map(|p| (Item::Preset(id), p.name.clone()));
    }

    /// The right column: what the spots give, by how many there are, and the way to Build.
    fn spots_give(&mut self, ui: &mut Ui, rig: &Rig) {
        let count = spots(rig).len();
        crate::widgets::strip(ui, "Spots give", "");
        egui::Frame::new().inner_margin(10.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (need, when, moves) in [
                (1, "One spot", "Circle, Figure 8, Fan and Ballyhoo round it"),
                (2, "Two spots", "A sweep from one to the other and back"),
                (3, "Three or more", "Your own path through them"),
            ] {
                let reached = count >= need;
                let fade = |c: Color32| if reached { c } else { c.gamma_multiply(0.45) };
                ui.label(egui::RichText::new(when).font(medium(TYPE_GROUP)).color(fade(DIM)));
                ui.label(egui::RichText::new(moves).font(body(TYPE_TEXT)).color(fade(FG)));
                ui.add_space(6.0);
            }
            if Button::new("Try them in Build").show(ui).hint(ui, "desk-to-build").clicked() {
                self.desk = Desk::Build;
            }
        });
    }

    /// The middle: the views' strip, then the head being aimed, its field and the way on.
    fn aim_middle(&mut self, ui: &mut Ui, rig: &mut Rig) {
        self.desk_strip(ui, false);
        let area = build::bounded(ui);
        ui.painter().rect_filled(area, 0.0, STAGE);
        let has_movers = rig.fixtures.iter().any(|f| rig.mode_of(f).is_some_and(|(_, m)| build::moves_head(m)));
        if self.building.locked {
            // mid-show no head may go dark or swing for aiming
            self.drop_solo();
            self.drop_drafts(rig);
            let page = crate::widgets::Stage {
                title: "Show mode is on",
                sentence: "Aiming is locked: it would light one head alone and darken the others. Play live still plays.",
                button: None,
                lands: &[],
                sketch_height: 0.0,
            };
            page.show(ui, area, |_, _| {});
            return;
        }
        let Some(spot) = self.building.spot.filter(|_| has_movers) else {
            self.drop_solo();
            let (title, sentence, button) = if has_movers {
                (
                    "Name a spot",
                    "A spot is a place in the room: the crowd, the DJ, the ceiling. Every head is aimed at it once.",
                    "New spot",
                )
            } else {
                ("No moving heads", "Aim is for lights that pan and tilt. Add a moving head in Rig.", "Go to Rig")
            };
            let page = crate::widgets::Stage { title, sentence, button: Some(button), lands: &[], sketch_height: 0.0 };
            let answer = page.show(ui, area, |_, _| {});
            if answer.pressed || answer.enter {
                if has_movers { self.add_spot(rig) } else { self.desk = Desk::Rig }
            }
            return;
        };
        let Some((_, name, aims, groups)) = spots(rig).into_iter().find(|(id, ..)| *id == spot) else { return };
        let movers = Self::aimed(rig, &groups);
        if movers.is_empty() {
            self.drop_solo();
            let page = crate::widgets::Stage {
                title: "No heads on this spot",
                sentence: "Its groups have no lights that pan or tilt. Pick its groups in Build.",
                button: None,
                lands: &[],
                sketch_height: 0.0,
            };
            page.show(ui, area, |_, _| {});
            return;
        }
        let current = self
            .building
            .aim_light
            .filter(|l| movers.contains(l))
            .or_else(|| movers.iter().copied().find(|l| !aims.iter().any(|a| a.light == *l)))
            .unwrap_or(movers[0]);
        self.building.aim_light = Some(current);
        self.solo(rig, current, &movers);
        let at = movers.iter().position(|l| *l == current).unwrap_or(0);
        let head_name = |l: u32| rig.light(l).map_or(String::new(), |i| rig.fixtures[i].name.clone());
        let mut ui = ui.new_child(
            egui::UiBuilder::new().max_rect(area.shrink2(Vec2::new(16.0, 12.0))).layout(egui::Layout::top_down(egui::Align::Center)),
        );
        ui.label(egui::RichText::new(format!("Aim {} at {name}", head_name(current))).font(semibold(TYPE_EMPTY_TITLE)).color(FG));
        ui.label(
            egui::RichText::new("It is on alone in open white; the other heads are dark, so you can tell which beam is yours.")
                .font(body(TYPE_TEXT))
                .color(DIM),
        );
        ui.add_space(6.0);
        // the heads in turn: a click aims another
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let width = movers.len() as f32 * 110.0;
            ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
            for &light in &movers {
                let done = aims.iter().any(|a| a.light == light);
                let label = format!("{}{}", head_name(light), if done { "  aimed" } else { "" });
                if Button::new(&label).picked(light == current).show(ui).hint(ui, "desk-aim-head").clicked() {
                    self.building.aim_light = Some(light);
                }
            }
        });
        ui.add_space(6.0);
        let field_height = (ui.available_height() - 44.0).max(160.0);
        let width = ui.available_width().min(field_height * 1.6);
        let (field, _) = ui.allocate_exact_size(Vec2::new(width, field_height), Sense::hover());
        let mut field_ui = ui.new_child(egui::UiBuilder::new().max_rect(field).layout(egui::Layout::top_down(egui::Align::Min)));
        self.aim_field(&mut field_ui, rig, &aims, &[current], spot);
        ui.add_space(8.0);
        let previous = at.checked_sub(1).map(|p| movers[p]);
        let mirrored = previous.and_then(|p| self.aim_now(&aims, p));
        let mut next = false;
        ui.horizontal(|ui| {
            let width = 420.0;
            ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
            let same = previous.map_or_else(|| "Same as the last, mirrored".to_string(), |p| format!("Same as {}, mirrored", head_name(p)));
            if Button::new(&same).enabled(mirrored.is_some()).show(ui).hint(ui, "desk-aim-mirrored").clicked()
                && let Some([pan, tilt]) = mirrored
            {
                self.aim_draft(rig, current, [1.0 - pan, tilt]);
            }
            if Button::new("Skip").quiet().show(ui).hint(ui, "desk-aim-skip").clicked() {
                self.drop_drafts(rig);
                self.building.aim_light = movers.get(at + 1).copied().or(Some(current));
            }
            next = Button::new("Store, next head").key("⇥").default().show(ui).hint(ui, "desk-aim-next").clicked();
        });
        // ⇥ as the board has it: taken from egui's focus moves while Aim shows a head
        // not on a key repeat, which would walk through every head; egui's focus move is called off before
        // anything draws (`hold_tab`), so ⇥ never lands the focus ring on a widget
        self.building.aiming = true;
        let tab = !ui.ctx().text_edit_focused()
            && ui.input(|i| {
                i.events.iter().any(
                    |e| matches!(e, egui::Event::Key { key: Key::Tab, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none()),
                )
            });
        next |= tab;
        if next {
            self.store_and_next(rig, spot, &movers, at);
        }
    }

    /// The draft (if any) stored into the spot, then the next head; the last one says the spot is done.
    fn store_and_next(&mut self, rig: &mut Rig, spot: u32, movers: &[u32], at: usize) {
        if !self.building.draft.is_empty() {
            self.store_aims(rig, spot);
        }
        match movers.get(at + 1) {
            Some(next) => self.building.aim_light = Some(*next),
            None => {
                let name = rig.preset(spot).map_or(String::new(), |p| p.name.clone());
                self.say(Ok(format!("Every head is aimed at {name}. ⌘Z undoes.")));
            }
        }
    }

    /// Light `current` alone among `movers`: its level and white full, the others' at 0, held on the heads.
    fn solo(&mut self, rig: &Rig, current: u32, movers: &[u32]) {
        let places: Vec<usize> = movers.iter().filter_map(|l| rig.light(*l)).collect();
        let lit = rig.light(current);
        let mut held = engine::lock(&self.held);
        let solo = &self.building.solo;
        held.retain(|h| !(solo.contains(&h.light) && LIGHT.contains(&h.feature)));
        for &place in &places {
            let Some((_, mode)) = rig.mode_of(&rig.fixtures[place]) else { continue };
            for feature in LIGHT.iter().filter(|f| build::has(mode, f)) {
                held.push(output::Held { light: place, feature: feature.clone(), value: if Some(place) == lit { 1.0 } else { 0.0 } });
            }
        }
        drop(held);
        self.building.solo = places;
    }

    /// At the frame's start, before any widget: a plain ⇥ while Aim shows a head calls off egui's focus
    /// move (it gives focus to the first widget that asks, as they draw), so the ⇥ is the head's alone.
    pub(crate) fn hold_tab(&self, ctx: &egui::Context, on_tab: bool) {
        if !(on_tab && self.desk == Desk::Aim && self.building.aiming) || ctx.text_edit_focused() {
            return;
        }
        let tab = ctx.input(|i| {
            i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Tab, pressed: true, modifiers, .. } if modifiers.is_none()))
        });
        if tab {
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
    }

    /// The heads let go of: their light back to the show.
    pub(crate) fn drop_solo(&mut self) {
        if self.building.solo.is_empty() {
            return;
        }
        let solo = std::mem::take(&mut self.building.solo);
        engine::lock(&self.held).retain(|h| !(solo.contains(&h.light) && LIGHT.contains(&h.feature)));
    }
}
