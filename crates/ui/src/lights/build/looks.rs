//! Build's sheet of looks (board EasyBuild, user 2026-12-01): what Build shows while nothing is picked.
//! A row of tiles for each group, made from the rig itself (chase shapes along the group, moves round the
//! spots for movers, colours and palettes), so the first thing seen is something that plays. A tile's
//! picture steps while the pointer is on it (Thumbnails' On hover); a click tries it on the lights
//! (`PadsLive::trial`, no rig edit); ↵ keeps it in the Library on its row's next free pad; a double-click
//! keeps it and opens it to edit. The step grid and the timeline are behind that, as Jam's tiles are.
use super::*;
use output::{ChaseShape, MovePoint, MoveShape, Trial};

/// A tile: its picture well over its name.
const TILE: Vec2 = Vec2::new(128.0, 78.0);
/// The rig strip over the sheet.
const STRIP: f32 = 110.0;

/// Colours and palettes the Colours row offers (a guess at a night's usual ones).
const COLOURS: [(&str, &[[f32; 3]]); 12] = [
    ("Red", &[[1.0, 0.0, 0.0]]),
    ("Deep red", &[[0.6, 0.0, 0.05]]),
    ("Orange", &[[1.0, 0.35, 0.0]]),
    ("Amber", &[[1.0, 0.6, 0.1]]),
    ("Ice", &[[0.6, 0.85, 1.0]]),
    ("Blue", &[[0.0, 0.15, 1.0]]),
    ("Violet", &[[0.45, 0.0, 1.0]]),
    ("Pink", &[[1.0, 0.1, 0.55]]),
    ("White", &[[1.0, 1.0, 1.0]]),
    ("Sunset", &[[1.0, 0.35, 0.0], [0.85, 0.05, 0.45], [0.25, 0.0, 0.55]]),
    ("Fire", &[[1.0, 0.0, 0.0], [1.0, 0.35, 0.0], [1.0, 0.65, 0.1]]),
    ("Ocean", &[[0.0, 0.15, 1.0], [0.0, 0.7, 0.9], [0.0, 0.45, 0.35]]),
];

/// What a tile shows in its well.
enum Picture {
    /// Drawn from the tile's chase (its look).
    Chase(ChaseShape),
    Move(MoveShape),
    Colours(Vec<Color32>),
    /// The way to Aim, for movers with no spot yet.
    AimFirst,
}

/// One tile of the sheet: its name, picture and the look it tries.
struct Tile {
    name: String,
    tag: String,
    picture: Picture,
    look: Option<Trial>,
}

/// A row: its heading, a tag, its tiles.
struct Row {
    name: String,
    tag: String,
    tiles: Vec<Tile>,
}

