//! The Library (boards BuildNone and the rest): chases, moves, then presets by kind, each row with its
//! swatch and length; the strip's Add menu; a row's menu (Put on a pad, Rename, Duplicate, Delete).
use super::*;

/// What a row's menu asked for, done after the rows are drawn.
enum RowAct {
    Pad(Item),
    Rename(Item),
    Duplicate(Item),
    Delete(Item),
}

impl Rigging {
    pub(super) fn library(&mut self, ui: &mut Ui, rig: &mut Rig) {
        let count = (rig.chases.len() + rig.moves.len() + rig.presets.len()).to_string();
        let header = crate::widgets::strip(ui, "Library", &count);
        let mut bar = crate::widgets::StripBar::new(ui, crate::widgets::strip_room_before(ui, header, "Library", &count), 4.0);
        let add = bar.add("add", |ui| {
            Button::new("").with_icon(crate::icons::Icon::Plus).named("New").menu().height(18.0).show(ui).hint(ui, "desk-new")
        });
        let mut made = None;
        if let Some(add) = add {
            egui::Popup::menu(&add).width(crate::menu::WIDTH).show(|ui| {
                ui.set_min_width(crate::menu::WIDTH);
                for (label, what, body) in [
                    ("Chase", NewItem::Chase, "Steps on the beat along a group: a comet, a sweep, odd and even."),
                    ("Move", NewItem::Move, "Movers going round points or a shape on the beat."),
                    ("Colour preset", NewItem::Preset(PresetKind::Colour), "One colour for the lights of its groups."),
                    ("Spot", NewItem::Preset(PresetKind::Position), "A place in the room each mover is aimed at by hand."),
                    ("Beam preset", NewItem::Preset(PresetKind::Beam), "Zoom, focus, frost, gobo or prism for its groups."),
                ] {
                    if crate::menu::item(ui, label, "", body) {
                        made = Some(what);
                        ui.close();
                    }
                }
            });
        }
        if let Some(what) = made {
            self.new_item(rig, what);
        }
        let mut act = None;
        egui::ScrollArea::vertical().id_salt("library").auto_shrink([false, true]).max_height(ui.available_height()).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            groups::list_heading(ui, "Chases", &rig.chases.len().to_string());
            for chase in &rig.chases {
                let swatch = rig.group_lights(chase.group).first().map(|i| swatch(rig, &rig.fixtures[*i]));
                self.library_row(ui, rig, Item::Chase(chase.id), (&chase.name, swatch, &length_words(chase.length_beats)), &mut act);
            }
            groups::list_heading(ui, "Moves", &rig.moves.len().to_string());
            for movement in &rig.moves {
                let shown = (movement.name.as_str(), Some(LIGHT_MOVER), length_words(movement.length()));
                self.library_row(ui, rig, Item::Move(movement.id), (shown.0, shown.1, &shown.2), &mut act);
            }
            for kind in [PresetKind::Colour, PresetKind::Position, PresetKind::Beam] {
                let of_kind: Vec<&Preset> = rig.presets.iter().filter(|p| p.look.kind() == kind).collect();
                let heading = match kind {
                    PresetKind::Colour => "Colour presets",
                    PresetKind::Position => "Spots",
                    PresetKind::Beam => "Beam presets",
                };
                groups::list_heading(ui, heading, &of_kind.len().to_string());
                for preset in of_kind {
                    let (swatch, tag) = preset_row(rig, preset);
                    self.library_row(ui, rig, Item::Preset(preset.id), (&preset.name, swatch, &tag), &mut act);
                }
            }
        });
        if let Some(act) = act {
            match act {
                RowAct::Pad(item) => {
                    let row = row_of(rig, item);
                    let id = put_on_pad(rig, row, item.does());
                    let slot = rig.pad(id).map_or(0, |p| p.slot);
                    self.say(Ok(format!("On {}, pad {}. ⌘Z undoes.", row.name(), slot + 1)));
                }
                RowAct::Rename(item) => self.building.renaming = Some((item, item_name(rig, item))),
                RowAct::Duplicate(item) => self.duplicate_item(rig, item),
                RowAct::Delete(item) => self.delete_item(rig, item),
            }
        }
    }

    /// One item's row; `shown` is its name, swatch and tag.
    fn library_row(&mut self, ui: &mut Ui, rig: &Rig, item: Item, shown: (&str, Option<Color32>, &str), act: &mut Option<RowAct>) {
        let (name, swatch, tag) = shown;
        if let Some((renaming, typed)) = &mut self.building.renaming
            && *renaming == item
        {
            let mut done = false;
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                done = crate::widgets::draft_field(ui, typed, "Name", ui.available_width() - 10.0);
            });
            if done {
                let typed = typed.trim().to_string();
                self.building.renaming = None;
                if !typed.is_empty() {
                    *act = None;
                    self.building.renamed_to = Some((item, typed));
                }
            }
            return;
        }
        let picked = self.building.picked == Some(item);
        let shown = tree::Row { indent: 18.0, swatch, name, tag, picked, marked: false, wrong: false, strong: false };
        let response = tree::row(ui, shown, "library item").hint(ui, "desk-library-row");
        if response.clicked() {
            self.building.picked = Some(item);
            if let Some(group) = match item {
                Item::Chase(id) => rig.chase(id).map(|c| c.group),
                Item::Move(id) => rig.moves_by_id(id).map(|m| m.group),
                Item::Preset(id) => rig.preset(id).and_then(|p| p.groups.first().copied()),
            } {
                self.building.last_group = Some(group).filter(|g| *g != 0);
            }
        }
        if response.double_clicked() {
            *act = Some(RowAct::Rename(item));
        }
        crate::menu::context(&response, |ui| {
            if crate::menu::item(ui, "Put on a pad", "", "Puts it on the first free pad of its row in Play live.") {
                *act = Some(RowAct::Pad(item));
            }
            if crate::menu::item(ui, "Rename", "↵", "Gives it another name; its pads follow.") {
                *act = Some(RowAct::Rename(item));
            }
            if crate::menu::item(ui, "Duplicate", "⌘D", "A copy beside it, to vary.") {
                *act = Some(RowAct::Duplicate(item));
            }
            crate::menu::separator(ui);
            if crate::menu::danger(ui, "Delete", "⌫", "Deletes it and the pads that play it.") {
                *act = Some(RowAct::Delete(item));
            }
        });
    }

    /// A rename typed in the Library, put into the rig.
    pub(in crate::lights) fn apply_item_rename(&mut self, rig: &mut Rig) {
        let Some((item, name)) = self.building.renamed_to.take() else { return };
        match item {
            Item::Chase(id) => rig.chases.iter_mut().filter(|c| c.id == id).for_each(|c| c.name = name.clone()),
            Item::Move(id) => rig.moves.iter_mut().filter(|m| m.id == id).for_each(|m| m.name = name.clone()),
            Item::Preset(id) => rig.presets.iter_mut().filter(|p| p.id == id).for_each(|p| p.name = name.clone()),
        }
    }
}

/// A preset row's swatch and tag: a colour's own colour; how many are focused of a position; what a beam stores.
fn preset_row(rig: &Rig, preset: &Preset) -> (Option<Color32>, String) {
    match &preset.look {
        Look::Colour { colour, .. } => {
            let [r, g, b] = colour.rgb().map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8);
            (Some(Color32::from_rgb(r, g, b)), String::new())
        }
        Look::Position { aims, .. } => {
            let lights = output::reached(rig, &output::Reach::All, &preset.groups);
            let movers =
                lights.iter().filter(|l| rig.light(**l).and_then(|i| rig.mode_of(&rig.fixtures[i])).is_some_and(|(_, m)| moves_head(m)));
            let count = movers.clone().count();
            let focused = movers.filter(|l| aims.iter().any(|a| a.light == **l)).count();
            (Some(LIGHT_MOVER), if focused < count { format!("{focused} of {count}") } else { String::new() })
        }
        Look::Beam { values } => {
            let names: Vec<String> = values.iter().map(|(f, _)| feature_name(f).to_lowercase()).collect();
            (Some(LIGHT_MOVER), names.join(" "))
        }
    }
}
