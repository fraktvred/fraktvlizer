//! The show edit without a window: frames are `begin_edit`, an edit, `commit`.

use super::*;

/// A test app in Perform whose files go into a folder of their own.
fn app_in(folder: &str) -> (App, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("{folder}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut app = crate::test_app(Workspace::Perform);
    (app.path, app.setup_path, app.no_file) = (dir.join("show.json"), dir.join("output.json"), false);
    (app, dir)
}

/// One frame: `change` edits the frame's show (and may ask for more), then the edit is committed.
fn frame(app: &mut App, holding: bool, change: impl FnOnce(&mut App, &mut Edit)) {
    let mut edit = app.begin_edit();
    change(app, &mut edit);
    app.commit(edit, app.patch_at, holding);
}

fn published(app: &App) -> Arc<Show> {
    engine::lock(&app.show).clone()
}

#[test]
fn a_three_frame_drag_is_one_undo_step() {
    let mut app = crate::test_app(Workspace::Perform);
    for value in [0.2, 0.3, 0.4] {
        frame(&mut app, true, |_, edit| edit.show.layers[1].opacity.value = value);
    }
    frame(&mut app, false, |_, _| {});
    assert_eq!(app.edits.history.depth(), (1, 0), "the drag is one step");
    frame(&mut app, false, |_, edit| edit.show.layers[1].opacity.value = 0.9);
    assert_eq!(app.edits.history.depth(), (2, 0), "a change after the drag is a step of its own");
    let was = Show::demo().layers[1].opacity.value;
    frame(&mut app, false, |app, edit| app.perform_undo(&mut edit.show, false));
    frame(&mut app, false, |app, edit| app.perform_undo(&mut edit.show, false));
    assert_eq!(published(&app).layers[1].opacity.value, was, "two undos go back past the whole drag");
}

#[test]
fn a_nan_never_reaches_a_committed_show() {
    let mut app = crate::test_app(Workspace::Perform);
    frame(&mut app, true, |_, edit| edit.show.layers[1].opacity.value = f32::NAN);
    assert!(published(&app).layers[1].opacity.value.is_finite());
    frame(&mut app, false, |_, edit| edit.show.master.speed = f32::INFINITY);
    assert!(published(&app).master.speed.is_finite());
}

/// ⌘S in a frame whose writers left a NaN: the file holds the mended show and the frame's setup,
/// and the show reads as saved after the frame (it saved the unmended copy, which mend then changed).
#[test]
fn save_inside_an_edited_frame_writes_the_mended_show_and_leaves_it_clean() {
    let (mut app, dir) = app_in("fraktvlizer-edit-save-test");
    frame(&mut app, false, |app, edit| {
        edit.show.layers[1].opacity.value = f32::NAN;
        edit.setup.show_mode = true;
        app.ask_save(Save::Here);
    });
    let saved = Show::load(&app.path).expect("the saved show loads");
    assert!(saved.layers[1].opacity.value.is_finite(), "mended before it was written");
    assert!(output::Setup::load(&app.setup_path).unwrap().show_mode, "the frame's setup, not the one published before it");
    assert!(!app.edits.dirty, "saved");
    frame(&mut app, false, |_, _| {});
    assert!(!app.edits.dirty, "still saved a frame later");
    frame(&mut app, false, |_, edit| edit.show.layers[0].name = "Changed".into());
    assert!(app.edits.dirty);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn undo_keeps_what_plays() {
    let mut app = crate::test_app(Workspace::Perform);
    let column = Show::demo().layers[0].clips.iter().position(Option::is_some).expect("a clip");
    frame(&mut app, false, |_, edit| edit.show.layers[0].playing = Some(column));
    assert_eq!(app.edits.history.depth(), (0, 0), "firing a clip is no step");
    frame(&mut app, false, |_, edit| edit.show.layers[1].opacity.value = 0.25);
    frame(&mut app, false, |app, edit| app.perform_undo(&mut edit.show, false));
    let show = published(&app);
    assert_eq!(show.layers[1].opacity.value, Show::demo().layers[1].opacity.value, "undone");
    assert_eq!(show.layers[0].playing, Some(column), "and still playing");
    assert!(!app.edits.dirty, "the edit undone reads as saved again");
}

#[test]
fn a_load_resets_the_history_and_the_unsaved_mark() {
    let (mut app, dir) = app_in("fraktvlizer-edit-load-test");
    let file = dir.join("other.json");
    let mut other = Show::demo();
    other.layers[0].name = "Other".into();
    other.save_with_tempo(&file, 120.0).unwrap();
    frame(&mut app, false, |_, edit| edit.show.layers[1].opacity.value = 0.25);
    assert!(app.edits.dirty && app.edits.history.depth() == (1, 0));
    frame(&mut app, false, |app, edit| app.open_show(&mut edit.show, file.clone()));
    assert_eq!(published(&app).layers[0].name, "Other");
    assert_eq!(app.edits.history.depth(), (0, 0), "no step goes back to the show before");
    assert!(!app.edits.dirty, "as its file has it");
    frame(&mut app, false, |_, edit| edit.show.layers[1].opacity.value = 0.75);
    frame(&mut app, false, |app, edit| app.perform_undo(&mut edit.show, false));
    let show = published(&app);
    assert_eq!(
        (show.layers[0].name.as_str(), show.layers[1].opacity.value),
        ("Other", other.layers[1].opacity.value),
        "back to the show opened"
    );
    frame(&mut app, false, |app, edit| app.perform_undo(&mut edit.show, false));
    assert_eq!(published(&app).layers[0].name, "Other", "and no further");
    assert!(!app.edits.dirty);
    // New is unsaved from the start
    frame(&mut app, false, |app, edit| app.answer(Ask::New, &mut edit.show));
    assert!(app.edits.dirty && app.edits.history.depth() == (0, 0));
    // and stays so until saved: firing a clip, an edit and its undo leave it unsaved
    frame(&mut app, false, |_, edit| edit.show.layers[0].playing = Some(0));
    assert!(app.edits.dirty, "a fired clip");
    frame(&mut app, false, |_, edit| edit.show.layers[0].name = "Edited".into());
    frame(&mut app, false, |app, edit| app.perform_undo(&mut edit.show, false));
    assert!(app.edits.dirty, "an edit undone");
    (app.path, app.no_file) = (dir.join("new.json"), false); // as Save as… would set them

    frame(&mut app, false, |app, _| app.ask_save(Save::Here));
    assert!(!app.edits.dirty, "saved at last");
    let _ = std::fs::remove_dir_all(dir);
}

/// What an edited frame's edit costs, from the copy to the swap: a drag's frames (held) and the
/// frames ending one, on the demo show and the welcome show (bigger). `--nocapture` prints it.
#[test]
#[ignore]
fn time_an_edited_frame() {
    for (name, show) in [("demo", Show::demo()), ("welcome", Show::welcome())] {
        let mut app = crate::test_app(Workspace::Perform);
        frame(&mut app, false, |_, edit| edit.show = show.clone());
        app.mark_saved(&published(&app));
        let (mut held, mut ended) = (Vec::new(), Vec::new());
        for step in 0..400 {
            let holding = step % 10 != 9;
            let start = std::time::Instant::now();
            frame(&mut app, holding, |_, edit| edit.show.layers[1].opacity.value = (step % 97) as f32 / 100.0);
            let took = start.elapsed().as_secs_f64() * 1e6;
            if step >= 100 {
                if holding { &mut held } else { &mut ended }.push(took);
            }
        }
        let mean = |times: &[f64]| times.iter().sum::<f64>() / times.len() as f64;
        println!("{name}: a held frame {:.0} µs, a frame ending the drag {:.0} µs", mean(&held), mean(&ended));
    }
}

/// The unsaved-changes question's Save first: saved once the frame is committed, then what it
/// asked is done at the start of the next frame.
#[test]
fn save_first_saves_then_answers_next_frame() {
    let (mut app, dir) = app_in("fraktvlizer-edit-save-first-test");
    frame(&mut app, false, |_, edit| edit.show.layers[0].name = "Changed".into());
    frame(&mut app, false, |app, _| app.save_then(Ask::New));
    assert_eq!(Show::load(&app.path).unwrap().layers[0].name, "Changed", "saved first");
    assert_eq!(published(&app).layers[0].name, "Changed", "the new show waits for the next frame");
    frame(&mut app, false, |_, _| {});
    assert!(published(&app).layers.iter().all(|layer| layer.clips.iter().all(Option::is_none)), "then New");
    let _ = std::fs::remove_dir_all(dir);
}
