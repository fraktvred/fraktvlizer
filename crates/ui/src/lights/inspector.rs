//! The picked light: its name and fixture, where it is patched, where it takes its colour, how its
//! colours match the screens and how its light goes out. Sections fold as Output's do.
use super::*;

/// A whole-number field for a value kept as u16.
fn whole(ui: &mut Ui, name: &str, value: &mut u16, range: std::ops::RangeInclusive<u16>, width: f32) {
    let mut shown = *value as f32;
    let range = *range.start() as f32..=*range.end() as f32;
    Value::new(name, &mut shown, range)
        .integer()
        .default(1.0)
        .show(ui, width)
        .hint_with(ui, || crate::widgets::value_info(name, format!("{}", *value)));
    *value = shown.round() as u16;
}

/// A 0..1-ish field.
fn number(ui: &mut Ui, name: &str, value: &mut f32, range: std::ops::RangeInclusive<f32>, default: f32, width: f32) {
    let shown = *value;
    Value::new(name, value, range)
        .default(default)
        .show(ui, width)
        .hint_with(ui, || crate::widgets::value_info(name, format!("{shown:.2}")));
}

/// A read-only value box, as the board's Channels and Ends at.
fn readout(ui: &mut Ui, name: &str, value: &str, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, ROW), Sense::hover());
    let painter = ui.painter();
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
    painter.text(rect.left_center() + Vec2::new(7.0, 0.0), Align2::LEFT_CENTER, name, body(12.0), MUTE);
    painter.text(rect.right_center() - Vec2::new(7.0, 0.0), Align2::RIGHT_CENTER, value, mono(11.0), MUTE);
}

/// Two controls side by side, each half the width.
fn pair(ui: &mut Ui, left: impl FnOnce(&mut Ui, f32), right: impl FnOnce(&mut Ui, f32)) {
    let half = (ui.available_width() - 4.0) / 2.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        left(ui, half);
        right(ui, half);
    });
}

const SAMPLES: [&str; 3] = ["Point", "Area", "Line"];

