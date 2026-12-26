//! A parameter: its value box, the wave button that opens its modulation row, and that row
//! (source, amount, for the LFO its shape and rate, for a sound its gate, Random's own in `random_rows`; then the
//! same for each further modulator, and + Modulator). Modulation shows in the value box as a
//! violet band (the range the modulator moves it over) and a tick (where it is this frame); the
//! Info View names the exact value and what moves it.
use crate::colour_picker::{Offers, colour_button};
use crate::controls::Dial;
use crate::icons::Icon;
use crate::info::{Hint, Info};
use crate::menu;
use crate::shell::mod_icon;
use crate::style::ROW;
use crate::widgets::{Button, Value, picker};
use eframe::egui::{Id, Response, Ui, Vec2};
use engine::random::{Random, RandomKind};
use engine::{Colour, Envelope, How, Modulation, Param, Reading, Shape, Signals, Source, With};

mod random_rows;

/// LFO periods the rate picker offers, in beats.
/// Up to 256: a tunnel's slow drifts (a turn over 64 bars) are what keep a look alive over a long run.
pub const LFO_BEATS: [f32; 11] = [0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0, 256.0];
/// What the source picker offers, in its order.
pub const SOURCES: [Option<Source>; 9] = [
    None,
    Some(Source::Lfo),
    Some(Source::Random),
    Some(Source::Bass),
    Some(Source::Mid),
    Some(Source::High),
    Some(Source::Kick),
    Some(Source::Hats),
    Some(Source::Envelope(Envelope { attack: 10, decay: 200, sustain: 50, release: 500, trigger: 0 })),
];

/// Whether two sources are the same kind, whatever an envelope's times: picking Envelope again keeps them.
fn same_kind(a: Option<Source>, b: Option<Source>) -> bool {
    a.as_ref().map(std::mem::discriminant) == b.as_ref().map(std::mem::discriminant)
}

/// The sources that move by time, not by sound, so have no audio gate.
fn timed(source: Source) -> bool {
    matches!(source, Source::Lfo | Source::Random | Source::Envelope(_))
}

/// "the kick" or "gate 2": what starts an envelope.
fn trigger_label(trigger: u32) -> String {
    if trigger == 0 { "Kick".into() } else { format!("Gate {trigger}") }
}

pub fn rate_label(beats: f32) -> String {
    match beats {
        b if b < 1.0 => format!("1/{:.0} beat", 1.0 / b),
        1.0 => "1 beat".into(),
        b => format!("{b:.0} beats"),
    }
}

pub fn source_label(source: Option<Source>) -> &'static str {
    match source {
        None => "Off",
        Some(Source::Lfo) => "LFO",
        Some(Source::Bass) => "Bass",
        Some(Source::Mid) => "Mid",
        Some(Source::High) => "High",
        Some(Source::Kick) => "Kick",
        Some(Source::Hats) => "Hats",
        Some(Source::Random) => "Random",
        Some(Source::Envelope(_)) => "Envelope",
    }
}

/// Set what modulates a parameter. Amount, shape, rate and further modulators survive a change of source, not a
/// trip through off.
pub fn set_source(param: &mut Param, source: Option<Source>) {
    let Some(source) = source else {
        param.modulation = None;
        return;
    };
    let modulation = param.modulation.get_or_insert_with(|| Modulation { source, ..Default::default() });
    if !same_kind(Some(source), Some(modulation.source)) {
        modulation.source = source;
    }
    // settings of its own from the start, so two Randoms of the same amount don't move as one
    if source == Source::Random && modulation.random.is_none() {
        modulation.random = Some(Box::new(Random::fresh(modulation.shape)));
    }
}

/// Off in the first modulator's row takes only that one away: the next moves up into its place.
fn drop_first(param: &mut Param) {
    let Some(mut first) = param.modulation.take() else { return };
    if !first.with.is_empty() {
        let next = first.with.remove(0).modulation;
        param.modulation = Some(Modulation { with: first.with, ..next });
    }
}

/// Hands each further modulator to `draw` as a value of its own, so whatever shows and edits a value's
/// modulation takes it as it is. One turned off goes.
fn each_with(param: &mut Param, mut draw: impl FnMut(usize, &mut How, &mut Param)) {
    let value = param.value;
    let Some(modulation) = &mut param.modulation else { return };
    let mut index = 0;
    modulation.with.retain_mut(|with| {
        let mut own = Param { value, modulation: Some(with.modulation.clone()) };
        draw(index, &mut with.how, &mut own);
        index += 1;
        own.modulation.map(|changed| with.modulation = changed).is_some()
    });
}

