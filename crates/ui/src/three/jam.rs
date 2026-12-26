//! 3D Jam's tiles: the picked source
//! with one thing changed, eight times. Worked out again every frame from (the object, a seed, Heat,
//! the locks, the mapped values), as Perform's Jam works its tiles out from a clip, so nothing is
//! cached. Pure: no window, no show.
//!
//! Every random choice of a tile draws from a stream of its own (tile, change, what for), and presets
//! and rows are chosen before any value is read, so a value moved by a fader or a mapped controller
//! leaves the tiles' kinds and presets where they were instead of reshuffling them under the pointer.
//!
//! shortcut: no taste steering, profile, log, favourites or measured strengths (`jam::STRENGTH` is
//! per generator value; presets have none), no looks thread; upgrade when the user has marked tiles
//! and says which are duds (then a sheet like `jam_sheets`).

use super::{ALONE, VIEWED};
use crate::App;
use crate::controls::Target;
use crate::graph::Rng;
use crate::info::{Hint, Info};
use crate::style::*;
use crate::widgets::{Button, Value};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};
use engine::{Body, Child, Clip, Object, PresetKind, Reading, Show, preset, presets};

mod change;
#[cfg(test)]
mod tests;

use change::*;

/// What a tile changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Another body: a common shape, a crazy one or a Generative.
    Shape,
    /// A row added or swapped: Animate, Deform (never a Clone), Surface, Light, Post-Processing.
    Effects,
    /// The values of rows already there, and the body's own value.
    Tweak,
    /// Modulation: an LFO or a Random glide (mild), the drums (bold) on one value.
    Motion,
}

impl Kind {
    /// In Perform's order (Source, Effects, Shape, Motion), which names them by what they change in 3D:
    /// its Shape would read as the body here, so moving values is Tweak (user, 2026-11-19).
    pub(crate) const ALL: [Kind; 4] = [Kind::Shape, Kind::Effects, Kind::Tweak, Kind::Motion];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Kind::Shape => "Shape",
            Kind::Effects => "Effects",
            Kind::Tweak => "Tweak",
            Kind::Motion => "Motion",
        }
    }

    /// Perform's Jam's colour for the kind in the same places (Source, Effects, Shape, Motion).
    fn colour(self) -> Color32 {
        match self {
            Kind::Shape => GEN,
            Kind::Effects => FX,
            Kind::Tweak => OUT,
            Kind::Motion => focus(),
        }
    }

    fn about(self) -> &'static str {
        match self {
            Kind::Shape => {
                "Swaps the shape for another: mild of its own kind (common, crazy, Generative), bold of another. \
                 Text and SVGs keep their words and drawing: mild changes the Depth, bold the font or the bevel. \
                 Models keep theirs."
            }
            Kind::Effects => "Adds a row that moves, reshapes or restyles the object, or swaps one for another of its kind.",
            Kind::Tweak => "Moves values of rows already there: Mutate a few a little, Dice one row all the way, or the shape's own value.",
            Kind::Motion => "Sets one value moving to the music or an LFO.",
        }
    }
}

/// What each tile changes, in reading order without the middle one: Perform's `jam::TILES` with
/// the kinds in the places of theirs, so a hand that plays Perform's Jam reaches the same keys. The flag is the bolder of the kind's two (the edge; the corner is mild).
const TILES: [(Kind, bool); 8] = [
    (Kind::Shape, false),
    (Kind::Shape, true),
    (Kind::Effects, false),
    (Kind::Tweak, true),
    (Kind::Effects, true),
    (Kind::Tweak, false),
    (Kind::Motion, true),
    (Kind::Motion, false),
];

/// At most this many rows of a kind before Effects swaps one instead of adding. Guesses, untried:
/// past them a shape reads as a tangle.
const CAPS: [(PresetKind, usize); 3] = [(PresetKind::Animate, 3), (PresetKind::Deform, 3), (PresetKind::Post, 2)];

