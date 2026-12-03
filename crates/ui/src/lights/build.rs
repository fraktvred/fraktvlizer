//! Build (lights desk D4 to D7, boards BuildNone, BuildColour, BuildBeam, BuildPosition, Chase, Move):
//! the Library on the left (chases, moves, presets by kind), the picked item's editor in the middle and
//! its inspector on the right. Every edit is a rig edit, so Output's undo (Decided 17) and Show mode's
//! lock hold. "Send while building" plays the picked item on the lights over every pad
//! (`PadsLive::building`), so the venue sees what is built.
use super::*;
use output::{Chase, Does, Look, Move, PadRow, Preset, PresetKind};

mod chase;
mod library;
mod looks;
mod move_editor;
mod position;
mod preset;
mod sections;
use sections::*;

/// What the Library has picked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    Chase(u32),
    Move(u32),
    Preset(u32),
}

impl Item {
    pub(crate) fn does(self) -> Does {
        match self {
            Item::Chase(id) => Does::Chase(id),
            Item::Move(id) => Does::Move(id),
            Item::Preset(id) => Does::Preset(id),
        }
    }
}

/// Build's and Play live's own state: never saved.
pub(crate) struct Building {
    pub(crate) picked: Option<Item>,
    /// "Send while building" (on by default, as the boards draw it).
    pub(crate) send: bool,
    /// An item being renamed in the Library (or a spot in Aim), and the name typed.
    pub(super) renaming: Option<(Item, String)>,
    /// A rename typed and ended, for the rig once the rows are drawn.
    pub(super) renamed_to: Option<(Item, String)>,
    /// The group a new chase, move or preset goes on: the one used last.
    last_group: Option<u32>,
    /// Show mode: Build's columns are dimmed this frame (Aim's middle locked).
    pub(super) locked: bool,
    /// Aim showed a head last frame, so ⇥ is its (`Rigging::hold_tab`).
    pub(super) aiming: bool,
    /// The look tried was kept: ↵ keeps nothing more until another tile is tried.
    pub(super) trial_kept: bool,
    /// Position and move editors: the light whose aim the field shows and moves; None is All.
    pub(crate) aim_light: Option<u32>,
    /// Drags and arrows move a tenth as far.
    fine: bool,
    /// Aims moved since the last Store (`position.rs`), held on the heads, and the preset they are for.
    pub(super) draft: Vec<output::Aim>,
    pub(super) draft_for: Option<u32>,
    /// Aim: the spot whose heads are aimed, and the movers whose light the view holds (one lit alone, the
    /// others dark) through `Rigging::held`, let go off Aim.
    pub(super) spot: Option<u32>,
    pub(super) solo: Vec<usize>,
    /// The sheet's look being tried (its tile's name, which marks the tile, and the item), while nothing
    /// is picked: played by Send while building's rule, kept by ↵.
    pub(super) trying: Option<(String, output::Trial)>,
    /// The chase grid: a click erases rather than paints, and the level it paints.
    erase: bool,
    level: f32,
    /// The move's picked point.
    pub(crate) point: usize,
    /// The move's timeline: keys dragged snap to this many beats (0: free).
    snap: f32,
    /// The move's field: the part of the heads' range it shows ([pan from, pan to, tilt from, tilt to], 0..1),
    /// for what it was fitted to (`aim_view::view_key`: the move, its shape, points and group, the light
    /// shown); None fits it again (Fit).
    move_view: Option<(u64, [f32; 4])>,
    /// A key dragged on the timeline: which, and the points as the drag began (snapping works from them).
    key_drag: Option<(usize, Vec<output::MovePoint>)>,
    /// Play live: each row's page of `output::ROW` pads, when a press starts, the hold pads the pointer
    /// holds down, and when the reach last refused a press (its chips flash).
    pub(super) pages: [usize; 6],
    pub(super) start_on: output::StartOn,
    pub(super) held: Vec<u32>,
    pub(super) refused_at: Option<f64>,
}

