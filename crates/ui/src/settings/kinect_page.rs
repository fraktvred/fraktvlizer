//! Settings › Kinect: the Azure Kinects plugged in, how each one's depth and colour camera come (with advice where
//! frames are lost on USB), and the people finder People needs
//! (`engine::people`): its download, its load, Load at start and its removal. Its own page, not under Inputs, since
//! few rigs have a Kinect (user, 2026-12-04). The download dialog and the status bar's line stay as they are; this
//! is a second way to the same download.
use super::{Rows, pick, status, status_parts};
use crate::App;
use crate::files::Settings;
use crate::style::*;
use crate::widgets::Button;
use eframe::egui::{Color32, Ui};
use engine::people::PeopleState;
use engine::{Flow, KinectState};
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
        for (n, kinect) in kinects.iter().enumerate() {
            // a row's name is its id, so each is numbered
            let name = format!("Kinect {}", n + 1);
            let (mut depth, light) = depth_line(&kinect.depth, kinect.view);
            depth.insert(0, kinect.serial.clone());
            rows.row(ui, &name, "set-kinects", |ui| status_parts(ui, &depth, light));
            let (colour, light) = colour_line(&kinect.colour);
            rows.row(ui, &format!("{name} colour camera"), "set-kinect-colour", |ui| status_parts(ui, &colour, light));
            if lost_on_usb(kinect) {
                rows.row(ui, "", "set-kinect-usb", |ui| status(ui, "Lost on USB: try another USB 3 port, plugged in directly", ORANGE));
            }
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
        // what changes by itself, a load or download ending or a Kinect plugged in, comes without input (a bar
        // that shows redraws itself)
        ui.ctx().request_repaint_after(Duration::from_secs(2));
    }
}

/// Under this many frames a second a Kinect's depth or colour camera, both asked for 30, is losing frames.
const FEW_FPS: f32 = 20.0;

/// How a Kinect's depth comes, in words and the colour of its light.
fn depth_line(flow: &Flow, view: Option<&str>) -> (Vec<String>, Color32) {
    let view = view.unwrap_or("");
    match flow {
        Flow::Running { fps, .. } => {
            (vec![format!("Depth {view}"), format!("{fps:.0} fps")], if *fps < FEW_FPS { ORANGE } else { focus() })
        }
        Flow::Stalled(seconds) => (vec![format!("No depth for {seconds} s")], RED),
        other => (vec![format!("Depth {}", flow_words(other))], flow_light(other)),
    }
}

/// How a Kinect's colour camera comes, in words and the colour of its light.
fn colour_line(flow: &Flow) -> (Vec<String>, Color32) {
    match flow {
        Flow::Running { cut_off: true, .. } => (vec!["Cut-off frames".into()], ORANGE),
        Flow::Running { fps, .. } => (vec![format!("{fps:.0} fps")], if *fps < FEW_FPS { ORANGE } else { focus() }),
        Flow::Stalled(seconds) => (vec![format!("No picture for {seconds} s")], RED),
        other => {
            // alone on its row, so it starts a sentence
            let mut words = flow_words(other);
            if let Some(first) = words.get_mut(0..1) {
                first.make_ascii_uppercase();
            }
            (vec![words], flow_light(other))
        }
    }
}

/// Idle, starting and failed, alike for depth and colour.
fn flow_words(flow: &Flow) -> String {
    match flow {
        Flow::Idle => "idle until a clip draws it".into(),
        Flow::Failed(error) => error.clone(),
        _ => "starting".into(),
    }
}

fn flow_light(flow: &Flow) -> Color32 {
    if matches!(flow, Flow::Failed(_)) { RED } else { MUTE }
}

/// Whether the Kinect's depth or colour camera loses frames on its way in: too few, none, or cut off (on an
/// AMD chipset's USB port the colour camera sent cut-off frames, then none; 2026-12-05).
fn lost_on_usb(kinect: &KinectState) -> bool {
    [&kinect.depth, &kinect.colour].into_iter().any(|flow| match flow {
        Flow::Running { fps, cut_off } => *cut_off || *fps < FEW_FPS,
        Flow::Stalled(_) => true,
        _ => false,
    })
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
            crate::people::progress(ui, "Downloading", Some(*share), None);
            return None;
        }
        PeopleState::Loading => {
            crate::people::progress(ui, "Loading", None, None);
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
        assert_eq!(people_line(&PeopleState::NoModel).0, "123 MB to download");
        assert_eq!(people_line(&PeopleState::Running(2)).1, focus());
        let running = |fps, cut_off| Flow::Running { fps, cut_off };
        assert_eq!(depth_line(&running(29.6, false), Some("Narrow")), (vec!["Depth Narrow".into(), "30 fps".into()], focus()));
        assert_eq!(depth_line(&Flow::Failed("Busy".into()), None).1, RED);
        assert_eq!(depth_line(&Flow::Stalled(6), Some("Wide")), (vec!["No depth for 6 s".into()], RED));
        assert_eq!(colour_line(&running(30.0, true)), (vec!["Cut-off frames".into()], ORANGE));
        assert_eq!(colour_line(&running(4.0, false)).1, ORANGE);
        assert_eq!(colour_line(&Flow::Idle), (vec!["Idle until a clip draws it".into()], MUTE));
    }

    /// The USB advice shows where depth or colour lose frames, and not while they come whole or sit idle.
    #[test]
    fn frames_lost_on_usb_bring_the_advice() {
        let kinect = |depth, colour| KinectState { serial: "1".into(), depth, view: Some("Wide"), colour };
        let whole = Flow::Running { fps: 30.0, cut_off: false };
        assert!(!lost_on_usb(&kinect(whole.clone(), Flow::Idle)));
        assert!(!lost_on_usb(&kinect(Flow::Starting, Flow::Failed("No camera".into()))));
        assert!(lost_on_usb(&kinect(whole.clone(), Flow::Running { fps: 30.0, cut_off: true })));
        assert!(lost_on_usb(&kinect(Flow::Stalled(3), Flow::Idle)));
        assert!(lost_on_usb(&kinect(Flow::Running { fps: 9.0, cut_off: false }, whole)));
    }
}