/// The row id and name of a value's further modulator `index`, for the LFO editor.
fn with_place(id: Id, name: &str, index: usize) -> (Id, String) {
    (id.with(("with", index)), format!("{name}, modulator {}", index + 2))
}

/// "Moved by an LFO, sine, every 4 beats, amount +0.60.", or for several "Moved by LFO × Bass + Random.": the
/// Info View has no room for each in full.
pub fn describe(modulation: &Modulation) -> String {
    if !modulation.with.is_empty() {
        let with: String = (modulation.with.iter())
            .map(|with| format!(" {} {}", if with.how == How::Add { "+" } else { "×" }, source_label(Some(with.modulation.source))))
            .collect();
        return format!("Moved by {}{with}.", source_label(Some(modulation.source)));
    }
    let by = match modulation.source {
        Source::Lfo => format!("an LFO, {}, every {}", modulation.shape.name().to_lowercase(), rate_label(modulation.beats)),
        Source::Bass => "the bass band".into(),
        Source::Mid => "the mid band".into(),
        Source::High => "the high band".into(),
        Source::Kick => "the kick drum's range (40–120 Hz)".into(),
        Source::Hats => "the hi-hats' range (6–14 kHz)".into(),
        Source::Random => {
            let every = rate_label(modulation.beats);
            match modulation.random.as_deref() {
                None => format!("a random value every {every}, {}", if modulation.shape == Shape::Sine { "glide" } else { "hold" }),
                Some(random) => match random.kind {
                    RandomKind::Steps => format!("a random value every {every}, glide {:.0}%", random.glide * 100.0),
                    RandomKind::Perlin => format!("Perlin noise, a swing every {every}"),
                    RandomKind::Loop => format!("a loop of {} random steps, one every {every}", random.steps),
                    RandomKind::Attractor => format!("the {} attractor, a swing every {every}", random.system.name()),
                    RandomKind::Bernoulli => format!("a {:.0}% chance every {every}", random.chance * 100.0),
                },
            }
        }
        Source::Envelope(e) => format!(
            "an envelope started by {} (attack {} ms, decay {} ms, sustain {} %, release {} ms)",
            if e.trigger == 0 { "the kick".into() } else { format!("gate {}", e.trigger) },
            e.attack,
            e.decay,
            e.sustain,
            e.release
        ),
    };
    let gate = if timed(modulation.source) || modulation.gate <= 0.0 { String::new() } else { format!(", gate {:.2}", modulation.gate) };
    format!("Moved by {by}, amount {:+.2}{gate}.", modulation.amount)
}

/// The Info View text of a parameter, its value read as the box reads it (`percent` or `reading`);
/// `about` says what it does, where its owner says so. Reset names the value a double-click lands on,
/// since mid-set a reset to an unseen default (Width 0 is black) is a jump the audience sees.
pub fn info(name: &str, param: &Param, (default, reading, about): (f32, Reading, &str), percent: bool, signals: &Signals) -> Info {
    let about = if about.is_empty() { "Moves by how far you drag, never to where you click." } else { about };
    let show = |value: f32| if percent { format!("{:.0}%", value * 100.0) } else { reading.show(value) };
    match &param.modulation {
        Some(modulation) => {
            let text = format!("{about} {}", describe(modulation));
            Info::new(format!("{name} {} → {}", show(param.value), show(param.at(signals))), text)
        }
        None => Info::new(format!("{name} {}", show(param.value)), about),
    }
    .key("Drag", "Change")
    .key("Double-click", format!("Reset to {}", show(default)))
    .key("Right-click", "Menu")
}

/// What value `index` of the generator or effect `kind` does, else its owner's `about`: the text a
/// value box's Info View says (`info`).
pub fn about_value(kind: &str, index: usize, owner_about: &'static str) -> &'static str {
    engine::param_about(kind, index).unwrap_or(owner_about)
}

/// What value `index` of a 3D preset does. A Post row is its effect, values and all; other presets have
/// their own lines, kept apart since one may share an effect's name (Strobe).
pub fn about_preset_value(def: &engine::PresetDef, index: usize) -> &'static str {
    if def.kind == engine::PresetKind::Post {
        about_value(def.name, index, def.about)
    } else {
        engine::preset_param_about(def.name, index).unwrap_or(def.about)
    }
}

