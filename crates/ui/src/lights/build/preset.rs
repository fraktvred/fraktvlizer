//! Colour and beam presets (boards BuildColour, BuildBeam): the lights of the preset's groups as the rig
//! sends them now in the middle, the preset's values on the right. A position preset is `position.rs`.
use super::*;

/// What a colour preset does to a group's lights, in words (the board's notes under each group).
fn colour_note(rig: &Rig, group: u32) -> &'static str {
    let modes: Vec<&output::Mode> =
        rig.group_lights(group).into_iter().filter_map(|i| rig.mode_of(&rig.fixtures[i]).map(|(_, m)| m)).collect();
    let mixes = modes.iter().any(|m| has(m, &Feature::Red));
    let wheel = modes.iter().any(|m| has(m, &Feature::ColourWheel) && !has(m, &Feature::Red));
    match (mixes, wheel) {
        (true, true) => "Mixes the colour; the wheels take the slot nearest it.",
        (true, false) if modes.iter().any(|m| has(m, &Feature::White) || has(m, &Feature::Amber)) => {
            "Mixes the colour; white, amber and UV worked out."
        }
        (true, false) => "Mixes the colour.",
        (false, true) => "A wheel can't mix: the slot nearest the colour.",
        (false, false) => "No colour: not in this preset.",
    }
}

