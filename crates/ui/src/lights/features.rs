//! The picked light's features (Lights M7): each feature
//! with what drives it in words (Picture, Fixed, or a Modulator by its source's name), the picked
//! feature's own controls, and a moving head's Hung and limits with Test limits. Drivers are setup
//! edits; a mapped input holding a feature (`output::Held`) is live and shown, with a way to let go.
use super::*;
use output::{Driver, FeatureDriver, Held, Mode};

/// Where a feature row's driver dropdown starts and how wide it is: room for "Colour wheel" before it.
const DRIVER_AT: f32 = 92.0;
const DRIVER_WIDTH: f32 = 92.0;

/// The features the picture can set; the others stay at home or take Fixed / a Modulator.
fn from_picture(feature: &Feature) -> bool {
    matches!(feature, Feature::Dimmer | Feature::Red | Feature::Green | Feature::Blue | Feature::White | Feature::ColourWheel)
}

/// Each feature of a mode once, in channel order (a bar's per-pixel features once, fine bytes left out).
pub(super) fn listed(mode: &Mode) -> Vec<Feature> {
    let mut features: Vec<Feature> = Vec::new();
    for channel in mode.channels.iter().filter(|c| !c.fine) {
        if !features.contains(&channel.feature) {
            features.push(channel.feature.clone());
        }
    }
    features
}

/// What drives `feature` as the sender sees it: the light's own driver, else the picture where it can,
/// else none (its home, shown as Fixed at home).
fn driver_of<'a>(fixture: &'a Fixture, feature: &Feature) -> Option<&'a FeatureDriver> {
    fixture.drivers.iter().find(|d| &d.feature == feature)
}

/// The dropdown's word for a feature's driver: Picture, Fixed, or the modulator's source.
fn driver_word(fixture: &Fixture, feature: &Feature) -> &'static str {
    match driver_of(fixture, feature).map(|d| &d.driver) {
        Some(Driver::Modulator(param)) => crate::params::source_label(param.modulation.as_ref().map(|m| m.source)),
        Some(Driver::Fixed(_)) => "Fixed",
        Some(Driver::Picture) => "Picture",
        None if from_picture(feature) => "Picture",
        None => "Fixed",
    }
}

/// The feature's coarse channel in `mode` (cell 0).
fn channel_of<'a>(mode: &'a Mode, feature: &Feature) -> Option<(usize, &'a output::Channel)> {
    mode.channels.iter().enumerate().find(|(_, c)| &c.feature == feature && !c.fine && c.cell == 0)
}

