//! Own fixture (lights plan P7, L1): a light no built-in or Open Fixture Library file covers, made by
//! hand from Add lights (New own fixture…, or Edit… on one whose maker is empty). Its name, kind, a
//! mover's pan and tilt range, and modes of channels: each channel a feature (or a name of its own),
//! whether it is the fine half of a 16-bit one, where it rests, and for a strobe the range that flashes
//! at known speeds, so the strobe cap can hold it (`output` `dmx/live.rs`; a strobe without one is held
//! at home). Done writes it straight into the rig, where it stays without a light.
//! Not here: wheel and gobo slots, pixel cells, the colour hold; an OFL file has those.
use super::*;
use output::{Channel, FixtureDef, Mode, Slot};

/// The features a channel offers, in the picker's order; Other names its own. No Shutter: a manual's
/// "Shutter" that flashes would pass the strobe cap, which holds only Strobe channels.
const FEATURES: [Feature; 22] = [
    Feature::Dimmer,
    Feature::Red,
    Feature::Green,
    Feature::Blue,
    Feature::White,
    Feature::Amber,
    Feature::Uv,
    Feature::Strobe,
    Feature::Pan,
    Feature::Tilt,
    Feature::ColourWheel,
    Feature::Gobo,
    Feature::GoboSpin,
    Feature::Focus,
    Feature::Speed,
    Feature::Zoom,
    Feature::Iris,
    Feature::Frost,
    Feature::Prism,
    Feature::PrismSpin,
    Feature::Fog,
    Feature::Fan,
];

/// The editor's draft while it is open.
pub(super) struct Own {
    pub(super) definition: FixtureDef,
    /// Each mode's name when the editor opened (None: added since), parallel to the modes, so lights
    /// in a renamed mode follow it.
    was: Vec<Option<String>>,
    /// The mode shown.
    mode: usize,
}

impl Own {
    /// A new one, keyed apart from every definition in the rig.
    pub(super) fn new(rig: &Rig) -> Own {
        let key = (1..).map(|n| format!("own/{n}")).find(|k| !rig.definitions.iter().any(|d| &d.key == k)).unwrap_or_default();
        let definition = FixtureDef {
            key,
            name: "Own fixture".into(),
            modes: vec![Mode { name: "Mode 1".into(), channels: Vec::new() }],
            ..FixtureDef::default()
        };
        Own { was: vec![None], definition, mode: 0 }
    }

    pub(super) fn edit(definition: &FixtureDef) -> Own {
        let mut own = Own { was: definition.modes.iter().map(|m| Some(m.name.clone())).collect(), definition: definition.clone(), mode: 0 };
        // a hand-edited file may hold none, and the editor always shows one
        if own.definition.modes.is_empty() {
            own.definition.modes.push(Mode { name: "Mode 1".into(), channels: Vec::new() });
            own.was.push(None);
        }
        own
    }
}

/// What stops it being kept, in words; None when it can be.
pub(super) fn problem(definition: &FixtureDef) -> Option<String> {
    if definition.name.trim().is_empty() {
        return Some("Give it a name.".into());
    }
    if definition.modes.is_empty() {
        return Some("It needs a mode.".into());
    }
    let mut names = Vec::new();
    for mode in &definition.modes {
        let name = mode.name.trim();
        if name.is_empty() {
            return Some("Every mode needs a name.".into());
        }
        if names.contains(&name) {
            return Some(format!("Two modes are named {name}."));
        }
        names.push(name);
        if mode.channels.is_empty() {
            return Some(format!("{name} has no channels yet."));
        }
        if mode.channels.len() > output::UNIVERSE as usize {
            return Some(format!("{name} has more channels than a universe holds (512)."));
        }
        for (n, channel) in mode.channels.iter().enumerate().map(|(i, c)| (i + 1, c)) {
            let feature = feature_name(&channel.feature);
            if feature.trim().is_empty() {
                return Some(format!("Channel {n} of {name} needs a name."));
            }
            let alike = |other: &&Channel| other.feature == channel.feature && other.cell == channel.cell;
            if mode.channels.iter().filter(alike).filter(|o| o.fine == channel.fine).count() > 1 {
                return Some(format!("{feature} is in {name} twice."));
            }
            if channel.fine && !mode.channels.iter().filter(alike).any(|o| !o.fine) {
                return Some(format!("Channel {n} of {name} is {feature} fine, but no channel is {feature} itself."));
            }
            for slot in &channel.slots {
                if slot.from >= slot.to {
                    return Some(format!("Channel {n} of {name}: its strobe range must run from a lower value to a higher one."));
                }
                // 0 Hz at both ends would read as never flashing, so the cap would never hold it
                if slot.hz.is_none_or(|hz| hz.iter().all(|h| *h <= 0.0)) {
                    return Some(format!("Channel {n} of {name}: say how fast its strobe flashes."));
                }
                if (slot.from..=slot.to).contains(&channel.home) {
                    return Some(format!("Channel {n} of {name} rests inside its strobe range: it would flash at rest."));
                }
            }
        }
    }
    None
}

