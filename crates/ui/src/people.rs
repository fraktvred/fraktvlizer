//! The people finder's side of the window (`engine::people`): the dialog that offers its download the first time a
//! source with People on is drawn without the model, and its line in the status bar while it downloads, loads or
//! failed, or while People falls back to Near / Far for want of it.

use crate::App;
use crate::info::Hint;
use crate::style::*;
use eframe::egui::{self, Rect, Sense, Ui, Vec2};
use engine::people::PeopleState;

/// Whether the download dialog is up, and whether the person said Not now this run: asked once a run, after that
/// the status bar's line opens it again.
#[derive(Default)]
pub(crate) struct Asking {
    pub(crate) open: bool,
    pub(crate) declined: bool,
}

impl App {
    /// The download dialog: opens by itself when a source with People on is drawn and there is no model, until
    /// the person says Not now.
    pub(crate) fn people_dialog(&mut self, ctx: &egui::Context) {
        if !self.people.open && !self.people.declined && engine::people::asked() && engine::people::state() == PeopleState::NoModel {
            self.people.open = true;
        }
        if !self.people.open {
            return;
        }
        let mut footer = crate::dialog::Footer::new();
        footer.cancel("Not now").default("Download", true);
        let megabytes = engine::people::MODEL_BYTES as f32 / 1_000_000.0;
        let shown = crate::dialog::Dialog::modal("people finder", "People finder", &self.lit).show(ctx, footer, |ui| {
            crate::dialog::says(
                ui,
                "People needs the people finder",
                &format!(
                    "A model that finds people in the Kinect's infrared, in the dark too: RF-DETR-Seg by Roboflow \
                     (Apache-2.0). {megabytes:.0} MB, downloaded once into the settings folder. Until it runs, People \
                     keeps everything between Near and Far."
                ),
            );
        });
        if shown.cancelled || shown.picked.is_some() {
            self.people.open = false;
        }
        if shown.cancelled {
            self.people.declined = true;
        }
        if shown.picked == Some(true) {
            engine::people::download();
        }
    }

    /// Its line in the status bar, while People is asked for and the finder is not running yet, or failed. A click
    /// on a line that offers the download opens the dialog again.
    pub(crate) fn people_status(&mut self, ui: &mut Ui) {
        let state = engine::people::state();
        let line = match &state {
            PeopleState::Downloading(share) => return downloading(ui, *share),
            PeopleState::Loading => ("Loading the people finder".to_string(), MUTE),
            // the output is not the show: People keeps everything between Near and Far
            PeopleState::NoModel if engine::people::asked() => ("People needs the people finder: download it".to_string(), ORANGE),
            PeopleState::DownloadFailed(error) => (format!("{error}: try again"), RED),
            PeopleState::Failed(error) => (error.clone(), RED),
            PeopleState::NoModel | PeopleState::Idle | PeopleState::Running(_) => return,
        };
        let offers = matches!(state, PeopleState::NoModel | PeopleState::DownloadFailed(_));
        let response = ui.add(
            egui::Label::new(egui::RichText::new(&line.0).font(body(TYPE_NOTE)).color(line.1)).selectable(false).sense(Sense::click()),
        );
        if response.hint(ui, "people").clicked() && offers {
            self.people.open = true;
        }
        // the load ends without input; the standing lines wait for some (no timed redraws)
        if state == PeopleState::Loading {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
    }
}

/// "People finder" with a bar filling to `share` and the share in mono.
fn downloading(ui: &mut Ui, share: f32) {
    ui.label(egui::RichText::new("Downloading the people finder").font(body(TYPE_NOTE)).color(MUTE));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(80.0, 6.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, CONTROL);
    let filled = Rect::from_min_size(rect.min, Vec2::new(rect.width() * share.clamp(0.0, 1.0), rect.height()));
    ui.painter().rect_filled(filled, 0.0, FILL_ACTIVE);
    ui.label(egui::RichText::new(format!("{:.0} %", share * 100.0)).font(mono(TYPE_NOTE)).color(MUTE));
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
}