impl Default for Building {
    fn default() -> Building {
        Building {
            picked: None,
            send: true,
            renaming: None,
            renamed_to: None,
            last_group: None,
            locked: false,
            trial_kept: false,
            aiming: false,
            aim_light: None,
            fine: false,
            draft: Vec::new(),
            draft_for: None,
            spot: None,
            solo: Vec::new(),
            trying: None,
            erase: false,
            level: 1.0,
            point: 0,
            snap: 1.0,
            move_view: None,
            key_drag: None,
            pages: [0; 6],
            start_on: output::StartOn::Bar,
            held: Vec::new(),
            refused_at: None,
        }
    }
}

/// A length in beats as the Library tags it: "1 beat", "2 bars", "1.5 beats".
pub(super) fn length_words(beats: f32) -> String {
    let bar = engine::beats_per_bar() as f32;
    let one = |n: f32, unit: &str| {
        let n_text = if n.fract() == 0.0 { format!("{n:.0}") } else { format!("{n:.1}") };
        if n == 1.0 { format!("1 {unit}") } else { format!("{n_text} {unit}s") }
    };
    if beats >= bar && (beats / bar).fract() == 0.0 { one(beats / bar, "bar") } else { one(beats, "beat") }
}

/// The room left in the middle column, its height held to the window's on the narrow stacked page, where
/// a scroll area offers unbounded height (as Rig's `middle` clamps its canvas).
pub(super) fn bounded(ui: &Ui) -> Rect {
    let area = ui.available_rect_before_wrap();
    let most = ui.ctx().content_rect().height().max(400.0) - 120.0;
    if area.height().is_finite() && area.height() <= most { area } else { Rect::from_min_size(area.min, Vec2::new(area.width(), most)) }
}

/// The first free slot in `row` (none past `ROW` × 4 pages).
pub(super) fn free_slot(rig: &Rig, row: PadRow) -> u16 {
    (0..).find(|slot| !rig.pads.iter().any(|p| p.row == row && p.slot == *slot)).expect("a free slot")
}

/// `does` put on the first free pad of `row`; returns the pad's id.
pub(super) fn put_on_pad(rig: &mut Rig, row: PadRow, does: Does) -> u32 {
    let id = output::fresh_id();
    let slot = free_slot(rig, row);
    rig.pads.push(output::Pad { id, row, slot, does, name: String::new() });
    id
}

/// The row an item's pad goes to.
pub(super) fn row_of(rig: &Rig, item: Item) -> PadRow {
    match item {
        Item::Chase(_) => PadRow::Chases,
        Item::Move(_) => PadRow::Moves,
        Item::Preset(id) => rig.preset(id).map_or(PadRow::Colour, |p| PadRow::of(p.look.kind())),
    }
}

/// The groups (by id) whose lights have any of `features`.
pub(super) fn groups_with(rig: &Rig, test: impl Fn(&output::Mode) -> bool) -> Vec<u32> {
    rig.groups
        .iter()
        .filter(|g| g.lights.iter().filter_map(|l| rig.light(*l)).any(|i| rig.mode_of(&rig.fixtures[i]).is_some_and(|(_, m)| test(m))))
        .map(|g| g.id)
        .collect()
}

pub(super) fn has(mode: &output::Mode, feature: &Feature) -> bool {
    mode.channels.iter().any(|c| &c.feature == feature)
}

pub(super) fn takes_colour(mode: &output::Mode) -> bool {
    [Feature::Red, Feature::Green, Feature::Blue, Feature::ColourWheel].iter().any(|f| has(mode, f))
}

pub(super) fn moves_head(mode: &output::Mode) -> bool {
    has(mode, &Feature::Pan) || has(mode, &Feature::Tilt)
}

/// The rig's groups as the inspectors list them while a preset is borrowed: id, name, light ids.
pub(super) type GroupList = Vec<(u32, String, Vec<u32>)>;

pub(super) fn group_list(rig: &Rig) -> GroupList {
    rig.groups.iter().map(|g| (g.id, g.name.clone(), g.lights.clone())).collect()
}

