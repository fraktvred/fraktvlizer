//! Random's settings in a value's modulation row: its type and rate, then what that type has.

use super::{LFO_BEATS, rate_label};
use crate::info::{Figure, Hint};
use crate::menu;
use crate::widgets::{Value, picker};
use eframe::egui::{Response, Ui};
use engine::Modulation;
use engine::random::{Axis, MOST_LOOP, MOST_OCTAVES, Random, RandomKind, System};

/// `beat` is the beat count now, from which a changed loop goes on with the pattern it plays. Returns a loop's Lock,
/// which can be mapped.
pub(super) fn rows(ui: &mut Ui, m: &mut Modulation, beat: f32, half: f32) -> Option<Response> {
    let mut lock = None;
    // one with no settings yet (Jam's, an older file's) plays its shape until something here changes
    let was = m.random.as_deref().cloned().unwrap_or_else(|| Random::fresh(m.shape));
    let mut random = was.clone();
    let mut beats = m.beats;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        choose(ui, "Type", &mut random.kind, RandomKind::ALL, RandomKind::name, half, "random-type");
        choose(ui, "Every", &mut beats, LFO_BEATS, rate_label, half, "random-every");
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        match random.kind {
            RandomKind::Steps => glide(ui, &mut random, half),
            RandomKind::Perlin => {
                count(ui, "Octaves", &mut random.octaves, (MOST_OCTAVES, 3), half, "random-octaves");
                share(ui, "Roughness", &mut random.roughness, 0.5, half, "random-roughness");
            }
            RandomKind::Loop => {
                count(ui, "Steps", &mut random.steps, (MOST_LOOP, 8), half, "random-steps");
                lock = Some(share(ui, "Lock", &mut random.lock, 0.9, half, "random-lock"));
            }
            RandomKind::Attractor => {
                choose(ui, "System", &mut random.system, System::ALL, System::name, half, "random-system");
                choose(ui, "Axis", &mut random.axis, Axis::ALL, Axis::name, half, "random-axis");
            }
            RandomKind::Bernoulli => {
                share(ui, "Chance", &mut random.chance, 0.5, half, "random-chance");
                glide(ui, &mut random, half);
            }
        }
    });
    if random.kind == RandomKind::Loop {
        glide(ui, &mut random, half);
    }
    if random != was || (m.random.is_some() && m.beats != beats) {
        m.set_random(random, beats, beat);
    }
    m.beats = beats;
    lock
}

/// A picker of `options` by name. A value not among them (a hand-edited rate) shows as it is until one is picked.
fn choose<T: Copy + PartialEq, N: AsRef<str>>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    options: impl IntoIterator<Item = T>,
    name: impl Fn(T) -> N,
    width: f32,
    hint: &'static str,
) {
    let current = *value;
    picker(ui, label, name(current).as_ref(), width, |ui| {
        for option in options {
            if menu::choice(ui, name(option).as_ref(), "", option == current) {
                *value = option;
            }
        }
    })
    .hint(ui, hint);
}

fn share(ui: &mut Ui, name: &'static str, value: &mut f32, default: f32, width: f32, hint: &'static str) -> Response {
    Value::new(name, value, 0.0..=1.0).default(default).percent().show(ui, width).hint(ui, hint)
}

/// A whole number from 1 to `most`.
fn count(ui: &mut Ui, name: &'static str, value: &mut u32, (most, default): (u32, u32), width: f32, hint: &'static str) {
    let mut shown = *value as f32;
    Value::new(name, &mut shown, 1.0..=most as f32).default(default as f32).integer().show(ui, width).hint(ui, hint);
    *value = shown.round() as u32;
}

fn glide(ui: &mut Ui, random: &mut Random, width: f32) {
    let figure = Figure::Random(usize::from(random.glide > 0.0));
    Value::new("Glide", &mut random.glide, 0.0..=1.0)
        .default(0.0)
        .percent()
        .show(ui, width)
        .hint_with(ui, || crate::info::text("more-random").figure(figure));
}
