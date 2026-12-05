//! Settings › Kinect: the Azure Kinects plugged in, how each one's depth and colour camera come (with advice where
//! frames are lost on USB), and the people finder People needs
//! (`engine::people`): its download, its load, Load at start and its removal. Its own page, not under Inputs, since
//! few rigs have a Kinect (user, 2026-12-04). The download dialog and the status bar's line stay as they are; this
//! is a second way to the same download.
use super::{Rows, pick, status};
use crate::App;
use crate::files::Settings;
use crate::style::*;
use crate::widgets::Button;
use eframe::egui::{Color32, Ui};
use engine::people::PeopleState;
use engine::{Flow, KinectState};
use std::time::{Duration, Instant};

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
        self.tend_kinect_test(ui, &kinects);
        let several = kinects.len() > 1;
        for (n, kinect) in kinects.iter().enumerate() {
            // a row's name is its id: with one Kinect plain names, with more each numbered, so one Kinect never
            // reads as two (user, 2026-12-05)
            let name = |what: &str| if several { format!("Kinect {} {}", n + 1, what.to_lowercase()) } else { what.to_string() };
            let test = self.kinect_test.as_ref().filter(|test| test.serial == kinect.serial);
            let mut start = false;
            rows.row(ui, &if several { format!("Kinect {}", n + 1) } else { "Kinect".into() }, "set-kinects", |ui| {
                let label = if test.is_some_and(|test| test.verdict.is_none()) { "Testing\u{2026}" } else { "Test" };
                start = Button::new(label).show(ui).clicked();
                status(ui, &kinect.serial, MUTE);
            });
            if start && test.is_none_or(|test| test.verdict.is_some()) {
                self.kinect_test = Some(KinectTest::new(&kinect.serial));
            }
            let (depth, light) = depth_line(&kinect.depth, kinect.view);
            rows.row(ui, &name("Depth"), "set-kinect-depth", |ui| status(ui, &depth, light));
            let (colour, light) = colour_line(&kinect.colour);
            rows.row(ui, &name("Colour camera"), "set-kinect-colour", |ui| status(ui, &colour, light));
            let test = self.kinect_test.as_ref().filter(|test| test.serial == kinect.serial);
            if let Some(test) = test {
                let (said, light) = test.line();
                rows.row(ui, &name("Test"), "set-kinect-test", |ui| status(ui, &said, light));
            }
            if lost_on_usb(kinect) || test.is_some_and(|test| test.verdict.as_ref().is_some_and(|verdict| verdict.lost)) {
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

/// How a Kinect's depth comes, one short line (a row's line is cut, never wrapped) and the colour of its light.
fn depth_line(flow: &Flow, view: Option<&str>) -> (String, Color32) {
    match flow {
        Flow::Running { fps, .. } => (format!("{}, {fps:.0} fps", view.unwrap_or("Wide")), if *fps < FEW_FPS { ORANGE } else { focus() }),
        other => flow_line(other),
    }
}

/// How a Kinect's colour camera comes, one short line and the colour of its light.
fn colour_line(flow: &Flow) -> (String, Color32) {
    match flow {
        Flow::Running { cut_off: true, .. } => ("Cut-off frames".into(), ORANGE),
        Flow::Running { fps, .. } => (format!("{fps:.0} fps"), if *fps < FEW_FPS { ORANGE } else { focus() }),
        other => flow_line(other),
    }
}

/// Idle, starting, stalled and failed, alike for depth and colour.
fn flow_line(flow: &Flow) -> (String, Color32) {
    match flow {
        Flow::Idle => ("Idle until a clip draws it".into(), MUTE),
        Flow::Stalled(seconds) => (format!("No frames for {seconds} s"), RED),
        Flow::Failed(error) => (error.clone(), RED),
        _ => ("Starting".into(), MUTE),
    }
}

/// How long a test keeps depth and colour going: the colour camera's first frame takes about 3 s through
/// DirectShow, and the rate is counted over 2 s.
const TEST_FOR: Duration = Duration::from_secs(8);
/// A test not kept going for this long (Settings was closed) has stopped.
const TEST_LEFT: Duration = Duration::from_secs(1);

/// Settings › Kinect's test of one Kinect: its depth and colour camera kept going for `TEST_FOR`, then judged.
pub(crate) struct KinectTest {
    pub(super) serial: String,
    began: Instant,
    kept: Instant,
    pub(super) verdict: Option<Verdict>,
}

/// What a test found.
pub(super) struct Verdict {
    said: String,
    passed: bool,
    /// Frames were lost on USB, so the advice shows.
    pub(super) lost: bool,
}

impl KinectTest {
    fn new(serial: &str) -> KinectTest {
        let now = Instant::now();
        KinectTest { serial: serial.into(), began: now, kept: now, verdict: None }
    }

    /// Its row's line: the time left while it runs, else its verdict.
    fn line(&self) -> (String, Color32) {
        match &self.verdict {
            None => (format!("Testing depth and colour, {} s left", TEST_FOR.saturating_sub(self.began.elapsed()).as_secs() + 1), MUTE),
            Some(verdict) => (verdict.said.clone(), if verdict.passed { focus() } else { RED }),
        }
    }
}

impl App {
    /// Keeps a running test's Kinect going, and judges it once its time is up.
    fn tend_kinect_test(&mut self, ui: &Ui, kinects: &[KinectState]) {
        let Some(test) = &mut self.kinect_test else { return };
        if test.verdict.is_some() {
            return;
        }
        let kinect = kinects.iter().find(|kinect| kinect.serial == test.serial);
        let verdict = match kinect {
            None => Some(Verdict { said: "Unplugged during the test".into(), passed: false, lost: false }),
            Some(_) if test.kept.elapsed() > TEST_LEFT => {
                Some(Verdict { said: "Stopped: Settings was closed".into(), passed: false, lost: false })
            }
            Some(kinect) if test.began.elapsed() >= TEST_FOR => Some(judge(kinect)),
            Some(_) => None,
        };
        if verdict.is_some() {
            test.verdict = verdict;
            return;
        }
        test.kept = Instant::now();
        if let Some(gpu) = &self.gpu {
            engine::keep_kinect_going(&gpu.device, &gpu.queue, &test.serial);
        }
        // the countdown and the frames' rate move without input
        ui.ctx().request_repaint_after(Duration::from_millis(200));
    }
}

/// What a test of `kinect` found, from how its depth and colour camera came at its end.
fn judge(kinect: &KinectState) -> Verdict {
    let fps = |flow: &Flow| match flow {
        Flow::Running { fps, cut_off: false } if *fps >= FEW_FPS => Some(*fps),
        _ => None,
    };
    if let (Some(depth), Some(colour)) = (fps(&kinect.depth), fps(&kinect.colour)) {
        return Verdict { said: format!("Passed: depth {depth:.0} fps, colour {colour:.0} fps"), passed: true, lost: false };
    }
    let problem = |what: &str, flow: &Flow| match flow {
        Flow::Running { cut_off: true, .. } => Some(format!("{what} frames cut off")),
        Flow::Running { fps, .. } if *fps < FEW_FPS => Some(format!("{what} at {fps:.0} fps")),
        Flow::Running { .. } => None,
        Flow::Stalled(_) => Some(format!("no {what} frames")),
        _ => Some(format!("{what} did not start")),
    };
    let problems: Vec<String> = [problem("depth", &kinect.depth), problem("colour", &kinect.colour)].into_iter().flatten().collect();
    Verdict { said: format!("Failed: {}", problems.join(", ")), passed: false, lost: lost_on_usb(kinect) }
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
        assert_eq!(depth_line(&running(29.6, false), Some("Narrow")), ("Narrow, 30 fps".into(), focus()));
        assert_eq!(depth_line(&Flow::Failed("Busy".into()), None).1, RED);
        assert_eq!(depth_line(&Flow::Stalled(6), Some("Wide")), ("No frames for 6 s".into(), RED));
        assert_eq!(colour_line(&running(30.0, true)), ("Cut-off frames".into(), ORANGE));
        assert_eq!(colour_line(&running(4.0, false)).1, ORANGE);
        assert_eq!(colour_line(&Flow::Idle), ("Idle until a clip draws it".into(), MUTE));
    }

    /// A test passes only where depth and colour both came whole at full rate, and names what failed.
    #[test]
    fn a_test_names_what_failed() {
        let kinect = |depth, colour| KinectState { serial: "1".into(), depth, view: Some("Wide"), colour };
        let whole = Flow::Running { fps: 30.0, cut_off: false };
        let passed = judge(&kinect(whole.clone(), Flow::Running { fps: 29.7, cut_off: false }));
        assert!(passed.passed && !passed.lost);
        assert_eq!(passed.said, "Passed: depth 30 fps, colour 30 fps");
        let cut = judge(&kinect(whole.clone(), Flow::Running { fps: 30.0, cut_off: true }));
        assert_eq!((cut.said.as_str(), cut.passed, cut.lost), ("Failed: colour frames cut off", false, true));
        let none = judge(&kinect(Flow::Stalled(5), Flow::Starting));
        assert_eq!(none.said, "Failed: no depth frames, colour did not start");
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
