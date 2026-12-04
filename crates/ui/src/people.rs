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
            PeopleState::Downloading(share) => return progress(ui, "Downloading the people finder", Some(*share), Some(80.0)),
            PeopleState::Loading => return progress(ui, "Loading the people finder", None, Some(80.0)),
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
    }
}

/// `words` with a bar `width` wide (None: what is left, less the share's room): filling to `share` with the share in
/// mono, or for None (a load, which says nothing until it ends) a block running across, round and round. Redraws while it
/// shows: it moves without input.
pub(crate) fn progress(ui: &mut Ui, words: &str, share: Option<f32>, width: Option<f32>) {
    ui.label(egui::RichText::new(words).font(body(TYPE_NOTE)).color(MUTE));
    let width = width.unwrap_or_else(|| ui.available_width() - if share.is_some() { 40.0 } else { 0.0 });
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 6.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, CONTROL);
    let (from, to) = match share {
        Some(share) => (0.0, share.clamp(0.0, 1.0)),
        None => {
            // a third of the bar running in from the left and out at the right, every 1.5 s, cut at the bar's ends
            let lap = (ui.input(|input| input.time) / 1.5).fract() as f32;
            let start = lap * (4.0 / 3.0) - 1.0 / 3.0;
            (start.max(0.0), (start + 1.0 / 3.0).min(1.0))
        }
    };
    let filled = Rect::from_x_y_ranges(rect.left() + rect.width() * from..=rect.left() + rect.width() * to, rect.y_range());
    ui.painter().rect_filled(filled, 0.0, FILL_ACTIVE);
    if let Some(share) = share {
        ui.label(egui::RichText::new(format!("{:.0} %", share * 100.0)).font(mono(TYPE_NOTE)).color(MUTE));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
    } else {
        // smooth only at the frame rate; the bar is the one thing moving while it shows
        ui.ctx().request_repaint();
    }
}
