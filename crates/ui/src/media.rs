//! The Media manager (⇧⌘M, File menu, status bar; Panels board): every file the show uses, with
//! the clips using it and its size; Missing and Unused filters; Relink…, Search folder… and Collect
//! into show folder.
use crate::App;
use crate::info::Hint;
use crate::style::*;
use crate::widgets::{Button, segmented};
use eframe::egui::{self, Align2, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use engine::Show;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// One file of the show.
#[derive(Clone, Debug, PartialEq)]
pub struct Media {
    pub path: String,
    /// "Base › column 6" for each clip that plays it; empty for an unused file.
    pub users: Vec<String>,
    pub size: Option<u64>,
    pub missing: bool,
}

/// A listing read from the disk: when, for which files the show named then, and the list.
pub type Listed = (std::time::Instant, Vec<String>, Vec<Media>);

/// The folder the show's own media are collected into.
pub fn media_dir(show_path: &Path) -> PathBuf {
    show_path.parent().unwrap_or(Path::new(".")).join("media")
}

/// Every file the show uses, then the files added to it (`Show::media`) and those in its media
/// folder that no clip uses.
pub fn media(show: &Show, show_path: &Path) -> Vec<Media> {
    let used = used(show);
    let mut all: Vec<Media> = used
        .into_iter()
        .map(|(path, users)| {
            let size = std::fs::metadata(&path).ok().map(|meta| meta.len());
            Media { missing: size.is_none(), path, users, size }
        })
        .collect();
    for path in &show.media {
        if !all.iter().any(|media| &media.path == path) {
            let size = std::fs::metadata(path).ok().map(|meta| meta.len());
            all.push(Media { missing: size.is_none(), path: path.clone(), users: Vec::new(), size });
        }
    }
    if let Ok(entries) = std::fs::read_dir(media_dir(show_path)) {
        for entry in entries.flatten().filter(|entry| entry.path().is_file()) {
            let path = entry.path().to_string_lossy().into_owned();
            if !all.iter().any(|media| media.path == path) {
                all.push(Media { path, users: Vec::new(), size: entry.metadata().ok().map(|meta| meta.len()), missing: false });
            }
        }
    }
    all
}

/// Font files (`.ttf`, `.otf`) in the show's folder and in its media folder, where Collect puts
/// them, as (name, path). None for a show never saved: it has no folder.
pub fn show_fonts(show_path: &Path) -> Vec<(String, String)> {
    let Some(folder) = show_path.parent().filter(|folder| !folder.as_os_str().is_empty()) else { return Vec::new() };
    let folders = [folder.to_path_buf(), media_dir(show_path)];
    let mut found: Vec<(String, String)> = folders
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flat_map(|entries| entries.flatten())
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| FONT_EXTENSIONS.contains(&e.to_string_lossy().to_lowercase().as_str())))
        .map(|path| (path.file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned()), path.to_string_lossy().into_owned()))
        .collect();
    found.sort();
    found
}

/// The font files a text draws in.
pub const FONT_EXTENSIONS: [&str; 2] = ["ttf", "otf"];

/// Every media path a clip names: the file or folder it plays, the pictures of its patch's Texture nodes
/// (`Node::path`), and the font files of its text and its patch's Text nodes. The one walk over a clip that the
/// media list (so Collect), relink, Remove from show and the missing marks go through, so a path a patch names is
/// never left behind when a show moves.
pub fn clip_paths(clip: &engine::Clip) -> impl Iterator<Item = &str> {
    let nodes = clip.patch.iter().flat_map(|patch| &patch.nodes);
    let nodes = nodes.flat_map(|node| node.path.as_deref().into_iter().chain(font_file(&node.text)));
    clip.video.as_deref().into_iter().chain(font_file(&clip.text)).chain(nodes)
}

fn font_file(text: &Option<engine::Text>) -> Option<&str> {
    text.as_ref()?.font_file.as_deref()
}

/// `clip_paths`, to change.
pub fn clip_paths_mut(clip: &mut engine::Clip) -> impl Iterator<Item = &mut String> {
    fn font_file(text: &mut Option<engine::Text>) -> Option<&mut String> {
        text.as_mut()?.font_file.as_mut()
    }
    let nodes = clip.patch.iter_mut().flat_map(|patch| &mut patch.nodes);
    let nodes = nodes.flat_map(|node| node.path.as_mut().into_iter().chain(font_file(&mut node.text)));
    clip.video.as_mut().into_iter().chain(font_file(&mut clip.text)).chain(nodes)
}

