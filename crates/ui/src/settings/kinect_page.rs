//! Settings › Kinect: the Azure Kinects plugged in and what each streams, and the people finder People needs
//! (`engine::people`): its download, its load, Load at start and its removal. Its own page, not under Inputs, since
//! few rigs have a Kinect (user, 2026-12-04). The download dialog and the status bar's line stay as they are; this
//! is a second way to the same download.
use super::{Rows, pick, status, status_parts};
use crate::App;
use crate::files::Settings;
use crate::style::*;
use crate::widgets::Button;
use eframe::egui::Ui;
use engine::KinectState;
use engine::people::PeopleState;
use std::time::Duration;

/// What the people finder row does when its button is pressed.
enum Act {
    Download,
    Load,
    Remove,
}

impl App {
    pub(super) fn kinect_settings(&mut self, ui: &mut Ui, rows: &mut Rows, prefs: &mut Settings) {
        rows.heading(ui, "Kinects");
        let kinects = engine::kinect_states();
        if kinects.is_empty() {
            rows.row(ui, "Kinects", "set-kinects", |ui| status(ui, "None plugged in", MUTE));
        }
        for (n, (serial, state)) in kinects.iter().enumerate() {
            let (said, colour) = kinect_line(state);
            // a row's name is its id, so each is numbered
            rows.row(ui, &format!("Kinect {}", n + 1), "set-kinects", |ui| status_parts(ui, &[serial.clone(), said], colour));
        }
        rows.heading(ui, "People finder");
        let state = engine::people::state();
        let mut act = None;
        rows.row(ui, "People finder", "set-people", |ui| act = people_row(ui, &state));
        rows.row(ui, "Load at start", "set-people-start", |ui| pick(ui, &["Off", "On"], &mut prefs.people_at_start));
        let removable = engine::people::model_path().is_some_and(|path| path.exists())
            && !matches!(state, PeopleState::Downloading(_) | PeopleState::Loading);
        rows.row(ui, "Model", "set-people-model", |ui| {
            if Button::new("Remove").danger().enabled(removable).show(ui).clicked() {
                act = Some(Act::Remove);
            }
            let megabytes = engine::people::MODEL_BYTES as f32 / 1_000_000.0;
            let about = format!("RF-DETR-Seg Nano, {megabytes:.0} MB");
            ui.label(eframe::egui::RichText::new(about).font(body(12.0)).color(MUTE));
        });
        match act {
            Some(Act::Download) => engine::people::download(),
            Some(Act::Load) => engine::people::load(),
            Some(Act::Remove) => match engine::people::remove() {
                Ok(()) => self.say(Ok("The people finder's model is deleted: People keeps everything between Near and Far".into())),
                Err(error) => self.say(Err(error)),
            },
            None => {}
        }
        // what changes by itself: a download's share, a load ending, a Kinect plugged in (no input comes with those)
        let moving = matches!(state, PeopleState::Downloading(_) | PeopleState::Loading);
        ui.ctx().request_repaint_after(Duration::from_millis(if moving { 250 } else { 2000 }));
    }
}

/// What a Kinect's stream does, in words and the colour of its light.
fn kinect_line(state: &KinectState) -> (String, eframe::egui::Color32) {
    match state {
        KinectState::Idle => ("Idle until a clip draws it".into(), MUTE),
        KinectState::Starting => ("Starting".into(), MUTE),
        KinectState::Streaming(view) => (format!("Streaming {view}"), focus()),
        KinectState::Failed(error) => (error.clone(), RED),
    }
}

/// The people finder's state and the one button that moves it on; what was pressed.
fn people_row(ui: &mut Ui, state: &PeopleState) -> Option<Act> {
    let (button, act) = match state {
        PeopleState::NoModel => (Some("Download"), Act::Download),
        PeopleState::DownloadFailed(_) => (Some("Try again"), Act::Download),
        PeopleState::Idle => (Some("Load now"), Act::Load),
        PeopleState::Failed(_) => (Some("Try again"), Act::Load),
        PeopleState::Downloading(_) | PeopleState::Loading | PeopleState::Running(_) => (None, Act::Load),
    };
    let pressed = button.is_some_and(|label| Button::new(label).show(ui).clicked());
    let (said, colour) = people_line(state);
    status(ui, &said, colour);
    pressed.then_some(act)
}

/// The people finder's state in words and the colour of its light.
fn people_line(state: &PeopleState) -> (String, eframe::egui::Color32) {
    match state {
        PeopleState::NoModel => ("Not downloaded".into(), MUTE),
        PeopleState::Downloading(share) => (format!("Downloading, {:.0} %", share * 100.0), MUTE),
        PeopleState::DownloadFailed(error) | PeopleState::Failed(error) => (error.clone(), RED),
        PeopleState::Idle => ("Downloaded, loads when People asks".into(), MUTE),
        PeopleState::Loading => ("Loading".into(), MUTE),
        PeopleState::Running(_) => ("Ready".into(), focus()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each state says something, errors in red, a running finder or stream in the focus colour.
    #[test]
    fn every_state_has_its_line() {
        assert_eq!(people_line(&PeopleState::Failed("No CoreML".into())), ("No CoreML".into(), RED));
        assert_eq!(people_line(&PeopleState::Downloading(0.456)).0, "Downloading, 46 %");
        assert_eq!(people_line(&PeopleState::Running(2)).1, focus());
        assert_eq!(kinect_line(&KinectState::Streaming("Narrow")), ("Streaming Narrow".into(), focus()));
        assert_eq!(kinect_line(&KinectState::Failed("Busy".into())).1, RED);
    }
}
