//! The inspector of a shape effect clip: what it does, on which slices, in what order, how fast.
use engine::{Order, Reading, ShapeEffect, ShapeKind, Signals};

use crate::info::Hint;
use crate::menu;
use crate::params::param_read;
use crate::style::ROW;
use crate::widgets::{Value, note, picker_sized};
use eframe::egui::{Ui, Vec2};

/// Kind and slice group, order, then step, tail and level. `groups` are the setup's slice group names.
pub fn shape_block(ui: &mut Ui, effect: &mut ShapeEffect, groups: &std::collections::BTreeSet<String>, signals: &Signals, width: f32) {
    let half = (width - 4.0) / 2.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let mut kind = None;
        picker_sized(ui, "Kind", effect.kind.name(), Vec2::new(half, ROW), true, |ui| {
            for option in ShapeKind::ALL {
                if menu::choice(ui, option.name(), "", option == effect.kind) {
                    kind = Some(option);
                }
            }
        })
        .hint(ui, "more-shape-effect");
        if let Some(kind) = kind {
            // each kind reads the tail its own way (fade, flash, trail, dash), so it starts from that kind's own
            // its modulation stays
            (effect.kind, effect.tail.value) = (kind, ShapeEffect::new(kind).tail.value);
        }
        let mut group = None;
        picker_sized(ui, "On", effect.group.as_deref().unwrap_or("All slices"), Vec2::new(half, ROW), true, |ui| {
            if menu::choice(ui, "All slices", "", effect.group.is_none()) {
                group = Some(None);
            }
            for name in groups {
                if menu::choice(ui, name, "", effect.group.as_ref() == Some(name)) {
                    group = Some(Some(name.clone()));
                }
            }
        })
        .hint(ui, "more-slice-group");
        if let Some(group) = group {
            effect.group = group;
        }
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let mut order = None;
        picker_sized(ui, "Order", effect.order.name(), Vec2::new(half, ROW), !effect.kind.together(), |ui| {
            for option in Order::ALL {
                if menu::choice(ui, option.name(), "", option == effect.order) {
                    order = Some(option);
                }
            }
        })
        .hint(ui, "more-shape-order");
        if let Some(order) = order {
            effect.order = order;
        }
        // spelled out where it fits, as the transition Time box does
        let unit = if half >= crate::transitions::BEAT_WORDS_FROM { " beats" } else { " bt" };
        Value::new("Step", &mut effect.step, 0.25..=16.0).default(1.0).decimals(2).suffix(unit).show(ui, half).hint(ui, "more-shape-step");
    });
    let tail = match effect.kind {
        ShapeKind::Trace => "Trail",
        ShapeKind::Dashes => "Dash",
        kind if kind.flashes() => "On",
        _ => "Tail",
    };
    let about = "How long a slice fades after its step, as a share of the whole run. For *Strobe* and *Flash*, how much of each \
        step the flash lasts; for *Trace*, how much of the border its trail covers; for *Dashes*, how long each dash is.";
    let default = ShapeEffect::new(effect.kind).tail.value;
    param_read(ui, "shape tail", tail, &mut effect.tail, (default, Reading::Plain, about), signals, width);
    let about = "How strongly it acts. A modulator here makes it react: *Kick* hits with the kick drum, an LFO with *Decay* \
        pumps on the beat, *Bass* breathes with the low end.";
    param_read(ui, "shape level", "Level", &mut effect.level, (1.0, Reading::Plain, about), signals, width);
    note(ui, "Lights the output’s slices; Program and the thumbnails do not show it.");
}