/// Every media file a clip plays (`clip_paths`), with the clips playing it: those of the deck shown (in the
/// layers) and those of every other deck, which a show carries along just the same.
pub fn used(show: &Show) -> BTreeMap<String, Vec<String>> {
    let mut used: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut note = |clip: &Option<engine::Clip>, user: String| {
        for path in clip.iter().flat_map(clip_paths) {
            used.entry(path.to_string()).or_default().push(user.clone());
        }
    };
    for layer in &show.layers {
        for (column, clip) in layer.clips.iter().enumerate() {
            note(clip, format!("{} › column {}", layer.name, column + 1));
        }
    }
    for (index, deck) in show.decks.iter().enumerate().filter(|(index, _)| *index != show.deck) {
        for (row, layer) in deck.clips.iter().zip(&show.layers) {
            for (column, clip) in row.iter().enumerate() {
                note(
                    clip,
                    format!(
                        "{} › {} › column {}",
                        if deck.name.is_empty() { format!("Deck {}", index + 1) } else { deck.name.clone() },
                        layer.name,
                        column + 1
                    ),
                );
            }
        }
    }
    for object in &show.objects {
        if let Some(path) = object.path() {
            used.entry(path.to_string()).or_default().push(format!("3D › {}", object.name));
        }
    }
    used
}

/// A path in `dir` for a copy of the file `name` that no file has yet: `name` itself, else with
/// -2, -3… before its extension, so two files of one name from two folders stay two files.
pub fn free_path(dir: &Path, name: &str) -> PathBuf {
    let (stem, extension) = (
        Path::new(name).file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        Path::new(name).extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default(),
    );
    (1..)
        .map(|n| dir.join(if n == 1 { name.to_string() } else { format!("{stem}-{n}{extension}") }))
        .find(|path| !path.exists())
        .expect("some name is free")
}

/// Point every clip that plays `old` at `new`, on every deck; returns how many changed.
/// Empties every slot that plays `path`, on every deck, and stops the layers playing or holding it.
/// Returns how many slots it emptied.
pub fn remove_users(show: &mut Show, path: &str) -> usize {
    // 3D text of the font file keeps its words in a bundled font; any other 3D source of the file goes, with its clips
    for object in show.objects.iter_mut().filter(|object| object.path() == Some(path)) {
        if let engine::Body::Text { font, .. } = &mut object.body {
            *font = "Russo One".into();
        }
    }
    let objects: Vec<u32> = show.objects.iter().filter(|object| object.path() == Some(path)).map(|object| object.id).collect();
    let mut emptied: usize = objects.iter().map(|id| show.delete_object(*id)).sum();
    // a patch's Texture node of the file shows nothing from then on; the patch stays, as a 3D text keeps its words
    let shown = show.deck;
    let others =
        show.decks.iter_mut().enumerate().filter(|(index, _)| *index != shown).flat_map(|(_, deck)| deck.clips.iter_mut().flatten());
    let in_layers =
        show.layers.iter_mut().flat_map(|layer| layer.clips.iter_mut().flatten().chain(layer.held.as_mut().map(|held| &mut held.clip)));
    for clip in in_layers.chain(others.flatten()) {
        let nodes = clip.patch.iter_mut().flat_map(|patch| &mut patch.nodes);
        let mut texts: Vec<&mut engine::Text> = clip.text.iter_mut().collect();
        for node in nodes {
            if node.path.as_deref() == Some(path) {
                node.path = None;
                emptied += 1;
            }
            texts.extend(node.text.as_mut());
        }
        // as a 3D text: the words stay, in a bundled font
        for text in texts {
            text.font_file.take_if(|file| file == path);
        }
    }
    let plays = |clip: &Option<engine::Clip>| clip.as_ref().is_some_and(|clip| clip.video.as_deref() == Some(path));
    for layer in 0..show.layers.len() {
        for column in 0..show.layers[layer].clips.len() {
            if plays(&show.layers[layer].clips[column]) {
                crate::clips::clear(show, (layer, column));
                emptied += 1;
            }
        }
        if show.layers[layer].held.as_ref().is_some_and(|held| held.clip.video.as_deref() == Some(path)) {
            show.layers[layer].held = None;
        }
    }
    let shown = show.deck;
    for (_, deck) in show.decks.iter_mut().enumerate().filter(|(index, _)| *index != shown) {
        for slot in deck.clips.iter_mut().flatten().filter(|slot| plays(slot)) {
            *slot = None;
            emptied += 1;
        }
    }
    emptied
}

