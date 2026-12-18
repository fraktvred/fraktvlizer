//! Your folders: the browser's Yours tab, folders the user makes and nests to any depth, holding
//! looks, media files, sources and effects (user, 2026-12-18: after months of collecting, one
//! Favourites folder grouped by main effect is too hard to find things in). In `folders.json` in
//! the settings folder, across shows, beside the favourites.
//!
//! A look is filed as a frozen copy of its clip, never by its place in `favourites.json`: that list
//! shifts as looks are unfavourited, and Jam's taste reads it, so filing never takes a favourite out.
//! A folder names its parent by id, so moving one is a change of one field.
use eframe::egui::{self, Color32, Pos2, Rect, Ui, Vec2};
use engine::{Clip, Show};
use serde::{Deserialize, Serialize};

use crate::App;
use crate::icons::Icon;
use crate::info::{self, Hint, Info};
use crate::menu;
use crate::style::*;
use crate::view::{Drag, IN_FOLDER, Rename, browser_row};

pub const FILE: &str = "folders.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Folder {
    pub id: u64,
    pub name: String,
    /// The folder it sits in; None at the top of the Yours tab.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<u64>,
    /// Shown as a button above the tree, which opens it wherever it is nested.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
    /// In the order they were filed.
    #[serde(default)]
    pub items: Vec<Filed>,
}

/// A thing in a folder, under a name of its own once renamed. Flattened, so a file written before
/// things could be renamed (bare `{"Look": …}`) reads as they were.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Filed {
    #[serde(flatten)]
    pub item: Item,
    /// The name the user gave it here; None shows its own. A media file on the disk keeps its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl From<Item> for Filed {
    fn from(item: Item) -> Self {
        Filed { item, name: None }
    }
}

impl Filed {
    /// Its row's name: the user's own, else its own.
    pub fn title(&self) -> String {
        self.name.clone().unwrap_or_else(|| self.item.name())
    }

    /// What dragging it out carries; a renamed look plays under its new name.
    fn drag(&self) -> Option<Drag> {
        match (&self.item, &self.name) {
            (Item::Look(clip), Some(name)) => Some(Drag::Look(Box::new(Clip { name: Some(name.clone()), ..(**clip).clone() }))),
            (item, _) => item.drag(),
        }
    }
}

/// What a folder holds. Sources, effects and media by the names their drags carry, so a filed one
/// drags out as it would from its own tab.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Item {
    /// A whole look; its `name` is the name it was filed under.
    Look(Box<Clip>),
    /// A media file, by its whole path.
    Media(String),
    /// A built-in source, by name (`clips::source_name`).
    Source(String),
    /// A built-in effect by name, or an FFGL effect by `ffgl::kind`.
    Effect(String),
}

impl Item {
    pub fn name(&self) -> String {
        match self {
            Item::Look(clip) => clip.title().into_owned(),
            Item::Media(path) => std::path::Path::new(path).file_name().map_or(path.clone(), |name| name.to_string_lossy().into_owned()),
            Item::Source(name) => name.clone(),
            Item::Effect(kind) => crate::plugins::shown(kind).to_string(),
        }
    }

    /// The tag at its row's right.
    fn kind(&self) -> &'static str {
        match self {
            Item::Look(_) => "look",
            Item::Media(_) => "media",
            Item::Source(_) => "source",
            Item::Effect(_) => "effect",
        }
    }

    /// What dragging it out of its folder carries: what dragging it from its own tab would.
    fn drag(&self) -> Option<Drag> {
        Some(match self {
            Item::Look(clip) => Drag::Look(clip.clone()),
            Item::Media(path) => Drag::Media(path.clone()),
            Item::Source(name) => Drag::Source(crate::view::source_indices(&[name.as_str()]).next()?),
            Item::Effect(kind) => Drag::Effect(kind.clone()),
        })
    }
}

/// The folders under `parent`, by name.
pub fn children(of: &[Folder], parent: Option<u64>) -> Vec<&Folder> {
    let mut found: Vec<&Folder> = of.iter().filter(|folder| folder.parent == parent).collect();
    found.sort_by_cached_key(|folder| folder.name.to_lowercase());
    found
}

