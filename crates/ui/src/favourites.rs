//! Favourites: looks the user marked as good, kept so their taste can be learnt from them (user,
//! 2026-11-15: "mark configured generators/effects as good"). A favourite is a frozen copy of the
//! clip with every value, modulation, effect and colour, in `favourites.json` in the settings
//! folder, across shows. Marked with Favourite beside Jam's Keep (the live Jam look) or from a
//! clip's menu in Classic.
//!
//! They are read back in the browser: a Favourites folder, the first of the Yours tab, with one
//! sub-folder per main effect (`by_effect`), from where a look is dragged onto a slot whole or
//! opened in Jam. The taste rules are tuned from them too, a lineage at a time (`lineages`).
use eframe::egui::{self, Color32, Pos2, Rect, Ui, Vec2};
use engine::{Clip, Show};
use serde::{Deserialize, Serialize};

use crate::App;
use crate::icons::Icon;
use crate::info::{self, Hint, Info};
use crate::menu;
use crate::style::*;
use crate::view::{Drag, IN_FOLDER, Rename, SOURCE_FOLDERS, browser_row};

pub const FILE: &str = "favourites.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Favourite {
    /// The look, without its name in the deck (a Jam clip is named "Jam").
    pub clip: Clip,
    /// Unix seconds.
    pub when: u64,
    /// Where it was marked: "Jam" or "Classic".
    pub from: String,
    /// The show it was marked in.
    #[serde(default)]
    pub show: String,
    /// For a Jam look that is still its last pick: what the pick changed and from what.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pick: Option<Pick>,
    /// The name the user gave it in the browser; None shows what it is (`Favourite::title`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// A Jam pick: the look it was made from, the tile's change (its label) and how Jam was set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pick {
    pub before: Clip,
    /// The look the pick put live, to tell whether the live look is still it.
    #[serde(skip)]
    pub after: Option<Clip>,
    pub change: String,
    pub heat: f32,
    pub colour: f32,
    pub light: f32,
}

/// A clip as a favourite compares it: its name in the deck aside.
fn plain(clip: &Clip) -> Clip {
    Clip { name: None, ..clip.clone() }
}

/// Whether two looks are one but for the last digits of their numbers: a look that went through
/// the show comes back with its colours rounded a hair off what the tile had.
pub(crate) fn same_look(a: &Clip, b: &Clip) -> bool {
    use serde_json::Value;
    fn alike(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Number(a), Value::Number(b)) => a.as_f64().zip(b.as_f64()).is_some_and(|(a, b)| (a - b).abs() < 1e-4),
            (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| alike(a, b)),
            (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(key, a)| b.get(key).is_some_and(|b| alike(a, b))),
            _ => a == b,
        }
    }
    a == b || serde_json::to_value(a).ok().zip(serde_json::to_value(b).ok()).is_some_and(|(a, b)| alike(&a, &b))
}

/// Where `clip` is among `of`, if it is a favourite.
pub fn find(of: &[Favourite], clip: &Clip) -> Option<usize> {
    let clip = plain(clip);
    of.iter().position(|favourite| favourite.clip == clip)
}

/// Make `clip` a favourite, or no longer one if it is. Whether it is one now.
pub fn toggle(of: &mut Vec<Favourite>, clip: &Clip, from: &str, show: &str, pick: Option<Pick>) -> bool {
    if let Some(at) = find(of, clip) {
        of.remove(at);
        return false;
    }
    let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let clip = plain(clip);
    // the pick only tells something while the live look is still what it put there
    let pick = pick.filter(|pick| pick.after.as_ref().is_some_and(|after| same_look(&plain(after), &clip)));
    of.push(Favourite { clip, when, from: from.into(), show: show.into(), pick, name: None });
    true
}

/// The number (under `output::CLIP_SLOT`) of the hovered favourite's picture; Jam's tiles are 0..=8.
pub const PREVIEW: usize = 9;

