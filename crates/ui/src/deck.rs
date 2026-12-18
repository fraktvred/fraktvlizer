//! Perform's show structure, after the Main and Panels boards: the deck tabs, layer group rows,
//! what the layer, column and group menus do to the show, and the group and composition
//! inspectors. The changes themselves are in `structure.rs`.
//!
//! Menus and drops inside the deck only queue an `Act`; `App::acts` runs them once the deck is
//! drawn, because they renumber the layers and columns the drawing is walking over.
use crate::App;
use crate::colour_picker::Offers;
use crate::icons::Icon;
use crate::info::{Hint, Info};
use crate::menu;
use crate::params::param_percent;
use crate::structure::{self, Moved};
use crate::style::*;
use crate::view::{Drag, Inspect, Rename};
use crate::widgets::{Button, Value, picked_row, picker_sized, reachable, section};
use eframe::egui::{self, Pos2, Rect, Role, Sense, Ui, Vec2, WidgetInfo};
use engine::{Effect, Show};

/// Height of a group's row above its layers.
pub const GROUP_ROW: f32 = 26.0;
/// How far a grouped layer's header is moved in.
pub const INDENT: f32 = 12.0;

/// A change to the show's structure, run after the deck is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    AddLayer,
    InsertLayer {
        at: usize,
        group: Option<usize>,
    },
    DuplicateLayer(usize),
    DeleteLayer(usize),
    MoveLayer(usize, bool),
    MoveLayerTo(usize, usize),
    GroupWithBelow(usize),
    /// The selected layer with the others selected (`App::also_selected`).
    GroupSelected,
    /// The selected layer and the others selected, as `GroupSelected`.
    DeleteSelected,
    Ungroup(usize),
    MoveToGroup(usize, usize),
    AddLayerToGroup(usize),
    DeleteGroup(usize),
    AddColumn,
    InsertColumn(usize),
    DuplicateColumn(usize),
    DeleteColumn(usize),
    AddDeck,
    SwitchDeck(usize),
    StopDeck(usize),
    DeleteDeck(usize),
}

/// The composition sizes the Size picker offers.
pub const SIZES: [(u32, u32, &str); 4] = [(1280, 720, "HD"), (1920, 1080, "Full HD"), (3840, 1080, "2 × Full HD wide"), (3840, 2160, "4K")];
pub const RATES: [u32; 6] = [24, 25, 30, 50, 60, 120];