impl Rigging {
    pub(super) fn inspector(&mut self, ui: &mut Ui, setup: &Setup, rig: &mut Rig) {
        let header = crate::widgets::strip(ui, "Light", if self.picked.is_empty() { "none picked" } else { "" });
        let Some(&index) = self.picked.first() else {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                crate::widgets::note(ui, "Pick a light in the list or on the picture.");
            });
            return;
        };
        let mut bar = crate::widgets::StripBar::new(ui, crate::widgets::strip_room(ui, header, crate::widgets::named("Light", "")), 4.0);
        let remove = bar.add("remove", |ui| Button::new("Remove").quiet().height(18.0).show(ui).hint(ui, "lights-remove"));
        if self.picked.len() > 1 {
            bar.add("more", |ui| ui.label(egui::RichText::new(format!("+{} picked", self.picked.len() - 1)).font(body(11.0)).color(MUTE)));
        }
        let remove = remove.is_some_and(|r| r.clicked());
        if remove && setup.show_mode {
            return self.say(Err("Show mode is on: the lights are locked until you turn it off in Output".into()));
        }
        if remove {
            let count = remove_picked(rig, &mut self.picked);
            return self.say(Ok(format!("Removed {}", lights(count))));
        }
        let mode = rig.mode_of(&rig.fixtures[index]).map(|(d, m)| (d.clone(), m.clone()));
        let colour = swatch(rig, &rig.fixtures[index]);
        let footprint = rig.footprint(&rig.fixtures[index]);
        let on_line = rig.fixtures[index].line.map(|id| rig.on_line(id).len());
        let fix = clash_fix(rig, index).filter(|_| rig.clashes().iter().any(|c| c.fixtures.contains(&index)));
        let fixture = &mut rig.fixtures[index];
        egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
            ui.horizontal(|ui| {
                let width = ui.available_width() - 26.0;
                crate::widgets::field(ui, &mut fixture.name, "Name", width).hint(ui, "lights-name");
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(ROW), Sense::hover());
                ui.painter().rect_filled(rect.shrink(6.0), 0.0, colour);
            });
            let width = ui.available_width();
            let current = mode.as_ref().map_or(format!("Missing: {}", fixture.definition), |(d, _)| d.name.clone());
            let mut chosen: Option<(String, String)> = None;
            crate::widgets::picker(ui, "Fixture", &current, width, |ui| {
                for definition in &setup.rig.definitions {
                    if crate::menu::choice(ui, &definition.name, &definition.maker, definition.key == fixture.definition) {
                        chosen = definition.modes.first().map(|m| (definition.key.clone(), m.name.clone()));
                    }
                }
            })
            .hint(ui, "lights-fixture");
            if let Some((key, mode)) = chosen {
                (fixture.definition, fixture.mode) = (key, mode);
            }
            match &mode {
                Some((definition, mode)) => {
                    let mut picked_mode: Option<String> = None;
                    pair(
                        ui,
                        |ui, half| {
                            crate::widgets::picker(ui, "Mode", &format!("{} ch", mode.channels.len()), half, |ui| {
                                for other in &definition.modes {
                                    if crate::menu::choice(
                                        ui,
                                        &other.name,
                                        &format!("{} ch", other.channels.len()),
                                        other.name == mode.name,
                                    ) {
                                        picked_mode = Some(other.name.clone());
                                    }
                                }
                            })
                            .hint(ui, "lights-mode");
                        },
                        |ui, half| {
                            let cells = mode.channels.iter().map(|c| c.cell + 1).max().unwrap_or(1);
                            readout(ui, "Pixels", &cells.to_string(), half);
                        },
                    );
                    if let Some(name) = picked_mode {
                        fixture.mode = name;
                    }
                }
                None => crate::widgets::note(
                    ui,
                    "Its fixture is not in this output setup, so it sends nothing. It still holds its first channel.",
                ),
            }
        });
        self.features(ui, rig, index, setup.show_mode);
        let fixture = &mut rig.fixtures[index];
        let place = address(fixture.universe, fixture.address);
        if crate::mapping::section(ui, &mut self.folded, "Patch", &format!("{place}\t{footprint} ch"), |ui| {
            if let Some(free) = fix
                && Button::new(&format!("Move to {}", address(fixture.universe, free)))
                    .height(18.0)
                    .show(ui)
                    .hint(ui, "lights-clash")
                    .clicked()
            {
                fixture.address = free;
            }
        }) {
            egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                pair(
                    ui,
                    |ui, w| whole(ui, "Universe", &mut fixture.universe, 1..=32767, w),
                    |ui, w| whole(ui, "Address", &mut fixture.address, 1..=output::UNIVERSE, w),
                );
                let last = (fixture.address + footprint - 1).min(output::UNIVERSE);
                pair(
                    ui,
                    |ui, w| readout(ui, "Channels", &footprint.to_string(), w),
                    |ui, w| readout(ui, "Ends at", &address(fixture.universe, last), w),
                );
            });
        }
        let kind = match fixture.sample {
            Sample::Point(_) => 0,
            Sample::Area(_) => 1,
            Sample::Line { .. } => 2,
        };
        let mut reverse = false;
        if crate::mapping::section(ui, &mut self.folded, "Takes colour from", SAMPLES[kind], |_| {}) {
            egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                let width = ui.available_width();
                if let Some(picked) = crate::widgets::segmented(ui, &SAMPLES, kind, Some(width)) {
                    fixture.sample = resampled(fixture.sample, picked);
                }
                match (&mut fixture.sample, on_line) {
                    (_, Some(count)) => crate::widgets::note(
                        ui,
                        format!("On a line of {count}: its place follows the line's ends. Drag it alone to take it out."),
                    ),
                    (Sample::Point(at), None) => {
                        let [x, y] = at;
                        pair(ui, |ui, w| number(ui, "X", x, -1.0..=2.0, 0.5, w), |ui, w| number(ui, "Y", y, -1.0..=2.0, 0.5, w));
                    }
                    (Sample::Area([x, y, w, h]), None) => {
                        pair(
                            ui,
                            |ui, half| number(ui, "X", x, -1.0..=2.0, 0.0, half),
                            |ui, half| number(ui, "Y", y, -1.0..=2.0, 0.0, half),
                        );
                        pair(
                            ui,
                            |ui, half| number(ui, "Width", w, 0.0..=3.0, 0.1, half),
                            |ui, half| number(ui, "Height", h, 0.0..=3.0, 0.1, half),
                        );
                    }
                    (Sample::Line { from, to }, None) => {
                        let [fx, fy] = from;
                        pair(
                            ui,
                            |ui, w| number(ui, "From X", fx, -1.0..=2.0, 0.1, w),
                            |ui, w| number(ui, "From Y", fy, -1.0..=2.0, 0.5, w),
                        );
                        let [tx, ty] = to;
                        pair(ui, |ui, w| number(ui, "To X", tx, -1.0..=2.0, 0.9, w), |ui, w| number(ui, "To Y", ty, -1.0..=2.0, 0.5, w));
                    }
                }
                let take = fixture.take;
                pair(
                    ui,
                    |ui, w| number(ui, "Spread", &mut fixture.spread, 0.0..=1.0, 0.3, w),
                    |ui, w| {
                        crate::widgets::picker(ui, "Take", take_name(take), w, |ui| {
                            for option in [output::Take::Average, output::Take::Brightest] {
                                if crate::menu::choice(ui, take_name(option), "", take == option) {
                                    fixture.take = option;
                                }
                            }
                        })
                        .hint(ui, "lights-take");
                    },
                );
                if (matches!(fixture.sample, Sample::Line { .. }) || on_line.is_some())
                    && Button::new("Reverse").show(ui).hint(ui, "lights-reverse").clicked()
                {
                    reverse = true;
                }
            });
        }
        let [r, g, b] = fixture.colour_match;
        if crate::mapping::section(ui, &mut self.folded, "Colour match", &format!("R {r:.2}\tG {g:.2}\tB {b:.2}"), |_| {}) {
            egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                let third = (ui.available_width() - 8.0) / 3.0;
                ui.horizontal(|ui| {
                    for (name, gain) in ["Red", "Green", "Blue"].into_iter().zip(fixture.colour_match.iter_mut()) {
                        number(ui, name, gain, 0.0..=1.0, 1.0, third);
                    }
                });
                let white = mode.as_ref().is_some_and(|(_, m)| m.channels.iter().any(|c| c.feature == Feature::White));
                let words = if white { "white takes the part common to R, G and B" } else { "none on this light" };
                readout(ui, "White, amber, UV", words, ui.available_width());
            });
        }
        let curve = fixture.curve;
        let summary = format!("Trim {:.2}\t{}", fixture.trim, curve_name(curve));
        if crate::mapping::section(ui, &mut self.folded, "Light out", &summary, |_| {}) {
            egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                let width = ui.available_width();
                number(ui, "Trim", &mut fixture.trim, 0.0..=1.0, 1.0, width);
                pair(
                    ui,
                    |ui, w| {
                        crate::widgets::picker(ui, "Curve", curve_name(curve), w, |ui| {
                            for option in [output::Curve::Dimmer, output::Curve::Linear] {
                                if crate::menu::choice(ui, curve_name(option), "", curve == option) {
                                    fixture.curve = option;
                                }
                            }
                        })
                        .hint(ui, "lights-curve");
                    },
                    |ui, w| number(ui, "Smooth", &mut fixture.smooth, 0.0..=1.0, 0.2, w),
                );
                let groups = slice_groups(setup);
                let shown = fixture.group.clone().unwrap_or_else(|| "none".into());
                crate::widgets::picker(ui, "Group", &shown, width, |ui| {
                    if crate::menu::choice(ui, "None", "", fixture.group.is_none()) {
                        fixture.group = None;
                    }
                    for group in &groups {
                        if crate::menu::choice(ui, group, "", fixture.group.as_ref() == Some(group)) {
                            fixture.group = Some(group.clone());
                        }
                    }
                })
                .hint(ui, "lights-group");
                crate::widgets::note(ui, "Trim evens this light out against the rest of the rig. The Lights master is in Perform.");
            });
        }
        if reverse {
            reverse_light(rig, index);
        }
    }
}

