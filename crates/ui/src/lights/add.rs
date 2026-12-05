//! Add lights (board `AddLight`, plan M6): pick a fixture (the built-in generics, the setup's own and
//! imported ones, or an Open Fixture Library file imported now) and its mode, then One, a Line or a
//! Grid of them, how many, their group and first address. Addresses run one after another; a light
//! that would not fit starts the next universe, never splitting across two. The new lights arrive
//! picked together, so the first drag places them all.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum How {
    One,
    Line,
    Grid,
}

/// The dialog's state while it is open.
pub(super) struct Adding {
    find: String,
    maker: Option<String>,
    key: Option<String>,
    mode: Option<String>,
    how: How,
    count: f32,
    rows: f32,
    universe: f32,
    /// None: the first free address of the universe.
    first: Option<f32>,
    group: Option<String>,
    /// Fixtures imported from files while the dialog is open; they join the setup with the lights.
    imported: Vec<output::FixtureDef>,
    /// The Own fixture editor, open over the dialog.
    own: Option<own::Own>,
}

impl Adding {
    pub(super) fn new(universe: u16) -> Adding {
        Adding {
            find: String::new(),
            maker: Some("Generic".into()),
            key: None,
            mode: None,
            how: How::One,
            count: 1.0,
            rows: 2.0,
            universe: universe.max(1) as f32,
            first: None,
            group: None,
            imported: Vec::new(),
            own: None,
        }
    }
}

/// A list row (a picked row while chosen), which leaves the dialog open: `menu::choice` closes
/// whatever popup it is in, and here that would be the dialog.
fn choice(ui: &mut Ui, label: &str, side: &str, on: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
    if on {
        crate::widgets::picked_row(ui.painter(), rect);
    } else if response.hovered() {
        ui.painter().rect_filled(rect, 0.0, CONTROL);
    }
    let text = if on { FG } else { DIM };
    ui.painter().text(rect.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, label, body(12.0), text);
    ui.painter().text(rect.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, side, mono(10.0), if on { text } else { MUTE });
    reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, on, label));
    response.clicked()
}

/// Every fixture the dialog offers: the built-ins, then the setup's own and imported ones by key.
fn offered(rig: &Rig, imported: &[output::FixtureDef]) -> Vec<output::FixtureDef> {
    let mut all = output::library();
    for definition in rig.definitions.iter().chain(imported) {
        if !all.iter().any(|d| d.key == definition.key) {
            all.push(definition.clone());
        }
    }
    all
}

/// The first address after every light already in `universe` (board: "the first free address after
/// every light already in the universe"), so lights added one after another from it clash with none.
pub(super) fn after_the_last(rig: &Rig, universe: u16) -> u16 {
    rig.fixtures.iter().filter(|f| f.universe == universe).map(|f| f.address + rig.footprint(f)).max().unwrap_or(1)
}

/// Each new light's (universe, address): one after another from `first`; one that would run past 512
/// starts the next universe after its last light, or the one after that, never splitting a light.
pub(super) fn addresses(rig: &Rig, footprint: u16, count: usize, universe: u16, first: u16) -> Vec<(u16, u16)> {
    let (mut u, mut a) = (universe.max(1), first.max(1));
    let mut placed = Vec::new();
    for _ in 0..count {
        while a + footprint - 1 > output::UNIVERSE && u < u16::MAX {
            u += 1;
            a = after_the_last(rig, u);
        }
        placed.push((u, a));
        a += footprint;
    }
    placed
}

