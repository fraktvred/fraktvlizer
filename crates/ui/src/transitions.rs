//! Perform's transition controls: the layer and clip menus' Transition items, the inspector's
//! Transition block, the progress bar on an incoming clip and the composition's crossfader.
use engine::{Crossfade, Crossfader, Show, Side, Signals, Transition, TransitionKind};

use crate::info::Hint;
use crate::menu;
use crate::style::*;
use crate::widgets::{Value, picker_sized, reachable, section, segmented};
use eframe::egui::{self, Align2, Key, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo};

/// The kind items of a Transition submenu, the current one ticked; the picked kind if any.
fn kind_items(ui: &mut Ui, current: Option<TransitionKind>) -> Option<TransitionKind> {
    let mut picked = None;
    for kind in TransitionKind::TRANSITIONS {
        if menu::choice(ui, kind.name(), "", current == Some(kind)) {
            picked = Some(kind);
        }
    }
    picked
}

/// What a transition kind does, in a few words for the Info View. All of them in one text do not fit
/// the box, so the pickers' hover says the one in use (`kind_info`).
pub fn kind_about(kind: TransitionKind) -> &'static str {
    match kind.as_transition() {
        TransitionKind::Screen => "through both screened together, a soft flash",
        TransitionKind::Multiply => "through both multiplied: only what is lit in both",
        TransitionKind::Overlay => "through both overlaid, the old picture's contrast",
        TransitionKind::Subtract => "through the old picture less the new one",
        TransitionKind::LumaKey => "through the new picture's bright parts over the old",
        TransitionKind::Mask => "through the old picture where the new one is bright",
        TransitionKind::Displace => "the old picture bends round the new one",
        // never left after `as_transition`
        TransitionKind::Normal | TransitionKind::Lighten => "",
        TransitionKind::Cut => "the new clip at once",
        TransitionKind::Fade => "crossfades, both dimming halfway",
        TransitionKind::Zoom => "the old picture grows away, the new one settles in",
        TransitionKind::Luma => "the bright parts of the new picture come first",
        TransitionKind::Dissolve => "pixel by pixel in a random order",
        TransitionKind::Merge => "the lighter of both, each at full strength",
        TransitionKind::Add => "both added: a flash where they cross",
        TransitionKind::Difference => "black where the two pictures agree",
        TransitionKind::Darken => "the darker of both",
        TransitionKind::Melt => "shapes flow along each other's edges",
        TransitionKind::Liquid => "the new picture comes in as soft blobs",
        TransitionKind::Morph => "the values glide, else a Melt",
    }
}

/// The Transition pickers' Info View: what the kind in use does (None: the picked layers differ), and the
/// default new layers get, which Settings can change.
pub fn kind_info(kind: Option<TransitionKind>) -> crate::info::Info {
    let now = kind.map_or("The picked layers differ.".to_string(), |kind| format!("*{}*: {}.", kind.name(), kind_about(kind)));
    let default = Transition::default();
    crate::info::Info::new(
        "Layer transition",
        format!(
            "How a new clip replaces the old one.\n{now}\nNew layers start on the one *Settings* names, at first *{}*, {} beats.",
            default.kind.name(),
            default.length
        ),
    )
    .key("Click", "Choose")
}

/// "Transition ▸" in the layer menu: the kind picked, for the layer (or every picked layer) to
/// take keeping its time. `current` is the layer's, None when the picked layers differ.
pub fn layer_submenu(ui: &mut Ui, current: Option<&Transition>, body: &str) -> Option<TransitionKind> {
    let current = current.map(shown_kind);
    menu::submenu(ui, "Transition", body, |ui| kind_items(ui, current)).flatten()
}

/// The kind a transition reads as: a time of 0 is a cut whatever its kind.
pub(crate) fn shown_kind(transition: &Transition) -> TransitionKind {
    if transition.cuts() { TransitionKind::Cut } else { transition.kind }
}

/// One change made in the inspector's Transition block, to give one layer or every picked one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    Kind(TransitionKind),
    /// The time and the unit it is in.
    Time(f32, bool),
    /// Beats (true) or seconds, each layer's time converted.
    Unit(bool),
    Side(Option<Side>),
}

