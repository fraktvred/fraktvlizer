//! The user's LFO presets (`lfo_presets.json` in the settings folder, written by the settings writer and
//! carried by Export settings), the Save as preset dialog, and the editor's asks the App answers.

use super::*;
use crate::App;
use crate::info::Hint;
use engine::lfo::{YOURS, built_in};

/// The file in the settings folder.
pub(crate) const FILE: &str = "lfo_presets.json";

/// Save as preset… or Rename…, while its dialog is open.
#[derive(Clone, Debug)]
pub(crate) struct PresetDraft {
    pub name: String,
    pub folder: String,
    /// What it saves: a value's modulation (Save as), or None to rename `renaming`.
    pub saving: Option<Modulation>,
    pub renaming: Option<String>,
}

/// A name for a copy of `name` no preset has: "Name 2", "Name 3"…
fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    (2..).map(|n| format!("{name} {n}")).find(|candidate| !taken(candidate)).unwrap_or_else(|| name.to_string())
}

impl App {
    fn lfo_name_taken(&self, name: &str) -> bool {
        self.lfo_presets.iter().chain(built_in()).any(|preset| preset.name == name)
    }

    /// Writes the user's presets through the settings writer.
    fn save_lfo_presets(&mut self) {
        let Some(file) = self.settings.as_ref().map(|dir| dir.join(FILE)) else { return };
        let presets = self.lfo_presets.clone();
        self.writer.write(file, move || serde_json::to_string_pretty(&presets));
    }

    /// Reads the user's presets from the settings folder, mended: at start and after Import.
    pub(crate) fn read_lfo_presets(&mut self) {
        let mut presets: Vec<Preset> = crate::files::read_setting(self.settings.as_deref(), FILE);
        for preset in &mut presets {
            preset.mend();
        }
        self.lfo_presets = presets;
    }

    /// Each frame: tells the rows the presets and gates, answers what the editor asked, draws the Save as
    /// dialog and the window when no value row drew it.
    pub(crate) fn lfo_tend(&mut self, ctx: &egui::Context, show: &mut engine::Show) {
        let mut gates_mapped = [false; engine::GATES];
        for (n, mapped) in gates_mapped.iter_mut().enumerate() {
            *mapped = self.mappings.iter().any(|mapping| mapping.target == crate::controls::Target::Gate(n) && mapping.source.is_some());
        }
        share(ctx, Shared { presets: Arc::new(self.lfo_presets.clone()), gates_mapped });
        for asked in take_asks(ctx) {
            match asked {
                Ask::SaveAs(modulation) => {
                    let base = preset_of(&modulation, &self.lfo_presets).map(|(preset, _)| preset.name).unwrap_or_else(|| "My LFO".into());
                    let name = if self.lfo_name_taken(&base) { free_name(&base, |n| self.lfo_name_taken(n)) } else { base };
                    self.lfo_draft = Some(PresetDraft { name, folder: YOURS.into(), saving: Some(modulation), renaming: None });
                }
                Ask::Rename(name) => {
                    if let Some(preset) = self.lfo_presets.iter().find(|preset| preset.name == name) {
                        let folder = preset.folder.clone();
                        self.lfo_draft = Some(PresetDraft { name: name.clone(), folder, saving: None, renaming: Some(name) });
                    }
                }
                Ask::Duplicate(name) => {
                    let Some(mut copy) = self.lfo_presets.iter().chain(built_in()).find(|preset| preset.name == name).cloned() else {
                        continue;
                    };
                    copy.name = free_name(&name, |n| self.lfo_name_taken(n));
                    if built_in().iter().any(|preset| preset.name == name) {
                        copy.folder = YOURS.into();
                    }
                    self.say(Ok(format!("Duplicated {name} as {}.", copy.name)));
                    self.lfo_presets.push(copy);
                    self.save_lfo_presets();
                }
                Ask::Delete(name) => {
                    let before = self.lfo_presets.len();
                    self.lfo_presets.retain(|preset| preset.name != name);
                    if self.lfo_presets.len() < before {
                        // values picked from it keep playing it, under its name
                        self.say(Ok(format!("Deleted the preset {name}. Values set from it play on as they are.")));
                        self.save_lfo_presets();
                    }
                }
                Ask::MapGate(n) => self.map_to(crate::controls::Target::Gate((n as usize).saturating_sub(1)), show),
                Ask::Refuse(words) => self.refuse(words),
                Ask::Undo { redo } => self.perform_undo(show, redo),
            }
        }
        self.lfo_preset_dialog(ctx);
        let signals = self.signals();
        show_unattached(ctx, &signals);
    }

