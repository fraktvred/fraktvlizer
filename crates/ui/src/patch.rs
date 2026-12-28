//! The Patch workspace, after the Patch and PatchNew boards: the node library on the left, the
//! graph in the middle with the code of a picked shader node under it, and on the right the
//! monitor (Program, This patch, or a soloed node), the picked node's parameters and what the
//! patch shows in Perform. An empty patch offers New patch: blank, a template, or a clip converted.
//!
//! The graph is painted by hand on a canvas that pans and zooms (`PatchView`): a node is a box with
//! its category colour on top, labelled inputs on the left and `out` on the right, and up to two of
//! its values on it. Drag from `out` onto an input to wire, or into empty space to pick the next
//! node there (`Quick`); drop a node onto a wire to put it in between; drag on empty space to box
//! select, Space-drag to pan. What the editor does to the graph is in `graph.rs`; every edit goes
//! into the show and the engine recompiles the patch on the next frame.
use crate::App;
use crate::graph;
use crate::icons::Icon;
use crate::info::{self, Hint, Info};
use crate::menu;
use crate::params::param_with;
use crate::style::*;
use crate::widgets::{Button, Value, fuzzy, picker_sized, reachable, segmented_sized, strip, strip_named};
use eframe::egui::{self, Align2, Color32, Id, Key, Modifiers, Pos2, Rect, Role, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo};
use engine::{Clip, EFFECTS, GENERATORS, OUTPUT, Patch, SHADER, Show, Wire, check_patch};

mod ask;
mod canvas;
mod inspector;
mod menus;
mod new;
mod pane;
mod ramp;

pub use ask::ShaderAsk;
pub(crate) use pane::KEYS_TAG;

const NODE_WIDTH: f32 = 140.0;
/// How far apart a chain's nodes are placed, left edge to left edge.
const STEP: f32 = NODE_WIDTH + 36.0;
/// Undo steps kept by a history until Settings › Undo steps sets its `steps`.
pub const HISTORY: usize = 200;
/// The library's search field, which `/` focuses.
const FIND: &str = "find-node";
const HEAD: f32 = 22.0;
const PORT: f32 = 18.0;
/// The node's picture, under its header (the board's 72 px).
const PICTURE: f32 = 72.0;
/// Height of a value box on a node, with its gap.
const ON_NODE: f32 = 22.0;
/// Height of the error message drawn on a node whose shader does not compile.
const ERROR: f32 = 34.0;
/// How close to a port or a wire the pointer must be to count.
const REACH: f32 = 12.0;
/// The green of a patch that compiles.
const COMPILES: Color32 = Color32::from_rgb(0x7f, 0xd1, 0x8b);
/// Lines an Agent proposal changed, in the shader editor.
const CHANGED: Color32 = Color32::from_rgba_premultiplied(15, 25, 17, 31);

/// The patch of the clip at `(layer, column)`, read only.
pub fn patch_in(show: &Show, (layer, column): (usize, usize)) -> Option<&Patch> {
    show.layers.get(layer)?.clips.get(column)?.as_ref()?.patch.as_ref()
}

/// The patch of the clip at `(layer, column)`, if that clip plays one.
pub fn patch_at(show: &mut Show, (layer, column): (usize, usize)) -> Option<&mut Patch> {
    show.layers.get_mut(layer)?.clips.get_mut(column)?.as_mut()?.patch.as_mut()
}

/// A value a patch shows in Perform as mappings follow it: its node and its name there, None for the snapshots'
/// Blend; beside it the port it is (`BLEND` for the Blend).
type Shown = (Option<(u32, String)>, u32);

/// The node and port that stand for the snapshots' Blend where a value is named by numbers (`controls::Owner`).
const BLEND: u32 = u32::MAX;

/// What `Patch::exposed` lists, in its order, which is the order a mapping's index counts.
fn shown_values(patch: &Patch) -> Vec<Shown> {
    let mut shown: Vec<Shown> = patch
        .nodes
        .iter()
        .flat_map(|node| {
            let names = node.params();
            (node.ports.iter().zip(names).enumerate())
                .filter(|(_, (port, _))| port.exposed)
                .map(|(index, (_, (name, _)))| (Some((node.id, name)), index as u32))
                .collect::<Vec<_>>()
        })
        .collect();
    if patch.snapshots.as_ref().is_some_and(|snapshots| snapshots.blend.exposed) {
        shown.push((None, BLEND));
    }
    shown
}

