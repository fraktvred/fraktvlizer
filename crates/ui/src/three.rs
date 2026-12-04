//! The 3D workspace (`Workspace::ThreeD`, the "3D" tab): the show's 3D sources in a list on the
//! left, a preview in the middle (the object alone, turned by dragging, or the composition), the
//! picked object's values on the right. Its edits are Perform's undo steps (`record_histories`):
//! a 3D source is part of the show like a clip.

use crate::App;
use crate::info::{Hint, Info};
use crate::menu;
use crate::style::*;
use crate::widgets::{Button, note, strip};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use engine::{Clip, Object, Show};

mod jam;
mod sources;
mod tree;
mod viewport;

/// The first number of the 3D tab's pictures under `output::CLIP_SLOT` (Jam's tiles are 0..=8, the
/// hovered favourite 9). The view itself is `output::Wanted::view`, drawn large.
pub const ALONE: usize = 10;

/// The id the object-alone view's copy of the picked object draws under: `Show::fresh_id` counts
/// up from 1 and never gets here.
const VIEWED: u32 = u32::MAX;

/// What the 3D workspace shows, none of it saved: the view only inspects (user, 2026-11-19).
#[derive(Default)]
pub struct Three {
    /// The object picked in the list, by id.
    pub picked: Option<u32>,
    /// The preview shows the composition, not the object alone.
    pub composition: bool,
    /// How far the view is turned round the object alone (radians: about the vertical, the horizontal).
    pub orbit: [f32; 2],
    /// Dragging the Alone view turns the object itself (its Turn, Tilt, Roll), a show edit, not the view.
    pub moves: bool,
    /// The object alone at the middle of the view, its X, Y and Depth left out.
    pub framed: bool,
    /// The object whose deletion is being asked about (clips play it).
    pub deleting: Option<u32>,
    /// The layer Add to layer puts a clip on.
    pub layer: usize,
    /// The picked row of the tree, by the child's id; None is the object itself (its Placement).
    pub child: Option<u32>,
    /// The drawer's tab.
    pub drawer: engine::PresetKind,
    /// The Post tab's category, by its place among `engine::POST`'s categories.
    pub post: usize,
    /// What the Add menu's filter says.
    add_find: String,
    /// What the disk said last: missing files and the show folder's fonts.
    disk: Disk,
    /// A child whose first value Map to control… (⌘M) maps, by id: done where the show is at hand.
    pub map: Option<u32>,
    /// This frame's Map mode spots of the right column (value faders, eyes, Dice), drawn once
    /// the show is at hand again.
    spots: Vec<(Rect, crate::controls::Target)>,
    /// The value or eye under the pointer, which ⌘M maps: set while the right column draws.
    pub hovered: Option<crate::controls::Target>,
    /// Another show came in this frame (`App::loaded`): its ids are not the old one's, so 3D
    /// mappings stay where they point (mapping files are positional).
    pub loaded: bool,
    /// Model files being read for Import (`App::import_model`), added when read (`App::imports_done`).
    importing: Vec<Importing>,
    /// What each model file holds (its animations' names, bones), by path: read once, at Import or
    /// the first time the tab needs it, never each frame. None: it could not be read.
    models: std::collections::HashMap<String, Option<engine::ModelInfo>>,
    /// The view's imported animation paused (the object's id, where in its pass): the view only,
    /// never saved, the audience never sees it held.
    pub held: Option<(u32, f32)>,
    /// 3D Jam (`three/jam.rs`): on, Heat, the locks, the round.
    pub jam: jam::State,
}

/// A model file Import reads on a thread of its own, so a big one never stalls the control window.
struct Importing {
    path: String,
    /// The file's name, for the status bar.
    name: String,
    /// The slot it was dropped on, where it plays once read.
    slot: Option<crate::clips::Slot>,
    read: std::sync::mpsc::Receiver<Result<engine::ModelInfo, String>>,
}

