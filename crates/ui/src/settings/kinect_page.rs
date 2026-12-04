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

/// What the model row does when a button is pressed.
#[derive(Clone, Copy)]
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
        rows.row(ui, "Model", "set-people", |ui| act = model_row(ui, &state));
        rows.row(ui, "Load at start", "set-people-start", |ui| pick(ui, &["Off", "On"], &mut prefs.people_at_start));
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
        let moving = matches!(state, PeopleState::Downloading(_) | PeopleState::Loading(_));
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

/// The model's buttons for its state (Remove only where there is a model and nothing is under way, last and red),
/// then its state; what was pressed.
fn model_row(ui: &mut Ui, state: &PeopleState) -> Option<Act> {
    let buttons: &[(&str, Act)] = match state {
        PeopleState::NoModel => &[("Download", Act::Download)],
        PeopleState::DownloadFailed(_) => &[("Try again", Act::Download)],
        PeopleState::Idle => &[("Load now", Act::Load), ("Remove", Act::Remove)],
        PeopleState::Failed(_) => &[("Try again", Act::Load), ("Remove", Act::Remove)],
        PeopleState::Running(_) => &[("Remove", Act::Remove)],
        PeopleState::Downloading(share) => {
            crate::people::progress(ui, "Downloading", *share, true, None);
            return None;
        }
        PeopleState::Loading(share) => {
            crate::people::progress(ui, "Loading", *share, false, None);
            return None;
        }
    };
    let mut pressed = None;
    for (label, act) in buttons {
        let button = Button::new(label);
        let button = if matches!(act, Act::Remove) { button.danger() } else { button };
        if button.show(ui).clicked() {
            pressed = Some(*act);
        }
    }
    let (said, colour) = people_line(state);
    status(ui, &said, colour);
    pressed
}

/// The people finder's state in words and the colour of its light.
fn people_line(state: &PeopleState) -> (String, eframe::egui::Color32) {
    match state {
        PeopleState::NoModel => (format!("{:.0} MB to download", engine::people::MODEL_BYTES as f32 / 1_000_000.0), MUTE),
        PeopleState::Downloading(_) => ("Downloading".into(), MUTE),
        PeopleState::DownloadFailed(error) | PeopleState::Failed(error) => (error.clone(), RED),
        PeopleState::Idle => ("Not loaded yet".into(), MUTE),
        PeopleState::Loading(_) => ("Loading".into(), MUTE),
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
        assert_eq!(people_line(&PeopleState::NoModel).0, "123 MB to download");
        assert_eq!(people_line(&PeopleState::Running(2)).1, focus());
        assert_eq!(kinect_line(&KinectState::Streaming("Narrow")), ("Streaming Narrow".into(), focus()));
        assert_eq!(kinect_line(&KinectState::Failed("Busy".into())).1, RED);
    }
}