/// A patch clip as `follow_patch_values` follows it.
#[derive(PartialEq)]
struct ClipValues {
    /// Its layer's and column's ids, which a move keeps.
    ids: (u32, u32),
    /// Its layer and column now.
    at: (usize, usize),
    /// Its nodes but the output, by id and kind: another patch dropped into the slot shares none.
    nodes: Vec<(u32, String)>,
    values: Vec<Shown>,
}

impl ClipValues {
    /// Where the value at `index` of `was` (this clip's values before) is now: by its order among its node's values
    /// while the node shows as many as before (a `uniform` added or renamed, a Ramp stop removed, which renames the
    /// stops after it), else by node and name (one of the node's values shown or hidden).
    fn follow(&self, was: &ClipValues, index: usize) -> Option<usize> {
        let (value, _) = was.values.get(index)?;
        let Some((node, _)) = value else { return self.values.iter().position(|(other, _)| other.is_none()) };
        let of = |values: &[Shown]| -> Vec<usize> {
            (values.iter().enumerate()).filter(|(_, (other, _))| other.as_ref().is_some_and(|(n, _)| n == node)).map(|(i, _)| i).collect()
        };
        let (before, now) = (of(&was.values), of(&self.values));
        if before.len() == now.len() {
            return now.get(before.iter().position(|i| *i == index)?).copied();
        }
        self.values.iter().position(|(other, _)| other == value)
    }

    /// Whether this is still the patch `was` was: some node of it is still there as the same kind.
    fn same_patch(&self, was: &ClipValues) -> bool {
        was.nodes.iter().any(|node| self.nodes.contains(node))
    }
}

/// Every patch clip's shown values, with its layer and column ids and its place.
fn patch_values(show: &Show) -> Vec<ClipValues> {
    let ids = crate::structure::Ids::of(show);
    let mut found = Vec::new();
    for (l, layer) in show.layers.iter().enumerate() {
        for (c, clip) in layer.clips.iter().enumerate() {
            if let Some(patch) = clip.as_ref().and_then(|clip| clip.patch.as_ref()) {
                let nodes = (patch.nodes.iter()).filter(|node| node.kind != OUTPUT).map(|node| (node.id, node.kind.clone())).collect();
                let ids = (layer.id, ids.columns.get(c).copied().unwrap_or(0));
                found.push(ClipValues { ids, at: (l, c), nodes, values: shown_values(patch) });
            }
        }
    }
    found
}

/// A patch clip's layer id and column, its shown ports (node, port) and whether its Blend is shown.
type Exposure = (u32, usize, Vec<(u32, usize)>, bool);

/// Which ports of which patch clip are shown, by place: what `follow_patch_values` looks at first, since a
/// frame that drags a value or fires a clip leaves it as it was.
fn exposure(show: &Show) -> Vec<Exposure> {
    let mut found = Vec::new();
    for layer in &show.layers {
        for (c, clip) in layer.clips.iter().enumerate() {
            if let Some(patch) = clip.as_ref().and_then(|clip| clip.patch.as_ref()) {
                let ports = (patch.nodes.iter())
                    .flat_map(|node| node.ports.iter().enumerate().filter(|(_, port)| port.exposed).map(|(index, _)| (node.id, index)))
                    .collect();
                let blend = patch.snapshots.as_ref().is_some_and(|snapshots| snapshots.blend.exposed);
                found.push((layer.id, c, ports, blend));
            }
        }
    }
    found
}

/// Every patch clip of the show as (layer, column), with a name for a list.
fn patches(show: &Show) -> Vec<((usize, usize), String)> {
    show.layers
        .iter()
        .enumerate()
        .flat_map(|(index, layer)| {
            layer.clips.iter().enumerate().filter(|(_, clip)| clip.as_ref().is_some_and(|clip| clip.patch.is_some())).map(
                move |(column, clip)| {
                    (
                        (index, column),
                        format!(
                            "{} › {}",
                            layer.name,
                            clip.as_ref().map_or(format!("column {}", column + 1), |clip| if clip.name.is_some() {
                                clip.title().to_string()
                            } else {
                                format!("column {}", column + 1)
                            })
                        ),
                    )
                },
            )
        })
        .collect()
}

