//! What every Build inspector shares (boards Chase, Move, BuildColour, BuildBeam, BuildPosition): the
//! strip with Put on a pad, sections that fold, picture tiles for shapes, the Plays on picker with its
//! ways to a group, and the list of the pads and items that play it.
use super::*;
use output::{ChaseColour, ChaseShape, MoveShape};

/// The tile a shape is picked by: a picture well over its name.
const TILE: f32 = 50.0;

/// A section of an inspector that folds by `name` (`mapping::section_titled`, so it folds as Output's and
/// Rig's do), `detail` after its name in MUTE, `summary` at its right while folded; its body inset as the
/// panel's text is.
pub(super) fn fold(
    ui: &mut Ui,
    folded: &mut Vec<&'static str>,
    name: &'static str,
    detail: &str,
    summary: &str,
    body: impl FnOnce(&mut Ui),
) {
    let title = if detail.is_empty() { name.to_string() } else { format!("{name}\t{detail}") };
    if crate::mapping::section_titled(ui, folded, name, &title, summary, |_| {}) {
        egui::Frame::new().inner_margin(egui::Margin { left: 10, right: 10, top: 6, bottom: 8 }).show(ui, body);
    }
}

/// Shapes as tiles, four a row, each picture painted by `paint` (its well, whether the pointer is on it);
/// returns the one clicked.
pub(super) fn shape_tiles<T: Copy + PartialEq>(
    ui: &mut Ui,
    shapes: &[(T, &str)],
    picked: T,
    hint: &str,
    paint: impl Fn(&egui::Painter, Rect, T, bool),
) -> Option<T> {
    let width = (ui.available_width() - 12.0) / 4.0;
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 4.0);
        for (shape, name) in shapes {
            let (rect, response) = ui.allocate_exact_size(Vec2::new(width, TILE), Sense::click());
            let on = *shape == picked;
            let hovered = response.hovered();
            let painter = ui.painter();
            if on {
                crate::widgets::picked_tab(painter, rect);
            } else {
                painter.rect_filled(rect, 0.0, if hovered { RAISED } else { CONTROL });
            }
            let well = Rect::from_min_max(rect.min + Vec2::splat(3.0), Pos2::new(rect.right() - 3.0, rect.bottom() - 18.0));
            painter.rect_filled(well, 0.0, WELL);
            paint(&painter.with_clip_rect(well), well, *shape, hovered);
            let colour = if on || hovered { FG } else { DIM };
            painter.text(Pos2::new(rect.left() + 5.0, rect.bottom() - 10.0), Align2::LEFT_CENTER, *name, body(TYPE_NOTE), colour);
            reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, on, *name));
            if response.hint(ui, hint).clicked() {
                clicked = Some(*shape);
            }
        }
    });
    clicked
}

/// A chase shape's picture: eight cells of `chase` drawn as `shape` at a still step, or stepping on the
/// beat while the pointer is on it (Settings › Thumbnails' default, On hover).
pub(super) fn chase_picture(painter: &egui::Painter, well: Rect, chase: &output::Chase, shape: ChaseShape, beat: Option<f32>) {
    const CELLS: usize = 8;
    // one bar of 8 steps over 8 cells, so a step is a cell
    let preview = output::Chase { shape, length_beats: 4.0, steps_a_bar: 8, ..chase.clone() };
    let steps = preview.steps();
    // the still step shows a comet's head with its tail (the board's pictures)
    let step = beat.map_or(steps * 5 / 8, |b| (b * preview.steps_a_beat()) as usize % steps);
    let lit = match &chase.colour {
        ChaseColour::Own(colour) => {
            let [r, g, b] = colour.rgb().map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8);
            Color32::from_rgb(r, g, b)
        }
        _ => focus(),
    };
    let inner = well.shrink2(Vec2::new(6.0, 7.0));
    let each = inner.width() / CELLS as f32;
    for n in 0..CELLS {
        let level = output::chase_level(&preview, n, CELLS, step, steps);
        let cell = Rect::from_min_size(Pos2::new(inner.left() + n as f32 * each, inner.top()), Vec2::new(each - 2.0, inner.height()));
        painter.rect_filled(cell, 0.0, RAISED.lerp_to_gamma(lit, level.clamp(0.0, 1.0)));
    }
}