/// Whether `inner` is `outer` or lies somewhere inside it.
pub fn within(of: &[Folder], inner: u64, outer: u64) -> bool {
    let mut at = Some(inner);
    // a mended list has no loops, but a bound keeps a bad one from hanging the window
    for _ in 0..=of.len() {
        match at {
            Some(id) if id == outer => return true,
            Some(id) => at = of.iter().find(|folder| folder.id == id).and_then(|folder| folder.parent),
            None => return false,
        }
    }
    false
}

/// Its path from the top, "Techno nights / Peak".
pub fn path(of: &[Folder], id: u64) -> String {
    let mut names = Vec::new();
    let mut at = Some(id);
    while let Some(folder) = at.and_then(|id| of.iter().find(|folder| folder.id == id)) {
        if names.len() > of.len() {
            break;
        }
        names.push(folder.name.as_str());
        at = folder.parent;
    }
    names.reverse();
    names.join(" / ")
}

/// How many things it and the folders inside it hold.
pub fn count(of: &[Folder], id: u64) -> usize {
    of.iter().filter(|folder| within(of, folder.id, id)).map(|folder| folder.items.len()).sum()
}

/// A file read in, made whole: ids made unique, a parent that is gone or that loops back sends
/// its folder to the top. Idempotent.
pub fn mend(of: &mut [Folder]) {
    let mut seen = std::collections::BTreeSet::new();
    let mut next = of.iter().map(|folder| folder.id).max().unwrap_or(0) + 1;
    for folder in of.iter_mut() {
        if !seen.insert(folder.id) {
            folder.id = next;
            seen.insert(next);
            next += 1;
        }
    }
    for at in 0..of.len() {
        let parent = of[at].parent;
        let lost = parent.is_some_and(|parent| !seen.contains(&parent) || within(of, parent, of[at].id));
        if lost {
            of[at].parent = None;
        }
    }
}

/// A new folder named `name` in `parent`; its id.
pub fn add(of: &mut Vec<Folder>, name: &str, parent: Option<u64>) -> u64 {
    let id = of.iter().map(|folder| folder.id).max().unwrap_or(0) + 1;
    of.push(Folder { id, name: name.into(), parent, pinned: false, items: Vec::new() });
    id
}

/// Put `item` in folder `id`, unless it holds it already. Whether it went in.
pub fn file(of: &mut [Folder], id: u64, filed: impl Into<Filed>) -> bool {
    let filed = filed.into();
    let Some(folder) = of.iter_mut().find(|folder| folder.id == id) else { return false };
    if folder.items.iter().any(|held| held.item == filed.item) {
        return false;
    }
    folder.items.push(filed);
    true
}

/// Move folder `id` into `parent` (None: the top). Refused into itself or one inside it.
pub fn nest(of: &mut [Folder], id: u64, parent: Option<u64>) -> bool {
    if parent.is_some_and(|parent| within(of, parent, id)) {
        return false;
    }
    let Some(folder) = of.iter_mut().find(|folder| folder.id == id) else { return false };
    folder.parent = parent;
    true
}

/// Delete folder `id`; what it held, folders and things, moves up into its parent, so nothing
/// filed is lost with it.
pub fn delete(of: &mut Vec<Folder>, id: u64) {
    let Some(at) = of.iter().position(|folder| folder.id == id) else { return };
    let gone = of.remove(at);
    for folder in of.iter_mut().filter(|folder| folder.parent == Some(id)) {
        folder.parent = gone.parent;
    }
    if let Some(parent) = gone.parent {
        for item in gone.items {
            file(of, parent, item);
        }
    }
}

/// What a row or a menu of the Yours tab asked for, done after the rows are drawn.
enum Act {
    Fold(u64),
    New(Option<u64>),
    Rename(u64),
    Pin(u64),
    /// Folder into a folder, or to the top.
    Nest(u64, Option<u64>),
    Delete(u64),
    /// What was dropped on folder `.0`, and whether ⌥ was held.
    Drop(u64, Drag, bool),
    /// Item `.1` of folder `.0` into folder `.2`.
    MoveItem(u64, usize, u64),
    /// Item `.1` of folder `.0`, to be named.
    RenameItem(u64, usize),
    Remove(u64, usize),
}

impl App {
    fn save_folders(&mut self) {
        let Some(file) = self.settings.as_ref().map(|dir| dir.join(FILE)) else {
            return self.say(Err("Your folders hold for this session only: there is no settings folder".into()));
        };
        let folders = self.folders.clone();
        self.writer.write(file, move || serde_json::to_string_pretty(&folders));
    }