pub fn relink(show: &mut Show, old: &str, new: &str) -> usize {
    let mut changed = 0;
    let shown = show.deck;
    let others = show
        .decks
        .iter_mut()
        .enumerate()
        .filter(|(index, _)| *index != shown)
        .flat_map(|(_, deck)| deck.clips.iter_mut().flatten().flatten());
    for clip in show.layers.iter_mut().flat_map(|layer| layer.clips.iter_mut().flatten()).chain(others) {
        for path in clip_paths_mut(clip).filter(|path| *path == old) {
            *path = new.to_string();
            changed += 1;
        }
    }
    for path in show.media.iter_mut().filter(|path| *path == old) {
        *path = new.to_string();
    }
    for object in show.objects.iter_mut().filter(|object| object.path() == Some(old)) {
        object.set_path(new);
        changed += 1;
    }
    changed
}

/// Write every media path inside `dir` (the show file's folder) relative to it, with `/` between its
/// parts, so a collected show opens with its media wherever the folder is copied, on any system.
/// Only the file written is changed this way: in the app every path stays whole (`with_whole_paths`).
pub fn with_paths_relative_to(show: &Show, dir: &Path) -> Show {
    rebased(show, |path| {
        let rest = Path::new(path).strip_prefix(dir).ok()?;
        Some(rest.iter().map(|part| part.to_string_lossy()).collect::<Vec<_>>().join("/"))
    })
}

/// The show file read from `dir`, its relative media paths made whole again (`with_paths_relative_to`).
pub fn with_whole_paths(show: Show, dir: &Path) -> Show {
    rebased(&show, |path| {
        written_relative(path)
            .then(|| path.split('/').fold(dir.to_path_buf(), |whole, part| whole.join(part)).to_string_lossy().into_owned())
    })
}

/// Whether a path in a show file is one `with_paths_relative_to` wrote. Not `Path::is_relative`, which
/// asks this system: a Mac's `/Users/…` has no drive on Windows and `C:\…` no root on a Mac, and either
/// would be joined into the show's folder, then saved relative from there for good.
fn written_relative(path: &str) -> bool {
    let drive = path.as_bytes().get(1) == Some(&b':');
    !path.is_empty() && !path.starts_with(['/', '\\']) && !drive
}

/// `show` with each media path that `to` gives a new one for relinked to it.
fn rebased(show: &Show, to: impl Fn(&str) -> Option<String>) -> Show {
    let mut show = show.clone();
    let paths: Vec<String> = used(&show).into_keys().chain(show.media.iter().cloned()).collect();
    for path in paths {
        if let Some(new) = to(&path) {
            relink(&mut show, &path, &new);
        }
    }
    show
}

/// Look below `dir` (at most 8 folders deep) for files named like `names`; the first found of each.
pub fn find(dir: &Path, names: &[String]) -> BTreeMap<String, PathBuf> {
    fn walk(dir: &Path, depth: usize, names: &[String], found: &mut BTreeMap<String, PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if depth < 8 {
                    walk(&path, depth + 1, names, found);
                }
            } else if let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned())
                && names.contains(&name)
            {
                found.entry(name).or_insert(path);
            }
        }
    }
    let mut found = BTreeMap::new();
    walk(dir, 0, names, &mut found);
    found
}

/// The files a `.gltf` names beside itself (its buffers and images), as the relative paths it
/// names them by, so Collect can take them along. Embedded (`data:`) ones and any that would
/// leave its folder (absolute, `..`) are left out.
fn gltf_companions(path: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else { return Vec::new() };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else { return Vec::new() };
    let uris = ["buffers", "images"].into_iter().filter_map(|list| json.get(list)?.as_array()).flatten();
    uris.filter_map(|item| item.get("uri")?.as_str())
        .filter(|uri| !uri.starts_with("data:"))
        .map(percent_decoded)
        .filter(|uri| {
            let relative = Path::new(uri);
            relative.is_relative() && relative.components().all(|part| matches!(part, std::path::Component::Normal(_)))
        })
        .collect()
}

/// A URI's `%20`-style escapes undone (glTF files name their files as URIs).
fn percent_decoded(uri: &str) -> String {
    let bytes = uri.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes.get(at + 1..at + 3).and_then(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok());
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                out.push(byte);
                at += 3;
            }
            (byte, _) => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Copy `from` into the media folder `dir`; a `.gltf` goes into a folder of its own with the