impl Edit {
    pub fn apply(self, transition: &mut Transition, side: &mut Option<Side>) {
        match self {
            Edit::Kind(kind) => with_kind(transition, kind),
            Edit::Time(length, beats) => (transition.length, transition.beats) = (length, beats),
            Edit::Unit(beats) => set_unit(transition, beats),
            Edit::Side(picked) => *side = picked,
        }
    }
}

/// Which parts of the Transition block differ between the layers it stands for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mixed {
    pub kind: bool,
    pub time: bool,
    pub unit: bool,
    pub side: bool,
}

impl Mixed {
    /// How the layers' transitions and sides differ from the first one's.
    pub fn of<'a>(mut layers: impl Iterator<Item = (&'a Transition, Option<Side>)>) -> Mixed {
        let Some((first, first_side)) = layers.next() else { return Mixed::default() };
        layers.fold(Mixed::default(), |mixed, (transition, side)| Mixed {
            kind: mixed.kind || shown_kind(transition) != shown_kind(first),
            time: mixed.time || transition.length != first.length || transition.beats != first.beats,
            unit: mixed.unit || transition.beats != first.beats,
            side: mixed.side || side != first_side,
        })
    }
}

/// "Transition in ▸" in the clip menu: Layer default, or a kind of the clip's own, timed as the layer's.
pub fn clip_submenu(ui: &mut Ui, own: &mut Option<Transition>, layer: Transition) {
    let picked = menu::submenu(ui, "Transition in", "How this clip comes in, in place of the layer’s transition.", |ui| {
        let default = menu::choice(ui, "Layer default", "", own.is_none());
        (default, kind_items(ui, own.map(|own| if own.cuts() { TransitionKind::Cut } else { own.kind })))
    });
    match picked {
        Some((true, _)) => *own = None,
        Some((_, Some(kind))) => {
            let mut transition = own.unwrap_or(layer);
            with_kind(&mut transition, kind);
            *own = Some(transition);
        }
        _ => {}
    }
}

/// Set the kind; a kind other than Cut on a time of 0 gets one bar, so picking it does something.
pub fn with_kind(transition: &mut Transition, kind: TransitionKind) {
    transition.kind = kind;
    if kind != TransitionKind::Cut && transition.length <= 0.0 {
        (transition.length, transition.beats) = (4.0, true);
    }
}

/// The inspector's Transition block: Type, Time, Beats / Seconds, and the crossfader side, as
/// `transition` and `side` are; what `mixed` names reads "Mixed". Returns the change made, if any.
pub fn layer_block(ui: &mut Ui, transition: &Transition, side: Option<Side>, width: f32, mixed: Mixed) -> Option<Edit> {
    section(ui, "Transition");
    let half = (width - 4.0) / 2.0;
    let mut edit = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let current = (!mixed.kind).then(|| shown_kind(transition));
        let mut picked = None;
        let shown = current.map_or("Mixed", |kind| kind.name());
        picker_sized(ui, "Type", shown, Vec2::new(half, ROW), true, |ui| picked = kind_items(ui, current))
            .hint_with(ui, || kind_info(current));
        if let Some(kind) = picked {
            edit = Some(Edit::Kind(kind));
        }
        if let Some(time) = time_box(ui, transition, half, mixed.time, false) {
            edit = Some(time);
        }
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let unit = if mixed.unit { usize::MAX } else { usize::from(!transition.beats) };
        if let Some(unit) = hinted(ui, "trunit", |ui| segmented(ui, &["Beats", "Seconds"], unit, Some(half))) {
            edit = Some(Edit::Unit(unit == 0));
        }
        let picked = match side {
            _ if mixed.side => usize::MAX,
            Some(Side::A) => 0,
            None => 1,
            Some(Side::B) => 2,
        };
        if let Some(choice) = hinted(ui, "xside", |ui| segmented(ui, &["A", "–", "B"], picked, Some(half))) {
            edit = Some(Edit::Side([Some(Side::A), None, Some(Side::B)][choice]));
        }
    });
    edit
}