/// Write it into the rig: in place of the definition with its key, else new. Lights of it follow a
/// renamed mode; those whose mode was deleted take the first.
pub(super) fn keep(rig: &mut Rig, own: &Own) {
    let definition = &own.definition;
    for fixture in rig.fixtures.iter_mut().filter(|f| f.definition == definition.key) {
        let now = own.was.iter().position(|was| was.as_deref() == Some(fixture.mode.as_str())).unwrap_or(0);
        fixture.mode = definition.modes[now].name.clone();
    }
    match rig.definitions.iter_mut().find(|d| d.key == definition.key) {
        Some(old) => *old = definition.clone(),
        None => rig.definitions.push(definition.clone()),
    }
    rig.mend();
}

/// The first of the light's features the mode has none of yet, so channels added one after another
/// read Dimmer, Red, Green, Blue…
fn next_feature(mode: &Mode) -> Feature {
    FEATURES[..7]
        .iter()
        .find(|f| !mode.channels.iter().any(|c| &c.feature == *f))
        .cloned()
        .unwrap_or_else(|| Feature::Other(format!("Channel {}", mode.channels.len() + 1)))
}

/// A byte as a `Value`; true when it moved.
fn byte(ui: &mut Ui, label: &str, value: &mut u8, default: u8, width: f32) -> bool {
    let mut shown = *value as f32;
    let changed = Value::new(label, &mut shown, 0.0..=255.0).integer().default(default as f32).show(ui, width).changed();
    *value = shown.round().clamp(0.0, 255.0) as u8;
    changed
}

/// The editor, drawn as its own dialog over Add lights. Some(true) when Done was pressed with nothing
/// in the way, Some(false) on Cancel or Esc.
pub(super) fn own_dialog(ctx: &egui::Context, own: &mut Own) -> Option<bool> {
    let problem = problem(&own.definition);
    let mut footer = crate::dialog::Footer::new();
    footer.cancel("Cancel").default("Done", true).enabled(problem.is_none());
    if let Some(problem) = &problem {
        footer.note(problem.clone(), ORANGE);
    }
    // the Lights tab shows no Program monitor, so the scrim leaves nothing lit
    let shown = crate::dialog::Dialog::modal("own fixture", "Own fixture", &[])
        .width(640.0f32.min(ctx.content_rect().width() - 40.0))
        .flush()
        .show(ctx, footer, |ui| {
            let definition = &mut own.definition;
            egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                let half = (ui.available_width() - 4.0) / 2.0;
                ui.horizontal(|ui| {
                    crate::widgets::field(ui, &mut definition.name, "Name", half);
                    let kinds = [LightKind::Par, LightKind::Strobe, LightKind::Mover];
                    let at = kinds.iter().position(|k| *k == definition.kind).unwrap_or(0);
                    if let Some(picked) = crate::widgets::segmented(ui, &["Par", "Strobe", "Mover"], at, Some(half)) {
                        definition.kind = kinds[picked];
                    }
                });
                if definition.kind == LightKind::Mover {
                    ui.horizontal(|ui| {
                        for (label, degrees, default) in
                            [("Pan range", &mut definition.pan_degrees, 540.0), ("Tilt range", &mut definition.tilt_degrees, 270.0)]
                        {
                            let mut shown = degrees.unwrap_or(default);
                            Value::new(label, &mut shown, 1.0..=720.0).integer().suffix("°").default(default).show(ui, half / 2.0 - 2.0);
                            *degrees = Some(shown);
                        }
                    });
                    // the head's speed across its whole range, for a move's travel warnings (Decided 12)
                    ui.horizontal(|ui| {
                        for (label, seconds) in [("Pan time", &mut definition.pan_seconds), ("Tilt time", &mut definition.tilt_seconds)] {
                            let mut shown = seconds.unwrap_or(output::GUESSED_SECONDS);
                            let before = shown;
                            Value::new(label, &mut shown, 0.2..=20.0)
                                .suffix(" s")
                                .default(output::GUESSED_SECONDS)
                                .show(ui, half / 2.0 - 2.0);
                            if shown != before {
                                *seconds = Some(shown);
                            }
                        }
                    });
                }
            });
            crate::widgets::strip(ui, "Modes", "");
            egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                own.mode = own.mode.min(definition.modes.len().saturating_sub(1));
                let names: Vec<String> = definition.modes.iter().map(|m| m.name.clone()).collect();
                ui.horizontal(|ui| {
                    let names: Vec<&str> = names.iter().map(String::as_str).collect();
                    if let Some(picked) = crate::widgets::segmented(ui, &names, own.mode, None) {
                        own.mode = picked;
                    }
                    if Button::new("+ Mode").quiet().show(ui).clicked() {
                        // a new mode starts as a copy of the one shown, the usual way modes differ
                        let copy = Mode { name: format!("Mode {}", definition.modes.len() + 1), ..definition.modes[own.mode].clone() };
                        definition.modes.push(copy);
                        own.was.push(None);
                        own.mode = definition.modes.len() - 1;
                    }
                });
                ui.horizontal(|ui| {
                    let width = ui.available_width() - 110.0;
                    crate::widgets::field(ui, &mut definition.modes[own.mode].name, "Mode name", width);
                    let lone = definition.modes.len() == 1;
                    if Button::new("Delete mode").quiet().danger().enabled(!lone).show(ui).clicked() {
                        definition.modes.remove(own.mode);
                        own.was.remove(own.mode);
                        own.mode = own.mode.saturating_sub(1);
                    }
                });
            });
            let mode = &mut definition.modes[own.mode];
            crate::widgets::strip(ui, "Channels", &mode.channels.len().to_string());
            // tall from the start: a dialog growing with each channel re-centres, and + Channel jumps from under the pointer
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                    ui.set_min_height(260.0);
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    let mut gone = None;
                    for (index, channel) in mode.channels.iter_mut().enumerate() {
                        ui.push_id(index, |ui| channel_rows(ui, index, channel, &mut gone));
                    }
                    if let Some(index) = gone {
                        mode.channels.remove(index);
                    }
                    // ids of their own: the rows above come and go, and a click would miss a moved id
                    let scope = egui::UiBuilder::new().scope_id(egui::Id::unique("own add channel"));
                    ui.scope_builder(scope, |ui| {
                        if Button::new("+ Channel").quiet().show(ui).hint(ui, "lights-own").clicked() {
                            let feature = next_feature(mode);
                            mode.channels.push(Channel { feature, cell: 0, fine: false, home: 0, slots: Vec::new() });
                        }
                    });
                });
            });
        });
    if shown.cancelled { Some(false) } else { shown.picked }
}

