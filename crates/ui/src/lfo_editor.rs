//! The LFO editor (design canvas "LFO editor and preset catalogue"): a window of its own over one value's LFO,
//! its catalogue of presets, and Draw's curve editor.
//!
//! **The window is drawn by the value it edits** (`attach`, called by every value row that draws a modulation:
//! `params::param_inner` and `params::modulation_row`): an immediate viewport drawn while that row holds the
//! value, so every change is an edit of the frame's show (`crates/ui` "The show edit") with undo, mend and the
//! unsaved mark, and it works in every inspector without an address per kind of owner. A value is known by its
//! row's egui id, which stays while its inspector shows it; Follow picked value moves the editor to the value
//! last used. While the value it edits is not drawn (another clip picked with Follow off, another workspace),
//! the App draws the window with a line saying so (`App::lfo_tend`).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{self, Color32, Id, Pos2, Rect, Shape, Stroke, Ui, Vec2};
use engine::lfo::{Lfo, Preset, Rate, Wave};
use engine::{Modulation, Param, Signals, Source};

use crate::style::{LINE, LINE_STRONG, MUTE, focus};

mod curve;
mod naming;
mod presets;
mod row;
#[cfg(test)]
mod tests;
mod window;

pub(crate) use presets::FILE as PRESETS_FILE;
use presets::PresetDraft;
pub(crate) use row::{own_wave_row, rows};

/// The editor's own state, kept in egui's memory (the rows that draw it have no `App`).
#[derive(Clone, Debug)]
pub(crate) struct State {
    pub open: bool,
    /// The row of the value it edits (its egui id).
    pub target: Option<Id>,
    /// That value's name, for the header and the "gone" line.
    pub name: String,
    /// Follow picked value: a value used in any inspector becomes the one edited.
    pub follow: bool,
    pub search: String,
    /// The preset pointed at in the catalogue or the picker: drawn dashed over the wave.
    pub pointed: Option<Preset>,
    /// The pass the target last drew the window in: the App draws it when no row did.
    pub drawn: u64,
    /// The window and its surface exist (the first draw makes them under `engine::hold_submits`).
    pub made: bool,
    /// Draw's curve editor.
    pub curve: curve::Curve,
    /// Folders folded in the catalogue.
    pub folded: Vec<String>,
    /// A preset just saved from the value (what it saved, its name): the value takes its name as its label.
    pub saved: Option<(Modulation, String)>,
    /// ⌘F was typed: the search field takes the focus.
    pub find: bool,
    /// Asked to open while open: the window comes to the front at its next draw.
    pub raise: bool,
    /// Its window had the system's focus last pass: keys typed there reach the control window (`start.rs`),
    /// so `typed_here` reads Esc and ⌘F there by this.
    pub focused: bool,
    /// Save as preset's name while it is typed at the catalogue's foot.
    pub saving: Option<naming::Naming>,
    /// Rename: your preset's name and the new one, typed on its row.
    pub renaming: Option<(String, naming::Naming)>,
}

impl Default for State {
    fn default() -> State {
        State {
            open: false,
            target: None,
            name: String::new(),
            follow: true,
            search: String::new(),
            pointed: None,
            drawn: 0,
            made: false,
            curve: curve::Curve::default(),
            folded: Vec::new(),
            saved: None,
            find: false,
            raise: false,
            focused: false,
            saving: None,
            renaming: None,
        }
    }
}

fn state_id() -> Id {
    Id::unique("lfo editor")
}

pub(crate) fn state(ctx: &egui::Context) -> State {
    ctx.data(|data| data.get_temp::<State>(state_id())).unwrap_or_default()
}

pub(crate) fn set_state(ctx: &egui::Context, state: State) {
    ctx.data_mut(|data| data.insert_temp(state_id(), state));
}

/// What the editor asks of the App, which the rows can't do: drained by `App::lfo_tend` each frame.
#[derive(Clone, Debug)]
pub(crate) enum Ask {
    /// Save as preset or Rename, its name typed inline (`naming`).
    Store(PresetDraft),
    /// The user's preset by name: duplicate, delete.
    Duplicate(String),
    Delete(String),
    /// Map to control… for gate n (1-based).
    MapGate(u32),
    /// The app declines (orange, never red).
    Refuse(String),
    /// ⌘Z / ⇧⌘Z typed in the editor while it keeps the keys.
    Undo {
        redo: bool,
    },
}

fn asks_id() -> Id {
    Id::unique("lfo editor asks")
}

pub(crate) fn ask(ctx: &egui::Context, ask: Ask) {
    ctx.data_mut(|data| data.get_temp_mut_or_default::<Vec<Ask>>(asks_id()).push(ask));
}

pub(crate) fn take_asks(ctx: &egui::Context) -> Vec<Ask> {
    ctx.data_mut(|data| data.remove_temp::<Vec<Ask>>(asks_id())).unwrap_or_default()
}