    /// Which filed media files are gone, looked for at most once a second: the tab draws every
    /// frame, and a slow stick or network drive would stall the window (as `media_listed`).
    fn look_for_missing_media(&mut self) {
        if self.folders_missing.0.is_some_and(|at| at.elapsed().as_secs_f32() < 1.0) {
            return;
        }
        let gone = (self.folders.iter().flat_map(|folder| &folder.items))
            .filter_map(|filed| match &filed.item {
                Item::Media(path) if !std::path::Path::new(path).exists() => Some(path.clone()),
                _ => None,
            })
            .collect();
        self.folders_missing = (Some(std::time::Instant::now()), gone);
    }

    /// The Yours tab: the pinned folders, the Favourites folder, then your folders.
    pub(crate) fn browser_yours(&mut self, ui: &mut Ui, show: &mut Show) {
        self.look_for_missing_media();
        let mut act = None;
        let pinned: Vec<(u64, String)> =
            self.folders.iter().filter(|folder| folder.pinned).map(|folder| (folder.id, folder.name.clone())).collect();
        if !pinned.is_empty() {
            egui::Frame::new().inner_margin(egui::Margin { left: 8, right: 8, top: 6, bottom: 6 }).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (id, name) in &pinned {
                        let response = crate::widgets::Button::new(name).show(ui);
                        let response = response.hint_with(ui, || {
                            Info::new(info::literal(&path(&self.folders, *id)), "A pinned folder.").key("Click", "Open it in the tree")
                        });
                        if response.clicked() {
                            self.folder_reveal = Some(*id);
                        }
                    }
                });
            });
        }
        if let Some(id) = self.folder_reveal {
            // open it and every folder it sits in
            let mut at = Some(id);
            while let Some(folder) = at.and_then(|id| self.folders.iter().find(|folder| folder.id == id)) {
                self.folders_open.insert(folder.id);
                at = folder.parent;
            }
        }
        self.browser_favourites(ui, show, None);
        let frame = ui.ctx().cumulative_frame_nr();
        if let Some((unfold, at)) = self.browser_fold_all
            && at == frame
        {
            if unfold {
                self.folders_open.extend(self.folders.iter().map(|folder| folder.id));
            } else {
                self.folders_open.clear();
            }
        }
        for folder in children(&self.folders, None).into_iter().map(|folder| folder.id).collect::<Vec<_>>() {
            self.folder_rows(ui, folder, 0, &mut act);
        }
        let response = browser_row(ui, 0.0, "New folder", Color32::TRANSPARENT, false, "", MUTE);
        Icon::Plus.paint(
            ui.painter(),
            Rect::from_center_size(Pos2::new(response.rect.left() + 19.0, response.rect.center().y), Vec2::splat(8.0)),
            MUTE,
        );
        if response
            .hint_with(ui, || Info::new("New folder", "A folder of your own, at the top of this tab.").key("Click", "Make and name it"))
            .clicked()
        {
            act = Some(Act::New(None));
        }
        self.folder_act(act, show);
    }

    /// Folder `id`'s heading and, while open, the folders and things inside it.
    fn folder_rows(&mut self, ui: &mut Ui, id: u64, depth: usize, act: &mut Option<Act>) {
        let Some(folder) = self.folders.iter().find(|folder| folder.id == id) else { return };
        let (name, pinned, parent) = (folder.name.clone(), folder.pinned, folder.parent);
        let open = self.folders_open.contains(&id);
        let indent = IN_FOLDER * depth as f32;
        let response = if self.renaming.as_ref().is_some_and(|(what, _)| *what == Rename::Folder(id)) {
            let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), egui::Sense::hover());
            // where the name starts, less the field's padding: a heading's at 24, a row's at 36
            let left = if depth == 0 { 21.0 } else { 33.0 + indent };
            let field = Rect::from_min_max(
                Pos2::new(rect.left() + left, rect.center().y - 8.0),
                Pos2::new(rect.right() - 8.0, rect.center().y + 8.0),
            );
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field));
            self.rename_field(&mut child, field.width());
            response
        } else if depth == 0 {
            // a folder at the top is a heading, as Favourites is, so the two read as one level
            crate::widgets::folder(ui, &name, count(&self.folders, id), open).interact(egui::Sense::drag())
        } else {
            let response = browser_row(ui, indent, &name, Color32::TRANSPARENT, false, &count(&self.folders, id).to_string(), DIM);
            let (icon, size) = if open { (Icon::Down, Vec2::new(8.0, 5.0)) } else { (Icon::Right, Vec2::new(5.0, 8.0)) };
            icon.paint(
                ui.painter(),
                Rect::from_center_size(Pos2::new(response.rect.left() + 19.0 + indent, response.rect.center().y), size),
                MUTE,
            );
            response
        };
        if self.folder_reveal == Some(id) {
            response.scroll_to_me(Some(egui::Align::TOP));
            self.folder_reveal = None;
        }
        // something that can be filed held over it: the drop tint, as a slot takes a drop
        if response.dnd_hover_payload::<Drag>().is_some_and(|drag| fileable(&drag)) {
            ui.painter().rect_filled(response.rect, 0.0, focus_band());
            crate::view::dashed(ui, response.rect.shrink(1.0));
        }
        if let Some(drag) = response.dnd_release_payload::<Drag>() {
            *act = Some(Act::Drop(id, (*drag).clone(), ui.input(|input| input.modifiers.alt)));
        }
        response.dnd_set_drag_payload(Drag::Folder(id));
        menu::context(&response, |ui| {
            if menu::item(ui, "New subfolder", "", "A folder inside this one.") {
                *act = Some(Act::New(Some(id)));
            }
            if menu::item(ui, "Rename", "", "Names the folder.") {
                *act = Some(Act::Rename(id));
            }
            let (label, body) = if pinned {
                ("Unpin", "Takes its button off the top of the tab.")
            } else {
                ("Pin", "A button for it at the top of the tab opens it wherever it is.")
            };
            if menu::item(ui, label, "", body) {
                *act = Some(Act::Pin(id));
            }
            menu::submenu(ui, "Move to", "Puts the folder, with all it holds, in another one.", |ui| {
                if parent.is_some() && menu::item(ui, "Top", "", "The top of the Yours tab.") {
                    *act = Some(Act::Nest(id, None));
                }
                for (other, at) in self.move_targets(Some(id)) {
                    if Some(other) != parent && menu::item(ui, &at, "", "Puts the folder in this one.") {
                        *act = Some(Act::Nest(id, Some(other)));
                    }
                }
            });
            menu::separator(ui);
            if menu::danger(ui, "Delete folder", "", "Its folders and things move up a level; at the top, it must hold no things.") {
                *act = Some(Act::Delete(id));
            }
        });
        let response = response.hint_with(ui, || {
            Info::new(
                info::literal(&name),
                "A folder of yours; looks, media, sources, effects and folders dragged onto it are filed in it.",
            )
            .key("Click", "Fold or unfold")
            .key("Drag", "Move into another folder")
            .key("Right-click", "Menu")
        });
        if response.clicked() {
            *act = Some(Act::Fold(id));
        }
        if !open {
            return;
        }
        for child in children(&self.folders, Some(id)).into_iter().map(|folder| folder.id).collect::<Vec<_>>() {
            self.folder_rows(ui, child, depth + 1, act);
        }
        let Some(folder) = self.folders.iter().find(|folder| folder.id == id) else { return };
        let items = folder.items.clone();
        for (at, item) in items.iter().enumerate() {
            self.folder_item_row(ui, id, at, item, indent + IN_FOLDER, act);
        }
    }

    fn folder_item_row(&mut self, ui: &mut Ui, folder: u64, at: usize, filed: &Filed, indent: f32, act: &mut Option<Act>) {
        if self.renaming.as_ref().is_some_and(|(what, _)| *what == Rename::FolderItem(folder, at)) {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), egui::Sense::hover());
            let field = Rect::from_min_max(
                Pos2::new(rect.left() + 33.0 + indent, rect.center().y - 8.0),
                Pos2::new(rect.right() - 8.0, rect.center().y + 8.0),
            );
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field));
            return self.rename_field(&mut child, field.width());
        }
        let item = &filed.item;
        let (swatch, colour, side) = match item {
            Item::Look(clip) => (crate::favourites::swatch(clip), DIM, item.kind()),
            Item::Media(path) if self.folders_missing.1.contains(path) => (RED, RED, "missing"),
            Item::Media(_) => (FAINT, DIM, item.kind()),
            Item::Source(_) => (GEN.gamma_multiply(0.8), DIM, item.kind()),
            Item::Effect(_) => (FX.gamma_multiply(0.8), DIM, item.kind()),
        };
        let name = filed.title();
        let response = browser_row(ui, indent, &name, swatch, false, side, colour);
        if let Some(drag) = filed.drag() {
            response.dnd_set_drag_payload(drag);
        }
        if response.drag_started() {
            self.folder_dragged = Some((folder, at));
        }
        menu::context(&response, |ui| {
            if menu::item(
                ui,
                "Rename",
                "",
                "Names it in this folder; an empty name brings back its own. A file on the disk keeps its name.",
            ) {
                *act = Some(Act::RenameItem(folder, at));
            }
            menu::submenu(ui, "Move to", "Files it in another folder instead.", |ui| {
                for (other, at_path) in self.move_targets(None) {
                    if other != folder && menu::item(ui, &at_path, "", "Files it in this folder instead.") {
                        *act = Some(Act::MoveItem(folder, at, other));
                    }
                }
            });
            menu::separator(ui);
            if menu::danger(ui, "Remove from folder", "", "Takes it out of this folder; a favourite stays one, a file stays on the disk.") {
                *act = Some(Act::Remove(folder, at));
            }
        });
        response.hint_with(ui, || {
            // a renamed thing says what it is under its folder's path
            let at = match &filed.name {
                Some(_) => format!("{} in {}", item.name(), path(&self.folders, folder)),
                None => path(&self.folders, folder),
            };
            let info =
                Info::new(info::literal(&name), info::literal(&at)).key("Drag", "Place, or file elsewhere").key("Right-click", "Menu");
            match item {
                Item::Look(clip) => Info { look: Some((**clip).clone()), ..info },
                _ => info,
            }
        });
    }

    /// Every folder by its path, for a Move to menu; leaving out `moving` and the folders inside it.
    fn move_targets(&self, moving: Option<u64>) -> Vec<(u64, String)> {
        let mut targets: Vec<(u64, String)> = (self.folders.iter())
            .filter(|folder| moving.is_none_or(|moving| !within(&self.folders, folder.id, moving)))
            .map(|folder| (folder.id, path(&self.folders, folder.id)))
            .collect();
        targets.sort_by_cached_key(|(_, at)| at.to_lowercase());
        targets
    }

    fn folder_act(&mut self, act: Option<Act>, show: &Show) {
        let Some(act) = act else { return };
        match act {
            Act::Fold(id) => {
                if !self.folders_open.remove(&id) {
                    self.folders_open.insert(id);
                }
                return;
            }
            Act::New(parent) => {
                let id = add(&mut self.folders, "New folder", parent);
                self.folders_open.extend(parent);
                self.renaming = Some((Rename::Folder(id), "New folder".into()));
            }
            Act::Rename(id) => {
                if let Some(folder) = self.folders.iter().find(|folder| folder.id == id) {
                    self.renaming = Some((Rename::Folder(id), folder.name.clone()));
                }
                return;
            }
            Act::Pin(id) => {
                if let Some(folder) = self.folders.iter_mut().find(|folder| folder.id == id) {
                    folder.pinned = !folder.pinned;
                }
            }
            Act::Nest(id, parent) => {
                if !nest(&mut self.folders, id, parent) {
                    return self.refuse("A folder can't go inside itself");
                }
                self.folders_open.extend(parent);
            }
            Act::Delete(id) => {
                // at the top there is no folder to hand its things to, and nothing here undoes
                if let Some(folder) =
                    self.folders.iter().find(|folder| folder.id == id && folder.parent.is_none() && !folder.items.is_empty())
                {
                    let held = format!("{} holds {} things: move or remove them first", folder.name, folder.items.len());
                    return self.refuse(&held);
                }
                delete(&mut self.folders, id);
            }
            Act::Drop(id, drag, alt) => return self.file_dropped(id, drag, alt, show),
            Act::MoveItem(from, at, to) => {
                let Some(item) = self
                    .folders
                    .iter_mut()
                    .find(|folder| folder.id == from)
                    .filter(|folder| at < folder.items.len())
                    .map(|folder| folder.items.remove(at))
                else {
                    return;
                };
                file(&mut self.folders, to, item);
            }
            Act::RenameItem(id, at) => {
                let filed = self.folders.iter().find(|folder| folder.id == id).and_then(|folder| folder.items.get(at));
                if let Some(filed) = filed {
                    self.renaming = Some((Rename::FolderItem(id, at), filed.title()));
                }
                return;
            }
            Act::Remove(id, at) => {
                if let Some(folder) = self.folders.iter_mut().find(|folder| folder.id == id).filter(|folder| at < folder.items.len()) {
                    folder.items.remove(at);
                }
            }
        }
        self.save_folders();
    }

    /// Something dropped on folder `id`: a folder nests, a row of this tab moves (⌥ keeps it where
    /// it was too), anything else from the browser or the deck is filed as well.
    fn file_dropped(&mut self, id: u64, drag: Drag, alt: bool, show: &Show) {
        let item = match drag {
            Drag::Folder(moved) if moved == id => return,
            Drag::Folder(moved) => {
                if !nest(&mut self.folders, moved, Some(id)) {
                    return self.refuse("A folder can't go inside itself");
                }
                self.folders_open.insert(id);
                return self.save_folders();
            }
            Drag::Favourite(index) => match self.favourites.get(index) {
                Some(favourite) => Item::Look(Box::new(Clip { name: favourite.name.clone(), ..favourite.clip.clone() })),
                None => return,
            },
            Drag::Look(clip) => Item::Look(clip),
            Drag::Clip(at) => match crate::clips::clip(show, at) {
                // a 3D source lives in its show only, and folders last across shows
                Some(clip) if clip.object.is_some() => return self.refuse("A 3D look can't be filed: its source lives in this show only"),
                Some(clip) => Item::Look(Box::new(clip.clone())),
                None => return,
            },
            Drag::Media(path) => Item::Media(path),
            Drag::Source(index) => Item::Source(crate::view::source_name(index).to_string()),
            Drag::Effect(kind) => Item::Effect(kind),
            _ => return self.refuse("Only looks, media, sources, effects and folders go in a folder"),
        };
        let moved = self.folder_dragged.take().filter(|_| !alt);
        if let Some((from, at)) = moved.filter(|(from, _)| *from != id) {
            // the row dragged out of another folder leaves it, unless it is not the one that came
            let came = self
                .folders
                .iter_mut()
                .find(|folder| folder.id == from)
                .filter(|folder| folder.items.get(at).is_some_and(|filed| filed.item == item));
            // it moves with the name it was given there
            if let Some(filed) = came.map(|folder| folder.items.remove(at)) {
                let name = filed.title();
                if file(&mut self.folders, id, filed) {
                    self.say(Ok(format!("Filed {name} in {}", path(&self.folders, id))));
                }
                return self.save_folders();
            }
        }
        let name = item.name();
        if file(&mut self.folders, id, item) {
            self.say(Ok(format!("Filed {name} in {}", path(&self.folders, id))));
        }
        self.save_folders();
    }

    /// Put a finished rename of folder `id`; an empty name keeps the one it had.
    pub(crate) fn rename_folder(&mut self, id: u64, text: String) {
        let Some(folder) = self.folders.iter_mut().find(|folder| folder.id == id) else { return };
        if !text.is_empty() {
            folder.name = text;
        }
        self.save_folders();
    }

    /// Put a finished rename of thing `at` in folder `id`; an empty name, or its own, takes the name off.
    pub(crate) fn rename_filed(&mut self, id: u64, at: usize, text: String) {
        let Some(filed) = self.folders.iter_mut().find(|folder| folder.id == id).and_then(|folder| folder.items.get_mut(at)) else {
            return;
        };
        filed.name = (!text.is_empty() && text != filed.item.name()).then_some(text);
        self.save_folders();
    }

    /// Your folders' things whose name, or the path of the folder they are in, has every word of
    /// `query`: (folder, item) pairs, for a search.
    pub(crate) fn folder_items_found(&self, query: &str) -> Vec<(u64, usize)> {
        let mut found = Vec::new();
        for folder in &self.folders {
            let at = path(&self.folders, folder.id);
            for (index, item) in folder.items.iter().enumerate() {
                // by the name it was given and its own, so a renamed file is still found by its file name
                if crate::widgets::fuzzy(query, &format!("{} {}", item.title(), item.item.name()), &at) {
                    found.push((folder.id, index));
                }
            }
        }
        found
    }

    /// A search's Yours rows: each found thing with the folder it is in.
    pub(crate) fn browser_yours_found(&mut self, ui: &mut Ui, show: &Show, found: &[(u64, usize)]) {
        if found.is_empty() {
            return;
        }
        crate::view::kind_heading(ui, "Yours", found.len());
        self.look_for_missing_media();
        let mut act = None;
        for &(folder, at) in found {
            let Some(item) = self.folders.iter().find(|of| of.id == folder).and_then(|of| of.items.get(at)).cloned() else { continue };
            self.folder_item_row(ui, folder, at, &item, IN_FOLDER, &mut act);
        }
        self.folder_act(act, show);
    }
}