/// A tile: the object as the pick would leave it, what kind of change it is and what it says.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Variant {
    pub object: Object,
    pub kind: Kind,
    /// Every change, "; " between them.
    pub label: String,
    /// The tile's own change, for its label row (`label` lists the rest in the Info View).
    pub short: String,
    /// The pick builds a new mesh (the body's Shape or Seed), so it can't glide and the tile's
    /// picture waits for the mesh.
    pub mesh: bool,
    /// The tile that takes something away (key 2 once the tree has three rows): a row dropped or a
    /// modulation stilled, so a tangled shape always has a simpler neighbour.
    pub less: bool,
}

/// New rows in a tile carry an id of this range (tile × 16 + its count down from here) until the pick
/// gives them fresh ones (`landed`): the tiles are made every frame, and `Show::fresh_id` there would
/// use ids up and give the same tile new ids each frame (a Spin's turn is kept by id). Below the 3D
/// tab's own (`VIEWED` and down: the drawer's tiles, `VIEWED - 200` the New panel's shapes).
const PLACEHOLDERS: u32 = VIEWED - 1000;

fn placeholder(tile: usize, slot: usize) -> u32 {
    PLACEHOLDERS - (tile * 16 + slot) as u32
}

fn is_placeholder(id: u32) -> bool {
    (PLACEHOLDERS - 8 * 16..=PLACEHOLDERS).contains(&id)
}

/// The tile's object as it lands in the show: its new rows get ids of their own.
pub(crate) fn landed(mut object: Object) -> Object {
    for child in object.children.iter_mut().filter(|child| is_placeholder(child.id)) {
        child.id = Show::fresh_id();
    }
    object
}

/// `tile` as `landed` left it in `now`: the same, its new rows under the ids they got (for tests).
#[cfg(test)]
pub(crate) fn landed_like(tile: &Object, now: &Object) -> Object {
    let mut tile = tile.clone();
    for (child, landed) in tile.children.iter_mut().zip(&now.children) {
        if is_placeholder(child.id) {
            child.id = landed.id;
        }
    }
    tile
}

/// 3D Jam's state, never saved, as the rest of the tab's: Heat and the locks are how this night is played.
pub struct State {
    /// Jam shows in place of the view and the drawer.
    pub on: bool,
    pub heat: f32,
    /// Perform's Jam's Colour, -1..1 (`Round::colour`): a mood the tiles' choices lean by.
    pub colour: f32,
    /// By `Kind::ALL`.
    pub locks: [bool; 4],
    /// The round's seed: a pick and a Reroll each take a new one (`turn`), so a value moved by hand or by
    /// a mapped controller keeps the tiles (a hash of the source would reshuffle them under the pointer).
    pub seed: u64,
    /// The last seed handed out: Back and ⌘Z set `seed` to an older round's, and the next new one must
    /// not be a round just turned down.
    turned: u64,
    /// The rows the last pick added or changed, by id: a "jam" tag after their name in the tree until
    /// the next pick or a hand edit (user, 2026-11-23: the violet edge it had read as picked).
    pub touched: Vec<u32>,
    /// The object as the last pick left it: once it differs (a hand edit), `touched` is cleared.
    pub(super) after: Option<Object>,
    /// The rounds a pick or a Reroll left, oldest first, for Back (at most `ROUNDS` a source). ⌘Z,
    /// bringing an object back, finds its round here or in `ahead` and brings its eight tiles back too.
    trail: Vec<Been>,
    /// The rounds Back left, for Forward; a pick or a Reroll empties the source's.
    ahead: Vec<Been>,
    /// Back (-1) or Forward (1) asked by a mapped control, done where the show is (`three_jam_follow`).
    going: Option<i8>,
    /// The picked object as it was last frame, to see it change.
    was: Option<Object>,
}

/// A round to come back to: the source (by id) as it was and the seed its tiles had.
struct Been {
    id: u32,
    object: Object,
    seed: u64,
}