/// Add `count` lights of `definition`'s `mode`, placed as `how` says; returns their indices.
#[allow(clippy::too_many_arguments)]
pub(super) fn add_lights(
    rig: &mut Rig,
    definition: &output::FixtureDef,
    mode: &str,
    how: How,
    count: usize,
    rows: usize,
    (universe, first): (u16, u16),
    group: Option<String>,
) -> Vec<usize> {
    let Some(footprint) = definition.modes.iter().find(|m| m.name == mode).map(|m| (m.channels.len() as u16).clamp(1, output::UNIVERSE))
    else {
        return Vec::new();
    };
    if !rig.definitions.iter().any(|d| d.key == definition.key) {
        rig.definitions.push(definition.clone());
    }
    if rig.bridges.is_empty() {
        rig.bridges.push(output::Bridge::default());
    }
    let count = count.clamp(1, 512);
    let already = rig.fixtures.iter().filter(|f| f.definition == definition.key).count();
    let places = addresses(rig, footprint, count, universe, first);
    // rows of lines: a Line is one row, a Grid as many as asked, One a small cascade by hand
    let rows = match how {
        How::One => 0,
        How::Line => 1,
        How::Grid => rows.clamp(1, count),
    };
    let per_row = if rows == 0 { count } else { count.div_ceil(rows) };
    let mut line_ids = Vec::new();
    for row in 0..rows {
        let y = if rows == 1 { 0.5 } else { 0.2 + 0.6 * row as f32 / (rows - 1) as f32 };
        let id = rig.fresh_line_id();
        rig.lines.push(output::LightLine { id, from: [0.1, y], to: [0.9, y] });
        line_ids.push(id);
    }
    let start = rig.fixtures.len();
    for (n, (universe, address)) in places.into_iter().enumerate() {
        let centre = if rows == 0 { [0.5 + 0.03 * n as f32, 0.5 + 0.03 * n as f32] } else { [0.5, 0.5] };
        let sample = match definition.kind {
            LightKind::PixelBar => Sample::Line { from: [centre[0] - 0.15, centre[1]], to: [centre[0] + 0.15, centre[1]] },
            LightKind::Panel => Sample::Area([centre[0] - 0.1, centre[1] - 0.1, 0.2, 0.2]),
            _ => Sample::Point(centre),
        };
        rig.fixtures.push(Fixture {
            name: format!("{} {}", definition.name, already + n + 1),
            definition: definition.key.clone(),
            mode: mode.to_string(),
            universe,
            address,
            group: group.clone(),
            sample,
            line: line_ids.get(n / per_row.max(1)).copied(),
            ..Fixture::default()
        });
    }
    // `mend` spaces the lines, and a row left with one light is placed by hand
    rig.mend();
    (start..rig.fixtures.len()).collect()
}

/// What the dialog says about where the lights land.
fn landing(places: &[(u16, u16)], footprint: u16) -> String {
    let (Some(&(u, a)), Some(&(last_u, last_a))) = (places.first(), places.last()) else { return String::new() };
    let head = format!("{} × {footprint} ch", places.len());
    if last_u == u {
        return format!("{head}: all in Universe {u} ({}).", address_range(u, a, last_a + footprint - 1));
    }
    let in_first = places.iter().filter(|(pu, _)| *pu == u).count();
    let end = places[in_first - 1].1 + footprint - 1;
    format!(
        "{head}: {in_first} fit in Universe {u} ({}), the last {} start Universe {}. A light never splits across two universes.",
        address_range(u, a, end),
        places.len() - in_first,
        u + 1
    )
}

/// "1.010–033": a range of channels in one universe.
fn address_range(universe: u16, first: u16, last: u16) -> String {
    format!("{}–{last:03}", address(universe, first))
}