/// Turn a light's order round: its line's ends, or its bar's.
pub(super) fn reverse_light(rig: &mut Rig, index: usize) {
    if let Some(id) = rig.fixtures[index].line
        && let Some(line) = rig.lines.iter_mut().find(|l| l.id == id)
    {
        (line.from, line.to) = (line.to, line.from);
        rig.space();
    } else if let Sample::Line { from, to } = &mut rig.fixtures[index].sample {
        std::mem::swap(from, to);
    }
}

/// `sample` as another kind (`SAMPLES` order), round the same middle.
fn resampled(sample: Sample, kind: usize) -> Sample {
    let [x, y] = sample.centre();
    match kind {
        0 => Sample::Point([x, y]),
        1 => Sample::Area([x - 0.05, y - 0.05, 0.1, 0.1]),
        _ => Sample::Line { from: [x - 0.15, y], to: [x + 0.15, y] },
    }
}

fn take_name(take: output::Take) -> &'static str {
    match take {
        output::Take::Average => "Average",
        output::Take::Brightest => "Brightest",
    }
}

fn curve_name(curve: output::Curve) -> &'static str {
    match curve {
        output::Curve::Dimmer => "Dimmer",
        output::Curve::Linear => "Linear",
    }
}

/// Every slice group of every screen, by name.
pub(super) fn slice_groups(setup: &Setup) -> Vec<String> {
    let mut groups: Vec<String> = setup.screens.iter().flat_map(|s| s.slices.iter().filter_map(|slice| slice.group.clone())).collect();
    groups.sort();
    groups.dedup();
    groups
}
