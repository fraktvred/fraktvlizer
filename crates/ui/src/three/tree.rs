//! The object tree (concept B, user 2026-11-19): the picked object's children as ordered rows that
//! run top to bottom. Add by dragging a drawer tile in (a violet line shows where it lands),
//! double-clicking a tile (below the picked row) or the Add menu; remove by the cross on hover,
//! ⌫ or the menu; reorder by dragging a row; the eye switches a row off (⌘B). No confirmation:
//! undo is the safety net. A Surface or Light takes the place of the one there was.

use super::{ALONE, VIEWED, child_name, viewed};
use crate::App;
use crate::controls::Target;
use crate::icons::Icon;
use crate::info::{Hint, Info};
use crate::menu;
use crate::style::*;
use crate::view::Drag;
use crate::widgets::{Button, note};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use engine::{Child, Object, PresetKind, Show, preset, presets};

/// The drawer's first tile picture's number under `output::CLIP_SLOT`, after the view's (`ALONE`).
const TILES: usize = ALONE + 1;

/// A change to the tree, made once the rows are drawn.
pub(super) enum Act {
    Pick(Option<u32>),
    Toggle(u32),
    Remove(u32),
    Duplicate(u32),
    /// Map to control… on the child's first value.
    Map(u32),
    Replace(u32, &'static str),
    /// A child moved to row `to` of the rows as they are without it.
    Move(u32, usize),
    /// A preset added at row `at`.
    Add(&'static str, usize),
}

/// The value a row shows at its right: Every as its step, a count, else the first value; off when shut.
fn row_value(child: &Child) -> String {
    if !child.enabled {
        return "off".into();
    }
    let Some(def) = preset(&child.kind) else { return "?".into() };
    // its Line width says nothing at a glance (board B shows none)
    if def.name == "Wireframe" {
        return String::new();
    }
    let Some(value) = child.params.first().map(|param| param.value) else { return String::new() };
    match def.reading(0) {
        engine::Reading::Steps(steps) => steps.label(steps.index(value)),
        _ => format!("{value:.2}"),
    }
}

/// The fader button by a value: lit while value `index` is a slider in Perform (`shown`).
fn shown_fader(ui: &mut Ui, shown: &mut Vec<usize>, index: usize) {
    let on = shown.contains(&index);
    let button = Button::icon(Icon::Fader, if on { "Shown in Perform" } else { "Show in Perform" }).on(on).show(ui);
    if button.hint(ui, "3d-show-in-perform").clicked() {
        if on {
            shown.retain(|at| *at != index);
        } else {
            shown.push(index);
        }
    }
}

/// What a row of each kind is, as the values strip names it (board B: "Twist  Deformer").
fn role(kind: PresetKind) -> &'static str {
    match kind {
        PresetKind::Animate => "Animator",
        PresetKind::Deform => "Deformer",
        PresetKind::Clone => "Cloner",
        PresetKind::Surface => "Surface",
        PresetKind::Light => "Light",
        PresetKind::Clip => "Clip",
        PresetKind::Post => "Post-Processing",
    }
}

/// Dice on a preset's values, as Perform's Dice on a clip's (`clips::dice`): each a random value,
/// a stepped one on a step. Colour stays (every preset starts white, user rule), and so do values
/// a mapping drives (`kept`) or a modulation moves. How many changed.
pub(super) fn dice(child: &mut Child, kept: &[usize], rng: &mut crate::graph::Rng) -> usize {
    let Some(def) = preset(&child.kind) else { return 0 };
    while child.params.len() < def.params.len() {
        child.params.push(engine::Param::new(def.params[child.params.len()].1));
    }
    let mut changed = 0;
    for (index, (param, (name, _))) in child.params.iter_mut().zip(def.params).enumerate() {
        if *name == "Colour" || kept.contains(&index) || param.modulation.is_some() {
            continue;
        }
        let value = rng.next();
        param.value = match def.reading(index) {
            engine::Reading::Steps(steps) => steps.value(steps.index(value)),
            _ => value,
        };
        changed += 1;
    }
    changed
}

/// The row a new child goes to when added "below the picked row": after it, or at the end.
fn below(object: &Object, picked: Option<u32>) -> usize {
    picked.and_then(|id| object.children.iter().position(|child| child.id == id)).map_or(object.children.len(), |at| at + 1)
}

impl App {
    /// The tree of the picked object (board B): the Object strip with Add, the object's own row,
    /// then its children, each grip, eye, name, kind and first value, the cross while pointed at.
    /// A mappable control of the right column: a Map mode spot over it, and ⌘M maps it while
    /// the pointer is on it.
    fn three_mappable(&mut self, response: &egui::Response, target: Target) {
        let mut offer = |response: &egui::Response, target: Target| {
            self.three.spots.push((response.rect, target));
            if response.hovered() || response.contains_pointer() {
                self.three.hovered = Some(target);
            }
        };
        offer(response, target);
        // its modulators' own knobs, while its modulation row is open
        for (modulator, dial, response) in crate::params::knobs(response) {
            target.knob(modulator, dial).into_iter().for_each(|target| offer(&response, target));
        }
    }