impl Three {
    /// Another show came in (`App::loaded`): files still being read would land in it, on the old
    /// show's slots, so they are dropped.
    pub fn forget_imports(&mut self) {
        self.importing.clear();
    }
}

/// What the 3D tab read from the disk last, read again every `DISK_EVERY` and not every frame
/// (each source row and the Font picker would otherwise ask the disk each frame).
#[derive(Default)]
struct Disk {
    at: Option<std::time::Instant>,
    /// The sources' files that were not there.
    gone: std::collections::HashSet<String>,
    /// Font files in the show's folder and its media folder, as (name, path).
    fonts: Vec<(String, String)>,
}

/// How often the 3D tab looks at the disk again, as an image folder is re-listed.
const DISK_EVERY: std::time::Duration = std::time::Duration::from_secs(2);

/// The icon of a source's row: a T for text, a star for an extruded SVG, a cube for a shape or file.
fn kind_icon(object: &Object) -> crate::icons::Icon {
    match object.body {
        engine::Body::Text { .. } => crate::icons::Icon::Text,
        engine::Body::Svg { .. } => crate::icons::Icon::Logo,
        engine::Body::Shape(_)
        | engine::Body::File(_)
        | engine::Body::Model(_)
        | engine::Body::Crazy { .. }
        | engine::Body::Generative { .. }
        | engine::Body::DepthCamera => crate::icons::Icon::Cube,
    }
}

/// New's tiles' pictures under `output::CLIP_SLOT`: after the drawer's (`ALONE + 1` on, a dozen a kind at most).
const NEW_TILES: usize = ALONE + 40;

/// While a preset tile, a tree row or a source is dragged, a tag with its name rides at the
/// pointer (user, 2026-11-19: the pointer anchored nothing), on a layer above the columns.
fn drag_tag(ui: &Ui, show: &Show, models: &std::collections::HashMap<String, Option<engine::ModelInfo>>) {
    use crate::view::Drag;
    let Some(drag) = egui::DragAndDrop::payload::<Drag>(ui.ctx()) else { return };
    let Some(pointer) = ui.ctx().pointer_latest_pos() else { return };
    let name = match *drag {
        Drag::Preset(name) => name.to_string(),
        Drag::Child(id) => {
            let found = show.objects.iter().find_map(|object| Some((object, object.children.iter().find(|child| child.id == id)?)));
            let Some((object, child)) = found else { return };
            let clips = object.path().and_then(|path| models.get(path)?.as_ref()).map_or(&[][..], |info| &info.clips[..]);
            child_name(child, clips)
        }
        Drag::Object(id) => match show.object(id) {
            Some(object) => object.name.clone(),
            None => return,
        },
        _ => return,
    };
    let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("3d drag tag")));
    let galley = painter.layout_no_wrap(name, body(12.0), FG);
    let tag = Rect::from_min_size(pointer + Vec2::new(12.0, 10.0), galley.size() + Vec2::new(16.0, ROW - galley.size().y));
    painter.rect_filled(tag.translate(Vec2::new(0.0, 4.0)), 0.0, Color32::from_black_alpha(90));
    painter.rect_filled(tag, 0.0, RAISED);
    painter.rect_stroke(tag, 0.0, Stroke::new(1.0, focus()), StrokeKind::Inside);
    painter.galley(Pos2::new(tag.left() + 8.0, tag.center().y - galley.size().y / 2.0), galley, FG);
}

/// What an object is, short, at the right of its row in the tree: the file's name, or the kind.
fn short_kind(object: &Object) -> String {
    match &object.body {
        engine::Body::Shape(_) => "common shape".into(),
        engine::Body::Crazy { .. } => "abstract shape".into(),
        engine::Body::Generative { .. } => "generative".into(),
        engine::Body::DepthCamera => "live".into(),
        engine::Body::Text { .. } => "3D text".into(),
        engine::Body::Model(_) => "object".into(),
        engine::Body::File(path) | engine::Body::Svg { path, .. } => {
            std::path::Path::new(path).file_name().map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned())
        }
    }
}

