//! The LFO in a value's modulation row (board "Inspector"): the live wave, the preset picker, then Every and
//! Edit LFO… on one line. Rows without a place (a colour's channels, the lights' drivers) get `own_wave_row`.

use super::*;
use crate::info::Hint;
use crate::menu;
use crate::params::{LFO_BEATS, LfoPlace, rate_label};
use crate::widgets::{Button, Value, picker};

fn pointed_id(row: Id) -> Id {
    row.with("lfo pointed")
}

/// Under Source and Amount: the strip (a double-click opens the editor), the preset, Every and Edit LFO….
pub(crate) fn rows(ui: &mut Ui, m: &mut Modulation, place: &LfoPlace, width: f32) {
    let half = (width - 4.0) / 2.0;
    let pointed: Option<Preset> = ui.data(|data| data.get_temp(pointed_id(place.id)));
    let strip = strip(ui, m, place.signals, pointed.as_ref(), width).hint(ui, "lfo-strip");
    if strip.double_clicked() {
        open(ui.ctx(), place.id, place.name);
    }
    let shared = shared(ui.ctx());
    let mut lfo = lfo_of(m);
    let before = (m.clone(), lfo.clone());
    let pointed = window::preset_picker(ui, m, &mut lfo, &shared, width, Some((place.id, place.name)), place.id.with("lfo naming"));
    ui.data_mut(|data| match pointed {
        Some(preset) => {
            data.insert_temp(pointed_id(place.id), preset);
        }
        None => {
            data.remove::<Preset>(pointed_id(place.id));
        }
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        match lfo.hz() {
            Some(mut hz) => {
                Value::new("Hz", &mut hz, engine::lfo::HZ.0..=engine::lfo::HZ.1).default(0.5).decimals(2).show(ui, half).hint(ui, "lfo-hz");
                lfo.rate = Rate::Hz(hz);
            }
            None => {
                let mut rate = None;
                picker(ui, "Every", &rate_label(m.beats), half, |ui| {
                    for beats in LFO_BEATS {
                        if menu::choice(ui, &rate_label(beats), "", beats == m.beats) {
                            rate = Some(beats);
                        }
                    }
                })
                .hint(ui, "more-lfo-rate");
                if let Some(beats) = rate {
                    m.beats = beats;
                }
            }
        }
        if Button::new("Edit LFO…").width(half).show(ui).hint(ui, "lfo-edit").clicked() {
            open(ui.ctx(), place.id, place.name);
        }
    });
    if lfo != before.1 {
        m.lfo = Some(Box::new(lfo));
    }
}

/// A row with no editor: the shape among the eight and the rate, for an LFO that carries a wave of its own.
pub(crate) fn own_wave_row(ui: &mut Ui, m: &mut Modulation, half: f32) {
    let Some(lfo) = m.lfo.as_deref_mut() else { return };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let mut shape = None;
        picker(ui, "Shape", lfo.shape.name(), half, |ui| {
            for wave in WAVES {
                if menu::choice(ui, wave.name(), "", wave == lfo.shape) {
                    shape = Some(wave);
                }
            }
        })
        .hint(ui, "lfo-shape");
        if let Some(wave) = shape {
            // as the editor's Draw curve: the drawing starts as the wave shown
            if wave == Wave::Draw && lfo.shape != Wave::Draw {
                lfo.points = lfo.points_from(m.amount);
            }
            lfo.shape = wave;
        }
        let mut rate = None;
        picker(ui, "Every", &rate_label(m.beats), half, |ui| {
            for beats in LFO_BEATS {
                if menu::choice(ui, &rate_label(beats), "", beats == m.beats) {
                    rate = Some(beats);
                }
            }
        })
        .hint(ui, "more-lfo-rate");
        if let Some(beats) = rate {
            m.beats = beats;
        }
    });
}