    /// `place` is the object's place in the show, which mappings name it by.
    pub(super) fn three_tree(&mut self, ui: &mut Ui, object: &mut Object, place: usize) {
        let mut act: Option<Act> = None;
        let clips = self.clip_names(object);
        let bones = self.model(object).is_some_and(|info| info.bones);
        let dropped = engine::not_drawn(object);
        // an imported model with animations can have its Clip back, one only
        let clip_free = !clips.is_empty() && !object.children.iter().any(|child| child.kind == "Clip");
        let header = crate::widgets::strip(ui, "Object", "");
        let mut bar = ui.new_child(
            egui::UiBuilder::new().max_rect(header.shrink2(Vec2::new(10.0, 3.0))).layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        bar.spacing_mut().item_spacing.x = 8.0;
        let add = Button::new("Add").menu().height(18.0).show(&mut bar).hint(ui, "3d-add");
        bar.label(egui::RichText::new("runs top to bottom").font(body(11.0)).color(MUTE));
        let menu_open = |ui: &mut Ui, act: &mut Option<Act>, find: &mut String| {
            ui.set_min_width(menu::WIDTH);
            let find = menu::filter(ui, find);
            let mut first = None;
            if clip_free && (find.is_empty() || "clip".contains(&find)) {
                menu::heading(ui, PresetKind::Clip.name());
                first = Some("Clip");
                if menu::item(ui, "Clip", "↵", preset("Clip").map_or("", |def| def.about)) {
                    *act = Some(Act::Add("Clip", usize::MAX));
                    ui.close();
                }
            }
            for kind in PresetKind::ALL {
                let names: Vec<&'static str> = presets()
                    .filter(|def| def.kind == kind && (find.is_empty() || def.name.to_lowercase().contains(&find)))
                    .map(|def| def.name)
                    .collect();
                if names.is_empty() {
                    continue;
                }
                menu::heading(ui, kind.name());
                for name in names {
                    first.get_or_insert(name);
                    if menu::item(ui, name, if first == Some(name) { "↵" } else { "" }, preset(name).map_or("", |def| def.about)) {
                        *act = Some(Act::Add(name, usize::MAX));
                        ui.close();
                    }
                }
            }
            if let Some(name) = first
                && ui.input(|input| input.key_pressed(egui::Key::Enter))
            {
                *act = Some(Act::Add(name, usize::MAX));
                ui.close();
            }
        };
        egui::Popup::menu(&add).show(|ui| menu_open(ui, &mut act, &mut self.three.add_find));
        ui.spacing_mut().item_spacing.y = 0.0;
        let width = ui.available_width();
        // the object's own row
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW + 2.0), Sense::click());
        let picked = self.three.child.is_none();
        let ink = FG;
        let painter = ui.painter();
        if picked {
            crate::widgets::picked_row(painter, rect);
        } else if response.hovered() {
            painter.rect_filled(rect, 0.0, CONTROL);
        }
        Icon::Down.paint(
            painter,
            Rect::from_center_size(rect.left_center() + Vec2::new(14.0, 0.0), Vec2::new(8.0, 5.0)),
            if picked { ink } else { MUTE },
        );
        super::kind_icon(object).paint(painter, Rect::from_center_size(rect.left_center() + Vec2::new(32.0, 0.0), Vec2::splat(12.0)), ink);
        let what = super::short_kind(object);
        let what_width = painter.layout_no_wrap(what.clone(), mono(11.0), MUTE).size().x;
        painter.text(rect.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, &what, mono(11.0), if picked { ink } else { MUTE });
        painter.with_clip_rect(Rect::from_min_max(rect.min, Pos2::new(rect.right() - 18.0 - what_width, rect.bottom()))).text(
            rect.left_center() + Vec2::new(46.0, 0.0),
            Align2::LEFT_CENTER,
            &object.name,
            medium(12.0),
            ink,
        );
        crate::widgets::reachable(ui, &response, || {
            egui::WidgetInfo::selected(egui::Role::Button, true, picked, format!("{} itself", object.name))
        });
        let response = response.hint_with(ui, || {
            let still = if bones { " Imported as a still pose: its bones' animation is not played yet." } else { "" };
            Info::new(&object.name, format!("The object itself: its Placement, and with text or an SVG what it is made of.{still}"))
                .key("Click", "Pick")
                .key("Right-click", "Add a preset")
        });
        if response.clicked() {
            act = Some(Act::Pick(None));
        }
        response.context_menu(|ui| menu_open(ui, &mut act, &mut self.three.add_find));
        // where a row or tile dragged over the tree would land, and the line that shows it
        let mut landing: Option<(usize, f32)> = None;
        let count = object.children.len();
        for (row, child) in object.children.iter().enumerate() {
            let def = preset(&child.kind);
            let name = child_name(child, &clips);
            let is_clip = child.kind == "Clip";
            // past what the engine draws (`engine::not_drawn`): its value in the warning colour
            let left_out = dropped.contains(&child.id);
            let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW + 2.0), Sense::click_and_drag());
            let picked = self.three.child == Some(child.id);
            let hovered = response.hovered() || ui.rect_contains_pointer(rect);
            // a row switched off is drawn at 40 %, as the board's
            let fade = |colour: Color32| if child.enabled { colour } else { colour.gamma_multiply(0.4) };
            let (ink, quiet) = if picked { (FG, FG) } else { (DIM, MUTE) };
            let painter = ui.painter();
            if picked {
                crate::widgets::picked_row(painter, rect);
            } else if hovered {
                painter.rect_filled(rect, 0.0, CONTROL);
            }
            // a row the last Jam pick added or changed, until the next pick or a hand edit: a "jam" tag after
            // its name (user, 2026-11-23: a violet bar on its left read as picked)
            let touched = self.three.jam.touched.contains(&child.id);
            painter.hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, LINE_FAINT));
            Icon::Grip.paint(painter, Rect::from_center_size(rect.left_center() + Vec2::new(29.0, 0.0), Vec2::new(6.0, 10.0)), fade(FAINT));
            // from the right: the cross's place, the value, the kind in a 46-point column
            let value_right = rect.right() - 30.0;
            let kind_left = value_right - 44.0 - 8.0 - 46.0;
            let value_colour = if left_out { ORANGE } else { quiet };
            painter.text(Pos2::new(value_right, rect.center().y), Align2::RIGHT_CENTER, row_value(child), mono(11.0), fade(value_colour));
            let kind = def.map_or("UNKNOWN", |def| def.kind.short()).to_uppercase();
            painter.text(Pos2::new(kind_left, rect.center().y), Align2::LEFT_CENTER, kind, mono(10.0), fade(quiet));
            let name_left = rect.left() + 60.0;
            let tag_room = if touched { painter.layout_no_wrap("jam".into(), mono(10.0), focus()).size().x + 6.0 } else { 0.0 };
            let job = egui::text::LayoutJob::simple_singleline(name.clone(), body(12.0), fade(ink));
            let shown = painter.layout_job(crate::widgets::one_line(job, (kind_left - 8.0 - name_left - tag_room).max(10.0)));
            let after_name = name_left + shown.size().x + 6.0;
            painter.galley(Pos2::new(name_left, rect.center().y - shown.size().y / 2.0), shown, fade(ink));
            if touched {
                crate::widgets::tag_coloured(painter, Pos2::new(after_name, rect.center().y), Align2::LEFT_CENTER, "jam", fade(focus()));
            }
            response.dnd_set_drag_payload(Drag::Child(child.id));
            crate::widgets::reachable(ui, &response, || {
                egui::WidgetInfo::selected(egui::Role::Button, true, picked, format!("{name} row"))
            });
            let eye = Rect::from_center_size(rect.left_center() + Vec2::new(46.0, 0.0), Vec2::new(16.0, ROW));
            let eye_response = ui.interact(eye, egui::Id::unique(("3d eye", child.id)), Sense::click());
            let eye_colour = FG;
            let icon = if child.enabled { Icon::Eye } else { Icon::Shut };
            icon.paint(ui.painter(), Rect::from_center_size(eye.center(), Vec2::new(12.0, 8.0)), fade(eye_colour));
            crate::widgets::reachable(ui, &eye_response, || {
                egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Switch {name} {}", if child.enabled { "off" } else { "on" }))
            });
            self.three_mappable(&eye_response, Target::ObjectSwitch { object: place, child: row });
            if eye_response.hint(ui, "3d-eye").clicked() {
                act = Some(Act::Toggle(child.id));
            }
            // the cross while the row is pointed at
            // never while something is dragged over the rows: the line shows where it lands
            if hovered && !egui::DragAndDrop::has_any_payload(ui.ctx()) {
                let cross = Rect::from_center_size(rect.right_center() - Vec2::new(15.0, 0.0), Vec2::splat(18.0));
                let cross_response = ui.interact(cross, egui::Id::unique(("3d remove", child.id)), Sense::click());
                ui.painter().rect_filled(cross, 0.0, if cross_response.hovered() { RED } else { FILL });
                Icon::Cross.paint(
                    ui.painter(),
                    Rect::from_center_size(cross.center(), Vec2::splat(8.0)),
                    if cross_response.hovered() { GROUND } else { FG },
                );
                crate::widgets::reachable(ui, &cross_response, || {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Remove {name}"))
                });
                if cross_response.clicked() {
                    act = Some(Act::Remove(child.id));
                }
            }
            let about = match def {
                _ if left_out => {
                    "Not drawn: an object runs at most 16 rows and makes at most 4096 copies. Remove or switch off one above it."
                }
                Some(def) => def.about,
                None => "A preset this build does not have: it draws nothing.",
            };
            let about = if touched { format!("{about} *jam*: changed by the last Jam pick.") } else { about.to_string() };
            let response = response.hint_with(ui, || {
                Info::new(&name, about).key("Click", "Pick").key("Drag", "Reorder").key("⌫", "Remove").key("Right-click", "Menu")
            });
            if response.clicked() {
                act = Some(Act::Pick(Some(child.id)));
            }
            menu::context(&response, |ui| {
                if menu::item(ui, if child.enabled { "Switch off" } else { "Switch on" }, "⌘B", "Off it draws nothing and costs nothing.")
                {
                    act = Some(Act::Toggle(child.id));
                }
                // a model's Clip is its file's motion: nothing takes its place, and one is enough
                if is_clip {
                    menu::disabled(ui, "Replace with", "", "Its animation is picked by Which, in its values.");
                } else if let Some(def) = def {
                    menu::submenu(ui, "Replace with", "Another preset of its kind in its place.", |ui| {
                        for other in presets().filter(|other| other.kind == def.kind && other.name != def.name) {
                            if menu::item(ui, other.name, "", other.about) {
                                act = Some(Act::Replace(child.id, other.name));
                            }
                        }
                    });
                }
                if is_clip {
                    menu::disabled(ui, "Duplicate", "⌘D", "A model plays one Clip at a time.");
                } else if menu::item(ui, "Duplicate", "⌘D", "A copy right below it.") {
                    act = Some(Act::Duplicate(child.id));
                }
                if menu::item(ui, "Map to control…", "⌘M", "The next knob, pad or key you move drives its first value.") {
                    act = Some(Act::Map(child.id));
                }
                menu::separator(ui);
                if menu::danger(ui, "Remove", "⌫", "⌘Z brings it back, its mappings too.") {
                    act = Some(Act::Remove(child.id));
                }
            });
            // a row or a tile over this row lands above or below it, by the pointer's half
            let dragging = response.dnd_hover_payload::<Drag>().is_some_and(|drag| matches!(*drag, Drag::Child(_) | Drag::Preset(_)));
            if dragging && let Some(pointer) = ui.ctx().pointer_hover_pos() {
                let after = pointer.y > rect.center().y;
                landing = Some((row + after as usize, if after { rect.bottom() } else { rect.top() }));
            }
            if let Some(drag) = response.dnd_release_payload::<Drag>() {
                let after = ui.ctx().pointer_interact_pos().is_some_and(|pointer| pointer.y > rect.center().y);
                let to = row + after as usize;
                act = match *drag {
                    Drag::Child(id) => {
                        let from = object.children.iter().position(|child| child.id == id).unwrap_or(to);
                        Some(Act::Move(id, if from < to { to - 1 } else { to }))
                    }
                    Drag::Preset(name) => Some(Act::Add(name, to)),
                    _ => act,
                };
            }
        }
        // below the rows: an empty place to drop onto the end
        let (end, end_response) = ui.allocate_exact_size(Vec2::new(width, if count == 0 { 40.0 } else { 14.0 }), Sense::hover());
        if count == 0 {
            ui.painter().text(end.center(), Align2::CENTER_CENTER, "Drag a preset here, or Add", body(11.0), FAINT);
        }
        if end_response.dnd_hover_payload::<Drag>().is_some_and(|drag| matches!(*drag, Drag::Child(_) | Drag::Preset(_))) {
            landing = Some((count, end.top()));
        }
        if let Some(drag) = end_response.dnd_release_payload::<Drag>() {
            act = match *drag {
                Drag::Child(id) => Some(Act::Move(id, count.saturating_sub(1))),
                Drag::Preset(name) => Some(Act::Add(name, count)),
                _ => act,
            };
        }
        ui.painter().hline(end.x_range(), end.bottom() - 0.5, Stroke::new(1.0, LINE));
        if let Some((_, y)) = landing {
            ui.painter().hline(rect.left() + 26.0..=rect.left() + width - 6.0, y, Stroke::new(2.0, focus()));
        }
        if let Some(act) = act {
            self.tree_act(object, act);
        }
    }

    /// Carry out a change to the tree and say it; ⌘Z undoes each.
    pub(super) fn tree_act(&mut self, object: &mut Object, act: Act) {
        let at = |id: u32, object: &Object| object.children.iter().position(|child| child.id == id);
        let clips = self.clip_names(object);
        let dropped = engine::not_drawn(object);
        match act {
            Act::Pick(id) => self.three.child = id,
            Act::Map(id) => self.three.map = Some(id),
            Act::Toggle(id) => {
                if let Some(row) = at(id, object) {
                    object.children[row].enabled = !object.children[row].enabled;
                }
            }
            Act::Remove(id) => {
                if let Some(row) = at(id, object) {
                    let gone = object.children.remove(row);
                    // the next one is picked, else the one above, else the object
                    self.three.child = object.children.get(row).or(row.checked_sub(1).and_then(|r| object.children.get(r))).map(|c| c.id);
                    self.say(Ok(format!("Removed {} from {}. ⌘Z brings it back.", child_name(&gone, &clips), object.name)));
                }
            }
            Act::Duplicate(id) => {
                let one = at(id, object).and_then(|row| preset(&object.children[row].kind)).is_some_and(|def| def.kind.one_only());
                if one {
                    return self.refuse("One Surface and one Light at a time: Replace with swaps it");
                }
                if at(id, object).is_some_and(|row| object.children[row].kind == "Clip") {
                    return self.refuse("A model plays one Clip at a time: Which picks its animation");
                }
                if let Some(row) = at(id, object) {
                    let copy = Child { id: Show::fresh_id(), ..object.children[row].clone() };
                    self.three.child = Some(copy.id);
                    // a copy of a Surface or Light would only take its own place
                    object.children.insert(row + 1, copy);
                }
            }
            Act::Replace(id, name) => {
                if let Some(row) = at(id, object)
                    && let Some(child) = Child::new(name)
                {
                    self.three.child = Some(child.id);
                    object.children[row] = child;
                }
            }
            Act::Move(id, to) => {
                if let Some(row) = at(id, object) {
                    let child = object.children.remove(row);
                    object.children.insert(to.min(object.children.len()), child);
                }
            }
            Act::Add(name, row) => {
                // usize::MAX: below the picked row (the Add menu)
                let row = if row == usize::MAX { below(object, self.three.child) } else { row };
                if let Some(child) = Child::new(name) {
                    let id = child.id;
                    object.attach(child, row);
                    self.three.child = Some(id);
                    self.say(Ok(format!("Added {name} to {}. ⌘Z undoes.", object.name)));
                }
            }
        }
        // said once, on the change that left a row out; the row stays marked
        let now = engine::not_drawn(object);
        let left_out: Vec<String> = object
            .children
            .iter()
            .filter(|child| now.contains(&child.id) && !dropped.contains(&child.id))
            .map(|child| child_name(child, &clips))
            .collect();
        if !left_out.is_empty() {
            self.say(Err(format!("{} not drawn: an object runs at most 16 rows and 4096 copies", left_out.join(", "))));
        }
    }

    /// The picked row's values (a child's, or the object's text or SVG), then Placement, under
    /// strips as the board has them. Each value has its Show in Perform.
    /// `place` is the object's place in the show, which mappings name it by.
    pub(super) fn three_values(&mut self, ui: &mut Ui, object: &mut Object, place: usize) {
        let signals = self.signals();
        let mut spots = Vec::new();
        let padded = egui::Frame::new().inner_margin(8);
        let clips = self.clip_names(object);
        let row = self.three.child.and_then(|id| object.children.iter().position(|child| child.id == id));
        match row.map(|row| (row, &mut object.children[row])) {
            Some((row, child)) => {
                let Some(def) = preset(&child.kind) else {
                    return note(ui, "A preset this build does not have: it draws nothing.");
                };
                let header = crate::widgets::strip(ui, &child_name(child, &clips), "");
                // the board's "Twist  Deformer  [Dice]": what it is, then Dice at the strip's end
                let mut bar = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(header.shrink2(Vec2::new(10.0, 3.0)))
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                bar.spacing_mut().item_spacing.x = 8.0;
                if def.kind != PresetKind::Clip {
                    let dice_button = Button::new("Dice").height(18.0).show(&mut bar).hint(ui, "3d-dice-preset");
                    self.three_mappable(&dice_button, Target::ObjectDice { object: place, child: row });
                    if dice_button.clicked() {
                        let kept: Vec<usize> = self
                            .mappings
                            .iter()
                            .filter_map(|mapping| match mapping.target.of_value() {
                                crate::controls::Target::ObjectValue { object, child: Some(at), param } if (object, at) == (place, row) => {
                                    Some(param)
                                }
                                _ => None,
                            })
                            .collect();
                        let changed = dice(child, &kept, &mut self.rng);
                        self.say(Ok(format!("Dice changed {changed} values. ⌘Z undoes.")));
                    }
                }
                bar.label(egui::RichText::new(role(def.kind)).font(body(11.0)).color(MUTE));
                // a child saved with fewer values gets the missing ones at their defaults
                while child.params.len() < def.params.len() {
                    child.params.push(engine::Param::new(def.params[child.params.len()].1));
                }
                padded.show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let width = ui.available_width();
                    for (index, (name, default)) in def.params.iter().enumerate() {
                        // a Clip's Which by the file's names for its animations
                        if def.kind == PresetKind::Clip && *name == "Which" && !clips.is_empty() {
                            let which = engine::WHICH.index(child.params[index].value);
                            let current = clips.get(which).map_or("Rest pose", String::as_str);
                            crate::widgets::picker(ui, "Which", current, width, |ui| {
                                for (at, clip) in clips.iter().enumerate() {
                                    if menu::choice(ui, clip, "", at == which) {
                                        child.params[index].value = engine::WHICH.value(at);
                                    }
                                }
                            })
                            .hint(ui, "3d-which");
                            continue;
                        }
                        let shown = &mut child.shown;
                        let meta = (*default, def.reading(index), crate::params::about_preset_value(def, index));
                        let response = crate::params::param_with(
                            ui,
                            ("preset", child.id, index),
                            name,
                            &mut child.params[index],
                            meta,
                            &signals,
                            width,
                            ROW + 4.0,
                            |ui| shown_fader(ui, shown, index),
                        );
                        spots.push((response, Target::ObjectValue { object: place, child: Some(row), param: index }));
                    }
                });
            }
            None => self.three_body(ui, object, place),
        }
        let header = crate::widgets::strip(ui, "Placement", "the object itself");
        ui.painter().hline(header.x_range(), header.top() + 0.5, Stroke::new(1.0, LINE));
        padded.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let width = ui.available_width();
            object.placement.resize_with(engine::PLACEMENT.len(), || engine::Param::new(0.5));
            for (index, (name, default)) in engine::PLACEMENT.iter().enumerate() {
                let shown = &mut object.shown;
                let meta = (*default, engine::placement_reading(index), super::PLACEMENT_ABOUT);
                let response = crate::params::param_with(
                    ui,
                    ("placement", index),
                    name,
                    &mut object.placement[index],
                    meta,
                    &signals,
                    width,
                    ROW + 4.0,
                    |ui| shown_fader(ui, shown, index),
                );
                spots.push((response, Target::ObjectValue { object: place, child: None, param: index }));
            }
        });
        for (response, target) in spots {
            self.three_mappable(&response, target);
        }
    }

    /// The values of the picked object shown as sliders in Perform: the name, and whose it is.
    pub(super) fn three_shown(&mut self, ui: &mut Ui, object: &Object) {
        let clips = self.clip_names(object);
        let own = |index: usize| object.own_name(index);
        let mut rows: Vec<(&str, String)> = object.shown.iter().filter_map(|index| Some((own(*index)?, object.name.clone()))).collect();
        for child in &object.children {
            let Some(def) = preset(&child.kind) else { continue };
            rows.extend(child.shown.iter().filter_map(|index| Some((def.params.get(*index)?.0, child_name(child, &clips)))));
        }
        let header = crate::widgets::strip(ui, "Shown in Perform", &rows.len().to_string());
        ui.painter().hline(header.x_range(), header.top() + 0.5, Stroke::new(1.0, LINE));
        ui.add_space(4.0);
        for (name, owner) in rows {
            let (row, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), Sense::hover());
            ui.painter().text(row.left_center() + Vec2::new(10.0, 0.0), Align2::LEFT_CENTER, name, body(12.0), DIM);
            ui.painter().text(row.right_center() - Vec2::new(10.0, 0.0), Align2::RIGHT_CENTER, owner, mono(11.0), MUTE);
        }
        ui.add_space(8.0);
    }

    /// What text or an SVG is made of: the words, the font, Depth, Bevel and Spacing. Depth takes
    /// modulation and Show in Perform (it scales the mesh); Bevel and Spacing build the mesh again
    /// (the last good one plays meanwhile), so they are plain numbers (user, 2026-11-19). A crazy
    /// shape's Shape takes modulation too (built a step at a time, `engine::SHAPE_STEPS`). A common
    /// shape's Subdivision is a plain number as Bevel is.
    fn three_body(&mut self, ui: &mut Ui, object: &mut Object, place: usize) {
        let fonts = self.three.disk.fonts.clone();
        let signals = self.signals();
        // inside the 8-point margin of the values under each strip
        let width = ui.available_width() - 16.0;
        let padded = egui::Frame::new().inner_margin(8);
        let value = |ui: &mut Ui, name: &'static str, hint: &str, number: &mut f32, default: f32| {
            crate::widgets::Value::new(name, number, 0.0..=1.0).default(default).show(ui, width).hint(ui, hint);
        };
        let shown = &mut object.shown;
        // the body's own value after Placement (`DEPTH_VALUE`): modulated, mapped, shown in Perform
        let own_value = |ui: &mut Ui, name: &str, about: &'static str, value: &mut engine::Param, default: f32, shown: &mut Vec<usize>| {
            let meta = (default, engine::Reading::Plain, about);
            let index = engine::DEPTH_VALUE;
            crate::params::param_with(ui, ("depth", index), name, value, meta, &signals, width, ROW + 4.0, |ui| {
                shown_fader(ui, shown, index)
            })
        };
        let depth_value = |ui: &mut Ui, depth: &mut engine::Param, default: f32, shown: &mut Vec<usize>| {
            own_value(ui, "Depth", "How thick the letters or the shape are.", depth, default, shown)
        };
        // the own value's fader, mappable as the source's value after Placement
        let own: Option<egui::Response> = match &mut object.body {
            engine::Body::Text { words, font, depth, bevel, spacing } => {
                crate::widgets::strip(ui, "Text", "fixed words");
                padded
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        crate::widgets::group_heading(ui, "Words", "");
                        let edit = ui.add_sized(Vec2::new(width, 44.0), egui::TextEdit::multiline(words).font(body(13.0)));
                        edit.hint(ui, "3d-words");
                        crate::widgets::picker(ui, "Font", &super::font_name(font), width, |ui| {
                            for (label, choice) in font_choices(&fonts, font) {
                                // a bundled font's name in its own font; a file of the show's in Inter
                                let face = crate::style::font_face(&choice).unwrap_or(crate::style::body(12.0));
                                if menu::choice_in(ui, &label, "", *font == choice, face) {
                                    *font = choice;
                                }
                            }
                        })
                        .hint(ui, "3d-font");
                        let depth = depth_value(ui, depth, 0.4, shown);
                        value(ui, "Bevel", "3d-bevel", bevel, 0.15);
                        value(ui, "Spacing", "3d-spacing", spacing, 0.1);
                        depth
                    })
                    .inner
                    .into()
            }
            engine::Body::Svg { depth, bevel, .. } => {
                crate::widgets::strip(ui, "SVG", "one solid");
                padded
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        let depth = depth_value(ui, depth, 0.15, shown);
                        value(ui, "Bevel", "3d-bevel", bevel, 0.1);
                        depth
                    })
                    .inner
                    .into()
            }
            engine::Body::Crazy { name, shape } => {
                let about = engine::CRAZY.iter().find(|def| def.name == name.as_str()).map_or("", |def| def.about);
                crate::widgets::strip(ui, "Abstract shape", name);
                padded
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        own_value(ui, "Shape", about, shape, 0.5, shown)
                    })
                    .inner
                    .into()
            }
            engine::Body::Generative { name, seed, density, swirl, drift } => {
                let header = crate::widgets::strip(ui, "Generative", name);
                // the strip's end: Dice, a new sculpture (the same Seed always gives the same one)
                let mut bar = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(header.shrink2(Vec2::new(10.0, 3.0)))
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                let dice = Button::new("Dice").height(18.0).show(&mut bar).hint(ui, "3d-dice-sculpture");
                if dice.clicked() {
                    *seed = (self.rng.next() * 100.0).round() / 100.0;
                }
                padded
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        // each builds the sculpture again (the last plays meanwhile), so plain numbers, as Bevel
                        let numbers: [(&'static str, &mut f32, &'static str); 3] =
                            [("Seed", seed, "3d-seed"), ("Density", density, "3d-density"), ("Swirl", swirl, "3d-swirl")];
                        for (label, number, hint) in numbers {
                            crate::widgets::Value::new(label, number, 0.0..=1.0).default(0.5).show(ui, width).hint(ui, hint);
                        }
                        own_value(ui, "Drift", "How far it keeps slowly reshaping while it plays; at 0 it holds still.", drift, 0.3, shown)
                    })
                    .inner
                    .into()
            }
            engine::Body::DepthCamera => {
                crate::widgets::strip(ui, "Depth camera", "live");
                padded
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        self.device_picker(ui, engine::Feed::Depth, &mut object.device, width);
                        let about = "How far it shows the colours the Kinect's own colour camera sees: 0 is its Surface's look \
                                     (white without one), 1 the camera's colours under the Light.";
                        let fader = own_value(ui, "Colours", about, &mut object.texture, 0.0, shown);
                        match engine::depth_error(object.device.as_deref()) {
                            Some(error) => crate::widgets::note(ui, &error),
                            None => crate::widgets::note(ui, "An Azure Kinect on USB 3: what it sees, made into a surface each frame."),
                        }
                        crate::view::stand_in_note(ui, object.device.as_deref());
                        fader
                    })
                    .inner
                    .into()
            }
            engine::Body::Shape(name) => {
                crate::widgets::strip(ui, "Common shape", name);
                padded.show(ui, |ui| {
                    // each step builds the mesh again (the last plays meanwhile), so a plain number, never mapped (user, 2026-11-20)
                    crate::widgets::Value::new("Subdivision", &mut object.subdivision, 0.0..=engine::MOST_SUBDIVISION)
                        .integer()
                        .show(ui, width)
                        .hint(ui, "3d-subdivision");
                });
                None
            }
            engine::Body::File(_) | engine::Body::Model(_) => {
                let (kind, name) = match &object.body {
                    engine::Body::Model(name) => ("Object", name.clone()),
                    _ => ("Model", object.name.clone()),
                };
                crate::widgets::strip(ui, kind, &name);
                padded
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        let about = "How far it shows its own colours and images: 0 is its Surface's look (white without one), 1 \
                                     the file's colours under the Light, between them a mix. A file without colours stays as it is.";
                        let fader = own_value(ui, "Texture", about, &mut object.texture, 1.0, shown);
                        // a mesh build each way (the last plays meanwhile), so a plain switch, never mapped
                        let pivot = crate::widgets::Button::new("Pivot from file").width(width).toggle(object.own_pivot).show(ui);
                        if pivot.hint(ui, "3d-own-pivot").clicked() {
                            object.own_pivot = !object.own_pivot;
                        }
                        fader
                    })
                    .inner
                    .into()
            }
        };
        if let Some(own) = own {
            self.three_mappable(&own, Target::ObjectValue { object: place, child: None, param: engine::DEPTH_VALUE });
        }
    }

    /// Font files (`.ttf`, `.otf`) in the show's folder and in its media folder, where Collect puts
    /// them (`media::media_dir`), as (name, path). None for a show never saved: it has no folder.
    pub(super) fn show_fonts(&self) -> Vec<(String, String)> {
        let Some(folder) = self.path.parent().filter(|folder| !folder.as_os_str().is_empty()) else { return Vec::new() };
        let folders = [folder.to_path_buf(), crate::media::media_dir(&self.path)];
        let mut found: Vec<(String, String)> = folders
            .iter()
            .filter_map(|folder| std::fs::read_dir(folder).ok())
            .flat_map(|entries| entries.flatten())
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| matches!(e.to_string_lossy().to_lowercase().as_str(), "ttf" | "otf")))
            .map(|path| {
                (path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned()), path.to_string_lossy().into_owned())
            })
            .collect();
        found.sort();
        found
    }

    /// The drawer under the view (board B): the Presets strip with a tab per kind, then a row of
    /// tiles, each the picked object with that preset. Drag a tile onto the tree, or double-click
    /// it to add it below the picked row.
    pub(super) fn three_drawer(&mut self, ui: &mut Ui, show: &mut Show) {
        let Some(object) = self.three.picked.and_then(|id| show.object(id)).cloned() else { return };
        // how to add one is each tile's Info View text (Drag, Double-click), not a sentence here
        let header = crate::widgets::strip(ui, "Presets", &format!("shown on {}", object.name));
        ui.painter().hline(header.x_range(), header.top() + 0.5, Stroke::new(1.0, LINE));
        let mut bar = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(Rect::from_min_max(header.min + Vec2::new(72.0, 3.0), Pos2::new(header.right(), header.bottom() - 3.0)))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        let names: Vec<&str> = PresetKind::ALL.iter().map(|kind| kind.short()).collect();
        let open = PresetKind::ALL.iter().position(|kind| *kind == self.three.drawer).unwrap_or(0);
        if let Some(picked) = crate::widgets::segmented_sized(&mut bar, &names, open, None, 18.0) {
            self.three.drawer = PresetKind::ALL[picked];
        }
        // Post shows one category at a time, picked in a column left of its tiles, so twenty never overwhelm
        let mut categories: Vec<&'static str> = Vec::new();
        for (_, category) in engine::POST {
            if !categories.contains(category) {
                categories.push(category);
            }
        }
        let post = self.three.drawer == PresetKind::Post;
        let category = categories[self.three.post.min(categories.len() - 1)];
        let tiles: Vec<&'static engine::PresetDef> =
            presets().filter(|def| def.kind == self.three.drawer && (!post || engine::post_category(def.name) == Some(category))).collect();
        // the board's tile: a 66-point picture over a 20-point label, in a hairline frame
        let size = Vec2::new(118.0, 88.0);
        let mut added = None;
        egui::Frame::new().inner_margin(8).show(ui, |ui| {
            // the row only scrolls sideways, so a plain mouse wheel over it scrolls it sideways too
            if ui.rect_contains_pointer(ui.available_rect_before_wrap()) {
                ui.ctx().input_mut(|input| {
                    let delta = input.smooth_scroll_delta;
                    if delta.x == 0.0 && delta.y != 0.0 {
                        input.smooth_scroll_delta = Vec2::new(delta.y, 0.0);
                    }
                });
            }
            egui::ScrollArea::horizontal().id_salt("3d drawer").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                    if post {
                        let (column, _) = ui.allocate_exact_size(Vec2::new(76.0, size.y), Sense::hover());
                        let tall = size.y / categories.len() as f32;
                        for (at, name) in categories.iter().enumerate() {
                            let rect = Rect::from_min_size(column.min + Vec2::new(0.0, tall * at as f32), Vec2::new(column.width(), tall));
                            let response = ui.interact(rect, egui::Id::unique(("post category", at)), Sense::click());
                            let picked = *name == category;
                            if picked {
                                crate::widgets::picked_row(ui.painter(), rect);
                            } else if response.hovered() {
                                ui.painter().rect_filled(rect, 0.0, CONTROL);
                            }
                            let ink = if picked { FG } else { DIM };
                            ui.painter().text(rect.left_center() + Vec2::new(8.0, 0.0), Align2::LEFT_CENTER, *name, body(11.0), ink);
                            crate::widgets::reachable(ui, &response, || {
                                egui::WidgetInfo::selected(egui::Role::Button, true, picked, *name)
                            });
                            if response.hint_with(ui, || Info::new(*name, "Shows the Post-Processing effects of this kind.")).clicked() {
                                self.three.post = at;
                            }
                        }
                    }
                    for (index, def) in tiles.iter().enumerate() {
                        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
                        let picture = Rect::from_min_size(rect.min + Vec2::splat(1.0), Vec2::new(size.x - 2.0, 66.0));
                        // the picked object with this preset added where a double-click would put it
                        let mut with = viewed(&object, &self.three);
                        with.id = VIEWED - 1 - index as u32;
                        // its own id every frame, never one of the show's (a Spin's turn is kept by it)
                        if let Some(child) = Child::with_id(def.name, VIEWED - 1 - TILES as u32 - index as u32) {
                            let at = below(&with, self.three.child);
                            with.attach(child, at);
                        }
                        // a Clone tile is always a still, whatever the setting (user, 2026-11-20): it draws the
                        // object once a copy, and over a Clone row already there once a copy of every copy
                        let setting =
                            if def.kind == engine::PresetKind::Clone { crate::files::Thumbnails::Still } else { self.prefs.thumbnails_3d };
                        let clip = engine::Clip::of_object(&with);
                        let shown = self.clip_picture_as((setting, false), ui, TILES + index, clip, Some(with), rect);
                        let on = object.children.iter().any(|child| child.kind == def.name);
                        let painter = ui.painter();
                        painter.rect_filled(rect, 0.0, PANEL);
                        crate::widgets::thumbnail(ui, picture, shown, Color32::WHITE);
                        let painter = ui.painter();
                        let border = if on {
                            focus()
                        } else if response.hovered() {
                            LINE_STRONG
                        } else {
                            LINE
                        };
                        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, border), egui::StrokeKind::Inside);
                        let label = Pos2::new(rect.left() + 6.0, rect.bottom() - 10.0);
                        painter.text(label, Align2::LEFT_CENTER, def.name, body(11.0), DIM);
                        if on {
                            crate::widgets::tag(painter, Pos2::new(rect.right() - 6.0, label.y), Align2::RIGHT_CENTER, "on");
                        }
                        response.dnd_set_drag_payload(Drag::Preset(def.name));
                        crate::widgets::reachable(ui, &response, || egui::WidgetInfo::labeled(egui::Role::Button, true, def.name));
                        if response
                            .hint_with(ui, || {
                                Info::new(def.name, def.about).key("Drag", "Onto the tree").key("Double-click", "Add below the picked row")
                            })
                            .double_clicked()
                        {
                            added = Some(def.name);
                        }
                    }
                    if tiles.is_empty() {
                        note(ui, "None of this kind yet.");
                    }
                });
            });
        });
        if let Some(name) = added
            && let Some(object) = self.three.picked.and_then(|id| show.object_mut(id))
        {
            let at = below(object, self.three.child);
            self.tree_act(object, Act::Add(name, at));
        }
    }

    /// ⌫ removes the picked row, or with the object's own row picked deletes the source (asking
    /// first when clips play it); ↵ renames that source. ⌘B switches a row off (`keys.rs` sends it here).
    pub(crate) fn three_keys(&mut self, ui: &Ui, show: &mut Show) {
        let busy = self.renaming.is_some() || self.three.deleting.is_some();
        if busy || ui.ctx().text_edit_focused() || crate::colour_picker::popup_open(ui.ctx()) {
            return;
        }
        let Some(picked) = self.three.picked else { return };
        // a held ⌫ repeats: it may empty the tree row by row, never go on to delete sources
        let pressed = ui.input(|input| {
            input.events.iter().any(|event| {
                matches!(event, egui::Event::Key { key: egui::Key::Backspace | egui::Key::Delete, pressed: true, repeat: false, .. })
            })
        });
        let removed = ui.input_mut(|input| {
            input.consume_key(egui::Modifiers::NONE, egui::Key::Backspace) || input.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
        });
        match self.three.child {
            Some(id) => {
                if removed && let Some(object) = show.object_mut(picked) {
                    self.tree_act(object, Act::Remove(id));
                }
            }
            None => {
                if removed && pressed {
                    self.three_act(show, picked, "delete");
                // a focused button takes ↵ itself (`widgets::reachable`)
                } else if ui.ctx().memory(|memory| memory.focused().is_none())
                    && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
                {
                    self.three_act(show, picked, "rename");
                }
            }
        }
    }

    /// ⌘B on the picked row.
    pub(crate) fn three_toggle(&mut self, show: &mut Show) {
        if let Some(id) = self.three.child
            && let Some(object) = self.three.picked.and_then(|picked| show.object_mut(picked))
        {
            self.tree_act(object, Act::Toggle(id));
        }
    }
}