/// What an object is, for its row and the Info View.
fn kind(object: &Object) -> String {
    match &object.body {
        engine::Body::Shape(shape) => format!("{shape}, common shape"),
        engine::Body::Crazy { name, .. } => format!("{name}, abstract shape"),
        engine::Body::Generative { name, .. } => format!("{name}, generative"),
        engine::Body::DepthCamera => "An Azure Kinect's depth, live".into(),
        engine::Body::Model(name) => format!("{name}, object"),
        engine::Body::File(path) => {
            std::path::Path::new(path).file_name().map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned())
        }
        engine::Body::Text { font, .. } => format!("3D text, {}", font_name(font)),
        engine::Body::Svg { path, .. } => {
            format!(
                "{}, extruded",
                std::path::Path::new(path).file_name().map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned())
            )
        }
    }
}

/// A font as the picker names it: a bundled one by its name, a file by its file name.
fn font_name(font: &str) -> String {
    if engine::FONTS.contains(&font) {
        font.into()
    } else {
        std::path::Path::new(font).file_stem().map_or_else(|| font.into(), |stem| stem.to_string_lossy().into_owned())
    }
}

/// Whether the object's file is gone (red in the list, drawn as nothing).
fn missing(object: &Object) -> bool {
    object.path().is_some_and(|path| !std::path::Path::new(path).exists())
}

/// Every slot that plays object `id`, on every deck as `Show::object_users` counts them: (deck, layer,
/// column), deck None for the deck shown.
fn playing(show: &Show, id: u32) -> Vec<(Option<usize>, usize, usize)> {
    let mut found = Vec::new();
    let mut look = |deck: Option<usize>, lanes: &mut dyn Iterator<Item = &Vec<Option<Clip>>>| {
        for (layer, clips) in lanes.enumerate() {
            for (column, clip) in clips.iter().enumerate() {
                if clip.as_ref().is_some_and(|clip| clip.object == Some(id)) {
                    found.push((deck, layer, column));
                }
            }
        }
    };
    look(None, &mut show.layers.iter().map(|layer| &layer.clips));
    for (index, deck) in show.decks.iter().enumerate().filter(|(index, _)| *index != show.deck) {
        look(Some(index), &mut deck.clips.iter());
    }
    found
}

/// The first picture number of the source list's wells under `output::CLIP_SLOT`, after New's tiles.
const SOURCES: usize = NEW_TILES + engine::SHAPES.len() + engine::BUNDLED.len() + engine::CRAZY.len() + engine::GENERATIVE.len();

/// A child's name as its row says it: a Clip by the animation it plays (the file's name for it),
/// every other by its preset.
fn child_name(child: &engine::Child, clips: &[String]) -> String {
    if child.kind != "Clip" {
        return child.kind.clone();
    }
    let which = child.params.get(2).map_or(0, |param| engine::WHICH.index(param.value));
    clips.get(which).cloned().unwrap_or_else(|| child.kind.clone())
}

/// Turns a placement value (a whole turn over 0..1) by `by` radians, wrapping round.
fn turn(param: &mut engine::Param, by: f32) {
    param.value = (param.value + by / std::f32::consts::TAU).rem_euclid(1.0);
}

/// A drag of the Alone view with Move object on: across turns, up and down tilts, with ⇧ across rolls.
fn drag_object(object: &mut Object, delta: Vec2, roll: bool) {
    object.placement.resize_with(engine::PLACEMENT.len(), || engine::Param::new(0.5));
    if roll {
        turn(&mut object.placement[6], delta.x * 0.01);
    } else {
        turn(&mut object.placement[4], delta.x * 0.01);
        turn(&mut object.placement[5], delta.y * 0.01);
    }
}