impl Rigging {
    /// The dialog, while open. It edits the tab's copy of the rig like everything else here.
    pub(super) fn add_dialog(&mut self, ctx: &egui::Context, setup: &Setup, rig: &mut Rig) {
        let Some(adding) = &mut self.adding else { return };
        if let Some(own) = &mut adding.own {
            let done = own::own_dialog(ctx, own);
            if done == Some(true) {
                own::keep(rig, own);
                let definition = &own.definition;
                (adding.key, adding.mode) = (Some(definition.key.clone()), definition.modes.first().map(|m| m.name.clone()));
                (adding.maker, adding.find) = (Some("Own".into()), String::new());
            }
            if done.is_some() {
                adding.own = None;
            }
            return;
        }
        // what the import says, for the status bar once the dialog is drawn
        let mut said = None;
        let all = offered(rig, &adding.imported);
        let mut makers: Vec<String> = all.iter().map(|d| if d.maker.is_empty() { "Own".into() } else { d.maker.clone() }).collect();
        makers.sort_by_key(|m| (m != "Generic", m.clone()));
        makers.dedup();
        let find = adding.find.to_lowercase();
        let matches = |d: &output::FixtureDef| {
            find.is_empty()
                || format!("{} {}", d.maker, d.name).to_lowercase().split_whitespace().any(|w| w.starts_with(&find))
                || format!("{} {}", d.maker, d.name).to_lowercase().contains(&find)
        };
        let maker_of = |d: &output::FixtureDef| if d.maker.is_empty() { "Own".to_string() } else { d.maker.clone() };
        let picked_now = adding.key.as_ref().and_then(|key| all.iter().find(|d| &d.key == key));
        let count = adding.count.round().max(1.0) as usize;
        let mut footer = crate::dialog::Footer::new();
        footer
            .cancel("Cancel")
            .default(if count == 1 { "Add 1 light".to_string() } else { format!("Add {count} lights") }, true)
            .enabled(picked_now.is_some() && adding.mode.is_some());
        // the Lights tab shows no Program monitor, so the scrim leaves nothing lit
        let shown = crate::dialog::Dialog::modal("add lights", "Add lights", &[])
            .width(740.0f32.min(ctx.content_rect().width() - 40.0))
            .flush()
            .show(ctx, footer, |ui| {
                egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                    let size = Vec2::new(ui.available_width(), ROW);
                    let id = ui.make_persistent_id("find");
                    crate::widgets::search_field(ui, &mut adding.find, id, "Search", "", size).hint(ui, "lights-search");
                });
                let shown: Vec<&output::FixtureDef> = all
                    .iter()
                    .filter(|d| matches(d) && (!find.is_empty() || adding.maker.as_deref().is_none_or(|m| m == maker_of(d))))
                    .collect();
                let picked = adding.key.as_ref().and_then(|key| all.iter().find(|d| &d.key == key));
                let width = ui.available_width();
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    let column = |ui: &mut Ui, title: &str, w: f32, rows: &mut dyn FnMut(&mut Ui)| {
                        ui.vertical(|ui| {
                            ui.set_width(w);
                            crate::widgets::strip(ui, title, "");
                            egui::ScrollArea::vertical().id_salt(title).max_height(200.0).min_scrolled_height(200.0).show(ui, |ui| {
                                ui.set_width(w);
                                rows(ui);
                            });
                        });
                    };
                    column(ui, "Maker", width * 0.25, &mut |ui| {
                        for maker in &makers {
                            if choice(ui, maker, "", find.is_empty() && adding.maker.as_ref() == Some(maker)) {
                                (adding.maker, adding.find) = (Some(maker.clone()), String::new());
                                // a fixture of another maker is no longer listed, so it can't stay picked (or be added)
                                if picked.is_some_and(|d| &maker_of(d) != maker) {
                                    (adding.key, adding.mode) = (None, None);
                                }
                            }
                        }
                    });
                    column(ui, "Fixture", width * 0.5 - 2.0, &mut |ui| {
                        for definition in &shown {
                            let side = if find.is_empty() { String::new() } else { maker_of(definition) };
                            if choice(ui, &definition.name, &side, adding.key.as_ref() == Some(&definition.key)) {
                                adding.key = Some(definition.key.clone());
                                adding.mode = definition.modes.first().map(|m| m.name.clone());
                            }
                        }
                        if shown.is_empty() {
                            let way_out = Some("Import an Open Fixture Library file below.");
                            crate::widgets::nothing_matches(ui, &adding.find, way_out);
                        }
                    });
                    column(ui, "Mode", width * 0.25, &mut |ui| {
                        for mode in picked.iter().flat_map(|d| &d.modes) {
                            let channels = format!("{} ch", mode.channels.len());
                            // a mode named by its size ("3 ch") says it once
                            let channels = if mode.name == channels { String::new() } else { channels };
                            if choice(ui, &mode.name, &channels, adding.mode.as_ref() == Some(&mode.name)) {
                                adding.mode = Some(mode.name.clone());
                            }
                        }
                    });
                });
                egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                    crate::widgets::note(ui, "Set the same mode on the light itself (its display or DIP switches).");
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        crate::widgets::note(ui, "Not listed?");
                        if Button::new("Import OFL file…").quiet().height(18.0).show(ui).hint(ui, "lights-import").clicked() {
                            said = import_ofl(adding);
                        }
                        if Button::new("New own fixture…").quiet().height(18.0).show(ui).hint(ui, "lights-own").clicked() {
                            adding.own = Some(own::Own::new(rig));
                        }
                        if let Some(definition) = picked.filter(|d| d.maker.is_empty())
                            && Button::new("Edit…").quiet().height(18.0).show(ui).hint(ui, "lights-own").clicked()
                        {
                            adding.own = Some(own::Own::edit(definition));
                        }
                    });
                });
                crate::widgets::strip(ui, "How many", "");
                egui::Frame::new().inner_margin(8.0).show(ui, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
                    let half = (ui.available_width() - 4.0) / 2.0;
                    let hows = [How::One, How::Line, How::Grid];
                    let at = hows.iter().position(|h| *h == adding.how).unwrap_or(0);
                    if let Some(picked) = crate::widgets::segmented(ui, &["One", "Line", "Grid"], at, Some(half)) {
                        adding.how = hows[picked];
                        if adding.how != How::One && adding.count < 2.0 {
                            adding.count = 8.0;
                        }
                    }
                    let footprint = picked
                        .and_then(|d| d.modes.iter().find(|m| Some(&m.name) == adding.mode.as_ref()))
                        .map_or(1, |m| (m.channels.len() as u16).clamp(1, output::UNIVERSE));
                    let universe = adding.universe.round().max(1.0) as u16;
                    let free = after_the_last(rig, universe);
                    let mut first = adding.first.unwrap_or(free as f32);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        Value::new("Count", &mut adding.count, 1.0..=128.0).integer().default(1.0).show(ui, half / 2.0 - 2.0);
                        if adding.how == How::Grid {
                            Value::new("Rows", &mut adding.rows, 1.0..=32.0).integer().default(2.0).show(ui, half / 2.0 - 2.0);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        Value::new("Universe", &mut adding.universe, 1.0..=32767.0).integer().default(1.0).show(ui, half / 2.0 - 2.0);
                        if Value::new("First address", &mut first, 1.0..=512.0)
                            .integer()
                            .default(free as f32)
                            .show(ui, half / 2.0 - 2.0)
                            .changed()
                        {
                            adding.first = Some(first);
                        }
                        let groups = inspector::slice_groups(setup);
                        let shown_group = adding.group.clone().unwrap_or_else(|| "none".into());
                        crate::widgets::picker(ui, "Group", &shown_group, half, |ui| {
                            if crate::menu::choice(ui, "None", "", adding.group.is_none()) {
                                adding.group = None;
                            }
                            for group in &groups {
                                if crate::menu::choice(ui, group, "", adding.group.as_ref() == Some(group)) {
                                    adding.group = Some(group.clone());
                                }
                            }
                        })
                        .hint(ui, "lights-add-group");
                    });
                    let count = adding.count.round().max(1.0) as usize;
                    let places = addresses(rig, footprint, count, universe, first.round() as u16);
                    let words = if picked.is_some() { landing(&places, footprint) } else { "Pick a fixture and its mode.".into() };
                    crate::widgets::note(ui, words);
                });
            });
        let done = if shown.cancelled { Some(false) } else { shown.picked };
        let mut added = None;
        if done == Some(true) {
            let all = offered(rig, &adding.imported);
            if let Some(definition) = adding.key.as_ref().and_then(|key| all.iter().find(|d| &d.key == key)).cloned() {
                let mode = adding.mode.clone().unwrap_or_default();
                let universe = adding.universe.round().max(1.0) as u16;
                let first = adding.first.map_or_else(|| after_the_last(rig, universe), |f| f.round() as u16);
                let lights = add_lights(
                    rig,
                    &definition,
                    &mode,
                    adding.how,
                    adding.count.round() as usize,
                    adding.rows.round() as usize,
                    (universe, first),
                    adding.group.clone(),
                );
                added = Some((lights, universe));
            }
        }
        if done.is_some() {
            self.adding = None;
        }
        if let Some(status) = said {
            self.say(status);
        }
        if let Some((added, universe)) = added {
            self.say(Ok(format!("Added {}: drag them where they take their colour", lights(added.len()))));
            self.picked = added;
            self.universe = universe;
        }
    }
}

/// Read one Open Fixture Library file the person picks, keep it for this dialog and pick it there.
/// Returns what to say, None when the file dialog was cancelled.
fn import_ofl(adding: &mut Adding) -> Option<Result<String, String>> {
    let path = rfd::FileDialog::new().add_filter("Open Fixture Library fixture", &["json"]).pick_file()?;
    // the library keeps each maker's fixtures in a folder named after it
    let maker = path.parent().and_then(|p| p.file_name()).map_or("Imported".into(), |m| m.to_string_lossy().replace('-', " "));
    let read = std::fs::read_to_string(&path).map_err(|e| format!("Could not read {}: {e}", path.display()));
    Some(read.and_then(|text| output::from_ofl(&text, &maker)).map(|definition| {
        (adding.key, adding.mode) = (Some(definition.key.clone()), definition.modes.first().map(|m| m.name.clone()));
        (adding.maker, adding.find) = (Some(definition.maker.clone()), String::new());
        let said = format!("Imported {} {}", definition.maker, definition.name);
        adding.imported.retain(|d| d.key != definition.key);
        adding.imported.push(definition);
        said
    }))
}