impl App {
    /// Run a structure change now, and carry what points into the deck along with it.
    pub fn act(&mut self, act: Act, show: &mut Show) {
        let before = structure::Ids::of(show);
        let (moved, select) = match act {
            Act::AddLayer => {
                let (moved, at) = structure::add_layer(show);
                (moved, Some(at))
            }
            Act::InsertLayer { at, group } => {
                let (moved, at) = structure::insert_layer(show, at, group);
                (moved, Some(at))
            }
            Act::DuplicateLayer(index) => {
                structure::duplicate_layer(show, index).map_or((Moved::Nothing, None), |(moved, at)| (moved, Some(at)))
            }
            Act::DeleteLayer(index) => (structure::delete_layers(show, &[index]), None),
            Act::DeleteSelected => {
                let picked: Vec<usize> = std::iter::once(self.selected).chain(self.also_selected.iter().copied()).collect();
                (structure::delete_layers(show, &picked), None)
            }
            Act::MoveLayer(index, up) => {
                let moved = structure::move_layer(show, index, up);
                let at = moved.layer(index);
                (moved, at)
            }
            Act::MoveLayerTo(from, to) => {
                let moved = structure::move_layer_to(show, from, to);
                let at = moved.layer(from);
                (moved, at)
            }
            Act::GroupWithBelow(index) => {
                if structure::group_with_below(show, index).is_none() {
                    self.refuse("These two layers are in different groups: ungroup one first");
                }
                (Moved::Nothing, None)
            }
            Act::GroupSelected => {
                let picked: Vec<usize> = std::iter::once(self.selected).chain(self.also_selected.iter().copied()).collect();
                match structure::group_layers(show, &picked) {
                    Some((moved, _)) => {
                        let at = moved.layer(self.selected);
                        (moved, at)
                    }
                    None => {
                        self.refuse("These layers are in different groups: ungroup one first");
                        (Moved::Nothing, None)
                    }
                }
            }
            Act::Ungroup(group) => {
                structure::ungroup(show, group);
                (Moved::Nothing, None)
            }
            Act::MoveToGroup(index, group) => {
                let moved = structure::move_to_group(show, index, group);
                let at = moved.layer(index);
                (moved, at)
            }
            Act::AddLayerToGroup(group) => {
                structure::add_layer_to_group(show, group).map_or((Moved::Nothing, None), |(moved, at)| (moved, Some(at)))
            }
            Act::DeleteGroup(group) => (structure::delete_group(show, group), None),
            Act::AddColumn => (structure::insert_column(show, structure::columns(show)), None),
            Act::InsertColumn(at) => (structure::insert_column(show, at), None),
            Act::DuplicateColumn(index) => (structure::duplicate_column(show, index), None),
            Act::DeleteColumn(index) => {
                let moved = structure::delete_column(show, index);
                if moved == Moved::Nothing {
                    self.refuse("A show keeps at least one column");
                }
                (moved, None)
            }
            Act::AddDeck => {
                structure::add_deck(show);
                (Moved::Nothing, None)
            }
            Act::SwitchDeck(index) => {
                structure::switch_deck(show, index);
                (Moved::Nothing, None)
            }
            Act::StopDeck(index) => {
                // Stop, as from the layer: the layer's transition fades it out
                for at in structure::deck_playing(show, index) {
                    show.layers[at].stop();
                }
                (Moved::Nothing, None)
            }
            Act::DeleteDeck(index) => {
                let moved = structure::delete_deck(show, index);
                if moved == Moved::Nothing {
                    self.refuse("A show keeps at least one deck");
                }
                (moved, None)
            }
        };
        if matches!(act, Act::AddDeck | Act::SwitchDeck(_) | Act::DeleteDeck(_)) {
            (self.cue, self.clip_picked, self.queued) = (None, None, Vec::new());
            self.also_picked.clear();
            self.forget_pictures();
        }
        self.restructure(moved, &before, show);
        self.also_selected.clear();
        if let Some(at) = select {
            (self.selected, self.inspect) = (at, Inspect::Layer);
        }
        if matches!(self.inspect, Inspect::Group(group) if group >= show.groups.len()) {
            self.inspect = Inspect::Layer;
        }
        self.selected = self.selected.min(show.layers.len().saturating_sub(1));
    }

    /// Run what the deck's menus and drops queued this frame.
    pub fn acts(&mut self, show: &mut Show) {
        // taken: `act` needs the whole deck, and the queue must end the frame empty
        for act in std::mem::take(&mut self.pending) {
            self.act(act, show);
        }
    }