/// Every node kind by library folder: the Perform browser's folders and order, so a generator or
/// effect sits in the same place in both, then the patch-only categories.
fn library_folders() -> Vec<(&'static str, Vec<&'static str>)> {
    use crate::view::{EFFECT_FOLDERS, SOURCE_FOLDERS};
    let [generate, filter, rest @ ..] = graph::categories();
    let in_kind = |kinds: &[&'static str], names: &[&'static str]| -> Vec<&'static str> {
        names.iter().copied().filter(|name| kinds.contains(name)).collect()
    };
    SOURCE_FOLDERS
        .iter()
        .map(|(folder, _, names)| (*folder, in_kind(&generate.1, names)))
        .chain(EFFECT_FOLDERS.iter().map(|(folder, _, names)| (*folder, in_kind(&filter.1, names))))
        .chain(rest)
        .collect()
}

/// The library tab a folder of `library_folders` is under, as Perform's browser tabs: 0 Sources (the
/// generators' folders, Live, Kinect and Write: Text and Shader, as Perform's Custom), 1 Effects (the effects'
/// folders), 2 Tools (operators, fields). Told by the folder's nodes, not its name: a sources' and an effects' folder
/// may share one (both had a "Beat").
fn library_tab(folder: &str, kinds: &[&str]) -> usize {
    let first = kinds.first().copied().unwrap_or("");
    if ["Live", "Kinect", "Write"].contains(&folder) || GENERATORS.iter().any(|def| def.name == first) {
        0
    } else if EFFECTS.iter().any(|def| def.name == first) {
        1
    } else {
        2
    }
}

/// The name the library shows for a node kind.
fn title(kind: &str) -> &str {
    if kind == SHADER { "Shader" } else { kind }
}

/// The colour and tag of a node kind's category: generate, filter, operate, shader, output.
pub fn category(kind: &str) -> (Color32, &'static str) {
    if kind == OUTPUT {
        (OUT, "OUT")
    } else if kind == SHADER {
        (WGSL, "WGSL")
    } else if GENERATORS.iter().any(|def| def.name == kind) {
        (GEN, "GEN")
    } else if EFFECTS.iter().any(|def| def.name == kind) {
        (FX, "FX")
    } else if kind == engine::CAMERA_NODE {
        (LIVE, "LIVE")
    } else if kind == engine::TEXTURE_NODE {
        (LIVE, "IMG")
    } else if kind == engine::VIDEO_NODE {
        (LIVE, "VID")
    } else if kind == engine::OBJECT_NODE {
        (LIVE, "3D")
    } else {
        (OP, "OP")
    }
}

/// Keys the patch editor uses itself, so they are not control inputs while it is open.
pub fn editor_key(key: Key, modifiers: Modifiers) -> bool {
    modifiers.command
        || matches!(
            key,
            Key::Delete
                | Key::Backspace
                | Key::Escape
                | Key::ArrowUp
                | Key::ArrowDown
                | Key::ArrowLeft
                | Key::ArrowRight
                | Key::Slash
                | Key::F
                | Key::L
                | Key::Space
        )
}

/// Add a node of `kind` where the picked node says, and return its id.
/// - After a picked node, for a node with inputs: it takes over what the picked node fed, the
///   picked node feeds it, and the nodes to the right make room. A picked Output means after
///   whatever feeds the output.
/// - A node that cannot go after (a generator, or anything before an empty Output) is wired
///   into the picked node's first free input if it has one, else placed under it.
/// - Nothing picked: placed on its own.
pub fn add_after(patch: &mut Patch, picked: Option<u32>, kind: &str) -> u32 {
    let anchor = picked.and_then(|id| match patch.node(id) {
        Some(node) if node.kind == OUTPUT => patch.source(id, 0).or(Some(node)).cloned(),
        node => node.cloned(),
    });
    let Some(anchor) = anchor else {
        // a little down and right of the last one added, so new nodes do not pile up exactly
        let step = (patch.nodes.len() % 8) as f32 * 22.0;
        return patch.add(kind, [60.0 + step, 200.0 + step]);
    };
    let [x, y] = anchor.pos;
    let id = patch.add(kind, [x, y]);
    let has_inputs = patch.node(id).is_some_and(graph::changes_picture);
    let free = (0..anchor.inputs()).find(|input| patch.source(anchor.id, *input).is_none());
    let mut make_room = |from: f32| {
        for node in patch.nodes.iter_mut().filter(|node| node.id != id && node.pos[0] >= from) {
            node.pos[0] += STEP;
        }
    };
    if anchor.kind != OUTPUT && has_inputs {
        make_room(x + 1.0);
        for wire in patch.wires.iter_mut().filter(|wire| wire.from == anchor.id) {
            wire.from = id;
        }
        patch.connect(anchor.id, id, 0);
        set_pos(patch, id, [x + STEP, y]);
    } else if let Some(input) = free {
        // the new node takes the anchor's place and the anchor moves right
        make_room(x);
        patch.connect(id, anchor.id, input);
        set_pos(patch, id, [x, y + input as f32 * 70.0]);
    } else {
        set_pos(patch, id, [x, y + 130.0]);
    }
    id
}