/// The sheet's rows for `rig`: each group (All lights only when it is the one group) with chases along
/// it and, for movers, moves round the spots; then one Colours row for every group that takes colour.
fn rows(rig: &Rig) -> Vec<Row> {
    let spots: Vec<(u32, String)> =
        rig.presets.iter().filter(|p| p.look.kind() == PresetKind::Position).map(|p| (p.id, p.name.clone())).collect();
    let shown: Vec<&output::LightGroup> = {
        let others = rig.groups.iter().filter(|g| g.name != groups::ALL_LIGHTS).count();
        rig.groups.iter().filter(|g| others == 0 || g.name != groups::ALL_LIGHTS).collect()
    };
    let mut rows = Vec::new();
    for group in shown {
        let members = rig.group_lights(group.id);
        let mode = |i: &usize| rig.mode_of(&rig.fixtures[*i]).map(|(_, m)| m);
        let movers = members.iter().filter(|i| mode(i).is_some_and(moves_head)).count();
        let lit = members.iter().filter(|i| mode(i).is_some_and(|m| has(m, &Feature::Dimmer) || takes_colour(m))).count();
        let mut tiles = Vec::new();
        // a group of movers alone is for moves; of chases only Kick hit, the one heads are flashed with
        let heads_only = movers > 0 && movers == members.len();
        let chases = ChaseShape::ALL.into_iter().filter(|s| *s != ChaseShape::Own && (!heads_only || *s == ChaseShape::Kick));
        if lit > 0 {
            for shape in chases {
                let chase = output::Chase {
                    id: 0,
                    name: format!("{} on {}", shape.name(), group.name),
                    group: group.id,
                    shape,
                    ..Default::default()
                };
                let tag = length_words(chase.length_beats);
                tiles.push(Tile { name: shape.name().into(), tag, picture: Picture::Chase(shape), look: Some(Trial::Chase(chase)) });
            }
        }
        if movers > 0 {
            match spots.as_slice() {
                [] => tiles.push(Tile { name: "Aim the movers".into(), tag: "first".into(), picture: Picture::AimFirst, look: None }),
                [(first, first_name), rest @ ..] => {
                    let point = |preset| MovePoint { preset, hold_beats: 1.0, glide_beats: 1.0, way_round: output::WayRound::Shortest };
                    for shape in MoveShape::ALL.into_iter().filter(|s| *s != MoveShape::Own) {
                        // the tile says the shape; the row says which spot, the kept move both
                        let name = shape.name().to_string();
                        let movement = output::Move {
                            name: format!("{name} round {first_name} on {}", group.name),
                            group: group.id,
                            shape,
                            points: vec![point(*first)],
                            spread_degrees: 90.0,
                            ..Default::default()
                        };
                        let tag = length_words(movement.length());
                        tiles.push(Tile { name, tag, picture: Picture::Move(shape), look: Some(Trial::Move(movement)) });
                    }
                    if let Some((second, second_name)) = rest.first() {
                        let name = format!("{first_name} to {second_name}");
                        let movement = output::Move {
                            name: format!("{name} on {}", group.name),
                            group: group.id,
                            points: vec![point(*first), point(*second)],
                            ..Default::default()
                        };
                        let tag = length_words(movement.length());
                        tiles.push(Tile { name, tag, picture: Picture::Move(MoveShape::Sweep), look: Some(Trial::Move(movement)) });
                    }
                }
            }
        }
        if heads_only && lit > 0 && tiles.len() > 1 {
            // moves first, as the board's Movers row
            let kick = tiles.remove(0);
            tiles.push(kick);
        }
        if !tiles.is_empty() {
            let tag = match spots.first() {
                Some((_, spot)) if movers > 0 => format!("{}, moves round {spot}", lights(members.len())),
                _ => lights(members.len()),
            };
            rows.push(Row { name: group.name.clone(), tag, tiles });
        }
    }
    let colour_groups = groups_with(rig, takes_colour);
    if !colour_groups.is_empty() {
        let tiles = COLOURS
            .iter()
            .map(|(name, colours)| {
                let mut all = colours.iter().map(|c| engine::Colour::from(*c));
                let colour = all.next().expect("a colour");
                let look = output::Look::Colour { colour, more: all.collect(), extras: None, wheel: Vec::new() };
                let preset =
                    output::Preset { id: 0, name: (*name).into(), groups: colour_groups.clone(), arrive: output::Arrive::Fade(1.0), look };
                let swatches = colours.iter().map(|c| Color32::from_rgb((c[0] * 255.0) as u8, (c[1] * 255.0) as u8, (c[2] * 255.0) as u8));
                let tag = if colours.len() > 1 { "palette".to_string() } else { String::new() };
                Tile { name: (*name).into(), tag, picture: Picture::Colours(swatches.collect()), look: Some(Trial::Preset(preset)) }
            })
            .collect();
        rows.push(Row { name: "Colours".into(), tag: "to every light with colour".into(), tiles });
    }
    rows
}

/// `look` with a fresh id and a name the rig doesn't have yet.
fn fresh(rig: &Rig, look: &Trial) -> Trial {
    let id = output::fresh_id();
    let taken: Vec<&str> = rig
        .chases
        .iter()
        .map(|c| c.name.as_str())
        .chain(rig.moves.iter().map(|m| m.name.as_str()))
        .chain(rig.presets.iter().map(|p| p.name.as_str()))
        .collect();
    let unique = |base: &str| {
        if !taken.contains(&base) {
            return base.to_string();
        }
        (2..).map(|n| format!("{base} {n}")).find(|n| !taken.contains(&n.as_str())).expect("a free name")
    };
    match look {
        Trial::Chase(c) => Trial::Chase(output::Chase { id, name: unique(&c.name), ..c.clone() }),
        Trial::Move(m) => Trial::Move(output::Move { id, name: unique(&m.name), ..m.clone() }),
        Trial::Preset(p) => Trial::Preset(output::Preset { id, name: unique(&p.name), ..p.clone() }),
    }
}