/// How far two looks' values may lie apart on average and still show as one row.
const NEAR: f32 = 0.06;

fn chain(clip: &Clip) -> impl Iterator<Item = &str> {
    clip.effects.iter().map(|effect| effect.kind.as_str())
}

/// The effect a look is filed under in the browser: the first of its chain that shapes it. Tone,
/// colour and glow are left out, since nearly every favourite carries Exposure and Bloom (226 and
/// 189 of 237, 2026-11-16), so they tell no look from another.
fn main_effect(clip: &Clip) -> Option<&str> {
    chain(clip).find(|kind| crate::jam::in_body(kind))
}

/// A look's swatch in the browser: its source's folder colour.
pub(crate) fn swatch(clip: &Clip) -> Color32 {
    let folder = SOURCE_FOLDERS.iter().find(|(_, _, names)| names.contains(&clip.generator.as_str()));
    folder.map_or(FAINT, |(_, colour, _)| colour.gamma_multiply(0.8))
}

/// What a look is, in a line: its source and its first shaping effects, without those in
/// `common` (what its folder is named by).
fn described(clip: &Clip, common: &[String]) -> String {
    let effects: Vec<&str> = chain(clip).filter(|kind| crate::jam::in_body(kind) && !common.iter().any(|shared| shared == kind)).collect();
    let more = effects.len().saturating_sub(3);
    let shown = effects[..effects.len() - more].join(", ");
    match (effects.is_empty(), more) {
        (true, _) => clip.title().into_owned(),
        (false, 0) => format!("{} → {shown}", clip.title()),
        (false, more) => format!("{} → {shown} +{more}", clip.title()),
    }
}

impl Favourite {
    /// What the pick behind it changed, as features (`jam::features`); None for one without its pick.
    pub fn change(&self) -> Option<Vec<String>> {
        self.pick.as_ref().map(|pick| crate::jam::features(&pick.before, &self.clip, None, None, pick.heat))
    }

    /// Its row's name: the user's own, else what it is.
    pub fn title(&self, common: &[String]) -> String {
        self.name.clone().unwrap_or_else(|| described(&self.clip, common))
    }

    /// Whether every word of `query` is in its name, its source, its effects or what moves it.
    pub fn matches(&self, query: &str) -> bool {
        let moving = (self.clip.params.iter())
            .chain(self.clip.effects.iter().flat_map(|effect| &effect.params))
            .filter_map(|param| param.modulation.as_ref())
            .map(|modulation| format!(" {:?}", modulation.source));
        let text: String = [self.name.clone().unwrap_or_default(), " favourites ".into(), self.clip.title().into_owned()]
            .into_iter()
            .chain(chain(&self.clip).map(|kind| format!(" {kind}")))
            .chain(moving)
            .collect();
        let text = text.to_lowercase();
        query.to_lowercase().split_whitespace().all(|word| text.contains(word))
    }
}

/// Favourites that belong together: a lineage (looks that grew from one another, what the taste
/// profile counts once) or a browser folder (looks with one main effect).
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// What its fold state goes by: a lineage's oldest look's time, a folder's effect hashed.
    pub key: u64,
    /// The effects its looks are named by: most of a lineage's looks carry them; a folder's main effect.
    pub chain: Vec<String>,
    /// Its looks by index, newest first; each row holds near-duplicates, newest first.
    pub rows: Vec<Vec<usize>>,
}

impl Group {
    pub fn name(&self) -> String {
        if self.chain.is_empty() { "No shaping effect".into() } else { self.chain.join(" → ") }
    }

    pub fn count(&self) -> usize {
        self.rows.iter().map(Vec::len).sum()
    }

    /// Look `index` into the row of its near-duplicates, or a row of its own.
    fn take(&mut self, of: &[Favourite], index: usize) {
        match self.rows.iter_mut().find(|row| near(&of[row[0]].clip, &of[index].clip)) {
            Some(row) => row.push(index),
            None => self.rows.push(vec![index]),
        }
    }
}

