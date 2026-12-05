//! Own fixture (lights plan P7, L1): a light no built-in or Open Fixture Library file covers, made by
//! hand from Add lights (New own fixture…, or Edit… on one whose maker is empty). Its name, kind, a
//! mover's pan and tilt range, and modes of channels: each channel a feature (or a name of its own),
//! whether it is the fine half of a 16-bit one, where it rests, and for a strobe the range that flashes
//! at known speeds, so the strobe cap can hold it (`output` `dmx/live.rs`; a strobe without one is held
//! at home). Done writes it straight into the rig, where it stays without a light.
//! A bar or panel has pixels: the channels marked Per pixel are written out once for each, pixel by
//! pixel or channel by channel, where the first of them stands; the grid's wiring places them.
//! Not here: wheel and gobo slots, the colour hold; an OFL file has those.
use super::*;
use output::{Channel, Corner, FixtureDef, Grid, Mode, Slot};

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
    /// For a bar or panel, each mode holds one pixel's channels: a channel's `cell` is 1 when it is
    /// Per pixel, 0 when it is the whole light's. `kept` writes the pixels out.
    pub(super) definition: FixtureDef,
    /// Each mode's name when the editor opened (None: added since), parallel to the modes, so lights
    /// in a renamed mode follow it.
    was: Vec<Option<String>>,
    /// The mode shown.
    mode: usize,
    /// Per-pixel channels go channel by channel (every pixel's red, then every green…), else pixel by pixel.
    pub(super) per_channel: bool,
}

/// What a new bar or panel starts with.
const NEW_BAR: Grid = Grid { columns: 8, rows: 1, start: Corner::TopLeft, columns_first: false, snake: false };
const NEW_PANEL: Grid = Grid { columns: 4, rows: 4, start: Corner::TopLeft, columns_first: false, snake: false };

fn has_pixels(kind: LightKind) -> bool {
    matches!(kind, LightKind::PixelBar | LightKind::Panel)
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
        Own { was: vec![None], definition, mode: 0, per_channel: false }
    }

    pub(super) fn edit(definition: &FixtureDef) -> Own {
        let mut own = Own {
            was: definition.modes.iter().map(|m| Some(m.name.clone())).collect(),
            definition: definition.clone(),
            mode: 0,
            per_channel: false,
        };
        // a hand-edited file may hold none, and the editor always shows one
        if own.definition.modes.is_empty() {
            own.definition.modes.push(Mode { name: "Mode 1".into(), channels: Vec::new() });
            own.was.push(None);
        }
        let pixels = own.definition.grid.map_or(1, |g| g.pixels());
        if has_pixels(own.definition.kind) && pixels > 1 {
            for mode in &mut own.definition.modes {
                let (channels, per_channel) = one_pixel(&mode.channels);
                mode.channels = channels;
                own.per_channel |= per_channel;
            }
        }
        own
    }

    /// The definition as Done keeps it: a bar's or panel's Per pixel channels written out for each pixel.
    pub(super) fn kept(&self) -> FixtureDef {
        let mut definition = self.definition.clone();
        let channels = definition.modes.iter_mut().flat_map(|m| &mut m.channels);
        if !has_pixels(definition.kind) {
            channels.for_each(|c| c.cell = 0);
            definition.grid = None;
            return definition;
        }
        let mut grid = definition.grid.unwrap_or(if definition.kind == LightKind::Panel { NEW_PANEL } else { NEW_BAR });
        if definition.kind == LightKind::PixelBar {
            // a row: only the end it starts from matters
            let start = if matches!(grid.start, Corner::TopRight | Corner::BottomRight) { Corner::TopRight } else { Corner::TopLeft };
            grid = Grid { rows: 1, start, ..Grid::plain(grid.columns, 1) };
        }
        for mode in &mut definition.modes {
            mode.channels = every_pixel(&mode.channels, grid.pixels(), self.per_channel);
        }
        definition.grid = Some(grid);
        definition
    }

    /// What stops it being kept, in words; None when it can be.
    pub(super) fn problem(&self) -> Option<String> {
        let definition = &self.definition;
        if has_pixels(definition.kind) && definition.grid.is_some_and(|g| g.pixels() > 1) {
            for mode in &definition.modes {
                let name = mode.name.trim();
                if !mode.channels.is_empty() && !mode.channels.iter().any(|c| c.cell > 0) {
                    return Some(format!("Mark the channels each pixel has as Per pixel in {name}."));
                }
                // they are written out as one block: a whole-light channel among them would move
                let first = mode.channels.iter().position(|c| c.cell > 0).unwrap_or(0);
                let last = mode.channels.iter().rposition(|c| c.cell > 0).unwrap_or(0);
                if let Some(between) = mode.channels[first..=last].iter().find(|c| c.cell == 0) {
                    let feature = feature_name(&between.feature);
                    return Some(format!("{feature} sits among the Per pixel channels in {name}: move it before or after them."));
                }
                // shortcut: a master dimmer beside a dimmer per pixel can't be made, lift it when a real fixture needs it
                for channel in mode.channels.iter().filter(|c| c.cell > 0) {
                    if mode.channels.iter().any(|o| o.cell == 0 && o.feature == channel.feature && o.fine == channel.fine) {
                        let feature = feature_name(&channel.feature);
                        return Some(format!("{feature} is both per pixel and for the whole light in {name}."));
                    }
                }
            }
        }
        problem(&self.kept())
    }
}