/// Type, Time and its unit side by side, for a bar (Jam's): the inspector's Transition block
/// without the crossfader side. `width` is the Time box's; it fits "Time 0.25 bt" (`BEAT_WORDS_FROM`).
/// `driven`: something else sets Time (Autopilot from the music), so it draws as a modulated value.
pub fn compact(ui: &mut Ui, transition: &Transition, width: f32, driven: bool) -> Option<Edit> {
    let mut picked = None;
    let current = shown_kind(transition);
    picker_sized(ui, "Transition", current.name(), Vec2::new(width + 10.0, ROW), true, |ui| picked = kind_items(ui, Some(current)))
        .hint_with(ui, || kind_info(Some(current)));
    let time = time_box(ui, transition, width, false, driven);
    let mut unit = None;
    let shown = if transition.beats { "Beats" } else { "Seconds" };
    picker_sized(ui, "", shown, Vec2::new(84.0, ROW), true, |ui| {
        for (name, beats) in [("Beats", true), ("Seconds", false)] {
            if menu::choice(ui, name, "", transition.beats == beats) {
                unit = Some(Edit::Unit(beats));
            }
        }
    })
    .hint(ui, "trunit");
    picked.map(Edit::Kind).or(time).or(unit)
}

/// A segmented control with an Info View text: it has no response of its own, so its area is asked.
fn hinted<R>(ui: &mut Ui, name: &str, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let scope = ui.scope(contents);
    if scope.response.contains_pointer() {
        crate::info::set(ui.ctx(), crate::info::text(name));
    }
    scope.inner
}

/// The time value box, in the transition's unit; double-click makes it a cut.
fn time_box(ui: &mut Ui, transition: &Transition, width: f32, mixed: bool, driven: bool) -> Option<Edit> {
    // only standard lengths (user, 2026-11-15: no 3-beat transitions): the box steps through a list
    let beat_names = if width >= BEAT_WORDS_FROM { BEAT_WORDS } else { BEAT_NAMES };
    let (lengths, names) = if transition.beats { (&BEAT_LENGTHS[..], beat_names) } else { (&SECOND_LENGTHS[..], SECOND_NAMES) };
    let steps = engine::Steps::names(names);
    let at = nearest(lengths, transition.length);
    let mut value = steps.value(at);
    let was = value;
    let shown = Value::new("Time", &mut value, 0.0..=1.0);
    let shown = if driven { shown.modulated((0.0, was), was) } else { shown };
    let response = shown.reading(engine::Reading::Steps(steps)).default(0.0).mixed(mixed).show(ui, width).hint(ui, "trdur");
    let length = lengths[steps.index(value)];
    // a double-click on a mixed time makes every one a cut, though the first's may be 0 already
    (steps.index(value) != at || (mixed && response.double_clicked())).then_some(Edit::Time(length, transition.beats))
}

/// The lengths the Time box steps through, and how it names them.
const BEAT_LENGTHS: [f32; 10] = [0.0, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0];
const BEAT_NAMES: &[&str] = &["0 bt", "0.25 bt", "0.5 bt", "1 bt", "2 bt", "4 bt", "8 bt", "16 bt", "32 bt", "64 bt"];
const BEAT_WORDS: &[&str] =
    &["0 beats", "0.25 beats", "0.5 beats", "1 beat", "2 beats", "4 beats", "8 beats", "16 beats", "32 beats", "64 beats"];
/// A Time box this wide fits "Time 0.25 beats"; narrower ones (Settings' 85, the Jam bars' 112) say "bt".
pub(crate) const BEAT_WORDS_FROM: f32 = 150.0;
const SECOND_LENGTHS: [f32; 10] = [0.0, 0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 10.0, 20.0, 30.0];
const SECOND_NAMES: &[&str] = &["0 s", "0.25 s", "0.5 s", "1 s", "2 s", "3 s", "5 s", "10 s", "20 s", "30 s"];

/// The step closest to `length` (a show from before the steps, or the Agent's, may hold any length).
fn nearest(lengths: &[f32], length: f32) -> usize {
    (0..lengths.len()).min_by(|&a, &b| (lengths[a] - length).abs().total_cmp(&(lengths[b] - length).abs())).unwrap_or(0)
}