/// The Sets section: the groups a preset sets, as toggles; a click adds or takes one out; a group none of
/// whose lights can take it is dimmed (and says so).
pub(super) fn sets_groups(ui: &mut Ui, folded: &mut Vec<&'static str>, all: &GroupList, groups: &mut Vec<u32>, can: &[u32], what: &str) {
    let detail = if groups.len() == 1 { "1 group".to_string() } else { format!("{} groups", groups.len()) };
    fold(ui, folded, "Sets", &detail, &detail, |ui| sets_rows(ui, all, groups, can, what));
}

fn sets_rows(ui: &mut Ui, all: &GroupList, groups: &mut Vec<u32>, can: &[u32], what: &str) {
    if all.is_empty() {
        crate::widgets::note(ui, "No groups yet: make one in Rig, or with Plays on.");
    }
    for (id, name, members) in all {
        let on = groups.contains(id);
        let able = can.contains(id);
        let tag = if able { lights(members.len()) } else { format!("no {what}") };
        let response = lamp_row(ui, on, name, &tag, able || on).hint(ui, "desk-sets");
        if response.clicked() {
            match groups.iter().position(|g| g == id) {
                Some(at) => _ = groups.remove(at),
                None => groups.push(*id),
            }
        }
    }
}

/// A list row with a lamp (boards' "Sets" and "Stores" lists): the lamp `focus()` when on, the name and
/// a tag; a click switches it. Dimmed when it can't be switched on.
pub(super) fn lamp_row(ui: &mut Ui, on: bool, name: &str, tag: &str, enabled: bool) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), sense);
    let painter = ui.painter();
    if response.hovered() && enabled {
        painter.rect_filled(rect, 0.0, CONTROL);
    }
    let fade = |c: Color32| if enabled { c } else { c.gamma_multiply(0.45) };
    let lamp = Rect::from_center_size(Pos2::new(rect.left() + 8.0, rect.center().y), Vec2::new(3.0, 10.0));
    painter.rect_filled(lamp, 0.0, if on { focus() } else { fade(LINE_STRONG) });
    painter.text(
        Pos2::new(rect.left() + 18.0, rect.center().y),
        Align2::LEFT_CENTER,
        name,
        body(TYPE_TEXT),
        fade(if on { FG } else { DIM }),
    );
    painter.text(Pos2::new(rect.right() - 4.0, rect.center().y), Align2::RIGHT_CENTER, tag, mono(TYPE_TAG), fade(MUTE));
    reachable(ui, &response, || WidgetInfo::selected(Role::CheckBox, enabled, on, name));
    response
}

/// The Arriving section: snap or fade (a position: glide) in, and over how many beats. `more` goes under
/// it inside the section.
pub(super) fn arriving(
    ui: &mut Ui,
    folded: &mut Vec<&'static str>,
    arrive: &mut output::Arrive,
    fade_word: &str,
    more: impl FnOnce(&mut Ui),
) {
    let summary = match arrive {
        output::Arrive::Snap => "Snap".to_string(),
        output::Arrive::Fade(beats) => format!("{fade_word} {}", length_words(*beats)),
    };
    fold(ui, folded, "Arriving", "", &summary, |ui| {
        arriving_rows(ui, arrive, fade_word);
        more(ui);
    });
}

fn arriving_rows(ui: &mut Ui, arrive: &mut output::Arrive, fade_word: &str) {
    let width = ui.available_width();
    let at = matches!(arrive, output::Arrive::Fade(_)) as usize;
    if let Some(picked) = crate::widgets::segmented(ui, &["Snap", fade_word], at, Some(width)) {
        *arrive = if picked == 0 { output::Arrive::Snap } else { output::Arrive::Fade(1.0) };
    }
    if let output::Arrive::Fade(beats) = arrive {
        Value::new(fade_word, beats, 0.25..=16.0).default(1.0).suffix(" beats").decimals(2).show(ui, width).hint(ui, "desk-arrive");
    }
}