/// The browser's folders: the favourites by main effect, the fullest folder first; newest look first inside.
pub fn by_effect(of: &[Favourite]) -> Vec<Group> {
    use std::hash::{Hash, Hasher};
    let mut out: Vec<Group> = Vec::new();
    for index in (0..of.len()).rev() {
        let chain: Vec<String> = main_effect(&of[index].clip).map(String::from).into_iter().collect();
        let at = out.iter().position(|group| group.chain == chain).unwrap_or_else(|| {
            let mut hasher = std::hash::DefaultHasher::new();
            chain.hash(&mut hasher);
            out.push(Group { key: hasher.finish(), chain, rows: Vec::new() });
            out.len() - 1
        });
        out[at].take(of, index);
    }
    out.sort_by(|a, b| b.count().cmp(&a.count()).then_with(|| a.name().cmp(&b.name())));
    out
}

/// Whether two looks differ only a little: the same source and chain, values close by.
fn near(a: &Clip, b: &Clip) -> bool {
    let values = |clip: &Clip| -> Vec<f32> {
        clip.params.iter().chain(clip.effects.iter().flat_map(|effect| &effect.params)).map(|param| param.value).collect()
    };
    let (ours, theirs) = (values(a), values(b));
    a.generator == b.generator
        && chain(a).eq(chain(b))
        && ours.len() == theirs.len()
        && ours.iter().zip(&theirs).map(|(a, b)| (a - b).abs()).sum::<f32>() <= NEAR * ours.len().max(1) as f32
}

/// The favourites grouped by lineage, newest lineage first. Two looks are of one lineage when one
/// was picked from the other in Jam, or when they were marked one after the other and share two
/// or more effects.
pub fn lineages(of: &[Favourite]) -> Vec<Group> {
    fn find(root: &mut [usize], mut at: usize) -> usize {
        while root[at] != at {
            root[at] = root[root[at]];
            at = root[at];
        }
        at
    }
    let mut root: Vec<usize> = (0..of.len()).collect();
    for (index, favourite) in of.iter().enumerate() {
        let before = favourite.pick.as_ref().map(|pick| plain(&pick.before));
        let from = before.and_then(|before| of.iter().position(|other| other.clip == before));
        let shares =
            |other: &Favourite| chain(&favourite.clip).filter(|kind| chain(&other.clip).any(|theirs| theirs == *kind)).count() >= 2;
        let beside = index.checked_sub(1).filter(|other| shares(&of[*other]));
        for other in from.into_iter().chain(beside) {
            let (a, b) = (find(&mut root, index), find(&mut root, other));
            root[a.max(b)] = a.min(b);
        }
    }
    let mut out: Vec<Group> = Vec::new();
    for index in (0..of.len()).rev() {
        // the lowest index of a lineage is its root: its oldest look
        let oldest = find(&mut root, index);
        let key = of[oldest].when.wrapping_add(oldest as u64);
        let at = out.iter().position(|lineage| lineage.key == key).unwrap_or_else(|| {
            out.push(Group { key, chain: Vec::new(), rows: Vec::new() });
            out.len() - 1
        });
        out[at].take(of, index);
    }
    for lineage in &mut out {
        let looks: Vec<&Clip> = lineage.rows.iter().flatten().map(|index| &of[*index].clip).collect();
        for kind in looks.iter().flat_map(|clip| chain(clip)) {
            let carried = looks.iter().filter(|clip| chain(clip).any(|theirs| theirs == kind)).count();
            if carried * 2 >= looks.len() && !lineage.chain.iter().any(|known| known == kind) {
                lineage.chain.push(kind.into());
            }
        }
    }
    out
}

/// What a favourite's menu or row asked for, done after the rows are drawn.
enum Act {
    Unfavourite(usize),
    Jam(usize),
    Fold(u64),
}