/// A 0..1 value as the feature reads: a slot's name, degrees for pan and tilt, else the byte.
pub(super) fn reading(definition: &output::FixtureDef, channel: &output::Channel, value: f32) -> String {
    let byte = (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    if let Some(slot) = channel.slots.iter().find(|s| (s.from..=s.to).contains(&byte)) {
        return slot.name.clone();
    }
    match (&channel.feature, definition.pan_degrees, definition.tilt_degrees) {
        // 8 bits have no middle: the byte nearest it (128, +1° on a 540° pan) reads 0°, as it is meant
        (Feature::Pan, Some(_), _) | (Feature::Tilt, _, Some(_)) if (byte as f32 - 127.5).abs() <= 0.5 => "0°".into(),
        (Feature::Pan, Some(range), _) | (Feature::Tilt, _, Some(range)) => format!("{:.0}°", (value - 0.5) * range),
        _ => byte.to_string(),
    }
}

/// A slot's middle as 0..1.
fn slot_value(slot: &output::Slot) -> f32 {
    (slot.from as f32 + slot.to as f32) / 510.0
}

impl Rigging {
    /// The Features, picked feature and Hung and limits sections for light `index`.
    pub(super) fn features(&mut self, ui: &mut Ui, rig: &mut Rig, index: usize, locked: bool) {
        let Some((definition, mode)) = rig.mode_of(&rig.fixtures[index]).map(|(d, m)| (d.clone(), m.clone())) else { return };
        let features = listed(&mode);
        if features.is_empty() {
            return;
        }
        if self.feature.as_ref().is_none_or(|f| !features.contains(f)) {
            self.feature = features.first().cloned();
        }
        // nothing sent to this universe yet (no bridge, the sender not running): the homes, not zeros
        let sent = {
            let sent = engine::lock(&self.sent);
            let universe = rig.fixtures[index].universe;
            sent.universes.iter().any(|(n, _)| *n == universe).then(|| sent.universe(universe))
        };
        let held: Vec<Held> = engine::lock(&self.held).iter().filter(|h| h.light == index).cloned().collect();
        let driven = rig.fixtures[index].drivers.len();
        let summary = if driven == 0 { "as a new light".to_string() } else { format!("{driven} set by hand") };
        if crate::mapping::section(ui, &mut self.folded, "Features", &summary, |_| {}) {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(0, 4)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (at, feature) in features.iter().enumerate() {
                    let now = channel_of(&mode, feature).map(|(at, channel)| {
                        let byte =
                            sent.map_or(channel.home, |sent| sent.get(rig.fixtures[index].address as usize - 1 + at).copied().unwrap_or(0));
                        reading(&definition, channel, byte as f32 / 255.0)
                    });
                    let holding = held.iter().any(|h| &h.feature == feature);
                    let home = channel_of(&mode, feature).map_or(0.5, |(_, c)| c.home as f32 / 255.0);
                    let row = Row { feature, now: now.unwrap_or_default(), holding, home, locked };
                    let rect = self.feature_row(ui, &mut rig.fixtures[index], row);
                    self.spots.push((rect, crate::controls::Target::LightFeature { light: index, feature: at }));
                }
            });
            egui::Frame::new().inner_margin(egui::Margin { left: 10, right: 10, top: 0, bottom: 8 }).show(ui, |ui| {
                crate::widgets::note(ui, "A new light takes colour and dimmer from the Picture; everything else stays at home.");
            });
        }
        let Some(feature) = self.feature.clone() else { return };
        // headed by the feature it edits, folded as "Feature" whichever is picked
        let title = format!("{}\t{}", feature_name(&feature), driver_word(&rig.fixtures[index], &feature));
        if crate::mapping::section_titled(ui, &mut self.folded, "Feature", &title, "", |_| {}) {
            egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                ui.add_enabled_ui(!locked, |ui| self.feature_detail(ui, rig, index, &definition, &mode, &feature, &held));
            });
        }
        if features.iter().any(|f| matches!(f, Feature::Pan | Feature::Tilt)) {
            self.limits(ui, rig, index, &definition, locked);
        }
    }

    /// One feature: its name, its driver as a dropdown, what that means and its value now. A click on
    /// the row picks it for the section under the list. Returns the row, Map mode's spot.
    fn feature_row(&mut self, ui: &mut Ui, fixture: &mut Fixture, row: Row) -> Rect {
        let Row { feature, now, holding, home, locked } = row;
        let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW + 2.0), Sense::click());
        let picked = self.feature.as_ref() == Some(feature);
        let painter = ui.painter();
        if response.hovered() {
            painter.rect_filled(rect, 0.0, CONTROL);
        }
        if picked {
            painter.rect_stroke(rect.shrink(0.5), 0.0, Stroke::new(1.0, focus()), StrokeKind::Inside);
        }
        let name = feature_name(feature);
        painter.text(rect.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, &name, body(12.0), FG);
        let what = if holding {
            "held by a mapping".to_string()
        } else {
            match driver_of(fixture, feature).map(|d| (&d.driver, d.mirrored)) {
                Some((Driver::Modulator(param), mirrored)) => {
                    let shape = param.modulation.as_ref().map_or("", |m| m.shape.name());
                    format!("{shape}{}", if mirrored { ", mirrored" } else { "" })
                }
                Some((Driver::Fixed(_), _)) => "set by hand".into(),
                _ if *feature == Feature::ColourWheel => "nearest slot".into(),
                _ if from_picture(feature) => "from the picture".into(),
                _ => "home".into(),
            }
        };
        let right = rect.right() - 10.0;
        painter.text(Pos2::new(right, rect.center().y), Align2::RIGHT_CENTER, &now, mono(11.0), FG);
        let words_at = rect.left() + DRIVER_AT + DRIVER_WIDTH + 8.0;
        let clip = Rect::from_min_max(Pos2::new(words_at, rect.top()), Pos2::new(right - 44.0, rect.bottom()));
        painter.with_clip_rect(clip).text(
            Pos2::new(words_at, rect.center().y),
            Align2::LEFT_CENTER,
            what,
            body(11.0),
            if holding { focus() } else { DIM },
        );
        let label = format!("{name}, driven by {}", driver_word(fixture, feature));
        reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, picked, &label));
        if response.hint(ui, "lights-feature").clicked() {
            self.feature = Some(feature.clone());
        }
        // the driver's dropdown sits over the row, so it takes its own clicks
        let at = Rect::from_min_size(Pos2::new(rect.left() + DRIVER_AT, rect.top() + 2.0), Vec2::new(DRIVER_WIDTH, ROW - 2.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(at));
        let word = driver_word(fixture, feature);
        let mut chosen: Option<&str> = None;
        crate::widgets::picker_sized(&mut child, "", word, at.size(), !locked, |ui| {
            for option in ["Picture", "Fixed", "Modulator"] {
                if option == "Picture" && !from_picture(feature) {
                    continue;
                }
                let on = (option == "Modulator" && !matches!(word, "Picture" | "Fixed")) || option == word;
                if crate::menu::choice(ui, option, "", on) {
                    chosen = Some(option);
                }
            }
        })
        .hint(ui, "lights-driver");
        if let Some(option) = chosen {
            self.feature = Some(feature.clone());
            set_driver(fixture, feature, option, home);
        }
        rect
    }

    /// The picked feature's own controls, by its driver.
    #[allow(clippy::too_many_arguments)]
    fn feature_detail(
        &mut self,
        ui: &mut Ui,
        rig: &mut Rig,
        index: usize,
        definition: &output::FixtureDef,
        mode: &Mode,
        feature: &Feature,
        held: &[Held],
    ) {
        let width = ui.available_width();
        if held.iter().any(|h| &h.feature == feature) {
            crate::widgets::note(ui, "A mapped input holds this feature over its driver until you let go.");
            if Button::new("Let go").show(ui).hint(ui, "lights-let-go").clicked() {
                engine::lock(&self.held).retain(|h| !(h.light == index && &h.feature == feature));
            }
        }
        let channel = channel_of(mode, feature).map(|(_, c)| c.clone());
        let fixture = &mut rig.fixtures[index];
        let home = channel.as_ref().map_or(0.5, |c| c.home as f32 / 255.0);
        // a feature at home shows Fixed's controls at its home: a change gives it a Fixed driver
        let driver = match driver_of(fixture, feature).map(|d| d.driver.clone()) {
            None if !from_picture(feature) => Some(Driver::Fixed(home)),
            other => other,
        };
        let set_fixed = |fixture: &mut Fixture, value: f32| {
            if driver_of(fixture, feature).is_none() {
                set_driver(fixture, feature, "Fixed", value);
            }
            set_fixed(fixture, feature, value);
        };
        match driver {
            Some(Driver::Fixed(value)) => {
                let slots = channel.as_ref().map(|c| c.slots.clone()).unwrap_or_default();
                if slots.is_empty() {
                    let mut shown = value;
                    let words = channel.as_ref().map_or_else(String::new, |c| reading(definition, c, value));
                    // named and read as the feature's row above it: pan and tilt in degrees
                    let name = feature_name(feature);
                    let degrees = match feature {
                        Feature::Pan => definition.pan_degrees,
                        Feature::Tilt => definition.tilt_degrees,
                        _ => None,
                    };
                    match degrees {
                        Some(range) => {
                            // in degrees round the middle; the byte nearest it reads 0, as in the row
                            let centre = ((value * 255.0).round() - 127.5).abs() <= 0.5;
                            let mut turned = if centre { 0.0 } else { (value - 0.5) * range };
                            let before = turned;
                            Value::new(&name, &mut turned, -range / 2.0..=range / 2.0)
                                .default(0.0)
                                .decimals(0)
                                .suffix("°")
                                .signed()
                                .show(ui, width)
                                .hint_with(ui, || crate::widgets::value_info(&name, words.clone()));
                            if turned != before {
                                shown = turned / range + 0.5;
                            }
                        }
                        None => {
                            Value::new(&name, &mut shown, 0.0..=1.0)
                                .default(home)
                                .show(ui, width)
                                .hint_with(ui, || crate::widgets::value_info(&name, words.clone()));
                        }
                    }
                    if shown != value {
                        set_fixed(fixture, shown);
                    }
                } else {
                    let current = channel.as_ref().map_or_else(String::new, |c| reading(definition, c, value));
                    let mut picked: Option<f32> = None;
                    crate::widgets::picker(ui, "Slot", &current, width, |ui| {
                        for slot in &slots {
                            if crate::menu::choice(ui, &slot.name, &format!("{}–{}", slot.from, slot.to), slot.name == current) {
                                picked = Some(slot_value(slot));
                            }
                        }
                    })
                    .hint(ui, "lights-slot");
                    if let Some(value) = picked {
                        set_fixed(fixture, value);
                    }
                }
            }
            Some(Driver::Modulator(mut param)) => {
                let before = param.clone();
                Value::new("Value", &mut param.value, 0.0..=1.0).default(0.0).show(ui, width).hint(ui, "lights-rest");
                crate::params::modulation_row(ui, &mut param, width, false, self.beat);
                if param != before
                    && let Some(own) = fixture.drivers.iter_mut().find(|d| &d.feature == feature)
                {
                    own.driver = Driver::Modulator(param);
                }
                self.copy_to(ui, rig, index, feature, width);
            }
            _ if *feature == Feature::ColourWheel => {
                let byte = engine::lock(&self.sent)
                    .universe(fixture.universe)
                    .get(fixture.address as usize - 1 + channel_of(mode, feature).map_or(0, |(at, _)| at))
                    .copied()
                    .unwrap_or(0);
                if let Some(channel) = &channel {
                    wheel_slots(ui, channel, byte);
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let half = (width - 4.0) / 2.0;
                    Value::new("Hold at least", &mut fixture.wheel_hold, 0.0..=16.0)
                        .default(1.0)
                        .suffix(" beat")
                        .decimals(1)
                        .show(ui, half)
                        .hint(ui, "lights-wheel-hold");
                    Value::new("Dark below", &mut fixture.wheel_dark, 0.0..=1.0).default(0.1).show(ui, half).hint(ui, "lights-wheel-dark");
                });
            }
            _ if from_picture(feature) => crate::widgets::note(ui, "Brightness and colour from where the light takes its colour."),
            _ => {}
        }
    }

    /// "Copy to": this feature's modulator onto another light of the same fixture, as it is or
    /// mirrored, so a pair sweeps together or apart. A copy, not a link (plan M7).
    fn copy_to(&mut self, ui: &mut Ui, rig: &mut Rig, index: usize, feature: &Feature, width: f32) {
        let key = rig.fixtures[index].definition.clone();
        let others: Vec<(usize, String)> = (rig.fixtures.iter().enumerate())
            .filter(|(i, f)| *i != index && f.definition == key)
            .map(|(i, f)| (i, f.name.clone()))
            .collect();
        let mut chosen: Option<(usize, bool)> = None;
        crate::widgets::picker_sized(ui, "Copy to", "", Vec2::new(width, ROW), !others.is_empty(), |ui| {
            for (i, name) in &others {
                if crate::menu::choice(ui, name, "", false) {
                    chosen = Some((*i, false));
                }
                if crate::menu::choice(ui, &format!("{name}, mirrored"), "", false) {
                    chosen = Some((*i, true));
                }
            }
        })
        .hint(ui, "lights-copy-to");
        if let Some((other, mirrored)) = chosen
            && let Some(own) = driver_of(&rig.fixtures[index], feature).cloned()
        {
            let copy = FeatureDriver { mirrored: own.mirrored != mirrored, ..own };
            let drivers = &mut rig.fixtures[other].drivers;
            drivers.retain(|d| &d.feature != feature);
            drivers.push(copy);
            let name = rig.fixtures[other].name.clone();
            self.say(Ok(format!("Copied {} to {name}{}", feature_name(feature), if mirrored { ", mirrored" } else { "" })));
        }
    }

    /// A mover's Hung and limits: invert, swap, where pan and tilt may go, and Test limits.
    fn limits(&mut self, ui: &mut Ui, rig: &mut Rig, index: usize, definition: &output::FixtureDef, locked: bool) {
        let testing = engine::lock(&self.live).test_limits == Some(index);
        let mut test = false;
        if crate::mapping::section(ui, &mut self.folded, "Hung and limits", if testing { "testing" } else { "" }, |ui| {
            test =
                Button::new("Test limits").toggle(testing).height(18.0).enabled(!locked).show(ui).hint(ui, "lights-test-limits").clicked();
        }) {
            let fixture = &mut rig.fixtures[index];
            egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                ui.add_enabled_ui(!locked, |ui| {
                    let third = (ui.available_width() - 8.0) / 3.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let [pan, tilt] = &mut fixture.invert;
                        for (words, on) in [("Invert pan", pan), ("Invert tilt", tilt), ("Swap", &mut fixture.swap)] {
                            if Button::new(words).toggle(*on).width(third).show(ui).hint(ui, "lights-hung").clicked() {
                                *on = !*on;
                            }
                        }
                    });
                    limit_row(ui, "Pan", &mut fixture.pan_limits, definition.pan_degrees);
                    limit_row(ui, "Tilt", &mut fixture.tilt_limits, definition.tilt_degrees);
                    crate::widgets::note(ui, "Every driver is squeezed into these, so a beam never drops into the crowd.");
                });
            });
        }
        if test {
            let mut live = engine::lock(&self.live);
            live.test_limits = if testing { None } else { Some(index) };
        }
    }
}