impl Rigging {
    /// Build: Library, editor, inspector.
    pub(super) fn build(&mut self, ui: &mut Ui, show: &Show, setup: &Setup, rig: &mut Rig) {
        self.build_keys(ui, rig);
        // what was picked may be gone (undo, a delete)
        self.building.picked = self.building.picked.filter(|item| match *item {
            Item::Chase(id) => rig.chase(id).is_some(),
            Item::Move(id) => rig.moves_by_id(id).is_some(),
            Item::Preset(id) => rig.preset(id).is_some(),
        });
        if setup.show_mode {
            // EdgeCases board: Build goes to 40 % under one orange line; Play live still plays
            let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::hover());
            ui.painter().rect_filled(line, 0.0, ARMED);
            let words = "Show mode is on: building is locked, Play live still plays.";
            ui.painter().text(line.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, words, body(TYPE_NOTE), ORANGE);
        }
        // each column dims itself, so the views' segment in the middle strip stays usable
        self.building.locked = setup.show_mode;
        crate::shell::columns(
            self,
            ui,
            &mut (show, setup, &mut *rig),
            crate::shell::Sides::new("Library", "Build").left_second(),
            |tab, ui, (_, _, rig)| {
                if tab.building.locked {
                    ui.disable();
                }
                tab.library(ui, rig)
            },
            |tab, ui, (show, _, rig)| {
                if tab.building.locked {
                    ui.disable();
                }
                egui::ScrollArea::vertical().id_salt("build inspector").show(ui, |ui| tab.build_inspector(ui, show, rig));
            },
            |tab, ui, (show, _, rig)| tab.build_middle(ui, show, rig),
        );
        self.apply_item_rename(rig);
        self.send_while_building(rig);
        // aims not stored are let go once their preset is no longer the one built (a move's: its picked
        // point's position preset)
        let positions = self.building.picked.and_then(|item| match item {
            Item::Preset(id) => rig.preset(id).filter(|p| p.look.kind() == PresetKind::Position).map(|_| id),
            Item::Move(id) => rig.moves_by_id(id).and_then(|m| m.points.get(self.building.point)).map(|p| p.preset),
            Item::Chase(_) => None,
        });
        if positions != self.building.draft_for {
            self.drop_drafts(rig);
            self.building.draft_for = positions;
        }
    }

    /// The middle column's strip: LIGHTS, the views, Send while building.
    pub(super) fn desk_strip(&mut self, ui: &mut Ui, building: bool) {
        let header = crate::widgets::strip(ui, "Lights", "");
        let title = crate::widgets::caps_job("Lights");
        let mut bar = crate::toolbar::Toolbar::new(ui, header, title);
        self.desk_segment(&mut bar);
        if building {
            bar.rule();
            let send = self.building.send;
            let clicked = bar.add("send", |ui| Button::new("Send while building").toggle(send).show(ui).hint(ui, "desk-send"));
            if clicked.is_some_and(|r| r.clicked()) {
                self.building.send = !send;
            }
        }
        // a move's field (board Move): Fine, and Fit at the strip's end
        if building && matches!(self.building.picked, Some(Item::Move(_))) {
            let fine = self.building.fine;
            if bar.add("fine", |ui| Button::new("Fine").toggle(fine).show(ui).hint(ui, "desk-fine")).is_some_and(|r| r.clicked()) {
                self.building.fine = !fine;
            }
            if bar.end("fit", |ui| Button::new("Fit").quiet().show(ui).hint(ui, "desk-move-fit")).is_some_and(|r| r.clicked()) {
                self.building.move_view = None;
            }
        }
    }

    fn build_middle(&mut self, ui: &mut Ui, show: &Show, rig: &mut Rig) {
        self.desk_strip(ui, true);
        if self.building.locked {
            ui.disable();
        }
        let area = bounded(ui);
        match self.building.picked {
            None => self.nothing_picked(ui, area, show, rig),
            Some(Item::Chase(id)) => self.chase_editor(ui, rig, id),
            Some(Item::Move(id)) => self.move_editor(ui, rig, id),
            Some(Item::Preset(id)) => match rig.preset(id).map(|p| p.look.kind()) {
                Some(PresetKind::Position) => self.position_editor(ui, rig, id),
                Some(_) => self.preset_lights(ui, show, rig, id),
                None => {}
            },
        }
    }

    /// Nothing picked: the sheet of looks for the rig's groups (board EasyBuild); without groups, board
    /// BuildNone and the States board's empty pages.
    fn nothing_picked(&mut self, ui: &mut Ui, area: Rect, show: &Show, rig: &mut Rig) {
        if !rig.groups.is_empty() {
            return self.looks_sheet(ui, area, show, rig);
        }
        ui.painter().rect_filled(area, 0.0, STAGE);
        let empty = rig.chases.is_empty() && rig.moves.is_empty() && rig.presets.is_empty();
        let (title, sentence, button) = if rig.fixtures.is_empty() {
            ("No lights yet", "Chases and moves play on lights in the rig.", "Go to Rig")
        } else if empty {
            ("Nothing built yet", "Start from a shape: a comet on a bar, a circle on the movers.", "New chase")
        } else {
            ("Pick something to build", "Choose a chase, a move or a preset in the Library, or start a new one.", "New chase")
        };
        let page = crate::widgets::Stage {
            title,
            sentence,
            button: Some(button),
            lands: &[crate::widgets::Lands::Words("Lands in the Library, on the group you used last")],
            sketch_height: 140.0,
        };
        let answer = page.show(ui, area, sketch);
        if answer.pressed || answer.enter {
            if rig.fixtures.is_empty() {
                self.desk = Desk::Rig;
            } else {
                self.new_item(rig, NewItem::Chase);
            }
        }
    }

    /// The right column: the picked item's inspector.
    fn build_inspector(&mut self, ui: &mut Ui, show: &Show, rig: &mut Rig) {
        let Some(item) = self.building.picked else {
            if self.building.trying.is_some() {
                return self.trial_inspector(ui, rig);
            }
            crate::widgets::strip(ui, "Build", "none picked");
            egui::Frame::new().inner_margin(10.0).show(ui, |ui| crate::widgets::note(ui, "Pick a chase, move or preset in the Library."));
            return;
        };
        egui::Frame::new().inner_margin(egui::Margin { left: 0, right: 0, top: 0, bottom: 10 }).show(ui, |ui| match item {
            Item::Chase(id) => self.chase_inspector(ui, show, rig, id),
            Item::Move(id) => self.move_inspector(ui, rig, id),
            Item::Preset(id) => self.preset_inspector(ui, show, rig, id),
        });
    }

    /// The picked item on the lights over every pad while Send while building is on.
    fn send_while_building(&mut self, rig: &Rig) {
        let pad_on = |does: Does, lights| output::PadOn { pad: None, does, lights, start: 0.0, order: u32::MAX, until: None };
        let reached = |groups: &[u32]| output::reached(rig, &output::Reach::All, groups);
        // the sheet's tried look while nothing is picked; it plays whatever Send while building says
        let trial = self.building.trying.as_ref().filter(|_| self.building.picked.is_none()).map(|(_, trial)| trial.clone());
        let building = match (self.building.picked, &trial) {
            (Some(item), _) if self.building.send => {
                let lights = match item {
                    Item::Preset(id) => rig.preset(id).map_or_else(Vec::new, |p| reached(&p.groups)),
                    _ => Vec::new(),
                };
                Some(pad_on(item.does(), lights))
            }
            // Send while building off: a tried look shows on its tile only
            (None, Some(trial)) if self.building.send => {
                let lights = match trial {
                    output::Trial::Preset(preset) => reached(&preset.groups),
                    _ => Vec::new(),
                };
                Some(pad_on(trial.does(), lights))
            }
            _ => None,
        };
        let mut pads = engine::lock(&self.pads);
        if pads.building != building {
            pads.building = building;
        }
        if pads.trial != trial {
            pads.trial = trial;
        }
    }

    /// Build's keys: ⌫ deletes the picked item, ↵ renames it, ⌘D duplicates it, Esc drops the pick.
    fn build_keys(&mut self, ui: &Ui, rig: &mut Rig) {
        if ui.ctx().text_edit_focused() || crate::colour_picker::popup_open(ui.ctx()) || self.keyboard || self.building.renaming.is_some() {
            return;
        }
        let pressed = |key: Key, modifiers: Modifiers| ui.input(|input| input.modifiers.matches_exact(modifiers) && input.key_pressed(key));
        // the sheet's keys: ↵ keeps the look tried (once, never on a key repeat), Esc stops trying it
        if self.building.picked.is_none() && self.building.trying.is_some() {
            let enter = ui.input(|input| {
                input.events.iter().any(|event| {
                    matches!(event, egui::Event::Key { key: Key::Enter, pressed: true, repeat: false, modifiers, .. } if modifiers.is_none())
                })
            });
            if enter && !self.building.trial_kept {
                self.keep_trial(rig, false);
            } else if pressed(Key::Escape, Modifiers::NONE) {
                self.building.trying = None;
            }
            return;
        }
        let Some(item) = self.building.picked else { return };
        if pressed(Key::Escape, Modifiers::NONE) {
            self.building.picked = None;
        } else if pressed(Key::Enter, Modifiers::NONE) {
            self.building.renaming = Some((item, item_name(rig, item)));
        } else if pressed(Key::D, Modifiers::COMMAND) {
            self.duplicate_item(rig, item);
        } else if ui.input(|input| {
            // not on a key repeat: a held ⌫ would empty the Library
            input.events.iter().any(|event| {
                matches!(event, egui::Event::Key { key: Key::Backspace | Key::Delete, pressed: true, repeat: false, modifiers, .. }
                    if modifiers.is_none())
            })
        }) {
            self.delete_item(rig, item);
        }
    }
}