/// One pixel's channels written out for `pixels` pixels, where the first Per pixel channel stands.
fn every_pixel(one: &[Channel], pixels: usize, per_channel: bool) -> Vec<Channel> {
    let block: Vec<&Channel> = one.iter().filter(|c| c.cell > 0).collect();
    let mut out = Vec::new();
    let mut written = false;
    for channel in one {
        if channel.cell == 0 {
            out.push(channel.clone());
        } else if !written {
            written = true;
            let pairs: Vec<(usize, &Channel)> = if per_channel {
                block.iter().flat_map(|c| (0..pixels).map(move |p| (p, *c))).collect()
            } else {
                (0..pixels).flat_map(|p| block.iter().map(move |c| (p, *c))).collect()
            };
            out.extend(pairs.into_iter().map(|(p, c)| Channel { cell: p as u16, ..c.clone() }));
        }
    }
    out
}

/// `every_pixel` undone: one pixel's channels (Per pixel ones marked with cell 1) and whether they
/// went channel by channel. A channel is Per pixel when the second pixel has it too.
fn one_pixel(channels: &[Channel]) -> (Vec<Channel>, bool) {
    let per_pixel = |c: &Channel| c.cell > 0 || channels.iter().any(|o| o.cell == 1 && o.feature == c.feature && o.fine == c.fine);
    let block: Vec<Channel> = channels.iter().filter(|c| c.cell == 0 && per_pixel(c)).map(|c| Channel { cell: 1, ..c.clone() }).collect();
    let first = channels.iter().position(per_pixel);
    let per_channel = block.len() > 1 && first.and_then(|i| channels.get(i + 1)).is_some_and(|c| c.cell == 1);
    let mut out = Vec::new();
    for (i, channel) in channels.iter().enumerate() {
        if !per_pixel(channel) {
            out.push(channel.clone());
        } else if Some(i) == first {
            out.extend(block.iter().cloned());
        }
    }
    (out, per_channel)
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
    let definition = &own.kept();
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
    let problem = own.problem();
    let total: usize = own.kept().modes.get(own.mode).map_or(0, |m| m.channels.len());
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
                    let kinds = [LightKind::Par, LightKind::PixelBar, LightKind::Panel, LightKind::Strobe, LightKind::Mover];
                    let at = kinds.iter().position(|k| *k == definition.kind).unwrap_or(0);
                    if let Some(picked) = crate::widgets::segmented(ui, &["Par", "Bar", "Panel", "Strobe", "Mover"], at, Some(half)) {
                        definition.kind = kinds[picked];
                        // a bar's pixel count carries over to a panel's columns, and back
                        definition.grid = match (definition.kind, definition.grid) {
                            (LightKind::PixelBar, grid) => Some(Grid { rows: 1, ..grid.unwrap_or(NEW_BAR) }),
                            (LightKind::Panel, Some(grid)) if grid.rows > 1 => Some(grid),
                            (LightKind::Panel, Some(grid)) => Some(Grid { rows: NEW_PANEL.rows, ..grid }),
                            (LightKind::Panel, None) => Some(NEW_PANEL),
                            (_, grid) => grid,
                        };
                    }
                });
                if has_pixels(definition.kind) {
                    pixel_rows(ui, definition, &mut own.per_channel, half, total);
                }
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
                    let pixels = has_pixels(definition.kind);
                    for (index, channel) in mode.channels.iter_mut().enumerate() {
                        ui.push_id(index, |ui| channel_rows(ui, index, channel, pixels, &mut gone));
                    }
                    if let Some(index) = gone {
                        mode.channels.remove(index);
                    }
                    // ids of their own: the rows above come and go, and a click would miss a moved id
                    let scope = egui::UiBuilder::new().scope_id(egui::Id::unique("own add channel"));
                    ui.scope_builder(scope, |ui| {
                        if Button::new("+ Channel").quiet().show(ui).hint(ui, "lights-own").clicked() {
                            let feature = next_feature(mode);
                            // most of a bar's or panel's channels are each pixel's
                            let cell = pixels as u16;
                            mode.channels.push(Channel { feature, cell, fine: false, home: 0, slots: Vec::new() });
                        }
                    });
                });
            });
        });
    if shown.cancelled { Some(false) } else { shown.picked }
}