impl Rigging {
    /// The sheet: the rig as sent on top, then a row of tiles for each group and the colours.
    pub(super) fn looks_sheet(&mut self, ui: &mut Ui, area: Rect, show: &Show, rig: &mut Rig) {
        ui.painter().rect_filled(area, 0.0, STAGE);
        let aspect = show.width.max(1) as f32 / show.height.max(1) as f32;
        let strip = Rect::from_min_size(area.min, Vec2::new(area.width(), STRIP));
        self.rig_strip(ui, strip, aspect, rig);
        let caption = if self.building.trying.is_some() && self.building.send { "Rig  trying" } else { "Rig  as sent" };
        ui.painter().text(strip.left_top() + Vec2::new(12.0, 8.0), Align2::LEFT_TOP, caption, body(TYPE_NOTE), MUTE);
        ui.painter().hline(area.x_range(), strip.bottom(), Stroke::new(1.0, LINE));
        let below = Rect::from_min_max(Pos2::new(area.left(), strip.bottom() + 1.0), area.max);
        let mut sheet = ui.new_child(egui::UiBuilder::new().max_rect(below).layout(egui::Layout::top_down(egui::Align::Min)));
        // the column keeps the room, so the stacked narrow page lays the Library and inspector after it
        ui.allocate_rect(area, Sense::hover());
        let rows = rows(rig);
        let trying = self.building.trying.as_ref().map(|(name, _)| name.clone());
        let mut chosen: Option<(String, Trial, u8)> = None;
        egui::ScrollArea::vertical().id_salt("looks sheet").auto_shrink([false, false]).show(&mut sheet, |ui| {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(14, 10)).show(ui, |ui| {
                for row in &rows {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(&row.name).font(medium(TYPE_GROUP)).color(DIM));
                        ui.label(egui::RichText::new(&row.tag).font(body(TYPE_NOTE)).color(MUTE));
                    });
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        for tile in &row.tiles {
                            let key = format!("{}\t{}", row.name, tile.name);
                            let picked = trying.as_deref() == Some(key.as_str());
                            let response = self.tile(ui, rig, tile, picked);
                            if response.double_clicked() {
                                chosen = tile.look.clone().map(|look| (key.clone(), look, 2));
                            } else if response.clicked() {
                                match &tile.look {
                                    Some(look) => chosen = Some((key.clone(), look.clone(), 1)),
                                    None => self.desk = Desk::Aim,
                                }
                            }
                        }
                    });
                    ui.add_space(12.0);
                }
            });
        });
        let Some((key, look, clicks)) = chosen else { return };
        self.building.trying = Some((key, fresh(rig, &look)));
        self.building.trial_kept = false;
        if clicks == 2 {
            self.keep_trial(rig, true);
        }
    }

    /// One tile; returns its response.
    fn tile(&self, ui: &mut Ui, rig: &Rig, tile: &Tile, picked: bool) -> egui::Response {
        let (rect, response) = ui.allocate_exact_size(TILE, Sense::click());
        let hovered = response.hovered();
        let painter = ui.painter_at(rect);
        if picked {
            crate::widgets::picked_tab(&painter, rect);
        } else {
            painter.rect_filled(rect, 0.0, if hovered { RAISED } else { PANEL });
        }
        let well = Rect::from_min_max(rect.min + Vec2::splat(3.0), Pos2::new(rect.right() - 3.0, rect.bottom() - 22.0));
        painter.rect_filled(well, 0.0, WELL);
        // still at rest, stepping on the beat while pointed at or tried (Thumbnails' default, On hover)
        let beat = (hovered || picked).then_some(self.beat);
        if beat.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        }
        match &tile.picture {
            Picture::Chase(shape) => {
                if let Some(Trial::Chase(chase)) = &tile.look {
                    chase_picture(&painter.with_clip_rect(well), well, chase, *shape, beat);
                }
            }
            Picture::Move(shape) => move_picture(&painter.with_clip_rect(well), well, *shape, picked || hovered, beat),
            Picture::Colours(colours) => {
                let inner = well.shrink2(Vec2::new(8.0, 10.0));
                let each = inner.width() / colours.len().max(1) as f32;
                for (n, colour) in colours.iter().enumerate() {
                    let block = Rect::from_min_size(inner.min + Vec2::new(n as f32 * each, 0.0), Vec2::new(each, inner.height()));
                    painter.rect_filled(block, 0.0, *colour);
                }
            }
            Picture::AimFirst => {
                painter.text(well.center(), Align2::CENTER_CENTER, "Aim ›", body(TYPE_TEXT), if hovered { FG } else { DIM });
            }
        }
        let kept = tile.look.as_ref().is_some_and(|look| {
            let name = match look {
                Trial::Chase(c) => &c.name,
                Trial::Move(m) => &m.name,
                Trial::Preset(p) => &p.name,
            };
            rig.chases.iter().any(|c| &c.name == name)
                || rig.moves.iter().any(|m| &m.name == name)
                || rig.presets.iter().any(|p| &p.name == name)
        });
        let tag = if kept { "kept" } else { tile.tag.as_str() };
        let name_room = rect.width() - 10.0 - if tag.is_empty() { 0.0 } else { 44.0 };
        let job = egui::text::LayoutJob::simple_singleline(tile.name.clone(), body(TYPE_NOTE), if picked || hovered { FG } else { DIM });
        let name = painter.layout_job(crate::widgets::one_line(job, name_room));
        painter.galley(Pos2::new(rect.left() + 6.0, rect.bottom() - 11.0 - name.size().y / 2.0), name, FG);
        painter.text(Pos2::new(rect.right() - 6.0, rect.bottom() - 11.0), Align2::RIGHT_CENTER, tag, mono(TYPE_TAG), MUTE);
        reachable(ui, &response, || WidgetInfo::selected(Role::Button, true, picked, &tile.name));
        response.hint(ui, "desk-look")
    }

    /// The right column while a look is tried: what it is, Keep (↵), Keep and edit, Stop.
    pub(super) fn trial_inspector(&mut self, ui: &mut Ui, rig: &mut Rig) {
        let Some((_, trial)) = &self.building.trying else { return };
        let (kind, name) = match trial {
            Trial::Chase(c) => ("Chase", c.name.clone()),
            Trial::Move(m) => ("Move", m.name.clone()),
            Trial::Preset(p) => ("Colour", p.name.clone()),
        };
        crate::widgets::strip_named(ui, &format!("Trying {kind}"), &name, "");
        let mut act = None;
        egui::Frame::new().inner_margin(10.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            let width = ui.available_width();
            let words = if !self.building.send {
                "Send while building is off: the look shows on its tile only."
            } else if self.building.trial_kept {
                "Kept: it is in the Library and on a pad. Try another tile."
            } else {
                "On the lights now. Keep puts it in the Library and on the next free pad."
            };
            crate::widgets::note(ui, words);
            let kept = self.building.trial_kept;
            if Button::new("Keep").key("↵").default().enabled(!kept).width(width).show(ui).hint(ui, "desk-keep").clicked() {
                act = Some(false);
            }
            if Button::new("Keep and edit").width(width).show(ui).hint(ui, "desk-keep-edit").clicked() {
                act = Some(true);
            }
            if Button::new("Stop trying").quiet().key("Esc").show(ui).hint(ui, "desk-stop-trying").clicked() {
                self.building.trying = None;
            }
        });
        if let Some(edit) = act {
            self.keep_trial(rig, edit);
        }
    }

    /// The look tried kept: into the Library and onto its row's next free pad, one undo step; `edit` picks it.
    pub(super) fn keep_trial(&mut self, rig: &mut Rig, edit: bool) {
        let Some((_, trial)) = &self.building.trying else { return };
        let kept = fresh(rig, trial);
        let (item, name) = match kept {
            Trial::Chase(chase) => {
                let found = (Item::Chase(chase.id), chase.name.clone());
                rig.chases.push(chase);
                found
            }
            Trial::Move(movement) => {
                let found = (Item::Move(movement.id), movement.name.clone());
                rig.moves.push(movement);
                found
            }
            Trial::Preset(preset) => {
                let found = (Item::Preset(preset.id), preset.name.clone());
                rig.presets.push(preset);
                found
            }
        };
        let row = row_of(rig, item);
        let slot = free_slot(rig, row);
        put_on_pad(rig, row, item.does());
        self.say(Ok(format!("Kept {name} on {}, pad {}. ⌘Z undoes.", row.name(), slot + 1)));
        self.building.trial_kept = true;
        if edit {
            self.building.trying = None;
            self.building.picked = Some(item);
        }
    }
}