impl Default for State {
    fn default() -> State {
        State {
            on: false,
            heat: 0.5,
            colour: 0.0,
            locks: [false; 4],
            seed: 0,
            turned: 0,
            touched: Vec::new(),
            after: None,
            trail: Vec::new(),
            ahead: Vec::new(),
            going: None,
            was: None,
        }
    }
}

/// Rounds kept to come back to a source, as Perform's Jam's trail.
const ROUNDS: usize = 64;

impl State {
    /// A seed never handed out before, for the next round.
    fn turn(&mut self) {
        self.turned += 1;
        self.seed = self.turned;
    }

    /// Another show came in (`App::loaded`): ids repeat across shows, so nothing of the old one's rounds
    /// may come back in it.
    pub(crate) fn forget(&mut self) {
        (self.trail, self.ahead, self.touched) = (Vec::new(), Vec::new(), Vec::new());
        (self.after, self.was, self.going) = (None, None, None);
    }

    /// The round on offer for `object` is left (a pick or a Reroll): onto its trail, and Forward's ends.
    fn leave(&mut self, object: &Object) {
        self.trail.push(Been { id: object.id, object: object.clone(), seed: self.seed });
        let mine = self.trail.iter().filter(|been| been.id == object.id).count();
        if mine > ROUNDS
            && let Some(oldest) = self.trail.iter().position(|been| been.id == object.id)
        {
            self.trail.remove(oldest);
        }
        self.ahead.retain(|been| been.id != object.id);
    }

    /// Whether Back (`back`) or Forward has a round of source `id` to go to.
    pub(crate) fn can_go(&self, id: u32, back: bool) -> bool {
        (if back { &self.trail } else { &self.ahead }).iter().any(|been| been.id == id)
    }
}

/// The tiles' pictures under `output::CLIP_SLOT`: the drawer's numbers, free while Jam hides the
/// drawer (`ALONE + 1` on); the eight, then the middle one. Below `NEW_TILES`.
const PICTURES: usize = ALONE + 1;

/// The bar's height under the grid: two rows.
const BAR: f32 = ROW * 2.0 + 4.0 + 12.0;

/// The id a tile's copy of the object is drawn under (`VIEWED - 100` down): none the show has, the
/// drawer's (`VIEWED - 1` down) or New's (`VIEWED - 200` down).
fn picture_id(tile: usize) -> u32 {
    VIEWED - 100 - tile as u32
}

const LABEL: f32 = 20.0;
const GAP: f32 = 4.0;

impl App {
    /// The values of object `id` a mapping drives, by (child id, value; None for the object's own).
    fn three_jam_kept(&self, show: &Show, id: u32) -> Vec<(Option<u32>, usize)> {
        let Some(place) = show.objects.iter().position(|object| object.id == id) else { return Vec::new() };
        let object = &show.objects[place];
        self.mappings
            .iter()
            // a modulator's knob too: a tile that stilled its value would leave the knob dead
            .filter_map(|mapping| match mapping.target.of_value() {
                Target::ObjectValue { object: at, child, param } if at == place => match child {
                    None => Some((None, param)),
                    Some(row) => object.children.get(row).map(|child| (Some(child.id), param)),
                },
                _ => None,
            })
            .collect()
    }

    /// The eight tiles of the picked object, as this frame shows them.
    pub(crate) fn three_jam_tiles(&self, show: &Show) -> Vec<Variant> {
        let Some(object) = self.three.picked.and_then(|id| show.object(id)) else { return Vec::new() };
        let jam = &self.three.jam;
        let kept = self.three_jam_kept(show, object.id);
        variants_in(object, jam.seed, jam.heat, jam.colour, jam.locks, &kept)
    }