/// What New in the Library makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NewItem {
    Chase,
    Move,
    Preset(PresetKind),
}

/// An item's name.
pub(super) fn item_name(rig: &Rig, item: Item) -> String {
    match item {
        Item::Chase(id) => rig.chase(id).map(|c| c.name.clone()),
        Item::Move(id) => rig.moves_by_id(id).map(|m| m.name.clone()),
        Item::Preset(id) => rig.preset(id).map(|p| p.name.clone()),
    }
    .unwrap_or_default()
}

impl Rigging {
    /// A new chase, move or preset on the group used last (one whose lights can play it), picked.
    pub(super) fn new_item(&mut self, rig: &mut Rig, what: NewItem) {
        if rig.groups.is_empty() {
            // made in this edit, so the new item and its group are one undo step
            groups::all_lights(rig);
        }
        let id = output::fresh_id();
        let can: Vec<u32> = match what {
            NewItem::Move | NewItem::Preset(PresetKind::Position) => groups_with(rig, moves_head),
            NewItem::Preset(PresetKind::Colour) => groups_with(rig, takes_colour),
            NewItem::Preset(PresetKind::Beam) => groups_with(rig, |m| Feature::BEAM.iter().any(|f| has(m, f))),
            NewItem::Chase => rig.groups.iter().map(|g| g.id).collect(),
        };
        let group = self.building.last_group.filter(|g| can.contains(g)).or_else(|| can.first().copied()).unwrap_or(0);
        let unique =
            |base: &str, taken: &[String]| (1..).map(|n| format!("{base} {n}")).find(|name| !taken.contains(name)).expect("a free name");
        let item = match what {
            NewItem::Chase => {
                let name = unique("Chase", &rig.chases.iter().map(|c| c.name.clone()).collect::<Vec<_>>());
                rig.chases.push(Chase { id, name, group, ..Chase::default() });
                Item::Chase(id)
            }
            NewItem::Move => {
                let name = unique("Move", &rig.moves.iter().map(|m| m.name.clone()).collect::<Vec<_>>());
                rig.moves.push(Move { id, name, group, shape: output::MoveShape::Circle, ..Move::default() });
                Item::Move(id)
            }
            NewItem::Preset(kind) => {
                let names: Vec<String> = rig.presets.iter().map(|p| p.name.clone()).collect();
                let (base, look) = match kind {
                    PresetKind::Colour => {
                        let colour = engine::Colour::from([1.0, 1.0, 1.0]);
                        ("Colour", Look::Colour { colour, more: Vec::new(), extras: None, wheel: Vec::new() })
                    }
                    PresetKind::Position => ("Spot", Look::Position { aims: Vec::new(), way_round: output::WayRound::Shortest }),
                    PresetKind::Beam => ("Beam", Look::Beam { values: Vec::new() }),
                };
                let groups = if group == 0 { Vec::new() } else { vec![group] };
                rig.presets.push(Preset { id, name: unique(base, &names), groups, arrive: output::Arrive::Snap, look });
                Item::Preset(id)
            }
        };
        self.building.picked = Some(item);
        self.building.renaming = Some((item, item_name(rig, item)));
    }