/// A move shape's picture: its path for three lights of a group, as the sender plays it, with a dot going
/// round on the beat while the pointer is on it. Own points have no path of their own: a closed outline.
pub(super) fn move_picture(painter: &egui::Painter, well: Rect, shape: MoveShape, picked: bool, beat: Option<f32>) {
    let colour = if picked { FG } else { DIM };
    let room = well.shrink2(Vec2::new(8.0, 5.0));
    // pan a little wider than tilt, never stretched flat: a circle stays round enough to read
    let (sx, sy) = ((room.width() / 2.0).min(room.height() * 0.8), room.height() / 2.0);
    let at = |[x, y]: [f32; 2]| Pos2::new(room.center().x + x * sx, room.center().y - y * sy);
    if shape == MoveShape::Own {
        let corners = [[-0.6, 0.9], [-0.85, -0.9], [0.65, -0.9], [0.85, 0.75]].map(at).to_vec();
        painter.add(egui::Shape::closed_line(corners, Stroke::new(1.3, colour)));
        return;
    }
    const PLACES: usize = 3;
    if shape == MoveShape::Fan {
        // a Fan only pans, each light to its own side: drawn as the beams spreading from the heads
        for place in 0..PLACES {
            let widest = (0..=48)
                .map(|k| output::shape_offset(shape, k as f32 / 48.0, place, PLACES)[0])
                .fold(0.0, |a: f32, x| if x.abs() > a.abs() { x } else { a });
            painter.line_segment([at([0.0, -1.0]), at([widest, 1.0])], Stroke::new(1.3, colour));
        }
    } else {
        // a Cross's lights go two ways; every other shape is drawn for one light, as three tangle
        let places = if shape == MoveShape::Cross { PLACES } else { 1 };
        for place in 0..places {
            let path: Vec<Pos2> = (0..=48).map(|k| at(output::shape_offset(shape, k as f32 / 48.0, place, PLACES))).collect();
            painter.add(egui::Shape::line(path, Stroke::new(1.3, colour)));
        }
    }
    if let Some(beat) = beat {
        let dot = at(output::shape_offset(shape, (beat / 8.0).fract(), 0, PLACES));
        painter.circle_filled(dot, 2.5, focus());
    }
}

/// What the Plays on picker asked for: a group, or a way to one (user, 2026-11-30: lights reached the
/// Library only through a group made in Rig, and an empty picker didn't say so).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlaysOn {
    Group(u32),
    /// The group of every light (`groups::all_lights`), made if it isn't there.
    AllLights,
    /// A new group of the lights picked in Rig.
    Picked,
    /// Go to Rig to make groups.
    Rig,
}

/// Plays on: the `groups` that can play it, then New group of all lights, of the lights picked in Rig, and
/// the way to Rig. `picked` is how many lights Rig has picked; `label` is its name ("Group" on the move's field).
pub(super) fn plays_on_picker(
    ui: &mut Ui,
    label: &str,
    groups: &[(u32, String)],
    current: u32,
    width: f32,
    picked: usize,
) -> Option<PlaysOn> {
    let shown = groups.iter().find(|(g, _)| *g == current).map_or("none", |(_, n)| n.as_str());
    let mut chosen = None;
    crate::widgets::picker(ui, label, shown, width, |ui| {
        for (group, name) in groups {
            if crate::menu::choice(ui, name, "", *group == current) {
                chosen = Some(PlaysOn::Group(*group));
            }
        }
        if !groups.is_empty() {
            crate::menu::separator(ui);
        }
        if !groups.iter().any(|(_, name)| name == groups::ALL_LIGHTS)
            && crate::menu::item(ui, "New group of all lights", "", "Makes All lights, every light left to right, and plays on it.")
        {
            chosen = Some(PlaysOn::AllLights);
        }
        if picked == 0 {
            crate::menu::disabled(ui, "New group of picked lights", "", "Pick lights in Rig first.");
        } else if crate::menu::item(ui, "New group of picked lights", "", "Makes a group of the lights picked in Rig, in that order.") {
            chosen = Some(PlaysOn::Picked);
        }
        if crate::menu::item(ui, "Make groups in Rig…", "", "Goes to Rig: pick lights, then right-click › New group.") {
            chosen = Some(PlaysOn::Rig);
        }
    })
    .hint(ui, "desk-plays-on");
    chosen
}

/// What plays an item or uses it, for its inspector's list: the label, a tag, whether it is on, and where
/// a click goes.
struct Player {
    name: String,
    tag: String,
    on: bool,
    goes: Goes,
}

enum Goes {
    Play,
    Pick(Item),
}