/// From and to of pan or tilt, in degrees when the fixture says its range, else 0..1.
fn limit_row(ui: &mut Ui, name: &str, limits: &mut [f32; 2], degrees: Option<f32>) {
    let half = (ui.available_width() - 4.0) / 2.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (end, label) in [(0, format!("{name} from")), (1, format!("{name} to"))] {
            match degrees {
                Some(range) => {
                    let mut shown = (limits[end] - 0.5) * range;
                    let before = shown;
                    Value::new(&label, &mut shown, -range / 2.0..=range / 2.0)
                        .default(if end == 0 { -range / 2.0 } else { range / 2.0 })
                        .suffix("°")
                        .decimals(0)
                        .show(ui, half)
                        .hint(ui, "lights-limits");
                    if shown != before {
                        limits[end] = shown / range + 0.5;
                    }
                }
                None => {
                    Value::new(&label, &mut limits[end], 0.0..=1.0).default(end as f32).show(ui, half).hint(ui, "lights-limits");
                }
            }
        }
    });
    if limits[0] > limits[1] {
        limits.swap(0, 1);
    }
}

/// The wheel's coloured slots as swatches, the one sent now ringed violet.
fn wheel_slots(ui: &mut Ui, channel: &output::Channel, byte: u8) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for slot in channel.slots.iter().filter(|s| s.colour.is_some()) {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(ROW), Sense::hover());
            let [r, g, b] = slot.colour.unwrap_or([255; 3]);
            ui.painter().rect_filled(rect, 0.0, Color32::from_rgb(r, g, b));
            if (slot.from..=slot.to).contains(&byte) {
                ui.painter().rect_stroke(rect.expand(2.0), 0.0, Stroke::new(2.0, focus()), StrokeKind::Outside);
            }
            response.hint_with(ui, || Info::new(&slot.name, "A slot of the colour wheel; ringed while the light sends it."));
        }
    });
}