    pub(super) fn duplicate_item(&mut self, rig: &mut Rig, item: Item) {
        let id = output::fresh_id();
        let copy = |name: &str| format!("{name} copy");
        let made = match item {
            Item::Chase(from) => rig.chase(from).cloned().map(|c| {
                rig.chases.push(Chase { id, name: copy(&c.name), ..c });
                Item::Chase(id)
            }),
            Item::Move(from) => rig.moves_by_id(from).cloned().map(|m| {
                rig.moves.push(Move { id, name: copy(&m.name), ..m });
                Item::Move(id)
            }),
            Item::Preset(from) => rig.preset(from).cloned().map(|p| {
                rig.presets.push(Preset { id, name: copy(&p.name), ..p });
                Item::Preset(id)
            }),
        };
        self.building.picked = made.or(self.building.picked);
    }

    pub(super) fn delete_item(&mut self, rig: &mut Rig, item: Item) {
        let name = item_name(rig, item);
        match item {
            Item::Chase(id) => rig.chases.retain(|c| c.id != id),
            Item::Move(id) => rig.moves.retain(|m| m.id != id),
            Item::Preset(id) => rig.presets.retain(|p| p.id != id),
        }
        // pads, chases' colours and moves' points naming it go with it (`Rig::mend`)
        rig.mend();
        self.building.picked = None;
        self.say(Ok(format!("Deleted {name}. ⌘Z undoes.")));
    }
}