/// What the App tells the rows each frame: the user's presets and which gates have a mapping.
#[derive(Clone, Debug, Default)]
pub(crate) struct Shared {
    pub presets: Arc<Vec<Preset>>,
    pub gates_mapped: [bool; engine::GATES],
}

fn shared_id() -> Id {
    Id::unique("lfo editor shared")
}

pub(crate) fn share(ctx: &egui::Context, shared: Shared) {
    ctx.data_mut(|data| data.insert_temp(shared_id(), shared));
}

pub(crate) fn shared(ctx: &egui::Context) -> Shared {
    ctx.data(|data| data.get_temp::<Shared>(shared_id())).unwrap_or_default()
}

/// Whether the editor keeps the keys it is typed into (a field has the focus, or a drawn point is picked):
/// else they are the control window's, as a floating monitor's are (`start.rs`).
static KEEPS_KEYS: AtomicBool = AtomicBool::new(false);

pub(crate) fn keeps_keys() -> bool {
    KEEPS_KEYS.load(Ordering::Relaxed)
}

fn set_keeps_keys(keeps: bool) {
    KEEPS_KEYS.store(keeps, Ordering::Relaxed);
}

/// Whether the editor's window is open: it then gets the modifiers' changes as well as the control window.
static OPEN: AtomicBool = AtomicBool::new(false);

pub(crate) fn is_open() -> bool {
    OPEN.load(Ordering::Relaxed)
}

fn holding_id() -> Id {
    Id::unique("lfo editor holding")
}

/// Whether a pointer is down or a field typed in the editor: its drags are one undo step, as the control
/// window's are (`frame_ui`'s `holding` reads only the control window's pointer).
pub(crate) fn holding(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<bool>(holding_id())).unwrap_or(false)
}

/// The LFO a modulation plays: its own, else the one equal to its old shape.
pub(crate) fn lfo_of(modulation: &Modulation) -> Lfo {
    modulation.lfo.as_deref().cloned().unwrap_or_else(|| Lfo::from_shape(modulation.shape))
}

/// The preset a modulation was picked from, and whether it still plays it ("edited" when not).
pub(crate) fn preset_of(modulation: &Modulation, presets: &[Preset]) -> Option<(Preset, bool)> {
    let name = modulation.lfo.as_deref()?.preset.as_deref()?;
    let preset = presets.iter().chain(engine::lfo::built_in()).find(|preset| preset.name == name)?;
    Some((preset.clone(), !preset.plays(modulation)))
}

/// Opens the editor on the value whose row is `id` (Edit LFO…, a double-click on the wave, ⌥-click).
pub(crate) fn open(ctx: &egui::Context, id: Id, name: &str) {
    let mut state = state(ctx);
    // a window already made may sit behind the control window: bring it forward (a new one opens in front)
    state.raise = state.open && state.made;
    state.open = true;
    state.target = Some(id);
    state.name = name.to_string();
    state.pointed = None;
    set_state(ctx, state);
}

/// Esc and ⌘F typed with the editor's window in front: while it does not keep the keys they arrive in the
/// control window (`start.rs`), so `App::keys` hands them here first. Esc closes the editor, ⌘F finds.
pub(crate) fn typed_here(ctx: &egui::Context) {
    let mut state = state(ctx);
    if !state.open || !state.focused || keeps_keys() {
        return;
    }
    if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        // not drawn next pass, so egui closes the window, as `window::show` closes it
        (state.open, state.made) = (false, false);
    } else if ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
        state.find = true;
    } else {
        return;
    }
    set_state(ctx, state);
}

/// The value row `id` was used (clicked, dragged): with Follow on, the editor moves to it.
pub(crate) fn used(ctx: &egui::Context, id: Id, name: &str) {
    let mut state = state(ctx);
    if state.open && state.follow && state.target != Some(id) {
        state.target = Some(id);
        state.name = name.to_string();
        state.curve = curve::Curve::default();
        set_state(ctx, state);
    }
}

/// Called by every value row with its `param`, `id` the row's: draws the editor's window here when it edits
/// this value, once a pass.
pub(crate) fn attach(ui: &Ui, id: Id, name: &str, param: &mut Param, signals: &Signals) {
    let ctx = ui.ctx().clone();
    let mut state = state(&ctx);
    let pass = ctx.cumulative_pass_nr();
    if !state.open || state.target != Some(id) || state.drawn == pass {
        return;
    }
    state.drawn = pass;
    state.name = name.to_string();
    set_state(&ctx, state);
    window::show(&ctx, Some(param), signals);
}

/// The window with no value to edit: the App calls it when no row drew it this pass.
pub(crate) fn show_unattached(ctx: &egui::Context, signals: &Signals) {
    let state = state(ctx);
    if state.open && state.drawn != ctx.cumulative_pass_nr() {
        window::show(ctx, None, signals);
    } else if !state.open {
        set_keeps_keys(false);
    }
    OPEN.store(self::state(ctx).open, Ordering::Relaxed);
}