    /// Each frame, before drawing: Back or Forward asked by a control; then a picked object that
    /// changed since the last frame and is one a round had (⌘Z) gets that round's seed back; a hand
    /// edit after a pick ends its violet edges.
    pub(super) fn three_jam_follow(&mut self, show: &mut Show) {
        if let Some(way) = self.three.jam.going.take() {
            self.three_jam_go(way < 0, show);
        }
        let current = self.three.picked.and_then(|id| show.object(id));
        let jam = &mut self.three.jam;
        if jam.was.as_ref() == current {
            return;
        }
        if let Some(current) = current
            && let Some(been) = jam.trail.iter().chain(&jam.ahead).rev().find(|been| been.id == current.id && been.object == *current)
        {
            jam.seed = been.seed;
        }
        if jam.after.as_ref() != current {
            (jam.after, jam.touched) = (None, Vec::new());
        }
        jam.was = current.cloned();
    }

    /// Pick tile `tile`: the picked source becomes it, in place (Decided 1), one Perform undo step;
    /// the row it added or changed is picked in the tree, and eight new tiles come round it.
    pub(crate) fn three_jam_pick(&mut self, tile: usize, show: &mut Show) {
        let Some(variant) = self.three_jam_tiles(show).into_iter().nth(tile) else { return };
        let Some(object) = self.three.picked.and_then(|id| show.object_mut(id)) else { return };
        let before = object.clone();
        let landed = landed(variant.object);
        let touched: Vec<u32> = landed
            .children
            .iter()
            .filter(|child| before.children.iter().find(|old| old.id == child.id) != Some(*child))
            .map(|child| child.id)
            .collect();
        *object = landed.clone();
        let jam = &mut self.three.jam;
        jam.leave(&before);
        jam.turn();
        (jam.after, jam.was) = (Some(landed.clone()), Some(landed));
        if let Some(first) = touched.first() {
            self.three.child = Some(*first);
        }
        self.three.jam.touched = touched;
        self.three_jam_fades(show, &before);
    }

    /// Every layer playing source `before.id` comes from `before` to the show's object with its own
    /// transition (Decided 5, 7): a glide where the change can glide, else its two pictures mixing, a
    /// cut on a layer set to Cut. Jam picks, Back and Forward only: a hand edit stays instant (Decided 6).
    fn three_jam_fades(&self, show: &mut Show, before: &Object) {
        let Some(after) = show.object(before.id).cloned() else { return };
        let now = self.signals();
        for layer in &mut show.layers {
            let Some(clip) = layer.live().filter(|clip| clip.object == Some(before.id)).cloned() else { continue };
            let transition = layer.transition_to(Some(&clip));
            let running = layer.fade.take();
            layer.fade =
                (!transition.cuts()).then(|| engine::Fade::of_object(running, &clip, layer.clock, transition, (before, &after), &now));
        }
    }

    /// How a pick of `variant` would come in where the source plays, in words for its Info text.
    fn three_jam_arrives(show: &Show, object: &Object, variant: &Variant) -> String {
        let Some(layer) = show.layers.iter().find(|layer| layer.live().is_some_and(|clip| clip.object == Some(object.id))) else {
            return "It plays on no layer yet.".into();
        };
        let transition = layer.transition_to(layer.live());
        if transition.cuts() {
            format!("On {} it cuts, as the layer's transition is Cut.", layer.name)
        } else if engine::morph_object(object, &variant.object, 0.5).is_some() {
            format!("On {} it glides there over {}.", layer.name, transition.time())
        } else {
            format!("On {} it comes in with the layer's transition, {}.", layer.name, transition.label())
        }
    }

    /// Eight other tiles of the same source; the source does not change. The round left goes on the
    /// trail, so Back shows it again.
    pub(crate) fn three_jam_reroll(&mut self) {
        let jam = &mut self.three.jam;
        // the source as this frame began: a Reroll changes nothing in it
        if let Some(object) = jam.was.clone() {
            jam.leave(&object);
        }
        jam.turn();
    }