/// The copy of `object` the view draws alone: turned by the orbit, at the middle when framed.
fn viewed(object: &Object, three: &Three) -> Object {
    let mut copy = Object { id: VIEWED, ..object.clone() };
    copy.placement.resize_with(engine::PLACEMENT.len(), || engine::Param::new(0.5));
    turn(&mut copy.placement[4], three.orbit[0]);
    turn(&mut copy.placement[5], three.orbit[1]);
    if three.framed {
        copy.placement[1..=3].fill(engine::Param::new(0.5));
    }
    copy
}

impl App {
    /// Reads the sources' files and the show folder's fonts from the disk again once `DISK_EVERY` has passed.
    pub(crate) fn three_look_at_the_disk(&mut self, show: &Show) {
        if self.three.disk.at.is_some_and(|at| at.elapsed() < DISK_EVERY) {
            return;
        }
        let gone: std::collections::HashSet<String> =
            show.objects.iter().filter(|object| missing(object)).filter_map(|object| object.path().map(String::from)).collect();
        // a file back where it was is read again: what was cached of it said it could not be read
        let back: Vec<String> = self.three.disk.gone.difference(&gone).cloned().collect();
        self.three.models.retain(|path, _| !back.contains(path));
        self.three.disk = Disk { at: Some(std::time::Instant::now()), gone, fonts: self.show_fonts() };
    }

    /// The 3D workspace.
    pub fn three_d(&mut self, ui: &mut Ui, show: &mut Show) {
        self.three_look_at_the_disk(show);
        // set again by the right column if it draws this frame (3D Jam's view may not)
        self.three.hovered = None;
        // follow the show: the object picked may have been deleted, undone or loaded away
        self.three_keys(ui, show);
        if !self.three.picked.is_some_and(|id| show.object(id).is_some()) {
            self.three.picked = show.objects.first().map(|object| object.id);
        }
        let picked = self.three.picked.and_then(|id| show.object(id));
        if !self.three.child.is_some_and(|id| picked.is_some_and(|object| object.children.iter().any(|child| child.id == id))) {
            self.three.child = None;
        }
        self.three_jam_follow(show);
        crate::shell::columns(
            self,
            ui,
            show,
            crate::shell::Sides::new("Sources", "Object").left_first(),
            |app, ui, show| app.three_sources(ui, show),
            |app, ui, show| app.three_object(ui, show),
            |app, ui, show| app.three_view(ui, show),
        );
        self.delete_object_modal(ui.ctx(), show);
        self.three_map(show);
        drag_tag(ui, show, &self.three.models);
        // Jam shows no view: its middle tile is the source
        if let Some(object) = self.three.picked.and_then(|id| show.object(id)).filter(|_| !self.three.composition && !self.three.jam.on) {
            let copy = viewed(object, &self.three);
            let mut wanted = self.wanted.borrow_mut();
            wanted.view = Some(Clip::of_object(&copy));
            wanted.view_held = self.three.held.filter(|(id, _)| *id == object.id).map(|(_, phase)| phase);
            wanted.objects.push(copy);
        }
    }

    /// What the model file `object` draws holds, None for anything else or a file that could not
    /// be read. shortcut: a file the tab has not seen (a show opened) is read here, in the control
    /// window's frame, once; read it on a thread if a big one stalls the window.
    fn model(&mut self, object: &Object) -> Option<&engine::ModelInfo> {
        let engine::Body::File(path) = &object.body else { return None };
        self.three.models.entry(path.clone()).or_insert_with(|| engine::model_info(path).ok()).as_ref()
    }

    /// The names of the animations of the model `object` draws (none for anything else).
    pub(crate) fn clip_names(&mut self, object: &Object) -> Vec<String> {
        self.model(object).map_or_else(Vec::new, |info| info.clips.clone())
    }

    /// Clip picture `number` under `output::CLIP_SLOT` of `clip` (with `object`, a copy only the
    /// picture plays) shown at `rect`: it moves or stands still as Settings › 3D thumbnails says,
    /// as the deck's thumbnails do by theirs (`App::picture`), and is asked for only while on screen.
    fn clip_picture(&self, ui: &Ui, number: usize, clip: Clip, object: Option<Object>, rect: Rect) -> Option<(egui::TextureId, Rect)> {
        self.clip_picture_as((self.prefs.thumbnails_3d, false), ui, number, clip, object, rect)
    }