impl App {
    /// Hand the favourites to the writer (`writer.rs`), which tells a failure by the next frame.
    /// Strobe is no part of a look any more (`jam::STROBE`, user 2026-11-22: "remove them"): each
    /// favourite and the look its pick came from lose theirs once, as they are read, and the file
    /// as it was stays beside the new one.
    pub(crate) fn favourites_without_strobe(&mut self) {
        let mut changed = false;
        for favourite in &mut self.favourites {
            changed |= crate::jam::without_strobe(&mut favourite.clip);
            if let Some(pick) = &mut favourite.pick {
                changed |= crate::jam::without_strobe(&mut pick.before);
            }
        }
        let Some(dir) = self.settings.clone().filter(|_| changed) else { return };
        let backup = dir.join("favourites.backup-before-strobe.json");
        if !backup.exists() {
            let _ = std::fs::copy(dir.join(FILE), backup);
        }
        if let Err(problem) = self.save_favourites() {
            self.say(Err(format!("Strobe left the favourites for this session only: {problem}")));
        }
    }

    fn save_favourites(&self) -> Result<(), String> {
        let file = self.settings.as_ref().map(|dir| dir.join(FILE)).ok_or("there is no settings folder")?;
        let favourites = self.favourites.clone();
        self.writer.write(file, move || serde_json::to_string_pretty(&favourites));
        Ok(())
    }

    /// Make `clip` a favourite or no longer one, write the file and say so.
    pub(crate) fn favourite(&mut self, clip: &Clip, from: &str, show_name: &str, pick: Option<Pick>) {
        // favourites last across shows, where a 3D source's id names nothing (refused in the first version)
        if clip.object.is_some() && find(&self.favourites, clip).is_none() {
            return self.refuse("A 3D look can't be a favourite yet: its source lives in this show only");
        }
        // one taken back is logged with what it gave when it was marked
        let was = find(&self.favourites, clip).map(|at| self.favourites[at].clone());
        let now = toggle(&mut self.favourites, clip, from, show_name, pick);
        if let Some(favourite) = was.as_ref().or(self.favourites.last()) {
            let (change, look) = (favourite.change(), crate::jam::traits(&favourite.clip));
            let from = if now { from.to_string() } else { favourite.from.clone() };
            let boxed = |clip: &Clip| Box::new(clip.clone());
            let (clip, before) = (Some(boxed(&favourite.clip)), favourite.pick.as_ref().map(|pick| boxed(&pick.before)));
            self.jam_log(crate::jam::log::Event::Favourite { seed: self.jam.seed, on: now, from, change, look, clip, before });
        }
        let what = crate::jam::summary(clip);
        match self.save_favourites() {
            Ok(()) if now => self.say(Ok(format!("{what} is a favourite ({} in all)", self.favourites.len()))),
            Ok(()) => self.say(Ok(format!("{what} is no longer a favourite"))),
            Err(problem) => self.say(Err(format!("The favourite holds for this session only: {problem}"))),
        }
    }

    /// Give favourite `index` the name typed in its row; an empty one, or what it is called anyway, takes the name off.
    pub(crate) fn rename_favourite(&mut self, index: usize, text: String) {
        let Some(favourite) = self.favourites.get_mut(index) else { return };
        favourite.name = (!text.is_empty() && text != described(&favourite.clip, &[])).then_some(text);
        if let Err(problem) = self.save_favourites() {
            self.say(Err(format!("The name holds for this session only: {problem}")));
        }
    }

    /// The favourites a search for `query` finds, newest first.
    pub(crate) fn favourites_found(&self, query: &str) -> Vec<usize> {
        (0..self.favourites.len()).rev().filter(|index| self.favourites[*index].matches(query)).collect()
    }