/// A bar's or panel's pixels: how many, in what order their channels come, and where the wiring starts.
fn pixel_rows(ui: &mut Ui, definition: &mut FixtureDef, per_channel: &mut bool, half: f32, total: usize) {
    let panel = definition.kind == LightKind::Panel;
    let grid = definition.grid.get_or_insert(if panel { NEW_PANEL } else { NEW_BAR });
    ui.horizontal(|ui| {
        let count = |ui: &mut Ui, label: &str, value: &mut u16, default: u16, width: f32| {
            let mut shown = *value as f32;
            Value::new(label, &mut shown, 1.0..=170.0).integer().default(default as f32).show(ui, width);
            *value = shown.round().clamp(1.0, 170.0) as u16;
        };
        if panel {
            count(ui, "Columns", &mut grid.columns, NEW_PANEL.columns, half / 2.0 - 2.0);
            count(ui, "Rows", &mut grid.rows, NEW_PANEL.rows, half / 2.0 - 2.0);
        } else {
            count(ui, "Pixels", &mut grid.columns, NEW_BAR.columns, half);
        }
        // a universe of pixels at most, so `kept` never writes out tens of thousands of channels a frame
        grid.rows = grid.rows.min((output::UNIVERSE / grid.columns).max(1));
        let order = ["Pixel by pixel", "Channel by channel"];
        if let Some(picked) = crate::widgets::segmented(ui, &order, *per_channel as usize, Some(half)) {
            *per_channel = picked == 1;
        }
    });
    ui.horizontal(|ui| {
        if panel {
            let corners = [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft, Corner::BottomRight];
            let at = corners.iter().position(|c| *c == grid.start).unwrap_or(0);
            if let Some(picked) = crate::widgets::segmented(ui, &["Top left", "Top right", "Bottom left", "Bottom right"], at, Some(half)) {
                grid.start = corners[picked];
            }
            let along = ["Along rows", "Down columns"];
            if let Some(picked) = crate::widgets::segmented(ui, &along, grid.columns_first as usize, Some(half / 2.0 + 30.0)) {
                grid.columns_first = picked == 1;
            }
            if Button::new("Snake").toggle(grid.snake).show(ui).clicked() {
                grid.snake = !grid.snake;
            }
        } else {
            let right = matches!(grid.start, Corner::TopRight | Corner::BottomRight);
            if let Some(picked) = crate::widgets::segmented(ui, &["Starts left", "Starts right"], right as usize, Some(half)) {
                grid.start = if picked == 1 { Corner::TopRight } else { Corner::TopLeft };
            }
        }
        crate::widgets::note(ui, format!("{total} channels in this mode."));
    });
}

/// One channel: its number, feature (and own name), Per pixel on a bar or panel, Fine, Home and a
/// cross; a strobe's flashing range under it.
fn channel_rows(ui: &mut Ui, index: usize, channel: &mut Channel, pixels: bool, gone: &mut Option<usize>) {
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
        if pixels && Button::new("Per pixel").toggle(channel.cell > 0).show(ui).clicked() {
            channel.cell = (channel.cell == 0) as u16;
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