    /// Save as preset… and Rename…: a name and a folder; a name another of yours has asks to Replace it,
    /// in red, and a built-in's name can't be taken.
    fn lfo_preset_dialog(&mut self, ctx: &egui::Context) {
        let Some(draft) = &mut self.lfo_draft else { return };
        let name = draft.name.trim().to_string();
        let built = built_in().iter().any(|preset| preset.name == name);
        let own = self.lfo_presets.iter().any(|preset| preset.name == name && draft.renaming.as_deref() != Some(&name));
        let mut footer = crate::dialog::Footer::new();
        footer.cancel("Cancel");
        if own {
            footer.danger("Replace", true);
        } else {
            footer.default(if draft.saving.is_some() { "Save" } else { "Rename" }, true);
            footer.enabled(!name.is_empty() && !built);
        }
        if built {
            footer.note(format!("{name} is a built-in preset: pick another name."), crate::style::ORANGE);
        } else if own {
            footer.note(format!("You have a preset named {name}: Replace takes its place."), crate::style::ORANGE);
        }
        let mut folders: Vec<String> = vec![YOURS.to_string()];
        for preset in &self.lfo_presets {
            if !folders.contains(&preset.folder) {
                folders.push(preset.folder.clone());
            }
        }
        let title = if draft.saving.is_some() { "Save as preset" } else { "Rename preset" };
        let shown = crate::dialog::Dialog::modal("lfo preset", title, &self.lit).show(ctx, footer, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            crate::widgets::field(ui, &mut draft.name, "Name", 280.0).hint(ui, "lfo-preset-name");
            let mut chosen = None;
            crate::widgets::picker(ui, "Folder", &draft.folder, 280.0, |ui| {
                for folder in &folders {
                    if crate::menu::choice(ui, folder, "", *folder == draft.folder) {
                        chosen = Some(folder.clone());
                    }
                }
            })
            .hint(ui, "lfo-preset-folder");
            if let Some(folder) = chosen {
                draft.folder = folder;
            }
        });
        if shown.cancelled {
            self.lfo_draft = None;
            return;
        }
        if shown.picked != Some(true) {
            return;
        }
        let Some(draft) = self.lfo_draft.take() else { return };
        let name = draft.name.trim().to_string();
        let folder = if draft.folder.trim().is_empty() { YOURS.to_string() } else { draft.folder.clone() };
        match (&draft.saving, &draft.renaming) {
            (Some(modulation), _) => {
                self.lfo_presets.retain(|preset| preset.name != name);
                let mut preset = Preset::from(&name, &folder, modulation);
                preset.mend();
                self.lfo_presets.push(preset);
                // the value it was saved from takes the new preset's name, if nothing moved it meanwhile
                let mut editor = state(ctx);
                editor.saved = Some((modulation.clone(), name.clone()));
                set_state(ctx, editor);
                self.say(Ok(format!("Saved the preset {name} in {folder}.")));
            }
            (None, Some(old)) => {
                self.lfo_presets.retain(|preset| preset.name != name || preset.name == *old);
                if let Some(preset) = self.lfo_presets.iter_mut().find(|preset| preset.name == *old) {
                    preset.name = name.clone();
                    preset.folder = folder;
                }
                self.say(Ok(format!("Renamed {old} to {name}. Values set from it keep its old name.")));
            }
            (None, None) => return,
        }
        self.save_lfo_presets();
    }
}