/// buffers and images it names, at the same relative paths, so it still finds them (its name
/// kept: those paths are relative to it). Returns where the file went.
fn collect_one(dir: &Path, from: &str) -> std::io::Result<PathBuf> {
    let source = Path::new(from);
    if !source.extension().is_some_and(|e| e.eq_ignore_ascii_case("gltf")) {
        let to = free_path(dir, &file_name(from));
        std::fs::copy(source, &to)?;
        return Ok(to);
    }
    let stem = source.file_stem().map_or_else(|| "model".into(), |stem| stem.to_string_lossy().into_owned());
    let folder = free_path(dir, &stem);
    std::fs::create_dir_all(&folder)?;
    let beside = source.parent().unwrap_or(Path::new("."));
    for companion in gltf_companions(source) {
        let to = folder.join(&companion);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(beside.join(&companion), &to)?;
    }
    let to = folder.join(file_name(from));
    std::fs::copy(source, &to)?;
    Ok(to)
}

fn file_name(path: &str) -> String {
    Path::new(path).file_name().map_or_else(|| path.to_string(), |n| n.to_string_lossy().into_owned())
}

pub(crate) fn size_text(size: Option<u64>) -> String {
    match size {
        None => "–".into(),
        Some(bytes) if bytes >= 1 << 30 => format!("{:.1} GB", bytes as f64 / (1u64 << 30) as f64),
        Some(bytes) if bytes >= 1 << 20 => format!("{:.0} MB", bytes as f64 / (1u64 << 20) as f64),
        Some(bytes) => format!("{:.0} KB", (bytes as f64 / 1024.0).max(1.0)),
    }
}

impl App {
    /// `media` for a view drawn every frame: read from the disk again only when the files the show
    /// names changed or a second has passed.
    pub fn media_listed(&self, show: &Show) -> Vec<Media> {
        let named: Vec<String> = used(show).into_keys().chain(show.media.iter().cloned()).collect();
        let mut listed = self.media_seen.borrow_mut();
        if let Some((at, had, all)) = &*listed
            && *had == named
            && at.elapsed().as_secs_f32() < 1.0
        {
            return all.clone();
        }
        let all = media(show, &self.path);
        *listed = Some((std::time::Instant::now(), named, all.clone()));
        all
    }

    /// The Media manager as a modal, while it is open.
    pub fn media_window(&mut self, ctx: &egui::Context, show: &mut Show) {
        if !self.media_manager {
            return;
        }
        let width = (ctx.content_rect().width() - 80.0).clamp(500.0, 1000.0);
        let shown = crate::dialog::Dialog::window("media manager", "Media manager").width(width).show(
            ctx,
            crate::dialog::Footer::<()>::new(),
            |ui| self.media_contents(ui, show),
        );
        if shown.cancelled {
            self.media_manager = false;
        }
    }