/// Cycles a picture of `lfo` spans: two, or one where a cycle is longer than 30 s (Hz slower than that).
pub(crate) fn cycles_shown(lfo: &Lfo) -> f32 {
    match lfo.hz() {
        Some(hz) if hz < 1.0 / 30.0 => 1.0,
        _ => 2.0,
    }
}

/// Paints `lfo` as a line in `rect`, `cycles` of it from cycle `from`: 0 at the bottom, 1 at the top.
pub(crate) fn paint_wave(
    painter: &egui::Painter,
    rect: Rect,
    lfo: &Lfo,
    amount: f32,
    (from, cycles): (f32, f32),
    stroke: Stroke,
    dashed: bool,
) {
    let samples = (rect.width() / 2.0).clamp(16.0, 400.0) as usize;
    let points: Vec<Pos2> = (0..=samples)
        .map(|i| {
            let t = i as f32 / samples as f32;
            let v = lfo.wave_at(from + t * cycles, amount);
            Pos2::new(rect.left() + t * rect.width(), rect.bottom() - v * rect.height())
        })
        .collect();
    if dashed {
        painter.extend(Shape::dashed_line(&points, stroke, 4.0, 3.0));
    } else {
        painter.add(Shape::line(points, stroke));
    }
}

/// A small picture of a preset's wave, for a row of the catalogue or the picker.
pub(crate) fn mini_wave(painter: &egui::Painter, rect: Rect, lfo: &Lfo, colour: Color32) {
    painter.rect_filled(rect, 2.0, crate::style::WELL);
    paint_wave(painter, rect.shrink2(Vec2::new(2.0, 3.0)), lfo, 0.5, (0.0, cycles_shown(lfo)), Stroke::new(1.2, colour), false);
}

/// The live strip under a value's Source and Amount: two cycles with the playhead where the value is now,
/// a pointed preset dashed over it. Returns its response (a double-click opens the editor).
pub(crate) fn strip(ui: &mut Ui, modulation: &Modulation, signals: &Signals, pointed: Option<&Preset>, width: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 56.0), egui::Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, crate::style::WELL);
    let lfo = lfo_of(modulation);
    let cycles = cycles_shown(&lfo);
    let inner = rect.shrink2(Vec2::new(6.0, 7.0));
    // the middle line, and a cycle's end
    painter.hline(inner.x_range(), inner.center().y, Stroke::new(1.0, LINE));
    if cycles > 1.0 {
        painter.vline(inner.center().x, inner.y_range(), Stroke::new(1.0, LINE));
    }
    let now = lfo.cycles(signals, modulation.beats);
    // whole pictures of `cycles` cycles, so the playhead runs across all of it and wraps at its end
    let from = (now / cycles).floor() * cycles;
    paint_wave(&painter, inner, &lfo, modulation.amount, (from, cycles), Stroke::new(1.5, focus()), false);
    if let Some(preset) = pointed {
        paint_wave(&painter, inner, &preset.lfo, preset.amount, (from, cycles), Stroke::new(1.2, MUTE), true);
    }
    let place = ((now - from) / cycles).clamp(0.0, 1.0);
    let x = inner.left() + place * inner.width();
    painter.vline(x, rect.y_range(), Stroke::new(1.0, LINE_STRONG));
    let v = lfo.wave_at(now, modulation.amount);
    painter.circle_filled(Pos2::new(x, inner.bottom() - v * inner.height()), 3.0, focus());
    painter.rect_stroke(rect, 0.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
    response
}

/// The rate of a preset or LFO in words, for a fixed-width tag: "1 beat", "1 bar T", "0.08 Hz".
pub(crate) fn rate_tag(lfo: &Lfo, beats: f32) -> String {
    match lfo.rate {
        Rate::Hz(_) => format!("{:.2} Hz", lfo.hz().unwrap_or(0.5)),
        Rate::Beat => {
            let feel = match lfo.feel {
                engine::lfo::Feel::Straight => "",
                engine::lfo::Feel::Dotted => " D",
                engine::lfo::Feel::Triplet => " T",
            };
            format!("{}{feel}", crate::params::rate_label(beats))
        }
    }
}

/// A modulation as the LFO editor sets it on a value that had none: Sine, a bar, Amount 0.5 (⌥-click).
pub(crate) fn fresh() -> Modulation {
    Modulation { source: Source::Lfo, amount: 0.5, shape: engine::Shape::Sine, beats: 4.0, gate: 0.0, lfo: Some(Box::new(Lfo::default())) }
}

/// The shapes in the editor's order, with their names.
pub(crate) const WAVES: [Wave; 8] = Wave::ALL;