    /// `clip_picture`, moving as `setting` says; with `turns`, one that would stand still takes turns
    /// moving with the others (`output::Wanted::turn_clips`).
    fn clip_picture_as(
        &self,
        (setting, turns): (crate::files::Thumbnails, bool),
        ui: &Ui,
        number: usize,
        clip: Clip,
        object: Option<Object>,
        rect: Rect,
    ) -> Option<(egui::TextureId, Rect)> {
        if ui.is_rect_visible(rect) {
            let live = match setting {
                crate::files::Thumbnails::Live => true,
                crate::files::Thumbnails::Hover => ui.rect_contains_pointer(rect),
                crate::files::Thumbnails::Still => false,
            };
            let mut wanted = self.wanted.borrow_mut();
            wanted.clips.push((number, clip));
            wanted.objects.extend(object);
            match (live, turns) {
                (true, _) => {}
                (false, true) => wanted.turn_clips.push(number),
                (false, false) => wanted.still_clips.push(number),
            }
        }
        self.shown_picture((output::CLIP_SLOT, number))
    }

    /// Do `what` to object `id`: add, rename, duplicate or delete.
    pub(crate) fn three_act(&mut self, show: &mut Show, id: u32, what: &str) {
        let Some(object) = show.object(id) else { return };
        match what {
            "add" => {
                let clip = Clip::of_object(object);
                let layer = self.three.layer.min(show.layers.len().saturating_sub(1));
                if show.layers.is_empty() {
                    return self.say(Err("Add a layer first, in Perform".into()));
                }
                let Some(column) = crate::structure::free_slot(show, layer) else { return };
                show.layers[layer].clips[column] = Some(clip);
                // fired as a hand launch is, on the beat or bar Launch says
                self.fire(crate::clips::Fire::Clip((layer, column)), show, false);
                let name = show.layers[layer].clips[column].as_ref().map_or(String::new(), |clip| clip.title().to_string());
                self.say(Ok(format!("{name} plays on {} › column {}. ⌘Z undoes.", show.layers[layer].name, column + 1)));
            }
            "reveal" => {
                let folder = object.path().and_then(|path| std::path::Path::new(path).parent()).map(std::path::Path::to_path_buf);
                if let Some(folder) = folder
                    && let Err(error) = engine::program::reveal(&folder)
                {
                    self.say(Err(format!("The folder could not be opened: {error}")));
                }
            }
            "rename" => self.renaming = Some((crate::view::Rename::Object(id), object.name.clone())),
            "replace" => {
                let svg = matches!(object.body, engine::Body::Svg { .. });
                let (kind, extensions): (&str, &[&str]) = if svg { ("SVG", &["svg"]) } else { ("3D file", &["glb", "gltf", "obj"]) };
                let Some(path) = rfd::FileDialog::new().add_filter(kind, extensions).pick_file() else { return };
                let text = path.to_string_lossy().into_owned();
                let read = if svg { Ok(engine::ModelInfo::default()) } else { engine::model_info(&text) };
                match read {
                    Ok(info) => {
                        if !svg {
                            self.three.models.insert(text.clone(), Some(info));
                        }
                        if let Some(object) = show.object_mut(id) {
                            object.set_path(&text);
                        }
                        self.say(Ok("Replaced the file. ⌘Z undoes.".into()));
                    }
                    Err(error) => self.say(Err(format!("That file could not be read: {error}"))),
                }
            }
            "duplicate" => {
                self.three.picked = show.duplicate_object(id);
                self.say(Ok("Duplicated: the copy is its own. ⌘Z undoes.".into()));
            }
            "delete" if show.object_users(id) > 0 => self.three.deleting = Some(id),
            "delete" => {
                let name = object.name.clone();
                show.delete_object(id);
                self.say(Ok(format!("Deleted {name}. ⌘Z brings it back.")));
            }
            _ => {}
        }
    }