/// One parameter, `width` wide; `id` keeps the rows of different parameters apart. Returns the
/// value box's response, for a context menu.
pub fn param(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    param: &mut Param,
    default: f32,
    signals: &Signals,
    width: f32,
) -> Response {
    param_with(ui, id, name, param, (default, Reading::Plain, ""), signals, width, 0.0, |_| {})
}

/// `param` that reads as `reading` (steps or a range) and says `about` in the Info View: what it
/// does, from its owner's `look` text.
#[allow(clippy::too_many_arguments)]
pub fn param_read(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    param: &mut Param,
    (default, reading, about): (f32, Reading, &str),
    signals: &Signals,
    width: f32,
) -> Response {
    param_with(ui, id, name, param, (default, reading, about), signals, width, 0.0, |_| {})
}

/// `param` shown and typed in percent ("80" is 0.8), as the lane and group headers and the master show
/// an opacity, so one value reads the same everywhere. It may stand for the same parameter of several
/// owners (layers picked together): `mixed` says whether their values and their modulations differ,
/// which then read "Mixed"; the caller hands in one owner's copy and gives every owner what changed in it.
#[allow(clippy::too_many_arguments)]
pub fn param_percent(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    param: &mut Param,
    default: f32,
    signals: &Signals,
    width: f32,
    mixed: Mixed,
) -> Response {
    param_inner(ui, id, name, param, (default, Reading::Plain, ""), signals, width, 0.0, |_| {}, mixed, true)
}

/// Which parts of a parameter differ between the owners it stands for.
#[derive(Clone, Copy, Default)]
pub struct Mixed {
    pub value: bool,
    pub modulation: bool,
}

impl Mixed {
    /// How `params` differ from the first of them.
    pub fn of<'a>(mut params: impl Iterator<Item = &'a Param>) -> Mixed {
        let Some(first) = params.next() else { return Mixed::default() };
        params.fold(Mixed::default(), |mixed, param| Mixed {
            value: mixed.value || param.value != first.value,
            modulation: mixed.modulation || param.modulation != first.modulation,
        })
    }
}

/// `param` with more controls after the wave button, `tail` wide, on the value's own line. They must go
/// in here, not beside a `param` in a horizontal row: that row would put the modulation row beside the value.
#[allow(clippy::too_many_arguments)]
pub fn param_with(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    param: &mut Param,
    meta: (f32, Reading, &str),
    signals: &Signals,
    width: f32,
    tail: f32,
    trailing: impl FnOnce(&mut Ui),
) -> Response {
    param_inner(ui, id, name, param, meta, signals, width, tail, trailing, Mixed::default(), false)
}

#[allow(clippy::too_many_arguments)]
fn param_inner(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    name: &str,
    param: &mut Param,
    meta: (f32, Reading, &str),
    signals: &Signals,
    width: f32,
    tail: f32,
    trailing: impl FnOnce(&mut Ui),
    mixed: Mixed,
    percent: bool,
) -> Response {
    let (default, reading, _) = meta;
    let id = Id::unique(("param", id));
    let open_id = id.with("open");
    let mut open = ui.data(|data| data.get_temp::<bool>(open_id)).unwrap_or(false);
    let response = ui
        .push_id(id, |ui| {
            let response = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let band = (param.range().filter(|_| !mixed.value && !mixed.modulation))
                        .map(|(low, high)| ((low.clamp(0.0, 1.0), high.clamp(0.0, 1.0)), param.at(signals)));
                    let mut value = Value::new(name, &mut param.value, 0.0..=1.0).default(default).reading(reading).mixed(mixed.value);
                    if let Some((band, live)) = band {
                        value = value.modulated(band, live);
                    }
                    if percent {
                        value = value.percent();
                    }
                    let response = value.show(ui, width - ROW - 4.0 - tail);
                    let shown = param.clone();
                    let response = response.hint_with(ui, || info(name, &shown, meta, percent, signals));
                    // using a value an LFO moves makes it the LFO editor's, with Follow picked value on
                    let on_lfo = param.modulation.as_ref().is_some_and(|m| m.source == Source::Lfo);
                    if on_lfo && (response.drag_started() || response.clicked()) {
                        crate::lfo_editor::used(ui.ctx(), id, name);
                    }
                    let wave = mod_icon(ui, param.modulation.is_some() || mixed.modulation, open);
                    // ⌥-click opens the LFO editor on the value, putting an LFO on it first if none moves it
                    if wave.clicked() && ui.input(|input| input.modifiers.alt) {
                        if !on_lfo {
                            set_source(param, Some(Source::Lfo));
                        }
                        crate::lfo_editor::open(ui.ctx(), id, name);
                        open = true;
                    } else if wave.clicked() {
                        open = !open;
                    }
                    // a right-click turns the modulation off (user, 2026-11-20); the row closes with it
                    if wave.secondary_clicked() {
                        set_source(param, None);
                        open = false;
                    }
                    trailing(ui);
                    response
                })
                .inner;
            let place = LfoPlace { id, name, signals };
            let knobs = if open { modulation_row_at(ui, param, width, mixed.modulation, signals.beat, Some(place)) } else { Vec::new() };
            ui.data_mut(|data| {
                let at = response.id.with("knobs");
                if knobs.is_empty() {
                    data.remove::<Vec<Knob>>(at);
                } else {
                    data.insert_temp(at, knobs);
                }
            });
            crate::lfo_editor::attach(ui, id, name, param, signals);
            each_with(param, |index, _, own| {
                let (id, name) = with_place(id, name, index);
                crate::lfo_editor::attach(ui, id, &name, own, signals);
            });
            response
        })
        .inner;
    ui.data_mut(|data| data.insert_temp(open_id, open));
    response
}