fn set_pos(patch: &mut Patch, id: u32, pos: [f32; 2]) {
    if let Some(node) = patch.nodes.iter_mut().find(|node| node.id == id) {
        node.pos = pos;
    }
}

/// Copies of nodes `ids` (not the output) with their parameters, code and the wires between them, a
/// little down and right, not shown in Perform. Returns the copies' ids.
pub fn duplicate(patch: &mut Patch, ids: &[u32]) -> Vec<u32> {
    let copied = graph::copy(patch, ids);
    graph::paste(patch, &copied, [24.0, 24.0])
}

/// Undo and redo for what an editor edits (the patch in Patch, the setup in Output, the show in
/// Perform), kept as whole copies (the patch and the setup are small; Perform's are shared
/// snapshots, `edit::Saved`). One drag, or one stretch of typing, is one step.
pub struct History<T> {
    undo: Vec<T>,
    redo: Vec<T>,
    /// The value as the last frame left it. Anything else at the start of a frame was changed
    /// outside the editor (another patch picked, Perform, the Agent), and the history starts over.
    seen: Option<T>,
    /// A drag or typing that is still going on, so its further changes join its step.
    gesture: bool,
    /// How many steps back it keeps (Settings › Undo steps).
    pub steps: usize,
}

impl<T> Default for History<T> {
    fn default() -> History<T> {
        History { undo: Vec::new(), redo: Vec::new(), seen: None, gesture: false, steps: HISTORY }
    }
}

impl<T: Clone + PartialEq> History<T> {
    /// Once a frame, with the value as the frame began and as it ended; `holding` while the pointer
    /// is down or a text field has focus.
    pub fn record(&mut self, before: &T, after: &T, holding: bool) {
        let changed = before != after;
        // `step` ran this frame: the change is the undo or redo itself, not a new step
        if changed && self.seen.as_ref() == Some(after) {
            self.gesture = false;
            return;
        }
        if self.seen.as_ref() != Some(before) {
            *self = History { steps: self.steps, ..History::default() };
        }
        if changed && !self.gesture {
            self.undo.push(before.clone());
            if self.undo.len() > self.steps.max(1) {
                self.undo.drain(..self.undo.len() - self.steps.max(1));
            }
            self.redo.clear();
        }
        self.gesture = holding && (self.gesture || changed);
        self.seen = Some(after.clone());
    }

    /// Step `value` back (or, with `redo`, forward); false when there is nothing to step to.
    pub fn step(&mut self, value: &mut T, redo: bool) -> bool {
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        let Some(other) = from.pop() else { return false };
        to.push(std::mem::replace(value, other));
        self.seen = Some(value.clone());
        true
    }

    /// Take `after` as the value the history last saw, without a step, where it last saw `before`:
    /// a change nobody should undo (an Autopilot pick), so the next ⌘Z goes back to just after it.
    pub fn rebase(&mut self, before: &T, after: &T) {
        if self.seen.as_ref() == Some(before) {
            self.seen = Some(after.clone());
        }
    }

    /// How many steps Undo and Redo have.
    #[cfg(test)]
    pub fn depth(&self) -> (usize, usize) {
        (self.undo.len(), self.redo.len())
    }

    /// Forget the value, so the next frame starts the history over.
    pub fn forget(&mut self) {
        self.seen = None;
    }

    /// Drop every step: nothing goes back before `at` (another show came in), or, with None, before
    /// whatever the next `record` is given.
    pub fn restart(&mut self, at: Option<T>) {
        *self = History { steps: self.steps, seen: at, ..History::default() };
    }

    /// For a frame the caller knows changed nothing, and whose value at its start is the one the
    /// last `record` was given as `after` (nobody else changed it): what `record` would do then,
    /// without comparing whole copies. False if the history has no value yet, so `record` must run.
    pub fn unchanged(&mut self, holding: bool) -> bool {
        if self.seen.is_none() {
            return false;
        }
        self.gesture &= holding;
        true
    }
}

/// How the graph is panned and zoomed; it belongs to one patch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PatchView {
    pub zoom: f32,
    pub pan: Vec2,
    pub at: (usize, usize),
    /// The canvas size, zoom and pan the last Fit left. While zoom and pan are still those, the
    /// view is fitted and fits again when the canvas changes size; a hand pan or zoom keeps its view.
    pub fitted: Option<(Vec2, f32, Vec2)>,
    /// Where the canvas was drawn last frame: the keys run before it draws.
    pub area: egui::Rect,
}