    /// Back (`back`) or Forward: the source as that round had it, with its eight tiles (Decided 8). The
    /// source changing is an edit, so ⌘Z undoes a Back as any edit.
    pub(crate) fn three_jam_go(&mut self, back: bool, show: &mut Show) {
        let Some(object) = self.three.picked.and_then(|id| show.object_mut(id)) else { return };
        let before = object.clone();
        let jam = &mut self.three.jam;
        let (from, to) = if back { (&mut jam.trail, &mut jam.ahead) } else { (&mut jam.ahead, &mut jam.trail) };
        let Some(at) = from.iter().rposition(|been| been.id == object.id) else { return };
        let been = from.remove(at);
        to.push(Been { id: object.id, object: object.clone(), seed: jam.seed });
        *object = been.object.clone();
        jam.seed = been.seed;
        (jam.was, jam.after, jam.touched) = (Some(been.object), None, Vec::new());
        // it comes in as a pick does
        self.three_jam_fades(show, &before);
    }

    /// A Jam control (`Target::Jam`) while the 3D tab shows its Jam: Heat, the locks, Reroll and the
    /// switch act on it; false for one it leaves to Perform's.
    pub(crate) fn three_jam_control(&mut self, control: crate::controls::JamControl, value: f32) -> bool {
        use crate::controls::JamControl as C;
        if !(self.three.jam.on && self.workspace == crate::Workspace::ThreeD) {
            return false;
        }
        let pressed = value > 0.5;
        match control {
            C::Heat => self.three.jam.heat = value.clamp(0.0, 1.0),
            // a 0..1 input spread over -1..1, as Perform's
            C::Colour => self.three.jam.colour = (value * 2.0 - 1.0).clamp(-1.0, 1.0),
            C::Lock(kind) if kind < 4 => {
                if pressed {
                    self.three.jam.locks[kind] = !self.three.jam.locks[kind];
                }
            }
            C::Reroll => {
                if pressed {
                    self.three_jam_reroll();
                }
            }
            C::Toggle => {
                if pressed {
                    self.three.jam.on = false;
                }
            }
            C::Back | C::Forward => {
                if pressed {
                    self.three.jam.going = Some(if control == C::Back { -1 } else { 1 });
                }
            }
            _ => return false,
        }
        true
    }

    /// Edit | Jam, at the right end of `ui` (laid out right to left): the View strip's end in Edit and
    /// in Jam, so the switch never moves (user, 2026-11-20: it had gone to the Jam bar at the bottom).
    pub(super) fn three_jam_switch(&mut self, ui: &mut Ui, height: f32) {
        let picked = crate::widgets::segmented_sized(ui, &["Edit", "Jam"], usize::from(self.three.jam.on), None, height);
        if let Some(picked) = picked {
            self.three.jam.on = picked == 1;
        }
        crate::info::over(ui, ui.min_rect(), || crate::info::text("3d-jam"));
    }