/// The own colours of a clip or effect whose palette they can replace (`takes_colours`): a swatch
/// to pick each, + for another, × to drop the last; with none, the built-in palette plays.
/// Returns the colour and channel (0 Hue, 1 Saturation, 2 Brightness) Map to control… was chosen on.
pub fn colours_row(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    colours: &mut Vec<Colour>,
    signals: &Signals,
) -> Option<(usize, usize)> {
    let words = ("+ Own colours", "Colours");
    colours_row_as(ui, id, colours, signals, Offers::ALL, words, ["owncolours", "owncolour", "addcolour", "dropcolour"])
}

/// The same row under other words: `labels` the add button and the row's label (none when empty), `hints` the Info
/// texts of those, a swatch, + and ×; `offers` what the pickers offer past the values.
pub fn colours_row_as(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    colours: &mut Vec<Colour>,
    signals: &Signals,
    offers: Offers,
    labels: (&str, &str),
    hints: [&str; 4],
) -> Option<(usize, usize)> {
    let id = Id::unique(("colours", id));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if colours.is_empty() {
            if Button::new(labels.0).quiet().show(ui).hint(ui, hints[0]).clicked() {
                // the app violet and cyan: a start that reads as a choice, not as the neon default
                *colours = vec![[0.278, 0.059, 0.957].into(), [0.0, 0.9, 1.0].into()];
            }
            return None;
        }
        if !labels.1.is_empty() {
            ui.label(labels.1).hint(ui, hints[0]);
        }
        let mut map = None;
        for (at, colour) in colours.iter_mut().enumerate() {
            let hint = || crate::info::text(hints[1]);
            let picked = colour_button(ui, (id, at), colour, signals, Vec2::new(40.0, ROW), offers, hint);
            map = map.or(picked.map(|channel| (at, channel)));
        }
        if colours.len() < engine::OWN_COLOURS && Button::new("+").named("Add colour").width(ROW).show(ui).hint(ui, hints[2]).clicked() {
            let last = colours.last().expect("not empty").clone();
            colours.push(last);
        }
        if Button::icon(Icon::Cross, "Remove colour").show(ui).hint(ui, hints[3]).clicked() {
            colours.pop();
        }
        map
    })
    .inner
}

/// An envelope's trigger and its four stages, two to a line (A1).
fn envelope_rows(ui: &mut Ui, envelope: &mut Envelope, half: f32) {
    let mut trigger = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        picker(ui, "Start", &trigger_label(envelope.trigger), half, |ui| {
            for option in 0..=engine::GATES as u32 {
                if menu::choice(ui, &trigger_label(option), "", option == envelope.trigger) {
                    trigger = Some(option);
                }
            }
        })
        .hint(ui, "more-envelope-start");
        stage(ui, "Attack", &mut envelope.attack, 2000.0, 10.0, half, "How long it takes to rise to full, in ms.");
    });
    if let Some(trigger) = trigger {
        envelope.trigger = trigger;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        stage(ui, "Decay", &mut envelope.decay, 5000.0, 200.0, half, "How long it takes to fall from full to the sustain, in ms.");
        stage(ui, "Sustain %", &mut envelope.sustain, 100.0, 50.0, half, "The level it holds while its gate is held.");
    });
    ui.horizontal(|ui| {
        stage(ui, "Release", &mut envelope.release, 10_000.0, 500.0, half, "How long it takes to fall to nothing once let go, in ms.");
    });
}