/// BuildNone's sketch: a chase's step grid and a move's points in time, dashed.
fn sketch(painter: &egui::Painter, room: Rect) {
    use crate::widgets::{SKETCH_EDGE, sketch_box};
    let edge = Stroke::new(1.0, SKETCH_EDGE);
    let grid = Rect::from_min_size(room.center_top() + Vec2::new(-230.0, 0.0), Vec2::new(210.0, 120.0));
    sketch_box(painter, grid);
    let (cols, rows) = (8, 5);
    for r in 0..rows {
        for c in 0..cols {
            let cell = Rect::from_min_size(grid.min + Vec2::new(10.0 + c as f32 * 24.0, 10.0 + r as f32 * 20.0), Vec2::new(20.0, 16.0));
            let lit = c == r * 2 || c == r * 2 + 1;
            painter.rect_stroke(cell, 0.0, Stroke::new(1.0, if lit { SKETCH_EDGE } else { LINE_FAINT }), StrokeKind::Inside);
        }
    }
    let plan = Rect::from_min_size(room.center_top() + Vec2::new(20.0, 0.0), Vec2::new(210.0, 120.0));
    sketch_box(painter, plan);
    let points = [Pos2::new(20.0, 40.0), Pos2::new(80.0, 40.0), Pos2::new(140.0, 40.0)].map(|p| plan.min + p.to_vec2());
    for pair in points.windows(2) {
        painter.extend(egui::Shape::dashed_line(&[pair[0], pair[1]], edge, 4.0, 4.0));
    }
    for p in points {
        let diamond = vec![p + Vec2::new(0.0, -6.0), p + Vec2::new(6.0, 0.0), p + Vec2::new(0.0, 6.0), p + Vec2::new(-6.0, 0.0)];
        painter.add(egui::Shape::closed_line(diamond, edge));
    }
    let lane =
        [(14.0, 100.0), (60.0, 100.0), (80.0, 70.0), (120.0, 70.0), (140.0, 90.0), (194.0, 90.0)].map(|(x, y)| plan.min + Vec2::new(x, y));
    painter.extend(egui::Shape::dashed_line(&lane, edge, 4.0, 4.0));
}
