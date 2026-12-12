//! A preset's name typed inline (user, 2026-12-12: no popups where not needed): Save as preset at the catalogue's
//! foot and in the preset pickers, Rename on the preset's own row. A confirmed name goes to the App as
//! `Ask::Store`.

use super::*;
use crate::info::Hint;
use crate::widgets::Button;
use engine::lfo::built_in;

/// A name being typed: its text, and whether its field was given the focus yet (only once: a click elsewhere
/// leaves it open without taking the focus back, so other fields can still be typed in).
#[derive(Clone, Debug, Default)]
pub(crate) struct Naming {
    pub text: String,
    focused: bool,
}

impl Naming {
    pub fn new(text: impl Into<String>) -> Naming {
        Naming { text: text.into(), focused: false }
    }

    /// The field takes the focus again (a name refused on ↵, which took it away).
    pub fn refocus(&mut self) {
        self.focused = false;
    }
}

/// What came of a name's field this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Typed {
    Typing,
    /// ↵, or Save clicked.
    Save,
    /// Esc, or × / Cancel clicked.
    Cancel,
    /// The field lost the focus another way (a click elsewhere).
    Left,
}

/// Why a name can't be taken as it is: one of yours has it (Save as offers Replace, Rename refuses), or a built-in
/// does (refused). `renaming` is the preset's own name, which it may keep.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Problem {
    Yours,
    BuiltIn,
}

pub(super) fn problem(name: &str, presets: &[Preset], renaming: Option<&str>) -> Option<(String, Problem)> {
    if built_in().iter().any(|preset| preset.name == name) {
        Some((format!("{name} is a built-in preset: pick another name."), Problem::BuiltIn))
    } else if renaming != Some(name) && presets.iter().any(|preset| preset.name == name) {
        let words = match renaming {
            Some(_) => format!("You have a preset named {name}: pick another name."),
            None => format!("You have a preset named {name}: Replace takes its place."),
        };
        Some((words, Problem::Yours))
    } else {
        None
    }
}

/// The name's field, `width` wide: the focus when it first shows, ↵ and Esc read as it loses it.
pub(super) fn field(ui: &mut Ui, naming: &mut Naming, width: f32, hint: &'static str) -> Typed {
    let field = crate::widgets::field(ui, &mut naming.text, "Preset name", width).hint(ui, hint);
    if !naming.focused {
        field.request_focus();
        naming.focused = true;
    }
    if !field.lost_focus() {
        return Typed::Typing;
    }
    let (enter, escape) = ui.input(|input| (input.key_pressed(egui::Key::Enter), input.key_pressed(egui::Key::Escape)));
    if enter {
        Typed::Save
    } else if escape {
        Typed::Cancel
    } else {
        Typed::Left
    }
}

/// One line in a picker's place: the field, Save (Replace in red over one of yours) and ×. A name that can't be
/// taken is said as the app declining, and the line stays.
pub(super) fn line(ui: &mut Ui, naming: &mut Naming, presets: &[Preset], width: f32) -> Typed {
    let problem = problem(naming.text.trim(), presets, None);
    let answer = 56.0;
    let mut typed = Typed::Typing;
    ui.allocate_ui_with_layout(Vec2::new(width, crate::style::ROW), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        typed = field(ui, naming, width - answer - crate::style::ROW - 8.0, "lfo-preset-name");
        let button =
            if matches!(problem, Some((_, Problem::Yours))) { Button::new("Replace").danger() } else { Button::new("Save").default() };
        if button.width(answer).show(ui).hint(ui, "lfo-save-confirm").clicked() {
            typed = Typed::Save;
        }
        if Button::icon(crate::icons::Icon::Cross, "Cancel").quiet().show(ui).hint(ui, "lfo-save-cancel").clicked() {
            typed = Typed::Cancel;
        }
    });
    if typed == Typed::Save
        && let Some(words) = refusal(naming.text.trim(), &problem)
    {
        ask(ui.ctx(), Ask::Refuse(words));
        naming.refocus();
        return Typed::Typing;
    }
    typed
}

/// Why Save can't go ahead: an empty name, or a built-in's. One of yours is Replace, which goes ahead.
pub(super) fn refusal(name: &str, problem: &Option<(String, Problem)>) -> Option<String> {
    if name.is_empty() {
        Some("Type a name for the preset.".into())
    } else if let Some((words, Problem::BuiltIn)) = problem {
        Some(words.clone())
    } else {
        None
    }
}

/// Hands the App a preset to save from `modulation` under `name`, in Yours.
pub(super) fn store_new(ctx: &egui::Context, name: &str, modulation: Modulation) {
    let draft = PresetDraft { name: name.trim().to_string(), folder: engine::lfo::YOURS.into(), saving: Some(modulation), renaming: None };
    store(ctx, draft);
}

/// Hands the App a rename of your preset `old` to `name`, in its folder.
pub(super) fn store_rename(ctx: &egui::Context, old: &str, name: &str, folder: &str) {
    let draft = PresetDraft { name: name.trim().to_string(), folder: folder.to_string(), saving: None, renaming: Some(old.to_string()) };
    store(ctx, draft);
}

fn store(ctx: &egui::Context, draft: PresetDraft) {
    ask(ctx, Ask::Store(draft));
    // an editor drawn by the App comes after it took this frame's asks: it takes this one next frame
    ctx.request_repaint();
}
