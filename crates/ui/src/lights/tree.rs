//! The rig tree: each bridge, its universes, their lights (a line of lights as one row with its lights
//! under it), the universes no bridge sends, and the strip's Add menu (lights, a universe, a bridge).
use super::*;

/// Between the parts of a row's tag (an address and what the light is): `META_GAP` is too wide for
/// the 220 px tree.
const TAG_GAP: f32 = 8.0;

/// How a tree row is drawn.
pub(super) struct Row<'a> {
    pub(super) indent: f32,
    pub(super) swatch: Option<Color32>,
    pub(super) name: &'a str,
    pub(super) tag: &'a str,
    /// A picked row (violet edge): the inspector's light.
    pub(super) picked: bool,
    /// Raised: picked with others, or the grid's universe.
    pub(super) marked: bool,
    /// The name and tag in red: a clash or a missing definition.
    pub(super) wrong: bool,
    pub(super) strong: bool,
}

/// What a row's right-click menu asked for, done after the tree is drawn: the rows loop over the rig
/// by index, so nothing may shrink it mid-loop.
enum Act {
    NewGroup(Vec<usize>),
    Duplicate(Vec<usize>),
    Remove(Vec<usize>),
    AddLights(u16),
    AddUniverse(usize),
    RemoveUniverse(usize, u16),
    RemoveBridge(usize),
}

/// The menu of lights (one, a line or a group): Duplicate, then Remove in red.
fn lights_menu(response: &egui::Response, members: &[usize], act: &mut Option<Act>) {
    crate::menu::context(response, |ui| {
        let what = lights(members.len());
        if crate::menu::item(ui, "New group", "", &format!("A group of {what} in this order, for chases, moves and presets.")) {
            *act = Some(Act::NewGroup(members.to_vec()));
        }
        if crate::menu::item(ui, "Duplicate", "⌘D", &format!("Copies {what} at the next free addresses.")) {
            *act = Some(Act::Duplicate(members.to_vec()));
        }
        crate::menu::separator(ui);
        if crate::menu::danger(ui, "Remove from rig", "⌫", &format!("Takes {what} out of the rig.")) {
            *act = Some(Act::Remove(members.to_vec()));
        }
    });
}

/// The next universe on bridge `b`, on its next port; returns its number.
pub(super) fn add_universe(rig: &mut Rig, b: usize) -> u16 {
    let number = next_universe(rig);
    let port = rig.bridges[b].universes.iter().map(|u| u.port + 1).max().unwrap_or(0);
    rig.bridges[b].universes.push(output::Universe { number, port });
    number
}

/// A bridge's name in the tree and the Add menu: its protocol.
fn bridge_name(bridge: &output::Bridge) -> &'static str {
    match bridge.protocol {
        output::Protocol::ArtNet => "Art-Net",
        output::Protocol::Sacn => "sACN",
        output::Protocol::Usb => "USB",
    }
}

pub(super) fn row(ui: &mut Ui, row: Row, what: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::click());
    let painter = ui.painter();
    if row.picked {
        crate::widgets::picked_row(painter, rect);
    } else if row.marked {
        painter.rect_filled(rect, 0.0, RAISED);
    } else if response.hovered() {
        painter.rect_filled(rect, 0.0, CONTROL);
    }
    let mut x = rect.left() + row.indent;
    if let Some(colour) = row.swatch {
        painter.rect_filled(Rect::from_min_size(Pos2::new(x, rect.center().y - 4.0), Vec2::splat(8.0)), 0.0, colour);
        x += 14.0;
    }
    // red reads on the picked row's RAISED, so a wrong row stays red when picked
    let text = match (row.wrong, row.picked || row.strong) {
        (true, _) => RED,
        (_, true) => FG,
        _ => DIM,
    };
    let font = if row.strong { medium(12.0) } else { body(12.0) };
    let tag_colour = match (row.wrong, row.picked) {
        (true, _) => RED,
        (_, true) => FG,
        _ => MUTE,
    };
    let tag = crate::meta::Meta::split(row.tag, mono(10.0), tag_colour).gap(TAG_GAP);
    let tag_at = tag.paint(painter, Pos2::new(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER).left();
    // the name gives way to the tag, ending in "…" with room to breathe
    let job = egui::text::LayoutJob::simple_singleline(row.name.to_string(), font, text);
    let name = painter.layout_job(crate::widgets::one_line(job, (tag_at - 8.0 - x).max(0.0)));
    painter.galley(Pos2::new(x, rect.center().y - name.size().y / 2.0), name, text);
    let label = format!("{}, {what}", row.name);
    reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, row.picked || row.marked, &label));
    response
}

