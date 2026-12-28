//! A text's settings in the inspector, after the Panels board: the text, its type (font, size, align,
//! tracking, colour), where it sits, and its motion (scroll, advance a line, flash). `text_block` is a
//! text clip's; a patch's Text node shows the same parts round its own value rows (`patch/inspector.rs`).
use engine::{Advance, Align, Clip, Flash, Font, Motion, Param, Signals, TEXT_PARAMS, Text};

use crate::colour_picker::{Offers, colour_button, hex};
use crate::info::Hint;
use crate::menu;
use crate::params::param;
use crate::style::*;
use crate::widgets::{Value, note, picker_sized, reachable, section, segmented};
use eframe::egui::{self, Color32, Response, Sense, Stroke, StrokeKind, Ui, Vec2};

/// The colours the board offers, then a picker for any other.
const SWATCHES: [[f32; 3]; 4] = [[0.973, 0.961, 0.949], [0.278, 0.059, 0.957], [0.643, 0.141, 0.231], [0.957, 0.494, 0.204]];

/// `map` makes a parameter's value box mappable (Map mode spot and Map to control…), by index.
/// Returns the channel of the text's colour Map to control… was chosen on (0 Hue, 1 Saturation, 2 Brightness).
pub fn text_block(ui: &mut Ui, clip: &mut Clip, signals: &Signals, width: f32, map: &mut dyn FnMut(&Response, usize)) -> Option<usize> {
    // a clip saved with fewer parameters gets them at their defaults
    for (index, (_, default)) in TEXT_PARAMS.iter().enumerate().skip(clip.params.len()) {
        clip.params.insert(index, Param::new(*default));
    }
    let text = clip.text.as_mut()?;
    words(ui, text, width);
    type_row(ui, text, width);
    for (index, (name, default)) in TEXT_PARAMS.iter().enumerate() {
        let response = param(ui, ("text", index), name, &mut clip.params[index], *default, signals, width);
        map(&response, index);
    }
    let picked = colour_row(ui, None, text, signals, Offers::ALL);
    motion(ui, text, width);
    note(ui, "Size, tracking and position are parameters like any other: they can be modulated and mapped.");
    picked
}

/// The words, and the time {left} counts down to once they say it.
pub fn words(ui: &mut Ui, text: &mut Text, width: f32) {
    section(ui, "Text");
    ui.add_sized(Vec2::new(width, 58.0), egui::TextEdit::multiline(&mut text.lines).font(body(12.0)).margin(egui::Margin::symmetric(7, 4)))
        .hint(ui, "more-text");
    note(ui, "One line per step: Advance shows the next line on every beat or bar. {time}, {left} and {bpm} show live values.");
    if text.lines.contains("{left}") {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.add_sized(Vec2::new(52.0, ROW), egui::Label::new(egui::RichText::new("Until").font(body(12.0)).color(MUTE)));
            // a time it cannot read counts nothing down: say so in red rather than show 0:00 unexplained
            let colour = if engine::until_seconds(&text.until).is_some() { FG } else { RED };
            ui.add_sized(
                Vec2::new(width - 56.0, ROW),
                egui::TextEdit::singleline(&mut text.until).font(mono(12.0)).text_color(colour).hint_text("HH:MM"),
            )
            .hint(ui, "more-until");
        });
    }
}

/// The Type section's first row: font and align. The values of `TEXT_PARAMS` go under it.
pub fn type_row(ui: &mut Ui, text: &mut Text, width: f32) {
    section(ui, "Type");
    let half = (width - 4.0) / 2.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let mut font = None;
        picker_sized(ui, "Font", text.font.name(), Vec2::new(half, ROW), true, |ui| {
            for option in Font::ALL {
                let face = font_face(option.name()).expect("a bundled font has its face");
                if menu::choice_in(ui, option.name(), "", option == text.font, face) {
                    font = Some(option);
                }
            }
        })
        .hint(ui, "more-font");
        if let Some(font) = font {
            text.font = font;
        }
        let align = [Align::Left, Align::Centre, Align::Right];
        let picked = align.iter().position(|a| *a == text.align).unwrap_or(1);
        let response = ui.scope(|ui| segmented(ui, &["Left", "Centre", "Right"], picked, Some(half)));
        if let Some(choice) = response.inner {
            text.align = align[choice];
        }
        response.response.hint(ui, "more-align");
    });
}

/// The text's colour: the swatches, then the picker. `node` keeps the pickers of a patch's Text nodes apart.
/// Returns the channel Map to control… was chosen on, where `offers` has it.
pub fn colour_row(ui: &mut Ui, node: Option<u32>, text: &mut Text, signals: &Signals, offers: Offers) -> Option<usize> {
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.add_sized(Vec2::new(52.0, ROW), egui::Label::new(egui::RichText::new("Colour").font(body(12.0)).color(MUTE)));
        for (number, swatch) in SWATCHES.into_iter().enumerate() {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(ROW), Sense::click());
            let colour = Color32::from_rgb((swatch[0] * 255.0) as u8, (swatch[1] * 255.0) as u8, (swatch[2] * 255.0) as u8);
            ui.painter().rect_filled(rect, 0.0, colour);
            let picked = hex(text.colour.rgb()) == hex(swatch);
            // the picked swatch is ringed in FG, so violet stays the focus ring
            if picked {
                ui.painter().rect_stroke(rect, 0.0, Stroke::new(1.5, FG), StrokeKind::Outside);
            }
            reachable(ui, &response, || {
                egui::WidgetInfo::selected(egui::Role::Button, true, picked, format!("Text colour {}", number + 1))
            });
            if response.hint(ui, "more-text-swatch").clicked() {
                text.colour.set_rgb(swatch);
            }
        }
        let hint = || crate::info::text("more-text-colour");
        colour_button(ui, ("text colour", node), &mut text.colour, signals, Vec2::new(40.0, ROW), offers, hint)
    });
    row.inner
}

/// How it moves with the beat: scroll, the next line, flash.
pub fn motion(ui: &mut Ui, text: &mut Text, width: f32) {
    section(ui, "Motion");
    let half = (width - 4.0) / 2.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let mut motion = None;
        picker_sized(ui, "Move", text.motion.name(), Vec2::new(half, ROW), true, |ui| {
            for option in Motion::ALL {
                if menu::choice(ui, option.name(), "", option == text.motion) {
                    motion = Some(option);
                }
            }
        })
        .hint(ui, "more-text-move");
        if let Some(motion) = motion {
            text.motion = motion;
        }
        Value::new("Every", &mut text.every, 0.25..=64.0)
            .default(4.0)
            .decimals(2)
            .suffix(" beats")
            .show(ui, half)
            .hint(ui, "more-text-every");
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let mut advance = None;
        picker_sized(ui, "Advance", text.advance.name(), Vec2::new(half, ROW), true, |ui| {
            for option in Advance::ALL {
                if menu::choice(ui, option.name(), "", option == text.advance) {
                    advance = Some(option);
                }
            }
        })
        .hint(ui, "more-advance");
        if let Some(advance) = advance {
            text.advance = advance;
        }
        let mut flash = None;
        picker_sized(ui, "Flash", text.flash.name(), Vec2::new(half, ROW), true, |ui| {
            for option in Flash::ALL {
                if menu::choice(ui, option.name(), "", option == text.flash) {
                    flash = Some(option);
                }
            }
        })
        .hint(ui, "more-flash");
        if let Some(flash) = flash {
            text.flash = flash;
        }
    });
}