/// The Font picker's choices: the bundled fonts, then `found` (`App::show_fonts`), then the font in
/// use if it is neither (a file elsewhere), so the picker always shows the current one ticked.
fn font_choices(found: &[(String, String)], current: &str) -> Vec<(String, String)> {
    let bundled = engine::FONTS.iter().map(|name| (name.to_string(), name.to_string()));
    let mut all: Vec<(String, String)> = bundled.chain(found.iter().cloned()).collect();
    if !all.iter().any(|(_, choice)| choice == current) {
        all.push((super::font_name(current), current.to_string()));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::font_choices;

    /// The font in use is a choice once, wherever its file is.
    #[test]
    fn the_font_in_use_is_always_a_choice_once() {
        let found = vec![("Bold".to_string(), "/show/media/Bold.ttf".to_string())];
        let count = |choices: &[(String, String)], font: &str| choices.iter().filter(|(_, choice)| choice == font).count();
        for font in ["Russo One", "/show/media/Bold.ttf", "/elsewhere/Thin.otf"] {
            let choices = font_choices(&found, font);
            assert_eq!(count(&choices, font), 1, "{font} in {choices:?}");
        }
        assert_eq!(font_choices(&found, "/elsewhere/Thin.otf").last().unwrap().0, "Thin");
        assert_eq!(font_choices(&found, "Russo One").len(), engine::FONTS.len() + 1);
    }
}