/// One whole-number stage of an envelope as a value box.
fn stage(ui: &mut Ui, name: &'static str, value: &mut u32, most: f32, default: f32, width: f32, about: &'static str) {
    let was = *value as f32;
    let mut shown = was;
    Value::new(name, &mut shown, 0.0..=most).default(default).integer().show(ui, width).hint_with(ui, || {
        Info::new(format!("Envelope {}", name.trim_end_matches(" %").to_lowercase()), about).key("Double-click", "Reset")
    });
    // only a change: a longer time from a file or the Agent (up to `MOST_ENVELOPE_MS`) stays until moved
    if shown != was {
        *value = shown.round().clamp(0.0, most) as u32;
    }
}

/// The modulation row of a value with no place for the LFO editor. `beat` is the beat count now, which Random's
/// loop goes on from when it is changed.
pub(crate) fn modulation_row(ui: &mut Ui, param: &mut Param, width: f32, mixed: bool, beat: f32) {
    modulation_row_at(ui, param, width, mixed, beat, None);
}

/// Where a value row stands, for the LFO's strip, presets and editor: its row's id, its name, the signals.
pub(crate) struct LfoPlace<'a> {
    pub id: Id,
    pub name: &'a str,
    pub signals: &'a Signals,
}

/// Every modulator of a value, one under the other, and + Modulator. While the owners it stands for are
/// modulated differently (`mixed`), only the first's source shows, as "Mixed".
/// Returns the boxes a controller can be mapped to.
fn modulation_row_at(ui: &mut Ui, param: &mut Param, width: f32, mixed: bool, beat: f32, place: Option<LfoPlace>) -> Vec<Knob> {
    let mut knobs = Vec::new();
    let mut of = |at: usize, boxes: Vec<(Dial, Response)>| knobs.extend(boxes.into_iter().map(|(dial, response)| (at, dial, response)));
    of(0, modulator(ui, param, width, mixed, beat, place.as_ref()));
    if mixed {
        // it stands for several owners: a knob would move only one's
        return Vec::new();
    }
    let half = (width - 4.0) / 2.0;
    each_with(param, |index, how, own| {
        ui.add_space(6.0);
        ui.push_id(("with", index), |ui| {
            let was = *how;
            picker(ui, "Mix", was.name(), half, |ui| {
                for option in How::ALL {
                    if menu::choice(ui, option.name(), "", option == was) {
                        *how = option;
                    }
                }
            })
            .hint(ui, "mod-mix");
            let named = place.as_ref().map(|place| (with_place(place.id, place.name, index), place.signals));
            let place = named.as_ref().map(|((id, name), signals)| LfoPlace { id: *id, name, signals });
            of(index + 1, modulator(ui, own, width, false, beat, place.as_ref()));
        });
    });
    let Some(modulation) = &mut param.modulation else { return knobs };
    if modulation.with.len() < engine::MOST_WITH && Button::new("+ Modulator").quiet().show(ui).hint(ui, "mod-add").clicked() {
        // a sound beside what moves by time, an LFO beside a sound
        let source = if timed(modulation.source) { Source::Bass } else { Source::Lfo };
        modulation.with.push(With { how: How::Add, modulation: Modulation { source, beats: 4.0, ..Default::default() } });
    }
    knobs
}

/// A box in a value's modulation row that a controller can be mapped to: which modulator's (0 the first), and what.
pub(crate) type Knob = (usize, Dial, Response);

/// The knobs drawn this frame under the value box `value`, for whoever knows what target the value is.
pub(crate) fn knobs(value: &Response) -> Vec<Knob> {
    value.ctx.data(|data| data.get_temp(value.id.with("knobs"))).unwrap_or_default()
}

