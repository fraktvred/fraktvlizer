//! Settings › Plugins: the FFGL plugin folders and the plugins found in them (`crate::plugins`).
use super::{Rows, status};
use crate::App;
use crate::files::Settings;
use crate::style::*;
use crate::widgets::Button;
use eframe::egui::{self, Ui};
use engine::ffgl::PluginKind;
use std::path::{Path, PathBuf};

impl App {
    pub(super) fn plugin_settings(&mut self, ui: &mut Ui, rows: &mut Rows, prefs: &mut Settings) {
        rows.heading(ui, "Folders");
        let own = self.settings.as_deref().map(engine::ffgl::own_folder);
        let defaults = crate::plugins::folders(self.settings.as_deref(), &[]);
        let (mut removed, mut reveal) = (None, None);
        for folder in crate::plugins::folders(self.settings.as_deref(), &prefs.plugin_folders) {
            let whose = if own.as_ref() == Some(&folder) {
                "this app's"
            } else if defaults.contains(&folder) {
                "Resolume's"
            } else {
                "added"
            };
            rows.row(ui, &shortened(&folder), "set-plugin-folder", |ui| {
                if whose == "added" && Button::new("Remove").quiet().show(ui).clicked() {
                    removed = Some(folder.clone());
                }
                if folder.is_dir() && Button::new("Show").quiet().show(ui).clicked() {
                    reveal = Some(folder.clone());
                }
                ui.label(egui::RichText::new(whose).font(mono(TYPE_TAG)).color(MUTE));
            });
        }
        let looking = self.plugins.looking();
        let (mut add, mut again) = (false, false);
        rows.row(ui, "Look in", "set-plugin-add", |ui| {
            again = Button::new("Look again").enabled(!looking).show(ui).clicked();
            add = Button::new("Add folder…").show(ui).clicked();
            if looking {
                status(ui, "Looking…", FAINT);
            }
        });
        rows.heading(ui, "Plugins found");
        let found = engine::ffgl::found();
        if found.is_empty() && rows.words.is_empty() {
            crate::widgets::note(
                ui,
                if looking { "Looking in the folders…" } else { "None yet. Put plugins in a folder above, then Look again." },
            );
        }
        let measuring = self.plugins.measuring();
        for plugin in &found {
            let file = plugin.file();
            rows.row(ui, &crate::plugins::name(plugin), "set-plugin", |ui| match &plugin.info {
                Ok(info) if info.kind == PluginKind::Source => status(ui, "Source, comes later", focus()),
                Ok(_) => match self.plugins.cost(&file) {
                    Some(Err(why)) => status(ui, &why, ORANGE),
                    cost => {
                        status(ui, "Effect", focus());
                        let shown = match cost {
                            Some(Ok(ms)) => format!("{ms:.1} ms"),
                            _ if measuring.as_ref() == Some(&file) => "measuring…".into(),
                            _ => "not measured yet".into(),
                        };
                        ui.label(egui::RichText::new(shown).font(mono(TYPE_TAG)).color(MUTE));
                    }
                },
                Err(why) => status(ui, why, ORANGE),
            });
        }
        if let Some(folder) = removed {
            prefs.plugin_folders.retain(|kept| *kept != folder);
            again = true;
        }
        if add && let Some(folder) = rfd::FileDialog::new().set_title("A folder of FFGL plugins").pick_folder() {
            if !prefs.plugin_folders.contains(&folder) {
                prefs.plugin_folders.push(folder);
            }
            again = true;
        }
        if let Some(folder) = reveal
            && let Err(e) = engine::program::reveal(&folder)
        {
            self.say(Err(format!("Could not open {}: {e}", folder.display())));
        }
        if again {
            self.look_for_plugins(false, &prefs.plugin_folders);
        }
    }
}

/// `folder` with the home folder as `~`, as Finder's Go to Folder takes it.
fn shortened(folder: &Path) -> String {
    match std::env::var_os("HOME").map(PathBuf::from).and_then(|home| folder.strip_prefix(home).ok().map(Path::to_path_buf)) {
        Some(inside) => format!("~/{}", inside.display()),
        None => folder.display().to_string(),
    }
}