/// Whether `drag` can be filed in a folder.
pub(crate) fn fileable(drag: &Drag) -> bool {
    matches!(
        drag,
        Drag::Folder(_) | Drag::Favourite(_) | Drag::Look(_) | Drag::Clip(_) | Drag::Media(_) | Drag::Source(_) | Drag::Effect(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(id: u64, parent: Option<u64>) -> Folder {
        Folder { id, name: format!("F{id}"), parent, pinned: false, items: Vec::new() }
    }

    #[test]
    fn a_folder_never_goes_inside_itself() {
        let mut of = vec![folder(1, None), folder(2, Some(1)), folder(3, Some(2))];
        assert!(!nest(&mut of, 1, Some(3)), "into a folder inside it");
        assert!(!nest(&mut of, 2, Some(2)), "into itself");
        assert!(nest(&mut of, 3, None) && of[2].parent.is_none());
        assert!(nest(&mut of, 1, Some(3)) && path(&of, 2) == "F3 / F1 / F2");
    }

    #[test]
    fn mending_fixes_lost_parents_loops_and_twin_ids_and_changes_nothing_after() {
        let mut of = vec![folder(1, Some(9)), folder(2, Some(3)), folder(3, Some(2)), folder(1, None)];
        mend(&mut of);
        assert_eq!(of[0].parent, None, "its parent is gone");
        let ids: std::collections::BTreeSet<u64> = of.iter().map(|folder| folder.id).collect();
        assert_eq!(ids.len(), 4, "twin ids made unique");
        assert!(of.iter().all(|folder| folder.parent.is_none_or(|parent| !within(&of, parent, folder.id))), "no loops: {of:?}");
        let once = of.clone();
        mend(&mut of);
        assert_eq!(of, once);
    }

    #[test]
    fn deleting_a_folder_moves_what_it_held_up_a_level() {
        let mut of = vec![folder(1, None), folder(2, Some(1)), folder(3, Some(2))];
        let renamed = Filed { item: Item::Media("/a.mov".into()), name: Some("Fog".into()) };
        assert!(file(&mut of, 2, renamed.clone()));
        assert!(!file(&mut of, 2, Item::Media("/a.mov".into())), "filed once, whatever its name");
        assert!(file(&mut of, 1, Item::Effect("Mirror".into())));
        assert_eq!(count(&of, 1), 2);
        delete(&mut of, 2);
        assert_eq!(of.iter().find(|folder| folder.id == 3).unwrap().parent, Some(1));
        assert_eq!(of[0].items, [Item::Effect("Mirror".into()).into(), renamed], "with the name it was given");
    }

    #[test]
    fn folders_read_back_as_written_and_as_written_before_things_had_names() {
        let mut of = vec![folder(1, None)];
        of[0].pinned = true;
        file(&mut of, 1, Item::Look(Box::new(Clip::new("Plasma"))));
        file(&mut of, 1, Filed { item: Item::Source("Tunnel".into()), name: Some("Deep".into()) });
        let back: Vec<Folder> = serde_json::from_str(&serde_json::to_string(&of).unwrap()).unwrap();
        assert_eq!(back, of);
        let before: Vec<Folder> = serde_json::from_str(r#"[{"id":1,"name":"F1","items":[{"Media":"/a.mov"}]}]"#).unwrap();
        assert_eq!(before[0].items, [Item::Media("/a.mov".into()).into()]);
    }
}