    /// Start Learn for the first value of the child Map to control… or ⌘M asked for.
    fn three_map(&mut self, show: &Show) {
        let Some(id) = self.three.map.take() else { return };
        let found = show
            .objects
            .iter()
            .enumerate()
            .find_map(|(object, content)| Some((object, content.children.iter().position(|child| child.id == id)?)));
        if let Some((object, child)) = found {
            self.map_to(crate::controls::Target::ObjectValue { object, child: Some(child), param: 0 }, show);
        }
    }

    /// A mapped Dice (`Target::ObjectDice`): the row's Dice button, by place. A row the show lacks,
    /// or a Clip row (no Dice), does nothing.
    pub(crate) fn three_dice(&mut self, object: usize, row: usize, show: &mut Show) {
        let kept: Vec<usize> = self
            .mappings
            .iter()
            .filter_map(|mapping| match mapping.target {
                crate::controls::Target::ObjectValue { object: at, child: Some(child), param } if (at, child) == (object, row) => {
                    Some(param)
                }
                _ => None,
            })
            .collect();
        if let Some(child) =
            show.objects.get_mut(object).and_then(|object| object.children.get_mut(row)).filter(|child| child.kind != "Clip")
        {
            tree::dice(child, &kept, &mut self.rng);
        }
    }

    /// ⌘D: the tree's picked row, else the picked source.
    pub(crate) fn three_duplicate(&mut self, show: &mut Show) {
        match (self.three.child, self.three.picked) {
            (Some(child), Some(picked)) => {
                if let Some(object) = show.object_mut(picked) {
                    self.tree_act(object, tree::Act::Duplicate(child));
                }
            }
            (None, Some(picked)) => self.three_act(show, picked, "duplicate"),
            _ => {}
        }
    }

    /// Asks before deleting an object clips play: they are emptied with it.
    fn delete_object_modal(&mut self, ctx: &egui::Context, show: &mut Show) {
        let Some(id) = self.three.deleting.filter(|id| show.object(*id).is_some()) else {
            self.three.deleting = None;
            return;
        };
        let (name, users) = (show.object(id).map_or(String::new(), |object| object.name.clone()), show.object_users(id));
        let mut footer = crate::dialog::Footer::new();
        footer.cancel("Cancel").danger("Delete", true);
        let shown = crate::dialog::Dialog::modal("delete 3d source", "Delete 3D source", &self.lit).show(ctx, footer, |ui| {
            let clips = if users == 1 { "the 1 clip that plays it".to_string() } else { format!("the {users} clips that play it") };
            let undo = crate::keys::os("⌘Z brings the source and its clips back.");
            crate::dialog::says(ui, &format!("Deleting {name} empties {clips}"), &undo);
        });
        let answer = if shown.cancelled { Some(false) } else { shown.picked };
        if let Some(delete) = answer {
            self.three.deleting = None;
            if delete {
                let emptied = show.delete_object(id);
                self.say(Ok(format!("Deleted {name} and emptied {emptied} clip(s). ⌘Z brings them back.")));
            }
        }
    }

    /// The right column (board B): the tree, the picked row's values, Placement (always: the
    /// object itself) and what of it is shown in Perform.
    fn three_object(&mut self, ui: &mut Ui, show: &mut Show) {
        self.three.hovered = None;
        let place = self.three.picked.and_then(|id| show.objects.iter().position(|object| object.id == id)).unwrap_or(0);
        let Some(id) = self.three.picked.filter(|id| show.object(*id).is_some()) else {
            strip(ui, "Object", "none picked");
            egui::Frame::new().inner_margin(10).show(ui, |ui| note(ui, "Pick a 3D source in the list."));
            return;
        };
        egui::ScrollArea::vertical().id_salt("3d object").show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let object = show.object_mut(id).expect("looked up above");
            self.three_tree(ui, object, place);
            self.three_values(ui, object, place);
            self.three_shown(ui, object);
            // Map mode's spots, inside the scroll area so they scroll and clip with what they cover;
            // taken, since the mapper of spots needs the whole App
            for (rect, target) in std::mem::take(&mut self.three.spots) {
                self.map_spot(ui, rect, target, show);
            }
        });
    }
}