/// Switch between beats and seconds keeping the time about the same at 120 BPM, a typical club tempo,
/// on the new unit's nearest step.
fn set_unit(transition: &mut Transition, beats: bool) {
    if transition.beats == beats {
        return;
    }
    let length = if beats { transition.length * 2.0 } else { transition.length / 2.0 };
    let lengths = if beats { &BEAT_LENGTHS[..] } else { &SECOND_LENGTHS[..] };
    transition.length = lengths[nearest(lengths, length)];
    transition.beats = beats;
}

/// The clip part of the inspector: its "Transition in".
pub fn clip_row(ui: &mut Ui, own: &mut Option<Transition>, layer: Transition, width: f32) {
    let current = match own {
        None => "Layer default".to_string(),
        Some(own) => own.label(),
    };
    let mut picked = None;
    picker_sized(ui, "Transition in", &current, Vec2::new(width, ROW), true, |ui| {
        if menu::choice(ui, "Layer default", "", own.is_none()) {
            picked = Some(None);
        }
        if let Some(kind) = kind_items(ui, own.map(|own| own.kind)) {
            picked = Some(Some(kind));
        }
    })
    .hint(ui, "cliptr");
    match picked {
        Some(None) => *own = None,
        Some(Some(kind)) => {
            let mut transition = own.unwrap_or(layer);
            with_kind(&mut transition, kind);
            *own = Some(transition);
        }
        None => {}
    }
}

/// The transition and side as the layer header's top line shows them, at its right edge: the
/// whole name ("Difference 2 beats") where it fits in `room` (the line's width less what the
/// layer's name needs), else the short one ("Diff 2 bt").
pub fn header_label(ui: &Ui, right: Pos2, transition: &Transition, side: Option<Side>, room: f32) -> Rect {
    let painter = ui.painter();
    let letter = match side {
        Some(Side::A) => "A",
        Some(Side::B) => "B",
        None => "",
    };
    painter.text(right, Align2::RIGHT_CENTER, letter, mono(10.0), MUTE);
    // the side letter's 14 and the swap icon's 16 come off the room too
    // words in Inter, the count in mono (the type review, 2026-11-24: in mono throughout it crowded the name)
    let lay = |text: &str| painter.layout_job(crate::widgets::words_and_numbers(text, TYPE_CAPS, MUTE));
    let full = lay(&transition.label());
    let galley = if full.size().x <= room - 30.0 { full } else { lay(&short_label(transition)) };
    let text = Align2::RIGHT_CENTER.anchor_size(right - Vec2::new(14.0, 0.0), galley.size());
    painter.galley(text.min, galley, MUTE);
    let icon = Rect::from_center_size(Pos2::new(text.left() - 8.0, right.y), Vec2::new(9.0, 7.0));
    crate::icons::Icon::Swap.paint(painter, icon, MUTE);
    Rect::from_min_max(Pos2::new(icon.left(), text.top()), Pos2::new(right.x, text.bottom()))
}

/// The header's label where the whole one doesn't fit: long kind names and beats cut, "Diff 1 bar".
fn short_label(transition: &Transition) -> String {
    if transition.cuts() {
        return "Cut".into();
    }
    let kind = match transition.kind {
        TransitionKind::Dissolve => "Diss",
        TransitionKind::Difference => "Diff",
        TransitionKind::Darken => "Dark",
        TransitionKind::Liquid => "Liq",
        other => other.name(),
    };
    let time = transition.time().replace(" beats", " bt").replace(" beat", " bt");
    format!("{kind} {time}")
}

/// The bar under a clip coming in, while its layer's transition runs.
pub fn progress_bar(ui: &Ui, slot: Rect, progress: f32) {
    let bar = Rect::from_min_max(Pos2::new(slot.left(), slot.bottom() - 19.0), Pos2::new(slot.right(), slot.bottom() - 16.0));
    ui.painter().rect_filled(bar, 0.0, GROUND);
    ui.painter().rect_filled(Rect::from_min_size(bar.min, Vec2::new(bar.width() * progress.clamp(0.0, 1.0), bar.height())), 0.0, focus());
}