impl Default for PatchView {
    fn default() -> PatchView {
        PatchView { zoom: 1.0, pan: Vec2::ZERO, at: (usize::MAX, usize::MAX), fitted: None, area: egui::Rect::NOTHING }
    }
}

/// The node search that opens at the pointer: after a wire dragged out into empty space, a
/// double-click or the canvas menu; or under the pane's + Node.
#[derive(Clone, Debug, PartialEq)]
pub struct Quick {
    /// The tab listed while nothing is typed (`library_tab`); a search looks in all of them.
    pub tab: usize,
    /// The new node goes after the picked one, as a click in the library puts it (+ Node), not to `place`.
    pub after_picked: bool,
    /// Where it opened on screen, and in patch units.
    pub at: Pos2,
    pub place: [f32; 2],
    /// The new node goes after this one (a wire dragged from its out)…
    pub after: Option<u32>,
    /// …or into this input (a wire dragged from an empty input)…
    pub into: Option<(u32, usize)>,
    /// …or into this wire.
    pub wire: Option<Wire>,
    pub filter: String,
}

/// An Agent rewrite of one shader node, shown until Keep or Undo.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    pub at: (usize, usize),
    pub node: u32,
    pub old: String,
    pub new: String,
    pub say: String,
}

/// What the editor drags in the library.
#[derive(Clone, Debug, PartialEq)]
struct LibraryNode(&'static str);

/// Why a shader node does not compile: the line of its code (from 1, if known) and a message.
type ShaderError = (Option<usize>, String);

impl App {
    /// Which values of a node show on it: those marked, else its first.
    fn on_node(node: &engine::Node) -> Vec<usize> {
        let marked: Vec<usize> = node.ports.iter().enumerate().filter(|(_, port)| port.on_node).map(|(i, _)| i).take(2).collect();
        if marked.is_empty() && !node.ports.is_empty() && node.kind != OUTPUT { vec![0] } else { marked }
    }

    /// A node's box at the view's zoom; `origin` is where patch point 0, 0 is drawn.
    fn node_rect(&self, origin: Pos2, node: &engine::Node, error: bool) -> Rect {
        let rows = node.inputs() as f32 + if node.kind == OUTPUT { if node.inputs() == 0 { 1.0 } else { 0.0 } } else { 1.0 };
        let height = HEAD + PICTURE + rows * PORT + Self::on_node(node).len() as f32 * ON_NODE + if error { ERROR } else { 0.0 } + 6.0;
        Rect::from_min_size(
            origin + Vec2::new(node.pos[0], node.pos[1]) * self.patch_view.zoom,
            Vec2::new(NODE_WIDTH, height) * self.patch_view.zoom,
        )
    }

    /// The error of a shader node's code, checked once per version of the code.
    fn shader_error(&mut self, node: &engine::Node) -> Option<ShaderError> {
        if node.kind != SHADER {
            return None;
        }
        if !self.shader_checks.contains_key(&node.code) {
            if self.shader_checks.len() > 64 {
                self.shader_checks.clear();
            }
            self.shader_checks.insert(node.code.clone(), engine::check_shader(node));
        }
        self.shader_checks[&node.code].clone().err()
    }

    /// Every node at fault, as its node box says: its shader's error, else what the patch knows is wrong
    /// there (a loop, a missing kind, no room). Node id, name and why.
    fn faults_by_node(&mut self, patch: &Patch) -> Vec<(Option<u32>, String, String)> {
        let faults = patch.faults();
        let mut rows = Vec::new();
        for node in &patch.nodes {
            let why = match self.shader_error(node) {
                Some((Some(line), message)) => format!("line {line}: {message}"),
                Some((None, message)) => message,
                None => match faults.iter().find(|(at, _)| *at == node.id) {
                    Some((_, why)) => why.clone(),
                    None => continue,
                },
            };
            rows.push((Some(node.id), node.title().to_string(), why));
        }
        rows
    }

    /// Pick node `id` alone and move the view so it sits in the middle of the canvas.
    fn frame_node(&mut self, patch: &Patch, id: u32) {
        let Some(node) = patch.node(id) else { return };
        let middle = self.node_rect(Pos2::ZERO, node, true).center().to_vec2();
        self.patch_view.pan = self.patch_view.area.size() / 2.0 - middle;
        (self.node, self.nodes_picked) = (Some(id), vec![id]);
    }

    /// The whole workspace under the top bar.
    pub fn patching(&mut self, ui: &mut Ui, show: &mut Show) {
        // follow the show: the clip being edited may have been removed or loaded away
        let patches = patches(show);
        if !patches.iter().any(|(at, _)| *at == self.patch_at) {
            (self.patch_at, self.node) = (patches.first().map_or((0, 0), |(at, _)| *at), None);
            self.nodes_picked.clear();
        }
        self.patch_tend(show);
        self.patch_keys(ui, show);
        crate::shell::columns(
            self,
            ui,
            &mut (&mut *show, patches),
            crate::shell::Sides::new("Library", "Inspector"),
            |app, ui, (show, _)| app.library(ui, show),
            |app, ui, (show, _)| app.node_inspector(ui, show),
            |app, ui, (show, patches)| app.graph(ui, show, patches, false),
        );
        let monitored = self.monitored(show);
        self.ask_for_nodes(show, monitored);
    }

    /// Before the patch draws, wherever it does: the Agent's answers, and a mapping asked for last frame.
    pub(crate) fn patch_tend(&mut self, show: &mut Show) {
        self.node_answers();
        // before anything this frame shows or hides a value: a mapping names it by its place among those published
        if let Some((node, port)) = self.map_node.take() {
            self.map_patch_param(show, node, port);
        }
    }

    /// After it drew: ask the render thread for the pictures of the nodes in view, and for `monitored` alone.
    fn ask_for_nodes(&mut self, show: &mut Show, monitored: Option<Patch>) {
        let mut wanted = self.wanted.borrow_mut();
        wanted.patch = monitored;
        wanted.nodes = patch_at(show, self.patch_at)
            .map_or_else(Vec::new, |patch| self.visible_nodes.iter().map(|id| (*id, graph::soloed(patch, *id))).collect());
        self.visible_nodes.clear();
    }

    /// What the monitor shows alone, if not the program: the patch with an Agent proposal, the
    /// soloed node, or the whole patch.
    fn monitored(&self, show: &mut Show) -> Option<Patch> {
        let proposal = self.proposal.clone().filter(|p| p.at == self.patch_at);
        let solo = self.solo_node;
        let alone = self.monitor_patch;
        let patch = patch_at(show, self.patch_at)?;
        if let Some(proposal) = proposal {
            let mut tried = patch.clone();
            if let Some(node) = tried.nodes.iter_mut().find(|node| node.id == proposal.node) {
                node.set_code(proposal.new);
            }
            return Some(tried);
        }
        if let Some(solo) = solo.filter(|id| patch.node(*id).is_some()) {
            return Some(graph::soloed(patch, solo));
        }
        alone.then(|| patch.clone())
    }

    /// The editor's keys, unless a text field is being typed in: ⌫ deletes the picked nodes, Esc
    /// ends a solo, drops a wire being dragged or the pick, arrows nudge (⇧: by one point),
    /// ⌘D duplicates, ⌘A selects all, ⌘C ⌘X ⌘V copy, cut and paste nodes, ⌘B bypasses,
    /// ⌘R dices, ⇧⌘R mutates, ⌘Z undoes, ⇧⌘Z or Ctrl+Y redoes, ⌘0 is 100%,
    /// F fits, L tidies, / goes to the search. Under the deck ⌘Z and / are Perform's: its history has the
    /// patch's edits too, and the search beside the pane is its Browser's.
    pub(crate) fn patch_keys(&mut self, ui: &Ui, show: &mut Show) {
        if ui.ctx().text_edit_focused() || crate::colour_picker::popup_open(ui.ctx()) || self.keyboard {
            return;
        }
        let pressed = |key: Key, modifiers: Modifiers| ui.input(|input| input.modifiers.matches_exact(modifiers) && input.key_pressed(key));
        let command = Modifiers::COMMAND;
        let shift = Modifiers::SHIFT;
        let own_tab = self.workspace == crate::Workspace::Patch;
        let Some(patch) = patch_at(show, self.patch_at) else { return };
        if own_tab && (pressed(Key::Z, command) || pressed(Key::Z, command | shift) || pressed(Key::Y, Modifiers::CTRL)) {
            let redo = !pressed(Key::Z, command);
            self.history.step(patch, redo);
            self.node = self.node.filter(|id| patch.node(*id).is_some());
            self.nodes_picked.retain(|id| patch.node(*id).is_some());
            return;
        }
        if pressed(Key::Escape, Modifiers::NONE) {
            let dropped = self.quick.take().is_some() | self.wiring.take().is_some() | self.wiring_into.take().is_some();
            if !dropped && self.solo_node.take().is_none() {
                self.node = None;
                self.nodes_picked.clear();
            }
        }
        // "/" is Shift+7 on a German keyboard
        if own_tab && (pressed(Key::Slash, Modifiers::NONE) || pressed(Key::Slash, shift)) {
            ui.memory_mut(|memory| memory.request_focus(Id::unique(FIND)));
        }
        if pressed(Key::F, Modifiers::NONE) {
            self.fit = true;
        }
        if pressed(Key::Num0, command) {
            self.patch_view.zoom = 1.0;
        }
        if pressed(Key::L, Modifiers::NONE) {
            graph::tidy(patch, &self.nodes_picked);
        }
        if pressed(Key::A, command) {
            self.nodes_picked = patch.nodes.iter().map(|node| node.id).collect();
        }
        if pressed(Key::R, command | shift) {
            let changed = graph::mutate(patch, &mut self.rng);
            self.say(Ok(format!("Mutate moved {changed} values. ⌘Z undoes.")));
            return;
        }
        let picked = self.picked_nodes();
        if pressed(Key::V, command)
            && let Some(copied) = self.node_clipboard.clone()
        {
            // under the pointer where it is over the canvas, as the menu's Paste; else beside the copied nodes
            let view = &self.patch_view;
            let offset = ui.input(|input| input.pointer.hover_pos()).filter(|p| view.area.contains(*p)).map_or([30.0, 30.0], |p| {
                let place = (p - view.area.min - view.pan) / view.zoom;
                graph::offset_to(&copied, [place.x, place.y])
            });
            self.nodes_picked = graph::paste(patch, &copied, offset);
            self.node = self.nodes_picked.first().copied();
        }
        if picked.is_empty() {
            return;
        }
        if pressed(Key::C, command) || pressed(Key::X, command) {
            self.node_clipboard = Some(graph::copy(patch, &picked));
        }
        if pressed(Key::Delete, Modifiers::NONE) || pressed(Key::Backspace, Modifiers::NONE) || pressed(Key::X, command) {
            for id in &picked {
                graph::remove_joined(patch, *id);
            }
            (self.node, self.solo_node) = (None, self.solo_node.filter(|id| !picked.contains(id)));
            self.nodes_picked.clear();
        }
        if pressed(Key::D, command) {
            let copies = duplicate(patch, &picked);
            if !copies.is_empty() {
                (self.node, self.nodes_picked) = (copies.first().copied(), copies);
            }
        }
        if pressed(Key::B, command) {
            for node in patch.nodes.iter_mut().filter(|node| picked.contains(&node.id) && node.kind != OUTPUT) {
                node.bypass = !node.bypass;
            }
        }
        if pressed(Key::R, command) {
            let changed = graph::dice(patch, &picked, &mut self.rng);
            self.say(Ok(format!("Dice changed {changed} values. ⌘Z undoes.")));
        }
        let nudge = ui.input(|input| {
            let arrow = |key| if input.key_pressed(key) && !input.modifiers.command && !input.modifiers.alt { 1.0 } else { 0.0 };
            Vec2::new(arrow(Key::ArrowRight) - arrow(Key::ArrowLeft), arrow(Key::ArrowDown) - arrow(Key::ArrowUp))
                * if input.modifiers.shift { 1.0 } else { 10.0 }
        });
        if nudge != Vec2::ZERO {
            for node in patch.nodes.iter_mut().filter(|node| picked.contains(&node.id)) {
                node.pos = [node.pos[0] + nudge.x, node.pos[1] + nudge.y];
            }
        }
    }

    /// The picked node and the box-selected ones.
    fn picked_nodes(&self) -> Vec<u32> {
        let mut picked = self.nodes_picked.clone();
        if let Some(node) = self.node
            && !picked.contains(&node)
        {
            picked.push(node);
        }
        picked
    }

    /// Show port `port` of node `node` in Perform and start Learn for it. A value not shown yet is shown
    /// now and learnt next frame: a mapping names a value by its place among those shown as published,
    /// and the commit's `follow_patch_values` would read a row made now against the list before it.
    fn map_patch_param(&mut self, show: &mut Show, node: u32, port: usize) {
        let at = self.patch_at;
        let Some(patch) = patch_at(show, at) else { return };
        let Some(target) = patch.nodes.iter_mut().find(|n| n.id == node).and_then(|n| n.ports.get_mut(port)) else { return };
        if !target.exposed {
            target.exposed = true;
            self.map_node = Some((node, port));
            return;
        }
        let index = shown_values(patch)
            .iter()
            .position(|(value, at_port)| value.as_ref().is_some_and(|(n, _)| *n == node) && *at_port == port as u32);
        if let Some(index) = index {
            self.map_to(crate::controls::Target::PatchParam { layer: at.0, column: at.1, index }, show);
        }
    }

    /// Keep each patch mapping on the value it moved when the values shown in Perform change (one shown or
    /// hidden, a `uniform` line typed in, a Ramp stop removed, undo): a mapping names a value by its place
    /// among them, so the places are matched between the show `before` the frame and the `show` after it
    /// (`ClipValues::follow`), clip by layer and column id (a column moved this frame has its mappings moved
    /// already). A mapping whose value is no longer shown is parked until it is again. Another patch dropped
    /// into the slot shares no node, and its mappings stay by place, as before this followed anything.
    /// shortcut: a Ramp stop removed that had values shown renames the later stops, so their mappings go to
    /// the stop now of their name; an Agent answer that changes a patch's values and its mappings together has
    /// its mappings followed too, as `follow_objects` does. Both would need ids for ports.
    pub(crate) fn follow_patch_values(&mut self, before: &Show, show: &Show) {
        use crate::controls::{Owner, Parked, Target};
        // names cost a look at each node's definition: only when what is shown, or where, changed. A parked
        // value comes back only when that changes too
        if exposure(before) == exposure(show) {
            return;
        }
        let (old, now) = (patch_values(before), patch_values(show));
        let rows = self.mappings.len();
        let mut kept = Vec::with_capacity(rows);
        for (row, mut mapping) in std::mem::take(&mut self.mappings).into_iter().enumerate() {
            if let Target::PatchParam { layer, column, index } = mapping.target.of_value()
                && let Some(clip) = now.iter().find(|clip| clip.at == (layer, column))
                && let Some(was) = old.iter().find(|was| was.ids == clip.ids && clip.same_patch(was))
                && let Some((value, port)) = was.values.get(index)
            {
                match clip.follow(was, index) {
                    Some(index) => mapping.target = mapping.target.with_value(|_| Target::PatchParam { layer, column, index }),
                    None => {
                        let node = value.as_ref().map_or(BLEND, |(node, _)| *node);
                        let owner = Owner::PatchValue { layer: clip.ids.0, column: clip.ids.1, node, port: *port };
                        self.parked.push(Parked { row, mapping, owner });
                        continue;
                    }
                }
            }
            kept.push(mapping);
        }
        if kept.len() != rows {
            // they are row numbers
            (self.learning, self.conflict, self.mapping_picked) = (None, None, None);
        }
        self.mappings = kept;
        self.return_parked_to(|parked| {
            let Owner::PatchValue { layer, column, node, port } = parked.owner else { return None };
            let clip = now.iter().find(|clip| clip.ids == (layer, column))?;
            let index =
                (clip.values.iter()).position(|(value, at_port)| *at_port == port && value.as_ref().map_or(BLEND, |(n, _)| *n) == node)?;
            Some(parked.mapping.target.with_value(|_| Target::PatchParam { layer: clip.at.0, column: clip.at.1, index }))
        });
    }

    /// Give the user's template `index` the name typed, unless it is empty; ends the rename.
    fn rename_template(&mut self, index: usize, name: String) {
        self.template_renaming = None;
        if let Some(template) = self.templates.get_mut(index).filter(|(had, _)| !name.is_empty() && *had != name) {
            template.0 = name;
            let saved = self.save_templates().map(|()| "Template renamed".to_string());
            self.say(saved);
        }
    }

    fn delete_template(&mut self, index: usize) {
        if index < self.templates.len() {
            let (name, _) = self.templates.remove(index);
            self.template_renaming = None;
            let saved = self.save_templates().map(|()| format!("Deleted the template {name}"));
            self.say(saved);
        }
    }

    /// Write the user's templates into the settings folder.
    fn save_templates(&self) -> Result<(), String> {
        let file = self
            .settings
            .as_ref()
            .map(|dir| dir.join("templates.json"))
            .ok_or("The template is kept for this session only: there is no settings folder")?;
        let written =
            serde_json::to_string(&self.templates).map_err(std::io::Error::from).and_then(|json| engine::write_whole(&file, &json));
        written.map_err(|e| format!("The template is kept for this session only: could not write {}: {e}", file.display()))
    }
}

#[cfg(test)]
mod tests;
