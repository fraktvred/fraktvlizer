//! The Capture workspace driven by its buttons: Record and Stop, Next and Last, the frames list and
//! Still. No ffmpeg starts: the recorder starts one only on a take's first grab, and these tests
//! never send one into `Wants::frames`. They stand in for the render thread through
//! `Capture::wants` (None in the test app), which shows what the recorder is asked to grab.
use super::*;
use std::time::{Duration, Instant};

/// Steps after a take, more than egui's double-click time, so the next click is a click of its own.
const WAIT: usize = 8;

/// Capture with a render thread's wants to read, its files in a folder of the test's own, no sound
/// (no audio input runs in tests, which a take would say).
fn capture_app(test: &str) -> (Harness<'static, crate::App>, std::path::PathBuf) {
    let folder = std::env::temp_dir().join(format!("fraktvlizer-capture-tab-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let mut harness = whole_app(crate::Workspace::Capture);
    let app = harness.state_mut();
    app.capture.wants = Some(Default::default());
    (app.prefs.capture.folder, app.prefs.capture.sound) = (Some(folder.clone()), false);
    harness.run_steps(2);
    (harness, folder)
}

/// Run frames until `done`: the recorder thread asks ffmpeg for its encoders before it reads a
/// command, over 2 s while the whole suite runs (`closing_while_recording_finishes_the_take_first`).
fn until(harness: &mut Harness<crate::App>, what: &str, done: impl Fn(&crate::App) -> bool) {
    let waited = Instant::now();
    while !done(harness.state()) {
        assert!(waited.elapsed() < Duration::from_secs(20), "{what}: status {:?}", harness.state().status);
        harness.run_steps(1);
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The take running: its limit, whether it is timed, its file.
fn take(harness: &Harness<crate::App>) -> Option<(Duration, bool, std::path::PathBuf)> {
    let state = engine::lock(&harness.state().capture.recorder.state);
    state.take.as_ref().map(|(_, limit, timed, path)| (*limit, *timed, path.clone()))
}

/// The frame the render thread is asked to grab for the recorder; None while it grabs nothing.
fn asked(harness: &Harness<crate::App>) -> Option<output::Framing> {
    let wants = harness.state().capture.wants.as_ref().unwrap();
    engine::lock(wants).frames.as_ref().map(|(framing, _)| *framing)
}

/// Of a label shown twice (Next's and Last's "30 s"), the one further left or right.
fn nth_from_left(harness: &Harness<crate::App>, label: &str, index: usize) -> Pos2 {
    let mut found: Vec<Pos2> = harness.get_all_by_label(label).map(|node| node.rect().center()).collect();
    found.sort_by(|a, b| a.x.total_cmp(&b.x));
    found[index]
}

fn click_label(harness: &mut Harness<crate::App>, label: &str) {
    harness.get_by_label(label).click();
    harness.run_steps(2);
}

/// Record starts a take by hand, named in the capture folder, the button turns to Stop and the render
/// thread is asked for frames; Stop ends it and the grabbing stops.
#[test]
fn record_starts_a_take_and_stop_ends_it() {
    let (mut harness, folder) = capture_app("record");
    assert!(asked(&harness).is_none(), "nothing is grabbed before a take");
    click_label(&mut harness, "Record");
    let (limit, timed, path) = take(&harness).expect("Record starts a take");
    assert_eq!((limit, timed), (crate::capture::LONGEST, false), "a take by hand runs until stopped, at most an hour");
    assert_eq!((path.parent(), path.extension()), (Some(folder.as_path()), Some("mp4".as_ref())), "{}", path.display());
    assert!(harness.state().recording_now().is_some(), "the top and status bars show it");
    assert!(asked(&harness).is_some(), "the render thread is asked for frames");
    click_label(&mut harness, "Stop");
    until(&mut harness, "Stop ends the take", |app| !app.capture.recorder.recording());
    harness.run_steps(2);
    assert!(asked(&harness).is_none(), "the grabbing stops with the take");
    assert!(harness.query_by_label("Record").is_some(), "the button reads Record again");
    let _ = std::fs::remove_dir_all(&folder);
}

/// Next 30 s and 60 s start a timed take of that length; Last with the replay buffer on asks the
/// recorder for the buffer's last seconds, which has nothing yet (no frames in tests).
#[test]
fn next_records_its_seconds_and_last_asks_the_replay_buffer() {
    let (mut harness, folder) = capture_app("next");
    for (seconds, label) in [(30, "30 s"), (60, "60 s")] {
        let next = nth_from_left(&harness, label, 0);
        click(&mut harness, next);
        harness.run_steps(2);
        assert_eq!(take(&harness).map(|(limit, timed, _)| (limit, timed)), Some((Duration::from_secs(seconds), true)), "Next {label}");
        // a take without frames never reaches its limit: stop it by hand
        harness.state_mut().record(None);
        until(&mut harness, "the take stops", |app| !app.capture.recorder.recording());
        harness.run_steps(WAIT);
    }
    // Last is offered only with the replay buffer on
    harness.state_mut().prefs.capture.buffer = true;
    harness.run_steps(2);
    let last = nth_from_left(&harness, "30 s", 1);
    click(&mut harness, last);
    harness.run_steps(2);
    assert!(!harness.state().capture.recorder.recording(), "Last starts no take");
    until(&mut harness, "the recorder answers Last", |app| {
        app.status.as_ref().is_err_and(|said| said.starts_with("The replay buffer has nothing yet"))
    });
    // the replay buffer's folder is in the temp folder; turning it off removes it
    harness.state_mut().prefs.capture.buffer = false;
    harness.run_steps(2);
    let _ = std::fs::remove_dir_all(&folder);
}

/// A social format picked in the frames list is the file's size the render thread grabs for the
/// recorder, at the resolution picked before; during a take the list refuses another.
#[test]
fn a_social_format_sets_the_size_the_recorder_gets() {
    let (mut harness, folder) = capture_app("format");
    let shown = &harness.state().edits.published.0;
    let show = (shown.width, shown.height);
    assert_eq!(harness.state().prefs.capture.size, show, "the composition's own size to start with");
    // Post's 1080 × 1350 is more than its frame holds in a 1080p composition: never scaled up
    for (name, size) in [("Square", (1080, 1080)), ("YouTube", (1920, 1080)), ("Post", (864, 1080))] {
        click_label(&mut harness, name);
        assert_eq!(harness.state().prefs.capture.size, size, "{name}");
        click_label(&mut harness, "Record");
        let framing = asked(&harness).expect("a take asks for frames");
        assert_eq!((framing.size, framing.whole), (size, false), "{name}: the recorder gets the frame at the file's size");
        // the frame cannot change mid-take
        click_label(&mut harness, "Square");
        assert_eq!(harness.state().prefs.capture.size, size, "{name}: kept during the take");
        assert!(harness.state().status.as_ref().is_err_and(|said| said.starts_with("The frame cannot change")));
        click_label(&mut harness, "Stop");
        until(&mut harness, "the take stops", |app| !app.capture.recorder.recording());
        harness.run_steps(WAIT);
    }
    let _ = std::fs::remove_dir_all(&folder);
}

/// Still asks the render thread for one picture through the frame; the picture that comes back is
/// saved as a PNG in the capture folder and the status bar names it.
#[test]
fn a_still_lands_in_the_capture_folder() {
    let (mut harness, folder) = capture_app("still");
    click_label(&mut harness, "Square");
    click_label(&mut harness, "Still");
    let (framing, send) = {
        let wants = harness.state().capture.wants.as_ref().unwrap();
        let mut wants = engine::lock(wants);
        assert_eq!(wants.stills.len(), 1, "one still asked for");
        wants.stills.pop().unwrap()
    };
    assert_eq!((framing.size, framing.whole), ((1080, 1080), false), "through the frame, at the file's size");
    // the render thread's answer, small
    send.send(output::Grab { at: Instant::now(), size: (2, 2), rgba: vec![255; 16] }).unwrap();
    until(&mut harness, "the still is saved", |app| app.status.as_ref().is_ok_and(|said| said.starts_with("Saved ")));
    let said = harness.state().status.clone().unwrap();
    assert!(said.ends_with(".png, 2 × 2"), "{said}");
    let saved: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|entry| entry.unwrap().path()).collect();
    assert_eq!(saved.len(), 1, "{saved:?}");
    assert!(said.contains(&*saved[0].file_name().unwrap().to_string_lossy()), "the status names the file: {said}");
    std::fs::remove_dir_all(&folder).unwrap();
}