    fn media_contents(&mut self, ui: &mut Ui, show: &mut Show) {
        let all = self.media_listed(show);
        let missing = all.iter().filter(|media| media.missing).count();
        // the dialog's strip, right above: the counts go left of its cross
        let head = Rect::from_min_max(ui.max_rect().min - Vec2::new(0.0, 24.0), Pos2::new(ui.max_rect().right(), ui.max_rect().top()));
        let found = crate::meta::Meta::new().number(format!("{} files", all.len()), MUTE);
        let found = found.number(format!("{missing} missing"), if missing > 0 { RED } else { MUTE });
        found.place(ui, Pos2::new(head.right() - 34.0, head.center().y), Align2::RIGHT_CENTER);
        crate::info::over(ui, head, || crate::info::text("more-media-manager"));
        let mut search = false;
        let mut collect = false;
        egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let missing_label = format!("Missing {missing}");
                if let Some(picked) = segmented(ui, &["All", &missing_label, "Unused"], self.media_filter, Some(240.0)) {
                    self.media_filter = picked;
                }
                let width = ui.available_width() - 290.0;
                let id = ui.make_persistent_id("media find");
                crate::widgets::search_field(ui, &mut self.media_find, id, "Filter", "", Vec2::new(width.max(80.0), ROW));
                search = Button::new("Search folder…").show(ui).hint(ui, "more-search-folder").clicked();
                collect = Button::new("Collect into show folder").show(ui).hint(ui, "more-collect").clicked();
            });
        });
        let columns = [52.0, 0.0, 220.0, 90.0, 190.0];
        let width = ui.available_width();
        let flexible = width - 20.0 - 4.0 * 10.0 - columns.iter().sum::<f32>();
        let xs: Vec<f32> = columns
            .iter()
            .map(|w| if *w == 0.0 { flexible } else { *w })
            .scan(10.0, |x, w| {
                let at = *x;
                *x += w + 10.0;
                Some(at)
            })
            .collect();
        let (header, _) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::hover());
        for (x, title) in xs.iter().zip(["", "File", "Used by", "Size", ""]) {
            let galley = ui.painter().layout_job(crate::widgets::caps_job(title));
            ui.painter().galley(Pos2::new(header.left() + x, header.center().y - galley.size().y / 2.0), galley, MUTE);
        }
        let query = self.media_find.trim().to_lowercase();
        let mut relink_from = None;
        let mut remove = None;
        for media in all
            .iter()
            .filter(|media| match self.media_filter {
                1 => media.missing,
                2 => media.users.is_empty(),
                _ => true,
            })
            .filter(|media| media.path.to_lowercase().contains(&query))
        {
            let (row, _) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::hover());
            if media.missing {
                ui.painter().rect_filled(row, 0.0, CONTROL);
            }
            ui.painter().hline(row.x_range(), row.bottom() - 0.5, Stroke::new(1.0, LINE_FAINT));
            let swatch = Rect::from_min_size(Pos2::new(row.left() + xs[0], row.top() + 4.0), Vec2::new(columns[0], 24.0));
            ui.painter().rect(swatch, 0.0, WELL, Stroke::new(1.0, if media.missing { RED } else { LINE }), egui::StrokeKind::Inside);
            let x = row.left() + xs[1];
            ui.painter().text(Pos2::new(x, row.top() + 9.0), Align2::LEFT_CENTER, file_name(&media.path), body(12.0), FG);
            if media.missing {
                let width = ui.painter().layout_no_wrap(file_name(&media.path), body(12.0), FG).size().x;
                ui.painter().text(Pos2::new(x + width + 8.0, row.top() + 9.0), Align2::LEFT_CENTER, "missing", body(11.0), RED);
            }
            ui.painter().with_clip_rect(Rect::from_x_y_ranges(x..=(row.left() + xs[2] - 10.0), row.y_range())).text(
                Pos2::new(x, row.top() + 23.0),
                Align2::LEFT_CENTER,
                &media.path,
                mono(10.5),
                MUTE,
            );
            let users = if media.users.is_empty() { "not used".to_string() } else { media.users.join(", ") };
            ui.painter().with_clip_rect(Rect::from_x_y_ranges((row.left() + xs[2])..=(row.left() + xs[3] - 10.0), row.y_range())).text(
                Pos2::new(row.left() + xs[2], row.center().y),
                Align2::LEFT_CENTER,
                users,
                body(12.0),
                if media.users.is_empty() { MUTE } else { DIM },
            );
            ui.painter().text(Pos2::new(row.left() + xs[3], row.center().y), Align2::LEFT_CENTER, size_text(media.size), mono(11.0), MUTE);
            if media.missing {
                let buttons = Rect::from_min_size(Pos2::new(row.left() + xs[4], row.center().y - ROW / 2.0), Vec2::new(columns[4], ROW));
                let mut child =
                    ui.new_child(egui::UiBuilder::new().max_rect(buttons).layout(egui::Layout::left_to_right(egui::Align::Center)));
                child.spacing_mut().item_spacing.x = 2.0;
                if Button::new("Relink…").default().show(&mut child).hint(ui, "more-relink").clicked() {
                    relink_from = Some(media.path.clone());
                }
                // "Remove from show", not "Remove": the browser's "Remove from Media" only takes a file off a list
                if Button::new("Remove from show").show(&mut child).hint(ui, "more-remove-from-show").clicked() {
                    remove = Some(media.path.clone());
                }
            }
        }
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.label(
                egui::RichText::new(
                    "Search folder finds missing files by name anywhere below it \
                and relinks every clip that uses them. Collect copies \
                everything into the show's folder, so it travels on one \
                stick.",
                )
                .font(body(11.0))
                .color(MUTE),
            );
        });
        ui.horizontal(|ui| {
            ui.add_space(width - 70.0);
            if Button::new("Done").show(ui).clicked() {
                self.media_manager = false;
            }
        });
        ui.add_space(8.0);

        if let Some(old) = relink_from
            && let Some(new) = rfd::FileDialog::new().pick_file()
        {
            let changed = relink(show, &old, &new.to_string_lossy());
            self.say(Ok(format!("Relinked {changed} clip{} to {}", if changed == 1 { "" } else { "s" }, new.display())));
        }
        if let Some(gone) = remove {
            remove_users(show, &gone);
        }
        if search && let Some(dir) = rfd::FileDialog::new().pick_folder() {
            let names: Vec<String> = all.iter().filter(|media| media.missing).map(|media| file_name(&media.path)).collect();
            let found = find(&dir, &names);
            for media in all.iter().filter(|media| media.missing) {
                if let Some(path) = found.get(&file_name(&media.path)) {
                    relink(show, &media.path, &path.to_string_lossy());
                }
            }
            self.say(Ok(format!("Found {} of {} missing files", found.len(), names.len())));
        }
        if collect {
            self.collect(show, &all);
        }
    }

    /// Copy every file the show uses into its media folder and point the clips at the copies.
    pub(crate) fn collect(&mut self, show: &mut Show, all: &[Media]) {
        let dir = media_dir(&self.path);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return self.say(Err(format!("Could not make {}: {e}", dir.display())));
        }
        let (mut copied, mut failed) = (0, Vec::new());
        let collected = |media: &&Media| !media.missing && !media.users.is_empty() && !Path::new(&media.path).starts_with(&dir);
        // a slideshow's folder stays where it is: pictures put into it during the night must still join
        let folders = all.iter().filter(collected).filter(|media| Path::new(&media.path).is_dir()).count();
        for media in all.iter().filter(collected).filter(|media| !Path::new(&media.path).is_dir()) {
            match collect_one(&dir, &media.path) {
                Ok(to) => {
                    relink(show, &media.path, &to.to_string_lossy());
                    copied += 1;
                }
                Err(e) => failed.push(format!("{}: {e}", file_name(&media.path))),
            }
        }
        let kept = if folders > 0 { format!("; {folders} slideshow folders stay where they are") } else { String::new() };
        self.say(if failed.is_empty() {
            Ok(format!("Collected {copied} files into {}{kept}", dir.display()))
        } else {
            Err(format!("Could not copy {}. Those clips still play the files where they were.", failed.join(", ")))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A collected show's media travel with its folder: written relative, read back whole from wherever it is.
    #[test]
    fn media_beside_the_show_are_written_relative_and_read_back_whole() {
        // whole paths on every system: "/shows" has no drive on Windows
        let root = std::env::temp_dir();
        let (here, there, far) = (root.join("shows").join("club"), root.join("stick").join("club"), root.join("far.mov"));
        let far = far.to_string_lossy().into_owned();
        let video = |show: &Show, layer: usize| show.layers[layer].clips[4].as_ref().unwrap().video.clone().unwrap();
        let mut show = Show::demo();
        show.layers[0].clips[4] = Some(engine::Clip::video(&here.join("media").join("loop.mov")));
        show.layers[1].clips[4] = Some(engine::Clip::video(Path::new(&far)));
        let written = with_paths_relative_to(&show, &here);
        assert_eq!(video(&written, 0), "media/loop.mov");
        assert_eq!(video(&written, 1), far, "a file outside the show's folder stays whole");
        let read = with_whole_paths(written, &there);
        assert_eq!(video(&read, 0), there.join("media").join("loop.mov").to_string_lossy());
        assert_eq!(video(&read, 1), far);
        // another system's whole paths stay whole: `Path::is_relative` would join them into the folder
        for other in ["/Users/vj/far.mov", "C:\\VJ\\far.mov", "\\\\server\\share\\far.mov"] {
            let mut theirs = Show::demo();
            theirs.layers[0].clips[4] = Some(engine::Clip::video(Path::new(other)));
            assert_eq!(video(&with_whole_paths(theirs, &there), 0), other);
        }
    }

    #[test]
    fn media_are_listed_relinked_and_found_by_name() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-media-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("media")).unwrap();
        std::fs::create_dir_all(dir.join("elsewhere/deeper")).unwrap();
        std::fs::write(dir.join("media/logo.png"), b"png").unwrap();
        std::fs::write(dir.join("elsewhere/deeper/loop.mov"), b"movie").unwrap();
        let mut show = Show::demo();
        show.layers[1].clips[4] = Some(engine::Clip::video(Path::new("/gone/loop.mov")));
        show.layers[2].clips[4] = Some(engine::Clip::video(Path::new("/gone/loop.mov")));
        let listed = media(&show, &dir.join("show.json"));
        assert_eq!(listed.len(), 2);
        // a clip on a deck not shown counts too, and a copy never takes a name a file already has
        let mut decked = show.clone();
        decked.decks = vec![
            engine::Deck { name: "A".into(), clips: Vec::new(), autopilot: Vec::new() },
            engine::Deck {
                name: "B".into(),
                clips: vec![vec![Some(engine::Clip::video(Path::new("/gone/b.mov")))]],
                autopilot: Vec::new(),
            },
        ];
        assert_eq!(used(&decked)["/gone/b.mov"], vec!["B › Base › column 1".to_string()]);
        assert_eq!(relink(&mut decked, "/gone/b.mov", "/here/b.mov"), 1);
        // Remove empties the slots of every deck, not only the shown one
        let mut removed = decked.clone();
        removed.layers[1].playing = Some(4);
        assert_eq!(remove_users(&mut removed, "/here/b.mov"), 1);
        assert!(removed.decks[1].clips[0][0].is_none());
        assert_eq!(remove_users(&mut removed, "/gone/loop.mov"), 2);
        assert_eq!(removed.layers[1].playing, None, "a layer playing the file stops");
        assert_eq!(free_path(&dir.join("media"), "logo.png"), dir.join("media/logo-2.png"));
        assert_eq!(
            (listed[0].missing, listed[0].users.clone()),
            (true, vec!["Textures › column 5".to_string(), "Tunnels › column 5".to_string()])
        );
        assert!(listed[1].users.is_empty() && listed[1].path.ends_with("logo.png"), "a file in the media folder nobody uses");
        let found = find(&dir, &["loop.mov".to_string()]);
        let path = found["loop.mov"].to_string_lossy().into_owned();
        assert_eq!(relink(&mut show, "/gone/loop.mov", &path), 2);
        assert!(!media(&show, &dir.join("show.json"))[0].missing);
        assert_eq!(
            (size_text(Some(84 * 1024)), size_text(Some(212 << 20)), size_text(None)),
            ("84 KB".into(), "212 MB".into(), "–".into())
        );
    }

    /// Collect takes a .gltf's buffer and pictures along into a folder of its own, at the paths it
    /// names them by (escapes undone), and leaves out embedded ones and any outside its folder.
    #[test]
    fn collect_takes_a_gltf_with_its_files() {
        let dir = std::env::temp_dir().join(format!("fraktvlizer-gltf-collect-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("from/tex")).unwrap();
        let gltf = r#"{"buffers": [{"uri": "scene%20data.bin"}, {"uri": "data:application/octet-stream;base64,AA=="}],
            "images": [{"uri": "tex/wood.png"}, {"uri": "../outside.png"}]}"#;
        std::fs::write(dir.join("from/scene.gltf"), gltf).unwrap();
        std::fs::write(dir.join("from/scene data.bin"), b"bin").unwrap();
        std::fs::write(dir.join("from/tex/wood.png"), b"png").unwrap();
        let from = dir.join("from/scene.gltf");
        assert_eq!(gltf_companions(&from), ["scene data.bin", "tex/wood.png"]);
        let media = dir.join("media");
        std::fs::create_dir_all(&media).unwrap();
        let to = collect_one(&media, &from.to_string_lossy()).unwrap();
        assert_eq!(to, media.join("scene/scene.gltf"));
        assert!(media.join("scene/scene data.bin").exists() && media.join("scene/tex/wood.png").exists());
        // a second one of that name gets a folder of its own, its file name kept
        assert_eq!(collect_one(&media, &from.to_string_lossy()).unwrap(), media.join("scene-2/scene.gltf"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A 3D text's font file is media: listed, relinked, and removing it puts the text back in a
    /// bundled font rather than deleting the source.
    #[test]
    fn a_text_font_file_is_media() {
        let mut text = engine::Object::text("HI");
        if let engine::Body::Text { font, .. } = &mut text.body {
            *font = "/gone/Mine.ttf".into();
        }
        let mut show = Show { objects: vec![text], ..Show::new() };
        assert_eq!(used(&show)["/gone/Mine.ttf"], vec!["3D › HI".to_string()]);
        assert_eq!(relink(&mut show, "/gone/Mine.ttf", "/here/Mine.ttf"), 1);
        assert_eq!(show.objects[0].path(), Some("/here/Mine.ttf"));
        assert_eq!(remove_users(&mut show, "/here/Mine.ttf"), 0);
        assert!(matches!(&show.objects[0].body, engine::Body::Text { font, .. } if font == "Russo One"));
    }

    /// The font file of a Text clip and of a patch's Text node is media too: listed, relinked, written relative to the
    /// show, and removing it leaves the words in a bundled font.
    #[test]
    fn a_text_clip_s_and_node_s_font_file_is_media() {
        let mut patch = engine::Patch::starter();
        patch.add(engine::TEXT_NODE, [0.0; 2]);
        patch.nodes[2].text.as_mut().unwrap().font_file = Some("/show/media/Mine.ttf".into());
        let text = engine::Text { font_file: Some("/show/media/Mine.ttf".into()), ..Default::default() };
        let clips = vec![
            Some(engine::Clip { text: Some(text), ..engine::Clip::text() }),
            Some(engine::Clip { patch: Some(patch), ..engine::Clip::new("Patch") }),
        ];
        let mut show = Show { layers: vec![engine::Layer { clips, ..engine::Layer::new("A", 1) }], ..Show::new() };
        assert_eq!(used(&show)["/show/media/Mine.ttf"], ["A › column 1", "A › column 2"]);
        let written = with_paths_relative_to(&show, Path::new("/show"));
        assert_eq!(used(&written).into_keys().collect::<Vec<_>>(), ["media/Mine.ttf"]);
        assert_eq!(relink(&mut show, "/show/media/Mine.ttf", "/here/Mine.ttf"), 2);
        assert_eq!(remove_users(&mut show, "/here/Mine.ttf"), 0);
        assert!(used(&show).is_empty() && show.layers[0].clips.iter().all(Option::is_some), "the clips stay");
    }

    /// A patch's Texture node's picture is media (P3): listed with its clip, missing marked, relinked, and Remove
    /// from show clears the node's picture, not the slot (the patch stays).
    #[test]
    fn a_texture_node_s_picture_is_media() {
        let mut patch = engine::Patch::starter();
        let texture = patch.add(engine::TEXTURE_NODE, [0.0; 2]);
        patch.nodes.iter_mut().find(|node| node.id == texture).unwrap().path = Some("/gone/photo.jpg".into());
        // a Video node's file is media the same way (G5a)
        let video = patch.add(engine::VIDEO_NODE, [0.0; 2]);
        patch.nodes.iter_mut().find(|node| node.id == video).unwrap().path = Some("/gone/loop.mov".into());
        let clip = engine::Clip { patch: Some(patch.clone()), ..engine::Clip::new("Patch") };
        assert_eq!(clip_paths(&clip).collect::<Vec<_>>(), ["/gone/photo.jpg", "/gone/loop.mov"]);
        let mut moved = Show { layers: vec![engine::Layer { clips: vec![Some(clip)], ..engine::Layer::new("A", 1) }], ..Show::new() };
        assert_eq!(relink(&mut moved, "/gone/loop.mov", "/here/loop.mov"), 1);
        patch.nodes.retain(|node| node.id != video);
        let clip = engine::Clip { patch: Some(patch), ..engine::Clip::new("Patch") };
        let mut show = Show::demo();
        show.layers[0].clips[4] = Some(clip);
        let user = format!("{} › column 5", show.layers[0].name);
        assert_eq!(used(&show)["/gone/photo.jpg"], vec![user]);
        let dir = std::env::temp_dir().join(format!("fraktvlizer-texture-media-test-{}", std::process::id()));
        assert!(media(&show, &dir.join("show.json")).iter().any(|entry| entry.path == "/gone/photo.jpg" && entry.missing));
        assert_eq!(relink(&mut show, "/gone/photo.jpg", "/here/photo.jpg"), 1);
        let node_path = |show: &Show| show.layers[0].clips[4].as_ref().unwrap().patch.as_ref().unwrap().nodes[2].path.clone();
        assert_eq!(node_path(&show).as_deref(), Some("/here/photo.jpg"));
        assert_eq!(remove_users(&mut show, "/here/photo.jpg"), 1);
        assert!(show.layers[0].clips[4].is_some() && node_path(&show).is_none(), "the patch stays, its picture goes");
    }
}