    /// Jam in place of the view and the drawer (approved board), under the View strip: the source in
    /// the middle of eight tiles, as Perform's 3 × 3, then the bar.
    pub(super) fn three_jam(&mut self, ui: &mut Ui, show: &mut Show) {
        let Some(object) = self.three.picked.and_then(|id| show.object(id)).cloned() else { return };
        // the grid: 16:9 pictures as wide as the column allows, centred in its height as Perform's
        let tiles = self.three_jam_tiles(show);
        let room_width = ui.available_width() - 16.0;
        let tile_width = (room_width - 2.0 * GAP) / 3.0;
        let natural = tile_width * 9.0 / 16.0 + LABEL;
        // stacked columns scroll, so the grid takes its own height there; the window says, not the
        // column (864 wide at 1440, which read as narrow and left the grid short of the column)
        let narrow = ui.ctx().content_rect().width() < NARROW;
        let room_height = if narrow { natural * 3.0 + 2.0 * GAP + 16.0 } else { (ui.available_height() - BAR).max(natural + 16.0) };
        let (room, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), room_height), Sense::hover());
        let room = room.shrink(8.0);
        let tile_height = natural.min((room.height() - 2.0 * GAP) / 3.0).max(LABEL + 24.0);
        let top = room.center().y - (tile_height * 3.0 + GAP * 2.0) / 2.0;
        let mut picked = None;
        for place in 0..9 {
            let min = Pos2::new(room.left() + (place % 3) as f32 * (tile_width + GAP), top + (place / 3) as f32 * (tile_height + GAP));
            let rect = Rect::from_min_size(min, Vec2::new(tile_width, tile_height));
            if place == 4 {
                self.three_jam_live(ui, show, rect, &object);
                continue;
            }
            let tile = place - usize::from(place > 4);
            let Some(variant) = tiles.get(tile) else { continue };
            // the column keys and pads pick the tiles while Jam shows, so a tile maps as its column
            let arrives = Self::three_jam_arrives(show, &object, variant);
            if self.three_jam_tile(ui, rect, tile, variant, &arrives) && !self.map_spot(ui, rect, Target::Column(tile), show) {
                picked = Some(tile);
            }
        }
        if let Some(tile) = picked {
            self.three_jam_pick(tile, show);
        }
        let width = ui.available_width();
        // under the grid as Perform's Jam, in two rows as its: playing it (Heat, the transition, Reroll),
        // then the locks with Back and Forward; the switch stays in the View strip above
        let (bar, _) = ui.allocate_exact_size(Vec2::new(width, BAR), Sense::hover());
        ui.painter().rect_filled(bar, 0.0, PANEL);
        ui.painter().hline(bar.x_range(), bar.top() + 0.5, Stroke::new(1.0, LINE));
        let inner = bar.shrink2(Vec2::new(8.0, 6.0));
        let rows = [
            Rect::from_min_size(inner.min, Vec2::new(inner.width(), ROW)),
            Rect::from_min_max(inner.min + Vec2::new(0.0, ROW + 4.0), inner.max),
        ];
        let row = |ui: &mut Ui, rect: Rect, layout: egui::Layout| {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
            child.spacing_mut().item_spacing.x = 4.0;
            child
        };
        let mut left = row(ui, rows[0], egui::Layout::left_to_right(egui::Align::Center));
        let heat = Value::new("Heat", &mut self.three.jam.heat, 0.0..=1.0).default(0.5).show(&mut left, 120.0).hint(ui, "3d-heat");
        self.map_spot(ui, heat.rect, Target::Jam(crate::controls::JamControl::Heat), show);
        let colour =
            Value::new("Colour", &mut self.three.jam.colour, -1.0..=1.0).default(0.0).signed().show(&mut left, 120.0).hint(ui, "3d-colour");
        self.map_spot(ui, colour.rect, Target::Jam(crate::controls::JamControl::Colour), show);
        left.add_space(8.0);
        // the transition of the layers playing the source, as Perform's Jam shows its layer's: every
        // pick comes in through it. Shown as the first one has it; an edit goes to all of them.
        let plays = |layer: &engine::Layer| layer.live().is_some_and(|clip| clip.object == Some(object.id));
        if let Some(first) = show.layers.iter().find(|layer| plays(layer)) {
            if let Some(edit) = crate::transitions::compact(&mut left, &first.transition, 112.0, false) {
                for layer in show.layers.iter_mut().filter(|layer| plays(layer)) {
                    edit.apply(&mut layer.transition, &mut layer.side);
                }
            }
        } else {
            left.label(egui::RichText::new("No layer plays it: picks change it at once").color(DIM).size(12.0)).hint(ui, "3d-transition");
        }
        let mut right = row(ui, rows[0], egui::Layout::right_to_left(egui::Align::Center));
        let reroll = Button::new("Reroll").key("R").show(&mut right).hint(ui, "3d-reroll");
        if !self.map_spot(ui, reroll.rect, Target::Jam(crate::controls::JamControl::Reroll), show) && reroll.clicked() {
            self.three_jam_reroll();
        }
        let mut locks = row(ui, rows[1], egui::Layout::left_to_right(egui::Align::Center));
        locks.label(caps("Lock"));
        for (index, kind) in Kind::ALL.into_iter().enumerate() {
            // the kind's square on its lock: the bar is the grid's colour key (approved board); it sits past
            // the toggle's lamp (left + 5 to 8)
            let text = locks.painter().layout_no_wrap(kind.name().into(), body(12.0), FG).size().x;
            let lock = Button::new(kind.name()).width(text + 44.0).toggle(self.three.jam.locks[index]).show(&mut locks);
            let square = Rect::from_center_size(Pos2::new(lock.rect.left() + 16.0, lock.rect.center().y), Vec2::splat(7.0));
            locks.painter().rect_filled(square, 0.0, kind.colour());
            let lock = lock.hint_with(ui, || {
                Info::new(
                    format!("Lock {}", kind.name()),
                    format!("{} Locked, no tile does that; its two tiles go to the kinds still free.", kind.about()),
                )
                .key("Click", "Toggle")
            });
            if !self.map_spot(ui, lock.rect, Target::Jam(crate::controls::JamControl::Lock(index)), show) && lock.clicked() {
                self.three.jam.locks[index] = !self.three.jam.locks[index];
            }
        }
        let mut ways = row(ui, rows[1], egui::Layout::right_to_left(egui::Align::Center));
        for back in [false, true] {
            let (name, control) =
                if back { ("Back", crate::controls::JamControl::Back) } else { ("Forward", crate::controls::JamControl::Forward) };
            let button = Button::new(name)
                .enabled(self.three.jam.can_go(object.id, back))
                .show(&mut ways)
                .hint(ui, if back { "3d-back" } else { "3d-forward" });
            if !self.map_spot(ui, button.rect, Target::Jam(control), show) && button.clicked() {
                self.three_jam_go(back, show);
            }
        }
    }

    /// The middle tile: the picked source as it is now, always moving, with Perform's violet edge;
    /// LIVE while a layer plays it.
    fn three_jam_live(&mut self, ui: &mut Ui, show: &Show, rect: Rect, object: &Object) {
        let response = ui.interact(rect, ui.scope_id().with("3d jam live"), Sense::hover());
        let picture = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.bottom() - LABEL));
        let copy = Object { id: picture_id(8), ..object.clone() };
        {
            let mut wanted = self.wanted.borrow_mut();
            wanted.clips.push((PICTURES + 8, Clip::of_object(&copy)));
            // the View strip's triangles, which in Jam are the source's as this tile draws it
            wanted.triangles_of = Some(copy.id);
            wanted.objects.push(copy);
        }
        crate::widgets::thumbnail(ui, picture, self.shown_picture((output::CLIP_SLOT, PICTURES + 8)), Color32::WHITE);
        let painter = ui.painter();
        let label = Rect::from_min_max(Pos2::new(rect.left(), picture.bottom()), rect.max);
        painter.rect_filled(label, 0.0, GROUND);
        crate::icons::Icon::Play.paint(
            painter,
            Rect::from_center_size(Pos2::new(label.left() + 9.0, label.center().y), Vec2::new(6.0, 7.0)),
            focus(),
        );
        let rows = object.children.len();
        let said = format!("{}, {rows} {}", object.name, if rows == 1 { "row" } else { "rows" });
        painter.with_clip_rect(label.shrink(1.0)).text(
            Pos2::new(label.left() + 18.0, label.center().y),
            Align2::LEFT_CENTER,
            said,
            body(11.0),
            FG,
        );
        let live = show.layers.iter().any(|layer| layer.live().is_some_and(|clip| clip.object == Some(object.id)));
        if live {
            crate::jam::tag(painter, rect, "LIVE", FG);
        }
        painter.rect_stroke(rect, 0.0, Stroke::new(2.0, focus()), StrokeKind::Inside);
        response.hint_with(ui, || {
            let plays = if live { " It plays on a layer: a pick comes in there with that layer's transition." } else { "" };
            Info::new(&object.name, format!("The source as it is now, with the eight tiles round it.{plays}"))
        });
    }

    /// One of the eight: its picture, key chip, kind tag and label (Perform's tile without the vibe
    /// and the votes). True when it was clicked.
    fn three_jam_tile(&mut self, ui: &mut Ui, rect: Rect, tile: usize, variant: &Variant, arrives: &str) -> bool {
        let response = ui.interact(rect, ui.scope_id().with(("3d jam tile", tile)), Sense::click());
        let hot = response.hovered() || response.has_focus();
        let picture = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.bottom() - LABEL));
        let copy = Object { id: picture_id(tile), ..variant.object.clone() };
        // eight live copies of a heavy source cost the output its frame rate (user, 2026-11-19): at Live
        // they take turns, two a preview, and the hovered one moves at the full rate
        let live = self.prefs.thumbnails_3d == crate::files::Thumbnails::Live;
        let setting = if live { crate::files::Thumbnails::Hover } else { self.prefs.thumbnails_3d };
        let shown = self.clip_picture_as((setting, live), ui, PICTURES + tile, Clip::of_object(&copy), Some(copy), picture);
        crate::widgets::thumbnail(ui, picture, shown, Color32::WHITE);
        let painter = ui.painter();
        let label = Rect::from_min_max(Pos2::new(rect.left(), picture.bottom()), rect.max);
        painter.rect_filled(label, 0.0, GROUND);
        let colour = variant.kind.colour();
        let square = Rect::from_center_size(Pos2::new(label.left() + 9.0, label.center().y), Vec2::splat(7.0));
        // the tile that takes away: a hollow square and LESS in place of the kind (approved board)
        if variant.less {
            painter.rect_stroke(square, 0.0, Stroke::new(1.0, DIM), StrokeKind::Inside);
        } else {
            painter.rect_filled(square, 0.0, colour);
        }
        let mut text = label.shrink(1.0);
        // a pick that builds a mesh: a small cube at the label row's end (approved board)
        if variant.mesh {
            let cube = Rect::from_center_size(Pos2::new(label.right() - 10.0, label.center().y), Vec2::splat(11.0));
            crate::icons::Icon::Cube.paint(painter, cube, MUTE);
            text.max.x = cube.left() - 4.0;
        }
        let more = variant.label.split("; ").count().saturating_sub(1);
        let said = if more > 0 { format!("{} +{more}", variant.short) } else { variant.short.clone() };
        painter.with_clip_rect(text).text(
            Pos2::new(label.left() + 18.0, label.center().y),
            Align2::LEFT_CENTER,
            said,
            body(11.0),
            if hot { FG } else { DIM },
        );
        crate::info::chip(painter, rect.min + Vec2::new(4.0, 4.0), &(tile + 1).to_string());
        if variant.less {
            crate::jam::tag(painter, rect, "LESS", DIM);
        } else {
            crate::jam::tag(painter, rect, &variant.kind.name().to_uppercase(), colour);
        }
        if hot {
            painter.rect_stroke(rect, 0.0, Stroke::new(1.0, LINE_STRONG), StrokeKind::Inside);
        }
        let name = format!("{}: {}", variant.kind.name(), variant.label);
        crate::widgets::reachable(ui, &response, || egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
        let response = response.hint_with(ui, || {
            let title = format!("{}: {}", variant.kind.name(), crate::info::literal(&variant.short));
            // a tile that changed more lists it all in place of what its kind does
            let text = match variant.label.strip_prefix(variant.short.as_str()).and_then(|rest| rest.strip_prefix("; ")) {
                Some(rest) => format!("With it: {}.", crate::info::literal(rest)),
                None if variant.less => "Something taken away: a row dropped or a value stilled, the way back to a simpler shape.".into(),
                None => variant.kind.about().to_string(),
            };
            let mesh = if variant.mesh { " Builds a new mesh." } else { "" };
            Info::new(title, format!("{text}{mesh} {arrives}")).key((tile + 1).to_string(), "Pick").key("⌘Z", "Undo the pick")
        });
        response.clicked()
    }
}