    /// The deck tabs at the left of the deck's strip: a click shows a deck, a double-click
    /// renames it, + adds one. Tabs past `rect`'s right end are cut off there. Returns where
    /// the tabs end.
    pub fn deck_tabs(&mut self, ui: &mut Ui, show: &Show, rect: Rect) -> f32 {
        // a ROW 1 px off the 24 px strip's edges, as every toolbar (`toolbar::Toolbar`)
        let room = Rect::from_min_max(Pos2::new(rect.left() + 4.0, rect.top() + 1.0), Pos2::new(rect.right(), rect.bottom() - 1.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(room));
        child.set_clip_rect(room.intersect(child.clip_rect()));
        child.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.0;
            let names = structure::deck_names(show);
            let shown = show.deck.min(names.len() - 1);
            for (index, name) in names.iter().enumerate() {
                if self.renaming.as_ref().is_some_and(|(what, _)| *what == Rename::Deck(index)) {
                    self.rename_field(ui, 90.0);
                    continue;
                }
                // a play icon on every deck with a clip on the output, so a deck shows what others still play
                let mut tab = Button::new(name).picked(index == shown).quiet();
                if !structure::deck_playing(show, index).is_empty() {
                    tab = tab.with_icon(Icon::Play);
                }
                let tab = tab.show(ui).hint(ui, "decks");
                if self.map_spot(ui, tab.rect, crate::controls::Target::Deck(index), show) {
                    continue;
                }
                if tab.double_clicked() {
                    self.renaming = Some((Rename::Deck(index), name.clone()));
                } else if tab.clicked() {
                    self.pending.push(Act::SwitchDeck(index));
                }
                menu::context(&tab, |ui| {
                    if menu::item(ui, "Show", "⌘1–9", "Shows this deck’s clips in the grid; what plays keeps playing.") {
                        self.pending.push(Act::SwitchDeck(index));
                    }
                    if structure::deck_playing(show, index).is_empty() {
                        menu::disabled(ui, "Stop deck", "", "Nothing from this deck is on the output.");
                    } else if menu::item(
                        ui,
                        "Stop deck",
                        "",
                        "Stops every clip from this deck on the output, even while another deck shows.",
                    ) {
                        self.pending.push(Act::StopDeck(index));
                    }
                    if menu::item(ui, "Rename", "↵", "Names the deck.") {
                        self.renaming = Some((Rename::Deck(index), name.clone()));
                    }
                    self.map_item(ui, crate::controls::Target::Deck(index), show);
                    menu::separator(ui);
                    if names.len() > 1 {
                        if menu::danger(ui, "Delete deck", "", "Removes the deck and its clips; [⌘Z] brings it back.") {
                            if !structure::deck_playing(show, index).is_empty() {
                                self.deleting_deck = Some(index);
                            } else {
                                self.pending.push(Act::DeleteDeck(index));
                            }
                        }
                    } else {
                        menu::disabled(ui, "Delete deck", "", "A show keeps at least one deck.");
                    }
                });
            }
            let add = Button::new("+").quiet().show(ui);
            reachable(ui, &add, || WidgetInfo::labeled(Role::Button, true, "New deck"));
            if add.hint(ui, "more-new-deck").clicked() {
                self.pending.push(Act::AddDeck);
            }
        });
        self.delete_deck_modal(ui.ctx(), show);
        child.min_rect().right().min(room.right())
    }

    /// Asks before deleting a deck whose clips are on the output, naming each layer that would go
    /// dark and what it shows. The orange ticks are the app's "the output changes" colour.
    fn delete_deck_modal(&mut self, ctx: &egui::Context, show: &Show) {
        const LISTED: usize = 6;
        let Some(index) = self.deleting_deck.filter(|index| *index < show.decks.len()) else {
            self.deleting_deck = None;
            return;
        };
        let layers = structure::deck_playing(show, index);
        let name = &show.decks[index].name;
        let mut footer = crate::dialog::Footer::new();
        footer.cancel("Cancel").danger("Delete deck", true);
        let shown = crate::dialog::Dialog::modal("delete deck", "Delete deck", &self.lit).show(ctx, footer, |ui| {
            let them = if layers.len() == 1 { "a layer" } else { "these layers" };
            crate::dialog::says(ui, &format!("Deleting {name} stops {them} on the output:"), "");
            ui.add_space(8.0);
            for &at in layers.iter().take(LISTED) {
                let layer = &show.layers[at];
                let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(Rect::from_min_size(row.left_top() + Vec2::new(0.0, 5.0), Vec2::new(2.0, ROW - 10.0)), 0.0, ORANGE);
                painter.text(row.left_center() + Vec2::new(12.0, 0.0), egui::Align2::LEFT_CENTER, &layer.name, body(12.0), DIM);
                let clip = layer.live().map_or("".into(), |clip| clip.title());
                painter.text(row.left_center() + Vec2::new(120.0, 0.0), egui::Align2::LEFT_CENTER, clip, body(12.0), FG);
            }
            if layers.len() > LISTED {
                ui.label(egui::RichText::new(format!("and {} more", layers.len() - LISTED)).font(body(12.0)).color(MUTE));
            }
            ui.add_space(8.0);
            ui.label(egui::RichText::new(crate::keys::os("⌘Z brings the deck back, but not what played.")).font(body(11.5)).color(DIM));
        });
        let answer = if shown.cancelled { Some(false) } else { shown.picked };
        if let Some(delete) = answer {
            self.deleting_deck = None;
            if delete {
                self.pending.push(Act::DeleteDeck(index));
            }
        }
    }

    /// A group's header above its layers, as wide as a layer header: fold, name, opacity, its effects' count,
    /// Bypass and Solo. Its column fire buttons are `lanes`'s.
    pub fn layer_group_row(&mut self, ui: &mut Ui, show: &mut Show, index: usize, rect: Rect) {
        let response = ui.interact(rect, ui.scope_id().with(("group", index)), Sense::click());
        if response.clicked() {
            self.inspect = Inspect::Group(index);
        }
        if response.double_clicked() {
            self.renaming = Some((Rename::Group(index), show.groups[index].name.clone()));
        }
        let dropping = response.dnd_hover_payload::<Drag>().is_some_and(|drag| matches!(*drag, Drag::Effect(_) | Drag::Layer(_)));
        if let Some(drag) = response.dnd_release_payload::<Drag>() {
            match &*drag {
                Drag::Effect(name) => {
                    if let Some(effect) = Effect::new(name) {
                        show.groups[index].effects.push(effect);
                    }
                }
                Drag::Layer(layer) => self.pending.push(Act::MoveToGroup(*layer, index)),
                _ => {}
            }
        }
        let picked = self.inspect == Inspect::Group(index);
        if picked {
            picked_row(ui.painter(), rect);
        } else {
            ui.painter().rect_filled(rect, 0.0, CONTROL);
        }
        if dropping {
            crate::view::drop_look(ui, rect);
        }
        let layers = structure::members(show, index).len();
        let group = &mut show.groups[index];
        let name = group.name.clone();
        reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, picked, format!("Group {name}")));
        let response = response.hint_with(ui, || Info {
            title: format!("{name} (group of {layers} layer{})", if layers == 1 { "" } else { "s" }),
            ..crate::info::text("group")
        });
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("group-ui", index)).max_rect(rect.shrink2(Vec2::new(6.0, 4.0))));
        let mut spots = Vec::new();
        child.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let fold =
                Button::icon(if group.folded { Icon::Right } else { Icon::Down }, if group.folded { "Unfold group" } else { "Fold group" })
                    .quiet()
                    .small()
                    .show(ui);
            if fold.clicked() {
                group.folded = !group.folded;
            }
            let renaming = self.renaming.as_ref().is_some_and(|(what, _)| *what == Rename::Group(index));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let solo = Button::new("S").on(group.solo).small().show(ui).hint(ui, "more-solo-group");
                if solo.clicked() && !self.map_mode {
                    group.solo = !group.solo;
                }
                spots.push((solo.rect, crate::controls::Target::GroupSolo(index)));
                let bypass = Button::new("B").on(group.bypass).small().show(ui).hint(ui, "more-bypass-group");
                if bypass.clicked() && !self.map_mode {
                    group.bypass = !group.bypass;
                }
                spots.push((bypass.rect, crate::controls::Target::GroupBypass(index)));
                ui.add_space(4.0);
                // blend and the effect chain are in the group's inspector: the row is as narrow as a layer header,
                // so the columns beside it hold the group's own fire buttons
                Value::new("", &mut group.opacity.value, 0.0..=1.0)
                    .default(1.0)
                    .percent()
                    .quiet()
                    .height(18.0)
                    .show(ui, 52.0)
                    .hint(ui, "opacity");
                if !group.effects.is_empty() {
                    ui.label(egui::RichText::new(format!("FX {}", group.effects.len())).font(mono(10.0)).color(MUTE));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    if renaming {
                        self.rename_field(ui, ui.available_width());
                    } else {
                        let colour = if group.bypass { MUTE } else { FG };
                        let name = egui::RichText::new(&group.name).font(semibold(12.0)).color(colour);
                        ui.add(egui::Label::new(name).truncate());
                    }
                });
            });
        });
        for (spot, target) in spots {
            self.map_spot(ui, spot, target, show);
        }
        menu::context(&response, |ui| {
            let folded = show.groups[index].folded;
            if menu::item(
                ui,
                if folded { "Unfold" } else { "Fold" },
                "",
                "Hides the group’s layers in the deck to save room. A click on its arrow does the same.",
            ) {
                show.groups[index].folded = !folded;
            }
            if menu::item(ui, "Add layer to group", "", "Adds an empty layer on top of the group’s layers.") {
                self.pending.push(Act::AddLayerToGroup(index));
            }
            menu::submenu(ui, "Add effect", "Adds an effect to the end of the group’s chain.", |ui| {
                crate::view::effect_items(ui, |name| show.groups[index].effects.extend(Effect::new(name)));
            });
            if menu::item(ui, "Rename", "↵", "Names the group.") {
                self.renaming = Some((Rename::Group(index), show.groups[index].name.clone()));
            }
            menu::separator(ui);
            if menu::item(ui, "Ungroup", "⇧⌘G", "Removes the group and its effects; the layers stay.") {
                self.pending.push(Act::Ungroup(index));
            }
            if menu::danger(ui, "Clear group", "", "Empties every slot of its layers in this deck; [⌘Z] brings the clips back.") {
                let layers: Vec<usize> = (0..show.layers.len()).filter(|&i| show.layers[i].group == Some(index)).collect();
                self.clear_layers(show, &layers);
            }
            if menu::danger(ui, "Delete group and layers", "", "Removes the group and every layer in it; [⌘Z] brings them back.") {
                self.pending.push(Act::DeleteGroup(index));
            }
        });
    }

    /// The structure items of a layer's menu, before its effects.
    pub fn layer_structure_items(&mut self, ui: &mut Ui, show: &Show, index: usize) {
        let group = show.layers[index].group;
        if menu::item(ui, "Insert layer above", "", "Adds an empty layer above this one.") {
            self.pending.push(Act::InsertLayer { at: index + 1, group });
        }
        if menu::item(ui, "Insert layer below", "", "Adds an empty layer below this one.") {
            self.pending.push(Act::InsertLayer { at: index, group });
        }
        if menu::item(ui, "Duplicate layer", "⌘D", "Copies the layer above it, with its clips in every deck; the copy does not play.") {
            self.pending.push(Act::DuplicateLayer(index));
        }
        menu::separator(ui);
        if menu::item(ui, "Move up", "⌥↑", "Moves it over the layer above; at a group’s edge it steps out first.") {
            self.pending.push(Act::MoveLayer(index, true));
        }
        if menu::item(ui, "Move down", "⌥↓", "Moves it under the layer below; at a group’s edge it steps out first.") {
            self.pending.push(Act::MoveLayer(index, false));
        }
        if !self.also_selected.is_empty() {
            if menu::item(ui, "Group selected layers", "⌘G", "Puts the selected layers in one group.") {
                self.pending.push(Act::GroupSelected);
            }
        } else if index == 0 {
            menu::disabled(ui, "Group with layer below", "⌘G", "The bottom layer has no layer below it.");
        } else if menu::item(ui, "Group with layer below", "⌘G", "Puts both in one group: a new one, or the one either is in.") {
            self.pending.push(Act::GroupWithBelow(index));
        }
        let others: Vec<(usize, String)> =
            show.groups.iter().enumerate().filter(|(g, _)| Some(*g) != group).map(|(g, group)| (g, group.name.clone())).collect();
        if others.is_empty() {
            menu::disabled(ui, "Move to group", "▸", "There is no other group yet; *Group with layer below* makes one.");
        } else {
            menu::submenu(ui, "Move to group", "Puts this layer on top of another group’s layers.", |ui| {
                for (g, name) in &others {
                    if menu::item(ui, name, "", "Moves the layer into this group.") {
                        self.pending.push(Act::MoveToGroup(index, *g));
                    }
                }
            });
        }
        menu::separator(ui);
    }

    /// The structure items of a column's menu: everything but Fire and Clear.
    pub fn column_structure_items(&mut self, ui: &mut Ui, column: usize) {
        if menu::item(ui, "Insert column before", "", "Adds an empty column to the left.") {
            self.pending.push(Act::InsertColumn(column));
        }
        if menu::item(ui, "Insert column after", "", "Adds an empty column to the right.") {
            self.pending.push(Act::InsertColumn(column + 1));
        }
        if menu::item(ui, "Duplicate column", "", "Copies its clips into a new column to the right.") {
            self.pending.push(Act::DuplicateColumn(column));
        }
    }

    /// The group inspector: blend, opacity and the group's effect chain.
    pub fn group_inspector(&mut self, ui: &mut Ui, show: &mut Show, index: usize) {
        let signals = self.signals();
        let width = ui.available_width();
        let paused = self.own_group_paused(show, index);
        let group = &mut show.groups[index];
        // no "Group" heading: the strip above names the group
        ui.add_space(6.0);
        crate::view::blend_picker(ui, "Blend", &mut group.blend, Vec2::new(width, ROW));
        param_percent(ui, "group-opacity", "Opacity", &mut group.opacity, 1.0, &signals, width, Default::default());
        crate::autopilot::own_rows(ui, &mut group.autopilot, "Off", width, paused.as_deref());
        let (mut spots, mut mapped) = (Vec::new(), None);
        // shortcut: group parameters are not mapping targets (group indices change as groups come and go); give groups ids if that is
        // wanted
        let mut band = self.depth_band();
        crate::view::chain(ui, "Group effects", &mut group.effects, &signals, width, None, &mut spots, &mut mapped, &mut band);
        self.ask_depth_band(band);
        // in the frame its button was clicked, never later out of the blue
        self.find_plugin(show);
    }

    /// The Master panel (M, the MASTER lane): the composition's effects first, then the strobe's and
    /// flash's colour, then the composition's settings (name, size, frame rate, background).
    pub fn composition_inspector(&mut self, ui: &mut Ui, show: &mut Show) {
        let signals = self.signals();
        let width = ui.available_width();
        let (mut spots, mut mapped) = (Vec::new(), None);
        let mut band = self.depth_band();
        crate::view::chain(
            ui,
            "Effects",
            &mut show.effects,
            &signals,
            width,
            Some(&|effect, param| crate::controls::Target::CompositionEffect { effect, param }),
            &mut spots,
            &mut mapped,
            &mut band,
        );
        self.ask_depth_band(band);
        self.find_plugin(show);
        section(ui, "Strobe and flash");
        let strobe = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                ui.label(egui::RichText::new("Colour").font(body(12.0)).color(MUTE));
                let size = Vec2::new(40.0, ROW);
                let hint = || crate::info::text("set-strobe-colour");
                let channel = crate::colour_picker::colour_button(
                    ui,
                    "master strobe",
                    &mut show.master.strobe_colour,
                    &signals,
                    size,
                    Offers::ALL,
                    hint,
                );
                let black = show.master.strobe_over_black;
                if Button::new("Over black").toggle(black).show(ui).hint(ui, "set-strobe-over").clicked() {
                    show.master.strobe_over_black = !black;
                }
                channel
            })
            .inner;
        if let Some(channel) = strobe {
            mapped = Some(crate::controls::Target::Colour { layer: None, column: None, effect: None, colour: Some(0), channel });
        }
        ui.add_space(6.0);
        section(ui, "Settings");
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Name").font(body(12.0)).color(MUTE));
            crate::widgets::field(ui, &mut show.name, "Untitled", ui.available_width());
        })
        .response
        .hint(ui, "comp");
        let size = SIZES.iter().find(|(w, h, _)| (*w, *h) == (show.width, show.height)).map_or_else(
            || (crate::widgets::size_label(show.width, show.height), "Custom"),
            |(w, h, name)| (crate::widgets::size_label(*w, *h), *name),
        );
        let mut picked = None;
        crate::widgets::picker_detailed(ui, "Size", (&size.0, size.1), Vec2::new(width, ROW), true, |ui| {
            for (w, h, name) in SIZES {
                if menu::choice(ui, &crate::widgets::size_label(w, h), name, (w, h) == (show.width, show.height)) {
                    picked = Some((w, h));
                }
            }
            menu::disabled(ui, "Custom…", "1 to 8192 a side", "Type the size in the *Width* and *Height* boxes.");
        })
        .hint(ui, "comp");
        if let Some((w, h)) = picked {
            (show.width, show.height) = (w, h);
        }
        let half = (width - 5.0) / 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            for (label, value) in [("Width", &mut show.width), ("Height", &mut show.height)] {
                let mut typed = *value as f32;
                Value::new(label, &mut typed, 1.0..=8192.0)
                    .default(if label == "Width" { 1920.0 } else { 1080.0 })
                    .integer()
                    .show(ui, half)
                    .hint(ui, "comp");
                *value = typed.round().clamp(1.0, 8192.0) as u32;
            }
        });
        let background = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let mut rate = None;
                picker_sized(ui, "Frame rate", &show.fps.to_string(), Vec2::new(half, ROW), true, |ui| {
                    for fps in RATES {
                        if menu::choice(ui, &fps.to_string(), "fps", fps == show.fps) {
                            rate = Some(fps);
                        }
                    }
                })
                .hint(ui, "more-frame-rate");
                if let Some(fps) = rate {
                    show.fps = fps;
                }
                ui.label(egui::RichText::new("Background").font(body(12.0)).color(MUTE));
                let size = Vec2::new(40.0, ROW);
                let hint = || crate::info::text("more-background");
                crate::colour_picker::colour_button(ui, "background", &mut show.background, &signals, size, Offers::ALL, hint)
            })
            .inner;
        crate::widgets::note(ui, "Output mappings keep their shape at any size: every position in them is a fraction.");
        if let Some(channel) = background {
            mapped = Some(crate::controls::Target::Colour { layer: None, column: None, effect: None, colour: None, channel });
        }
        for (rect, target) in spots {
            self.map_spot(ui, rect, target, show);
        }
        if let Some(target) = mapped {
            self.map_to(target, show);
        }
    }
}