impl Rigging {
    /// An inspector's strip: what it is and its name, with Put on a pad at its right, a menu of its row's
    /// pads (a free one takes it, a taken one swaps to it, ⌘Z undoes).
    pub(super) fn item_strip(&mut self, ui: &mut Ui, rig: &mut Rig, kind: &str, item: Item) {
        let name = item_name(rig, item);
        let header = crate::widgets::strip_named(ui, kind, &name, "");
        let room = crate::widgets::strip_room(ui, header, crate::widgets::named(kind, &name));
        let mut bar = crate::widgets::StripBar::new(ui, room, 4.0);
        let Some(button) =
            bar.add("put on a pad", |ui| Button::new("Put on a pad").menu().quiet().height(18.0).show(ui).hint(ui, "desk-put-on-pad"))
        else {
            return;
        };
        let (row, does) = (row_of(rig, item), item.does());
        let mut chosen = None;
        egui::Popup::menu(&button).width(crate::menu::WIDTH).show(|ui| {
            ui.set_min_width(crate::menu::WIDTH);
            crate::menu::heading(ui, row.name());
            // the pages in use and the one with the first free pad
            let past = rig.pads.iter().filter(|p| p.row == row).map(|p| p.slot as usize + 1).max().unwrap_or(0);
            let shown = past.max(free_slot(rig, row) as usize + 1).div_ceil(output::ROW) * output::ROW;
            for slot in 0..shown as u16 {
                let there = rig.pads.iter().find(|p| p.row == row && p.slot == slot);
                let side = there.map_or_else(|| "free".to_string(), |p| play::pad_name(rig, p));
                if crate::menu::choice(ui, &format!("Pad {}", slot + 1), &side, there.is_some_and(|p| p.does == does)) {
                    chosen = Some(slot);
                }
            }
        });
        let Some(slot) = chosen else { return };
        match rig.pads.iter_mut().find(|p| p.row == row && p.slot == slot) {
            Some(pad) if pad.does == does => return,
            Some(pad) => (pad.does, pad.name) = (does, String::new()),
            None => rig.pads.push(output::Pad { id: output::fresh_id(), row, slot, does, name: String::new() }),
        }
        self.say(Ok(format!("{name} is on {}, pad {}. ⌘Z undoes.", row.name(), slot + 1)));
    }

    /// The list at an inspector's foot: the pads that play the item (lit while on), then the chases and
    /// moves that use a preset; a click goes to Play live or picks the item.
    pub(super) fn players(&mut self, ui: &mut Ui, rig: &Rig, item: Item) {
        let does = item.does();
        let live = engine::lock(&self.pads).clone();
        let mut players: Vec<Player> = rig
            .pads
            .iter()
            .filter(|p| p.does == does)
            .map(|p| {
                let on = live.on.iter().find(|o| o.pad == Some(p.id) && o.until.is_none());
                let tag = match on {
                    Some(on) if on.start > self.beat => format!("in {}", length_words((on.start - self.beat).ceil())),
                    Some(_) => "on".into(),
                    None => String::new(),
                };
                Player { name: format!("{}, pad {}", p.row.name(), p.slot + 1), tag, on: on.is_some(), goes: Goes::Play }
            })
            .collect();
        if let Item::Preset(id) = item {
            for chase in rig.chases.iter().filter(|c| c.colour == ChaseColour::Preset(id)) {
                let goes = Goes::Pick(Item::Chase(chase.id));
                players.push(Player { name: chase.name.clone(), tag: "chase".into(), on: false, goes });
            }
            for movement in &rig.moves {
                for (n, _) in movement.points.iter().enumerate().filter(|(_, p)| p.preset == id) {
                    let goes = Goes::Pick(Item::Move(movement.id));
                    players.push(Player { name: movement.name.clone(), tag: format!("point {}", n + 1), on: false, goes });
                }
            }
        }
        ui.add_space(12.0);
        let used_by = matches!(item, Item::Preset(id) if rig.preset(id).is_some_and(|p| p.look.kind() == PresetKind::Position));
        let title = format!("{} {}", item_name(rig, item), if used_by { "is used by" } else { "plays on" });
        crate::widgets::strip(ui, &title, &players.len().to_string());
        if players.is_empty() {
            egui::Frame::new()
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| crate::widgets::note(ui, "Not on a pad yet. Put on a pad adds it to Play live."));
            return;
        }
        let mut went = None;
        // inset as the Sets rows are
        egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 4)).show(ui, |ui| {
            for (n, player) in players.iter().enumerate() {
                let response = ui.push_id(n, |ui| lamp_row(ui, player.on, &player.name, &player.tag, true)).inner.hint(ui, "desk-players");
                if response.clicked() {
                    went = Some(n);
                }
            }
        });
        match went.map(|n| &players[n].goes) {
            Some(Goes::Play) => self.desk = Desk::Play,
            Some(Goes::Pick(item)) => self.building.picked = Some(*item),
            None => {}
        }
    }

    /// The group a Plays on choice names, made if needed; None for Rig, which goes there.
    pub(super) fn plays_on(&mut self, rig: &mut Rig, choice: PlaysOn) -> Option<u32> {
        let group = match choice {
            PlaysOn::Group(group) => Some(group),
            PlaysOn::AllLights => groups::all_lights(rig),
            PlaysOn::Picked => Some(groups::new_group(rig, &self.picked)),
            PlaysOn::Rig => {
                self.desk = Desk::Rig;
                None
            }
        };
        if group.is_some() {
            self.building.last_group = group;
        }
        group
    }
}