/// One modulator: source and amount, then what its source has, two to a line. With a `place`, an LFO shows its
/// live wave, its preset and Edit LFO… (rows that have no place, as a colour's channels and the lights' drivers,
/// keep the shape and rate pickers). Returns its boxes that can be mapped.
fn modulator(ui: &mut Ui, param: &mut Param, width: f32, mixed: bool, beat: f32, place: Option<&LfoPlace>) -> Vec<(Dial, Response)> {
    let mut knobs = Vec::new();
    let half = (width - 4.0) / 2.0;
    let mut chose = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let current = param.modulation.as_ref().map(|m| m.source);
        let mut picked = None;
        picker(ui, "Source", if mixed { "Mixed" } else { source_label(current) }, half, |ui| {
            for source in SOURCES {
                if menu::choice(ui, source_label(source), "", same_kind(source, current) && !mixed) {
                    picked = Some(source);
                }
            }
        })
        .hint(ui, "more-mod-source");
        if let Some(source) = picked {
            match source {
                None => drop_first(param),
                source => set_source(param, source),
            }
            chose = true;
        }
        if mixed && !chose {
            return;
        }
        if let Some(modulation) = &mut param.modulation {
            let amount = Value::new("Amount", &mut modulation.amount, -1.0..=1.0).default(0.5).show(ui, half);
            knobs.push((Dial::Amount, amount.hint(ui, "more-mod-amount")));
        }
    });
    if mixed && !chose {
        return knobs;
    }
    let Some(modulation) = &mut param.modulation else { return knobs };
    if let Source::Envelope(envelope) = &mut modulation.source {
        envelope_rows(ui, envelope, half);
        return knobs;
    }
    if !timed(modulation.source) {
        // an audio band: how loud it must get before it moves the value
        Value::new("Gate", &mut modulation.gate, 0.0..=0.95).default(0.0).show(ui, half).hint(ui, "more-mod-gate");
        return knobs;
    }
    if modulation.source == Source::Random {
        knobs.extend(random_rows::rows(ui, modulation, beat, half).map(|lock| (Dial::Lock, lock)));
        return knobs;
    }
    if let (Source::Lfo, Some(place)) = (modulation.source, place) {
        crate::lfo_editor::rows(ui, modulation, place, width);
        return knobs;
    }
    if modulation.source == Source::Lfo && modulation.lfo.is_some() {
        crate::lfo_editor::own_wave_row(ui, modulation, half);
        return knobs;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let mut shape = None;
        let wave_figure = Shape::ALL.iter().position(|s| *s == modulation.shape).unwrap_or(0);
        picker(ui, "Shape", modulation.shape.name(), half, |ui| {
            for option in Shape::ALL {
                if menu::choice(ui, option.name(), "", option == modulation.shape) {
                    shape = Some(option);
                }
            }
        })
        .hint_with(ui, || crate::info::text("more-lfo-shape").figure(crate::info::Figure::Waves(wave_figure)));
        if let Some(shape) = shape {
            modulation.shape = shape;
        }
        // a rate not in the list (a hand-edited show file) is shown as it is until one is picked
        let mut rate = None;
        picker(ui, "Every", &rate_label(modulation.beats), half, |ui| {
            for beats in LFO_BEATS {
                if menu::choice(ui, &rate_label(beats), "", beats == modulation.beats) {
                    rate = Some(beats);
                }
            }
        })
        .hint(ui, "more-lfo-rate");
        if let Some(beats) = rate {
            modulation.beats = beats;
        }
    });
    knobs
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The engine reads the spectrum `control` writes bin by bin, so both must mean the same frequencies.
    #[test]
    fn the_engine_and_control_agree_on_the_spectrum_bins() {
        assert_eq!(engine::SPECTRUM_BINS, control::SPECTRUM_BINS);
        for i in 0..engine::SPECTRUM_BINS {
            let control = control::LOWEST_HZ * (i as f32 * control::OCTAVES / (control::SPECTRUM_BINS - 1) as f32).exp2();
            assert!((engine::spectrum_hz(i) - control).abs() < 0.01 * control, "bin {i}");
        }
    }

    #[test]
    fn modulation_sources_switch_and_describe_themselves() {
        let mut param = Param::new(0.9);
        set_source(&mut param, Some(Source::Lfo));
        param.modulation.as_mut().unwrap().amount = -0.25;
        set_source(&mut param, Some(Source::Bass));
        assert_eq!(param.modulation.as_ref().map(|m| (m.source, m.amount)), Some((Source::Bass, -0.25)));
        assert_eq!(describe(param.modulation.as_ref().unwrap()), "Moved by the bass band, amount -0.25.");
        set_source(&mut param, None);
        assert_eq!(param.modulation, None);
        let lfo = Modulation { source: Source::Lfo, amount: 0.6, shape: Shape::Sine, beats: 4.0, gate: 0.0, ..Default::default() };
        assert_eq!(describe(&lfo), "Moved by an LFO, sine, every 4 beats, amount +0.60.");
        assert_eq!((rate_label(0.25), rate_label(1.0)), ("1/4 beat".to_string(), "1 beat".to_string()));
    }
}