    /// The browser's folders (`by_effect`), worked out again only when a favourite came or went.
    pub(crate) fn favourite_folders(&mut self) -> Vec<Group> {
        let stamp = (self.favourites.len(), self.favourites.iter().map(|favourite| favourite.when).sum::<u64>());
        if self.favourite_folders.0 != stamp {
            self.favourite_folders = (stamp, by_effect(&self.favourites));
        }
        self.favourite_folders.1.clone()
    }

    /// The browser's Favourites folder: a sub-folder per main effect, or with `found` (a search) those rows alone.
    pub(crate) fn browser_favourites(&mut self, ui: &mut Ui, show: &mut Show, found: Option<&[usize]>) {
        let count = found.map_or(self.favourites.len(), <[usize]>::len);
        // a search lists them under their kind's heading, without the folder
        match found {
            Some(_) if count == 0 => return,
            Some(_) => crate::view::kind_heading(ui, "Favourites", count),
            None if !self.browser_folder(ui, "Favourites", count, false) => return,
            None => {}
        }
        let mut act = None;
        if let Some(found) = found {
            for index in found {
                self.favourite_row(ui, *index, IN_FOLDER, &[], 1, &mut act);
            }
        } else if self.favourites.is_empty() {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(10, 6)).show(ui, |ui| {
                crate::widgets::note(ui, "Looks you mark with Favourite, in Jam or a clip’s menu, are kept here.");
            });
        }
        for folder in if found.is_none() { self.favourite_folders() } else { Vec::new() } {
            // a folder of one is a plain row
            let alone = folder.count() == 1;
            let open = alone || self.favourites_open.contains(&folder.key);
            if !alone {
                let name = folder.name();
                let response = browser_row(ui, IN_FOLDER, &name, Color32::TRANSPARENT, false, &folder.count().to_string(), DIM);
                let (icon, size) = if open { (Icon::Down, Vec2::new(8.0, 5.0)) } else { (Icon::Right, Vec2::new(5.0, 8.0)) };
                let at = Pos2::new(response.rect.left() + 19.0 + IN_FOLDER, response.rect.center().y);
                icon.paint(ui.painter(), Rect::from_center_size(at, size), MUTE);
                let response = response.hint_with(ui, || {
                    let body = "Holds the favourites shaped first by this effect, newest first. Tone, colour and glow are left \
                                out of the names.";
                    Info::new(info::literal(&name), body).key("Click", "Fold or unfold")
                });
                if response.clicked() {
                    act = Some(Act::Fold(folder.key));
                }
            }
            if !open {
                continue;
            }
            let (indent, common) = if alone { (IN_FOLDER, Vec::new()) } else { (IN_FOLDER * 2.0, folder.chain.clone()) };
            for row in &folder.rows {
                self.favourite_row(ui, row[0], indent, &common, row.len(), &mut act);
                // looks that differ only a little are one row until it is clicked
                if row.len() > 1 && self.favourites_open.contains(&alike_key(&self.favourites, row[0])) {
                    for index in &row[1..] {
                        self.favourite_row(ui, *index, indent + IN_FOLDER, &common, 1, &mut act);
                    }
                }
            }
        }
        match act {
            Some(Act::Fold(key)) => {
                if !self.favourites_open.remove(&key) {
                    self.favourites_open.insert(key);
                }
            }
            Some(Act::Unfavourite(index)) if index < self.favourites.len() => {
                let clip = self.favourites[index].clip.clone();
                self.favourite(&clip, "", "", None);
            }
            Some(Act::Jam(index)) => {
                if let Some(favourite) = self.favourites.get(index) {
                    let (clip, label) = (favourite.clip.clone(), format!("Favourite: {}", favourite.title(&[])));
                    self.jam.on = true;
                    self.jam_take(8, clip, label, show, true);
                }
            }
            _ => {}
        }
    }

    /// One favourite's row; `alike` is how many near-duplicates it stands for.
    fn favourite_row(&mut self, ui: &mut Ui, index: usize, indent: f32, common: &[String], alike: usize, act: &mut Option<Act>) {
        let Some(favourite) = self.favourites.get(index) else { return };
        if self.renaming.as_ref().is_some_and(|(what, _)| *what == Rename::Favourite(index)) {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), egui::Sense::hover());
            let left = Pos2::new(rect.left() + 33.0 + indent, rect.center().y - 8.0);
            let field = Rect::from_min_max(left, Pos2::new(rect.right() - 8.0, rect.center().y + 8.0));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field));
            return self.rename_field(&mut child, field.width());
        }
        let (title, whole) = (favourite.title(common), favourite.title(&[]));
        let swatch = swatch(&favourite.clip);
        let side = if alike > 1 { format!("×{alike}") } else { String::new() };
        let look = favourite.clip.clone();
        let response = browser_row(ui, indent, &title, swatch, false, &side, DIM);
        response.dnd_set_drag_payload(Drag::Favourite(index));
        let mut rename = false;
        menu::context(&response, |ui| {
            if menu::item(ui, "Open in Jam", "", "Puts the look live on the selected layer, in Jam, so its tiles start from it.") {
                *act = Some(Act::Jam(index));
            }
            rename = menu::item(ui, "Rename", "", "Gives the favourite a name of your own; an empty one brings back what it is.");
            menu::separator(ui);
            if menu::danger(ui, "Unfavourite", "", "Takes the look out of your favourites.") {
                *act = Some(Act::Unfavourite(index));
            }
        });
        if rename {
            self.renaming = Some((Rename::Favourite(index), whole.clone()));
        }
        let response = response.hint_with(ui, || {
            let info = Info::new(info::literal(&whole), info::literal(&crate::jam::summary(&look))).key("Drag", "Place the whole look");
            let info = if alike > 1 { info.key("Click", format!("Show all {alike} alike")) } else { info };
            Info { look: Some(look), ..info.key("Right-click", "Menu") }
        });
        if response.clicked() && alike > 1 {
            *act = Some(Act::Fold(alike_key(&self.favourites, index)));
        }
    }
}