/// Each object's id and its children's ids, in order: what a mapping's place is read against.
fn layout(show: &Show) -> Vec<(u32, Vec<u32>)> {
    show.objects.iter().map(|object| (object.id, object.children.iter().map(|child| child.id).collect())).collect()
}

impl App {
    /// At the end of a frame: mappings of 3D values follow their objects and children by id through
    /// whatever moved them this frame (a reorder, a delete, a duplicate, undo, the Agent). One whose
    /// object or child is gone is parked by its id and comes back when it does (undo). A show that
    /// shares no object with the one before (Open, New) moves nothing: mapping files are positional.
    pub(crate) fn follow_objects(&mut self, before: &Show, show: &Show) {
        use crate::controls::{Owner, Parked};
        if std::mem::take(&mut self.three.loaded) {
            return;
        }
        let (old, now) = (layout(before), layout(show));
        let waiting = self.parked.iter().any(|parked| matches!(parked.owner, Owner::Object(_) | Owner::Child(_)));
        if old == now && !waiting {
            return;
        }
        // an answer that replaced every object shares none: nothing to follow by
        let shared = old.iter().any(|(id, _)| now.iter().any(|(other, _)| other == id));
        let place_of_object = |id: u32| now.iter().position(|(other, _)| *other == id);
        let place_of_child = |id: u32| {
            now.iter().enumerate().find_map(|(object, (_, children))| Some((object, children.iter().position(|child| *child == id)?)))
        };
        if old != now && (shared || now.is_empty()) {
            let rows = self.mappings.len();
            let mut kept = Vec::with_capacity(rows);
            for (row, mut mapping) in std::mem::take(&mut self.mappings).into_iter().enumerate() {
                let Some((object, child)) = mapping.target.object_place() else {
                    kept.push(mapping);
                    continue;
                };
                let Some((id, children)) = old.get(object) else {
                    kept.push(mapping);
                    continue;
                };
                let owner = match child {
                    None => Owner::Object(*id),
                    Some(child) => match children.get(child) {
                        Some(child) => Owner::Child(*child),
                        None => {
                            kept.push(mapping);
                            continue;
                        }
                    },
                };
                let found = match owner {
                    Owner::Object(id) => place_of_object(id).map(|object| (object, None)),
                    Owner::Child(id) => place_of_child(id).map(|(object, child)| (object, Some(child))),
                    _ => None,
                };
                match found {
                    Some((object, child)) => {
                        mapping.target = mapping.target.at_object(object, child);
                        kept.push(mapping);
                    }
                    None => self.parked.push(Parked { row, mapping, owner }),
                }
            }
            if kept.len() != rows {
                // they are row numbers
                (self.learning, self.conflict, self.mapping_picked) = (None, None, None);
            }
            self.mappings = kept;
        }
        // parked ones whose object or child is back go back to their rows
        self.return_parked_to(|parked| {
            let (object, child) = match parked.owner {
                Owner::Object(id) => (place_of_object(id)?, None),
                Owner::Child(id) => place_of_child(id).map(|(object, child)| (object, Some(child)))?,
                // `return_parked` brings these back
                _ => return None,
            };
            Some(parked.mapping.target.at_object(object, child))
        });
    }
}

/// What the Placement values do, for the Info View.
const PLACEMENT_ABOUT: &str = "Where the object stands in front of the camera: *Size*, *X* and *Y* across the picture, *Depth* towards \
    the audience, *Turn*, *Tilt* and *Roll* aim it.";

#[cfg(test)]
mod tests;