/// One row of the Features list.
struct Row<'a> {
    feature: &'a Feature,
    /// Its value now, as it reads.
    now: String,
    /// A mapped input holds it.
    holding: bool,
    /// Its home as 0..1, where Fixed starts from nothing.
    home: f32,
    locked: bool,
}

/// A feature's driver set from the dropdown's word: Picture takes the light's own driver away (the
/// picture is a new light's), Fixed starts where the feature is (its home from nothing), Modulator an
/// LFO round it.
pub(super) fn set_driver(fixture: &mut Fixture, feature: &Feature, word: &str, home: f32) {
    let mirrored = driver_of(fixture, feature).is_some_and(|d| d.mirrored);
    let rest = match driver_of(fixture, feature).map(|d| &d.driver) {
        Some(Driver::Fixed(value)) => *value,
        Some(Driver::Modulator(param)) => param.value,
        _ => home,
    };
    let driver = match word {
        "Picture" if from_picture(feature) => None,
        "Picture" | "Fixed" => Some(Driver::Fixed(rest)),
        _ => {
            let modulation = engine::Modulation {
                source: engine::Source::Lfo,
                amount: 0.5,
                shape: engine::Shape::Sine,
                beats: 16.0,
                gate: 0.0,
                ..Default::default()
            };
            Some(Driver::Modulator(engine::Param { value: (rest - 0.25).max(0.0), modulation: Some(modulation) }))
        }
    };
    fixture.drivers.retain(|d| &d.feature != feature);
    if let Some(driver) = driver {
        fixture.drivers.push(FeatureDriver { feature: feature.clone(), driver, mirrored });
    }
}

fn set_fixed(fixture: &mut Fixture, feature: &Feature, value: f32) {
    if let Some(own) = fixture.drivers.iter_mut().find(|d| &d.feature == feature) {
        own.driver = Driver::Fixed(value.clamp(0.0, 1.0));
    }
}