impl Rigging {
    /// The middle of a colour or beam preset: each group it sets, its lights as sent now.
    pub(super) fn preset_lights(&mut self, ui: &mut Ui, _show: &Show, rig: &mut Rig, id: u32) {
        let Some(preset) = rig.preset(id) else { return };
        let sent = engine::lock(&self.sent).clone();
        let beam = matches!(preset.look, Look::Beam { .. });
        egui::ScrollArea::vertical().id_salt("preset lights").auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
                let heading = if beam { "Beams in this preset" } else { "Lights in this preset" };
                crate::widgets::group_heading(ui, heading, "as the rig sends them now");
                if preset.groups.is_empty() {
                    crate::widgets::note(ui, "It sets no group yet: pick the groups it sets on the right.");
                }
                for &group in &preset.groups {
                    let Some(g) = rig.group(group) else { continue };
                    let members = rig.group_lights(group);
                    crate::widgets::group_heading(ui, &g.name, &lights(members.len()));
                    let cells: Vec<Color32> = members.iter().flat_map(|i| shown(rig, &rig.fixtures[*i], &sent)).collect();
                    let width = ui.available_width();
                    let size = Vec2::new(((width - 4.0 * cells.len() as f32) / cells.len().max(1) as f32).clamp(6.0, 40.0), 26.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                        for colour in cells {
                            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                            ui.painter().rect_filled(rect, 0.0, colour);
                            ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
                        }
                    });
                    let note = if beam {
                        let stores = match &preset.look {
                            Look::Beam { values } => values
                                .iter()
                                .filter(|(f, _)| members.iter().any(|i| rig.mode_of(&rig.fixtures[*i]).is_some_and(|(_, m)| has(m, f))))
                                .map(|(f, _)| feature_name(f).to_lowercase())
                                .collect::<Vec<_>>(),
                            _ => Vec::new(),
                        };
                        if stores.is_empty() {
                            "No beam features it stores: untouched.".to_string()
                        } else {
                            format!("Sets {}.", stores.join(", "))
                        }
                    } else {
                        colour_note(rig, group).to_string()
                    };
                    crate::widgets::note(ui, note);
                    ui.add_space(6.0);
                }
            });
        });
    }

    /// The right column of a preset: its name and pads, then what it stores.
    pub(super) fn preset_inspector(&mut self, ui: &mut Ui, show: &Show, rig: &mut Rig, id: u32) {
        let Some(kind) = rig.preset(id).map(|p| p.look.kind()) else { return };
        let title = match kind {
            PresetKind::Colour => "Colour preset",
            PresetKind::Position => "Spot",
            PresetKind::Beam => "Beam preset",
        };
        self.item_strip(ui, rig, title, Item::Preset(id));
        let signals = engine::Signals::default();
        let can_colour = groups_with(rig, takes_colour);
        let can_move = groups_with(rig, moves_head);
        let can_beam = groups_with(rig, |m| Feature::BEAM.iter().any(|f| has(m, f)));
        let wheel_groups: Vec<(u32, String, Vec<String>)> = rig
            .groups
            .iter()
            .filter_map(|g| {
                let slots = g.lights.iter().filter_map(|l| rig.light(*l)).find_map(|i| {
                    let (_, mode) = rig.mode_of(&rig.fixtures[i])?;
                    let wheel = mode.channels.iter().find(|c| c.feature == Feature::ColourWheel && !c.fine)?;
                    Some(wheel.slots.iter().map(|s| s.name.clone()).collect::<Vec<_>>())
                })?;
                Some((g.id, g.name.clone(), slots))
            })
            .collect();
        let all = group_list(rig);
        // beam features some light of the rig has; the rest dim (BuildBeam: "Iris: none of these lights has one")
        let present: Vec<Feature> =
            Feature::BEAM.into_iter().filter(|f| rig.fixtures.iter().any(|x| rig.mode_of(x).is_some_and(|(_, m)| has(m, f)))).collect();
        let Some(at) = rig.presets.iter().position(|p| p.id == id) else { return };
        let folded = &mut self.folded;
        let preset = &mut rig.presets[at];
        // the board's order: what it stores, the groups it sets, how it arrives
        match &mut preset.look {
            Look::Colour { colour, more, extras, wheel } => {
                let detail = if more.is_empty() { String::new() } else { format!("{} colours", more.len() + 1) };
                fold(ui, folded, "Colour", &detail, "", |ui| {
                    let width = ui.available_width();
                    crate::colour_picker::colour_button(
                        ui,
                        ("desk colour", id),
                        colour,
                        &signals,
                        Vec2::new(width, ROW),
                        crate::colour_picker::Offers::VALUES,
                        || Info::new("Colour", "Picks the preset's colour; each light mixes it, a wheel takes its nearest slot."),
                    );
                    // a palette: more colours spread along the lights in their group's order (board EasyBuild)
                    let mut gone = None;
                    for (n, extra) in more.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            crate::colour_picker::colour_button(
                                ui,
                                ("desk colour more", id, n),
                                extra,
                                &signals,
                                Vec2::new(width - ROW - 4.0, ROW),
                                crate::colour_picker::Offers::VALUES,
                                || Info::new("Colour", "One more colour of the palette, spread along the lights after the ones above."),
                            );
                            let remove = Button::new("").with_icon(crate::icons::Icon::Cross).named("Remove colour").quiet();
                            if remove.width(ROW).show(ui).hint(ui, "desk-remove-colour").clicked() {
                                gone = Some(n);
                            }
                        });
                    }
                    if let Some(n) = gone {
                        more.remove(n);
                    }
                    if Button::new("Add colour").quiet().show(ui).hint(ui, "desk-add-colour").clicked() {
                        more.push(more.last().cloned().unwrap_or_else(|| colour.clone()));
                    }
                });
                let mixed = if extras.is_some() { "Set by hand" } else { "Worked out" };
                fold(ui, folded, "White, amber, UV", "", mixed, |ui| {
                    let width = ui.available_width();
                    let by_hand = extras.is_some() as usize;
                    if let Some(picked) = crate::widgets::segmented(ui, &["Worked out", "Set by hand"], by_hand, Some(width)) {
                        *extras = (picked == 1).then_some([0.0; 3]);
                    }
                    match extras {
                        Some([white, amber, uv]) => {
                            for (label, value) in [("White", white), ("Amber", amber), ("UV", uv)] {
                                Value::new(label, value, 0.0..=1.0).default(0.0).percent().show(ui, width);
                            }
                        }
                        None => crate::widgets::note(ui, "Worked out from the colour, so a deep red stays deep on RGBWAU pars."),
                    }
                });
                sets_groups(ui, folded, &all, &mut preset.groups, &can_colour, "colour");
                for (group, name, slots) in wheel_groups.iter().filter(|(g, ..)| preset.groups.contains(g)) {
                    let lights_of = all.iter().find(|(g, ..)| g == group).map(|(.., l)| l.clone()).unwrap_or_default();
                    let current = lights_of.first().and_then(|l| wheel.iter().find(|(w, _)| w == l)).map(|(_, s)| *s as usize + 1);
                    let mut options: Vec<&str> = vec!["Nearest"];
                    options.extend(slots.iter().map(String::as_str));
                    let shown = current.unwrap_or(0).min(options.len() - 1);
                    let mut chosen = None;
                    fold(ui, folded, "Colour wheels", name, options[shown], |ui| {
                        let width = ui.available_width();
                        crate::widgets::picker(ui, "Slot", options[shown], width, |ui| {
                            for (n, option) in options.iter().enumerate() {
                                if crate::menu::choice(ui, option, "", n == shown) {
                                    chosen = Some(n);
                                }
                            }
                        })
                        .hint(ui, "desk-wheel-slot");
                        crate::widgets::note(ui, "A wheel can't mix: it takes the slot nearest the colour, or the one you pick here.");
                    });
                    if let Some(n) = chosen {
                        wheel.retain(|(l, _)| !lights_of.contains(l));
                        if n > 0 {
                            wheel.extend(lights_of.iter().map(|l| (*l, (n - 1) as u8)));
                        }
                    }
                }
                arriving(ui, folded, &mut preset.arrive, "Fade", |_| {});
            }
            Look::Beam { values } => {
                let stores = format!("{} of {}", values.len(), Feature::BEAM.len());
                fold(ui, folded, "Stores", &stores, &stores, |ui| {
                    let width = ui.available_width();
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                        for feature in Feature::BEAM {
                            let on = values.iter().any(|(f, _)| *f == feature);
                            let name = feature_name(&feature);
                            if Button::new(&name).toggle(on).enabled(on || present.contains(&feature)).show(ui).clicked() {
                                match values.iter().position(|(f, _)| *f == feature) {
                                    Some(at) => _ = values.remove(at),
                                    None => values.push((feature, 0.5)),
                                }
                            }
                        }
                    });
                    crate::widgets::note(ui, "What it doesn't store stays as it was, so it goes on top of any other look.");
                    for (feature, value) in values.iter_mut() {
                        let name = feature_name(feature);
                        Value::new(&name, value, 0.0..=1.0).default(0.5).percent().show(ui, width);
                    }
                });
                sets_groups(ui, folded, &all, &mut preset.groups, &can_beam, "beam");
                arriving(ui, folded, &mut preset.arrive, "Fade", |_| {});
            }
            Look::Position { way_round, .. } => {
                position::position_inspector(ui, folded, &all, &mut preset.groups, &mut preset.arrive, way_round, &can_move)
            }
        }
        let _ = show;
        self.players(ui, rig, Item::Preset(id));
    }
}
