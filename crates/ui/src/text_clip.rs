//! A text's settings in the inspector, after the Panels board: the text, its type (font, size, align,
//! tracking, colour), where it sits, and its motion (scroll, advance a line, flash). `text_block` is a
//! text clip's; a patch's Text node shows the same parts round its own value rows (`patch/inspector.rs`).
use engine::{Advance, Align, Clip, Flash, Font, Motion, Param, Signals, TEXT_PARAMS, Text};

use crate::colour_picker::{Offers, colour_button, hex};
use crate::info::Hint;
use crate::menu;
use crate::params::param_read;
use crate::style::*;
use crate::text_looks;
use crate::widgets::{Value, note, picker_sized, reachable, section, segmented};
use eframe::egui::{self, Color32, Response, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::path::Path;

/// The colours the board offers, then a picker for any other.
const SWATCHES: [[f32; 3]; 4] = [[0.973, 0.961, 0.949], [0.278, 0.059, 0.957], [0.643, 0.141, 0.231], [0.957, 0.494, 0.204]];

/// What each of `TEXT_PARAMS` does, by position; a Text node's are the same.
pub const TEXT_ABOUT: [&str; TEXT_PARAMS.len()] = [
    "How high a line is.",
    "The space between letters.",
    "Where the text sits across the picture.",
    "Where the text sits down the picture.",
    "Hollows the letters from the inside out: 0 is filled, 1 a thin line.",
    "How far apart the lines sit; 0.5 is the font's own spacing.",
];

/// `map` makes a parameter's value box mappable (Map mode spot and Map to control…), by index; `show_path` is the
/// show's file, beside which font files are found.
/// Returns the channel of the text's colour Map to control… was chosen on (0 Hue, 1 Saturation, 2 Brightness).
pub fn text_block(
    ui: &mut Ui,
    clip: &mut Clip,
    signals: &Signals,
    width: f32,
    show_path: &Path,
    map: &mut dyn FnMut(&Response, usize),
) -> Option<usize> {
    // a clip saved with fewer parameters gets them at their defaults
    for (index, (_, default)) in TEXT_PARAMS.iter().enumerate().skip(clip.params.len()) {
        clip.params.insert(index, Param::new(*default));
    }
    words(ui, clip.text.as_mut()?, width);
    if text_looks::has_looks(clip) {
        section(ui, "Look");
        let now = text_looks::picked(clip).unwrap_or(usize::MAX);
        let row = ui.scope(|ui| segmented(ui, &text_looks::LOOKS, now, Some(width)));
        if let Some(index) = row.inner {
            text_looks::apply(clip, index);
        }
        row.response.hint(ui, "more-text-look");
    }
    let text = clip.text.as_mut()?;
    type_row(ui, text, width, show_path);
    for (index, (name, default)) in TEXT_PARAMS.iter().enumerate() {
        let meta = (*default, engine::Reading::Plain, TEXT_ABOUT[index]);
        let response = param_read(ui, ("text", index), name, &mut clip.params[index], meta, signals, width);
        map(&response, index);
    }
    let picked = colour_row(ui, None, text, signals, Offers::ALL);
    motion(ui, text, width);
    note(ui, "Size to Line spacing are parameters like any other: they can be modulated and mapped.");
    picked
}

/// An Image clip's Logo look: which of the text looks it wears, and how loud.
pub fn logo_rows(ui: &mut Ui, clip: &mut Clip, width: f32) {
    section(ui, "Logo look");
    let (kind, look) = text_looks::logo_worn(clip);
    let row = ui.scope(|ui| segmented(ui, &text_looks::LOGO_KINDS, kind, Some(width)));
    if let Some(picked) = row.inner {
        text_looks::apply_logo(clip, picked, look.unwrap_or(0));
    }
    row.response.hint(ui, "more-logo-kind");
    if kind > 0 {
        let row = ui.scope(|ui| segmented(ui, &text_looks::LOOKS, look.unwrap_or(usize::MAX), Some(width)));
        if let Some(picked) = row.inner {
            text_looks::apply_logo(clip, kind, picked);
        }
        row.response.hint(ui, "more-logo-look");
    }
}

/// The words, and the time {left} counts down to once they say it.
pub fn words(ui: &mut Ui, text: &mut Text, width: f32) {
    section(ui, "Text");
    ui.add_sized(Vec2::new(width, 58.0), egui::TextEdit::multiline(&mut text.lines).font(body(12.0)).margin(egui::Margin::symmetric(7, 4)))
        .hint(ui, "more-text");
    note(ui, "Advance shows the next line or word on every beat or bar. {time}, {left} and {bpm} show live values.");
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

/// The Type section's first row: font (a bundled one, a file beside the show at `show_path`, or any other file) and
/// align. The values of `TEXT_PARAMS` go under it.
pub fn type_row(ui: &mut Ui, text: &mut Text, width: f32, show_path: &Path) {
    section(ui, "Type");
    let half = (width - 4.0) / 2.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let own = text.font_file.clone();
        // a file is drawn instead of the bundled font, so picking a bundled one lets the file go
        let (mut bundled, mut file, mut browse) = (None, None, false);
        let current = own.as_deref().map_or_else(|| text.font.name().to_string(), crate::three::font_name);
        picker_sized(ui, "Font", &current, Vec2::new(half, ROW), true, |ui| {
            for option in Font::ALL {
                let face = font_face(option.name()).expect("a bundled font has its face");
                if menu::choice_in(ui, option.name(), "", own.is_none() && option == text.font, face) {
                    bundled = Some(option);
                }
            }
            menu::separator(ui);
            // read from the disk only while the list is open
            let mut files = crate::media::show_fonts(show_path);
            if let Some(own) = own.as_ref().filter(|own| !files.iter().any(|(_, path)| path == *own)) {
                files.push((current.clone(), own.clone()));
            }
            for (name, path) in files {
                if menu::choice(ui, &name, "", own.as_ref() == Some(&path)) {
                    file = Some(path);
                }
            }
            browse = menu::choice(ui, "Font file…", "", false);
        })
        .hint(ui, "more-font");
        if browse {
            let picked = rfd::FileDialog::new().add_filter("Font", &crate::media::FONT_EXTENSIONS).pick_file();
            file = picked.map(|path| path.to_string_lossy().into_owned());
        }
        if let Some(font) = bundled {
            (text.font, text.font_file) = (font, None);
        }
        if file.is_some() {
            text.font_file = file;
        }
        let align = [Align::Left, Align::Centre, Align::Right];
        let picked = align.iter().position(|a| *a == text.align).unwrap_or(1);
        let response = ui.scope(|ui| segmented(ui, &["Left", "Centre", "Right"], picked, Some(half)));
        if let Some(choice) = response.inner {
            text.align = align[choice];
        }
        response.response.hint(ui, "more-align");
    });
    if text.font_file.as_deref().is_some_and(engine::font_file_failed) {
        let why = format!("This font file can't be read, so the text shows in {}. Pick another, or relink it in Media.", text.font.name());
        ui.label(egui::RichText::new(why).font(body(11.0)).color(RED));
    }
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