impl Rigging {
    pub(super) fn tree(&mut self, ui: &mut Ui, rig: &mut Rig) {
        let count = rig.fixtures.len().to_string();
        let header = crate::widgets::strip(ui, "Lights", &count);
        let mut bar = crate::widgets::StripBar::new(ui, crate::widgets::strip_room_before(ui, header, "Lights", &count), 4.0);
        // Add first: StripBar leaves out the later controls when the strip is short
        let add = bar.add("add", |ui| {
            // a plus, not the 3D tab's word "Add": the 220 px tree keeps its count and Patch sheet beside
            // it (board Main)
            Button::new("").with_icon(crate::icons::Icon::Plus).named("Add").menu().height(18.0).show(ui).hint(ui, "lights-add")
        });
        if let Some(add) = add {
            egui::Popup::menu(&add).width(crate::menu::WIDTH).show(|ui| {
                ui.set_min_width(crate::menu::WIDTH);
                self.add_menu(ui, rig);
            });
        }
        let sheet = bar.add("patch sheet", |ui| {
            Button::new("Patch sheet").quiet().height(18.0).enabled(!rig.fixtures.is_empty()).show(ui).hint(ui, "lights-patch-sheet")
        });
        if sheet.is_some_and(|r| r.clicked()) {
            self.sheet_open = true;
        }
        let mut act = None;
        egui::ScrollArea::vertical().id_salt("lights tree").auto_shrink([false, true]).max_height(ui.available_height()).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            // groups first: what chases, moves and presets play on comes before the patch (user, 2026-12-01)
            self.group_rows(ui, rig);
            let clashes = rig.clashes();
            let sent: Vec<u16> = rig.bridges.iter().flat_map(|b| b.universes.iter().map(|u| u.number)).collect();
            // the patch folds away once set (board EasyRig); a clash opens it, since it needs fixing there
            if !clashes.is_empty() {
                self.folded.retain(|f| *f != "Patch");
            }
            let universes = sent.len();
            let summary = format!(
                "{}\t{}",
                lights(rig.fixtures.len()),
                if universes == 1 { "1 universe".into() } else { format!("{universes} universes") }
            );
            let open = rig.fixtures.is_empty() || crate::mapping::section_titled(ui, &mut self.folded, "Patch", "Patch", &summary, |_| {});
            for b in (0..rig.bridges.len()).filter(|_| open) {
                let bridge = &rig.bridges[b];
                let name = bridge_name(bridge);
                let tag = bridge.node.clone().unwrap_or_else(|| "broadcast".into());
                let strong = Row { indent: 10.0, swatch: None, name, tag: &tag, picked: false, marked: false, wrong: false, strong: true };
                let picked = self.bridge == Some(b) && self.picked.is_empty();
                let shown = Row { picked, ..strong };
                let response = row(ui, shown, "bridge").hint_with(ui, || {
                    Info::new(name, "One way out to the lights, with the universes it sends. Click shows it: Test, nodes, rate, offset.")
                });
                if response.clicked() {
                    (self.bridge, self.picked) = (Some(b), Vec::new());
                }
                crate::menu::context(&response, |ui| {
                    if crate::menu::item(ui, "Add universe", "", "The next universe, sent by this bridge on its next port.") {
                        act = Some(Act::AddUniverse(b));
                    }
                    crate::menu::separator(ui);
                    if crate::menu::danger(ui, "Remove bridge", "", "Its universes' lights stay, under Not sent.") {
                        act = Some(Act::RemoveBridge(b));
                    }
                });
                let numbers: Vec<u16> = bridge.universes.iter().map(|u| u.number).collect();
                for number in numbers {
                    self.universe_rows(ui, rig, number, Some(b), &clashes, &mut act);
                }
            }
            let mut unsent: Vec<u16> = rig.fixtures.iter().map(|f| f.universe).filter(|u| !sent.contains(u)).collect();
            unsent.sort_unstable();
            unsent.dedup();
            if open && !unsent.is_empty() {
                let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::hover());
                ui.painter().text(Pos2::new(rect.left() + 10.0, rect.center().y), Align2::LEFT_CENTER, "Not sent", body(12.0), ORANGE);
                response.hint(ui, "lights-not-sent");
                for number in unsent {
                    self.universe_rows(ui, rig, number, None, &clashes, &mut act);
                }
            }
            if rig.fixtures.is_empty() {
                egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                    crate::widgets::note(ui, "No lights yet.");
                });
            }
        });
        if let Some(act) = act {
            self.tree_act(rig, act);
        }
    }

    fn tree_act(&mut self, rig: &mut Rig, act: Act) {
        self.drag = None;
        match act {
            Act::NewGroup(members) => {
                let id = groups::new_group(rig, &members);
                self.renaming_group = rig.group(id).map(|g| (id, g.name.clone()));
            }
            Act::Duplicate(members) => {
                self.picked = duplicate(rig, &members);
                self.say(Ok(format!("Copied {} at the next free addresses", lights(self.picked.len()))));
            }
            Act::Remove(mut members) => {
                let count = remove_picked(rig, &mut members);
                self.picked.clear();
                self.say(Ok(format!("Removed {}", lights(count))));
            }
            Act::AddLights(universe) => self.adding = Some(add::Adding::new(universe)),
            Act::AddUniverse(b) => self.universe = add_universe(rig, b),
            Act::RemoveUniverse(b, number) => rig.bridges[b].universes.retain(|u| u.number != number),
            Act::RemoveBridge(b) => {
                rig.bridges.remove(b);
                self.bridge = None;
            }
        }
    }

    /// The tree strip's Add menu: lights, a universe on a named bridge, a bridge.
    fn add_menu(&mut self, ui: &mut Ui, rig: &mut Rig) {
        // one of each kind at once, the generic light, so a rig is sketched in a few clicks (user, 2026-12-01)
        for (label, key) in [
            ("Par", "generic/rgb"),
            ("Pixel bar", "generic/pixel-bar-16"),
            ("Moving head", "generic/moving-head"),
            ("Strobe", "generic/strobe"),
            ("Hazer", "generic/hazer"),
        ] {
            if crate::menu::item(ui, label, "", "Adds one at the next free address. It joins its kind's group.")
                && let Some(definition) = output::library().into_iter().find(|d| d.key == key)
            {
                let mode = definition.modes[0].name.clone();
                let first = add::after_the_last(rig, self.universe);
                let before = rig.fixtures.iter().filter(|f| f.definition == key).count();
                self.picked = add::add_lights(rig, &definition, &mode, add::How::One, 1, 1, (self.universe, first), None);
                // one at a time would land each on the last: step along as Add lights' cascade does
                for &i in &self.picked {
                    rig.fixtures[i].sample.shift([0.04 * (before % 10) as f32, 0.04 * (before % 10) as f32]);
                }
                ui.close();
            }
        }
        if crate::menu::item(ui, "Lights…", "", "Opens Add lights: a fixture, its mode and how many, at the next free addresses.") {
            self.adding = Some(add::Adding::new(self.universe));
            ui.close();
        }
        crate::menu::separator(ui);
        for b in 0..rig.bridges.len() {
            let label = format!("Universe on {}", bridge_name(&rig.bridges[b]));
            if crate::menu::item(ui, &label, "", "The next universe, sent by this bridge on its next port.") {
                self.universe = add_universe(rig, b);
                ui.close();
            }
        }
        if !self.picked.is_empty()
            && crate::menu::item(ui, "Group of picked lights", "", "A group of the picked lights, in the order picked.")
        {
            let id = groups::new_group(rig, &self.picked);
            self.renaming_group = rig.group(id).map(|g| (id, g.name.clone()));
            ui.close();
        }
        if !rig.has_kind_groups()
            && !rig.fixtures.is_empty()
            && crate::menu::item(ui, "Group for each kind", "", "All pars, All movers…: each holds its kind's lights, new ones too.")
        {
            rig.make_kind_groups();
            ui.close();
        }
        if crate::menu::item(ui, "Bridge", "", "Another way out (Art-Net, broadcast, 40 Hz) with a universe of its own.") {
            let number = next_universe(rig);
            rig.bridges.push(output::Bridge {
                universes: vec![output::Universe { number, port: number.saturating_sub(1) }],
                ..output::Bridge::default()
            });
            ui.close();
        }
    }

    /// A universe's row, then its lights; `bridge` is the one sending it.
    fn universe_rows(
        &mut self,
        ui: &mut Ui,
        rig: &Rig,
        number: u16,
        bridge: Option<usize>,
        clashes: &[output::Clash],
        act: &mut Option<Act>,
    ) {
        let members: Vec<usize> = (0..rig.fixtures.len()).filter(|i| rig.fixtures[*i].universe == number).collect();
        let clashing = clashes.iter().filter(|c| c.universe == number).count();
        let used: u16 = members.iter().map(|i| rig.footprint(&rig.fixtures[*i])).sum();
        let tag = match (clashing, members.is_empty()) {
            (0, true) => "empty".to_string(),
            (0, false) => format!("{used} ch"),
            (1, _) => "1 clash".into(),
            (n, _) => format!("{n} clashes"),
        };
        let name = format!("Universe {number}");
        let shown = Row {
            indent: 24.0,
            swatch: None,
            name: &name,
            tag: &tag,
            picked: false,
            marked: self.universe == number,
            wrong: clashing > 0,
            strong: false,
        };
        let response =
            row(ui, shown, "universe").hint_with(ui, || Info::new(&name, "Click to show its 512 channels in the grid under the picture."));
        if response.clicked() {
            self.universe = number;
        }
        crate::menu::context(&response, |ui| {
            if crate::menu::item(ui, "Add lights…", "", "Opens Add lights, starting at this universe's first free address.") {
                *act = Some(Act::AddLights(number));
            }
            if let Some(b) = bridge {
                crate::menu::separator(ui);
                if crate::menu::danger(ui, "Remove from bridge", "", "The bridge stops sending it; its lights stay, under Not sent.") {
                    *act = Some(Act::RemoveUniverse(b, number));
                }
            }
        });
        // lights in no slice group first, then each group (in the order its first light comes) under its row
        let mut groups: Vec<Option<&String>> = vec![None];
        for i in &members {
            let group = rig.fixtures[*i].group.as_ref();
            if !groups.contains(&group) {
                groups.push(group);
            }
        }
        let mut lines_shown: Vec<u32> = Vec::new();
        for group in groups {
            let inside: Vec<usize> = members.iter().copied().filter(|i| rig.fixtures[*i].group.as_ref() == group).collect();
            let base = match group {
                Some(name) => {
                    self.group_row(ui, name, &inside, act);
                    52.0
                }
                None => 38.0,
            };
            for i in inside {
                let indent = match rig.fixtures[i].line {
                    Some(id) => {
                        if !lines_shown.contains(&id) {
                            lines_shown.push(id);
                            self.line_row(ui, rig, id, base, act);
                        }
                        base + 14.0
                    }
                    None => base,
                };
                self.light_row(ui, rig, i, indent, clashes, act);
            }
        }
    }

    /// A slice group's row in a universe: a click picks its lights there.
    fn group_row(&mut self, ui: &mut Ui, name: &str, members: &[usize], act: &mut Option<Act>) {
        // "slice group": the lights desk's groups (`groups.rs`) share the tree
        let tag = format!("slice group\t{}", lights(members.len()));
        let whole = members.iter().all(|i| self.picked.contains(i));
        let shown = Row { indent: 38.0, swatch: None, name, tag: &tag, picked: false, marked: whole, wrong: false, strong: false };
        let response = row(ui, shown, "group").hint_with(ui, || {
            Info::new(name, "Lights in this slice group: its Chase, Strobe and Fill play on them too. Click picks them.")
        });
        if response.clicked() {
            self.picked = members.to_vec();
        }
        lights_menu(&response, members, act);
    }

    fn line_row(&mut self, ui: &mut Ui, rig: &Rig, id: u32, indent: f32, act: &mut Option<Act>) {
        let members = rig.on_line(id);
        let Some(first) = members.first().map(|i| &rig.fixtures[*i]) else { return };
        let tag = format!("line of {}", members.len());
        let whole = !members.is_empty() && members.iter().all(|i| self.picked.contains(i));
        let shown = Row {
            indent,
            swatch: Some(swatch(rig, first)),
            name: "Line",
            tag: &tag,
            picked: false,
            marked: whole,
            wrong: false,
            strong: false,
        };
        let response = row(ui, shown, "line of lights").hint(ui, "lights-line");
        lights_menu(&response, &members, act);
        if response.clicked() {
            self.picked = members;
        }
    }

    fn light_row(&mut self, ui: &mut Ui, rig: &Rig, i: usize, indent: f32, clashes: &[output::Clash], act: &mut Option<Act>) {
        let fixture = &rig.fixtures[i];
        let missing = rig.mode_of(fixture).is_none();
        let clashing = clashes.iter().any(|c| c.fixtures.contains(&i));
        let place = address(fixture.universe, fixture.address);
        let what = match rig.mode_of(fixture) {
            None => "missing".to_string(),
            Some((definition, mode)) if matches!(definition.kind, LightKind::PixelBar | LightKind::Panel) => {
                format!("{} px", mode.channels.iter().map(|c| c.cell + 1).max().unwrap_or(1))
            }
            Some((_, mode)) => format!("{} ch", mode.channels.len()),
        };
        let tag = if clashing { format!("{place}\toverlaps") } else { format!("{place}\t{what}") };
        let shown = Row {
            indent,
            swatch: Some(swatch(rig, fixture)),
            name: &fixture.name,
            tag: &tag,
            picked: self.picked.first() == Some(&i),
            marked: self.picked.contains(&i),
            wrong: missing || clashing,
            strong: false,
        };
        let name = fixture.name.clone();
        let response = row(ui, shown, "light").hint_with(ui, || {
            let body = if missing {
                "Its fixture is not in this output setup, so it sends nothing. It still holds its first channel."
            } else if clashing {
                "It shares channels with another light: the grid shows where, and its fix button moves this one."
            } else {
                "Click picks it (⇧ adds); its line is picked with it from the picture."
            };
            Info::new(name, body)
        });
        if response.clicked() {
            if ui.input(|input| input.modifiers.shift || input.modifiers.command) {
                match self.picked.iter().position(|p| *p == i) {
                    Some(at) => _ = self.picked.remove(at),
                    None => self.picked.push(i),
                }
            } else {
                self.picked = vec![i];
            }
            self.universe = fixture.universe;
        }
        // the menu acts on the pick when this light is in it, as ⌘D and ⌫ do, else on this light alone
        let members = if self.picked.contains(&i) { self.picked.clone() } else { vec![i] };
        lights_menu(&response, &members, act);
    }
}

/// The universe a new bridge universe should be: the first that has lights but no bridge sends (Add
/// lights and ⌘D spill lights into the next universe), else one no bridge or light has yet.
pub(super) fn next_universe(rig: &Rig) -> u16 {
    let sent: Vec<u16> = rig.bridges.iter().flat_map(|b| b.universes.iter().map(|u| u.number)).collect();
    let unsent = rig.fixtures.iter().map(|f| f.universe).filter(|u| !sent.contains(u)).min();
    unsent.unwrap_or_else(|| sent.iter().copied().chain(rig.fixtures.iter().map(|f| f.universe)).max().unwrap_or(0).saturating_add(1))
}