/// What the fold state of a row of near-duplicates goes by: its first look's time, kept apart
/// from the folders' keys.
fn alike_key(of: &[Favourite], index: usize) -> u64 {
    of.get(index).map_or(0, |favourite| !favourite.when)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The user's favourites of 2026-11-16 (177 looks from one evening of Jam), without show names.
    pub(crate) fn fixture() -> Vec<Favourite> {
        serde_json::from_str(include_str!("../fixtures/favourites.json")).expect("the fixture reads")
    }

    #[test]
    fn the_users_favourites_fold_into_a_few_lineages() {
        let of = fixture();
        let found = lineages(&of);
        assert_eq!(found.iter().map(Group::count).sum::<usize>(), of.len(), "every look is in one lineage");
        assert!(found.len() < 20, "{} lineages", found.len());
        let biggest = found.iter().max_by_key(|lineage| lineage.count()).unwrap();
        assert_eq!(biggest.count(), 74);
        assert!(biggest.chain.iter().any(|kind| kind == "Thermal"), "{:?}", biggest.chain);
        // newest lineage first, newest look first inside
        assert_eq!(found[0].rows[0][0], of.len() - 1);
        assert!(found.iter().all(|lineage| lineage.rows.iter().map(|row| row[0]).is_sorted_by(|a, b| a > b)));
        assert!(found.iter().flat_map(|lineage| &lineage.rows).all(|row| row.is_sorted_by(|a, b| a > b)));
    }

    #[test]
    fn the_browser_files_the_users_favourites_by_main_effect_and_names_rows_without_the_finish() {
        let of = fixture();
        let folders = by_effect(&of);
        assert_eq!(folders.iter().map(Group::count).sum::<usize>(), of.len(), "every look is in one folder");
        assert!(folders.iter().map(Group::count).is_sorted_by(|a, b| a >= b), "fullest first");
        assert!(folders.iter().all(|folder| folder.chain.len() <= 1));
        for folder in &folders {
            for index in folder.rows.iter().flatten() {
                let title = of[*index].title(&folder.chain);
                assert!(!["Exposure", "Bloom", "Colourise", "Thermal"].iter().any(|finish| title.contains(finish)), "{title}");
                // a row leaves its folder's effect out of its name
                assert!(folder.chain.iter().all(|main| !title.contains(main.as_str())), "{title} in {}", folder.name());
            }
        }
        // newest look first inside
        assert!(folders.iter().all(|folder| folder.rows.iter().map(|row| row[0]).is_sorted_by(|a, b| a > b)));
    }

    #[test]
    fn near_duplicates_share_a_row_and_a_search_reads_the_whole_look() {
        let mut clip = Clip::new("Plasma");
        clip.effects.push(engine::Effect::new("Hue").unwrap());
        let mut close = clip.clone();
        close.params[0].value += 0.05;
        let mut far = clip.clone();
        far.params.iter_mut().for_each(|param| param.value = 1.0 - param.value);
        let kick = engine::Modulation {
            source: engine::Source::Kick,
            amount: 0.5,
            shape: engine::Shape::Sine,
            beats: 1.0,
            gate: 0.0,
            ..Default::default()
        };
        far.params[0].modulation = Some(kick);
        let mut of = Vec::new();
        for look in [&clip, &close, &far, &Clip::new("Tunnel")] {
            toggle(&mut of, look, "Jam", "", None);
        }
        // one shared effect makes no lineage: each stands alone
        assert_eq!(lineages(&of).len(), 4);
        // a pick from another favourite does, whatever the look before was called in the deck
        let pick = |before: &Clip| Pick { before: before.clone(), after: None, change: String::new(), heat: 0.3, colour: 0.3, light: 0.0 };
        of[1].pick = Some(pick(&clip));
        of[2].pick = Some(pick(&Clip { name: Some("Jam".into()), ..close.clone() }));
        let rows: Vec<Vec<Vec<usize>>> = lineages(&of).into_iter().map(|lineage| lineage.rows).collect();
        assert_eq!(rows, [vec![vec![3]], vec![vec![2], vec![1, 0]]]);
        assert!(of[2].matches("kick plasma") && of[2].matches("HUE") && !of[0].matches("kick"));
        of[0].name = Some("Warm one".into());
        assert!(of[0].matches("warm") && of[0].title(&[]) == "Warm one" && of[1].title(&[]) == "Plasma");
    }

    #[test]
    fn a_second_toggle_takes_a_favourite_back_and_names_do_not_count() {
        let mut of = Vec::new();
        let mut clip = Clip::new("Plasma");
        clip.name = Some("Jam".into());
        assert!(toggle(&mut of, &clip, "Jam", "Night", None));
        assert_eq!(of[0].clip.name, None);
        assert_eq!(find(&of, &Clip { name: Some("Other".into()), ..clip.clone() }), Some(0));
        assert!(!toggle(&mut of, &clip, "Classic", "Night", None));
        assert!(of.is_empty());
    }

    #[test]
    fn a_pick_is_kept_only_while_the_live_look_is_still_it() {
        let before = Clip::new("Tunnel");
        let after = Clip::new("Plasma");
        let pick = |after: &Clip| Pick {
            before: before.clone(),
            after: Some(after.clone()),
            change: "Tunnel → Plasma".into(),
            heat: 0.35,
            colour: 0.3,
            light: 0.0,
        };
        let mut of = Vec::new();
        toggle(&mut of, &after, "Jam", "", Some(pick(&after)));
        assert!(of[0].pick.is_some());
        let mut moved = after.clone();
        moved.params[0].value = 0.9;
        toggle(&mut of, &moved, "Jam", "", Some(pick(&after)));
        assert!(of[1].pick.is_none(), "changed by hand since the pick");
    }
}