/// The running transition's progress on a layer, if the clip in `column` is the one coming in.
pub fn incoming(show: &Show, layer: usize, column: usize, now: &Signals) -> Option<f32> {
    let layer = show.layers.get(layer)?;
    let fade = layer.fade.as_ref().filter(|_| layer.playing == Some(column))?;
    Some(fade.progress(now))
}

/// The composition's A [fader] B row; double-click centres it, arrows step it while it has focus.
/// Returns its rect for Map mode. `height`: the dock gives it two rows, an easier target live.
pub fn crossfader(ui: &mut Ui, crossfader: &mut Crossfader, height: f32) -> Rect {
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(egui::RichText::new("A").font(mono(11.0)).color(MUTE));
        let width = ui.available_width() - 8.0 - 12.0 - 8.0 - 34.0;
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click_and_drag());
        if response.dragged() {
            let fine = if ui.input(|input| input.modifiers.shift) { 0.1 } else { 1.0 };
            crossfader.position = (crossfader.position + response.drag_delta().x / rect.width() * fine).clamp(0.0, 1.0);
        }
        if response.double_clicked() {
            crossfader.position = 0.5;
        }
        if response.has_focus() {
            // as `Value` does: the arrows step the fader instead of moving focus away
            let id = response.id;
            ui.memory_mut(|memory| memory.set_focus_lock_filter(id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
            let step = ui.input(|input| f32::from(input.key_pressed(Key::ArrowRight)) - f32::from(input.key_pressed(Key::ArrowLeft)));
            crossfader.position = (crossfader.position + step * 0.01).clamp(0.0, 1.0);
        }
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, WELL);
        painter.rect_stroke(rect, 0.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
        painter.line_segment(
            [Pos2::new(rect.center().x, rect.top() + 3.0), Pos2::new(rect.center().x, rect.bottom() - 3.0)],
            Stroke::new(1.0, FAINT),
        );
        let x = rect.left() + 6.0 + (rect.width() - 12.0) * crossfader.position;
        painter.rect_filled(
            Rect::from_min_max(Pos2::new(x - 6.0, rect.top() + 2.0), Pos2::new(x + 6.0, rect.bottom() - 2.0)),
            0.0,
            if response.hovered() || response.dragged() { FG } else { DIM },
        );
        let value = crossfader.position;
        reachable(ui, &response, || WidgetInfo::slider(true, value as f64, "Crossfader"));
        response.hint(ui, "xfade");
        ui.label(egui::RichText::new("B").font(mono(11.0)).color(MUTE));
        let (number, _) = ui.allocate_exact_size(Vec2::new(34.0, height), Sense::hover());
        ui.painter().text(number.right_center(), Align2::RIGHT_CENTER, format!("{:.2}", crossfader.position), mono(11.0), FG);
        rect
    });
    row.inner
}

/// The Crossfade curve picker beside Blackout.
pub fn curve_picker(ui: &mut Ui, crossfader: &mut Crossfader, width: f32) {
    let mut picked = None;
    picker_sized(ui, "Crossfade", crossfader.curve.name(), Vec2::new(width, ROW), true, |ui| {
        for curve in Crossfade::ALL {
            if menu::choice(ui, curve.name(), "", curve == crossfader.curve) {
                picked = Some(curve);
            }
        }
    })
    .hint_with(ui, || {
        let lit = Crossfade::ALL.iter().position(|curve| *curve == crossfader.curve).unwrap_or(usize::MAX);
        crate::info::text("xcurve").figure(crate::info::Figure::Crossfade(lit))
    });
    if let Some(curve) = picked {
        crossfader.curve = curve;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kind_on_a_cut_gets_a_bar_and_units_keep_the_time_at_120_bpm() {
        let mut transition = Transition { length: 0.0, ..Transition::default() };
        with_kind(&mut transition, TransitionKind::Liquid);
        assert_eq!(transition.label(), "Liquid 1 bar");
        set_unit(&mut transition, false);
        assert_eq!(transition.label(), "Liquid 2 s");
        set_unit(&mut transition, false);
        assert_eq!(transition.label(), "Liquid 2 s");
    }
}