/// One channel: its number, feature (and own name), Fine, Home and a cross; a strobe's flashing range
/// under it.
fn channel_rows(ui: &mut Ui, index: usize, channel: &mut Channel, gone: &mut Option<usize>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let (number, _) = ui.allocate_exact_size(Vec2::new(24.0, ROW), Sense::hover());
        ui.painter().text(number.left_center(), Align2::LEFT_CENTER, format!("{}", index + 1), mono(11.0), MUTE);
        let current = if matches!(channel.feature, Feature::Other(_)) { "Other".to_string() } else { feature_name(&channel.feature) };
        let mut chosen = None;
        crate::widgets::picker(ui, "Feature", &current, 190.0, |ui| {
            for feature in &FEATURES {
                if crate::menu::choice(ui, &feature_name(feature), "", &channel.feature == feature) {
                    chosen = Some(feature.clone());
                }
            }
            if crate::menu::choice(ui, "Other", "", matches!(channel.feature, Feature::Other(_))) {
                chosen = Some(Feature::Other(String::new()));
            }
        });
        if let Some(feature) = chosen.filter(|f| *f != channel.feature) {
            channel.feature = feature;
            // only a strobe has a flashing range here
            channel.slots.clear();
        }
        if let Feature::Other(name) = &mut channel.feature {
            crate::widgets::field(ui, name, "Its name", 120.0);
        }
        if Button::new("Fine").toggle(channel.fine).show(ui).clicked() {
            channel.fine = !channel.fine;
        }
        byte(ui, "Home", &mut channel.home, 0, 110.0);
        if Button::icon(crate::icons::Icon::Cross, "Remove channel").quiet().show(ui).clicked() {
            *gone = Some(index);
        }
    });
    if channel.feature != Feature::Strobe || channel.fine {
        return;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.add_space(28.0);
        let flashes = !channel.slots.is_empty();
        if Button::new("Flashes").toggle(flashes).show(ui).hint(ui, "lights-own-strobe").clicked() {
            channel.slots = if flashes {
                Vec::new()
            } else {
                // a common layout: closed and open below 10, flashing slow to fast above
                vec![Slot { from: 10, to: 255, name: "Strobe".into(), colour: None, hz: Some([1.0, 20.0]) }]
            };
        }
        if let Some(slot) = channel.slots.first_mut() {
            byte(ui, "From", &mut slot.from, 10, 90.0);
            byte(ui, "To", &mut slot.to, 255, 90.0);
            let [at_from, at_to] = slot.hz.get_or_insert([1.0, 20.0]);
            Value::new("Hz at from", at_from, 0.0..=50.0).decimals(1).default(1.0).show(ui, 110.0);
            Value::new("Hz at to", at_to, 0.0..=50.0).decimals(1).default(20.0).show(ui, 110.0);
        } else {
            crate::widgets::note(ui, "Held at Home: the strobe cap can't tell its speed.");
        }
    });
}
